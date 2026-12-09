//! W-type instance representation and the `wtype_restrict` pipeline.
//!
//! A [`WInstance`] is a tree-shaped data instance conforming to a schema.
//! The restrict operation (`wtype_restrict`) is a fused single-pass pipeline
//! that projects a W-type instance along a migration mapping.
//!
//! The pipeline fuses four concerns into one BFS traversal:
//! 1. Anchor survival check: does this node's schema vertex survive?
//! 2. Reachability: is this node reachable from the root?
//! 3. Ancestor contraction: who is the nearest surviving ancestor?
//! 4. Edge resolution: what edge connects the contracted arc?
//!
//! Fan reconstruction (step 5) runs as a separate pass since it operates
//! on the original fan list, not the BFS tree.
//!
//! The five individual step functions are retained for testing and debugging.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use panproto_gat::Name;
use panproto_schema::{Edge, Schema};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::error::RestrictError;
use crate::fan::Fan;
use crate::metadata::Node;
use crate::value::Value;

/// A resolver entry: the hyper-edge a shape retargets to, and the label
/// remapping its children take.
pub type HyperResolverEntry = (Name, HashMap<Name, Name>);

/// A fan shape: a hyper-edge ID with the sorted, deduplicated label set that
/// selects one of that hyper-edge's resolver entries.
pub type FanShape = (Name, Vec<Name>);

/// The compiled hyper-edge contraction table.
///
/// Maps a fan shape — a hyper-edge ID together with the sorted, deduplicated
/// set of child labels the fan carries — to the target hyper-edge ID and the
/// label remapping that shape's children take.
pub type HyperResolverTable = HashMap<FanShape, HyperResolverEntry>;

/// A compiled migration specification (minimal version for panproto-inst).
///
/// The full `CompiledMigration` lives in `panproto-mig`. This type provides
/// the subset of fields that `wtype_restrict` and `functor_restrict` need.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CompiledMigration {
    /// Vertices that survive the migration.
    pub surviving_verts: HashSet<Name>,
    /// Edges that survive the migration.
    pub surviving_edges: HashSet<Edge>,
    /// Vertex remapping: source vertex ID to target vertex ID.
    pub vertex_remap: HashMap<Name, Name>,
    /// Edge remapping: source edge to target edge.
    pub edge_remap: HashMap<Edge, Edge>,
    /// Binary contraction resolver: (`src_anchor`, `tgt_anchor`) to resolved edge.
    pub resolver: HashMap<(Name, Name), Edge>,
    /// Hyper-edge contraction resolver, keyed by fan shape.
    ///
    /// The key is a hyper-edge ID paired with the sorted, deduplicated set of
    /// child labels the fan carries, so one hyper-edge may retarget
    /// differently per shape. The value is the target hyper-edge ID and the
    /// label remapping to apply to that shape's children.
    #[serde(with = "panproto_schema::serde_helpers::map_as_vec")]
    pub hyper_resolver: HyperResolverTable,
    /// Value-level field transforms applied to surviving nodes' `extra_fields`.
    ///
    /// Keyed by source vertex anchor. Each entry is a list of field operations
    /// applied in order after the node survives and is remapped.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub field_transforms: HashMap<Name, Vec<FieldTransform>>,
    /// Value-dependent survival predicates.
    ///
    /// During `wtype_restrict`, after checking that a node's anchor vertex
    /// is in `surviving_verts`, the conditional survival predicate (if any)
    /// is evaluated with the node's `extra_fields` bound as variables.
    /// If the predicate evaluates to `false`, the node is dropped despite
    /// its anchor surviving.
    ///
    /// This enables value-dependent filtering: "keep this vertex only if
    /// attrs.level == 2" (matchAttrs), or "keep this vertex only if
    /// class contains 'u-url'" (matchAttrsAll).
    ///
    /// Categorically, this is a refinement of the survival predicate
    /// from a structural predicate (vertex set membership) to a
    /// value-dependent predicate (vertex set membership AND value predicate).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub conditional_survival: HashMap<Name, panproto_expr::Expr>,
    /// Value-level op-to-term assignments applied to surviving rows/nodes.
    ///
    /// Keyed by source vertex anchor, mirroring [`Self::field_transforms`].
    /// Each assignment computes a migrated field by substituting the row's
    /// field values into a term; this is how a migration acts on values,
    /// whichever way it carries them. `panproto-mig`'s compiler emits its
    /// value transforms here rather than as direct [`FieldTransform`]s.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub op_term_assignments: HashMap<Name, Vec<TermAssignment>>,
    /// Multi-hop expansion paths for nest-style migrations.
    ///
    /// When a direct edge `src --> tgt` existed in the source schema but
    /// only a multi-hop path `src --> i1 --> i2 --> ... --> tgt` exists in
    /// the target (as happens after `combinators::nest_field`), this map
    /// records the sequence of intermediate target anchor ids to insert
    /// when walking the source arc during `wtype_restrict`. The value is
    /// the intermediate anchors only (endpoints excluded), ordered from
    /// parent-adjacent to child-adjacent.
    ///
    /// Dual of the ancestor-contraction mechanism: contraction collapses
    /// a path to a direct arc (hoist), expansion fans a direct arc out
    /// into a path by materializing fresh view nodes (nest).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub expansion_path: HashMap<(Name, Name), Vec<Name>>,
    /// The severed source edges.
    ///
    /// A restrict removes the elements of a severed edge before it decides
    /// anything else about the structure of the instance: a severed edge has
    /// no image, and no contraction runs along it. So a tree loses the
    /// subtree below an arc of a severed edge, which contraction would
    /// otherwise reattach to the nearest surviving ancestor, and a graph or a
    /// table loses the edge or pair alone. Predicates and value transforms
    /// still read the whole instance, severed children included.
    ///
    /// Every severed edge is an edge of the source schema with no
    /// `edge_remap` entry; plan compilation refuses any other.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub severed: BTreeSet<Edge>,
}

/// A value-level transformation on a node's `extra_fields`.
///
/// These are applied during `wtype_restrict` after structural operations
/// (anchor remapping, vertex survival). They enable the instance pipeline
/// to handle value-dependent migrations (attribute renames, drops, value
/// transforms) that go beyond pure structural schema changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FieldTransform {
    /// Rename a field key: `old_key` → `new_key`.
    RenameField {
        /// The current field name.
        old_key: String,
        /// The new field name.
        new_key: String,
    },
    /// Drop a field by key.
    DropField {
        /// The field to remove.
        key: String,
    },
    /// Add a field with a constant default value.
    AddField {
        /// The field name to add.
        key: String,
        /// The default value.
        value: Value,
    },
    /// Keep only the specified fields (all others are dropped).
    KeepFields {
        /// The field names to retain.
        keys: Vec<String>,
    },
    /// Apply an expression to a field's value, storing the result.
    ApplyExpr {
        /// The field whose value is transformed.
        key: String,
        /// The expression to evaluate (receives the field value as input).
        expr: panproto_expr::Expr,
        /// Optional inverse expression for round-tripping.
        inverse: Option<panproto_expr::Expr>,
        /// Round-trip classification of this transformation.
        coercion_class: panproto_gat::CoercionClass,
    },
    /// Apply a field transform at a nested path within the Value tree.
    ///
    /// The path is a sequence of string keys navigating through nested
    /// `Value::Unknown` (object) structures. The inner transform is applied
    /// to the `extra_fields` map at the resolved path.
    ///
    /// This generalizes flat field transforms to operate on the full
    /// Value algebra. A `PathTransform` with an empty path is equivalent
    /// to applying the inner transform directly.
    ///
    /// Categorically, this is the action of a path functor on the
    /// endomorphism algebra of field transforms; it lifts a transform
    /// from a leaf to an inner node of the Value tree.
    PathTransform {
        /// Path to navigate (e.g., `vec!["attrs"]` for nested attrs objects).
        path: Vec<String>,
        /// The transform to apply at the resolved path.
        inner: Box<Self>,
    },
    /// Compute a field value from an expression with access to the full
    /// fiber over the parent vertex.
    ///
    /// Unlike `ApplyExpr` which binds a single field, `ComputeField` binds
    /// all `extra_fields`, nested attrs, AND scalar values from immediate
    /// child nodes (the dependent-sum projection) as variables, evaluates
    /// the expression, and stores the result in the target field.
    ///
    /// This means `ComputeField` can access any scalar property of the
    /// parent object, whether it was parsed as an extra field or as a
    /// schema-defined child vertex (e.g., a string field with a `"format"`
    /// annotation like `"at-uri"`). Computed results are always written to
    /// `extra_fields`, making them available to subsequent transforms and
    /// to `to_json` serialization (where `extra_fields` overwrite child
    /// values with the same key).
    ///
    /// Computed fields are classified by `coercion_class`:
    /// - `Iso`: the computation is invertible via `inverse`; the lens law
    ///   `PutGet` holds for modifications to the computed field.
    /// - `Opaque`: no inverse exists; the complement stores the entire
    ///   original value. Modifications to the computed field in the view
    ///   are not independently round-trippable. This is analogous to SQL
    ///   computed columns: the lens law holds for the independent
    ///   (non-derived) components of the view, and the derived components
    ///   are re-computed deterministically.
    ///
    /// This enables template name computation like
    ///   `target_key`: "name",
    ///   `expr`: `(concat "h" (int_to_str attrs.level))`
    /// which computes "h1", "h2", etc. from the level attribute, as well
    /// as AT-URI decomposition where the `repo` field is a schema-defined
    /// child vertex.
    ComputeField {
        /// The field to store the computed result in.
        target_key: String,
        /// The expression, with all `extra_fields` bound as variables.
        expr: panproto_expr::Expr,
        /// Optional inverse expression for round-tripping.
        inverse: Option<panproto_expr::Expr>,
        /// Round-trip classification of this transformation.
        coercion_class: panproto_gat::CoercionClass,
    },
    /// Case analysis on node values: the coproduct eliminator for the
    /// field transform algebra.
    ///
    /// Each branch is a (predicate, transforms) pair. Branches are evaluated
    /// in order with the node's `extra_fields` (and nested `attrs.*` keys)
    /// bound as expression variables. The first branch whose predicate
    /// evaluates to `true` has its transforms applied. If no branch matches,
    /// the node passes through unchanged.
    ///
    /// This is the dependent function space lift of field transforms:
    /// `Π(x : Value). FieldTransform`, a transform that depends on the
    /// runtime value of the node, not just its schema vertex. It composes
    /// naturally with all other transform variants (including nesting
    /// inside `PathTransform`).
    ///
    /// Use cases:
    /// - `matchAttrs`: "if `level == 1` then rename to `h1`, if `level == 2`
    ///   then rename to `h2`", where each heading level is a branch.
    /// - Conditional attribute injection: "if `list == 'ordered'` then add
    ///   `type: ol`, else add `type: ul`".
    Case {
        /// Ordered branches: first matching predicate wins.
        branches: Vec<CaseBranch>,
    },
    /// Update string values that reference vertex names.
    ///
    /// When vertices are renamed or dropped during migration, string fields
    /// that reference those vertices by name must be updated to reflect the
    /// new names. This is the functorial action of the vertex rename map
    /// on the name-reference algebra.
    ///
    /// For each field value:
    /// - If the value is a `Value::Str` matching a key in `rename_map`,
    ///   it is replaced with the mapped value (or removed if mapped to None).
    /// - If the value is a `Value::List`, each string element is checked
    ///   and the list is rebuilt with renames applied and drops removed.
    ///
    /// This handles parent reference arrays, cross-annotation links,
    /// and any other string fields that carry vertex identity.
    MapReferences {
        /// The field containing references (e.g., "parents").
        field: String,
        /// Map from old name to new name (None = remove the reference).
        rename_map: HashMap<String, Option<String>>,
    },
}

impl FieldTransform {
    /// Compute the coercion class of this field transform.
    ///
    /// The class describes the round-trip properties: whether the transform
    /// is lossless (`Iso`), has a left inverse (`Retraction`), is a
    /// deterministic derivation (`Projection`), or has no structural
    /// round-trip property (`Opaque`).
    ///
    /// This is the class of the transform run as a program on its own,
    /// [`coercion_class_in`](Self::coercion_class_in) of the program holding
    /// it alone.
    #[must_use]
    pub fn coercion_class(&self) -> panproto_gat::CoercionClass {
        self.coercion_class_in(std::slice::from_ref(self))
    }

    /// The coercion class of this transform when it runs as part of
    /// `program`, the value program of its anchor.
    ///
    /// Only a case depends on the program. A case that changes nothing is
    /// `Iso`. A case that [put recognizes from the view](Self::case_discriminators)
    /// has the class its branches' transforms compose to, since put pulls an
    /// edit back through the inverses of the branch the view shows. Any
    /// other case is `Opaque`: put pulls an edit back through the branch get
    /// selected on the recorded source, and refuses a view whose restored
    /// source selects another.
    #[must_use]
    pub fn coercion_class_in(&self, program: &[Self]) -> panproto_gat::CoercionClass {
        use panproto_gat::CoercionClass;
        match self {
            Self::RenameField { .. } => CoercionClass::Iso,
            Self::AddField { .. } | Self::MapReferences { .. } => CoercionClass::Retraction,
            Self::ApplyExpr { coercion_class, .. } | Self::ComputeField { coercion_class, .. } => {
                *coercion_class
            }
            Self::PathTransform { path, inner } if path.is_empty() => {
                inner.coercion_class_in(program)
            }
            // A case below a field runs on a nested record, whose branch put
            // does not recognize.
            Self::PathTransform { inner, .. } => match inner.as_ref() {
                Self::Case { branches } if !branches.iter().all(CaseBranch::is_identity) => {
                    CoercionClass::Opaque
                }
                _ => inner.coercion_class(),
            },
            Self::Case { branches } if branches.iter().all(CaseBranch::is_identity) => {
                CoercionClass::Iso
            }
            Self::Case { branches } if recognized_in(branches, program) => branches
                .iter()
                .flat_map(|branch| &branch.transforms)
                .fold(CoercionClass::Iso, |class, transform| {
                    class.compose(transform.coercion_class_in(program))
                }),
            Self::DropField { .. } | Self::KeepFields { .. } | Self::Case { .. } => {
                CoercionClass::Opaque
            }
        }
    }

    /// Whether the transform writes, moves, removes or rewrites the field
    /// `key` of the record it runs on, in any branch of a case and under an
    /// empty path; a `KeepFields` touches every field it does not keep, and a
    /// transform below a field touches that field.
    #[must_use]
    pub fn touches(&self, key: &str) -> bool {
        match self {
            Self::RenameField { old_key, new_key } => old_key == key || new_key == key,
            Self::ApplyExpr { key: k, .. } if k == "__value__" => false,
            Self::DropField { key: k }
            | Self::AddField { key: k, .. }
            | Self::ApplyExpr { key: k, .. }
            | Self::ComputeField { target_key: k, .. }
            | Self::MapReferences { field: k, .. } => k == key,
            Self::KeepFields { keys } => !keys.iter().any(|k| k == key),
            Self::PathTransform { path, inner } => path
                .first()
                .map_or_else(|| inner.touches(key), |first| first == key),
            Self::Case { branches } => branches
                .iter()
                .flat_map(|branch| &branch.transforms)
                .any(|transform| transform.touches(key)),
        }
    }

    /// The discriminators of `program`: the fields the predicates of its
    /// recognized cases read, at the record's own fields (at the top of the
    /// program, in case branches, and under empty paths).
    ///
    /// A case is recognized in `program` when every predicate reads only
    /// named fields (neither `self` nor other elements) and no transform of
    /// `program` touches one of them. A recognized case's discriminators
    /// pass through the program unchanged, so the view shows them as the
    /// source holds them, and put selects the case's branch from the view's
    /// values of them.
    #[must_use]
    pub fn case_discriminators(program: &[Self]) -> BTreeSet<String> {
        fn collect(
            transforms: &[FieldTransform],
            program: &[FieldTransform],
            out: &mut BTreeSet<String>,
        ) {
            for transform in transforms {
                match transform {
                    FieldTransform::Case { branches } => {
                        if recognized_in(branches, program) {
                            for branch in branches {
                                out.extend(FieldFootprint::of_predicate(&branch.predicate).reads);
                            }
                        }
                        for branch in branches {
                            collect(&branch.transforms, program, out);
                        }
                    }
                    FieldTransform::PathTransform { path, inner } if path.is_empty() => {
                        collect(std::slice::from_ref(inner), program, out);
                    }
                    _ => {}
                }
            }
        }
        let mut out = BTreeSet::new();
        collect(program, program, &mut out);
        out
    }
}

/// Whether put recognizes from the view the branch of a case with
/// `branches` running in `program`: see
/// [`FieldTransform::case_discriminators`].
fn recognized_in(branches: &[CaseBranch], program: &[FieldTransform]) -> bool {
    branches.iter().all(|branch| {
        let reads = FieldFootprint::of_predicate(&branch.predicate);
        !reads.reads_element
            && !reads.reads_instance
            && !reads.by_id.any
            && reads
                .reads
                .iter()
                .all(|field| !program.iter().any(|transform| transform.touches(field)))
    })
}

impl CaseBranch {
    /// Whether the branch changes nothing: every transform it runs is a case
    /// whose every branch changes nothing.
    fn is_identity(&self) -> bool {
        self.transforms.iter().all(|transform| {
            matches!(transform, FieldTransform::Case { branches } if branches.iter().all(Self::is_identity))
        })
    }
}

/// A branch in a [`FieldTransform::Case`] analysis.
///
/// Contains a predicate expression and a sequence of transforms to apply
/// if the predicate evaluates to `true`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaseBranch {
    /// Predicate evaluated with the node's `extra_fields` as variables.
    pub predicate: panproto_expr::Expr,
    /// Transforms to apply if the predicate is true.
    pub transforms: Vec<FieldTransform>,
}

/// The scope of field values a [`TermAssignment::Compute`] term sees.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum TermScope {
    /// Bind only the target field (single-field substitution). The term's
    /// free variable is the target field's own name.
    Field,
    /// Bind the whole row: every field plus, for tree instances, the
    /// scalar values of immediate child nodes.
    Row,
}

/// A branch of a [`TermAssignment::Case`] analysis.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TermBranch {
    /// Predicate evaluated with the row's values bound as variables.
    pub predicate: panproto_expr::Expr,
    /// Assignments applied when the predicate holds.
    pub assignments: Vec<TermAssignment>,
}

/// An op-to-term assignment: how one migrated field is produced from a
/// source row.
///
/// A [`Self::Compute`] assignment carries a term (`panproto_expr::Expr`)
/// whose free variables are source field names; evaluating it substitutes
/// the row's field values for those variables. This is the substitution
/// semantics through which a migration acts on values: the surviving-fragment
/// forms ([`wtype_restrict`], [`crate::functor_restrict`]) and the
/// total ones ([`wtype_extend`], [`crate::functor_extend`]) alike
/// compute migrated columns by substituting each carried row. The remaining
/// variants
/// describe structural field operations (rename, drop, keep, default,
/// reference remap, nested-path scoping, and case analysis).
///
/// Every [`FieldTransform`] variant translates to a `TermAssignment` via
/// [`Self::from_field_transform`] and lowers back via
/// [`Self::to_field_transform`]; applying a translated assignment produces
/// the same result as applying the original transform. Migrations produced
/// by `panproto-mig`'s compiler carry their value transforms as term
/// assignments rather than direct [`FieldTransform`]s.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum TermAssignment {
    /// Compute `target` by substituting the row's values into `term`.
    Compute {
        /// The migrated field written by this assignment.
        target: String,
        /// Which source fields the term sees.
        scope: TermScope,
        /// The term computing the field.
        term: panproto_expr::Expr,
        /// Optional inverse for round-tripping.
        inverse: Option<panproto_expr::Expr>,
        /// Round-trip classification of this assignment.
        coercion_class: panproto_gat::CoercionClass,
    },
    /// Rename field `old` to `new`.
    Rename {
        /// The current field name.
        old: String,
        /// The new field name.
        new: String,
    },
    /// Drop field `key`.
    Drop {
        /// The field to remove.
        key: String,
    },
    /// Add `value` at `key` when the field is absent.
    Default {
        /// The field to add.
        key: String,
        /// The default value.
        value: Value,
    },
    /// Keep only the listed fields.
    Keep {
        /// The fields to retain.
        keys: Vec<String>,
    },
    /// Remap string references in `field` through `rename_map`.
    MapReferences {
        /// The field carrying references.
        field: String,
        /// Old-name to new-name map (`None` removes the reference).
        rename_map: HashMap<String, Option<String>>,
    },
    /// Apply `inner` at a nested `path` within the row's `Value` tree.
    AtPath {
        /// The path of nested object keys.
        path: Vec<String>,
        /// The assignment applied at the resolved path.
        inner: Box<Self>,
    },
    /// First matching branch's assignments apply.
    Case {
        /// Ordered branches; the first matching predicate wins.
        branches: Vec<TermBranch>,
    },
}

impl TermAssignment {
    /// Translate a [`FieldTransform`] into the equivalent term assignment.
    #[must_use]
    pub fn from_field_transform(ft: &FieldTransform) -> Self {
        match ft {
            FieldTransform::RenameField { old_key, new_key } => Self::Rename {
                old: old_key.clone(),
                new: new_key.clone(),
            },
            FieldTransform::DropField { key } => Self::Drop { key: key.clone() },
            FieldTransform::AddField { key, value } => Self::Default {
                key: key.clone(),
                value: value.clone(),
            },
            FieldTransform::KeepFields { keys } => Self::Keep { keys: keys.clone() },
            FieldTransform::ApplyExpr {
                key,
                expr,
                inverse,
                coercion_class,
            } => Self::Compute {
                target: key.clone(),
                scope: TermScope::Field,
                term: expr.clone(),
                inverse: inverse.clone(),
                coercion_class: *coercion_class,
            },
            FieldTransform::ComputeField {
                target_key,
                expr,
                inverse,
                coercion_class,
            } => Self::Compute {
                target: target_key.clone(),
                scope: TermScope::Row,
                term: expr.clone(),
                inverse: inverse.clone(),
                coercion_class: *coercion_class,
            },
            FieldTransform::PathTransform { path, inner } => Self::AtPath {
                path: path.clone(),
                inner: Box::new(Self::from_field_transform(inner)),
            },
            FieldTransform::MapReferences { field, rename_map } => Self::MapReferences {
                field: field.clone(),
                rename_map: rename_map.clone(),
            },
            FieldTransform::Case { branches } => Self::Case {
                branches: branches
                    .iter()
                    .map(|b| TermBranch {
                        predicate: b.predicate.clone(),
                        assignments: b
                            .transforms
                            .iter()
                            .map(Self::from_field_transform)
                            .collect(),
                    })
                    .collect(),
            },
        }
    }

    /// Lower this term assignment to the equivalent [`FieldTransform`].
    #[must_use]
    pub fn to_field_transform(&self) -> FieldTransform {
        match self {
            Self::Rename { old, new } => FieldTransform::RenameField {
                old_key: old.clone(),
                new_key: new.clone(),
            },
            Self::Drop { key } => FieldTransform::DropField { key: key.clone() },
            Self::Default { key, value } => FieldTransform::AddField {
                key: key.clone(),
                value: value.clone(),
            },
            Self::Keep { keys } => FieldTransform::KeepFields { keys: keys.clone() },
            Self::Compute {
                target,
                scope: TermScope::Field,
                term,
                inverse,
                coercion_class,
            } => FieldTransform::ApplyExpr {
                key: target.clone(),
                expr: term.clone(),
                inverse: inverse.clone(),
                coercion_class: *coercion_class,
            },
            Self::Compute {
                target,
                scope: TermScope::Row,
                term,
                inverse,
                coercion_class,
            } => FieldTransform::ComputeField {
                target_key: target.clone(),
                expr: term.clone(),
                inverse: inverse.clone(),
                coercion_class: *coercion_class,
            },
            Self::MapReferences { field, rename_map } => FieldTransform::MapReferences {
                field: field.clone(),
                rename_map: rename_map.clone(),
            },
            Self::AtPath { path, inner } => FieldTransform::PathTransform {
                path: path.clone(),
                inner: Box::new(inner.to_field_transform()),
            },
            Self::Case { branches } => FieldTransform::Case {
                branches: branches
                    .iter()
                    .map(|b| CaseBranch {
                        predicate: b.predicate.clone(),
                        transforms: b.assignments.iter().map(Self::to_field_transform).collect(),
                    })
                    .collect(),
            },
        }
    }

    /// Round-trip classification of this assignment, matching the
    /// classification of its lowered [`FieldTransform`].
    #[must_use]
    pub fn coercion_class(&self) -> panproto_gat::CoercionClass {
        self.to_field_transform().coercion_class()
    }
}

/// Apply a sequence of op-to-term assignments to a flat relational row,
/// substituting the row's field values.
///
/// The row is wrapped in a scratch node so the shared field-transform
/// evaluator ([`apply_field_transforms`]) performs the substitution; a
/// flat row has no child fibers, so the child-scalar environment is empty.
/// This is how a migration acts on the values of a set-valued (relational)
/// instance.
///
/// # Errors
///
/// Returns [`RestrictError::FieldTransformFailed`] if an assignment's
/// lowered transform fails to evaluate. The row is restored to its
/// pre-transform contents before the error propagates.
pub fn apply_term_assignments_to_row(
    row: &mut HashMap<String, Value>,
    assignments: &[TermAssignment],
) -> Result<(), RestrictError> {
    if assignments.is_empty() {
        return Ok(());
    }
    let transforms: Vec<FieldTransform> = assignments
        .iter()
        .map(TermAssignment::to_field_transform)
        .collect();
    let mut node = Node::new(0, "");
    node.extra_fields = std::mem::take(row);
    let outcome = apply_field_transforms(&mut node, &transforms, &TransformContext::detached());
    // Restore the row whether or not the transforms succeeded: `mem::take`
    // emptied it, so an early return would hand back a blank row.
    *row = node.extra_fields;
    outcome
}

impl CompiledMigration {
    /// Compute the composite coercion class of every value transform in
    /// this migration.
    ///
    /// Folds over all vertices using `CoercionClass::compose`, starting
    /// from `Iso` (the identity element), so a migration carrying no value
    /// transforms classifies as `Iso` and one carrying a single `Opaque`
    /// transform classifies as `Opaque`.
    ///
    /// Both carriers are folded: the direct [`FieldTransform`]s and the
    /// lowered [`TermAssignment`]s. `panproto-mig`'s compiler emits its
    /// value transforms as term assignments rather than as field
    /// transforms, so folding only the latter would report `Iso` — the
    /// identity element of an empty fold — for exactly the migrations that
    /// carry the most value-level coercion.
    ///
    /// Each transform is classified within the program of its anchor
    /// ([`Self::value_transforms`]), as
    /// [`FieldTransform::coercion_class_in`] states.
    #[must_use]
    pub fn coercion_class(&self) -> panproto_gat::CoercionClass {
        let anchors: BTreeSet<&Name> = self
            .field_transforms
            .keys()
            .chain(self.op_term_assignments.keys())
            .collect();
        anchors
            .into_iter()
            .fold(panproto_gat::CoercionClass::Iso, |acc, anchor| {
                let program = self.value_transforms(anchor);
                program.iter().fold(acc, |acc, transform| {
                    acc.compose(transform.coercion_class_in(&program))
                })
            })
    }

    /// All value transforms for `anchor`: the legacy [`FieldTransform`]s
    /// followed by the lowered op-to-term assignments.
    ///
    /// Tree-instance consumers apply this unified sequence so that a
    /// migration whose value transforms are carried as op-to-term
    /// assignments behaves the same as one carrying direct field
    /// transforms.
    #[must_use]
    pub fn value_transforms(&self, anchor: &Name) -> Vec<FieldTransform> {
        let mut out: Vec<FieldTransform> = self
            .field_transforms
            .get(anchor)
            .cloned()
            .unwrap_or_default();
        if let Some(assignments) = self.op_term_assignments.get(anchor) {
            out.extend(assignments.iter().map(TermAssignment::to_field_transform));
        }
        out
    }

    /// Add a field rename transform for a vertex.
    ///
    /// After the node survives and its anchor is remapped, the field
    /// `old_key` in `extra_fields` is renamed to `new_key`.
    pub fn add_field_rename(&mut self, vertex: &str, old_key: &str, new_key: &str) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::RenameField {
                old_key: old_key.to_owned(),
                new_key: new_key.to_owned(),
            });
    }

    /// Add a field drop transform for a vertex.
    ///
    /// The field `key` is removed from the node's `extra_fields`.
    pub fn add_field_drop(&mut self, vertex: &str, key: &str) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::DropField {
                key: key.to_owned(),
            });
    }

    /// Add a field with a default value for a vertex.
    ///
    /// The field `key` is added to `extra_fields` with the given value
    /// if it does not already exist.
    pub fn add_field_default(&mut self, vertex: &str, key: &str, value: Value) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::AddField {
                key: key.to_owned(),
                value,
            });
    }

    /// Add a keep-fields transform for a vertex.
    ///
    /// Only the specified fields are retained in `extra_fields`;
    /// all others are dropped.
    pub fn add_field_keep(&mut self, vertex: &str, keys: &[&str]) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::KeepFields {
                keys: keys.iter().map(|k| (*k).to_owned()).collect(),
            });
    }

    /// Add an expression transform for a field on a vertex.
    ///
    /// The expression is evaluated with the field's current value
    /// bound to the variable named `key`, and the result replaces
    /// the field value.
    pub fn add_field_expr(&mut self, vertex: &str, key: &str, expr: panproto_expr::Expr) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::ApplyExpr {
                key: key.to_owned(),
                expr,
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Opaque,
            });
    }

    /// Add a path-based field transform for a vertex.
    ///
    /// The inner transform is applied at the nested path within the
    /// node's `extra_fields` tree, navigating through `Value::Unknown`
    /// maps at each path segment.
    pub fn add_path_transform(&mut self, vertex: &str, path: &[&str], inner: FieldTransform) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::PathTransform {
                path: path.iter().map(|s| (*s).to_owned()).collect(),
                inner: Box::new(inner),
            });
    }

    /// Add a computed field transform for a vertex.
    ///
    /// The expression is evaluated with all `extra_fields` (and nested
    /// attrs) bound as variables, and the result is stored in `target_key`.
    pub fn add_computed_field(
        &mut self,
        vertex: &str,
        target_key: &str,
        expr: panproto_expr::Expr,
    ) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::ComputeField {
                target_key: target_key.to_owned(),
                expr,
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Opaque,
            });
    }

    /// Add a conditional survival predicate for a vertex.
    ///
    /// The expression is evaluated with the node's `extra_fields` bound
    /// as variables. If it returns false, the node is dropped.
    pub fn add_conditional_survival(&mut self, vertex: &str, predicate: panproto_expr::Expr) {
        self.conditional_survival
            .entry(Name::from(vertex))
            .or_insert(predicate);
    }

    /// Add a reference map transform for a vertex's field.
    ///
    /// String values (or encoded array elements) in the given field
    /// are renamed or removed according to the `rename_map`.
    pub fn add_map_references(
        &mut self,
        vertex: &str,
        field: &str,
        rename_map: HashMap<String, Option<String>>,
    ) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::MapReferences {
                field: field.to_owned(),
                rename_map,
            });
    }

    /// Add a case-analysis transform for a vertex.
    ///
    /// The branches are evaluated in order; the first matching predicate's
    /// transforms are applied. This is the dependent function space lift
    /// of field transforms.
    pub fn add_case_transform(&mut self, vertex: &str, branches: Vec<CaseBranch>) {
        self.field_transforms
            .entry(Name::from(vertex))
            .or_default()
            .push(FieldTransform::Case { branches });
    }
}

/// A W-type instance: tree-shaped data conforming to a schema.
///
/// Nodes are anchored to schema vertices, connected by arcs that
/// correspond to schema edges. The tree is rooted at `root`.
/// Precomputed `parent_map` and `children_map` enable fast traversal.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WInstance {
    /// All nodes keyed by their numeric ID.
    #[serde(with = "panproto_schema::serde_helpers::sorted_map")]
    pub nodes: HashMap<u32, Node>,
    /// Arcs: (`parent_id`, `child_id`, `schema_edge`).
    pub arcs: Vec<(u32, u32, Edge)>,
    /// Hyper-edge fans.
    pub fans: Vec<Fan>,
    /// Root node ID.
    pub root: u32,
    /// Schema vertex that the root node is anchored to.
    pub schema_root: Name,
    /// Precomputed parent map: `child_id` -> `parent_id`.
    #[serde(with = "panproto_schema::serde_helpers::sorted_map")]
    pub parent_map: HashMap<u32, u32>,
    /// Precomputed children map: `parent_id` -> child IDs.
    #[serde(with = "panproto_schema::serde_helpers::sorted_map")]
    pub children_map: HashMap<u32, SmallVec<u32, 4>>,
}

impl WInstance {
    /// Build a new W-type instance, computing parent and children maps from arcs.
    #[must_use]
    pub fn new(
        nodes: HashMap<u32, Node>,
        arcs: Vec<(u32, u32, Edge)>,
        fans: Vec<Fan>,
        root: u32,
        schema_root: Name,
    ) -> Self {
        let mut parent_map = HashMap::with_capacity(arcs.len());
        let mut children_map: HashMap<u32, SmallVec<u32, 4>> = HashMap::new();
        for &(parent, child, _) in &arcs {
            parent_map.insert(child, parent);
            children_map.entry(parent).or_default().push(child);
        }
        Self {
            nodes,
            arcs,
            fans,
            root,
            schema_root,
            parent_map,
            children_map,
        }
    }

    /// Returns the number of nodes.
    #[inline]
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the number of arcs.
    #[inline]
    #[must_use]
    pub const fn arc_count(&self) -> usize {
        self.arcs.len()
    }

    /// Get a node by ID.
    #[inline]
    #[must_use]
    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Get the children of a node.
    #[inline]
    #[must_use]
    pub fn children(&self, id: u32) -> &[u32] {
        self.children_map.get(&id).map_or(&[], AsRef::as_ref)
    }

    /// Get the parent of a node.
    #[inline]
    #[must_use]
    pub fn parent(&self, id: u32) -> Option<u32> {
        self.parent_map.get(&id).copied()
    }
}

// ---------------------------------------------------------------------------
// Step 1: Signature restriction (retained for testing)
// ---------------------------------------------------------------------------

/// Keep nodes whose anchor vertex is in the surviving vertex set.
#[must_use]
pub fn anchor_surviving(instance: &WInstance, surviving_verts: &HashSet<Name>) -> HashSet<u32> {
    instance
        .nodes
        .iter()
        .filter(|(_, node)| surviving_verts.contains(&node.anchor))
        .map(|(&id, _)| id)
        .collect()
}

// ---------------------------------------------------------------------------
// Step 2: Reachability BFS (retained for testing)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Step 3: Ancestor contraction with path compression (retained for testing)
// ---------------------------------------------------------------------------

/// For each surviving non-root node, find its nearest surviving ancestor.
///
/// Uses path compression: when we walk the parent chain for a node,
/// we cache the result for every intermediate node visited. Subsequent
/// queries hitting a cached node return in O(1). This gives O(n)
/// amortized complexity instead of O(n × depth).
#[must_use]
pub fn ancestor_contraction(instance: &WInstance, surviving: &HashSet<u32>) -> HashMap<u32, u32> {
    let mut cache: FxHashMap<u32, u32> = FxHashMap::default();
    let mut ancestors = HashMap::new();

    for &node_id in surviving {
        if node_id == instance.root {
            continue;
        }

        // Check cache first
        if let Some(&cached) = cache.get(&node_id) {
            ancestors.insert(node_id, cached);
            continue;
        }

        // Walk the parent chain, recording the path for compression
        let mut path = Vec::new();
        let mut current = node_id;
        let mut found_ancestor = None;

        while let Some(parent) = instance.parent(current) {
            if let Some(&cached) = cache.get(&parent) {
                found_ancestor = Some(cached);
                break;
            }
            if surviving.contains(&parent) {
                found_ancestor = Some(parent);
                break;
            }
            path.push(parent);
            current = parent;
        }

        // Path compression: cache the ancestor for all nodes on the path
        if let Some(ancestor) = found_ancestor {
            ancestors.insert(node_id, ancestor);
            cache.insert(node_id, ancestor);
            for &intermediate in &path {
                cache.insert(intermediate, ancestor);
            }
        }
    }
    ancestors
}

// ---------------------------------------------------------------------------
// Step 4: Edge resolution (retained for testing)
// ---------------------------------------------------------------------------

/// Resolve the edge for a contracted arc in the target schema.
///
/// Avoids allocating a `(String, String)` tuple for the resolver lookup
/// by checking the resolver with borrowed references.
///
/// # Errors
///
/// Returns `RestrictError::NoEdgeFound` if no edge exists, or
/// `RestrictError::AmbiguousEdge` if multiple edges exist without
/// a resolver entry.
pub fn resolve_edge(
    tgt_schema: &Schema,
    resolver: &HashMap<(Name, Name), Edge>,
    src_v: &str,
    tgt_v: &str,
) -> Result<Edge, RestrictError> {
    // Check resolver: avoid allocation by scanning for matching key
    for ((k_src, k_tgt), edge) in resolver {
        if k_src == src_v && k_tgt == tgt_v {
            return Ok(edge.clone());
        }
    }

    // Fall back to unique-edge lookup
    let candidates = tgt_schema.edges_between(src_v, tgt_v);
    match candidates.len() {
        0 => Err(RestrictError::NoEdgeFound {
            src: src_v.to_string(),
            tgt: tgt_v.to_string(),
        }),
        1 => Ok(candidates[0].clone()),
        n => Err(RestrictError::AmbiguousEdge {
            src: src_v.to_string(),
            tgt: tgt_v.to_string(),
            count: n,
        }),
    }
}

// ---------------------------------------------------------------------------
// Step 5: Fan reconstruction (retained for testing)
// ---------------------------------------------------------------------------

/// The canonical label-set component of a `hyper_resolver` key: sorted and
/// deduplicated, so a fan's shape is independent of child insertion order.
#[must_use]
pub fn canonical_label_shape<I, S>(labels: I) -> Vec<Name>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut shape: Vec<Name> = labels.into_iter().map(|l| Name::from(l.as_ref())).collect();
    shape.sort_unstable();
    shape.dedup();
    shape
}

/// Borrowed resolver entries grouped under the target hyper-edge they produce.
type BackwardIndex<'a> = FxHashMap<&'a str, Vec<(&'a FanShape, &'a HyperResolverEntry)>>;

/// Fan-shape lookup over a compiled migration's hyper-edge resolver.
///
/// Building the index once and querying it per fan keeps resolution linear in
/// the number of fans, and it makes both directions total orders rather than
/// scans whose answer would depend on the table's iteration order.
pub struct FanResolver<'a> {
    table: &'a HyperResolverTable,
    /// Hyper-edge ID to its sole entry, recorded only for hyper-edges that
    /// carry exactly one shape. A fan matching no shape exactly still resolves
    /// when its hyper-edge has a single unambiguous retarget; when several
    /// shapes compete, nothing is chosen, since picking one would depend on
    /// table order.
    sole_forward: FxHashMap<&'a str, Option<&'a HyperResolverEntry>>,
    /// Target hyper-edge ID to every entry that retargets onto it, ordered by
    /// source key so the backward direction is a function of the table.
    backward: BackwardIndex<'a>,
}

impl<'a> FanResolver<'a> {
    /// Index a compiled migration's hyper-edge resolver.
    #[must_use]
    pub fn new(migration: &'a CompiledMigration) -> Self {
        let mut sole_forward: FxHashMap<&'a str, Option<&'a HyperResolverEntry>> =
            FxHashMap::default();
        let mut backward: BackwardIndex<'a> = FxHashMap::default();

        for (key, entry) in &migration.hyper_resolver {
            sole_forward
                .entry(key.0.as_str())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(entry));
            backward
                .entry(entry.0.as_str())
                .or_default()
                .push((key, entry));
        }
        for candidates in backward.values_mut() {
            candidates.sort_unstable_by(|a, b| a.0.cmp(b.0));
        }

        Self {
            table: &migration.hyper_resolver,
            sole_forward,
            backward,
        }
    }

    /// Select the entry that governs a fan carrying `shape`, where
    /// `full_shape` is the fan's shape before any children were pruned.
    ///
    /// `shape` is tried first, since restriction has already dropped the
    /// pruned children; `full_shape` is tried next, so a resolver written
    /// against the unrestricted source still applies; failing both, the
    /// hyper-edge's sole entry applies when it has exactly one.
    #[must_use]
    pub fn resolve(
        &self,
        hyper_edge_id: &str,
        shape: &[Name],
        full_shape: &[Name],
    ) -> Option<&'a HyperResolverEntry> {
        let he = Name::from(hyper_edge_id);
        if let Some(entry) = self.table.get(&(he.clone(), shape.to_vec())) {
            return Some(entry);
        }
        if full_shape != shape
            && let Some(entry) = self.table.get(&(he, full_shape.to_vec()))
        {
            return Some(entry);
        }
        self.sole_forward.get(hyper_edge_id).copied().flatten()
    }

    /// Select the entry that produced a fan now carrying `shape` under the
    /// target hyper-edge `hyper_edge_id`, returning the source hyper-edge ID
    /// alongside it.
    ///
    /// Preference goes to the entry whose label remapping carries its own
    /// shape exactly onto `shape`; where none does, the least entry in source
    /// key order applies, so the answer is a function of the table.
    #[must_use]
    pub fn resolve_backward(
        &self,
        hyper_edge_id: &str,
        shape: &[Name],
    ) -> Option<(&'a Name, &'a HyperResolverEntry)> {
        let candidates = self.backward.get(hyper_edge_id)?;
        let exact = candidates.iter().find(|((_, source_shape), (_, labels))| {
            let image = canonical_label_shape(source_shape.iter().map(|label| {
                labels
                    .get(label)
                    .map_or_else(|| label.as_str(), Name::as_str)
            }));
            image == shape
        });
        let ((source_he, _), entry) = exact.or_else(|| candidates.first())?;
        Some((source_he, entry))
    }
}

/// Reconstruct fans after restriction.
///
/// Fans are taken in `fans` order. A fan survives when its parent and at
/// least one child survive; when the resolver governs its surviving shape it
/// is retargeted and its surviving labels renamed.
///
/// # Errors
///
/// Returns `RestrictError::FanReconstructionFailed` when the renaming sends
/// two surviving children to one label, since the fan could then keep only
/// one of them.
pub fn reconstruct_fans(
    instance: &WInstance,
    surviving: &FxHashSet<u32>,
    _ancestors: &FxHashMap<u32, u32>,
    migration: &CompiledMigration,
    _tgt_schema: &Schema,
) -> Result<Vec<Fan>, RestrictError> {
    let mut result = Vec::new();
    let resolver = FanResolver::new(migration);

    for fan in &instance.fans {
        if !surviving.contains(&fan.parent) {
            continue;
        }

        let mut surviving_children: Vec<(&String, u32)> = fan
            .children
            .iter()
            .filter(|(_, node_id)| surviving.contains(node_id))
            .map(|(label, node_id)| (label, *node_id))
            .collect();
        if surviving_children.is_empty() {
            continue;
        }
        surviving_children.sort_unstable();

        let surviving_shape = canonical_label_shape(surviving_children.iter().map(|(l, _)| l));
        let full_shape = canonical_label_shape(fan.children.keys());
        let entry = resolver.resolve(&fan.hyper_edge_id, &surviving_shape, &full_shape);
        let hyper_edge_id =
            entry.map_or_else(|| fan.hyper_edge_id.clone(), |(he, _)| he.to_string());
        let mut children = HashMap::new();
        for (old_label, node_id) in surviving_children {
            let new_label = entry
                .and_then(|(_, labels)| labels.get(old_label.as_str()))
                .map_or_else(|| old_label.clone(), ToString::to_string);
            if children.contains_key(&new_label) {
                return Err(RestrictError::FanReconstructionFailed {
                    hyper_edge_id,
                    detail: format!("two children are relabelled `{new_label}`"),
                });
            }
            children.insert(new_label, node_id);
        }
        result.push(Fan {
            hyper_edge_id,
            parent: fan.parent,
            children,
        });
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// The tree restrict engine
// ---------------------------------------------------------------------------

/// What the tree restrict synthesized, for tree get to record in its
/// complement: the node id floor it allocated from and the key of every
/// node it synthesized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeSynthesis {
    /// The tree floor: one above every node id of the source's graph form
    /// (tree nodes and fan nodes), saturating at `u32::MAX`.
    pub id_floor: u32,
    /// Each synthesized node, by id, with its key.
    pub synthesized_keys: BTreeMap<u32, crate::view_ref::SynthKey>,
}

/// A path of synthesized elements a restrict emits: the one edge of a
/// contracted pair, or the nodes and edges of an expansion.
pub(crate) enum SynthChain {
    /// A contracted pair resolved to one edge.
    Contract { src: u32, tgt: u32, edge: Edge },
    /// A source edge (a tree arc, by its edge id in the tree's graph form)
    /// expanded into a path.
    Expand {
        arc: crate::ginstance::EdgeId,
        parent: u32,
        child: u32,
        intermediates: Vec<Name>,
        labels: Vec<Edge>,
    },
    /// A contracted pair resolved to a path.
    ContractExpand {
        src: u32,
        tgt: u32,
        intermediates: Vec<Name>,
        labels: Vec<Edge>,
    },
}

/// The most labels an expansion can have: a synthesized key numbers the
/// hops of an expansion with 16 bits, from 0.
pub(crate) const MAX_EXPANSION_LABELS: usize = 1 << 16;

/// Refuse an expansion from the anchor `a` to the anchor `b` whose labels a
/// synthesized key cannot number.
pub(crate) fn check_expansion(a: &Name, b: &Name, labels: &[Edge]) -> Result<(), RestrictError> {
    if labels.len() <= MAX_EXPANSION_LABELS {
        return Ok(());
    }
    Err(RestrictError::ExpansionTooLong {
        src: a.to_string(),
        tgt: b.to_string(),
        hops: labels.len(),
    })
}

impl SynthChain {
    /// The chain of a source edge `arc` from `parent` to `child` expanded,
    /// between the anchors `a` and `b`, into a path.
    ///
    /// # Errors
    ///
    /// [`RestrictError::ExpansionTooLong`] for a path with more labels than
    /// a synthesized key can number.
    pub(crate) fn expand(
        arc: crate::ginstance::EdgeId,
        (parent, child): (u32, u32),
        (a, b): (&Name, &Name),
        intermediates: &[Name],
        labels: &[Edge],
    ) -> Result<Self, RestrictError> {
        check_expansion(a, b, labels)?;
        Ok(Self::Expand {
            arc,
            parent,
            child,
            intermediates: intermediates.to_vec(),
            labels: labels.to_vec(),
        })
    }

    /// The chain of the contracted pair `(src, tgt)` resolved, between the
    /// anchors `a` and `b`, to a path.
    ///
    /// # Errors
    ///
    /// [`RestrictError::ExpansionTooLong`] for a path with more labels than
    /// a synthesized key can number.
    pub(crate) fn contract_expand(
        (src, tgt): (u32, u32),
        (a, b): (&Name, &Name),
        intermediates: &[Name],
        labels: &[Edge],
    ) -> Result<Self, RestrictError> {
        check_expansion(a, b, labels)?;
        Ok(Self::ContractExpand {
            src,
            tgt,
            intermediates: intermediates.to_vec(),
            labels: labels.to_vec(),
        })
    }

    /// The keys of the chain's synthesized nodes, one per intermediate,
    /// numbered by hop from 0 (the constructors keep every hop within the
    /// 16 bits of a key).
    pub(crate) fn node_keys(&self) -> Vec<(crate::view_ref::SynthKey, Name)> {
        use crate::view_ref::SynthKey;
        let (intermediates, key): (&[Name], &dyn Fn(u16) -> SynthKey) = match self {
            Self::Contract { .. } => return Vec::new(),
            Self::Expand {
                arc, intermediates, ..
            } => (intermediates, &|h| SynthKey::Expand {
                source_edge: *arc,
                hop: h,
            }),
            Self::ContractExpand {
                src,
                tgt,
                intermediates,
                ..
            } => (intermediates, &|h| SynthKey::ContractExpand {
                src: *src,
                tgt: *tgt,
                hop: h,
            }),
        };
        intermediates
            .iter()
            .zip(0..=u16::MAX)
            .map(|(anchor, h)| (key(h), anchor.clone()))
            .collect()
    }

    /// The chain's synthesized arcs, each with its key, given the ids
    /// allocated to the keys of [`Self::node_keys`].
    pub(crate) fn arcs(
        &self,
        ids: &BTreeMap<crate::view_ref::SynthKey, u32>,
    ) -> Vec<(crate::view_ref::SynthKey, u32, u32, Edge)> {
        use crate::view_ref::SynthKey;
        let (from, to, labels, key): (u32, u32, &[Edge], &dyn Fn(u16) -> SynthKey) = match self {
            Self::Contract { src, tgt, edge } => {
                return vec![(
                    SynthKey::Contract {
                        src: *src,
                        tgt: *tgt,
                        edge: edge.clone(),
                    },
                    *src,
                    *tgt,
                    edge.clone(),
                )];
            }
            Self::Expand {
                arc,
                parent,
                child,
                labels,
                ..
            } => (*parent, *child, labels, &|h| SynthKey::Expand {
                source_edge: *arc,
                hop: h,
            }),
            Self::ContractExpand {
                src, tgt, labels, ..
            } => (*src, *tgt, labels, &|h| SynthKey::ContractExpand {
                src: *src,
                tgt: *tgt,
                hop: h,
            }),
        };
        let last = labels.len().saturating_sub(1);
        let mut previous = from;
        let mut arcs = Vec::with_capacity(labels.len());
        for ((h, label), hop) in labels.iter().enumerate().zip(0..=u16::MAX) {
            let key = key(hop);
            // Every inner hop's key is a key of `node_keys`, which the
            // caller allocated an id.
            let next = if h == last { to } else { ids[&key] };
            arcs.push((key, previous, next, label.clone()));
            previous = next;
        }
        arcs
    }
}

/// The nodes whose survival predicate is false, among those whose anchor
/// survives, evaluated before any transform and in ascending node id.
fn failing_predicates(
    instance: &WInstance,
    plan: &crate::restrict_plan::RestrictPlan,
    children: &TreeChildren<'_>,
) -> Result<HashSet<u32>, RestrictError> {
    let mut ids: Vec<u32> = instance.nodes.keys().copied().collect();
    ids.sort_unstable();
    let mut failing: HashSet<u32> = HashSet::new();
    for id in ids {
        let node = &instance.nodes[&id];
        if !plan.anchor_survives(&node.anchor)
            || !plan
                .migration()
                .conditional_survival
                .contains_key(&node.anchor)
        {
            continue;
        }
        let ctx = TransformContext::bound_tree(
            Some(plan.source()),
            children,
            id,
            &plan.demand(&node.anchor),
        );
        if !plan.passes_predicate(&node.anchor, &ctx, &node.extra_fields)? {
            failing.insert(id);
        }
    }
    Ok(failing)
}

/// What the tree traversal keeps: the surviving source nodes, the kept arcs
/// with their source index, and the synthesized paths.
struct Traversal {
    surviving: BTreeSet<u32>,
    kept: Vec<(usize, u32, u32, Edge)>,
    chains: Vec<SynthChain>,
}

/// The breadth-first traversal of the tree from its root, deciding which
/// nodes the view keeps and how each is joined to its parent in the view.
fn traverse(
    instance: &WInstance,
    plan: &crate::restrict_plan::RestrictPlan,
    children: &TreeChildren<'_>,
    failing: &HashSet<u32>,
) -> Result<Traversal, RestrictError> {
    let survives = |id: u32| {
        instance
            .nodes
            .get(&id)
            .is_some_and(|n| plan.anchor_survives(&n.anchor) && !failing.contains(&id))
    };
    let image = |id: u32| plan.target_anchor(&instance.nodes[&id].anchor);
    let mut surviving: BTreeSet<u32> = BTreeSet::from([instance.root]);
    let mut kept: Vec<(usize, u32, u32, Edge)> = Vec::new();
    let mut chains: Vec<SynthChain> = Vec::new();
    let mut queue: VecDeque<(u32, Option<u32>)> = VecDeque::from([(instance.root, None)]);
    while let Some((current, ancestor)) = queue.pop_front() {
        let current_survives = surviving.contains(&current);
        let child_ancestor = if current_survives {
            Some(current)
        } else {
            ancestor
        };
        for &index in children
            .by_parent
            .get(&current)
            .map_or(&[][..], Vec::as_slice)
        {
            let (parent, child, ref label) = instance.arcs[index];
            if !instance.nodes.contains_key(&child) || plan.severs(label) {
                // The subtree under a severed arc goes with it.
                continue;
            }
            if survives(child) {
                if current_survives {
                    match plan.edge_image.fate(label) {
                        None => {
                            return Err(RestrictError::IncoherentEdgeImage {
                                source_edge: Box::new(label.clone()),
                                image: Box::new(label.clone()),
                            });
                        }
                        Some(crate::restrict_plan::EdgeFate::Keep(edge)) => {
                            kept.push((index, parent, child, edge.clone()));
                        }
                        Some(crate::restrict_plan::EdgeFate::Expand {
                            intermediates,
                            labels,
                        }) => chains.push(SynthChain::expand(
                            crate::ginstance::EdgeId(u32::try_from(index).map_err(|_| {
                                RestrictError::IdsExhausted {
                                    kind: crate::segment::IdKind::Edge,
                                }
                            })?),
                            (parent, child),
                            (image(parent), image(child)),
                            intermediates,
                            labels,
                        )?),
                        // The subtree under a dropped arc goes with it.
                        Some(crate::restrict_plan::EdgeFate::Drop) => continue,
                        Some(crate::restrict_plan::EdgeFate::Unresolved(reason)) => {
                            return Err(plan.unresolved(image(parent), image(child), *reason));
                        }
                    }
                } else {
                    let Some(source) = child_ancestor else {
                        return Err(RestrictError::RootPruned);
                    };
                    chains.push(contracted_chain(instance, plan, source, child)?);
                }
                surviving.insert(child);
            }
            queue.push_back((child, child_ancestor));
        }
    }
    Ok(Traversal {
        surviving,
        kept,
        chains,
    })
}

/// Refuse a view in which one node holds the images of two or more distinct
/// source edges on one named target edge.
///
/// A named edge is a field projection, single-valued per parent; the item
/// slot of a collection is anonymous. An edge map that sends two sibling
/// fields to one named edge, or a contraction that joins a flattened nested
/// field to a parent already holding that field directly, would give the
/// parent two values for one field, so the restrict refuses. Every arc of
/// the view leaving a surviving node is counted under the source edge it
/// comes from: a kept arc or the first hop of an expansion under the
/// source edge it realizes, and a contracted arc (or the first hop of a
/// contracted path) under the source edge entering the contracted child.
/// Arcs of one source edge keep the multiplicity they had in the source. The
/// first offending `(parent, edge)` in ascending order is reported, with the
/// number of arcs landing on it.
fn refuse_merged_fields(
    instance: &WInstance,
    kept: &[(usize, u32, u32, Edge)],
    chains: &[SynthChain],
) -> Result<(), RestrictError> {
    let entering: HashMap<u32, &Edge> = instance
        .arcs
        .iter()
        .map(|(_, child, edge)| (*child, edge))
        .collect();
    let mut images: Vec<(u32, &Edge, &Edge)> = Vec::with_capacity(kept.len() + chains.len());
    for (index, parent, _, edge) in kept {
        images.push((*parent, edge, &instance.arcs[*index].2));
    }
    for chain in chains {
        let (parent, first, source) = match chain {
            SynthChain::Expand {
                arc,
                parent,
                labels,
                ..
            } => (
                *parent,
                labels.first(),
                usize::try_from(arc.0)
                    .ok()
                    .and_then(|i| instance.arcs.get(i))
                    .map(|arc| &arc.2),
            ),
            SynthChain::Contract { src, tgt, edge } => {
                (*src, Some(edge), entering.get(tgt).copied())
            }
            SynthChain::ContractExpand {
                src, tgt, labels, ..
            } => (*src, labels.first(), entering.get(tgt).copied()),
        };
        if let (Some(first), Some(source)) = (first, source) {
            images.push((parent, first, source));
        }
    }
    let mut landing: BTreeMap<(u32, &Edge), (usize, BTreeSet<&Edge>)> = BTreeMap::new();
    for (parent, edge, source) in images {
        if edge.name.is_some() {
            let entry = landing.entry((parent, edge)).or_default();
            entry.0 += 1;
            entry.1.insert(source);
        }
    }
    match landing
        .into_iter()
        .find(|(_, (_, sources))| sources.len() > 1)
    {
        Some(((parent, edge), (count, _))) => Err(RestrictError::MultipleArcsOnSingleValuedEdge {
            parent,
            edge: Box::new(edge.clone()),
            count,
        }),
        None => Ok(()),
    }
}

/// A field of a tree node that one child of the node holds, as a run of the
/// node's value transforms leaves it: the coordinate `(parent, key)`, with
/// the child whose column the key names.
#[derive(Clone, Debug)]
pub struct ChildField<'p> {
    /// The node whose transforms ran.
    pub parent: u32,
    /// The key, which names the child's column.
    pub key: String,
    /// The child.
    pub child: u32,
    /// What the run made of the field.
    pub result: ChildFieldResult,
    /// The operations that made a [`Written`](ChildFieldResult::Written) or
    /// [`OnParent`](ChildFieldResult::OnParent) result out of the child's
    /// value, in order, from the one that read it on: every `ApplyExpr` on
    /// the key and, in a run of [`TreeRuns`], every `ComputeField` with an
    /// inverse that computes the key from its own value. Empty when the
    /// result is not made of the child's value.
    pub rewrites: Vec<&'p FieldTransform>,
    /// In a run of [`TreeRuns`], every operation with an inverse that ran on
    /// the key, in order, whether or not the result is made of the child's
    /// value.
    pub inverted: Vec<&'p FieldTransform>,
}

/// What a run of a node's value transforms makes of a field one of the
/// node's children holds.
#[derive(Clone, Debug)]
pub enum ChildFieldResult {
    /// The value is written onto the child, which holds a scalar.
    Written(Value),
    /// The value is left among the node's own fields, where it shadows the
    /// child.
    OnParent(Value),
    /// Neither: the result was renamed or dropped, and the child alone shows
    /// the field.
    Passed,
}

/// Take off `node`, a node the value transforms of `parent` have run on, the
/// values they rewrote from a child scalar, and report what they made of
/// each field that an `ApplyExpr` ran on and one child holds.
///
/// A value rewritten from a child whose column the key names and whose value
/// is a present scalar lives on that child, not in the parent's fields, so
/// it is written there ([`write_back_to_children`]) and the node keeps no
/// second value for it. A key whose child holds no scalar stays a field of
/// the node.
fn take_child_fields<'p>(
    node: &mut Node,
    children: &TreeChildren<'_>,
    parent: u32,
    track: KeyTrack<'p>,
) -> Vec<ChildField<'p>> {
    let KeyTrack {
        on_child,
        mut rewrites,
        rewritten: mut keys,
        mut inverted,
        ..
    } = track;
    keys.extend(rewrites.keys().cloned());
    keys.extend(inverted.keys().cloned());
    if keys.is_empty() {
        return Vec::new();
    }
    let candidates = children.children_of(parent);
    let mut fields = Vec::with_capacity(keys.len());
    for key in keys {
        let mut named = candidates.iter().filter(|child| child.column() == key);
        let (Some(child), None) = (named.next(), named.next()) else {
            continue;
        };
        let scalar = matches!(
            children.presence(child.target),
            Some(crate::value::FieldPresence::Present(_))
        );
        let rewrites = rewrites.remove(&key).unwrap_or_default();
        let result = match node.extra_fields.get(&key).cloned() {
            None => ChildFieldResult::Passed,
            Some(value) if scalar && on_child.contains(&key) => {
                node.extra_fields.remove(&key);
                ChildFieldResult::Written(value)
            }
            Some(value) => ChildFieldResult::OnParent(value),
        };
        fields.push(ChildField {
            parent,
            child: child.target,
            result,
            rewrites,
            inverted: inverted.remove(&key).unwrap_or_default(),
            key,
        });
    }
    fields
}

/// Write each computed attribute value onto its child, when that child is
/// in the view. A child the restrict dropped takes nothing: its value is
/// gone from the view with it.
fn write_back_to_children(nodes: &mut HashMap<u32, Node>, fields: &[ChildField<'_>]) {
    for field in fields {
        if let ChildFieldResult::Written(value) = &field.result
            && let Some(node) = nodes.get_mut(&field.child)
        {
            node.value = Some(crate::value::FieldPresence::Present(value.clone()));
        }
    }
}

/// The node `id` of `instance` as the plan's transforms leave it, under its
/// target anchor, with what they made of the fields its children hold.
fn transformed_tree_node<'p>(
    instance: &WInstance,
    plan: &'p crate::restrict_plan::RestrictPlan,
    children: &TreeChildren<'_>,
    id: u32,
) -> Result<(Node, Vec<ChildField<'p>>), RestrictError> {
    let source = &instance.nodes[&id];
    let mut node = source.clone();
    node.anchor.clone_from(plan.target_anchor(&source.anchor));
    if plan.program(&source.anchor).is_empty() {
        return Ok((node, Vec::new()));
    }
    let ctx = TransformContext::bound_tree(
        Some(plan.source()),
        children,
        id,
        &plan.demand(&source.anchor),
    );
    let mut track = KeyTrack::default();
    plan.transform_tracked(&mut node, &source.anchor, &ctx, false, &mut track, None)?;
    let fields = take_child_fields(&mut node, children, id, track);
    Ok((node, fields))
}

/// Runs of the value transforms of a tree's nodes, with the tree's arcs
/// indexed once for all of them.
pub struct TreeRuns<'t, 'p> {
    plan: &'p crate::restrict_plan::RestrictPlan,
    children: TreeChildren<'t>,
    outside: Option<&'t crate::element_ops::OutsideTree<'t>>,
}

/// One run of a node's value transforms.
#[derive(Debug, Default)]
pub struct NodeRun<'p> {
    /// The operations that executed, in order, as
    /// [`apply_field_transforms_traced`] reports them.
    pub operations: Vec<FieldTransform>,
    /// The node's fields as the transforms left them, before the coercion to
    /// declared columns and with the values taken from children in place.
    pub fields: HashMap<String, Value>,
    /// The node's own value as the transforms left it.
    pub value: Option<crate::value::FieldPresence>,
    /// The node's fields in the view.
    pub shown: HashMap<String, Value>,
    /// What the run made of each field that one child holds and that an
    /// `ApplyExpr` ran on, or a `ComputeField` with an inverse computed from
    /// its own value, in ascending key.
    pub child_fields: Vec<ChildField<'p>>,
    /// The keys on which an `ApplyExpr` did not evaluate.
    pub failing: BTreeSet<String>,
    /// The branch each case evaluated at the node's own fields selected, in
    /// evaluation order.
    pub case_choices: Vec<CaseChoice>,
    /// Why the run ended before its last operation, if it did.
    pub error: Option<RestrictError>,
}

impl<'t, 'p> TreeRuns<'t, 'p> {
    /// The runs of `plan`'s transforms on the nodes of `instance`.
    #[must_use]
    pub fn new(instance: &'t WInstance, plan: &'p crate::restrict_plan::RestrictPlan) -> Self {
        Self {
            plan,
            children: TreeChildren::new(instance),
            outside: None,
        }
    }

    /// The runs of `plan`'s transforms on the nodes of `instance`, a subtree
    /// of `outside`, with the graph builtins reading `outside` where they
    /// name a node `instance` does not hold, and the arcs out of it.
    #[must_use]
    pub fn with_outside(
        instance: &'t WInstance,
        outside: &'t crate::element_ops::OutsideTree<'t>,
        plan: &'p crate::restrict_plan::RestrictPlan,
    ) -> Self {
        Self {
            outside: Some(outside),
            ..Self::new(instance, plan)
        }
    }

    /// The run of the transforms of node `id` (no operation for a node the
    /// tree does not hold), without regard to whether the node survives.
    ///
    /// An `ApplyExpr` that does not evaluate on a value a child holds is
    /// listed in [`NodeRun::failing`], counts as having run and leaves the
    /// value as it is. Any other operation that fails ends the run with its
    /// error, located at the node, and the rest of the result is what the
    /// run left so far.
    #[must_use]
    pub fn run(&self, id: u32) -> NodeRun<'p> {
        let instance = self.children.tree();
        let Some(source) = instance.nodes.get(&id) else {
            return NodeRun::default();
        };
        if self.plan.program(&source.anchor).is_empty() {
            return NodeRun {
                fields: source.extra_fields.clone(),
                value: source.value.clone(),
                shown: source.extra_fields.clone(),
                ..NodeRun::default()
            };
        }
        let mut node = source.clone();
        node.anchor
            .clone_from(self.plan.target_anchor(&source.anchor));
        let mut ctx = TransformContext::bound_tree(
            Some(self.plan.source()),
            &self.children,
            id,
            &self.plan.demand(&source.anchor),
        );
        ctx.outside = self.outside;
        let mut track = KeyTrack {
            failing: Some(BTreeSet::new()),
            ..KeyTrack::default()
        };
        let mut ran = TransformTrace::default();
        let outcome = self.plan.transform_tracked(
            &mut node,
            &source.anchor,
            &ctx,
            false,
            &mut track,
            Some(&mut ran),
        );
        let failing = track.failing.take().unwrap_or_default();
        let case_choices = std::mem::take(&mut track.choices);
        let fields = ran.fields.unwrap_or_else(|| node.extra_fields.clone());
        let child_fields = take_child_fields(&mut node, &self.children, id, track);
        NodeRun {
            operations: ran.operations,
            fields,
            value: node.value,
            shown: node.extra_fields,
            child_fields,
            failing,
            case_choices,
            error: outcome.err().map(|error| error.at(0, id, 0)),
        }
    }
}

/// The path joining a surviving node to its nearest surviving ancestor
/// across dropped nodes: the plan's resolution of their anchors.
fn contracted_chain(
    instance: &WInstance,
    plan: &crate::restrict_plan::RestrictPlan,
    source: u32,
    child: u32,
) -> Result<SynthChain, RestrictError> {
    let source_anchor = &instance.nodes[&source].anchor;
    let child_anchor = &instance.nodes[&child].anchor;
    let Some(pair) = plan.contraction.pair(source_anchor, child_anchor) else {
        return Err(RestrictError::NoEdgeFound {
            src: plan.target_anchor(source_anchor).to_string(),
            tgt: plan.target_anchor(child_anchor).to_string(),
        });
    };
    match &pair.resolution {
        crate::contraction_plan::PairResolution::Label(edge) => Ok(SynthChain::Contract {
            src: source,
            tgt: child,
            edge: edge.clone(),
        }),
        crate::contraction_plan::PairResolution::Expand {
            intermediates,
            labels,
        } => SynthChain::contract_expand(
            (source, child),
            (&pair.target.0, &pair.target.1),
            intermediates,
            labels,
        ),
        crate::contraction_plan::PairResolution::Unresolved(reason) => {
            Err(plan.unresolved(&pair.target.0, &pair.target.1, *reason))
        }
    }
}

/// The restrict of a W-type instance along a compiled plan: the single tree
/// engine.
///
/// The plan's precondition is the caller's: this function validates
/// nothing, so the instance should be valid against the plan's source
/// schema ([`wtype_restrict`] validates both boundaries). The result is
/// the view and what the restrict synthesized ([`TreeSynthesis`]).
///
/// A node survives when its anchor's image under the vertex map is a
/// surviving vertex and its vertex's survival predicate, evaluated over its
/// original fields and children, is `Bool(true)` (a predicate that does not
/// yield a boolean is refused). The root must survive. A surviving child of
/// a surviving parent travels along its arc's fate in the plan's
/// [`EdgeImage`](crate::EdgeImage): kept, relabelled; expanded into a path
/// of synthesized nodes; or dropped together with its subtree. A surviving
/// node whose parent does not survive is joined to its nearest surviving
/// ancestor by the plan's resolution of their pair: one edge, or a path. An
/// arc of a severed edge is dropped together with its subtree, whichever of
/// its endpoints survive. A surviving node is re-anchored and transformed as every engine transforms
/// (value transforms, then the coercion of the columns they write when the
/// plan has a cell layer; trees apply no cell fates, since a tree's columns
/// are child nodes). Fans are rebuilt over the survivors.
///
/// Synthesized nodes take ids from the tree floor (one above every node of
/// the tree's graph form, fan nodes included) in ascending key order, never
/// `u32::MAX`. Each parent's arcs are its kept arcs in source arc order,
/// then its synthesized first hops in ascending key, which is the order the
/// graph view lists the same out-edges.
///
/// # Errors
///
/// In this order: [`RestrictError::RootPruned`] when the root's anchor does
/// not survive; the refusals of survival predicates, in ascending node id,
/// and `RootPruned` when the root's predicate is false;
/// [`RestrictError::IncoherentEdgeImage`] for an arc whose label is no
/// source schema edge, [`RestrictError::NoEdgeFound`] or
/// [`RestrictError::AmbiguousEdge`] for an unresolved arc or contracted
/// pair, in traversal order;
/// [`RestrictError::MultipleArcsOnSingleValuedEdge`] when arcs from two
/// distinct source edges, kept, expanded or contracted, land under one
/// parent on one named target edge;
/// [`RestrictError::IdsExhausted`] when the synthesized nodes do not fit
/// below `u32::MAX`; and the errors of the transforms, in ascending node id.
pub fn wtype_restrict_with_plan(
    instance: &WInstance,
    plan: &crate::restrict_plan::RestrictPlan,
) -> Result<(WInstance, TreeSynthesis), RestrictError> {
    wtype_restrict_with_child_fields(instance, plan).map(|(view, synthesis, _)| (view, synthesis))
}

/// [`wtype_restrict_with_plan`], with what the transforms of each surviving
/// node made of the fields that an `ApplyExpr` ran on and one child of the
/// node holds, in ascending node id and key.
///
/// # Errors
///
/// As [`wtype_restrict_with_plan`].
pub fn wtype_restrict_with_child_fields<'p>(
    instance: &WInstance,
    plan: &'p crate::restrict_plan::RestrictPlan,
) -> Result<(WInstance, TreeSynthesis, Vec<ChildField<'p>>), RestrictError> {
    use crate::view_ref::SynthKey;

    let migration = plan.migration();
    let root = instance
        .nodes
        .get(&instance.root)
        .ok_or(RestrictError::RootPruned)?;
    if !plan.anchor_survives(&root.anchor) {
        return Err(RestrictError::RootPruned);
    }
    let children = TreeChildren::new(instance);
    let failing = failing_predicates(instance, plan, &children)?;
    if failing.contains(&instance.root) {
        return Err(RestrictError::RootPruned);
    }
    let Traversal {
        surviving,
        mut kept,
        chains,
    } = traverse(instance, plan, &children, &failing)?;
    refuse_merged_fields(instance, &kept, &chains)?;

    // Synthesized node ids, in ascending key order from the tree floor.
    let id_floor = crate::complement::tree_id_floor(instance).unwrap_or(u32::MAX);
    let mut synthesized_anchors: BTreeMap<SynthKey, Name> = BTreeMap::new();
    for chain in &chains {
        synthesized_anchors.extend(chain.node_keys());
    }
    let synthesized_ids = crate::restrict_plan::allocate_synthesized(
        synthesized_anchors.keys().cloned(),
        id_floor,
        crate::segment::IdKind::Node,
    )?;

    // The surviving nodes, re-anchored and transformed, in ascending id.
    let mut new_nodes: HashMap<u32, Node> = HashMap::with_capacity(surviving.len());
    let mut child_fields = Vec::new();
    for &id in &surviving {
        let (node, fields) = transformed_tree_node(instance, plan, &children, id)?;
        child_fields.extend(fields);
        new_nodes.insert(id, node);
    }
    write_back_to_children(&mut new_nodes, &child_fields);
    let mut synthesized_keys = BTreeMap::new();
    for (key, anchor) in &synthesized_anchors {
        let id = synthesized_ids[key];
        new_nodes.insert(id, Node::new(id, anchor.clone()));
        synthesized_keys.insert(id, key.clone());
    }

    // Kept arcs in source arc order, then synthesized arcs in key order.
    kept.sort_unstable_by_key(|(index, ..)| *index);
    let mut synthesized_arcs = Vec::new();
    for chain in &chains {
        synthesized_arcs.extend(chain.arcs(&synthesized_ids));
    }
    synthesized_arcs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let new_arcs: Vec<(u32, u32, Edge)> = kept
        .into_iter()
        .map(|(_, p, c, e)| (p, c, e))
        .chain(synthesized_arcs.into_iter().map(|(_, p, c, e)| (p, c, e)))
        .collect();

    let surviving_fx: FxHashSet<u32> = surviving.iter().copied().collect();
    let new_fans = reconstruct_fans(
        instance,
        &surviving_fx,
        &FxHashMap::default(),
        migration,
        plan.target(),
    )?;
    let new_schema_root = plan.target_anchor(&instance.schema_root).clone();
    Ok((
        WInstance::new(
            new_nodes,
            new_arcs,
            new_fans,
            instance.root,
            new_schema_root,
        ),
        TreeSynthesis {
            id_floor,
            synthesized_keys,
        },
        child_fields,
    ))
}

/// The restrict of a W-type instance from `src_schema` to `tgt_schema`
/// along `migration`, validating both boundaries, with what it
/// synthesized.
///
/// The input is validated against the source schema under
/// `protocols.src`; a report that does not pass is
/// [`RestrictError::Validation`] on the input side, and nothing is compiled
/// or run. Otherwise the plan is compiled with the protocols
/// ([`RestrictPlan::compile_with_protocols`]), the engine
/// ([`wtype_restrict_with_plan`]) runs, and the output is validated
/// against the target schema under `protocols.tgt`; a report that does not
/// pass is `Validation` on the output side. So a valid input yields the
/// plan's compilation error, the engine's error, an output-side failure, or
/// an output that validates.
///
/// [`RestrictPlan::compile_with_protocols`]: crate::RestrictPlan::compile_with_protocols
///
/// # Errors
///
/// As stated above.
pub fn wtype_restrict_with_synthesis(
    instance: &WInstance,
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    protocols: crate::restrict_boundary::BoundaryProtocols<'_>,
) -> Result<(WInstance, TreeSynthesis), RestrictError> {
    use crate::restrict_boundary::{
        BoundarySide, boundary_plan, output_plan, require_passed, unlimited,
    };
    let (budget, external) = unlimited();
    let src_plan = boundary_plan(src_schema, protocols.src);
    require_passed(
        src_plan.validate_tree(instance, &budget, &external),
        BoundarySide::Input,
    )?;
    let plan = crate::restrict_plan::RestrictPlan::compile_with_protocols(
        src_schema, tgt_schema, migration, protocols,
    )?;
    let restricted = wtype_restrict_with_plan(instance, &plan)?;
    let tgt_plan = output_plan(&src_plan, tgt_schema, &plan.tgt_schema, protocols);
    require_passed(
        tgt_plan.validate_tree(&restricted.0, &budget, &external),
        BoundarySide::Output,
    )?;
    Ok(restricted)
}

/// The restrict of a W-type instance, validating both boundaries: the
/// first projection of [`wtype_restrict_with_synthesis`].
///
/// # Errors
///
/// As [`wtype_restrict_with_synthesis`].
pub fn wtype_restrict(
    instance: &WInstance,
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    protocols: crate::restrict_boundary::BoundaryProtocols<'_>,
) -> Result<WInstance, RestrictError> {
    wtype_restrict_with_synthesis(instance, src_schema, tgt_schema, migration, protocols)
        .map(|(view, _)| view)
}

/// [`wtype_restrict_with_synthesis`] over plans compiled already: the input
/// validated by `src_plan`, the engine run on `plan`, the output validated
/// by `tgt_plan`.
///
/// With the plans the schema-taking function compiles, it returns what that
/// function returns.
///
/// # Errors
///
/// [`RestrictError::PlanSchemaMismatch`] before anything runs, on the input
/// side when `src_plan` was compiled for another schema than `plan`'s
/// source and then on the output side for `tgt_plan` and `plan`'s target;
/// otherwise as [`wtype_restrict_with_synthesis`] after compilation.
pub fn wtype_restrict_validated(
    instance: &WInstance,
    src_plan: &crate::validation::ValidationPlan,
    tgt_plan: &crate::validation::ValidationPlan,
    plan: &crate::restrict_plan::RestrictPlan,
) -> Result<(WInstance, TreeSynthesis), RestrictError> {
    use crate::restrict_boundary::{BoundarySide, require_passed, require_schema, unlimited};
    require_schema(src_plan, &plan.src_schema, BoundarySide::Input)?;
    require_schema(tgt_plan, &plan.tgt_schema, BoundarySide::Output)?;
    let (budget, external) = unlimited();
    require_passed(
        src_plan.validate_tree(instance, &budget, &external),
        BoundarySide::Input,
    )?;
    let restricted = wtype_restrict_with_plan(instance, plan)?;
    require_passed(
        tgt_plan.validate_tree(&restricted.0, &budget, &external),
        BoundarySide::Output,
    )?;
    Ok(restricted)
}

/// Resolve the image of a direct source arc by complete edge identity.
///
/// `edge_remap` is the explicit source-to-target map. An unchanged label and
/// kind may also carry across remapped endpoint vertices. The legacy
/// endpoint resolver is consulted only when the source endpoint pair has one
/// edge; with parallel source edges it cannot identify which edge it maps.
pub(crate) fn direct_source_edge_image(
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    parent_anchor: &Name,
    child_anchor: &Name,
    source_edge: &Edge,
) -> Option<Edge> {
    if migration.severed.contains(source_edge) {
        return None;
    }
    if let Some(mapped) = migration.edge_remap.get(source_edge) {
        return Some(mapped.clone());
    }

    if let Some(carried) = tgt_schema
        .edges_between(parent_anchor.as_str(), child_anchor.as_str())
        .iter()
        .find(|candidate| candidate.kind == source_edge.kind && candidate.name == source_edge.name)
    {
        return Some(carried.clone());
    }

    if src_schema
        .edges_between(source_edge.src.as_str(), source_edge.tgt.as_str())
        .iter()
        .filter(|edge| !migration.severed.contains(*edge))
        .count()
        == 1
    {
        for ((src, tgt), resolved) in &migration.resolver {
            if src == parent_anchor && tgt == child_anchor {
                return Some(resolved.clone());
            }
        }
    }

    None
}

// ---------------------------------------------------------------------------
// Value-level field transforms
// ---------------------------------------------------------------------------

/// Apply a sequence of field transforms to a node's `extra_fields`.
///
/// Called by every restrict engine after an element survives and its anchor
/// is remapped. Operations are applied in order.
///
/// Expressions read the node's `extra_fields` and the children bound in
/// `ctx` (the dependent-sum projection of the fiber over the vertex in the
/// Grothendieck fibration); `extra_fields` override children on a name
/// collision, since they may hold values an earlier transform of the same
/// sequence wrote. Before an expression is evaluated it is refused when it
/// reads a repeated child, a structural child that is no tree, or a value
/// with no expression literal (see [`TransformContext`]); only the names it
/// reads are converted.
///
/// Computed fields (via `ComputeField`) are derived data in the sense of
/// dependent projections: they are functionally determined by the source
/// fiber data. The `CoercionClass` on each `ComputeField` classifies the
/// round-trip behavior:
/// - `Iso`: the computation is invertible; `PutGet` holds for
///   modifications to the computed field (via the `inverse` expression).
/// - `Opaque`: no inverse exists; the complement stores the entire
///   original value. Modifications to the computed field in the view
///   are not independently round-trippable. This is analogous to SQL
///   computed columns or database views with derived columns. `PutGet`
///   holds for the independent (non-derived) components of the view,
///   and derived components are re-computed deterministically.
///
/// # Errors
///
/// Returns [`RestrictError::FieldTransformFailed`] if a transform's
/// expression fails to evaluate. A failed transform is reported rather
/// than skipped: leaving the field untouched makes a broken lens
/// indistinguishable from one that ran and changed nothing. Returns
/// [`RestrictError::AmbiguousChildField`],
/// [`RestrictError::StructuralChildNotATree`] or
/// [`RestrictError::ValueNotExpressible`] for an expression refused before
/// evaluation.
pub fn apply_field_transforms(
    node: &mut Node,
    transforms: &[FieldTransform],
    ctx: &TransformContext<'_>,
) -> Result<(), RestrictError> {
    apply_transforms_tracked(node, transforms, ctx, &mut KeyTrack::default())
}

/// Apply transforms and return the operations that executed, in forward order.
///
/// Selected `Case` branches and empty paths are flattened. Defaults whose
/// field already exists and renames whose source is absent are omitted;
/// erasures remain even when the erased field was absent. An expression
/// that writes an equal value still executes. Own-value applications keep
/// their `ApplyExpr` representation, distinct from ordinary fields named
/// `__value__`. This opt-in trace allocates no intermediate node snapshots.
///
/// # Errors
///
/// Returns the same evaluation errors as [`apply_field_transforms`].
pub fn apply_field_transforms_traced(
    node: &mut Node,
    transforms: &[FieldTransform],
    ctx: &TransformContext<'_>,
) -> Result<Vec<FieldTransform>, RestrictError> {
    apply_field_transforms_chosen(node, transforms, ctx).map(|(trace, _)| trace)
}

/// Apply transforms and return the operations that executed, as
/// [`apply_field_transforms_traced`] does, with the branch each case
/// evaluated at the node's own fields selected, in evaluation order.
///
/// # Errors
///
/// Returns the same evaluation errors as [`apply_field_transforms`].
pub fn apply_field_transforms_chosen(
    node: &mut Node,
    transforms: &[FieldTransform],
    ctx: &TransformContext<'_>,
) -> Result<(Vec<FieldTransform>, Vec<CaseChoice>), RestrictError> {
    let mut executed = Vec::new();
    let mut written = KeyTrack::default();
    apply_transforms_observed(node, transforms, ctx, &mut written, Some(&mut executed))?;
    Ok((executed, written.choices))
}

/// The keys of a node's `extra_fields` that a run of transforms wrote: the keys the run's coercion
/// to the target columns' specs must visit. A key a value moves onto takes the written state of the
/// key the value left, so a value renamed after it was written is still coerced under its new name,
/// and a rename itself writes its new key. The empty track (`KeyTrack::default()`) is that of a run
/// that touched no key.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyTrack<'t> {
    /// The keys a transform wrote.
    pub(crate) written: BTreeSet<String>,
    /// The written keys whose value an `ApplyExpr` read from a child the
    /// key names, not from the node's own fields: the attribute lives on
    /// that child, so the engine writes the result back there rather than
    /// leave it as a second value for the field on the node.
    pub(crate) on_child: BTreeSet<String>,
    /// The operations that made the value of a key out of the value of the
    /// child the key names, in order, while it is still under that key.
    pub(crate) rewrites: BTreeMap<String, Vec<&'t FieldTransform>>,
    /// Every key an `ApplyExpr` ran on.
    pub(crate) rewritten: BTreeSet<String>,
    /// In a run that passes over failures, every operation with an inverse
    /// that ran on a key, in order.
    pub(crate) inverted: BTreeMap<String, Vec<&'t FieldTransform>>,
    /// The keys on which an `ApplyExpr` of a value a child holds did not
    /// evaluate, when the run passes over such an operation; `None` when the
    /// operation's error ends the run.
    pub(crate) failing: Option<BTreeSet<String>>,
    /// The branch each case evaluated at the record's own fields selected,
    /// in evaluation order: [`CaseChoice`].
    pub(crate) choices: Vec<CaseChoice>,
}

/// The branch a case selected in a run: the index of the first branch whose
/// predicate held, or `None` when no predicate held.
pub type CaseChoice = Option<usize>;

/// What a traced run records: the operations that executed, in order, and
/// the fields they left, before any coercion to declared columns.
#[derive(Clone, Debug, Default)]
pub(crate) struct TransformTrace {
    pub(crate) operations: Vec<FieldTransform>,
    pub(crate) fields: Option<HashMap<String, Value>>,
}

/// A key's state taken off a [`KeyTrack`] when its value moves: whether a
/// transform wrote it.
#[derive(Clone, Copy)]
pub(crate) struct KeyState {
    written: bool,
}

impl<'t> KeyTrack<'t> {
    /// Take the state of `key`, whose value is leaving it: afterwards the
    /// key is unwritten.
    pub(crate) fn take(&mut self, key: &str) -> KeyState {
        self.forget_child(key);
        KeyState {
            written: self.written.remove(key),
        }
    }

    /// Put a taken state on `to`, whose value is now the one the state was
    /// taken with, replacing what `to` held.
    pub(crate) fn put(&mut self, to: &str, state: KeyState) {
        self.forget_child(to);
        if state.written {
            self.written.insert(to.to_owned());
        } else {
            self.written.remove(to);
        }
    }

    /// The key `from` was moved to `to`, replacing what `to` held.
    fn moved(&mut self, from: &str, to: &str) {
        let state = self.take(from);
        self.put(to, state);
    }

    /// The key was removed.
    pub(crate) fn removed(&mut self, key: &str) {
        self.written.remove(key);
        self.forget_child(key);
    }

    /// Note `operation`, which ran on `key`, when it has an inverse and the
    /// run passes over failures.
    fn ran_with_inverse(&mut self, key: &str, operation: &'t FieldTransform) {
        let inverse = matches!(
            operation,
            FieldTransform::ApplyExpr {
                inverse: Some(_),
                ..
            } | FieldTransform::ComputeField {
                inverse: Some(_),
                ..
            }
        );
        if inverse && self.failing.is_some() {
            self.inverted
                .entry(key.to_owned())
                .or_default()
                .push(operation);
        }
    }

    /// The value under `key` is no longer made of the value of a child.
    fn forget_child(&mut self, key: &str) {
        self.on_child.remove(key);
        self.rewrites.remove(key);
    }

    /// The key was written: with a fresh value, or changed in place. The
    /// value is the node's own field from here on.
    fn wrote(&mut self, key: &str) {
        self.written.insert(key.to_owned());
        self.forget_child(key);
    }

    /// The key was written by `computation`, with a value that becomes the
    /// node's own field. `reads` is the one name the expression reads, when
    /// it has an inverse and reads one name, and `from_child` says that the
    /// node had no field of that name. A computation of a key from its own
    /// value keeps what its value was made of.
    fn computed(
        &mut self,
        key: &str,
        computation: &'t FieldTransform,
        reads: Option<&str>,
        from_child: bool,
    ) {
        let mut rewrites = self.rewrites.remove(key);
        self.wrote(key);
        self.ran_with_inverse(key, computation);
        if reads != Some(key) {
            return;
        }
        if from_child {
            rewrites = Some(Vec::new());
        }
        if let Some(mut rewrites) = rewrites {
            rewrites.push(computation);
            self.rewrites.insert(key.to_owned(), rewrites);
        }
    }

    /// The key was rewritten in place by `rewrite`, an expression over its
    /// own value, which `from_child` says was read from the child the key
    /// names. A key already living on its child stays there.
    fn rewrote(&mut self, key: &str, rewrite: &'t FieldTransform, from_child: bool) {
        self.written.insert(key.to_owned());
        self.rewritten.insert(key.to_owned());
        self.ran_with_inverse(key, rewrite);
        if from_child {
            self.on_child.insert(key.to_owned());
            self.rewrites.insert(key.to_owned(), vec![rewrite]);
        } else if let Some(rewrites) = self.rewrites.get_mut(key) {
            rewrites.push(rewrite);
        }
    }

    /// Pass over an `ApplyExpr` on `key` that failed with `error`, its
    /// rewritten value being one a child holds: the value stays as it is and
    /// the operation counts as having run.
    ///
    /// # Errors
    ///
    /// `error`, when the run does not pass over it: the operation does not
    /// rewrite a value a child holds, the value could not be read, or the
    /// run ends at the first error.
    fn pass_over(
        &mut self,
        node: &mut Node,
        key: &str,
        rewrite: &'t FieldTransform,
        ctx: &TransformContext<'_>,
        error: RestrictError,
    ) -> Result<(), RestrictError> {
        let from_child = !node.extra_fields.contains_key(key);
        let held = match (from_child, ctx.child_values.get(key)) {
            (true, Some(value)) => Some(value),
            (true, None) => return Err(error),
            (false, _) => None,
        };
        let Some(failing) = self.failing.as_mut().filter(|_| {
            (from_child || self.rewrites.contains_key(key))
                && matches!(
                    error,
                    RestrictError::FieldTransformFailed { .. }
                        | RestrictError::ValueNotExpressible { .. }
                )
        }) else {
            return Err(error);
        };
        failing.insert(key.to_owned());
        if let Some(value) = held {
            node.extra_fields.insert(key.to_owned(), value.clone());
        }
        self.rewrote(key, rewrite, from_child);
        Ok(())
    }

    /// Only the keys in `keys` were kept.
    fn kept(&mut self, keys: &HashSet<&str>) {
        self.written.retain(|k| keys.contains(k.as_str()));
        self.on_child.retain(|k| keys.contains(k.as_str()));
        self.rewrites.retain(|k, _| keys.contains(k.as_str()));
    }
}

/// [`apply_field_transforms`], recording in `track` what each transform
/// did to the node's keys.
pub(crate) fn apply_transforms_tracked<'t>(
    node: &mut Node,
    transforms: &'t [FieldTransform],
    ctx: &TransformContext<'_>,
    track: &mut KeyTrack<'t>,
) -> Result<(), RestrictError> {
    apply_transforms_observed(node, transforms, ctx, track, None)
}

/// Execute transforms, optionally recording the operations that actually ran.
pub(crate) fn apply_transforms_observed<'t>(
    node: &mut Node,
    transforms: &'t [FieldTransform],
    ctx: &TransformContext<'_>,
    written_keys: &mut KeyTrack<'t>,
    mut trace: Option<&mut Vec<FieldTransform>>,
) -> Result<(), RestrictError> {
    for transform in transforms {
        let mut executed = false;
        match transform {
            FieldTransform::RenameField { old_key, new_key } => {
                if let Some(val) = node.extra_fields.remove(old_key) {
                    node.extra_fields.insert(new_key.clone(), val);
                    written_keys.moved(old_key, new_key);
                    written_keys.written.insert(new_key.clone());
                    executed = true;
                }
            }
            FieldTransform::DropField { key } => {
                node.extra_fields.remove(key);
                written_keys.removed(key);
                executed = true;
            }
            FieldTransform::AddField { key, value } => {
                if let std::collections::hash_map::Entry::Vacant(slot) =
                    node.extra_fields.entry(key.clone())
                {
                    slot.insert(value.clone());
                    executed = true;
                    written_keys.wrote(key);
                }
            }
            FieldTransform::KeepFields { keys } => {
                let keep: HashSet<&str> = keys.iter().map(String::as_str).collect();
                node.extra_fields.retain(|k, _| keep.contains(k.as_str()));
                written_keys.kept(&keep);
                executed = true;
            }
            FieldTransform::ApplyExpr { key, expr, .. } => {
                executed = key == "__value__"
                    && matches!(node.value, Some(crate::value::FieldPresence::Present(_)));
                match apply_expr_transform(node, key, expr, ctx) {
                    Ok(Some(read)) => {
                        executed = true;
                        written_keys.rewrote(key, transform, read == ExprRead::Child);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        written_keys.pass_over(node, key, transform, ctx, error)?;
                        executed = true;
                    }
                }
            }
            FieldTransform::ComputeField { .. } => {
                apply_compute_field(node, transform, ctx, written_keys)?;
                executed = true;
            }
            FieldTransform::PathTransform { path, inner } => {
                if path.is_empty() {
                    // Empty path = apply directly. PathTransform operates on nested
                    // extra_fields, not the instance tree, so it binds no children.
                    apply_transforms_observed(
                        node,
                        std::slice::from_ref(inner),
                        &ctx.with_child_values(HashMap::new()),
                        written_keys,
                        trace.as_deref_mut(),
                    )?;
                } else if let Some(trace) = trace.as_deref_mut() {
                    let mut nested = Vec::new();
                    if apply_path_transform_observed(node, path, inner, ctx, &mut nested)? {
                        written_keys.wrote(&path[0]);
                    }
                    trace.extend(
                        nested
                            .into_iter()
                            .map(|inner| FieldTransform::PathTransform {
                                path: path.clone(),
                                inner: Box::new(inner),
                            }),
                    );
                } else if apply_path_transform(node, path, inner, ctx)? {
                    written_keys.wrote(&path[0]);
                }
            }
            FieldTransform::MapReferences { field, rename_map } => {
                // A deleted reference is an executed erasure even though
                // the helper reports no remaining written field.
                executed = node.extra_fields.contains_key(field);
                if apply_map_references(node, field, rename_map) {
                    written_keys.wrote(field);
                } else if executed {
                    written_keys.removed(field);
                }
            }
            FieldTransform::Case { branches } => {
                apply_case_observed(node, branches, ctx, written_keys, trace.as_deref_mut())?;
            }
        }
        if executed && let Some(trace) = trace.as_deref_mut() {
            trace.push(transform.clone());
        }
    }
    Ok(())
}

/// Apply `computation`, a `ComputeField`, recording in `written_keys` what it
/// wrote.
fn apply_compute_field<'t>(
    node: &mut Node,
    computation: &'t FieldTransform,
    ctx: &TransformContext<'_>,
    written_keys: &mut KeyTrack<'t>,
) -> Result<(), RestrictError> {
    let FieldTransform::ComputeField {
        target_key,
        expr,
        inverse,
        ..
    } = computation
    else {
        return Ok(());
    };
    let env = ctx.environment(expr, &node.extra_fields)?;
    let config = panproto_expr::EvalConfig::default();
    let result =
        ctx.eval(expr, &env, &config)
            .map_err(|source| RestrictError::FieldTransformFailed {
                key: target_key.clone(),
                source,
            })?;
    let reads = inverse
        .is_some()
        .then(|| panproto_expr::free_vars(expr))
        .filter(|names| names.len() == 1)
        .and_then(|names| names.into_iter().next());
    let from_child =
        !node.extra_fields.contains_key(target_key) && ctx.child_values.contains_key(target_key);
    node.extra_fields
        .insert(target_key.clone(), expr_literal_to_value(&result));
    written_keys.computed(target_key, computation, reads.as_deref(), from_child);
    Ok(())
}

/// Execute the first matching case branch in the current full fiber.
fn apply_case_observed<'t>(
    node: &mut Node,
    branches: &'t [CaseBranch],
    ctx: &TransformContext<'_>,
    written_keys: &mut KeyTrack<'t>,
    trace: Option<&mut Vec<FieldTransform>>,
) -> Result<(), RestrictError> {
    // Case predicates see extra fields and schema-defined child values.
    let config = panproto_expr::EvalConfig::default();
    for (index, branch) in branches.iter().enumerate() {
        let failed = |source| RestrictError::FieldTransformFailed {
            key: format!("<case branch {index}>"),
            source,
        };
        let env = ctx.environment(&branch.predicate, &node.extra_fields)?;
        let result = ctx.eval(&branch.predicate, &env, &config).map_err(failed)?;
        if matches!(result, panproto_expr::Literal::Bool(true)) {
            written_keys.choices.push(Some(index));
            return apply_transforms_observed(node, &branch.transforms, ctx, written_keys, trace);
        }
    }
    written_keys.choices.push(None);
    Ok(())
}

/// Where an `ApplyExpr` read the value it rewrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExprRead {
    /// The node's own field.
    Field,
    /// The child the key names, the node having no field of that name.
    Child,
}

/// Apply an `ApplyExpr` transform: evaluate `expr` over the value bound at
/// `key` and store the result. Returns where the rewritten `extra_fields`
/// key was read from, or `None` when no key was written.
///
/// The key `"__value__"` targets the node's own leaf value rather than an
/// `extra_fields` entry, which is how a coercion (a kind change) is
/// applied; the expression sees it under both `v` and `__value__`.
///
/// Any other key is looked up in `extra_fields` first, so that a value
/// rewritten by an earlier transform in the same sequence is the one read,
/// and in the children second; a child the key names is refused as an
/// expression reading it would be (a repeated child, or a structural child
/// that is no tree). The result is held in `extra_fields` for the rest of
/// the sequence whichever side it came from, so a later transform reads
/// the rewritten value. A value read from a child is reported as
/// [`ExprRead::Child`]: the attribute lives on that child, and the tree
/// engines move the result back onto it, so the view never carries the
/// field both on the node and on its child.
fn apply_expr_transform(
    node: &mut Node,
    key: &str,
    expr: &panproto_expr::Expr,
    ctx: &TransformContext<'_>,
) -> Result<Option<ExprRead>, RestrictError> {
    let config = panproto_expr::EvalConfig::default();
    let failed = |source| RestrictError::FieldTransformFailed {
        key: key.to_string(),
        source,
    };
    let unexpressible = |field: &str, e: NotExpressible| RestrictError::ValueNotExpressible {
        node: ctx.element(),
        field: field.to_owned(),
        value_type: e.value_type.to_owned(),
    };

    if key == "__value__" {
        if let Some(crate::value::FieldPresence::Present(val)) = &node.value {
            let input = value_to_expr_literal(val).map_err(|e| unexpressible(key, e))?;
            let env = panproto_expr::Env::new()
                .extend(std::sync::Arc::from("v"), input.clone())
                .extend(std::sync::Arc::from("__value__"), input);
            let result = ctx.eval(expr, &env, &config).map_err(failed)?;
            node.value = Some(crate::value::FieldPresence::Present(expr_literal_to_value(
                &result,
            )));
        }
        return Ok(None);
    }

    ctx.refuse_unreadable([key], false, &node.extra_fields)?;
    let (val, read) = match node.extra_fields.get(key) {
        Some(val) => (val, ExprRead::Field),
        None => match ctx.child_values.get(key) {
            Some(val) => (val, ExprRead::Child),
            None => return Ok(None),
        },
    };
    let input = value_to_expr_literal(val).map_err(|e| unexpressible(key, e))?;
    let env = panproto_expr::Env::new().extend(std::sync::Arc::from(key), input);
    let result = ctx.eval(expr, &env, &config).map_err(failed)?;
    node.extra_fields
        .insert(key.to_string(), expr_literal_to_value(&result));
    Ok(Some(read))
}

/// Navigate into nested `Value::Unknown` maps along `path` and apply the
/// inner transform at the resolved location. Returns whether the path
/// resolved, so that the inner transform ran.
fn apply_path_transform(
    node: &mut Node,
    path: &[String],
    inner: &FieldTransform,
    ctx: &TransformContext<'_>,
) -> Result<bool, RestrictError> {
    let first = &path[0];
    let Some(Value::Unknown(map)) = node.extra_fields.get_mut(first) else {
        return Ok(false);
    };

    // Move the nested map into a temporary node so the transform can run
    // against it as an ordinary `extra_fields` map.
    let mut temp_node = Node::new(0, "");
    temp_node.extra_fields = std::mem::take(map);

    let outcome = if path.len() == 1 {
        // At the target; apply inner transform to this map. PathTransform
        // operates on nested extra_fields, not the instance tree, so it binds
        // no children.
        apply_field_transforms(
            &mut temp_node,
            std::slice::from_ref(inner),
            &ctx.with_child_values(HashMap::new()),
        )
        .map(|()| true)
    } else {
        apply_path_transform(&mut temp_node, &path[1..], inner, ctx)
    };

    // Restore the map before propagating: the node was left holding an
    // empty map by `mem::take`, so an early return on failure would
    // otherwise erase the nested fields it was asked to transform.
    if let Some(Value::Unknown(slot)) = node.extra_fields.get_mut(first) {
        *slot = temp_node.extra_fields;
    }
    outcome
}

/// The traced path evaluator preserves the same context and map restoration
/// as the ordinary evaluator; only the selected inner operations are logged.
fn apply_path_transform_observed(
    node: &mut Node,
    path: &[String],
    inner: &FieldTransform,
    ctx: &TransformContext<'_>,
    trace: &mut Vec<FieldTransform>,
) -> Result<bool, RestrictError> {
    let first = &path[0];
    let Some(Value::Unknown(map)) = node.extra_fields.get_mut(first) else {
        return Ok(false);
    };
    let mut nested = Node::new(0, "");
    nested.extra_fields = std::mem::take(map);
    let outcome = if path.len() == 1 {
        apply_transforms_observed(
            &mut nested,
            std::slice::from_ref(inner),
            &ctx.with_child_values(HashMap::new()),
            &mut KeyTrack::default(),
            Some(trace),
        )
        .map(|()| true)
    } else {
        apply_path_transform_observed(&mut nested, &path[1..], inner, ctx, trace)
    };
    if let Some(Value::Unknown(slot)) = node.extra_fields.get_mut(first) {
        *slot = nested.extra_fields;
    }
    outcome
}

/// Apply a `MapReferences` transform to a node's field, handling both
/// a scalar `Value::Str` reference and a `Value::List` of references.
/// Returns whether the field is present afterwards (a reference mapped to
/// `None` removes it).
///
/// This is the action of the rename map on string-typed leaves that
/// denote vertex names. The transform is functorial: it commutes with
/// the list constructor (renaming a list of references is the same as
/// mapping the rename over the list).
fn apply_map_references(
    node: &mut Node,
    field: &str,
    rename_map: &HashMap<String, Option<String>>,
) -> bool {
    if let Some(val) = node.extra_fields.get_mut(field) {
        match val {
            Value::Str(s) => {
                if let Some(replacement) = rename_map.get(s.as_str()) {
                    match replacement {
                        Some(new_name) => *s = new_name.clone(),
                        None => {
                            node.extra_fields.remove(field);
                        }
                    }
                }
            }
            Value::List(items) => {
                // Rebuild the list with renames applied and entries
                // mapped to None dropped. Non-string items pass through
                // unchanged: `MapReferences` is specifically the action
                // of the rename map on string leaves.
                let mut new_items = Vec::with_capacity(items.len());
                for item in items.iter() {
                    match item {
                        Value::Str(s) => match rename_map.get(s.as_str()) {
                            Some(Some(new_name)) => {
                                new_items.push(Value::Str(new_name.clone()));
                            }
                            Some(None) => {} // drop
                            None => new_items.push(Value::Str(s.clone())),
                        },
                        other => new_items.push(other.clone()),
                    }
                }
                *items = new_items;
            }
            _ => {}
        }
    }
    node.extra_fields.contains_key(field)
}

/// The instance an expression is evaluated in, with the element it is
/// evaluated at.
///
/// The graph-traversal builtins (`children("self")`, `edge("self", k)`,
/// `edge_count("self")`, `anchor("self")`) walk from the current element, so
/// they need both; [`TransformContext::eval`] resolves them through the
/// instance's [`ElementOps`](crate::ElementOps).
#[derive(Debug, Clone, Copy)]
pub enum InstanceRef<'a> {
    /// A tree and one of its nodes.
    Tree(&'a WInstance, u32),
    /// A graph and one of its nodes.
    Graph(&'a crate::ginstance::GInstance, u32),
    /// A table instance and one of its rows.
    Table(&'a crate::functor::FInstance, crate::view_ref::RowId),
}

impl InstanceRef<'_> {
    /// The id of the element: the node id, or the number inside the row id.
    #[must_use]
    pub const fn element(&self) -> u32 {
        match self {
            Self::Tree(_, id) | Self::Graph(_, id) => *id,
            Self::Table(_, row) => row.0,
        }
    }
}

/// Whether an edge label has one of the two reserved fan kinds, so that the
/// edge belongs to a reified fan rather than binding a child.
pub(crate) fn is_fan_edge(edge: &Edge) -> bool {
    edge.kind == crate::ginstance::HYPER_PARENT_KIND
        || edge.kind == crate::ginstance::HYPER_LABEL_KIND
}

/// The names the expressions at an element read, which bounds the children
/// worth materializing.
#[derive(Debug, Clone, Default)]
pub(crate) enum Demand {
    /// Every child: an expression reads `self`, the whole fiber.
    #[default]
    All,
    /// The free variables of the expressions.
    Names(BTreeSet<String>),
}

impl Demand {
    /// The demand of a set of names: everything when it holds `self`.
    pub(crate) fn from_names(names: BTreeSet<String>) -> Self {
        if names.contains("self") {
            Self::All
        } else {
            Self::Names(names)
        }
    }

    fn wants(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Names(names) => names.contains(name),
        }
    }
}

/// The children of the elements of an instance, as every shape binds them.
///
/// An element's children are its out-edges other than fan edges and loops,
/// in child order (a tree's arc order, a graph's
/// [`ordered_out_edges`](crate::GInstance::ordered_out_edges), a table row's
/// pairs in ascending foreign key and then ascending target row), each
/// named by its column name: the edge's name, else its target vertex.
pub(crate) trait ChildSource {
    /// The element's own fields: a node's `extra_fields`, a row's cells.
    fn fields(&self, id: u32) -> Option<&HashMap<String, Value>>;
    /// The element's own value, when it has one.
    fn presence(&self, id: u32) -> Option<&crate::value::FieldPresence>;
    /// The element's children, in child order.
    fn children_of(&self, id: u32) -> Vec<Child<'_>>;
    /// Whether the element carries the parser's list annotation.
    fn is_list(&self, id: u32) -> bool;
    /// Whether the element carries a discriminator.
    fn has_discriminator(&self, id: u32) -> bool;
    /// The element's anchor.
    fn anchor(&self, id: u32) -> Option<&Name>;
    /// Whether a named, unordered outgoing schema edge holds one value per
    /// element in this shape. It does for tree and graph nodes, whose named
    /// edges are field projections; a table's foreign key is a relation, so
    /// a row may reach several rows along one.
    fn fields_are_single_valued(&self) -> bool {
        true
    }
}

/// One child of an element: the edge's label and the target element.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Child<'a> {
    pub(crate) label: &'a Edge,
    pub(crate) target: u32,
}

impl Child<'_> {
    /// The name the child binds under: the edge's name, else its target
    /// vertex.
    pub(crate) fn column(&self) -> &str {
        self.label.name.as_deref().unwrap_or(&*self.label.tgt)
    }
}

/// A tree with its arcs indexed by parent, so that each node's children
/// are found without a scan of every arc.
#[derive(Debug)]
pub(crate) struct TreeChildren<'a> {
    tree: &'a WInstance,
    by_parent: HashMap<u32, Vec<usize>>,
}

impl<'a> TreeChildren<'a> {
    pub(crate) fn new(tree: &'a WInstance) -> Self {
        let mut by_parent: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, (parent, _, _)) in tree.arcs.iter().enumerate() {
            by_parent.entry(*parent).or_default().push(i);
        }
        Self { tree, by_parent }
    }

    /// The tree the index is of.
    pub(crate) const fn tree(&self) -> &'a WInstance {
        self.tree
    }

    /// The number of arcs whose parent is `id`, loops included.
    pub(crate) fn arc_count(&self, id: u32) -> usize {
        self.by_parent.get(&id).map_or(0, Vec::len)
    }
}

impl crate::element_ops::BuiltinTree for TreeChildren<'_> {
    fn node(&self, id: u32) -> Option<&Node> {
        self.tree.nodes.get(&id)
    }

    fn arcs_from(&self, id: u32) -> Vec<(u32, &Edge)> {
        self.by_parent.get(&id).map_or_else(Vec::new, |arcs| {
            arcs.iter()
                .map(|&at| {
                    let (_, tgt, edge) = &self.tree.arcs[at];
                    (*tgt, edge)
                })
                .collect()
        })
    }
}

impl ChildSource for TreeChildren<'_> {
    fn fields(&self, id: u32) -> Option<&HashMap<String, Value>> {
        self.tree.nodes.get(&id).map(|n| &n.extra_fields)
    }
    fn presence(&self, id: u32) -> Option<&crate::value::FieldPresence> {
        self.tree.nodes.get(&id).and_then(|n| n.value.as_ref())
    }
    fn children_of(&self, id: u32) -> Vec<Child<'_>> {
        self.by_parent
            .get(&id)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|&i| &self.tree.arcs[i])
            .filter(|(parent, child, _)| parent != child)
            .map(|(_, child, label)| Child {
                label,
                target: *child,
            })
            .collect()
    }
    fn is_list(&self, id: u32) -> bool {
        self.tree.nodes.get(&id).is_some_and(Node::is_list)
    }
    fn has_discriminator(&self, id: u32) -> bool {
        self.tree
            .nodes
            .get(&id)
            .is_some_and(|n| n.discriminator.is_some())
    }
    fn anchor(&self, id: u32) -> Option<&Name> {
        self.tree.nodes.get(&id).map(|n| &n.anchor)
    }
}

impl ChildSource for crate::ginstance::GInstance {
    fn fields(&self, id: u32) -> Option<&HashMap<String, Value>> {
        self.node(id).map(|n| &n.extra_fields)
    }
    fn presence(&self, id: u32) -> Option<&crate::value::FieldPresence> {
        self.node(id).and_then(|n| n.value.as_ref())
    }
    fn children_of(&self, id: u32) -> Vec<Child<'_>> {
        self.ordered_out_edges(id)
            .into_iter()
            .filter_map(|e| self.edge(e))
            .filter(|e| e.src != e.tgt && !is_fan_edge(&e.edge))
            .map(|e| Child {
                label: &e.edge,
                target: e.tgt,
            })
            .collect()
    }
    fn is_list(&self, id: u32) -> bool {
        self.node(id).is_some_and(Node::is_list)
    }
    fn has_discriminator(&self, id: u32) -> bool {
        self.node(id).is_some_and(|n| n.discriminator.is_some())
    }
    fn anchor(&self, id: u32) -> Option<&Name> {
        self.node(id).map(|n| &n.anchor)
    }
}

impl ChildSource for crate::functor::FInstance {
    fn fields(&self, id: u32) -> Option<&HashMap<String, Value>> {
        self.row(crate::view_ref::RowId(id))
    }
    fn presence(&self, _id: u32) -> Option<&crate::value::FieldPresence> {
        None
    }
    fn children_of(&self, id: u32) -> Vec<Child<'_>> {
        let row = crate::view_ref::RowId(id);
        let Some(table) = self.table_of(row) else {
            return Vec::new();
        };
        self.foreign_keys()
            .into_iter()
            .filter(|(edge, _)| edge.src == *table)
            .flat_map(|(edge, _)| {
                self.targets_of(edge, row)
                    .filter(move |t| *t != row)
                    .map(move |t| Child {
                        label: edge,
                        target: t.0,
                    })
            })
            .collect()
    }
    fn is_list(&self, _id: u32) -> bool {
        false
    }
    fn has_discriminator(&self, _id: u32) -> bool {
        false
    }
    fn anchor(&self, id: u32) -> Option<&Name> {
        self.table_of(crate::view_ref::RowId(id))
    }
    fn fields_are_single_valued(&self) -> bool {
        false
    }
}

/// The value of an element's subtree, materialized as `node_to_value`
/// describes, or `None` when the subgraph reachable from it through
/// children is not an out-tree rooted at it.
pub(crate) fn materialize<S: ChildSource + ?Sized>(
    schema: Option<&Schema>,
    source: &S,
    root: u32,
) -> Option<Value> {
    if !is_out_tree(source, root) {
        return None;
    }
    Some(materialize_tree(schema, source, root))
}

/// Whether the subgraph reachable from `root` through children is an
/// out-tree rooted at `root`: `root` has no in-edge from inside it, and every
/// other element of it exactly one.
fn is_out_tree<S: ChildSource + ?Sized>(source: &S, root: u32) -> bool {
    let mut in_degree: HashMap<u32, usize> = HashMap::new();
    let mut seen: HashSet<u32> = HashSet::from([root]);
    let mut frontier = vec![root];
    while let Some(at) = frontier.pop() {
        for child in source.children_of(at) {
            let degree = in_degree.entry(child.target).or_insert(0);
            *degree += 1;
            if child.target == root || *degree > 1 {
                return false;
            }
            if seen.insert(child.target) {
                frontier.push(child.target);
            }
        }
    }
    true
}

fn materialize_tree<S: ChildSource + ?Sized>(
    schema: Option<&Schema>,
    source: &S,
    id: u32,
) -> Value {
    match source.presence(id) {
        Some(crate::value::FieldPresence::Present(val)) => return val.clone(),
        Some(crate::value::FieldPresence::Null | crate::value::FieldPresence::Absent) => {
            return Value::Null;
        }
        None => {}
    }
    let children = source.children_of(id);
    if is_collection(schema, source, id, &children) {
        return Value::List(
            children
                .iter()
                .map(|c| materialize_tree(schema, source, c.target))
                .collect(),
        );
    }
    let mut grouped: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for child in &children {
        grouped
            .entry(child.column())
            .or_default()
            .push(materialize_tree(schema, source, child.target));
    }
    let mut fields: HashMap<String, Value> = grouped
        .into_iter()
        .map(|(name, mut values)| {
            let value = if values.len() == 1 {
                values.remove(0)
            } else {
                Value::List(values)
            };
            (name.to_owned(), value)
        })
        .collect();
    for (key, val) in source.fields(id).into_iter().flatten() {
        fields.insert(key.clone(), val.clone());
    }
    Value::Unknown(fields)
}

/// Whether an element denotes an ordered collection rather than a record.
///
/// The same three signals `to_json` uses, and for the same reason: the
/// schema shape (every outgoing edge anonymous) is a heuristic that a
/// hand-built record can trip, so evidence about the *data* (the parser's
/// list annotation, or two or more children under one label, which no object
/// can have) is what decides, and object-only evidence on the element
/// (fields of its own, or a discriminator) vetoes the schema heuristic.
///
/// As in `to_json`, the same-label signal never overrides the schema in a
/// tree or a graph: two or more children on a single-valued field of the
/// element's anchor (a named outgoing schema edge that
/// [`Schema::orderings`] does not order) are two values for one field, not
/// the items of a list. Such an element is a record; `to_json` refuses it, and its materialization binds the
/// field to the list of those values, as [`bind_children`] does for a
/// repeated name. A table row's children along one foreign key are the
/// rows of a relation, so there the same-label signal still makes a
/// collection.
fn is_collection<S: ChildSource + ?Sized>(
    schema: Option<&Schema>,
    source: &S,
    id: u32,
    children: &[Child<'_>],
) -> bool {
    if source.is_list(id) {
        return true;
    }
    let anchored = schema.zip(source.anchor(id));
    let object_only =
        source.fields(id).is_some_and(|f| !f.is_empty()) || source.has_discriminator(id);
    if let Some((schema, anchor)) = anchored {
        let outgoing = schema.outgoing_edges(anchor);
        let via_schema = !outgoing.is_empty() && outgoing.iter().all(|e| e.name.is_none());
        if via_schema && !object_only {
            return true;
        }
    }
    let Some(first) = children.first() else {
        return false;
    };
    let same_label = children.len() >= 2
        && children
            .iter()
            .all(|c| c.label.kind == first.label.kind && c.label.name == first.label.name);
    let single_valued = source.fields_are_single_valued()
        && anchored.is_some_and(|(schema, anchor)| {
            first.label.name.is_some()
                && !schema.orderings.contains_key(first.label)
                && schema.outgoing_edges(anchor).contains(first.label)
        });
    same_label && !single_valued
}

/// The children an element binds, by column name, under `demand`.
///
/// A child whose target holds a present value binds it. A child the
/// demand names whose target holds none binds its materialization; when
/// the target's subgraph is not a tree, the name is recorded in
/// `not_trees` instead. A name two or more children carry is recorded in
/// `repeated` and binds the list of the bindings of its children, in child
/// order, a child that binds nothing adding no element. A name the
/// element's own fields hold is shadowed: it binds nothing here, since the
/// field wins.
pub(crate) struct ChildBindings {
    pub(crate) values: HashMap<String, Value>,
    pub(crate) repeated: BTreeSet<String>,
    pub(crate) not_trees: BTreeSet<String>,
}

pub(crate) fn bind_children<S: ChildSource + ?Sized>(
    schema: Option<&Schema>,
    source: &S,
    id: u32,
    demand: &Demand,
) -> ChildBindings {
    let own = source.fields(id);
    let mut grouped: BTreeMap<&str, Vec<Child<'_>>> = BTreeMap::new();
    let children = source.children_of(id);
    for child in &children {
        if own.is_some_and(|f| f.contains_key(child.column())) {
            continue;
        }
        grouped.entry(child.column()).or_default().push(*child);
    }
    let mut bindings = ChildBindings {
        values: HashMap::new(),
        repeated: BTreeSet::new(),
        not_trees: BTreeSet::new(),
    };
    for (name, group) in grouped {
        let wanted = demand.wants(name);
        let mut values = Vec::with_capacity(group.len());
        for child in &group {
            match source.presence(child.target) {
                Some(crate::value::FieldPresence::Present(val)) => values.push(val.clone()),
                _ if wanted => match materialize(schema, source, child.target) {
                    Some(val) => values.push(val),
                    None => {
                        bindings.not_trees.insert(name.to_owned());
                    }
                },
                _ => {}
            }
        }
        if group.len() >= 2 {
            bindings.repeated.insert(name.to_owned());
            bindings.values.insert(name.to_owned(), Value::List(values));
        } else if let Some(value) = values.pop() {
            bindings.values.insert(name.to_owned(), value);
        }
    }
    bindings
}

/// What a field transform's expressions may read besides the node itself.
///
/// Two things live here. `child_values` binds the element's children by
/// column name ([`collect_child_values`] states the rule: present values,
/// materialized structural children an expression reads, and a list for a
/// name two or more children carry). `instance` carries the instance and
/// the element, which is what makes the graph-traversal builtins
/// resolvable: `children("self")`, `edge("self", k)`, `edge_count("self")`
/// and `anchor("self")` all need a current element to walk from.
///
/// Before an expression is evaluated, the context refuses it when its free
/// variables name a repeated child
/// ([`RestrictError::AmbiguousChildField`]), a structural child whose
/// subgraph is not a tree ([`RestrictError::StructuralChildNotATree`]), or a
/// value with no expression literal ([`RestrictError::ValueNotExpressible`]):
/// only the fields an expression names are converted.
///
/// A caller that holds a node but no instance (an edit lens rewriting a
/// node in isolation, say) builds this with [`TransformContext::detached`]
/// and gets the `extra_fields`-only behaviour.
#[derive(Debug, Clone)]
pub struct TransformContext<'a> {
    /// The element's children, keyed by column name.
    pub child_values: HashMap<String, Value>,
    /// The instance and the element being transformed.
    pub instance: Option<InstanceRef<'a>>,
    /// The child names two or more children carry.
    repeated: BTreeSet<String>,
    /// The child names whose structural target is no tree.
    not_trees: BTreeSet<String>,
    /// The tree around a subtree the instance is, which the graph builtins
    /// read where they name a node the subtree does not hold.
    outside: Option<&'a crate::element_ops::OutsideTree<'a>>,
    /// The arcs of the tree the instance is, indexed by parent, which the
    /// graph builtins read where it is given.
    index: Option<&'a TreeChildren<'a>>,
}

impl Default for TransformContext<'_> {
    fn default() -> Self {
        Self::detached()
    }
}

impl<'a> TransformContext<'a> {
    /// A context with neither children nor an instance: expressions see
    /// only the node's own `extra_fields`.
    #[must_use]
    pub fn detached() -> Self {
        Self {
            child_values: HashMap::new(),
            instance: None,
            repeated: BTreeSet::new(),
            not_trees: BTreeSet::new(),
            outside: None,
            index: None,
        }
    }

    /// A context over the tree `instance` at `node_id`, binding every child
    /// the expressions in `transforms` might read.
    ///
    /// Each call indexes every arc of `instance` by parent, which costs
    /// O(E) for E arcs, before it binds the node's children, so binding
    /// each of V nodes of one tree this way costs O(V E). The crate's own
    /// engines build that index once per tree and bind every node through
    /// it.
    #[must_use]
    pub fn new(
        schema: Option<&Schema>,
        instance: &'a WInstance,
        node_id: u32,
        transforms: &[FieldTransform],
    ) -> Self {
        Self::bound(
            schema,
            &TreeChildren::new(instance),
            InstanceRef::Tree(instance, node_id),
            &transform_demand(transforms),
        )
    }

    /// A context over the graph `instance` at `node`, binding every child
    /// the expressions in `transforms` might read.
    #[must_use]
    pub fn for_graph(
        schema: Option<&Schema>,
        instance: &'a crate::ginstance::GInstance,
        node: u32,
        transforms: &[FieldTransform],
    ) -> Self {
        Self::bound(
            schema,
            instance,
            InstanceRef::Graph(instance, node),
            &transform_demand(transforms),
        )
    }

    /// A context over the table instance `instance` at `row`, binding every
    /// child (a row its pairs reach) the expressions in `transforms` might
    /// read.
    #[must_use]
    pub fn for_table(
        schema: Option<&Schema>,
        instance: &'a crate::functor::FInstance,
        row: crate::view_ref::RowId,
        transforms: &[FieldTransform],
    ) -> Self {
        Self::bound(
            schema,
            instance,
            InstanceRef::Table(instance, row),
            &transform_demand(transforms),
        )
    }

    /// A context at `at` with the children of `source` bound under `demand`.
    pub(crate) fn bound<S: ChildSource + ?Sized>(
        schema: Option<&Schema>,
        source: &S,
        at: InstanceRef<'a>,
        demand: &Demand,
    ) -> Self {
        let bindings = bind_children(schema, source, at.element(), demand);
        Self {
            child_values: bindings.values,
            instance: Some(at),
            repeated: bindings.repeated,
            not_trees: bindings.not_trees,
            outside: None,
            index: None,
        }
    }

    /// A context at node `id` of the tree `children` indexes, with the
    /// children bound under `demand` and the graph builtins reading the index.
    pub(crate) fn bound_tree(
        schema: Option<&Schema>,
        children: &'a TreeChildren<'a>,
        id: u32,
        demand: &Demand,
    ) -> Self {
        let mut ctx = Self::bound(
            schema,
            children,
            InstanceRef::Tree(children.tree(), id),
            demand,
        );
        ctx.index = Some(children);
        ctx
    }

    /// A context carrying pre-collected child values and no instance.
    #[must_use]
    pub const fn from_child_values(child_values: HashMap<String, Value>) -> Self {
        Self {
            child_values,
            instance: None,
            repeated: BTreeSet::new(),
            not_trees: BTreeSet::new(),
            outside: None,
            index: None,
        }
    }

    /// The same context with the child bindings replaced.
    #[must_use]
    pub const fn with_child_values(&self, child_values: HashMap<String, Value>) -> Self {
        Self {
            child_values,
            instance: self.instance,
            repeated: BTreeSet::new(),
            not_trees: BTreeSet::new(),
            outside: self.outside,
            index: self.index,
        }
    }

    /// The element the context is at, or 0 when it is detached.
    #[must_use]
    pub fn element(&self) -> u32 {
        self.instance.as_ref().map_or(0, InstanceRef::element)
    }

    /// Evaluate `expr`, resolving graph-traversal builtins against the
    /// instance when one is present.
    ///
    /// # Errors
    ///
    /// Returns whatever the evaluator reports.
    pub fn eval(
        &self,
        expr: &panproto_expr::Expr,
        env: &panproto_expr::Env,
        config: &panproto_expr::EvalConfig,
    ) -> Result<panproto_expr::Literal, panproto_expr::ExprError> {
        use crate::instance_env::eval_with_element_ops;
        match self.instance {
            Some(InstanceRef::Tree(instance, node)) => {
                let inner: &dyn crate::element_ops::BuiltinTree = match self.index {
                    Some(index) => index,
                    None => instance,
                };
                match self.outside {
                    Some(outer) => crate::instance_env::eval_in_tree(
                        expr,
                        env,
                        config,
                        &crate::element_ops::Overlaid { inner, outer },
                        node,
                    ),
                    None if self.index.is_some() => {
                        crate::instance_env::eval_in_tree(expr, env, config, inner, node)
                    }
                    None => eval_with_element_ops(expr, env, config, instance, Some(node)),
                }
            }
            Some(InstanceRef::Graph(instance, node)) => {
                eval_with_element_ops(expr, env, config, instance, Some(node))
            }
            Some(InstanceRef::Table(instance, row)) => {
                eval_with_element_ops(expr, env, config, instance, Some(row.0))
            }
            None => panproto_expr::eval(expr, env, config),
        }
    }

    /// The environment `expr` is evaluated in over `fields` (the element's
    /// fields as the transforms have left them) and the bound children,
    /// with only the names `expr` reads converted.
    ///
    /// # Errors
    ///
    /// In this order: [`RestrictError::AmbiguousChildField`] for the least
    /// name the expression reads that two or more children carry and no
    /// field shadows; [`RestrictError::StructuralChildNotATree`] for the
    /// least name it reads (every name, when it reads `self`) whose
    /// structural child is no tree; [`RestrictError::ValueNotExpressible`]
    /// for the least name it reads whose value has no expression literal.
    pub(crate) fn environment(
        &self,
        expr: &panproto_expr::Expr,
        fields: &HashMap<String, Value>,
    ) -> Result<panproto_expr::Env, Unreadable> {
        let free: BTreeSet<String> = panproto_expr::free_vars(expr)
            .into_iter()
            .map(|v| v.to_string())
            .collect();
        self.refuse_unreadable(
            free.iter().map(String::as_str),
            free.contains("self"),
            fields,
        )?;
        demand_env(self.element(), &free, fields, &self.child_values)
    }

    /// Refuse a read of `names` (and of every child, when `whole` says the
    /// expression reads `self`) that names a repeated child or a structural
    /// child that is no tree.
    pub(crate) fn refuse_unreadable<'n>(
        &self,
        names: impl IntoIterator<Item = &'n str> + Clone,
        whole: bool,
        fields: &HashMap<String, Value>,
    ) -> Result<(), Unreadable> {
        let node = self.element();
        let mut read: BTreeSet<&str> = names.into_iter().collect();
        if let Some(name) = read
            .iter()
            .find(|n| self.repeated.contains(**n) && !fields.contains_key(**n))
        {
            return Err(Unreadable::AmbiguousChildField {
                node,
                field: (*name).to_owned(),
            });
        }
        if whole {
            read.extend(self.not_trees.iter().map(String::as_str));
        }
        if let Some(name) = read
            .iter()
            .find(|n| self.not_trees.contains(**n) && !fields.contains_key(**n))
        {
            return Err(Unreadable::StructuralChildNotATree {
                node,
                field: (*name).to_owned(),
            });
        }
        Ok(())
    }
}

/// Why an expression is refused before evaluation: what it reads cannot
/// be bound. Every such refusal is one of these three, which restrict
/// reports as the [`RestrictError`] variants and a query as the
/// [`QueryError`](crate::QueryError) variants of the same names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unreadable {
    /// A read child name two or more children carry.
    AmbiguousChildField { node: u32, field: String },
    /// A read structural child whose subgraph is no tree.
    StructuralChildNotATree { node: u32, field: String },
    /// A read value with no expression literal.
    ValueNotExpressible {
        node: u32,
        field: String,
        value_type: String,
    },
}

impl From<Unreadable> for RestrictError {
    fn from(refusal: Unreadable) -> Self {
        match refusal {
            Unreadable::AmbiguousChildField { node, field } => {
                Self::AmbiguousChildField { node, field }
            }
            Unreadable::StructuralChildNotATree { node, field } => {
                Self::StructuralChildNotATree { node, field }
            }
            Unreadable::ValueNotExpressible {
                node,
                field,
                value_type,
            } => Self::ValueNotExpressible {
                node,
                field,
                value_type,
            },
        }
    }
}

/// The demand of the expressions in `transforms`.
pub(crate) fn transform_demand(transforms: &[FieldTransform]) -> Demand {
    Demand::from_names(referenced_names(transforms).into_iter().collect())
}

/// The environment of an expression reading `free` over `fields` and
/// `children`: the bindings of [`build_env_with_children`], of which only
/// those `free` names are converted (all of `self`, when it is named).
fn demand_env(
    node: u32,
    free: &BTreeSet<String>,
    fields: &HashMap<String, Value>,
    children: &HashMap<String, Value>,
) -> Result<panproto_expr::Env, Unreadable> {
    let mut combined = children.clone();
    for (key, val) in fields {
        combined.insert(key.clone(), val.clone());
    }
    let convert = |field: &str, val: &Value| {
        value_to_expr_literal(val).map_err(|e| Unreadable::ValueNotExpressible {
            node,
            field: field.to_owned(),
            value_type: e.value_type.to_owned(),
        })
    };
    let mut bindings: BTreeMap<String, (String, &Value)> = BTreeMap::new();
    for (key, val) in &combined {
        for name in names_of_field(key) {
            bindings.insert(name, (key.clone(), val));
        }
    }
    if let Some(Value::Unknown(attrs)) = combined.get("attrs") {
        for (key, val) in attrs {
            let qualified = qualified_attrs_entry(key);
            bindings.insert(qualified.clone(), (qualified.clone(), val));
            if !combined.contains_key(key) {
                bindings.insert(key.clone(), (qualified, val));
            }
        }
    }
    let mut env = panproto_expr::Env::new();
    if free.contains("self") {
        let mut entries: Vec<(&String, &Value)> = combined.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        let mut record = Vec::with_capacity(entries.len());
        for (key, val) in entries {
            record.push((std::sync::Arc::from(key.as_str()), convert(key, val)?));
        }
        env = env.extend(
            std::sync::Arc::from("self"),
            panproto_expr::Literal::Record(record),
        );
    }
    for name in free {
        if let Some((field, val)) = bindings.get(name) {
            env = env.extend(std::sync::Arc::from(name.as_str()), convert(field, val)?);
        }
    }
    Ok(env)
}

/// Every top-level name the expressions in `transforms` read, the key an
/// `ApplyExpr` rewrites included.
///
/// Used to bound how much of the instance a transform context
/// materializes: a structural child is only worth walking when something
/// is about to name it.
#[must_use]
pub fn referenced_names(transforms: &[FieldTransform]) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    collect_referenced_names(transforms, &mut names);
    names
}

fn collect_referenced_names(
    transforms: &[FieldTransform],
    names: &mut std::collections::HashSet<String>,
) {
    let add = |expr: &panproto_expr::Expr, names: &mut std::collections::HashSet<String>| {
        for var in panproto_expr::free_vars(expr) {
            names.insert(var.to_string());
        }
    };
    for transform in transforms {
        match transform {
            FieldTransform::ApplyExpr {
                key, expr, inverse, ..
            } => {
                if key != "__value__" {
                    names.insert(key.clone());
                }
                add(expr, names);
                if let Some(inv) = inverse {
                    add(inv, names);
                }
            }
            FieldTransform::ComputeField { expr, inverse, .. } => {
                add(expr, names);
                if let Some(inv) = inverse {
                    add(inv, names);
                }
            }
            FieldTransform::Case { branches } => {
                for branch in branches {
                    add(&branch.predicate, names);
                    collect_referenced_names(&branch.transforms, names);
                }
            }
            FieldTransform::PathTransform { inner, .. } => {
                collect_referenced_names(std::slice::from_ref(inner), names);
            }
            _ => {}
        }
    }
}

/// What one operation of a value program reads and may change among the
/// fields of the element it runs at, read off its expressions.
///
/// An operation's effect on the fields in [`writes`](Self::writes) (and, with
/// [`writes_others`](Self::writes_others), on every other field) is a
/// function of the values of the fields in [`reads`](Self::reads) (every
/// field, with [`reads_element`](Self::reads_element)) and of nothing else at
/// the element. With [`reads_instance`](Self::reads_instance) it also reads
/// other elements, through a graph builtin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldFootprint {
    /// The fields whose values the effect depends on.
    pub reads: BTreeSet<String>,
    /// The fields the operation may write, rename or remove.
    pub writes: BTreeSet<String>,
    /// Whether an expression reads `self`, every field of the element.
    pub reads_element: bool,
    /// Whether the operation may remove fields it does not name, as
    /// `KeepFields` removes every field it does not keep.
    pub writes_others: bool,
    /// Whether an expression reads other elements of the instance.
    pub reads_instance: bool,
    /// What an expression reads of elements it names otherwise than as
    /// `"self"`.
    pub by_id: ReadsById,
}

/// What expressions read of elements they name otherwise than as `"self"`
/// ([`FieldFootprint::by_id`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadsById {
    /// Whether an expression reads such an element: a graph builtin applied
    /// to another argument, or named as a value, whose arguments are not
    /// known.
    pub any: bool,
    /// The nodes, named by a literal id, whose children's fields an
    /// expression reads (`edge`, `edges` or `children` of the node).
    pub fields_below: BTreeSet<u32>,
    /// Whether an expression reads the children's fields of a node it names
    /// by anything but a literal id or `"self"`, or names a graph builtin as
    /// a value: those of any node.
    pub fields_below_any: bool,
}

impl FieldFootprint {
    /// What a survival predicate reads at the element it is evaluated at.
    #[must_use]
    pub fn of_predicate(predicate: &panproto_expr::Expr) -> Self {
        Self::default().reading(predicate)
    }

    /// The fields of an element holding the fields `present` says it holds
    /// that the names this operation reads bind.
    #[must_use]
    pub fn fields_read(&self, present: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
        self.reads
            .iter()
            .flat_map(|name| fields_named(name, present))
            .collect()
    }

    fn reading(mut self, expr: &panproto_expr::Expr) -> Self {
        for name in panproto_expr::free_vars(expr) {
            if &*name == "self" {
                self.reads_element = true;
            } else {
                self.reads.insert(name.to_string());
            }
        }
        self.reads_instance |= reads_the_instance(expr);
        let named = named_graph_builtin(expr);
        self.by_id.any |= named;
        self.by_id.fields_below_any |= named;
        self.reading_by_id(expr);
        self
    }

    /// Add what `expr` reads of elements it names otherwise than as
    /// `"self"`.
    fn reading_by_id(&mut self, expr: &panproto_expr::Expr) {
        use panproto_expr::{BuiltinOp, Expr, Literal};
        match expr {
            Expr::Var(_) | Expr::Lit(_) => {}
            Expr::Lam(_, body) | Expr::Field(body, _) => self.reading_by_id(body),
            Expr::App(left, right) | Expr::Index(left, right) => {
                self.reading_by_id(left);
                self.reading_by_id(right);
            }
            Expr::Record(fields) => {
                for (_, value) in fields {
                    self.reading_by_id(value);
                }
            }
            Expr::List(items) => {
                for item in items {
                    self.reading_by_id(item);
                }
            }
            Expr::Match { scrutinee, arms } => {
                self.reading_by_id(scrutinee);
                for (_, body) in arms {
                    self.reading_by_id(body);
                }
            }
            Expr::Let { value, body, .. } => {
                self.reading_by_id(value);
                self.reading_by_id(body);
            }
            Expr::Builtin(op, arguments) => {
                let at = arguments.first();
                let elsewhere = crate::instance_env::is_graph_builtin(*op)
                    && !matches!(at, Some(Expr::Lit(Literal::Str(name))) if name == "self");
                if elsewhere {
                    self.by_id.any = true;
                    if matches!(op, BuiltinOp::Edge | BuiltinOp::Edges | BuiltinOp::Children) {
                        let id = match at {
                            Some(Expr::Lit(Literal::Int(id))) => u32::try_from(*id).ok(),
                            _ => None,
                        };
                        match id {
                            Some(id) => {
                                self.by_id.fields_below.insert(id);
                            }
                            None => self.by_id.fields_below_any = true,
                        }
                    }
                }
                for argument in arguments {
                    self.reading_by_id(argument);
                }
            }
        }
    }

    fn with(mut self, other: Self) -> Self {
        self.reads.extend(other.reads);
        self.writes.extend(other.writes);
        self.reads_element |= other.reads_element;
        self.writes_others |= other.writes_others;
        self.reads_instance |= other.reads_instance;
        self.by_id.any |= other.by_id.any;
        self.by_id.fields_below.extend(other.by_id.fields_below);
        self.by_id.fields_below_any |= other.by_id.fields_below_any;
        self
    }
}

impl FieldTransform {
    /// What the operation reads and may change at the element it runs at.
    ///
    /// The names read are the free variables of its expressions (an
    /// inverse is not run forward and reads nothing here), with the key an
    /// `ApplyExpr` binds, the field a rename moves, and the field whose
    /// presence decides whether `AddField` writes. A `Case` reads what its
    /// predicates and branches read and writes what its branches write. A
    /// `PathTransform` below the element's own fields reads and writes the
    /// field its path starts at.
    #[must_use]
    pub fn footprint(&self) -> FieldFootprint {
        let named = |reads: &[&String], writes: &[&String]| FieldFootprint {
            reads: reads.iter().map(|name| (*name).clone()).collect(),
            writes: writes.iter().map(|name| (*name).clone()).collect(),
            ..FieldFootprint::default()
        };
        match self {
            Self::RenameField { old_key, new_key } => named(&[old_key], &[old_key, new_key]),
            Self::DropField { key } => named(&[], &[key]),
            Self::AddField { key, .. } => named(&[key], &[key]),
            Self::KeepFields { .. } => FieldFootprint {
                writes_others: true,
                ..FieldFootprint::default()
            },
            Self::ApplyExpr { key, expr, .. } => named(&[key], &[key]).reading(expr),
            Self::ComputeField {
                target_key, expr, ..
            } => named(&[], &[target_key]).reading(expr),
            Self::PathTransform { path, inner } => path.first().map_or_else(
                || inner.footprint(),
                |field| {
                    let inner = inner.footprint();
                    FieldFootprint {
                        reads_instance: inner.reads_instance,
                        by_id: inner.by_id,
                        ..named(&[field], &[field])
                    }
                },
            ),
            Self::Case { branches } => {
                branches
                    .iter()
                    .fold(FieldFootprint::default(), |all, branch| {
                        branch
                            .transforms
                            .iter()
                            .fold(all.reading(&branch.predicate), |all, transform| {
                                all.with(transform.footprint())
                            })
                    })
            }
            Self::MapReferences { field, .. } => named(&[field], &[field]),
        }
    }
}

/// Whether `expr` reads elements other than the one it runs at, through a
/// graph builtin.
///
/// That is one it applies, or a free variable the evaluator resolves to one
/// ([`panproto_expr::BuiltinOp::from_name`]), as `let f = edge in f "self"
/// "b"` does. A builtin is a graph builtin when the instance resolver that
/// evaluates expressions over an instance answers it.
#[must_use]
pub fn reads_the_instance(expr: &panproto_expr::Expr) -> bool {
    named_graph_builtin(expr) || applies_graph_builtin(expr)
}

fn named_graph_builtin(expr: &panproto_expr::Expr) -> bool {
    panproto_expr::free_vars(expr).iter().any(|name| {
        panproto_expr::BuiltinOp::from_name(name).is_some_and(crate::instance_env::is_graph_builtin)
    })
}

fn applies_graph_builtin(expr: &panproto_expr::Expr) -> bool {
    use panproto_expr::Expr;
    match expr {
        Expr::Var(_) | Expr::Lit(_) => false,
        Expr::Lam(_, body) | Expr::Field(body, _) => applies_graph_builtin(body),
        Expr::App(left, right) | Expr::Index(left, right) => {
            applies_graph_builtin(left) || applies_graph_builtin(right)
        }
        Expr::Record(fields) => fields.iter().any(|(_, value)| applies_graph_builtin(value)),
        Expr::List(items) => items.iter().any(applies_graph_builtin),
        Expr::Match { scrutinee, arms } => {
            applies_graph_builtin(scrutinee)
                || arms.iter().any(|(_, body)| applies_graph_builtin(body))
        }
        Expr::Let { value, body, .. } => {
            applies_graph_builtin(value) || applies_graph_builtin(body)
        }
        Expr::Builtin(op, arguments) => {
            crate::instance_env::is_graph_builtin(*op)
                || arguments.iter().any(applies_graph_builtin)
        }
    }
}

/// The field names the qualified alias leaves out: a field of one of these
/// names is bound under its own name alone.
const UNQUALIFIED: [&str; 4] = ["attrs", "name", "$type", "parents"];

/// The names an expression reads an element's field `key` under: its own,
/// and `attrs.{key}` unless `key` is one of [`UNQUALIFIED`].
fn names_of_field(key: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(key.to_owned())
        .chain((!UNQUALIFIED.contains(&key)).then(|| format!("attrs.{key}")))
}

/// The qualified name an expression reads the entry `key` of the record an
/// element's field `attrs` holds under; it reads the entry under `key` too
/// where the element holds no field `key`.
fn qualified_attrs_entry(key: &str) -> String {
    format!("attrs.{key}")
}

/// The fields of an element that a free variable `name` of an expression
/// binds.
///
/// The element holds the fields (and children) `present` says it holds.
/// This is the inverse of the rules by which every binding of an
/// expression's environment is built ([`build_env_from_extra_fields`] and
/// the transform contexts). A name binds the field of that name, the field it qualifies
/// under `attrs.`, and the field `attrs` itself, whose entries are bound
/// under their qualified names and under their own where no field has it.
#[must_use]
pub fn fields_named(name: &str, present: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
    let mut fields = BTreeSet::new();
    if present(name) {
        fields.insert(name.to_owned());
    }
    let qualified = name.strip_prefix("attrs.");
    if let Some(key) = qualified
        && present(key)
        && names_of_field(key).any(|bound| bound == name)
    {
        fields.insert(key.to_owned());
    }
    if present("attrs") && (qualified.is_some() || !present(name)) && name != "attrs" {
        fields.insert("attrs".to_owned());
    }
    fields
}

#[cfg(test)]
mod footprint_routes {
    //! Every route by which an expression of a program reads the element it
    //! runs at, and what the footprint makes of it.

    use std::sync::Arc;

    use panproto_expr::{BuiltinOp, Expr, Literal};

    use super::{CaseBranch, FieldFootprint, FieldTransform};

    fn var(name: &str) -> Expr {
        Expr::Var(Arc::from(name))
    }

    fn is_one(expr: Expr) -> Expr {
        Expr::Builtin(BuiltinOp::Eq, vec![expr, Expr::Lit(Literal::Int(1))])
    }

    /// The footprint of a guard reading `predicate` that rewrites `a`.
    fn guarded(predicate: Expr) -> FieldFootprint {
        FieldTransform::Case {
            branches: vec![CaseBranch {
                predicate,
                transforms: vec![FieldTransform::ApplyExpr {
                    key: "a".into(),
                    expr: var("a"),
                    inverse: Some(var("a")),
                    coercion_class: panproto_gat::CoercionClass::Iso,
                }],
            }],
        }
        .footprint()
    }

    /// The fields `footprint` reads at an element holding `fields`.
    fn read(footprint: &FieldFootprint, fields: &[&str]) -> Vec<String> {
        footprint
            .fields_read(&|name| fields.contains(&name))
            .into_iter()
            .collect()
    }

    #[test]
    fn a_name_reads_the_field_of_that_name() {
        let footprint = guarded(is_one(var("b")));
        assert_eq!(read(&footprint, &["a", "b", "c"]), ["a", "b"]);
        assert!(footprint.writes.contains("a"));
        assert!(!footprint.reads_instance && !footprint.reads_element);
    }

    #[test]
    fn a_qualified_name_reads_the_field_it_qualifies() {
        let footprint = guarded(is_one(var("attrs.b")));
        assert_eq!(read(&footprint, &["a", "b"]), ["a", "b"]);
        assert_eq!(read(&footprint, &["a", "attrs"]), ["a", "attrs"]);
    }

    #[test]
    fn a_name_may_read_an_entry_of_the_attrs_field() {
        let footprint = guarded(is_one(var("level")));
        assert_eq!(read(&footprint, &["a", "level"]), ["a", "level"]);
        assert_eq!(read(&footprint, &["a", "attrs"]), ["a", "attrs"]);
    }

    #[test]
    fn a_name_reserved_from_qualification_reads_only_itself_qualified() {
        let footprint = guarded(is_one(var("attrs.name")));
        assert_eq!(read(&footprint, &["a", "name"]), ["a"]);
        assert_eq!(read(&footprint, &["a", "name", "attrs"]), ["a", "attrs"]);
    }

    #[test]
    fn self_reads_the_whole_element() {
        assert!(guarded(is_one(var("self"))).reads_element);
        assert!(guarded(is_one(Expr::Field(Box::new(var("self")), Arc::from("b")))).reads_element);
    }

    #[test]
    fn a_projection_reads_the_field_it_projects_from() {
        let footprint = guarded(is_one(Expr::Field(Box::new(var("r")), Arc::from("b"))));
        assert_eq!(read(&footprint, &["a", "b", "r"]), ["a", "r"]);
        let indexed = guarded(is_one(Expr::Index(
            Box::new(var("xs")),
            Box::new(Expr::Lit(Literal::Int(0))),
        )));
        assert_eq!(read(&indexed, &["a", "xs"]), ["a", "xs"]);
    }

    #[test]
    fn a_name_bound_in_the_expression_reads_nothing() {
        let bound = Expr::Let {
            name: Arc::from("x"),
            value: Box::new(var("b")),
            body: Box::new(is_one(var("x"))),
        };
        let footprint = guarded(bound);
        assert_eq!(read(&footprint, &["a", "b", "x"]), ["a", "b"]);
        let shadowed = Expr::Let {
            name: Arc::from("edge"),
            value: Box::new(Expr::Lit(Literal::Int(1))),
            body: Box::new(is_one(var("edge"))),
        };
        assert!(!guarded(shadowed).reads_instance);
    }

    #[test]
    fn a_graph_builtin_on_an_element_named_by_id_reads_by_id() {
        let counted = |at: Expr| guarded(is_one(Expr::Builtin(BuiltinOp::EdgeCount, vec![at])));
        assert!(counted(Expr::Lit(Literal::Int(0))).by_id.any);
        assert!(counted(var("b")).by_id.any);
        assert!(!counted(Expr::Lit(Literal::Str("self".into()))).by_id.any);
        assert!(guarded(is_one(var("edge"))).by_id.any);
        assert!(!guarded(is_one(var("b"))).by_id.any);
        let below = |at: Expr| guarded(is_one(Expr::Builtin(BuiltinOp::Children, vec![at])));
        assert_eq!(
            below(Expr::Lit(Literal::Int(3))).by_id.fields_below,
            std::collections::BTreeSet::from([3])
        );
        assert!(!below(Expr::Lit(Literal::Int(3))).by_id.fields_below_any);
        assert!(below(var("b")).by_id.fields_below_any);
        assert!(
            !below(Expr::Lit(Literal::Str("self".into())))
                .by_id
                .fields_below_any
        );
        assert!(counted(var("b")).by_id.fields_below.is_empty());
        assert!(!counted(var("b")).by_id.fields_below_any);
        assert!(guarded(is_one(var("edge"))).by_id.fields_below_any);
    }

    #[test]
    fn a_graph_builtin_applied_reads_the_instance() {
        let anchor = Expr::Builtin(
            BuiltinOp::Anchor,
            vec![Expr::Lit(Literal::Str("self".into()))],
        );
        assert!(guarded(is_one(anchor)).reads_instance);
    }

    #[test]
    fn a_graph_builtin_named_as_a_value_reads_the_instance() {
        let applied = Expr::Let {
            name: Arc::from("f"),
            value: Box::new(var("edge")),
            body: Box::new(is_one(Expr::App(
                Box::new(Expr::App(
                    Box::new(var("f")),
                    Box::new(Expr::Lit(Literal::Str("self".into()))),
                )),
                Box::new(Expr::Lit(Literal::Str("b".into()))),
            ))),
        };
        let footprint = guarded(applied);
        assert!(footprint.reads_instance, "{footprint:?}");
        assert!(guarded(is_one(var("children"))).reads_instance);
    }

    #[test]
    fn a_survival_predicate_reads_by_the_same_routes() {
        let footprint = FieldFootprint::of_predicate(&is_one(var("attrs.b")));
        assert_eq!(read(&footprint, &["b"]), ["b"]);
        assert!(FieldFootprint::of_predicate(&is_one(var("edge_count"))).reads_instance);
    }
}

/// Collect the present values of a node's immediate children, keyed by
/// column name (the edge's name, else its target vertex).
///
/// This is the dependent-sum projection from the total fiber over vertex
/// `v` in the Grothendieck fibration. In the W-type model, a node at `v`
/// with children via edges `e_i: v -> w_i` has total fiber
///
/// ```text
/// Fiber(v) = ExtraFields(v) x Product_{i} Fiber(w_i)
/// ```
///
/// This function projects the leaf (scalar) components of the product
/// into a flat map, making them available to fiber endomorphisms (field
/// transforms). Only children with a present leaf value are bound;
/// structural children (objects, arrays) are omitted. A name two or more
/// arcs carry binds the [`Value::List`] of their present values in arc
/// order, never the last of them, and a name the node's `extra_fields`
/// hold binds nothing here, since the field wins.
///
/// For the structural components too, an array-of-objects child bound as
/// a [`Value::List`] of [`Value::Unknown`] being what a parent-level
/// aggregate needs, use [`collect_child_values`].
#[must_use]
pub fn collect_scalar_child_values(instance: &WInstance, node_id: u32) -> HashMap<String, Value> {
    bind_children(
        None,
        &TreeChildren::new(instance),
        node_id,
        &Demand::Names(BTreeSet::new()),
    )
    .values
}

/// Collect a node's immediate children, keyed by column name, including
/// the structural ones.
///
/// [`collect_scalar_child_values`] projects only the leaf components of
/// the fiber, so a child that is an object or an array of objects binds to
/// nothing and a parent-level aggregate over it (the minimum and maximum
/// of a field across an array of child records, say) cannot be written at
/// all. This function materializes those children as well, as
/// [`node_to_value`] does: an ordered collection becomes a [`Value::List`]
/// and a record becomes a [`Value::Unknown`], recursively.
/// [`value_to_expr_literal`] carries both through structurally, so `map`
/// and `fold` and field projection reach them directly.
///
/// Materializing a subtree is not free, so `wanted` bounds the work: a
/// structural child is materialized only when its name appears in that
/// set, which callers derive from the free variables of the expressions
/// about to run. `None` materializes every child, which is what a
/// reference to the whole fiber (`self`) needs. Present children are always
/// included, so an empty `wanted` gives exactly
/// [`collect_scalar_child_values`]. A name two or more arcs carry binds
/// the list of the bindings of its arcs, in arc order.
#[must_use]
pub fn collect_child_values(
    schema: Option<&Schema>,
    instance: &WInstance,
    node_id: u32,
    wanted: Option<&std::collections::HashSet<String>>,
) -> HashMap<String, Value> {
    let demand = wanted.map_or(Demand::All, |w| Demand::Names(w.iter().cloned().collect()));
    bind_children(schema, &TreeChildren::new(instance), node_id, &demand).values
}

/// Materialize a node's subtree as a [`Value`].
///
/// Mirrors the shape decisions `to_json` makes, so what an expression sees
/// under a structural child is what serialization would emit for it: a
/// present leaf is its value, a null or absent one is [`Value::Null`], an
/// ordered collection is a [`Value::List`] of its children in arc order,
/// and anything else is a [`Value::Unknown`] of its children and
/// `extra_fields`, with `extra_fields` taking precedence on a key collision
/// exactly as in `to_json`. Two or more children under one label make a
/// collection only when that label is not a single-valued field of the
/// node's anchor (a named outgoing schema edge the schema does not order);
/// on such a field `to_json` refuses the node with
/// [`ParseError::MultipleValuesOnField`](crate::ParseError), while this
/// function, which cannot refuse, keeps the node a record and binds the
/// field to the list of its values, in arc order.
#[must_use]
pub fn node_to_value(schema: Option<&Schema>, instance: &WInstance, node_id: u32) -> Value {
    if !instance.nodes.contains_key(&node_id) {
        return Value::Null;
    }
    materialize_tree(schema, &TreeChildren::new(instance), node_id)
}

/// Build an expression evaluation environment from the full fiber over a
/// vertex: both `extra_fields` and scalar child values.
///
/// The binding order is `child_scalars` first, then `extra_fields`. This
/// ensures that `extra_fields` take precedence on key collision, which
/// is correct because `extra_fields` may contain values modified by
/// earlier transforms in the same sequence, and the transform pipeline
/// must see the most recent values.
///
/// Categorically, this constructs the left-biased coproduct injection
/// `ExtraFields + ChildScalars → Env` where `ExtraFields` has priority:
/// both maps contribute bindings, but on key collision the `ExtraFields`
/// value wins. This models the fiber projection
/// `π : ExtraFields(v) × Π_e Fiber(target(e)) → Env` where
/// `ExtraFields` carries transform-local state and `ChildScalars`
/// carries the dependent-sum projection of the structural children.
///
/// The whole fiber is additionally bound as `self`, so an expression can
/// reach a field it also names directly, `self.timeMs` and `timeMs` being
/// the same binding, and so that a name colliding with a builtin or a
/// reserved word stays reachable. A field genuinely called `self` wins
/// over the handle, since the flat bindings are applied last.
///
/// Every value is converted, and a value with no expression literal
/// ([`value_to_expr_literal`]) is left unbound rather than given an
/// invented one, so an expression reading it fails as reading an unbound
/// name. The restrict engines convert on demand instead, and refuse such a
/// read before evaluating ([`RestrictError::ValueNotExpressible`]).
#[must_use]
pub fn build_env_with_children(
    fields: &HashMap<String, Value>,
    child_scalars: &HashMap<String, Value>,
) -> panproto_expr::Env {
    // Start with child scalars, then overlay extra_fields so that
    // extra_fields take precedence.
    let mut combined = child_scalars.clone();
    for (key, val) in fields {
        combined.insert(key.clone(), val.clone());
    }
    let this = Value::Unknown(combined.clone());
    let mut env = panproto_expr::Env::new();
    if let Ok(lit) = value_to_expr_literal(&this) {
        env = env.extend(std::sync::Arc::from("self"), lit);
    }
    extend_env_from_extra_fields(env, &combined)
}

/// Build an evaluation environment from a node's `extra_fields`.
///
/// Each field is bound as a top-level variable. If an `attrs` field
/// contains a `Value::Unknown` map, its entries are also bound with
/// qualified names (e.g., `attrs.level`).
///
/// Those qualified names are a compatibility surface, not the primary
/// access path. They exist because `Value::Unknown` used to convert to
/// `Literal::Null`, so a genuine field projection — `Expr::Field` over
/// `attrs` — failed with "expected record, got null", and reaching a
/// nested entry required a flattened variable whose name happened to
/// contain a dot. [`value_to_expr_literal`] is now structure-preserving,
/// so `attrs` binds to a `Literal::Record` and field projection resolves
/// natively; the qualified bindings are redundant with it rather than
/// load-bearing. They are kept so that an expression already written
/// against the flattened names keeps working, and because the flat
/// aliasing also serves records that are *not* nested under `attrs`.
#[must_use]
pub fn build_env_from_extra_fields(fields: &HashMap<String, Value>) -> panproto_expr::Env {
    extend_env_from_extra_fields(panproto_expr::Env::new(), fields)
}

/// [`build_env_from_extra_fields`] onto an existing environment, so a
/// caller can seed bindings that the field bindings then take precedence
/// over.
#[must_use]
pub fn extend_env_from_extra_fields(
    base: panproto_expr::Env,
    fields: &HashMap<String, Value>,
) -> panproto_expr::Env {
    let mut env = base;
    for (key, val) in fields {
        let Ok(lit) = value_to_expr_literal(val) else {
            continue;
        };
        // The flat key, and attrs.key so predicates work regardless of
        // nesting style.
        for name in names_of_field(key) {
            env = env.extend(std::sync::Arc::from(name.as_str()), lit.clone());
        }
    }
    // Also bind nested "attrs" entries as both qualified and flat
    if let Some(Value::Unknown(attrs)) = fields.get("attrs") {
        for (key, val) in attrs {
            let Ok(lit) = value_to_expr_literal(val) else {
                continue;
            };
            let qualified = qualified_attrs_entry(key);
            env = env.extend(std::sync::Arc::from(qualified.as_str()), lit.clone());
            // Also bind as flat key if not already present
            if !fields.contains_key(key) {
                env = env.extend(std::sync::Arc::from(key.as_str()), lit);
            }
        }
    }
    env
}

/// A value with no expression literal: a content link, a blob, a token, an
/// opaque value or a labelled null, at any depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a {value_type} has no expression literal")]
pub struct NotExpressible {
    /// The type name of the value ([`Value::type_name`]).
    pub value_type: &'static str,
}

/// Convert an instance `Value` to a `panproto_expr::Literal` for expression
/// evaluation.
///
/// The conversion is structure-preserving on the two container
/// variants: `Value::List` maps to `Literal::List` and `Value::Unknown`
/// maps to `Literal::Record`, in both cases converting the contents
/// recursively. This makes list- and record-valued fields reachable by
/// `map` / `fold` / `head` and by field projection, rather than
/// collapsing them to a scalar before the expression ever runs. The exact
/// variants map to their literals: `Value::Decimal`, `Value::BigInt` and
/// `Value::Temporal` to `Literal::Decimal`, `Literal::BigInt` and
/// `Literal::Temporal`.
///
/// Record fields are emitted in sorted key order. `Value::Unknown` is
/// backed by a `HashMap`, whose iteration order varies between runs, so
/// sorting is what makes the conversion a function: the same map always
/// yields the same `Literal::Record`, and equality and hashing over the
/// result are stable.
///
/// ```
/// use panproto_inst::{Value, value_to_expr_literal};
/// use panproto_expr::Literal;
///
/// assert_eq!(value_to_expr_literal(&Value::Int(3)), Ok(Literal::Int(3)));
/// let token = value_to_expr_literal(&Value::Token("red".into())).unwrap_err();
/// assert_eq!(token.value_type, "token");
/// ```
///
/// # Errors
///
/// [`NotExpressible`] for a `Value::CidLink`, `Value::Blob`,
/// `Value::Token`, `Value::Opaque` or `Value::LabeledNull`, which have no
/// faithful `Literal` counterpart, naming the first one found (a container
/// is searched in order). No value is invented in its place.
pub fn value_to_expr_literal(val: &Value) -> Result<panproto_expr::Literal, NotExpressible> {
    use panproto_expr::Literal;
    Ok(match val {
        Value::Bool(b) => Literal::Bool(*b),
        Value::Int(i) => Literal::Int(*i),
        Value::Float(f) => Literal::Float(*f),
        Value::Str(s) => Literal::Str(s.clone()),
        Value::Bytes(b) => Literal::Bytes(b.clone()),
        Value::Null => Literal::Null,
        Value::Decimal(d) => Literal::Decimal(d.clone()),
        Value::BigInt(b) => Literal::BigInt(b.clone()),
        Value::Temporal(t) => Literal::Temporal(t.clone()),
        Value::List(items) => Literal::List(
            items
                .iter()
                .map(value_to_expr_literal)
                .collect::<Result<_, _>>()?,
        ),
        Value::Unknown(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let mut fields = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                fields.push((std::sync::Arc::from(k.as_str()), value_to_expr_literal(v)?));
            }
            Literal::Record(fields)
        }
        Value::CidLink(_)
        | Value::Blob { .. }
        | Value::Token(_)
        | Value::Opaque { .. }
        | Value::LabeledNull(_) => {
            return Err(NotExpressible {
                value_type: val.type_name(),
            });
        }
    })
}

/// Convert a `panproto_expr::Literal` back to an instance `Value`.
///
/// The inverse direction of [`value_to_expr_literal`], and
/// structure-preserving on the same containers: `Literal::List` maps to
/// `Value::List` and `Literal::Record` to `Value::Unknown`, recursively.
/// An expression that *returns* a list of records — the shape produced
/// by `map (\x -> { .. }) xs` — is therefore written back as structured
/// data rather than collapsing to a null.
///
/// A float stays a float, integral or not: the column a value is written
/// to decides its kind ([`coerce_value`](crate::value::coerce::coerce_value)),
/// not the evaluator. A float keeps its bits, a NaN included: a NaN that
/// evaluation computed is already the canonical quiet NaN
/// [`CANONICAL_NAN`](crate::value::CANONICAL_NAN) (bits
/// `0x7ff8000000000000`), so two computed NaN cells are equal value for
/// value and digest for digest, and a NaN that a transform read from a
/// cell and returned unchanged is written back with the bits it had.
///
/// `Literal::Closure` has no instance counterpart and converts to
/// `Value::Null`: a closure is an intermediate of evaluation, never a
/// value that should be persisted into a record.
///
/// ```
/// use panproto_inst::{Value, expr_literal_to_value};
/// use panproto_expr::Literal;
///
/// assert_eq!(expr_literal_to_value(&Literal::Float(2.0)), Value::Float(2.0));
/// let odd_nan = f64::from_bits(0xfff8_0000_0000_1234);
/// let Value::Float(x) = expr_literal_to_value(&Literal::Float(odd_nan)) else {
///     unreachable!()
/// };
/// assert_eq!(x.to_bits(), 0xfff8_0000_0000_1234);
/// ```
#[must_use]
pub fn expr_literal_to_value(lit: &panproto_expr::Literal) -> Value {
    match lit {
        panproto_expr::Literal::Bool(b) => Value::Bool(*b),
        panproto_expr::Literal::Int(i) => Value::Int(*i),
        panproto_expr::Literal::Float(f) => Value::Float(*f),
        panproto_expr::Literal::Str(s) => Value::Str(s.clone()),
        panproto_expr::Literal::Bytes(b) => Value::Bytes(b.clone()),
        panproto_expr::Literal::List(items) => {
            Value::List(items.iter().map(expr_literal_to_value).collect())
        }
        panproto_expr::Literal::Record(fields) => Value::Unknown(
            fields
                .iter()
                .map(|(k, v)| (k.to_string(), expr_literal_to_value(v)))
                .collect(),
        ),
        panproto_expr::Literal::Null | panproto_expr::Literal::Closure { .. } => Value::Null,
        panproto_expr::Literal::Decimal(d) => Value::Decimal(d.clone()),
        panproto_expr::Literal::BigInt(b) => Value::BigInt(b.clone()),
        panproto_expr::Literal::Temporal(t) => Value::Temporal(t.clone()),
    }
}

// ---------------------------------------------------------------------------
// Left Kan extension (Σ_F) for W-type instances
// ---------------------------------------------------------------------------

/// The image of a source vertex under total extension.
///
/// An explicit remap wins. Otherwise the vertex maps identically exactly
/// when the target schema contains it.
pub(crate) fn extension_vertex_image(
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    vertex: &Name,
) -> Option<Name> {
    migration.vertex_remap.get(vertex).cloned().or_else(|| {
        tgt_schema
            .vertices
            .contains_key(vertex)
            .then(|| vertex.clone())
    })
}

/// The image of a source edge under total extension.
///
/// A severed edge has none. Otherwise an explicit remap wins, and with no
/// remap the edge has an image exactly when the target has one edge between
/// the images of its endpoints.
pub(crate) fn extension_edge_image(
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    edge: &Edge,
) -> Option<Edge> {
    if migration.severed.contains(edge) {
        return None;
    }
    if let Some(image) = migration.edge_remap.get(edge) {
        return Some(image.clone());
    }
    let src = extension_vertex_image(tgt_schema, migration, &edge.src)?;
    let tgt = extension_vertex_image(tgt_schema, migration, &edge.tgt)?;
    let candidates = tgt_schema.edges_between(src.as_str(), tgt.as_str());
    (candidates.len() == 1).then(|| candidates[0].clone())
}

/// Complete the structural part of `migration` with every unique direct
/// image its two schemas determine.
///
/// This is the migration plan total extension executes. Source elements for
/// which it still contains no map are the elements total extension refuses;
/// the partial forms omit and report them.
pub(crate) fn total_extension_migration(
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
) -> CompiledMigration {
    let mut total = migration.clone();

    // A field rename is also the structural image of the corresponding
    // attribute arrow in the table encoding. Record that image before the
    // ordinary vertex pass so the value vertex travels with its column.
    let mut source_edges: Vec<&Edge> = src_schema.edges.keys().collect();
    source_edges.sort_unstable();
    for edge in &source_edges {
        if total.edge_remap.contains_key(*edge) || total.severed.contains(*edge) {
            continue;
        }
        let Some(source_name) = edge.name.as_deref() else {
            continue;
        };
        let mut image_name = source_name.to_string();
        for transform in migration.value_transforms(&edge.src) {
            if let FieldTransform::RenameField { old_key, new_key } = transform
                && image_name == old_key
            {
                image_name = new_key;
            }
        }
        if image_name == source_name {
            continue;
        }
        let Some(parent) = extension_vertex_image(tgt_schema, &total, &edge.src) else {
            continue;
        };
        let candidates: Vec<&Edge> = tgt_schema
            .edges
            .keys()
            .filter(|candidate| {
                candidate.src == parent
                    && candidate.kind == edge.kind
                    && candidate.name.as_deref() == Some(image_name.as_str())
            })
            .collect();
        if candidates.len() == 1 {
            let image = candidates[0].clone();
            total
                .vertex_remap
                .entry(edge.tgt.clone())
                .or_insert_with(|| image.tgt.clone());
            total.edge_remap.insert((*edge).clone(), image);
        }
    }

    let mut vertices: Vec<&Name> = src_schema.vertices.keys().collect();
    vertices.sort_unstable();
    for vertex in vertices {
        if let Some(image) = extension_vertex_image(tgt_schema, migration, vertex) {
            if !total.vertex_remap.contains_key(vertex) && image != *vertex {
                total.vertex_remap.insert(vertex.clone(), image.clone());
            }
            total.surviving_verts.insert(image);
        }
    }
    for edge in source_edges {
        if total.edge_remap.contains_key(edge) {
            continue;
        }
        if let Some(image) = extension_edge_image(tgt_schema, &total, edge) {
            if image == *edge {
                total.surviving_edges.insert(edge.clone());
            } else {
                total.edge_remap.insert(edge.clone(), image);
            }
        }
    }
    // When an edge survives identically and another source edge maps onto
    // it, spell the identity image out. This keeps the edge in the source
    // domain as well as the target image domain of the compiled functor.
    let overlapping_images: Vec<Edge> = src_schema
        .edges
        .keys()
        .filter(|edge| {
            total
                .edge_remap
                .iter()
                .any(|(source, image)| source != *edge && image == *edge)
        })
        .cloned()
        .collect();
    for edge in overlapping_images {
        total.edge_remap.entry(edge.clone()).or_insert(edge);
    }
    total
}

/// Left Kan extension (`Sigma_F`) for W-type instances.
///
/// Pushes a W-type instance forward along a migration morphism, mapping
/// every source node into the target schema and remapping anchors and edges
/// according to the compiled migration.
///
/// This is a *total* operation. Left Kan extension along a total functor
/// never deletes: every source node's anchor must be either remapped
/// (present as a key in `vertex_remap`) or surviving (present in
/// `surviving_verts`). A node whose anchor satisfies neither has no image in
/// the target schema, and rather than drop it silently `wtype_extend`
/// returns [`RestrictError::UnmappedAnchor`]. Callers that genuinely want
/// partial extension — keeping the mappable nodes and learning which nodes
/// were dropped — should use [`wtype_extend_partial`] instead.
///
/// The input and output are validated against `src_schema` and `tgt_schema`
/// under their respective protocols.
///
/// Refusing an element with no image follows the explicit validation pattern
/// of CQL `Mapping.validate`; related boundary precedents include Avro's
/// `avrospec`, Protocol Buffers' `protobufprotojson`, EMF `XMLResource`, and
/// the DPO dangling condition. Deletion is available through the partial
/// form. Skolemization, labelled nulls, and preservation as unknown are
/// different policies; none makes refusal a law uniformly across shapes.
///
/// # Errors
///
/// An arc whose edge the migration named no image for keeps its own kind and
/// name, and is dropped when the target carries no such edge between the
/// remapped anchors. It is never given a different label: resolving by anchors
/// alone would deliver the value under a sibling field's name.
///
/// Returns [`RestrictError::UnmappedAnchor`] if any source node's anchor has
/// no image, [`RestrictError::UnmappedEdge`] if an arc's label has no image,
/// [`RestrictError::RootPruned`] if the root itself cannot be mapped, another
/// [`RestrictError`] variant if edge resolution fails, or
/// [`RestrictError::Validation`] when either boundary does not validate.
pub fn wtype_extend(
    instance: &WInstance,
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    protocols: crate::BoundaryProtocols<'_>,
) -> Result<WInstance, RestrictError> {
    let total = total_extension_migration(src_schema, tgt_schema, migration);
    require_total_tree_elements(instance, tgt_schema, &total)?;
    let src_validation = crate::restrict_boundary::boundary_plan(src_schema, protocols.src);
    let plan =
        crate::RestrictPlan::compile_with_protocols(src_schema, tgt_schema, &total, protocols)?;
    let tgt_validation = crate::restrict_boundary::output_plan(
        &src_validation,
        tgt_schema,
        &plan.tgt_schema,
        protocols,
    );
    wtype_extend_validated(instance, &src_validation, &tgt_validation, &plan)
}

/// The extend of a W-type instance with no validation: the engine of
/// [`wtype_extend`].
///
/// It serves operations that already own their boundary policy, including
/// the W-type `Sigma_F` lifts in `panproto-mig`; that is why it is public.
///
/// # Errors
///
/// As [`wtype_extend`], without the validation failure.
pub fn wtype_extend_engine(
    instance: &WInstance,
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    protocols: crate::BoundaryProtocols<'_>,
) -> Result<WInstance, RestrictError> {
    let total = total_extension_migration(src_schema, tgt_schema, migration);
    require_total_tree_elements(instance, tgt_schema, &total)?;
    let plan =
        crate::RestrictPlan::compile_with_protocols(src_schema, tgt_schema, &total, protocols)?;
    wtype_extend_inner(instance, &plan, false).map(|(extended, _)| extended)
}

/// [`wtype_extend`] with both boundary validation plans and the migration
/// plan compiled already.
///
/// # Errors
///
/// [`RestrictError::PlanSchemaMismatch`] on the output side, before
/// anything runs, when `tgt_plan` was compiled for another schema than
/// `tgt_schema`; otherwise as [`wtype_extend`].
pub fn wtype_extend_validated(
    instance: &WInstance,
    src_plan: &crate::validation::ValidationPlan,
    tgt_plan: &crate::validation::ValidationPlan,
    plan: &crate::RestrictPlan,
) -> Result<WInstance, RestrictError> {
    use crate::restrict_boundary::{BoundarySide, require_passed, require_schema, unlimited};
    require_schema(src_plan, &plan.src_schema, BoundarySide::Input)?;
    require_schema(tgt_plan, &plan.tgt_schema, BoundarySide::Output)?;
    require_total_tree_elements(instance, plan.target(), plan.migration())?;
    let (budget, external) = unlimited();
    require_passed(
        src_plan.validate_tree(instance, &budget, &external),
        BoundarySide::Input,
    )?;
    let extended = wtype_extend_inner(instance, plan, false)?.0;
    require_passed(
        tgt_plan.validate_tree(&extended, &budget, &external),
        BoundarySide::Output,
    )?;
    Ok(extended)
}

/// Partial left Kan extension: extend what can be mapped, report the rest.
///
/// Like [`wtype_extend`], but instead of failing on an unmapped node or arc,
/// this variant omits it and records its [`crate::ViewRef`]. Arcs touching an
/// omitted node are omitted as well.
///
/// Use this variant when partial extension is intended, and inspect the
/// returned ids so the dropped nodes are surfaced rather than lost silently.
///
/// # Errors
///
/// Returns [`RestrictError::RootPruned`] if the root cannot be mapped, or
/// another [`RestrictError`] variant if an otherwise mapped element cannot
/// be extended.
pub fn wtype_extend_partial(
    instance: &WInstance,
    src_schema: &Schema,
    tgt_schema: &Schema,
    migration: &CompiledMigration,
    protocols: crate::BoundaryProtocols<'_>,
) -> Result<(WInstance, Vec<crate::ViewRef>), RestrictError> {
    let total = total_extension_migration(src_schema, tgt_schema, migration);
    let plan =
        crate::RestrictPlan::compile_with_protocols(src_schema, tgt_schema, &total, protocols)?;
    wtype_extend_inner(instance, &plan, true)
}

fn require_total_tree_elements(
    instance: &WInstance,
    target: &Schema,
    migration: &CompiledMigration,
) -> Result<(), RestrictError> {
    let mut ids: Vec<u32> = instance.nodes.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let node = &instance.nodes[&id];
        if extension_vertex_image(target, migration, &node.anchor).is_none() {
            return Err(RestrictError::UnmappedAnchor {
                anchor: node.anchor.clone(),
                node_id: id,
            });
        }
    }
    for (parent, child, edge) in &instance.arcs {
        if extension_edge_image(target, migration, edge).is_none() {
            return Err(RestrictError::UnmappedEdge {
                edge: Box::new(edge.clone()),
                element: crate::ViewRef::Arc {
                    parent: *parent,
                    child: *child,
                },
            });
        }
    }
    Ok(())
}

/// Shared implementation for [`wtype_extend`] and [`wtype_extend_partial`].
///
/// When `partial` is `false`, an unmapped-anchor node yields
/// [`RestrictError::UnmappedAnchor`]. When `partial` is `true`, such a node
/// is dropped and its id is collected into the returned vector.
fn wtype_extend_inner(
    instance: &WInstance,
    plan: &crate::RestrictPlan,
    partial: bool,
) -> Result<(WInstance, Vec<crate::ViewRef>), RestrictError> {
    let migration = plan.migration();
    let tgt_schema = plan.target();
    let mut dropped = Vec::new();
    let root_node = instance
        .nodes
        .get(&instance.root)
        .ok_or(RestrictError::RootPruned)?;
    if extension_vertex_image(tgt_schema, migration, &root_node.anchor).is_none() {
        if partial {
            return Err(RestrictError::RootPruned);
        }
        return Err(RestrictError::UnmappedAnchor {
            anchor: root_node.anchor.clone(),
            node_id: root_node.id,
        });
    }

    let children = TreeChildren::new(instance);
    let mut new_nodes: HashMap<u32, Node> = HashMap::with_capacity(instance.nodes.len());
    let mut child_fields = Vec::new();
    let mut ids: Vec<u32> = instance.nodes.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let node = &instance.nodes[&id];
        let mut new_node = node.clone();
        let Some(image) = extension_vertex_image(tgt_schema, migration, &node.anchor) else {
            if partial {
                dropped.push(crate::ViewRef::Node(id));
                continue;
            }
            return Err(RestrictError::UnmappedAnchor {
                anchor: node.anchor.clone(),
                node_id: id,
            });
        };
        new_node.anchor = image;
        let transforms = plan.program(&node.anchor);
        let ctx = if transforms.is_empty() {
            TransformContext::detached()
        } else {
            TransformContext::bound_tree(
                Some(plan.source()),
                &children,
                id,
                &transform_demand(transforms),
            )
        };
        let mut track = KeyTrack::default();
        plan.transform_tracked(&mut new_node, &node.anchor, &ctx, true, &mut track, None)?;
        child_fields.extend(take_child_fields(&mut new_node, &children, id, track));
        new_nodes.insert(id, new_node);
    }
    write_back_to_children(&mut new_nodes, &child_fields);

    let mut new_arcs: Vec<(u32, u32, Edge)> = Vec::with_capacity(instance.arcs.len());
    for &(parent, child, ref edge) in &instance.arcs {
        if !new_nodes.contains_key(&parent) || !new_nodes.contains_key(&child) {
            if partial {
                dropped.push(crate::ViewRef::Arc { parent, child });
            }
            continue;
        }
        let Some(image) = extension_edge_image(tgt_schema, migration, edge) else {
            let element = crate::ViewRef::Arc { parent, child };
            if partial {
                dropped.push(element);
                continue;
            }
            return Err(RestrictError::UnmappedEdge {
                edge: Box::new(edge.clone()),
                element,
            });
        };
        new_arcs.push((parent, child, image));
    }

    // Handle fans similarly to restrict's reconstruct_fans
    let surviving_ids: FxHashSet<u32> = new_nodes.keys().copied().collect();
    let empty_ancestors = FxHashMap::default();
    let new_fans = reconstruct_fans(
        instance,
        &surviving_ids,
        &empty_ancestors,
        migration,
        tgt_schema,
    )?;

    let new_schema_root = extension_vertex_image(tgt_schema, migration, &instance.schema_root)
        .unwrap_or_else(|| instance.schema_root.clone());

    dropped.sort_unstable();
    dropped.dedup();

    Ok((
        WInstance::new(
            new_nodes,
            new_arcs,
            new_fans,
            instance.root,
            new_schema_root,
        ),
        dropped,
    ))
}

#[cfg(test)]
mod tests {
    /// The tree engine over the plan of `(src, tgt, migration)`.
    fn restrict_engine(
        instance: &WInstance,
        src: &Schema,
        tgt: &Schema,
        migration: &CompiledMigration,
    ) -> Result<WInstance, RestrictError> {
        let plan = crate::restrict_plan::RestrictPlan::compile(src, tgt, migration)?;
        wtype_restrict_with_plan(instance, &plan).map(|(view, _)| view)
    }

    use super::*;
    use crate::value::{FieldPresence, Value};

    /// Helper: build a simple 3-node instance (object with two string children).
    fn three_node_instance() -> WInstance {
        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, panproto_gat::Name::from("post:body")));
        nodes.insert(
            1,
            Node::new(1, "post:body.text")
                .with_value(FieldPresence::Present(Value::Str("hello".into()))),
        );
        nodes.insert(
            2,
            Node::new(2, "post:body.createdAt")
                .with_value(FieldPresence::Present(Value::Str("2024-01-01".into()))),
        );

        let arcs = vec![
            (
                0,
                1,
                Edge {
                    src: "post:body".into(),
                    tgt: "post:body.text".into(),
                    kind: "prop".into(),
                    name: Some("text".into()),
                },
            ),
            (
                0,
                2,
                Edge {
                    src: "post:body".into(),
                    tgt: "post:body.createdAt".into(),
                    kind: "prop".into(),
                    name: Some("createdAt".into()),
                },
            ),
        ];

        WInstance::new(
            nodes,
            arcs,
            vec![],
            0,
            panproto_gat::Name::from("post:body"),
        )
    }

    #[test]
    fn anchor_surviving_keeps_matching_nodes() {
        let inst = three_node_instance();
        let surviving_verts: HashSet<Name> = ["post:body", "post:body.text"]
            .iter()
            .map(|&s| Name::from(s))
            .collect();

        let result = anchor_surviving(&inst, &surviving_verts);
        assert_eq!(result.len(), 2);
        assert!(result.contains(&0));
        assert!(result.contains(&1));
        assert!(!result.contains(&2));
    }

    #[test]
    fn ancestor_contraction_direct_parent() {
        let inst = three_node_instance();
        let surviving: HashSet<u32> = [0, 1, 2].iter().copied().collect();
        let ancestors = ancestor_contraction(&inst, &surviving);
        assert_eq!(ancestors.get(&1), Some(&0));
        assert_eq!(ancestors.get(&2), Some(&0));
    }

    #[test]
    fn resolve_edge_unique() {
        use smallvec::smallvec;
        let mut between = HashMap::new();
        let edge = Edge {
            src: "a".into(),
            tgt: "b".into(),
            kind: "prop".into(),
            name: Some("x".into()),
        };
        between.insert((Name::from("a"), Name::from("b")), smallvec![edge.clone()]);

        let schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::new(),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between,
            ..Default::default()
        };

        let resolver = HashMap::new();
        let result = resolve_edge(&schema, &resolver, "a", "b");
        assert!(result.is_ok());
        assert_eq!(result.ok(), Some(edge));
    }

    #[test]
    fn resolve_edge_uses_resolver() {
        let schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::new(),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between: HashMap::new(),
            ..Default::default()
        };

        let resolved_edge = Edge {
            src: "a".into(),
            tgt: "b".into(),
            kind: "prop".into(),
            name: Some("resolved".into()),
        };
        let mut resolver = HashMap::new();
        resolver.insert((Name::from("a"), Name::from("b")), resolved_edge.clone());

        let result = resolve_edge(&schema, &resolver, "a", "b");
        assert!(result.is_ok());
        assert_eq!(result.ok(), Some(resolved_edge));
    }

    // --- wtype_extend tests ---

    #[allow(clippy::unwrap_used)]
    fn make_test_schema(vertices: &[&str], edges: &[Edge]) -> Schema {
        use smallvec::smallvec;
        let mut between = HashMap::new();
        for edge in edges {
            between
                .entry((Name::from(&*edge.src), Name::from(&*edge.tgt)))
                .or_insert_with(|| smallvec![])
                .push(edge.clone());
        }
        Schema {
            protocol: "test".into(),
            vertices: vertices
                .iter()
                .map(|&v| {
                    (
                        Name::from(v),
                        panproto_schema::Vertex {
                            id: Name::from(v),
                            kind: Name::from("object"),
                            nsid: None,
                        },
                    )
                })
                .collect(),
            edges: edges.iter().map(|e| (e.clone(), e.kind.clone())).collect(),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between,
            ..Default::default()
        }
    }

    fn schema_for_instance(instance: &WInstance) -> Schema {
        let vertices: HashMap<_, _> = instance
            .nodes
            .values()
            .map(|node| {
                (
                    node.anchor.clone(),
                    panproto_schema::Vertex {
                        id: node.anchor.clone(),
                        kind: Name::from("object"),
                        nsid: None,
                    },
                )
            })
            .collect();
        let edges: BTreeSet<Edge> = instance
            .arcs
            .iter()
            .map(|(_, _, edge)| edge.clone())
            .collect();
        let mut between = HashMap::new();
        for edge in &edges {
            between
                .entry((edge.src.clone(), edge.tgt.clone()))
                .or_insert_with(SmallVec::new)
                .push(edge.clone());
        }
        Schema {
            protocol: "test".into(),
            vertices,
            edges: edges
                .into_iter()
                .map(|edge| (edge.clone(), edge.kind))
                .collect(),
            between,
            ..Schema::default()
        }
    }

    fn object_protocol() -> panproto_schema::Protocol {
        panproto_schema::Protocol {
            non_value_kinds: BTreeSet::from(["object".to_owned()]),
            ..panproto_schema::Protocol::default()
        }
    }

    fn extend_engine(
        instance: &WInstance,
        target: &Schema,
        migration: &CompiledMigration,
    ) -> Result<WInstance, RestrictError> {
        let source = schema_for_instance(instance);
        let protocol = object_protocol();
        wtype_extend_engine(
            instance,
            &source,
            target,
            migration,
            crate::BoundaryProtocols {
                src: &protocol,
                tgt: &protocol,
            },
        )
    }

    fn extend_partial(
        instance: &WInstance,
        target: &Schema,
        migration: &CompiledMigration,
    ) -> Result<(WInstance, Vec<crate::ViewRef>), RestrictError> {
        let source = schema_for_instance(instance);
        let protocol = object_protocol();
        wtype_extend_partial(
            instance,
            &source,
            target,
            migration,
            crate::BoundaryProtocols {
                src: &protocol,
                tgt: &protocol,
            },
        )
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_identity_migration() {
        let inst = three_node_instance();
        let edge_text = Edge {
            src: "post:body".into(),
            tgt: "post:body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        let edge_time = Edge {
            src: "post:body".into(),
            tgt: "post:body.createdAt".into(),
            kind: "prop".into(),
            name: Some("createdAt".into()),
        };
        let surviving_edges = HashSet::from([edge_text.clone(), edge_time.clone()]);
        let schema = make_test_schema(
            &["post:body", "post:body.text", "post:body.createdAt"],
            &[edge_text, edge_time],
        );
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([
                Name::from("post:body"),
                Name::from("post:body.text"),
                Name::from("post:body.createdAt"),
            ]),
            surviving_edges,
            vertex_remap: HashMap::new(),
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };
        let result = extend_engine(&inst, &schema, &migration).unwrap();
        assert_eq!(result.node_count(), 3);
        assert_eq!(result.arc_count(), 2);
        assert_eq!(result.schema_root, Name::from("post:body"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_with_vertex_remap() {
        let inst = three_node_instance();
        let tgt_edge_text = Edge {
            src: "article:body".into(),
            tgt: "article:body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        let tgt_edge_time = Edge {
            src: "article:body".into(),
            tgt: "article:body.createdAt".into(),
            kind: "prop".into(),
            name: Some("createdAt".into()),
        };
        let tgt_schema = make_test_schema(
            &[
                "article:body",
                "article:body.text",
                "article:body.createdAt",
            ],
            &[tgt_edge_text, tgt_edge_time],
        );
        let mut vertex_remap = HashMap::new();
        vertex_remap.insert(Name::from("post:body"), Name::from("article:body"));
        vertex_remap.insert(
            Name::from("post:body.text"),
            Name::from("article:body.text"),
        );
        vertex_remap.insert(
            Name::from("post:body.createdAt"),
            Name::from("article:body.createdAt"),
        );
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([
                Name::from("article:body"),
                Name::from("article:body.text"),
                Name::from("article:body.createdAt"),
            ]),
            surviving_edges: HashSet::new(),
            vertex_remap,
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };
        let result = extend_engine(&inst, &tgt_schema, &migration).unwrap();
        assert_eq!(result.node_count(), 3);
        assert_eq!(result.arc_count(), 2);
        assert_eq!(result.schema_root, Name::from("article:body"));
        assert_eq!(result.nodes[&0].anchor, Name::from("article:body"));
        assert_eq!(result.nodes[&1].anchor, Name::from("article:body.text"));
    }

    /// A vertex merge preserves the identities of both source nodes.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_preserves_nodes_under_a_contracting_vertex_map() {
        let inst = three_node_instance();
        let tgt_edge = Edge {
            src: "article:body".into(),
            tgt: "article:body.one".into(),
            kind: "prop".into(),
            name: Some("one".into()),
        };
        let tgt_schema = make_test_schema(&["article:body", "article:body.one"], &[tgt_edge]);

        // Both `text` and `createdAt` land on the single target field.
        let mut vertex_remap = HashMap::new();
        vertex_remap.insert(Name::from("post:body"), Name::from("article:body"));
        vertex_remap.insert(Name::from("post:body.text"), Name::from("article:body.one"));
        vertex_remap.insert(
            Name::from("post:body.createdAt"),
            Name::from("article:body.one"),
        );
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([
                Name::from("article:body"),
                Name::from("article:body.one"),
            ]),
            surviving_edges: HashSet::new(),
            vertex_remap,
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        let extended = extend_engine(&inst, &tgt_schema, &migration).unwrap();
        assert_eq!(extended.node_count(), 3);
        assert_eq!(extended.arc_count(), 2);
        assert_eq!(extended.nodes[&1].anchor, Name::from("article:body.one"));
        assert_eq!(extended.nodes[&2].anchor, Name::from("article:body.one"));

        let (partial, dropped) = extend_partial(&inst, &tgt_schema, &migration).unwrap();
        assert_eq!(
            crate::segment::canonical_winstance_bytes(&partial),
            crate::segment::canonical_winstance_bytes(&extended)
        );
        assert_eq!(dropped, []);
    }

    /// An otherwise-unmapped arc takes the unique direct target edge between
    /// the images of its endpoints.
    ///
    /// Two parallel source arcs, `a` and `b`, between one vertex pair; the
    /// target kept only `a`; the migration maps `a` and says nothing about `b`.
    /// Resolving `b` from its remapped anchors finds the one edge that runs
    /// between them, which is `a`, and delivers `b`'s value under `a`'s name.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn an_unmapped_edge_takes_the_unique_direct_target_edge() {
        let src_a = Edge {
            src: "root".into(),
            tgt: "leaf".into(),
            kind: "prop".into(),
            name: Some("a".into()),
        };
        let src_b = Edge {
            src: "root".into(),
            tgt: "leaf".into(),
            kind: "prop".into(),
            name: Some("b".into()),
        };
        let tgt_a = Edge {
            src: "root".into(),
            tgt: "leaf2".into(),
            kind: "prop".into(),
            name: Some("a".into()),
        };

        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, "root"));
        nodes.insert(
            1,
            Node::new(1, "leaf").with_value(FieldPresence::Present(Value::Str("A".into()))),
        );
        nodes.insert(
            2,
            Node::new(2, "leaf").with_value(FieldPresence::Present(Value::Str("B".into()))),
        );
        let inst = WInstance::new(
            nodes,
            vec![(0, 1, src_a.clone()), (0, 2, src_b)],
            vec![],
            0,
            Name::from("root"),
        );

        let tgt_schema = make_test_schema(&["root", "leaf2"], std::slice::from_ref(&tgt_a));
        let mut vertex_remap = HashMap::new();
        vertex_remap.insert(Name::from("leaf"), Name::from("leaf2"));
        let mut edge_remap = HashMap::new();
        edge_remap.insert(src_a, tgt_a.clone());
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([Name::from("root"), Name::from("leaf2")]),
            surviving_edges: HashSet::new(),
            vertex_remap,
            edge_remap,
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        let extended = extend_engine(&inst, &tgt_schema, &migration).unwrap();
        let labelled_a = extended
            .arcs
            .iter()
            .filter(|(_, _, edge)| *edge == tgt_a)
            .count();
        assert_eq!(
            labelled_a, 2,
            "both source arcs have the unique direct target edge: got {:?}",
            extended.arcs
        );
        assert!(
            extended.arcs.iter().any(|(_, child, _)| *child == 2),
            "the second source node retains its identity: {:?}",
            extended.arcs
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_with_edge_remap() {
        let inst = three_node_instance();
        let src_edge_text = Edge {
            src: "post:body".into(),
            tgt: "post:body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        let new_edge_text = Edge {
            src: "post:body".into(),
            tgt: "post:body.text".into(),
            kind: "prop".into(),
            name: Some("content".into()),
        };
        let edge_time = Edge {
            src: "post:body".into(),
            tgt: "post:body.createdAt".into(),
            kind: "prop".into(),
            name: Some("createdAt".into()),
        };
        let surviving_edges = HashSet::from([edge_time.clone()]);
        let tgt_schema = make_test_schema(
            &["post:body", "post:body.text", "post:body.createdAt"],
            &[new_edge_text.clone(), edge_time],
        );
        let mut edge_remap = HashMap::new();
        edge_remap.insert(src_edge_text, new_edge_text);
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([
                Name::from("post:body"),
                Name::from("post:body.text"),
                Name::from("post:body.createdAt"),
            ]),
            surviving_edges,
            vertex_remap: HashMap::new(),
            edge_remap,
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };
        let result = extend_engine(&inst, &tgt_schema, &migration).unwrap();
        assert_eq!(result.arc_count(), 2);
        // Check that the remapped edge is used
        let text_arc = result.arcs.iter().find(|a| a.1 == 1).unwrap();
        assert_eq!(text_arc.2.name.as_deref(), Some("content"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_preserves_structure() {
        let inst = three_node_instance();
        let edge_text = Edge {
            src: "post:body".into(),
            tgt: "post:body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        let edge_time = Edge {
            src: "post:body".into(),
            tgt: "post:body.createdAt".into(),
            kind: "prop".into(),
            name: Some("createdAt".into()),
        };
        let surviving_edges = HashSet::from([edge_text.clone(), edge_time.clone()]);
        let schema = make_test_schema(
            &["post:body", "post:body.text", "post:body.createdAt"],
            &[edge_text, edge_time],
        );
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([
                Name::from("post:body"),
                Name::from("post:body.text"),
                Name::from("post:body.createdAt"),
            ]),
            surviving_edges,
            vertex_remap: HashMap::new(),
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };
        let result = extend_engine(&inst, &schema, &migration).unwrap();
        // Verify parent/children maps are correctly rebuilt
        assert_eq!(result.parent(1), Some(0));
        assert_eq!(result.parent(2), Some(0));
        assert!(result.children(0).contains(&1));
        assert!(result.children(0).contains(&2));
        // Verify values are preserved
        assert!(result.nodes[&1].has_value());
        assert!(result.nodes[&2].has_value());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn extend_errors_on_unmapped_anchor() {
        // three_node_instance: post:body(0) -> post:body.text(1),
        //                      post:body(0) -> post:body.createdAt(2).
        let inst = three_node_instance();
        let edge_text = Edge {
            src: "post:body".into(),
            tgt: "post:body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        // Target schema omits createdAt entirely.
        let schema = make_test_schema(
            &["post:body", "post:body.text"],
            std::slice::from_ref(&edge_text),
        );
        // Migration keeps body and body.text but neither remaps nor survives
        // post:body.createdAt, so node 2 has no image in the target schema.
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([Name::from("post:body"), Name::from("post:body.text")]),
            surviving_edges: HashSet::from([edge_text]),
            vertex_remap: HashMap::new(),
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        // Total extend must error rather than silently drop node 2.
        let err = extend_engine(&inst, &schema, &migration).unwrap_err();
        assert!(
            matches!(err, RestrictError::UnmappedAnchor { node_id: 2, .. }),
            "expected UnmappedAnchor for node 2, got {err:?}"
        );

        // The explicit partial variant drops node 2 and reports its id.
        let (extended, dropped) = extend_partial(&inst, &schema, &migration).unwrap();
        assert_eq!(
            dropped,
            vec![
                crate::ViewRef::Node(2),
                crate::ViewRef::Arc {
                    parent: 0,
                    child: 2,
                },
            ]
        );
        assert_eq!(extended.node_count(), 2);
        assert!(!extended.nodes.contains_key(&2));
    }

    /// Regression test: renamed vertices must survive restrict.
    ///
    /// When a migration maps source vertex `A` to target vertex `B`, the
    /// `surviving_verts` set contains `B` (the target). The restrict BFS
    /// must remap `A` → `B` before checking membership, otherwise the
    /// node is incorrectly pruned and its value is lost.
    #[test]
    #[allow(clippy::expect_used, clippy::too_many_lines)]
    fn restrict_renamed_vertex_preserves_value() {
        // Source instance: post:body { text: "hello", title: "world" }
        let src_text_edge = Edge {
            src: "post:body".into(),
            tgt: "post:text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };
        let src_title_edge = Edge {
            src: "post:body".into(),
            tgt: "post:title".into(),
            kind: "prop".into(),
            name: Some("title".into()),
        };
        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, Name::from("post:body")));
        nodes.insert(
            1,
            Node::new(1, "post:text")
                .with_value(FieldPresence::Present(Value::Str("hello".into()))),
        );
        nodes.insert(
            2,
            Node::new(2, "post:title")
                .with_value(FieldPresence::Present(Value::Str("world".into()))),
        );
        let arcs = vec![
            (0, 1, src_text_edge.clone()),
            (0, 2, src_title_edge.clone()),
        ];
        let inst = WInstance::new(nodes, arcs, vec![], 0, Name::from("post:body"));

        // Target schema: post:body has edges to post:content and post:title
        let tgt_content_edge = Edge {
            src: "post:body".into(),
            tgt: "post:content".into(),
            kind: "prop".into(),
            name: Some("content".into()),
        };
        let tgt_title_edge = Edge {
            src: "post:body".into(),
            tgt: "post:title".into(),
            kind: "prop".into(),
            name: Some("title".into()),
        };
        let mut tgt_between = HashMap::new();
        tgt_between.insert(
            (Name::from("post:body"), Name::from("post:content")),
            smallvec::smallvec![tgt_content_edge.clone()],
        );
        tgt_between.insert(
            (Name::from("post:body"), Name::from("post:title")),
            smallvec::smallvec![tgt_title_edge.clone()],
        );
        let tgt_schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::from([
                (tgt_content_edge.clone(), Name::from("prop")),
                (tgt_title_edge.clone(), Name::from("prop")),
            ]),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between: tgt_between,
            ..Default::default()
        };

        // Migration: post:text → post:content and its incident edge are
        // both renamed; post:title and its edge keep their names.
        let mut surviving_verts = HashSet::new();
        surviving_verts.insert(Name::from("post:body"));
        surviving_verts.insert(Name::from("post:content")); // target name
        surviving_verts.insert(Name::from("post:title"));

        let mut vertex_remap = HashMap::new();
        vertex_remap.insert(Name::from("post:text"), Name::from("post:content"));

        let migration = CompiledMigration {
            surviving_verts,
            surviving_edges: HashSet::from([tgt_content_edge.clone(), tgt_title_edge]),
            vertex_remap,
            edge_remap: HashMap::from([(src_text_edge.clone(), tgt_content_edge.clone())]),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        let src_schema = make_test_schema(
            &["post:body", "post:text", "post:title"],
            &[src_text_edge, src_title_edge],
        );

        let result = restrict_engine(&inst, &src_schema, &tgt_schema, &migration)
            .expect("restrict should succeed");

        // All three nodes must survive (root + renamed + unchanged)
        assert_eq!(result.nodes.len(), 3, "all three nodes should survive");

        // The renamed node should now have anchor "post:content"
        let renamed_node = result.nodes.get(&1).expect("node 1 should survive");
        assert_eq!(renamed_node.anchor.as_ref(), "post:content");
        assert!(renamed_node.has_value(), "renamed node must keep its value");
        assert!(
            result.arcs.iter().any(|(parent, child, edge)| *parent == 0
                && *child == 1
                && edge == &tgt_content_edge),
            "the renamed node must be attached by the mapped target edge"
        );

        // The value should be preserved
        assert!(
            matches!(
                &renamed_node.value,
                Some(FieldPresence::Present(Value::Str(s))) if s.as_str() == "hello"
            ),
            "expected Some(Present(Str(\"hello\"))), got {:?}",
            renamed_node.value,
        );
    }

    /// Restriction must not infer the image of an unmapped parallel source
    /// edge from endpoints alone.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn restrict_drops_an_unmapped_parallel_edge_instead_of_relabelling_it() {
        let src_a = Edge {
            src: "root".into(),
            tgt: "leaf".into(),
            kind: "prop".into(),
            name: Some("a".into()),
        };
        let src_b = Edge {
            src: "root".into(),
            tgt: "leaf".into(),
            kind: "prop".into(),
            name: Some("b".into()),
        };
        let tgt_a = Edge {
            src: "root".into(),
            tgt: "leaf2".into(),
            kind: "prop".into(),
            name: Some("a".into()),
        };

        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, "root"));
        nodes.insert(1, Node::new(1, "leaf"));
        nodes.insert(2, Node::new(2, "leaf"));
        let instance = WInstance::new(
            nodes,
            vec![(0, 1, src_a.clone()), (0, 2, src_b.clone())],
            vec![],
            0,
            Name::from("root"),
        );
        let src_schema = make_test_schema(&["root", "leaf"], &[src_a.clone(), src_b]);
        let tgt_schema = make_test_schema(&["root", "leaf2"], std::slice::from_ref(&tgt_a));
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([Name::from("root"), Name::from("leaf2")]),
            surviving_edges: HashSet::from([tgt_a.clone()]),
            vertex_remap: HashMap::from([(Name::from("leaf"), Name::from("leaf2"))]),
            edge_remap: HashMap::from([(src_a, tgt_a.clone())]),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        let restricted = restrict_engine(&instance, &src_schema, &tgt_schema, &migration).unwrap();
        assert!(restricted.nodes.contains_key(&1));
        assert!(!restricted.nodes.contains_key(&2));
        assert_eq!(restricted.arcs, vec![(0, 1, tgt_a)]);
    }

    // --- PathTransform tests ---

    #[test]
    #[allow(clippy::expect_used)]
    fn path_transform_renames_nested_field() {
        let mut node = Node::new(0, "v");
        let mut inner_map = HashMap::new();
        inner_map.insert("old_attr".to_string(), Value::Str("val".into()));
        node.extra_fields
            .insert("attrs".to_string(), Value::Unknown(inner_map));

        let transform = FieldTransform::PathTransform {
            path: vec!["attrs".to_string()],
            inner: Box::new(FieldTransform::RenameField {
                old_key: "old_attr".to_string(),
                new_key: "new_attr".to_string(),
            }),
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        match node.extra_fields.get("attrs") {
            Some(Value::Unknown(map)) => {
                assert!(!map.contains_key("old_attr"));
                assert_eq!(map.get("new_attr"), Some(&Value::Str("val".into())));
            }
            other => panic!("expected Unknown map, got {other:?}"),
        }
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn path_transform_empty_path_is_identity() {
        let mut node = Node::new(0, "v");
        node.extra_fields
            .insert("color".to_string(), Value::Str("red".into()));

        let transform = FieldTransform::PathTransform {
            path: vec![],
            inner: Box::new(FieldTransform::RenameField {
                old_key: "color".to_string(),
                new_key: "colour".to_string(),
            }),
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        assert!(!node.extra_fields.contains_key("color"));
        assert_eq!(
            node.extra_fields.get("colour"),
            Some(&Value::Str("red".into()))
        );
    }

    // --- MapReferences tests ---

    #[test]
    #[allow(clippy::expect_used)]
    fn map_references_renames_string_field() {
        let mut node = Node::new(0, "v");
        node.extra_fields
            .insert("parent".to_string(), Value::Str("old_name".into()));

        let mut rename_map = HashMap::new();
        rename_map.insert("old_name".to_string(), Some("new_name".to_string()));

        let transform = FieldTransform::MapReferences {
            field: "parent".to_string(),
            rename_map,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("parent"),
            Some(&Value::Str("new_name".into()))
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn map_references_filters_list() {
        let mut node = Node::new(0, "v");
        node.extra_fields.insert(
            "parents".to_string(),
            Value::List(vec![
                Value::Str("alpha".into()),
                Value::Str("beta".into()),
                Value::Str("gamma".into()),
            ]),
        );

        let mut rename_map = HashMap::new();
        rename_map.insert("alpha".to_string(), Some("alpha_v2".to_string()));
        rename_map.insert("beta".to_string(), None); // drop

        let transform = FieldTransform::MapReferences {
            field: "parents".to_string(),
            rename_map,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        match node.extra_fields.get("parents") {
            Some(Value::List(items)) => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0], Value::Str("alpha_v2".into()));
                assert_eq!(items[1], Value::Str("gamma".into()));
            }
            other => panic!("expected List, got {other:?}"),
        }
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn map_references_drops_removed_entries() {
        let mut node = Node::new(0, "v");
        node.extra_fields.insert(
            "refs".to_string(),
            Value::List(vec![
                Value::Str("gone".into()),
                Value::Str("also_gone".into()),
            ]),
        );

        let mut rename_map = HashMap::new();
        rename_map.insert("gone".to_string(), None);
        rename_map.insert("also_gone".to_string(), None);

        let transform = FieldTransform::MapReferences {
            field: "refs".to_string(),
            rename_map,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        match node.extra_fields.get("refs") {
            Some(Value::List(items)) => {
                assert!(items.is_empty(), "expected empty list, got {items:?}");
            }
            other => panic!("expected List, got {other:?}"),
        }
    }

    #[test]
    fn value_to_expr_literal_preserves_string_list() -> Result<(), NotExpressible> {
        // A list converts to `Literal::List`, element-wise, so that `map`
        // and `fold` can reach it. It is NOT joined into a string.
        let val = Value::List(vec![
            Value::Str("a".into()),
            Value::Str("b".into()),
            Value::Str("c".into()),
        ]);
        match value_to_expr_literal(&val)? {
            panproto_expr::Literal::List(items) => assert_eq!(
                items,
                vec![
                    panproto_expr::Literal::Str("a".into()),
                    panproto_expr::Literal::Str("b".into()),
                    panproto_expr::Literal::Str("c".into()),
                ]
            ),
            other => panic!("expected Literal::List, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn value_to_expr_literal_keeps_non_string_list_elements() -> Result<(), NotExpressible> {
        // Mixed-type elements all survive. The previous joined-string
        // projection dropped every non-string element, which turned a list
        // of integers into an empty string.
        let val = Value::List(vec![
            Value::Str("keep".into()),
            Value::Int(42),
            Value::Bool(true),
            Value::Null,
        ]);
        match value_to_expr_literal(&val)? {
            panproto_expr::Literal::List(items) => assert_eq!(
                items,
                vec![
                    panproto_expr::Literal::Str("keep".into()),
                    panproto_expr::Literal::Int(42),
                    panproto_expr::Literal::Bool(true),
                    panproto_expr::Literal::Null,
                ],
                "non-string list elements must survive the conversion"
            ),
            other => panic!("expected Literal::List, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn value_to_expr_literal_empty_list_is_empty_list() -> Result<(), NotExpressible> {
        match value_to_expr_literal(&Value::List(Vec::new()))? {
            panproto_expr::Literal::List(items) => {
                assert_eq!(items, []);
            }
            other => panic!("expected Literal::List, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn value_to_expr_literal_nests_lists_and_records() -> Result<(), NotExpressible> {
        // A list of records: the shape an ATProto array-of-objects field
        // takes, and the one `map (\o -> o.a) objs` has to traverse.
        let val = Value::List(vec![Value::Unknown(HashMap::from([
            ("a".to_string(), Value::Int(1)),
            ("b".to_string(), Value::Int(10)),
        ]))]);
        match value_to_expr_literal(&val)? {
            panproto_expr::Literal::List(items) => match &items[..] {
                [panproto_expr::Literal::Record(fields)] => {
                    assert_eq!(fields.len(), 2);
                    assert_eq!(&*fields[0].0, "a");
                    assert_eq!(fields[0].1, panproto_expr::Literal::Int(1));
                    assert_eq!(&*fields[1].0, "b");
                    assert_eq!(fields[1].1, panproto_expr::Literal::Int(10));
                }
                other => panic!("expected one Record element, got {other:?}"),
            },
            other => panic!("expected Literal::List, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn value_to_expr_literal_record_fields_are_sorted() -> Result<(), NotExpressible> {
        // `Value::Unknown` is a HashMap, so field order must be imposed
        // rather than inherited: the same map must always produce the same
        // `Literal::Record`, or equality and hashing over it are unstable.
        let val = Value::Unknown(HashMap::from([
            ("zulu".to_string(), Value::Int(3)),
            ("alpha".to_string(), Value::Int(1)),
            ("mike".to_string(), Value::Int(2)),
        ]));
        for _ in 0..16 {
            match value_to_expr_literal(&val)? {
                panproto_expr::Literal::Record(fields) => {
                    let keys: Vec<&str> = fields.iter().map(|(k, _)| &**k).collect();
                    assert_eq!(keys, vec!["alpha", "mike", "zulu"]);
                }
                other => panic!("expected Literal::Record, got {other:?}"),
            }
        }
        Ok(())
    }

    #[test]
    fn value_to_expr_literal_non_collection_variants_pass_through() -> Result<(), NotExpressible> {
        assert!(matches!(
            value_to_expr_literal(&Value::Bool(true))?,
            panproto_expr::Literal::Bool(true)
        ));
        assert!(matches!(
            value_to_expr_literal(&Value::Int(7))?,
            panproto_expr::Literal::Int(7)
        ));
        assert!(matches!(
            value_to_expr_literal(&Value::Null)?,
            panproto_expr::Literal::Null
        ));
        assert_eq!(
            value_to_expr_literal(&Value::Bytes(vec![1, 2, 3]))?,
            panproto_expr::Literal::Bytes(vec![1, 2, 3])
        );
        // An empty record is a record, not a null.
        assert!(matches!(
            value_to_expr_literal(&Value::Unknown(HashMap::new()))?,
            panproto_expr::Literal::Record(ref f) if f.is_empty()
        ));
        // Variants with no faithful Literal counterpart are refused, never
        // read as a null.
        assert_eq!(
            value_to_expr_literal(&Value::Token("t".into())),
            Err(NotExpressible {
                value_type: "token"
            })
        );
        Ok(())
    }

    #[test]
    fn expr_literal_to_value_preserves_lists_and_records() {
        // The reverse direction: an expression that RETURNS a list of
        // records must be written back as structured data, not collapsed
        // to a null.
        let lit = panproto_expr::Literal::List(vec![panproto_expr::Literal::Record(vec![
            (std::sync::Arc::from("x"), panproto_expr::Literal::Int(1)),
            (
                std::sync::Arc::from("y"),
                panproto_expr::Literal::Str("s".into()),
            ),
        ])]);
        match expr_literal_to_value(&lit) {
            Value::List(items) => match &items[..] {
                [Value::Unknown(map)] => {
                    assert_eq!(map.get("x"), Some(&Value::Int(1)));
                    assert_eq!(map.get("y"), Some(&Value::Str("s".into())));
                }
                other => panic!("expected one Unknown element, got {other:?}"),
            },
            other => panic!("expected Value::List, got {other:?}"),
        }
    }

    #[test]
    fn value_literal_round_trip_is_identity_on_containers() -> Result<(), NotExpressible> {
        // The two converters are mutually inverse on the container
        // variants, which is what makes a transform's output re-readable
        // by the next transform in the sequence.
        let val = Value::Unknown(HashMap::from([
            (
                "nums".to_string(),
                Value::List(vec![Value::Int(1), Value::Int(2)]),
            ),
            (
                "nested".to_string(),
                Value::Unknown(HashMap::from([("a".to_string(), Value::Str("z".into()))])),
            ),
            ("flag".to_string(), Value::Bool(false)),
        ]));
        assert_eq!(expr_literal_to_value(&value_to_expr_literal(&val)?), val);
        Ok(())
    }

    // -----------------------------------------------------------------
    // List- and record-valued field transforms
    //
    // Each of these mirrors one of the reproduction cases reported
    // against `@panproto/core` 0.59.0, where the transform applied
    // cleanly to a scalar field but silently no-op'd on a list- or
    // object-valued one. They fail on the joined-string conversion.
    // -----------------------------------------------------------------

    /// A node carrying the four field shapes from the report: a scalar
    /// array, an array of objects, and a nested object.
    fn node_with_container_fields() -> Node {
        let mut node = Node::new(0, "rec");
        node.extra_fields.insert(
            "nums".to_string(),
            Value::List(vec![Value::Int(1), Value::Int(2), Value::Int(3)]),
        );
        node.extra_fields.insert(
            "objs".to_string(),
            Value::List(vec![
                Value::Unknown(HashMap::from([
                    ("a".to_string(), Value::Int(1)),
                    ("b".to_string(), Value::Int(10)),
                ])),
                Value::Unknown(HashMap::from([
                    ("a".to_string(), Value::Int(2)),
                    ("b".to_string(), Value::Int(20)),
                ])),
            ]),
        );
        node.extra_fields.insert(
            "nested".to_string(),
            Value::Unknown(HashMap::from([
                ("a".to_string(), Value::Int(7)),
                ("b".to_string(), Value::Int(70)),
            ])),
        );
        node
    }

    /// `\x -> x + 1` as a lambda expression.
    fn increment_lambda() -> panproto_expr::Expr {
        panproto_expr::Expr::Lam(
            std::sync::Arc::from("x"),
            Box::new(panproto_expr::Expr::Builtin(
                panproto_expr::BuiltinOp::Add,
                vec![
                    panproto_expr::Expr::Var(std::sync::Arc::from("x")),
                    panproto_expr::Expr::Lit(panproto_expr::Literal::Int(1)),
                ],
            )),
        )
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn apply_expr_maps_over_an_integer_list() {
        // `map (\x -> x + 1) nums` over [1,2,3].
        let mut node = node_with_container_fields();
        let transform = FieldTransform::ApplyExpr {
            key: "nums".to_string(),
            expr: panproto_expr::Expr::Builtin(
                panproto_expr::BuiltinOp::Map,
                vec![
                    panproto_expr::Expr::Var(std::sync::Arc::from("nums")),
                    increment_lambda(),
                ],
            ),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("map over a list field should evaluate");

        assert_eq!(
            node.extra_fields.get("nums"),
            Some(&Value::List(vec![
                Value::Int(2),
                Value::Int(3),
                Value::Int(4)
            ])),
            "map over an integer list must produce the incremented list, not leave it untouched"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn apply_expr_maps_a_projection_over_a_record_list() {
        // `map (\o -> o.a) objs` over [{a:1,b:10},{a:2,b:20}].
        let mut node = node_with_container_fields();
        let project_a = panproto_expr::Expr::Lam(
            std::sync::Arc::from("o"),
            Box::new(panproto_expr::Expr::Field(
                Box::new(panproto_expr::Expr::Var(std::sync::Arc::from("o"))),
                std::sync::Arc::from("a"),
            )),
        );
        let transform = FieldTransform::ApplyExpr {
            key: "objs".to_string(),
            expr: panproto_expr::Expr::Builtin(
                panproto_expr::BuiltinOp::Map,
                vec![
                    panproto_expr::Expr::Var(std::sync::Arc::from("objs")),
                    project_a,
                ],
            ),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("map over a record list should evaluate");

        assert_eq!(
            node.extra_fields.get("objs"),
            Some(&Value::List(vec![Value::Int(1), Value::Int(2)])),
            "field projection over a list of records must reach each record's fields"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn compute_field_reads_through_a_nested_record() {
        // `nested.a` where nested = {a:7,b:70}.
        let mut node = node_with_container_fields();
        let transform = FieldTransform::ComputeField {
            target_key: "out".to_string(),
            expr: panproto_expr::Expr::Field(
                Box::new(panproto_expr::Expr::Var(std::sync::Arc::from("nested"))),
                std::sync::Arc::from("a"),
            ),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("field access into a nested record should evaluate");

        assert_eq!(
            node.extra_fields.get("out"),
            Some(&Value::Int(7)),
            "field access into a nested object must resolve, not emit nothing"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn compute_field_folds_over_a_list() {
        // `fold (\x y -> x + y) 0 nums` over [1,2,3].
        let mut node = node_with_container_fields();
        let add = panproto_expr::Expr::Lam(
            std::sync::Arc::from("x"),
            Box::new(panproto_expr::Expr::Lam(
                std::sync::Arc::from("y"),
                Box::new(panproto_expr::Expr::Builtin(
                    panproto_expr::BuiltinOp::Add,
                    vec![
                        panproto_expr::Expr::Var(std::sync::Arc::from("x")),
                        panproto_expr::Expr::Var(std::sync::Arc::from("y")),
                    ],
                )),
            )),
        );
        let transform = FieldTransform::ComputeField {
            target_key: "out".to_string(),
            expr: panproto_expr::Expr::Builtin(
                panproto_expr::BuiltinOp::Fold,
                vec![
                    panproto_expr::Expr::Var(std::sync::Arc::from("nums")),
                    panproto_expr::Expr::Lit(panproto_expr::Literal::Int(0)),
                    add,
                ],
            ),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("fold over a list field should evaluate");

        assert_eq!(
            node.extra_fields.get("out"),
            Some(&Value::Int(6)),
            "fold over an integer list must sum it"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn compute_field_builds_a_nested_record_list() {
        // The regroup shape: build a list of
        // records from a list of records, nesting some of the source
        // fields one level deeper. Exercises structure preservation in
        // BOTH directions in a single transform.
        let mut node = node_with_container_fields();
        let regroup = panproto_expr::Expr::Lam(
            std::sync::Arc::from("o"),
            Box::new(panproto_expr::Expr::Record(vec![
                (
                    std::sync::Arc::from("outer"),
                    panproto_expr::Expr::Field(
                        Box::new(panproto_expr::Expr::Var(std::sync::Arc::from("o"))),
                        std::sync::Arc::from("a"),
                    ),
                ),
                (
                    std::sync::Arc::from("inner"),
                    panproto_expr::Expr::Record(vec![(
                        std::sync::Arc::from("deep"),
                        panproto_expr::Expr::Field(
                            Box::new(panproto_expr::Expr::Var(std::sync::Arc::from("o"))),
                            std::sync::Arc::from("b"),
                        ),
                    )]),
                ),
            ])),
        );
        let transform = FieldTransform::ComputeField {
            target_key: "regrouped".to_string(),
            expr: panproto_expr::Expr::Builtin(
                panproto_expr::BuiltinOp::Map,
                vec![
                    panproto_expr::Expr::Var(std::sync::Arc::from("objs")),
                    regroup,
                ],
            ),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("building a nested record list should evaluate");

        let expected = Value::List(vec![
            Value::Unknown(HashMap::from([
                ("outer".to_string(), Value::Int(1)),
                (
                    "inner".to_string(),
                    Value::Unknown(HashMap::from([("deep".to_string(), Value::Int(10))])),
                ),
            ])),
            Value::Unknown(HashMap::from([
                ("outer".to_string(), Value::Int(2)),
                (
                    "inner".to_string(),
                    Value::Unknown(HashMap::from([("deep".to_string(), Value::Int(20))])),
                ),
            ])),
        ]);
        assert_eq!(node.extra_fields.get("regrouped"), Some(&expected));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn contains_tests_membership_on_a_list_field() {
        // Membership predicates over a list field are what the joined
        // string used to serve. `Contains` now takes the list directly.
        let mut node = Node::new(0, "rec");
        node.extra_fields.insert(
            "tags".to_string(),
            Value::List(vec![Value::Str("alpha".into()), Value::Str("beta".into())]),
        );

        let case = FieldTransform::Case {
            branches: vec![CaseBranch {
                predicate: panproto_expr::Expr::builtin(
                    panproto_expr::BuiltinOp::Contains,
                    vec![
                        panproto_expr::Expr::Var(std::sync::Arc::from("tags")),
                        panproto_expr::Expr::Lit(panproto_expr::Literal::Str("beta".into())),
                    ],
                ),
                transforms: vec![FieldTransform::AddField {
                    key: "matched".into(),
                    value: Value::Bool(true),
                }],
            }],
        };
        apply_field_transforms(&mut node, &[case], &TransformContext::detached())
            .expect("membership predicate should evaluate");

        assert_eq!(
            node.extra_fields.get("matched"),
            Some(&Value::Bool(true)),
            "Contains must test element membership on a list-valued field"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn contains_on_a_list_does_not_match_a_substring_of_an_element() {
        // Membership is exact-element, not substring. Under the old
        // joined-string form `Contains(["alpha"], "lph")` matched, which
        // is not what a membership predicate means.
        let mut node = Node::new(0, "rec");
        node.extra_fields.insert(
            "tags".to_string(),
            Value::List(vec![Value::Str("alpha".into())]),
        );

        let case = FieldTransform::Case {
            branches: vec![CaseBranch {
                predicate: panproto_expr::Expr::builtin(
                    panproto_expr::BuiltinOp::Contains,
                    vec![
                        panproto_expr::Expr::Var(std::sync::Arc::from("tags")),
                        panproto_expr::Expr::Lit(panproto_expr::Literal::Str("lph".into())),
                    ],
                ),
                transforms: vec![FieldTransform::AddField {
                    key: "matched".into(),
                    value: Value::Bool(true),
                }],
            }],
        };
        apply_field_transforms(&mut node, &[case], &TransformContext::detached())
            .expect("membership predicate should evaluate");

        assert!(
            !node.extra_fields.contains_key("matched"),
            "list membership must be exact-element, not substring"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn failed_transform_reports_instead_of_silently_skipping() {
        // Diagnosability: an expression that cannot
        // evaluate surfaces an error naming the field, rather than
        // leaving the field untouched and returning success.
        let mut node = Node::new(0, "rec");
        node.extra_fields.insert("n".to_string(), Value::Int(1));

        let transform = FieldTransform::ComputeField {
            target_key: "out".to_string(),
            // `missing` is unbound in this environment.
            expr: panproto_expr::Expr::Var(std::sync::Arc::from("missing")),
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        let err = apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect_err("an unevaluable transform must report");

        match err {
            RestrictError::FieldTransformFailed { key, .. } => assert_eq!(key, "out"),
            other => panic!("expected FieldTransformFailed, got {other:?}"),
        }
        assert!(
            !node.extra_fields.contains_key("out"),
            "a failed transform must not write a partial result"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn failed_nested_transform_preserves_the_nested_map() {
        // `apply_path_transform` moves the nested map out to operate on
        // it. A failure mid-way must still put it back, or the transform
        // that could not run would also erase what it was reading.
        let mut node = Node::new(0, "rec");
        node.extra_fields.insert(
            "outer".to_string(),
            Value::Unknown(HashMap::from([("kept".to_string(), Value::Int(5))])),
        );

        let transform = FieldTransform::PathTransform {
            path: vec!["outer".to_string()],
            inner: Box::new(FieldTransform::ComputeField {
                target_key: "out".to_string(),
                expr: panproto_expr::Expr::Var(std::sync::Arc::from("missing")),
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Projection,
            }),
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect_err("an unevaluable nested transform must report");

        assert_eq!(
            node.extra_fields.get("outer"),
            Some(&Value::Unknown(HashMap::from([(
                "kept".to_string(),
                Value::Int(5)
            )]))),
            "the nested map must survive a failed transform"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn map_references_preserves_non_string_elements() {
        // MapReferences is the action of the rename on *string leaves*;
        // non-string elements in a list pass through unchanged. This
        // pins the functoriality in the Kleisli category of the "rename
        // or drop" partial map.
        let mut node = Node::new(0, "v");
        node.extra_fields.insert(
            "mixed".to_string(),
            Value::List(vec![
                Value::Str("renameme".into()),
                Value::Int(42),
                Value::Bool(true),
                Value::Str("dropme".into()),
            ]),
        );

        let mut rename_map = HashMap::new();
        rename_map.insert("renameme".to_string(), Some("renamed".to_string()));
        rename_map.insert("dropme".to_string(), None);

        let transform = FieldTransform::MapReferences {
            field: "mixed".to_string(),
            rename_map,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        match node.extra_fields.get("mixed") {
            Some(Value::List(items)) => {
                assert_eq!(items.len(), 3);
                assert_eq!(items[0], Value::Str("renamed".into()));
                assert_eq!(items[1], Value::Int(42));
                assert_eq!(items[2], Value::Bool(true));
            }
            other => panic!("expected List, got {other:?}"),
        }
    }

    // --- ConditionalSurvival tests ---

    #[test]
    #[allow(clippy::expect_used)]
    fn conditional_survival_drops_non_matching_node() {
        use smallvec::smallvec;

        // Two child nodes anchored to "item", with different level values.
        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, Name::from("root")));
        nodes.insert(
            1,
            Node::new(1, "item").with_extra_field("level", Value::Int(2)),
        );
        nodes.insert(
            2,
            Node::new(2, "item").with_extra_field("level", Value::Int(1)),
        );

        let edge = Edge {
            src: "root".into(),
            tgt: "item".into(),
            kind: "prop".into(),
            name: Some("child".into()),
        };
        let arcs = vec![(0, 1, edge.clone()), (0, 2, edge.clone())];
        let inst = WInstance::new(nodes, arcs, vec![], 0, Name::from("root"));

        let mut between = HashMap::new();
        between.insert(
            (Name::from("root"), Name::from("item")),
            smallvec![edge.clone()],
        );
        let tgt_schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::from([(edge.clone(), Name::from("prop"))]),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between,
            ..Default::default()
        };
        let src_schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::from([(edge.clone(), Name::from("prop"))]),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between: HashMap::new(),
            ..Default::default()
        };

        // Predicate: (== level 2)
        let predicate = panproto_expr::Expr::Builtin(
            panproto_expr::BuiltinOp::Eq,
            vec![
                panproto_expr::Expr::Var(std::sync::Arc::from("level")),
                panproto_expr::Expr::Lit(panproto_expr::Literal::Int(2)),
            ],
        );

        let mut migration = CompiledMigration {
            surviving_verts: HashSet::from([Name::from("root"), Name::from("item")]),
            surviving_edges: HashSet::from([edge]),
            vertex_remap: HashMap::new(),
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };
        migration.add_conditional_survival("item", predicate);

        let result =
            restrict_engine(&inst, &src_schema, &tgt_schema, &migration).expect("restrict ok");

        // Node 1 (level=2) survives, node 2 (level=1) is dropped
        assert_eq!(result.node_count(), 2);
        assert!(result.nodes.contains_key(&0));
        assert!(result.nodes.contains_key(&1));
        assert!(!result.nodes.contains_key(&2));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn conditional_survival_no_predicate_survives() {
        use smallvec::smallvec;

        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, Name::from("root")));
        nodes.insert(
            1,
            Node::new(1, "item").with_extra_field("level", Value::Int(1)),
        );

        let edge = Edge {
            src: "root".into(),
            tgt: "item".into(),
            kind: "prop".into(),
            name: Some("child".into()),
        };
        let arcs = vec![(0, 1, edge.clone())];
        let inst = WInstance::new(nodes, arcs, vec![], 0, Name::from("root"));

        let mut between = HashMap::new();
        between.insert(
            (Name::from("root"), Name::from("item")),
            smallvec![edge.clone()],
        );
        let tgt_schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::from([(edge.clone(), Name::from("prop"))]),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between,
            ..Default::default()
        };
        let src_schema = Schema {
            protocol: "test".into(),
            vertices: HashMap::new(),
            edges: HashMap::from([(edge.clone(), Name::from("prop"))]),
            hyper_edges: HashMap::new(),
            constraints: HashMap::new(),
            required: HashMap::new(),
            nsids: HashMap::new(),
            entries: Vec::new(),
            variants: HashMap::new(),
            orderings: HashMap::new(),
            recursion_points: HashMap::new(),
            spans: HashMap::new(),
            usage_modes: HashMap::new(),
            nominal: HashMap::new(),
            coercions: HashMap::new(),
            mergers: HashMap::new(),
            defaults: HashMap::new(),
            policies: HashMap::new(),
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            between: HashMap::new(),
            ..Default::default()
        };

        // No conditional_survival predicates; node should survive normally
        let migration = CompiledMigration {
            surviving_verts: HashSet::from([Name::from("root"), Name::from("item")]),
            surviving_edges: HashSet::from([edge]),
            vertex_remap: HashMap::new(),
            edge_remap: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            field_transforms: HashMap::new(),
            conditional_survival: HashMap::new(),
            op_term_assignments: HashMap::new(),
            expansion_path: HashMap::new(),
            severed: std::collections::BTreeSet::new(),
        };

        let result =
            restrict_engine(&inst, &src_schema, &tgt_schema, &migration).expect("restrict ok");

        assert_eq!(result.node_count(), 2);
        assert!(result.nodes.contains_key(&1));
    }

    // --- ComputeField tests ---

    #[test]
    #[allow(clippy::expect_used)]
    fn computed_field_template_name() {
        let mut node = Node::new(0, "heading");
        node.extra_fields.insert("level".to_string(), Value::Int(2));

        // (concat "h" (int_to_str level))
        let expr = panproto_expr::Expr::Builtin(
            panproto_expr::BuiltinOp::Concat,
            vec![
                panproto_expr::Expr::Lit(panproto_expr::Literal::Str("h".to_string())),
                panproto_expr::Expr::Builtin(
                    panproto_expr::BuiltinOp::IntToStr,
                    vec![panproto_expr::Expr::Var(std::sync::Arc::from("level"))],
                ),
            ],
        );

        let transform = FieldTransform::ComputeField {
            target_key: "name".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Opaque,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("name"),
            Some(&Value::Str("h2".into()))
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn computed_field_reads_nested_attrs() {
        let mut node = Node::new(0, "heading");
        let mut attrs = HashMap::new();
        attrs.insert("level".to_string(), Value::Int(3));
        node.extra_fields
            .insert("attrs".to_string(), Value::Unknown(attrs));

        // (concat "h" (int_to_str attrs.level))
        let expr = panproto_expr::Expr::Builtin(
            panproto_expr::BuiltinOp::Concat,
            vec![
                panproto_expr::Expr::Lit(panproto_expr::Literal::Str("h".to_string())),
                panproto_expr::Expr::Builtin(
                    panproto_expr::BuiltinOp::IntToStr,
                    vec![panproto_expr::Expr::Var(std::sync::Arc::from(
                        "attrs.level",
                    ))],
                ),
            ],
        );

        let transform = FieldTransform::ComputeField {
            target_key: "name".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Opaque,
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("name"),
            Some(&Value::Str("h3".into()))
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn case_transform_sets_field_conditionally() {
        use crate::value::Value;
        use panproto_expr::{BuiltinOp, Expr, Literal};
        use std::sync::Arc;

        let mut node = Node::new(0, "heading");
        node.extra_fields.insert("level".into(), Value::Int(1));
        node.extra_fields
            .insert("name".into(), Value::Str("heading".into()));

        let case = FieldTransform::Case {
            branches: vec![
                CaseBranch {
                    predicate: Expr::builtin(
                        BuiltinOp::Eq,
                        vec![Expr::Var(Arc::from("level")), Expr::Lit(Literal::Int(1))],
                    ),
                    transforms: vec![FieldTransform::ComputeField {
                        target_key: "name".into(),
                        expr: Expr::Lit(Literal::Str("h1".into())),
                        inverse: None,
                        coercion_class: panproto_gat::CoercionClass::Opaque,
                    }],
                },
                CaseBranch {
                    predicate: Expr::builtin(
                        BuiltinOp::Eq,
                        vec![Expr::Var(Arc::from("level")), Expr::Lit(Literal::Int(2))],
                    ),
                    transforms: vec![FieldTransform::ComputeField {
                        target_key: "name".into(),
                        expr: Expr::Lit(Literal::Str("h2".into())),
                        inverse: None,
                        coercion_class: panproto_gat::CoercionClass::Opaque,
                    }],
                },
            ],
        };

        apply_field_transforms(&mut node, &[case], &TransformContext::detached())
            .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("name"),
            Some(&Value::Str("h1".into()))
        );
    }

    // --- Child scalar access tests ---

    /// Build a 3-node instance: root object + two string children.
    fn instance_with_scalar_children() -> (WInstance, HashMap<String, Value>) {
        let mut nodes = HashMap::new();
        nodes.insert(0, Node::new(0, "body"));
        nodes.insert(
            1,
            Node::new(1, "body.repo").with_value(FieldPresence::Present(Value::Str(
                "at://did:plc:abc/app.bsky.feed.post/rkey123".into(),
            ))),
        );
        nodes.insert(
            2,
            Node::new(2, "body.text")
                .with_value(FieldPresence::Present(Value::Str("hello world".into()))),
        );

        let edge_repo = Edge {
            src: "body".into(),
            tgt: "body.repo".into(),
            kind: "prop".into(),
            name: Some("repo".into()),
        };
        let edge_text = Edge {
            src: "body".into(),
            tgt: "body.text".into(),
            kind: "prop".into(),
            name: Some("text".into()),
        };

        let arcs = vec![(0, 1, edge_repo), (0, 2, edge_text)];
        let instance = WInstance::new(nodes, arcs, vec![], 0, "body".into());
        let scalars = collect_scalar_child_values(&instance, 0);
        (instance, scalars)
    }

    /// Two children of `r` on the named field `tag`, holding 1 and 2.
    fn two_values_on_one_field() -> Result<(Schema, WInstance, Edge), panproto_schema::SchemaError>
    {
        let protocol = panproto_schema::Protocol::default();
        let schema = panproto_schema::SchemaBuilder::new(&protocol)
            .vertex("r", "record", None)
            .and_then(|b| b.vertex("s", "integer", None))
            .and_then(|b| b.edge("r", "s", "prop", Some("tag")))
            .and_then(panproto_schema::SchemaBuilder::build)?;
        let tag = Edge {
            src: "r".into(),
            tgt: "s".into(),
            kind: "prop".into(),
            name: Some("tag".into()),
        };
        let nodes = HashMap::from([
            (0, Node::new(0, "r")),
            (
                1,
                Node::new(1, "s").with_value(FieldPresence::Present(Value::Int(1))),
            ),
            (
                2,
                Node::new(2, "s").with_value(FieldPresence::Present(Value::Int(2))),
            ),
        ]);
        let arcs = vec![(0, 1, tag.clone()), (0, 2, tag.clone())];
        Ok((
            schema,
            WInstance::new(nodes, arcs, vec![], 0, "r".into()),
            tag,
        ))
    }

    #[test]
    fn repeated_children_on_a_single_valued_field_stay_a_record()
    -> Result<(), panproto_schema::SchemaError> {
        let (mut schema, instance, tag) = two_values_on_one_field()?;
        let both = Value::List(vec![Value::Int(1), Value::Int(2)]);
        // A single-valued field: the node is a record, the field binds both.
        assert_eq!(
            node_to_value(Some(&schema), &instance, 0),
            Value::Unknown(HashMap::from([("tag".to_owned(), both.clone())]))
        );
        assert!(crate::to_json(&schema, &instance).is_err());
        // Without a schema, or on an ordered edge, the children are items.
        assert_eq!(node_to_value(None, &instance, 0), both);
        schema.orderings.insert(tag, 0);
        assert_eq!(node_to_value(Some(&schema), &instance, 0), both);
        // A node marked as a list is a collection whatever its edges.
        let (schema, mut instance, _) = two_values_on_one_field()?;
        if let Some(root) = instance.nodes.get_mut(&0) {
            root.shape = crate::metadata::NodeShape::List;
        }
        assert_eq!(node_to_value(Some(&schema), &instance, 0), both);
        Ok(())
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn compute_field_reads_scalar_child() {
        // ComputeField must read string fields stored as child
        // vertices, not just those in `extra_fields`. This unit test
        // covers the basic access path; the integration test
        // `at_uri_decomposition_end_to_end` exercises real Split /
        // Index expressions for full AT-URI parsing.
        let (_instance, scalars) = instance_with_scalar_children();
        let mut node = Node::new(0, "body");

        let expr = panproto_expr::Expr::Var(std::sync::Arc::from("repo"));

        let transform = FieldTransform::ComputeField {
            target_key: "repo_copy".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(
            &mut node,
            &[transform],
            &TransformContext::from_child_values(scalars),
        )
        .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("repo_copy"),
            Some(&Value::Str(
                "at://did:plc:abc/app.bsky.feed.post/rkey123".into()
            )),
            "ComputeField should read scalar child value via dependent-sum projection"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn apply_expr_on_scalar_child() {
        let (_instance, scalars) = instance_with_scalar_children();
        let mut node = Node::new(0, "body");

        // ApplyExpr on "text" (a child scalar): should find it and write
        // the transformed result to extra_fields.
        let expr = panproto_expr::Expr::Builtin(
            panproto_expr::BuiltinOp::Concat,
            vec![
                panproto_expr::Expr::Var(std::sync::Arc::from("text")),
                panproto_expr::Expr::Lit(panproto_expr::Literal::Str("!".into())),
            ],
        );
        let transform = FieldTransform::ApplyExpr {
            key: "text".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(
            &mut node,
            &[transform],
            &TransformContext::from_child_values(scalars),
        )
        .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("text"),
            Some(&Value::Str("hello world!".into())),
            "ApplyExpr should read child scalar and write result to extra_fields"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn case_branch_on_scalar_child() {
        use panproto_expr::{BuiltinOp, Expr, Literal};
        use std::sync::Arc;

        let (_instance, scalars) = instance_with_scalar_children();
        let mut node = Node::new(0, "body");

        // Branch: if (contains repo "did:plc") then add field "has_did" = true
        let case = FieldTransform::Case {
            branches: vec![CaseBranch {
                predicate: Expr::builtin(
                    BuiltinOp::Contains,
                    vec![
                        Expr::Var(Arc::from("repo")),
                        Expr::Lit(Literal::Str("did:plc".into())),
                    ],
                ),
                transforms: vec![FieldTransform::AddField {
                    key: "has_did".into(),
                    value: Value::Bool(true),
                }],
            }],
        };
        apply_field_transforms(
            &mut node,
            &[case],
            &TransformContext::from_child_values(scalars),
        )
        .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("has_did"),
            Some(&Value::Bool(true)),
            "Case predicate should evaluate against child scalar values"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn drop_field_on_extra_field_still_works() {
        let mut node = Node::new(0, "v");
        node.extra_fields
            .insert("keep".into(), Value::Str("yes".into()));
        node.extra_fields
            .insert("drop_me".into(), Value::Str("bye".into()));

        let transform = FieldTransform::DropField {
            key: "drop_me".into(),
        };
        apply_field_transforms(&mut node, &[transform], &TransformContext::detached())
            .expect("transform should evaluate");

        assert!(node.extra_fields.contains_key("keep"));
        assert!(!node.extra_fields.contains_key("drop_me"));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn child_scalars_do_not_override_extra_fields() {
        // When a key exists in both extra_fields and child_scalars,
        // extra_fields must take precedence (binding order correctness).
        let mut node = Node::new(0, "v");
        node.extra_fields
            .insert("repo".into(), Value::Str("from_extra_fields".into()));

        let mut child_scalars = HashMap::new();
        child_scalars.insert("repo".into(), Value::Str("from_child".into()));

        let expr = panproto_expr::Expr::Var(std::sync::Arc::from("repo"));
        let transform = FieldTransform::ComputeField {
            target_key: "repo_copy".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };
        apply_field_transforms(
            &mut node,
            &[transform],
            &TransformContext::from_child_values(child_scalars.clone()),
        )
        .expect("transform should evaluate");

        assert_eq!(
            node.extra_fields.get("repo_copy"),
            Some(&Value::Str("from_extra_fields".into())),
            "extra_fields must take precedence over child_scalars"
        );
    }

    #[test]
    fn collect_scalar_child_values_completeness() {
        let (instance, scalars) = instance_with_scalar_children();
        assert_eq!(scalars.len(), 2, "should collect both scalar children");
        assert_eq!(
            scalars.get("repo"),
            Some(&Value::Str(
                "at://did:plc:abc/app.bsky.feed.post/rkey123".into()
            ))
        );
        assert_eq!(scalars.get("text"), Some(&Value::Str("hello world".into())));

        // Root node has no parent, so collecting from a non-existent parent returns empty
        assert!(collect_scalar_child_values(&instance, 99).is_empty());
    }

    #[test]
    fn env_monotonicity() {
        // build_env_with_children must bind every key that
        // build_env_from_extra_fields binds, with the same value.
        let mut extra = HashMap::new();
        extra.insert("alpha".into(), Value::Str("a".into()));
        extra.insert("beta".into(), Value::Int(42));

        let mut children = HashMap::new();
        children.insert("gamma".into(), Value::Str("g".into()));
        children.insert("delta".into(), Value::Bool(true));

        let env_base = build_env_from_extra_fields(&extra);
        let env_extended = build_env_with_children(&extra, &children);

        // Every binding from base must be present in extended
        let config = panproto_expr::EvalConfig::default();
        for key in ["alpha", "beta"] {
            let var = panproto_expr::Expr::Var(std::sync::Arc::from(key));
            let base_result = panproto_expr::eval(&var, &env_base, &config).ok();
            let ext_result = panproto_expr::eval(&var, &env_extended, &config).ok();
            assert_eq!(
                base_result, ext_result,
                "binding for {key} must match between base and extended env"
            );
        }

        // Extended env should also have child bindings
        for key in ["gamma", "delta"] {
            let var = panproto_expr::Expr::Var(std::sync::Arc::from(key));
            assert!(
                panproto_expr::eval(&var, &env_extended, &config).is_ok(),
                "extended env should bind child scalar {key}"
            );
        }
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn compute_field_deterministic() {
        // Applying the same ComputeField twice produces the same result
        // (fiber endomorphism idempotence when source data is unchanged).
        let (_instance, scalars) = instance_with_scalar_children();
        let expr = panproto_expr::Expr::Var(std::sync::Arc::from("repo"));
        let transform = FieldTransform::ComputeField {
            target_key: "derived".to_string(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        };

        let mut node1 = Node::new(0, "body");
        apply_field_transforms(
            &mut node1,
            std::slice::from_ref(&transform),
            &TransformContext::from_child_values(scalars.clone()),
        )
        .expect("transform should evaluate");
        let result1 = node1.extra_fields.get("derived").cloned();

        let mut node2 = Node::new(0, "body");
        apply_field_transforms(
            &mut node2,
            std::slice::from_ref(&transform),
            &TransformContext::from_child_values(scalars),
        )
        .expect("transform should evaluate");
        let result2 = node2.extra_fields.get("derived").cloned();

        assert_eq!(result1, result2, "ComputeField must be deterministic");
    }

    /// Every [`FieldTransform`] variant, translated to a [`TermAssignment`]
    /// and lowered back, produces the same result as applying the original
    /// transform directly. This certifies that the term-assignment algebra
    /// faithfully re-expresses each field transform.
    #[test]
    #[allow(clippy::expect_used)]
    fn field_transform_term_equivalence() {
        use panproto_expr::{BuiltinOp, Expr, Literal};
        use std::sync::Arc;

        fn fixture() -> Node {
            let mut node = Node::new(0, "row");
            node.extra_fields
                .insert("a".into(), Value::Str("hello".into()));
            node.extra_fields.insert(
                "refs".into(),
                Value::List(vec![Value::Str("x".into()), Value::Str("keep".into())]),
            );
            let mut attrs = HashMap::new();
            attrs.insert("k".into(), Value::Int(1));
            node.extra_fields
                .insert("attrs".into(), Value::Unknown(attrs));
            node
        }

        let variants: Vec<FieldTransform> = vec![
            FieldTransform::RenameField {
                old_key: "a".into(),
                new_key: "b".into(),
            },
            FieldTransform::DropField { key: "a".into() },
            FieldTransform::AddField {
                key: "c".into(),
                value: Value::Int(7),
            },
            FieldTransform::KeepFields {
                keys: vec!["a".into()],
            },
            FieldTransform::ApplyExpr {
                key: "a".into(),
                expr: Expr::Builtin(
                    BuiltinOp::Concat,
                    vec![
                        Expr::Var(Arc::from("a")),
                        Expr::Lit(Literal::Str("!".into())),
                    ],
                ),
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Opaque,
            },
            FieldTransform::ComputeField {
                target_key: "d".into(),
                expr: Expr::Var(Arc::from("a")),
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Projection,
            },
            FieldTransform::PathTransform {
                path: vec!["attrs".into()],
                inner: Box::new(FieldTransform::RenameField {
                    old_key: "k".into(),
                    new_key: "kk".into(),
                }),
            },
            FieldTransform::MapReferences {
                field: "refs".into(),
                rename_map: HashMap::from([("x".to_string(), Some("y".to_string()))]),
            },
            FieldTransform::Case {
                branches: vec![CaseBranch {
                    predicate: Expr::Lit(Literal::Bool(true)),
                    transforms: vec![FieldTransform::AddField {
                        key: "flag".into(),
                        value: Value::Bool(true),
                    }],
                }],
            },
        ];

        let apply = |ft: &FieldTransform| {
            let mut node = fixture();
            let ctx = TransformContext::detached();
            apply_field_transforms(&mut node, std::slice::from_ref(ft), &ctx)
                .expect("transform should evaluate");
            node
        };

        for ft in &variants {
            let direct = apply(ft);

            // Round-trip the transform through the term-assignment algebra
            // and apply the lowered assignment.
            let assignment = TermAssignment::from_field_transform(ft);
            let via_term = apply(&assignment.to_field_transform());

            assert_eq!(
                direct.extra_fields, via_term.extra_fields,
                "term-assignment path must match direct field transform for {ft:?}",
            );

            // The flat-row substitution path agrees for the whole-row cases
            // that carry over to a relational row.
            let mut row = fixture().extra_fields;
            apply_term_assignments_to_row(&mut row, std::slice::from_ref(&assignment))
                .expect("transform should evaluate");
            assert_eq!(
                row, direct.extra_fields,
                "flat-row term substitution must match for {ft:?}",
            );
        }
    }

    // --- Property-based tests ---

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod property {
        use super::*;
        use proptest::prelude::*;

        /// Generate a random schema + instance with N scalar children
        /// under a root object node.
        fn arb_instance_with_scalars()
        -> impl Strategy<Value = (WInstance, HashMap<String, Value>, Vec<String>)> {
            (1..=5usize).prop_flat_map(|n| {
                prop::collection::vec("[a-z]{1,8}".prop_map(String::from), n..=n).prop_flat_map(
                    move |values| {
                        prop::collection::vec("[a-z]{1,6}".prop_map(String::from), n..=n).prop_map(
                            move |names| {
                                let values = values.clone();
                                // Deduplicate names
                                let mut seen = std::collections::HashSet::new();
                                let deduped: Vec<String> = names
                                    .iter()
                                    .map(|name| {
                                        let mut candidate = name.clone();
                                        let mut i = 0;
                                        while seen.contains(&candidate) {
                                            candidate = format!("{name}{i}");
                                            i += 1;
                                        }
                                        seen.insert(candidate.clone());
                                        candidate
                                    })
                                    .collect();

                                let mut nodes = HashMap::new();
                                nodes.insert(0, Node::new(0, "root"));

                                let mut arcs = Vec::new();
                                for (i, (name, val)) in
                                    deduped.iter().zip(values.iter()).enumerate()
                                {
                                    let nid = u32::try_from(i + 1).unwrap();
                                    let anchor = format!("root.{name}");
                                    nodes.insert(
                                        nid,
                                        Node::new(nid, anchor.as_str()).with_value(
                                            FieldPresence::Present(Value::Str(val.clone())),
                                        ),
                                    );
                                    arcs.push((
                                        0,
                                        nid,
                                        Edge {
                                            src: "root".into(),
                                            tgt: Name::from(anchor.as_str()),
                                            kind: "prop".into(),
                                            name: Some(Name::from(name.as_str())),
                                        },
                                    ));
                                }

                                let instance =
                                    WInstance::new(nodes, arcs, vec![], 0, "root".into());
                                let scalars = collect_scalar_child_values(&instance, 0);
                                (instance, scalars, deduped)
                            },
                        )
                    },
                )
            })
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn prop_child_scalar_collection_complete(
                (_instance, scalars, names) in arb_instance_with_scalars()
            ) {
                // Every child name must appear in the scalar collection.
                for name in &names {
                    prop_assert!(
                        scalars.contains_key(name),
                        "child scalar {name} missing from collection"
                    );
                }
                prop_assert_eq!(
                    scalars.len(), names.len(),
                    "scalar count must match child count"
                );
            }

            #[test]
            #[allow(clippy::expect_used)]
            fn prop_compute_field_reads_any_child(
                (_instance, scalars, names) in arb_instance_with_scalars()
            ) {
                // ComputeField should be able to read any child scalar by name.
                for name in &names {
                    let expr = panproto_expr::Expr::Var(std::sync::Arc::from(name.as_str()));
                    let transform = FieldTransform::ComputeField {
                        target_key: format!("{name}_copy"),
                        expr,
                        inverse: None,
                        coercion_class: panproto_gat::CoercionClass::Projection,
                    };
                    let mut node = Node::new(0, "root");
                    apply_field_transforms(&mut node, &[transform], &TransformContext::from_child_values(scalars.clone())).expect("transform should evaluate");
                    let expected = scalars.get(name);
                    let actual = node.extra_fields.get(&format!("{name}_copy"));
                    prop_assert_eq!(
                        actual, expected,
                        "ComputeField should read child scalar"
                    );
                }
            }

            #[test]
            fn prop_env_monotonicity(
                (_instance, scalars, _names) in arb_instance_with_scalars()
            ) {
                // Adding child_scalars must not remove or change any existing
                // extra_field binding. (Monotonicity of environment extension.)
                let mut extra = HashMap::new();
                extra.insert("sentinel".into(), Value::Str("sentinel_val".into()));

                let env_base = build_env_from_extra_fields(&extra);
                let env_extended = build_env_with_children(&extra, &scalars);

                let var = panproto_expr::Expr::Var(std::sync::Arc::from("sentinel"));
                let config = panproto_expr::EvalConfig::default();
                let base_result = panproto_expr::eval(&var, &env_base, &config).ok();
                let ext_result = panproto_expr::eval(&var, &env_extended, &config).ok();
                prop_assert_eq!(
                    base_result, ext_result,
                    "existing extra_field binding must be preserved"
                );
            }

            #[test]
            fn prop_identity_restrict_preserves_all_values(
                (instance, _scalars, _names) in arb_instance_with_scalars()
            ) {
                // Identity migration with empty field_transforms: passing
                // child_scalars must not corrupt the instance.
                use smallvec::SmallVec;

                let mut vertices = HashMap::new();
                let mut edges_map = HashMap::new();
                let mut outgoing: HashMap<Name, SmallVec<Edge, 4>> = HashMap::new();
                let mut incoming: HashMap<Name, SmallVec<Edge, 4>> = HashMap::new();
                let mut between: HashMap<(Name, Name), SmallVec<Edge, 2>> = HashMap::new();

                for node in instance.nodes.values() {
                    vertices.insert(
                        node.anchor.clone(),
                        panproto_schema::Vertex {
                            id: node.anchor.clone(),
                            kind: if node.value.is_some() { "string".into() } else { "object".into() },
                            nsid: None,
                        },
                    );
                }
                for (p, c, e) in &instance.arcs {
                    let _ = p;
                    let _ = c;
                    edges_map.insert(e.clone(), e.kind.clone());
                    outgoing.entry(e.src.clone()).or_default().push(e.clone());
                    incoming.entry(e.tgt.clone()).or_default().push(e.clone());
                    between.entry((e.src.clone(), e.tgt.clone())).or_default().push(e.clone());
                }

                let schema = panproto_schema::Schema {
                    protocol: "test".into(),
                    vertices,
                    edges: edges_map,
                    hyper_edges: HashMap::new(),
                    constraints: HashMap::new(),
                    required: HashMap::new(),
                    nsids: HashMap::new(),
            entries: Vec::new(),
                    variants: HashMap::new(),
                    orderings: HashMap::new(),
                    recursion_points: HashMap::new(),
                    spans: HashMap::new(),
                    usage_modes: HashMap::new(),
                    nominal: HashMap::new(),
                    coercions: HashMap::new(),
                    mergers: HashMap::new(),
                    defaults: HashMap::new(),
                    policies: HashMap::new(),
                    outgoing,
                    incoming,
                    between,
                    ..Default::default()
                };

                let surviving_verts = schema.vertices.keys().cloned().collect();
                let surviving_edges = schema.edges.keys().cloned().collect();
                let migration = CompiledMigration {
                    surviving_verts,
                    surviving_edges,
                    vertex_remap: HashMap::new(),
                    edge_remap: HashMap::new(),
                    resolver: HashMap::new(),
                    hyper_resolver: HashMap::new(),
                    field_transforms: HashMap::new(),
                    conditional_survival: HashMap::new(),
                    op_term_assignments: HashMap::new(),
                    expansion_path: HashMap::new(), severed: std::collections::BTreeSet::new(), };

                let result = restrict_engine(&instance, &schema, &schema, &migration);
                prop_assert!(result.is_ok(), "identity restrict should succeed");
                let restricted = result.unwrap();
                prop_assert_eq!(
                    restricted.node_count(), instance.node_count(),
                    "identity restrict must preserve node count"
                );
                for (&id, node) in &instance.nodes {
                    let r_node = restricted.nodes.get(&id).unwrap();
                    prop_assert_eq!(&node.anchor, &r_node.anchor);
                    prop_assert_eq!(&node.value, &r_node.value);
                    prop_assert_eq!(&node.extra_fields, &r_node.extra_fields);
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod transform_trace_tests {
    use super::*;
    use crate::value::FieldPresence;
    use panproto_expr::{BuiltinOp, Expr, Literal};

    #[test]
    fn transform_trace_child_context_constructor_remains_const() {
        const fn context(child_values: HashMap<String, Value>) -> TransformContext<'static> {
            TransformContext::from_child_values(child_values)
        }

        let bindings = HashMap::from([("f".to_owned(), Value::Int(1))]);
        let ctx = context(bindings.clone());
        assert_eq!(ctx.child_values, bindings);
        assert!(ctx.instance.is_none());
        assert!(ctx.repeated.is_empty());
        assert!(ctx.not_trees.is_empty());
    }

    fn add(key: &str, value: i64) -> FieldTransform {
        FieldTransform::AddField {
            key: key.to_owned(),
            value: Value::Int(value),
        }
    }

    fn apply(key: &str, expr: Expr) -> FieldTransform {
        FieldTransform::ApplyExpr {
            key: key.to_owned(),
            expr,
            inverse: None,
            coercion_class: panproto_gat::CoercionClass::Projection,
        }
    }

    fn parity(
        source: &Node,
        transforms: &[FieldTransform],
        ctx: &TransformContext<'_>,
    ) -> (Node, Result<Vec<FieldTransform>, RestrictError>) {
        let mut plain = source.clone();
        let mut traced = source.clone();
        let plain_result = apply_field_transforms(&mut plain, transforms, ctx);
        let traced_result = apply_field_transforms_traced(&mut traced, transforms, ctx);
        assert_eq!(
            serde_json::to_value(&plain).expect("node serializes"),
            serde_json::to_value(&traced).expect("node serializes")
        );
        match (&plain_result, &traced_result) {
            (Ok(()), Ok(_)) => {}
            (Err(plain), Err(traced)) => assert_eq!(format!("{plain:?}"), format!("{traced:?}")),
            _ => panic!("plain and traced evaluation must return the same typed result"),
        }
        (traced, traced_result)
    }

    fn exact_trace(actual: &[FieldTransform], expected: &[FieldTransform]) {
        assert_eq!(
            serde_json::to_value(actual).expect("trace serializes"),
            serde_json::to_value(expected).expect("trace serializes")
        );
    }

    #[test]
    fn transform_trace_distinguishes_noops_guards_and_value_namespaces() {
        for presence in [
            None,
            Some(FieldPresence::Absent),
            Some(FieldPresence::Null),
            Some(FieldPresence::Present(Value::Int(0))),
        ] {
            let mut source = Node::new(0, "a");
            source.value = presence.clone();
            source.extra_fields = HashMap::from([
                ("f".to_owned(), Value::Int(1)),
                ("__value__".to_owned(), Value::Int(2)),
            ]);
            let drop = FieldTransform::DropField {
                key: "absent".to_owned(),
            };
            let keep = FieldTransform::KeepFields {
                keys: vec!["f".to_owned(), "__value__".to_owned()],
            };
            let identity = apply("f", Expr::Var("f".into()));
            let own = apply("__value__", Expr::Lit(Literal::Int(0)));
            let field = FieldTransform::ComputeField {
                target_key: "__value__".to_owned(),
                expr: Expr::Lit(Literal::Int(7)),
                inverse: None,
                coercion_class: panproto_gat::CoercionClass::Projection,
            };
            let transforms = vec![
                add("f", 9),
                FieldTransform::RenameField {
                    old_key: "absent".to_owned(),
                    new_key: "f".to_owned(),
                },
                drop.clone(),
                keep.clone(),
                identity.clone(),
                own.clone(),
                field.clone(),
            ];
            let (node, result) = parity(&source, &transforms, &TransformContext::detached());
            let mut expected = vec![drop, keep, identity];
            if matches!(presence, Some(FieldPresence::Present(_))) {
                expected.push(own);
            }
            expected.push(field);
            exact_trace(&result.expect("all transforms evaluate"), &expected);
            assert_eq!(node.value, presence);
            assert_eq!(node.extra_fields.get("__value__"), Some(&Value::Int(7)));
        }
    }

    #[test]
    fn transform_trace_selects_the_first_true_branch_after_its_prefix() {
        let mut source = Node::new(0, "a");
        source.extra_fields.insert("g".to_owned(), Value::Int(1));
        let prefix = apply("g", Expr::Lit(Literal::Int(0)));
        let selected = add("f", 2);
        let transforms = vec![
            prefix.clone(),
            FieldTransform::Case {
                branches: vec![
                    CaseBranch {
                        predicate: Expr::Builtin(
                            BuiltinOp::Eq,
                            vec![Expr::Var("g".into()), Expr::Lit(Literal::Int(0))],
                        ),
                        transforms: vec![selected.clone()],
                    },
                    CaseBranch {
                        predicate: Expr::Lit(Literal::Bool(true)),
                        transforms: vec![add("f", 3)],
                    },
                ],
            },
        ];
        let (node, result) = parity(&source, &transforms, &TransformContext::detached());
        exact_trace(&result.expect("case evaluates"), &[prefix, selected]);
        assert_eq!(node.extra_fields.get("f"), Some(&Value::Int(2)));
    }

    #[test]
    fn transform_trace_paths_preserve_child_suppression_and_error_state() {
        let mut ctx = TransformContext::detached();
        ctx.child_values.insert("child".to_owned(), Value::Int(5));
        for path in [
            Vec::new(),
            vec!["nested".to_owned()],
            vec!["nested".to_owned(), "deeper".to_owned()],
        ] {
            let mut source = Node::new(0, "a");
            source.extra_fields.insert(
                "nested".to_owned(),
                Value::Unknown(HashMap::from([(
                    "deeper".to_owned(),
                    Value::Unknown(HashMap::new()),
                )])),
            );
            let success = FieldTransform::PathTransform {
                path: path.clone(),
                inner: Box::new(FieldTransform::Case {
                    branches: vec![CaseBranch {
                        predicate: Expr::Lit(Literal::Bool(true)),
                        transforms: vec![add("f", 2)],
                    }],
                }),
            };
            let (_, result) = parity(&source, &[success], &ctx);
            let expected = if path.is_empty() {
                add("f", 2)
            } else {
                FieldTransform::PathTransform {
                    path: path.clone(),
                    inner: Box::new(add("f", 2)),
                }
            };
            exact_trace(&result.expect("path evaluates"), &[expected]);
            let failed = FieldTransform::PathTransform {
                path,
                inner: Box::new(FieldTransform::Case {
                    branches: vec![CaseBranch {
                        predicate: Expr::Lit(Literal::Bool(true)),
                        transforms: vec![
                            add("f", 2),
                            FieldTransform::ComputeField {
                                target_key: "g".to_owned(),
                                expr: Expr::Var("child".into()),
                                inverse: None,
                                coercion_class: panproto_gat::CoercionClass::Projection,
                            },
                        ],
                    }],
                }),
            };
            let (_, result) = parity(&source, &[failed], &ctx);
            assert!(
                matches!(result, Err(RestrictError::FieldTransformFailed { key, .. }) if key == "g")
            );
        }
    }

    #[test]
    fn transform_trace_retains_reference_deletion_and_list_filtering() {
        let mut source = Node::new(0, "a");
        source.extra_fields = HashMap::from([
            ("scalar".to_owned(), Value::Str("x".to_owned())),
            (
                "list".to_owned(),
                Value::List(vec![
                    Value::Str("x".to_owned()),
                    Value::Str("y".to_owned()),
                    Value::Int(1),
                ]),
            ),
        ]);
        let transforms: Vec<_> = ["scalar", "list"]
            .into_iter()
            .map(|field| FieldTransform::MapReferences {
                field: field.to_owned(),
                rename_map: HashMap::from([
                    ("x".to_owned(), None),
                    ("y".to_owned(), Some("z".to_owned())),
                ]),
            })
            .collect();
        let (node, result) = parity(&source, &transforms, &TransformContext::detached());
        exact_trace(&result.expect("reference mapping evaluates"), &transforms);
        assert!(!node.extra_fields.contains_key("scalar"));
        assert_eq!(
            node.extra_fields.get("list"),
            Some(&Value::List(vec![
                Value::Str("z".to_owned()),
                Value::Int(1)
            ]))
        );
    }
}
