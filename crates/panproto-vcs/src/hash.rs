//! Content-addressing via canonical serialization and blake3 hashing.
//!
//! Every object in the VCS is identified by a blake3 hash of its canonical
//! `MessagePack` representation. Canonical forms sort all map entries by key
//! (using [`BTreeMap`]) and exclude derived/precomputed fields.

use panproto_gat::Name;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use panproto_mig::Migration;
use panproto_schema::{
    Constraint, Edge, HyperEdge, Key, RecursionPoint, Reference, Schema, Span, TargetSet,
    UsageMode, Variant, Vertex,
};
use serde::{Deserialize, Serialize};

use crate::error::VcsError;
use crate::object::{CommitObject, ComplementObject, DataSetObject, EditLogObject, TagObject};

/// A content-addressed object identifier: a blake3 hash (32 bytes).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObjectId([u8; 32]);

impl ObjectId {
    /// The zero object ID (useful as a sentinel).
    pub const ZERO: Self = Self([0u8; 32]);

    /// Create an `ObjectId` from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Return the raw bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Return the first 7 hex characters (short form for display).
    #[must_use]
    pub fn short(&self) -> String {
        let full = self.to_string();
        full[..7].to_owned()
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({})", self.short())
    }
}

/// Error parsing a hex string as an `ObjectId`.
#[derive(Debug, thiserror::Error)]
#[error("invalid object id: {reason}")]
pub struct ParseObjectIdError {
    reason: String,
}

impl FromStr for ObjectId {
    type Err = ParseObjectIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() != 64 {
            return Err(ParseObjectIdError {
                reason: format!("expected 64 hex chars, got {}", s.len()),
            });
        }
        let mut bytes = [0u8; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte =
                u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|e| ParseObjectIdError {
                    reason: e.to_string(),
                })?;
        }
        Ok(Self(bytes))
    }
}

// ---------------------------------------------------------------------------
// Canonical forms: private structs with deterministic field ordering.
// These exist only for hashing; they are never persisted directly.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct CanonicalVertex {
    id: String,
    kind: String,
    nsid: Option<String>,
}

impl From<&Vertex> for CanonicalVertex {
    fn from(v: &Vertex) -> Self {
        Self {
            id: v.id.to_string(),
            kind: v.kind.to_string(),
            nsid: v.nsid.as_ref().map(Name::to_string),
        }
    }
}

#[derive(Serialize)]
struct CanonicalHyperEdge {
    id: String,
    kind: String,
    signature: BTreeMap<String, String>,
    parent_label: String,
}

impl From<&HyperEdge> for CanonicalHyperEdge {
    fn from(he: &HyperEdge) -> Self {
        Self {
            id: he.id.to_string(),
            kind: he.kind.to_string(),
            signature: he
                .signature
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            parent_label: he.parent_label.to_string(),
        }
    }
}

#[derive(Serialize)]
struct CanonicalCoercionSpec {
    forward: panproto_expr::Expr,
    inverse: Option<panproto_expr::Expr>,
    class: panproto_gat::CoercionClass,
}

/// Canonical schema with `BTreeMap` fields, sorted `Vec`s, and no precomputed indices.
///
/// This form covers 18 of the [`Schema`]'s 22 fields. It omits `entries` and
/// the three derived adjacency indices (`outgoing`, `incoming`, `between`),
/// so two schemas that differ only in their pointing hash to the same
/// [`ObjectId`].
///
/// The other canonical form in the tree is
/// [`panproto_schema::canonical_bytes`], which covers all 22 fields,
/// `entries` included, and therefore separates schemas this one identifies.
/// Both choices are deliberate: for the VCS a change of pointing is not a
/// change of schema content, whereas for a span apex the pointing is part of
/// the apex's identity, since it is what an instance layer roots its data at.
/// Use this form for VCS content addressing and the schema-crate encoding
/// wherever the basepoints matter.
#[derive(Serialize)]
struct CanonicalSchema {
    protocol: String,
    vertices: BTreeMap<String, CanonicalVertex>,
    edges: BTreeMap<Edge, String>,
    hyper_edges: BTreeMap<String, CanonicalHyperEdge>,
    constraints: BTreeMap<String, Vec<Constraint>>,
    required: BTreeMap<String, Vec<Edge>>,
    nsids: BTreeMap<String, String>,
    variants: BTreeMap<String, Vec<Variant>>,
    orderings: BTreeMap<Edge, u32>,
    recursion_points: BTreeMap<String, RecursionPoint>,
    spans: BTreeMap<String, Span>,
    usage_modes: BTreeMap<Edge, UsageMode>,
    nominal: BTreeMap<String, bool>,
    coercions: BTreeMap<(String, String), CanonicalCoercionSpec>,
    mergers: BTreeMap<String, panproto_expr::Expr>,
    defaults: BTreeMap<String, panproto_expr::Expr>,
    policies: BTreeMap<String, panproto_expr::Expr>,
    /// The keys, references, and optional target sets the schema declares.
    /// Omitting the element when all declaration maps are empty keeps the
    /// positional encoding, and so the object id, of every schema that
    /// declares nothing exactly what it was before declarations existed.
    #[serde(skip_serializing_if = "Option::is_none")]
    decls: Option<CanonicalDeclarations>,
}

/// The pre-target-set declaration shape.
type LegacyDeclarations = (BTreeMap<String, Vec<Key>>, BTreeMap<String, Reference>);

/// The declaration shape used when a schema declares a target set.
type ExtendedDeclarations = (
    BTreeMap<String, Vec<Key>>,
    BTreeMap<String, Reference>,
    BTreeMap<String, TargetSet>,
);

/// Canonical declaration bytes with a backwards-compatible extension.
///
/// The variants are not serialized. Instead, each delegates directly to its
/// tuple so schemas without target sets keep their exact pre-extension bytes.
enum CanonicalDeclarations {
    Legacy(LegacyDeclarations),
    Extended(ExtendedDeclarations),
}

impl Serialize for CanonicalDeclarations {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Legacy(declarations) => declarations.serialize(serializer),
            Self::Extended(declarations) => declarations.serialize(serializer),
        }
    }
}

/// The canonical declarations of a schema, or `None` when it declares
/// nothing. Each key list is written in ascending key id order.
fn canonical_declarations(s: &Schema) -> Option<CanonicalDeclarations> {
    if s.declarations.is_empty() {
        return None;
    }
    let keys = s
        .declarations
        .keys
        .iter()
        .map(|(vertex, keys)| {
            let mut sorted = keys.clone();
            sorted.sort_by(|a, b| a.id.cmp(&b.id));
            (vertex.to_string(), sorted)
        })
        .collect();
    let references = s
        .declarations
        .references
        .iter()
        .map(|(id, reference)| (id.to_string(), reference.clone()))
        .collect();
    if s.declarations.target_sets.is_empty() {
        Some(CanonicalDeclarations::Legacy((keys, references)))
    } else {
        let target_sets = s
            .declarations
            .target_sets
            .iter()
            .map(|(id, target_set)| (id.to_string(), target_set.clone()))
            .collect();
        Some(CanonicalDeclarations::Extended((
            keys,
            references,
            target_sets,
        )))
    }
}

impl From<&Schema> for CanonicalSchema {
    fn from(s: &Schema) -> Self {
        let mut constraints: BTreeMap<String, Vec<Constraint>> = s
            .constraints
            .iter()
            .map(|(k, v)| {
                let mut sorted = v.clone();
                sorted.sort();
                (k.to_string(), sorted)
            })
            .collect();
        // Remove empty constraint lists.
        constraints.retain(|_, v| !v.is_empty());

        let mut required: BTreeMap<String, Vec<Edge>> = s
            .required
            .iter()
            .map(|(k, v)| {
                let mut sorted = v.clone();
                sorted.sort();
                (k.to_string(), sorted)
            })
            .collect();
        required.retain(|_, v| !v.is_empty());

        Self {
            protocol: s.protocol.clone(),
            vertices: s
                .vertices
                .iter()
                .map(|(k, v)| (k.to_string(), CanonicalVertex::from(v)))
                .collect(),
            edges: s
                .edges
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
            hyper_edges: s
                .hyper_edges
                .iter()
                .map(|(k, v)| (k.to_string(), CanonicalHyperEdge::from(v)))
                .collect(),
            constraints,
            required,
            nsids: s
                .nsids
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            variants: s
                .variants
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            orderings: s.orderings.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            recursion_points: s
                .recursion_points
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            spans: s
                .spans
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            usage_modes: s
                .usage_modes
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            nominal: s.nominal.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            coercions: s
                .coercions
                .iter()
                .map(|((k1, k2), v)| {
                    (
                        (k1.to_string(), k2.to_string()),
                        CanonicalCoercionSpec {
                            forward: v.forward.clone(),
                            inverse: v.inverse.clone(),
                            class: v.class,
                        },
                    )
                })
                .collect(),
            mergers: s
                .mergers
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            defaults: s
                .defaults
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            policies: s
                .policies
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            decls: canonical_declarations(s),
        }
    }
}

/// The canonical hyper-edge resolver: a fan shape — hyper-edge ID with the
/// sorted, deduplicated label set it governs — to the target hyper-edge and
/// its label remapping.
type CanonicalHyperResolver = BTreeMap<(String, Vec<String>), (String, BTreeMap<String, String>)>;

/// Canonical migration where all `HashMap` fields become `BTreeMap`.
#[derive(Serialize)]
struct CanonicalMigration {
    src: ObjectId,
    tgt: ObjectId,
    vertex_map: BTreeMap<String, String>,
    edge_map: BTreeMap<Edge, Edge>,
    hyper_edge_map: BTreeMap<String, String>,
    label_map: BTreeMap<(String, String), String>,
    resolver: BTreeMap<(String, String), Edge>,
    hyper_resolver: CanonicalHyperResolver,
    expr_resolvers: BTreeMap<(String, String), panproto_expr::Expr>,
    coercions: BTreeMap<String, panproto_schema::CoercionSpec>,
    /// Last and written only when nonempty, so that a migration that severs
    /// no edge hashes to the bytes of its other fields.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    severed: BTreeSet<Edge>,
}

// ---------------------------------------------------------------------------
// Public hashing functions
// ---------------------------------------------------------------------------

/// Compute the content-addressed ID of a schema.
///
/// The hash excludes precomputed indices (`outgoing`, `incoming`, `between`)
/// since those are derived data.
///
/// # Errors
///
/// Returns an error if canonical serialization fails.
pub fn hash_schema(schema: &Schema) -> Result<ObjectId, VcsError> {
    let canonical = CanonicalSchema::from(schema);
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a migration.
///
/// The hash includes the source and target schema object IDs so that the
/// same morphism applied between different schema pairs produces distinct
/// migration IDs.
///
/// # Errors
///
/// Returns an error if canonical serialization fails.
pub fn hash_migration(
    src: ObjectId,
    tgt: ObjectId,
    migration: &Migration,
) -> Result<ObjectId, VcsError> {
    // Canonicalize hyper_resolver on its whole key. The label component is a
    // set, so it is sorted and deduplicated: a permutation names the same
    // migration, while two entries governing different label sets on one
    // hyper-edge stay distinct.
    let hyper_resolver: CanonicalHyperResolver = migration
        .hyper_resolver
        .iter()
        .map(|((he_id, labels), (tgt_he, remap))| {
            let mut labels: Vec<String> = labels.iter().map(ToString::to_string).collect();
            labels.sort_unstable();
            labels.dedup();
            let sorted_remap: BTreeMap<String, String> = remap
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            (
                (he_id.to_string(), labels),
                (tgt_he.to_string(), sorted_remap),
            )
        })
        .collect();

    let canonical = CanonicalMigration {
        src,
        tgt,
        vertex_map: migration
            .vertex_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        edge_map: migration
            .edge_map
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        hyper_edge_map: migration
            .hyper_edge_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        label_map: migration
            .label_map
            .iter()
            .map(|((k1, k2), v)| ((k1.to_string(), k2.to_string()), v.to_string()))
            .collect(),
        resolver: migration
            .resolver
            .iter()
            .map(|((k1, k2), v)| ((k1.to_string(), k2.to_string()), v.clone()))
            .collect(),
        hyper_resolver,
        expr_resolvers: migration
            .expr_resolvers
            .iter()
            .map(|((k1, k2), v)| ((k1.to_string(), k2.to_string()), v.clone()))
            .collect(),
        coercions: migration
            .coercions
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        severed: migration.severed.clone(),
    };
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a commit.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_commit(commit: &CommitObject) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(commit)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Hash an annotated tag object.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_tag(tag: &TagObject) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(tag)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a data set.
///
/// Uses a canonical `BTreeMap` form to ensure deterministic hashing
/// regardless of field ordering.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_dataset(dataset: &DataSetObject) -> Result<ObjectId, VcsError> {
    let mut canonical: BTreeMap<&str, Vec<u8>> = BTreeMap::from([
        ("schema_id", rmp_serde::to_vec(&dataset.schema_id)?),
        ("data", rmp_serde::to_vec(&dataset.data)?),
        ("record_count", rmp_serde::to_vec(&dataset.record_count)?),
        ("key", rmp_serde::to_vec(&dataset.key)?),
    ]);
    // An unrecorded protocol contributes nothing, so a data set that predates
    // the field keeps its ID.
    if let Some(protocol_id) = &dataset.protocol_id {
        canonical.insert("protocol_id", rmp_serde::to_vec(protocol_id)?);
    }
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a complement.
///
/// Uses a canonical `BTreeMap` form to ensure deterministic hashing.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_complement(complement: &ComplementObject) -> Result<ObjectId, VcsError> {
    let canonical: BTreeMap<&str, Vec<u8>> = BTreeMap::from([
        ("migration_id", rmp_serde::to_vec(&complement.migration_id)?),
        ("data_id", rmp_serde::to_vec(&complement.data_id)?),
        ("complement", rmp_serde::to_vec(&complement.complement)?),
    ]);
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of an expression.
///
/// The hash is computed from the canonical `MessagePack` serialization
/// of the expression AST.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_expr(expr: &panproto_expr::Expr) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(expr)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a protocol definition.
///
/// The hash includes all protocol fields via direct serialization.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_protocol(protocol: &panproto_schema::Protocol) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(protocol)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a protocol environment, which is
/// ordered by name.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_protocol_environment(
    environment: &crate::environment::ProtocolEnvironment,
) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(&("protocol_environment", environment))?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a GAT theory.
///
/// Theory's custom `Serialize` implementation only emits `Vec`-based
/// fields (sorts, ops, eqs, `directed_eqs`, policies) and scalar
/// fields (name, extends), all of which have deterministic ordering.
/// Direct serialisation is safe.
///
/// # Stability
///
/// Unlike [`panproto_gat::Ident`]'s [`std::hash::Hash`] impl, this
/// function is the **canonical cross-process and durable-storage
/// fingerprint** for a `Theory`:
///
/// - Within one panproto release, `hash_theory(t) == hash_theory(t')`
///   iff `t` and `t'` serialise to byte-identical msgpack.
/// - The serialise-via-display-name design means scope-tag rotation
///   between processes does not change the hash.
/// - The hash is intended to be stable across patch versions; minor
///   versions may change the serde shape (and so the hash) when a
///   field is added, removed, or reordered. Code that stores hashes
///   on disk should re-hash on every panproto upgrade rather than
///   treating them as forever-stable.
/// - `1.0` will commit to a stable serde shape; until then, treat
///   the hash as best-effort across minor-version boundaries.
///
/// For an identity scoped to one process lifetime, use
/// [`panproto_gat::Ident`]'s `(scope, index)` pair directly.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_theory(theory: &panproto_gat::Theory) -> Result<ObjectId, VcsError> {
    let bytes = rmp_serde::to_vec(theory)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// The names a content representative gives its variables: a telescope
/// entry `t{i}` by its position, a `let` or `case` binder `b{n}` by its
/// nesting level, and a free variable `v{i}` by its order of first
/// occurrence. Every variable of the representative is renamed, and the
/// three prefixes keep the kinds apart, so no renaming captures.
struct ContentNames<'a> {
    telescope: &'a [Arc<str>],
    free: Vec<Arc<str>>,
    bound: Vec<Arc<str>>,
}

impl ContentNames<'_> {
    const fn new(telescope: &[Arc<str>], free: Vec<Arc<str>>) -> ContentNames<'_> {
        ContentNames {
            telescope,
            free,
            bound: Vec::new(),
        }
    }

    /// `term` with its variables renamed, its holes unnamed, and each case
    /// analysis's branches in ascending order of constructor (branches of
    /// one constructor keep their order).
    fn term(&mut self, term: &panproto_gat::Term) -> panproto_gat::Term {
        use panproto_gat::{CaseBranch, Term};
        match term {
            Term::Var(name) => {
                let canonical = if let Some(level) = self.bound.iter().rposition(|b| b == name) {
                    format!("b{level}")
                } else if let Some(i) = self.telescope.iter().rposition(|t| t == name) {
                    format!("t{i}")
                } else if let Some(i) = self.free.iter().position(|f| f == name) {
                    format!("v{i}")
                } else {
                    self.free.push(Arc::clone(name));
                    format!("v{}", self.free.len() - 1)
                };
                Term::Var(Arc::from(canonical))
            }
            Term::App { op, args } => Term::App {
                op: Arc::clone(op),
                args: args.iter().map(|a| self.term(a)).collect(),
            },
            Term::Hole { .. } => Term::Hole { name: None },
            Term::Let { name, bound, body } => {
                let bound = self.term(bound);
                let level = self.bound.len();
                self.bound.push(Arc::clone(name));
                let body = self.term(body);
                self.bound.pop();
                Term::Let {
                    name: Arc::from(format!("b{level}")),
                    bound: Box::new(bound),
                    body: Box::new(body),
                }
            }
            Term::Case {
                scrutinee,
                branches,
            } => {
                let scrutinee = self.term(scrutinee);
                let mut ordered: Vec<&CaseBranch> = branches.iter().collect();
                ordered.sort_by(|x, y| x.constructor.cmp(&y.constructor));
                let branches = ordered
                    .into_iter()
                    .map(|b| {
                        let depth = self.bound.len();
                        self.bound.extend(b.binders.iter().map(Arc::clone));
                        let body = self.term(&b.body);
                        self.bound.truncate(depth);
                        CaseBranch {
                            constructor: Arc::clone(&b.constructor),
                            binders: (depth..depth + b.binders.len())
                                .map(|level| Arc::from(format!("b{level}")))
                                .collect(),
                            body,
                        }
                    })
                    .collect();
                Term::Case {
                    scrutinee: Box::new(scrutinee),
                    branches,
                }
            }
        }
    }

    fn sort(&mut self, sort: &panproto_gat::SortExpr) -> panproto_gat::SortExpr {
        match sort {
            panproto_gat::SortExpr::Name(_) => sort.clone(),
            panproto_gat::SortExpr::App { name, args } => panproto_gat::SortExpr::App {
                name: Arc::clone(name),
                args: args.iter().map(|a| self.term(a)).collect(),
            },
        }
    }
}

/// `items` with repeated elements removed, first occurrences kept.
fn distinct<T: PartialEq>(items: Vec<T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// The content representative of a theory: the theory with every label
/// cleared (its name, equation and directed-equation names, hole names),
/// every variable renamed by [`ContentNames`] (a sort's parameters and an
/// operation's inputs as one telescope, an equation's two sides read
/// together), every closed sort's constructors in ascending order, every
/// undirected equation in the orientation whose renamed sides serialize
/// to the lesser bytes, parent names sorted, and repeated declarations
/// dropped. Two theories have the same content exactly when their
/// representatives are equal up to declaration order.
///
/// # Errors
///
/// Returns an error if serializing an equation's sides fails.
fn content_representative(theory: &panproto_gat::Theory) -> Result<panproto_gat::Theory, VcsError> {
    use panproto_gat::{
        DirectedEquation, Equation, Operation, Sort, SortClosure, SortParam, Theory,
    };
    let sorts = theory
        .sorts
        .iter()
        .map(|sort| {
            let names: Vec<Arc<str>> = sort.params.iter().map(|p| Arc::clone(&p.name)).collect();
            let mut free = Vec::new();
            let mut params = Vec::with_capacity(names.len());
            for (i, param) in sort.params.iter().enumerate() {
                let mut scope = ContentNames::new(&names[..i], free);
                params.push(SortParam {
                    name: Arc::from(format!("t{i}")),
                    sort: scope.sort(&param.sort),
                });
                free = scope.free;
            }
            let closure = match &sort.closure {
                SortClosure::Open => SortClosure::Open,
                SortClosure::Closed(constructors) => {
                    let mut constructors = constructors.clone();
                    constructors.sort();
                    SortClosure::Closed(constructors)
                }
            };
            Sort {
                name: Arc::clone(&sort.name),
                params,
                kind: sort.kind.clone(),
                closure,
            }
        })
        .collect();
    let ops = theory
        .ops
        .iter()
        .map(|op| {
            let names: Vec<Arc<str>> = op.inputs.iter().map(|(n, _, _)| Arc::clone(n)).collect();
            let mut free = Vec::new();
            let mut inputs = Vec::with_capacity(names.len());
            for (i, (_, sort, implicit)) in op.inputs.iter().enumerate() {
                let mut scope = ContentNames::new(&names[..i], free);
                inputs.push((Arc::from(format!("t{i}")), scope.sort(sort), *implicit));
                free = scope.free;
            }
            let output = ContentNames::new(&names, free).sort(&op.output);
            Operation::with_implicit(Arc::clone(&op.name), inputs, output)
        })
        .collect();
    let read = |first: &panproto_gat::Term, second: &panproto_gat::Term| {
        let mut scope = ContentNames::new(&[], Vec::new());
        let first = scope.term(first);
        let second = scope.term(second);
        (first, second)
    };
    let mut eqs = Vec::with_capacity(theory.eqs.len());
    for eq in &theory.eqs {
        let forward = read(&eq.lhs, &eq.rhs);
        let backward = read(&eq.rhs, &eq.lhs);
        let (lhs, rhs) = if rmp_serde::to_vec(&backward)? < rmp_serde::to_vec(&forward)? {
            backward
        } else {
            forward
        };
        eqs.push(Equation::new("", lhs, rhs));
    }
    let directed = theory
        .directed_eqs
        .iter()
        .map(|de| {
            let (lhs, rhs) = read(&de.lhs, &de.rhs);
            DirectedEquation {
                name: Arc::from(""),
                lhs,
                rhs,
                ..de.clone()
            }
        })
        .collect();
    let mut extends = theory.extends.clone();
    extends.sort();
    extends.dedup();
    Ok(Theory::full(
        "",
        extends,
        distinct(sorts),
        distinct(ops),
        distinct(eqs),
        distinct(directed),
        distinct(theory.policies.clone()),
    ))
}

/// Compute the content hash of a GAT theory: the
/// [`theory_digest`](panproto_schema::canonical_theory::theory_digest) of
/// its content representative.
///
/// [`hash_theory`] addresses a theory's bytes, as the object store files
/// it; this hash identifies its content. It is invariant under
///
/// - the order of sorts, operations, equations, directed equations,
///   policies and parent theories, and repetition of any of them;
/// - the names of every bound variable: an equation's variables (numbered
///   by first occurrence, the two sides read together), a sort's
///   parameters and an operation's inputs (numbered by position in their
///   telescope), and `let` and `case` binders (numbered by nesting);
/// - the orientation of an undirected equation;
/// - the order of a case analysis's branches, and of a closed sort's
///   constructors;
/// - the theory's own name, equation and directed-equation names, and
///   hole names, which are labels.
///
/// Everything else is content: sort, operation and constructor names,
/// signatures, kinds, implicit flags, closures, terms, directed equations'
/// orientation, implementations and coercion data, and policies.
/// Implementation expressions are compared as written. Branches of one
/// constructor (a redundant case analysis) keep their written order.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_theory_content(theory: &panproto_gat::Theory) -> Result<ObjectId, VcsError> {
    let representative = content_representative(theory)?;
    Ok(ObjectId(panproto_schema::canonical_theory::theory_digest(
        &representative,
    )))
}

/// Canonical theory morphism where `HashMap` fields become `BTreeMap` for deterministic hashing.
#[derive(Serialize)]
struct CanonicalTheoryMorphism {
    name: String,
    domain: String,
    codomain: String,
    sort_map: BTreeMap<String, String>,
    op_map: BTreeMap<String, String>,
}

/// Compute the content-addressed ID of a theory morphism.
///
/// Uses a canonical form with `BTreeMap` for the sort and operation maps
/// since `TheoryMorphism` uses `HashMap` internally.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_theory_morphism(morphism: &panproto_gat::TheoryMorphism) -> Result<ObjectId, VcsError> {
    let canonical = CanonicalTheoryMorphism {
        name: morphism.name.to_string(),
        domain: morphism.domain.to_string(),
        codomain: morphism.codomain.to_string(),
        sort_map: morphism
            .sort_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        op_map: morphism
            .op_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a CST complement.
///
/// The CST complement is serialized as `MessagePack`, so hashing is
/// straightforward: hash the payload bytes concatenated with the data ID.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_cst_complement(
    cst_comp: &crate::object::CstComplementObject,
) -> Result<ObjectId, VcsError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"cst_complement:");
    hasher.update(&cst_comp.data_id.0);
    hasher.update(&cst_comp.cst_complement);
    Ok(ObjectId(hasher.finalize().into()))
}

/// Compute the content-addressed ID of an edit log.
///
/// Uses a canonical `BTreeMap` form to ensure deterministic hashing.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_edit_log(edit_log: &EditLogObject) -> Result<ObjectId, VcsError> {
    let canonical: BTreeMap<&str, Vec<u8>> = BTreeMap::from([
        ("schema_id", rmp_serde::to_vec(&edit_log.schema_id)?),
        ("data_id", rmp_serde::to_vec(&edit_log.data_id)?),
        ("edits", rmp_serde::to_vec(&edit_log.edits)?),
        ("edit_count", rmp_serde::to_vec(&edit_log.edit_count)?),
        (
            "final_complement",
            rmp_serde::to_vec(&edit_log.final_complement)?,
        ),
    ]);
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a per-file schema leaf.
///
/// Hashes the file path, protocol, and canonical form of the
/// per-file `Schema`. Two files with the same path, protocol, and
/// schema hash to the same [`ObjectId`].
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_file_schema(file: &crate::object::FileSchemaObject) -> Result<ObjectId, VcsError> {
    let schema_id = hash_schema(&file.schema)?;
    let mut sorted_cross = file.cross_file_edges.clone();
    sorted_cross.sort();
    let canonical: BTreeMap<&str, Vec<u8>> = BTreeMap::from([
        ("path", rmp_serde::to_vec(&file.path)?),
        ("protocol", rmp_serde::to_vec(&file.protocol)?),
        ("schema_id", rmp_serde::to_vec(&schema_id)?),
        ("cross_file_edges", rmp_serde::to_vec(&sorted_cross)?),
    ]);
    let bytes = rmp_serde::to_vec(&canonical)?;
    Ok(ObjectId(blake3::hash(&bytes).into()))
}

/// Compute the content-addressed ID of a schema-tree inner node.
///
/// Serializes the sorted list of `(name, entry)` pairs canonically
/// so the resulting [`ObjectId`] depends only on the tree's entry set
/// and not on construction order.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn hash_schema_tree(tree: &crate::object::SchemaTreeObject) -> Result<ObjectId, VcsError> {
    // A `SingleLeaf` has a distinct object shape with no name slot and
    // hashes over its `file_schema_id` alone. A `Directory` hashes
    // over its entries in canonical sorted order so the id is
    // independent of wire order.
    use crate::object::SchemaTreeObject;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"schema_tree:");
    match tree {
        SchemaTreeObject::SingleLeaf { file_schema_id } => {
            hasher.update(b"single:");
            hasher.update(file_schema_id.as_bytes());
        }
        SchemaTreeObject::Directory { .. } => {
            let sorted: Vec<(String, crate::object::SchemaTreeEntry)> = tree
                .sorted_entries()
                .into_iter()
                .map(|(n, e)| (n.to_owned(), e.clone()))
                .collect();
            let bytes = rmp_serde::to_vec(&sorted)?;
            hasher.update(b"dir:");
            hasher.update(&bytes);
        }
    }
    Ok(ObjectId(hasher.finalize().into()))
}

/// Compute the content address of any [`Object`](crate::object::Object).
///
/// This is the single definition of "which ID does this object have":
/// stores use it to file an object on write and to verify it on read,
/// and a client that fetches an object over the network uses it to
/// check that the bytes it received are the ones it asked for.
///
/// # Errors
///
/// Returns an error if the object's canonical serialization fails.
pub fn object_id(object: &crate::object::Object) -> Result<ObjectId, VcsError> {
    use crate::object::Object;
    match object {
        Object::Migration { src, tgt, mapping } => hash_migration(*src, *tgt, mapping),
        Object::Commit(commit) => hash_commit(commit),
        Object::Tag(tag) => hash_tag(tag),
        Object::DataSet(dataset) => hash_dataset(dataset),
        Object::Complement(complement) => hash_complement(complement),
        Object::Protocol(protocol) => hash_protocol(protocol),
        Object::Expr(expr) => hash_expr(expr),
        Object::EditLog(edit_log) => hash_edit_log(edit_log),
        Object::Theory(theory) => hash_theory(theory),
        Object::TheoryMorphism(morphism) => hash_theory_morphism(morphism),
        Object::CstComplement(cst_comp) => hash_cst_complement(cst_comp),
        Object::FileSchema(file) => hash_file_schema(file),
        Object::SchemaTree(tree) => hash_schema_tree(tree),
        Object::FlatSchema(schema) => hash_schema(schema),
        Object::ProtocolEnvironment(environment) => hash_protocol_environment(environment),
    }
}

/// Compute an object's content address from its persisted `MessagePack` bytes.
///
/// Most object kinds use a canonical projection because their payload contains
/// unordered maps or derived indices. The directly serialized kinds instead
/// define their ID as the blake3 hash of the enum payload. Hashing that payload
/// in place is both stricter and more compatible than deserializing and then
/// serializing it again: a newer reader may supply default values for fields an
/// older writer did not have, which changes the second serialization even
/// though the stored bytes are intact.
///
/// Callers must deserialize `bytes` as `object` before calling this function.
/// When the outer enum is not in the canonical one-entry-map representation,
/// the function falls back to [`object_id`].
///
/// # Errors
///
/// Returns an error if a canonical projection cannot be serialized.
pub fn object_id_from_stored_bytes(
    object: &crate::object::Object,
    bytes: &[u8],
) -> Result<ObjectId, VcsError> {
    use crate::object::Object;

    let direct_variant = match object {
        Object::Commit(_) => Some("Commit"),
        Object::Tag(_) => Some("Tag"),
        Object::Protocol(_) => Some("Protocol"),
        Object::Expr(_) => Some("Expr"),
        Object::Theory(_) => Some("Theory"),
        _ => None,
    };
    if let Some(variant) = direct_variant
        && let Some(payload) = messagepack_enum_payload(bytes, variant)
    {
        return Ok(ObjectId(blake3::hash(payload).into()));
    }
    object_id(object)
}

/// Return the payload of an externally tagged enum encoded by `rmp-serde`.
///
/// `Object` variants are encoded as a one-entry map whose key is a fixstr
/// variant name and whose value occupies the remainder of the byte slice. All
/// current and historical variant names fit in a fixstr. A shape outside that
/// contract is left to the ordinary typed canonicalizer.
fn messagepack_enum_payload<'a>(bytes: &'a [u8], expected_variant: &str) -> Option<&'a [u8]> {
    const FIXMAP_ONE: u8 = 0x81;
    const FIXSTR_MASK: u8 = 0xe0;
    const FIXSTR_TAG: u8 = 0xa0;
    const FIXSTR_LEN_MASK: u8 = 0x1f;

    let (&map_marker, after_map) = bytes.split_first()?;
    if map_marker != FIXMAP_ONE {
        return None;
    }
    let (&string_marker, after_marker) = after_map.split_first()?;
    if string_marker & FIXSTR_MASK != FIXSTR_TAG {
        return None;
    }
    let name_len = usize::from(string_marker & FIXSTR_LEN_MASK);
    let (variant, payload) = after_marker.split_at_checked(name_len)?;
    (variant == expected_variant.as_bytes()).then_some(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use panproto_expr::Value;
    use panproto_schema::{
        Cardinality, KeyEquality, NullMatch, NumericPrimitive, OffsetUnit, OnUnresolved,
        PathSyntax, RefGuard, RefSource, RefTextSource, ResolveMode, ScopeVia, SpanEnd,
        SqlCollation, SqlPad, TargetSet, UriBase, UriJoin, VariableBinding, Vertex,
    };
    use smallvec::SmallVec;
    use std::collections::HashMap;

    fn make_schema(vertices: &[(&str, &str)], edges: &[Edge]) -> Schema {
        let mut vert_map = HashMap::new();
        let mut edge_map = HashMap::new();
        let mut outgoing: HashMap<Name, SmallVec<Edge, 4>> = HashMap::new();
        let mut incoming: HashMap<Name, SmallVec<Edge, 4>> = HashMap::new();
        let mut between: HashMap<(Name, Name), SmallVec<Edge, 2>> = HashMap::new();

        for (id, kind) in vertices {
            vert_map.insert(
                Name::from(*id),
                Vertex {
                    id: Name::from(*id),
                    kind: Name::from(*kind),
                    nsid: None,
                },
            );
        }
        for edge in edges {
            edge_map.insert(edge.clone(), edge.kind.clone());
            outgoing
                .entry(edge.src.clone())
                .or_default()
                .push(edge.clone());
            incoming
                .entry(edge.tgt.clone())
                .or_default()
                .push(edge.clone());
            between
                .entry((edge.src.clone(), edge.tgt.clone()))
                .or_default()
                .push(edge.clone());
        }

        Schema {
            protocol: "test".into(),
            vertices: vert_map,
            edges: edge_map,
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
        }
    }

    fn keyed_fixture() -> Schema {
        let column = Edge {
            src: "film".into(),
            tgt: "film.id".into(),
            kind: "column".into(),
            name: Some("id".into()),
        };
        make_schema(&[("film", "table"), ("film.id", "integer")], &[column])
    }

    fn film_key(role: panproto_schema::KeyRole) -> panproto_schema::Key {
        panproto_schema::Key {
            id: "pk".into(),
            parts: vec![panproto_schema::KeyPart::Path(vec![Edge {
                src: "film".into(),
                tgt: "film.id".into(),
                kind: "column".into(),
                name: Some("id".into()),
            }])],
            role,
            scope: panproto_schema::KeyScope::Document,
            equality: vec![],
        }
    }

    fn film_id_edge() -> Edge {
        Edge {
            src: "film".into(),
            tgt: "film.id".into(),
            kind: "column".into(),
            name: Some("id".into()),
        }
    }

    fn reference(id: &str, source: RefSource) -> Reference {
        Reference {
            id: id.into(),
            holder: "film".into(),
            source,
            target_vertex: "film".into(),
            target_key: Some("pk".into()),
            edge: None,
            cardinality: Cardinality::One,
            nullable: false,
            on_unresolved: OnUnresolved::Error,
            mode: ResolveMode::AddEdge,
            guard: None,
            null_match: NullMatch::Simple,
            null_vertex: None,
            scope_via: None,
        }
    }

    fn standoff(text: RefTextSource) -> RefSource {
        RefSource::Standoff {
            text,
            start: vec![film_id_edge()],
            end: vec![film_id_edge()],
            unit: OffsetUnit::Utf8Char,
            end_inclusive: false,
            end_form: SpanEnd::Offset,
            origin: 0,
            fragments: None,
        }
    }

    fn path(base: UriBase) -> RefSource {
        RefSource::Path {
            field: vec![film_id_edge()],
            syntax: PathSyntax::Uri { base },
        }
    }

    fn with_key_equality(equality: KeyEquality) -> Schema {
        let mut schema = keyed_fixture();
        let mut key = film_key(panproto_schema::KeyRole::Primary);
        key.equality = vec![equality];
        schema.declarations.keys.insert("film".into(), vec![key]);
        schema
    }

    fn with_reference(source: RefSource) -> Schema {
        let mut schema = keyed_fixture();
        schema.declarations.keys.insert(
            "film".into(),
            vec![film_key(panproto_schema::KeyRole::Primary)],
        );
        schema
            .declarations
            .references
            .insert("ref".into(), reference("ref", source));
        schema
    }

    /// The object id `hash_schema` gave `keyed_fixture` in 0.74, whose
    /// `CanonicalSchema` had no declarations field. A schema that declares
    /// nothing keeps it.
    const RELEASED_FIXTURE_ID: &str =
        "cec3ecb6cef68118fc1dc4894ee330c8a47c26aac13b1485ae906099b4bdb71d";

    #[test]
    fn a_schema_without_decls_keeps_its_released_id() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            hash_schema(&keyed_fixture())?.to_string(),
            RELEASED_FIXTURE_ID
        );
        Ok(())
    }

    #[test]
    fn schemas_differing_only_in_one_key_decl_hash_apart() -> Result<(), Box<dyn std::error::Error>>
    {
        let bare = keyed_fixture();
        let mut primary = keyed_fixture();
        primary.declarations.keys.insert(
            "film".into(),
            vec![film_key(panproto_schema::KeyRole::Primary)],
        );
        let mut unique = keyed_fixture();
        unique.declarations.keys.insert(
            "film".into(),
            vec![film_key(panproto_schema::KeyRole::Unique)],
        );

        let ids = [
            hash_schema(&bare)?,
            hash_schema(&primary)?,
            hash_schema(&unique)?,
        ];
        assert_ne!(ids[0], ids[1], "a declared key changes the id");
        assert_ne!(ids[1], ids[2], "the key's role is part of the id");
        assert_ne!(ids[0], ids[2]);
        Ok(())
    }

    #[test]
    fn legacy_default_declarations_keep_their_pre_extension_bytes_and_id()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut schema = keyed_fixture();
        schema.declarations.keys.insert(
            "film".into(),
            vec![film_key(panproto_schema::KeyRole::Primary)],
        );
        schema
            .declarations
            .references
            .insert("path".into(), reference("path", path(UriBase::Absolute)));
        schema.declarations.references.insert(
            "standoff".into(),
            reference("standoff", standoff(RefTextSource::Local(vec![]))),
        );
        schema.declarations.references.insert(
            "variable".into(),
            reference(
                "variable",
                RefSource::Variable {
                    field: vec![film_id_edge()],
                    binder_key: "pk".into(),
                    binding: VariableBinding::FirstDefines,
                },
            ),
        );

        let declarations = canonical_declarations(&schema).ok_or("missing declarations")?;
        let CanonicalDeclarations::Legacy((keys, references)) = declarations else {
            return Err("legacy declarations used the extended carrier".into());
        };
        assert_eq!(
            rmp_serde::to_vec(&CanonicalDeclarations::Legacy((
                keys.clone(),
                references.clone(),
            )))?,
            rmp_serde::to_vec(&(keys, references))?,
            "the legacy branch must add no variant tag or tuple element"
        );
        assert_eq!(
            hash_schema(&schema)?.to_string(),
            "b5068a3174485e6b2989a8a554fdf1c238216a138b5f7310bb3ff4445eb38f66"
        );
        Ok(())
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn every_new_declaration_form_changes_the_object_id() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut cases = vec![
            (
                "explicit-representation",
                with_key_equality(KeyEquality::Representation),
            ),
            (
                "numeric-value",
                with_key_equality(KeyEquality::NumericValue),
            ),
            (
                "numeric-within-decimal",
                with_key_equality(KeyEquality::NumericValueWithinKind(
                    NumericPrimitive::Decimal,
                )),
            ),
            (
                "numeric-within-float",
                with_key_equality(KeyEquality::NumericValueWithinKind(
                    NumericPrimitive::Float(64),
                )),
            ),
            (
                "numeric-within-any",
                with_key_equality(KeyEquality::NumericValueWithinKind(NumericPrimitive::Any)),
            ),
            (
                "sql-binary",
                with_key_equality(KeyEquality::Sql {
                    collation: SqlCollation::Binary,
                    pad: SqlPad::NoPad,
                }),
            ),
            (
                "sql-ascii-fold",
                with_key_equality(KeyEquality::Sql {
                    collation: SqlCollation::AsciiCaseInsensitive,
                    pad: SqlPad::NoPad,
                }),
            ),
            (
                "sql-named",
                with_key_equality(KeyEquality::Sql {
                    collation: SqlCollation::Named("locale".into()),
                    pad: SqlPad::NoPad,
                }),
            ),
            (
                "sql-pad-space",
                with_key_equality(KeyEquality::Sql {
                    collation: SqlCollation::Binary,
                    pad: SqlPad::PadSpace,
                }),
            ),
            ("xml-noncdata", with_key_equality(KeyEquality::XmlNonCdata)),
            (
                "uri-field",
                with_reference(path(UriBase::Field(vec![film_id_edge()]))),
            ),
            (
                "uri-positional",
                with_reference(path(UriBase::Positional {
                    base: Some("base".into()),
                    prefix: Some("prefix".into()),
                })),
            ),
            (
                "uri-ancestor-rfc3986",
                with_reference(path(UriBase::Ancestor {
                    ancestor: "document".into(),
                    field: vec![film_id_edge()],
                    join: UriJoin::Rfc3986,
                })),
            ),
            (
                "uri-ancestor-fhir",
                with_reference(path(UriBase::Ancestor {
                    ancestor: "document".into(),
                    field: vec![film_id_edge()],
                    join: UriJoin::FhirServiceBase,
                })),
            ),
            (
                "uri-inherited",
                with_reference(path(UriBase::Inherited {
                    field: vec![film_id_edge()],
                })),
            ),
            (
                "variable-nearest",
                with_reference(RefSource::Variable {
                    field: vec![film_id_edge()],
                    binder_key: "pk".into(),
                    binding: VariableBinding::NearestPreceding,
                }),
            ),
            (
                "standoff-external",
                with_reference(standoff(RefTextSource::External(vec![film_id_edge()]))),
            ),
            (
                "standoff-referenced",
                with_reference(standoff(RefTextSource::Referenced {
                    reference: "text-ref".into(),
                    text: vec![film_id_edge()],
                    external: None,
                })),
            ),
            (
                "standoff-referenced-external",
                with_reference(standoff(RefTextSource::Referenced {
                    reference: "text-ref".into(),
                    text: vec![film_id_edge()],
                    external: Some(vec![film_id_edge()]),
                })),
            ),
            (
                "standoff-span",
                with_reference(standoff(RefTextSource::Span {
                    reference: "outer".into(),
                })),
            ),
            (
                "standoff-external-uri",
                with_reference(standoff(RefTextSource::ExternalUri {
                    field: vec![film_id_edge()],
                    base: UriBase::Field(vec![film_id_edge()]),
                })),
            ),
        ];

        let mut end_form_schema = with_reference(standoff(RefTextSource::Local(vec![])));
        let RefSource::Standoff { end_form, .. } = &mut end_form_schema
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing standoff reference")?
            .source
        else {
            return Err("expected a standoff reference".into());
        };
        *end_form = SpanEnd::Length;
        cases.push(("standoff-length", end_form_schema));

        let mut origin = with_reference(standoff(RefTextSource::Local(vec![])));
        let RefSource::Standoff { origin: value, .. } = &mut origin
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing standoff reference")?
            .source
        else {
            return Err("expected a standoff reference".into());
        };
        *value = 1;
        cases.push(("standoff-origin", origin));

        let mut fragments = with_reference(standoff(RefTextSource::Local(vec![])));
        let RefSource::Standoff {
            fragments: value, ..
        } = &mut fragments
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing standoff reference")?
            .source
        else {
            return Err("expected a standoff reference".into());
        };
        *value = Some(film_id_edge());
        cases.push(("standoff-fragments", fragments));

        let mut guard = with_reference(RefSource::KeyValue { parts: vec![] });
        guard
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing guarded reference")?
            .guard = Some(RefGuard {
            field: vec![film_id_edge()],
            equals: Value::Float(f64::from_bits(0x7ff8_0000_0000_0001)),
        });
        cases.push(("reference-guard", guard));

        let mut null_match = with_reference(RefSource::KeyValue { parts: vec![] });
        null_match
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing null-matched reference")?
            .null_match = NullMatch::Full;
        cases.push(("reference-null-match", null_match));

        let mut null_vertex = with_reference(RefSource::KeyValue { parts: vec![] });
        null_vertex
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing null-vertex reference")?
            .null_vertex = Some("null".into());
        cases.push(("reference-null-vertex", null_vertex));

        let mut scope_via = with_reference(RefSource::KeyValue { parts: vec![] });
        scope_via
            .declarations
            .references
            .get_mut("ref")
            .ok_or("missing scoped reference")?
            .scope_via = Some(ScopeVia {
            ancestor: "document".into(),
            hops: vec!["parent".into()],
        });
        cases.push(("reference-scope-via", scope_via));

        let mut target_set = keyed_fixture();
        target_set.declarations.target_sets.insert(
            "polymorphic".into(),
            TargetSet {
                members: vec![("film".into(), "pk".into())],
                scope: panproto_schema::KeyScope::Document,
            },
        );
        cases.push(("target-set", target_set));

        let mut position_key = keyed_fixture();
        let ordered = film_id_edge();
        position_key.orderings.insert(ordered.clone(), 0);
        position_key.declarations.keys.insert(
            "film.id".into(),
            vec![panproto_schema::Key {
                id: "position".into(),
                parts: vec![panproto_schema::KeyPart::Position { within: ordered }],
                role: panproto_schema::KeyRole::Unique,
                scope: panproto_schema::KeyScope::Document,
                equality: vec![],
            }],
        );
        cases.push(("position-key-part", position_key));

        let mut default_key = keyed_fixture();
        default_key.declarations.keys.insert(
            "film".into(),
            vec![film_key(panproto_schema::KeyRole::Primary)],
        );
        let baselines = [
            ("no-declaration", keyed_fixture()),
            ("default-key", default_key),
            ("absolute-uri", with_reference(path(UriBase::Absolute))),
            (
                "first-defines-variable",
                with_reference(RefSource::Variable {
                    field: vec![film_id_edge()],
                    binder_key: "pk".into(),
                    binding: VariableBinding::FirstDefines,
                }),
            ),
            (
                "default-standoff",
                with_reference(standoff(RefTextSource::Local(vec![]))),
            ),
            (
                "default-reference",
                with_reference(RefSource::KeyValue { parts: vec![] }),
            ),
        ];
        let mut seen = BTreeMap::new();
        for (label, schema) in baselines {
            let id = hash_schema(&schema)?;
            assert!(
                seen.insert(id, label).is_none(),
                "{label} collided with another legacy-default form"
            );
        }
        for (label, schema) in cases {
            let id = hash_schema(&schema)?;
            assert!(
                seen.insert(id, label).is_none(),
                "{label} collided with another declaration form"
            );
        }
        Ok(())
    }

    #[test]
    fn path_and_position_key_parts_have_distinct_object_ids()
    -> Result<(), Box<dyn std::error::Error>> {
        let ordered = film_id_edge();
        let mut path = keyed_fixture();
        path.orderings.insert(ordered.clone(), 0);
        path.declarations.keys.insert(
            "film.id".into(),
            vec![panproto_schema::Key {
                id: "position".into(),
                parts: vec![panproto_schema::KeyPart::Path(Vec::new())],
                role: panproto_schema::KeyRole::Unique,
                scope: panproto_schema::KeyScope::Document,
                equality: vec![],
            }],
        );
        let mut position = path.clone();
        position
            .declarations
            .keys
            .get_mut("film.id")
            .ok_or("missing controlled key declaration")?[0]
            .parts = vec![panproto_schema::KeyPart::Position { within: ordered }];

        assert_ne!(hash_schema(&path)?, hash_schema(&position)?);
        Ok(())
    }

    #[test]
    fn hash_stability_same_schema() -> Result<(), Box<dyn std::error::Error>> {
        let s = make_schema(&[("a", "object"), ("b", "string")], &[]);
        let h1 = hash_schema(&s)?;
        let h2 = hash_schema(&s)?;
        assert_eq!(h1, h2);
        Ok(())
    }

    #[test]
    fn hash_differs_for_different_schemas() -> Result<(), Box<dyn std::error::Error>> {
        let s1 = make_schema(&[("a", "object")], &[]);
        let s2 = make_schema(&[("a", "object"), ("b", "string")], &[]);
        let h1 = hash_schema(&s1)?;
        let h2 = hash_schema(&s2)?;
        assert_ne!(h1, h2);
        Ok(())
    }

    #[test]
    fn nominal_annotation_contributes_to_schema_hash() -> Result<(), Box<dyn std::error::Error>> {
        let absent = make_schema(&[("a", "object")], &[]);
        let mut structural = absent.clone();
        structural.nominal.insert(Name::from("a"), false);
        let mut nominal = absent.clone();
        nominal.nominal.insert(Name::from("a"), true);

        assert_ne!(hash_schema(&absent)?, hash_schema(&structural)?);
        assert_ne!(hash_schema(&structural)?, hash_schema(&nominal)?);
        Ok(())
    }

    #[test]
    fn hash_ignores_precomputed_indices() -> Result<(), Box<dyn std::error::Error>> {
        let edge = Edge {
            src: "a".into(),
            tgt: "b".into(),
            kind: "prop".into(),
            name: None,
        };
        let s1 = make_schema(&[("a", "object"), ("b", "string")], &[edge]);

        // Create the same schema but with empty precomputed indices.
        let mut s2 = s1.clone();
        s2.outgoing.clear();
        s2.incoming.clear();
        s2.between.clear();

        let h1 = hash_schema(&s1)?;
        let h2 = hash_schema(&s2)?;
        assert_eq!(h1, h2, "hash should not depend on precomputed indices");
        Ok(())
    }

    #[test]
    fn object_id_display_and_parse() -> Result<(), Box<dyn std::error::Error>> {
        let id = ObjectId::ZERO;
        let hex = id.to_string();
        assert_eq!(hex.len(), 64);
        assert!(hex.chars().all(|c| c == '0'));

        let parsed: ObjectId = hex.parse()?;
        assert_eq!(parsed, id);
        Ok(())
    }

    #[test]
    fn object_id_short() {
        let id = ObjectId::from_bytes([0xab; 32]);
        assert_eq!(id.short(), "abababa");
    }

    #[test]
    fn hash_commit_deterministic() -> Result<(), Box<dyn std::error::Error>> {
        let commit = CommitObject::builder(ObjectId::ZERO, "test", "test-author", "initial commit")
            .timestamp(1_234_567_890)
            .build();
        let h1 = hash_commit(&commit)?;
        let h2 = hash_commit(&commit)?;
        assert_eq!(h1, h2);
        Ok(())
    }

    #[test]
    fn stored_commit_id_uses_the_original_payload_shape() -> Result<(), Box<dyn std::error::Error>>
    {
        #[derive(Serialize)]
        struct CommitBeforeUnverified<'a> {
            schema_id: ObjectId,
            parents: &'a [ObjectId],
            migration_id: Option<ObjectId>,
            protocol: &'a str,
            author: &'a str,
            timestamp: u64,
            message: &'a str,
            renames: &'a [panproto_gat::SiteRename],
            environment_id: Option<ObjectId>,
            data_ids: &'a [ObjectId],
            complement_ids: &'a [ObjectId],
            edit_log_ids: &'a [ObjectId],
            theory_ids: &'a BTreeMap<String, ObjectId>,
            cst_complement_ids: &'a [ObjectId],
        }

        #[derive(Serialize)]
        enum ObjectBeforeUnverified<'a> {
            Commit(CommitBeforeUnverified<'a>),
        }

        let legacy = CommitBeforeUnverified {
            schema_id: ObjectId::ZERO,
            parents: &[],
            migration_id: None,
            protocol: "qvr",
            author: "test-author",
            timestamp: 1_234_567_890,
            message: "historical commit",
            renames: &[],
            environment_id: None,
            data_ids: &[],
            complement_ids: &[],
            edit_log_ids: &[],
            theory_ids: &BTreeMap::new(),
            cst_complement_ids: &[],
        };
        let legacy_payload = rmp_serde::to_vec(&legacy)?;
        let expected = ObjectId(blake3::hash(&legacy_payload).into());
        let bytes = rmp_serde::to_vec(&ObjectBeforeUnverified::Commit(legacy))?;
        let decoded: crate::object::Object = rmp_serde::from_slice(&bytes)?;

        assert_ne!(
            object_id(&decoded)?,
            expected,
            "reserializing adds the defaulted unverified field"
        );
        assert_eq!(
            object_id_from_stored_bytes(&decoded, &bytes)?,
            expected,
            "stored payload bytes must retain their historical address"
        );
        Ok(())
    }

    #[test]
    fn stored_commit_id_covers_every_persisted_byte() -> Result<(), Box<dyn std::error::Error>> {
        let commit = CommitObject::builder(ObjectId::ZERO, "test", "author", "message")
            .timestamp(1_234_567_890)
            .build();
        let object = crate::object::Object::Commit(commit);
        let mut bytes = rmp_serde::to_vec(&object)?;
        let expected = object_id_from_stored_bytes(&object, &bytes)?;
        assert_eq!(expected, object_id(&object)?);

        let message = b"message";
        let offset = bytes
            .windows(message.len())
            .position(|window| window == message)
            .ok_or("test message is absent from serialized commit")?;
        bytes[offset] = b'M';
        let decoded: crate::object::Object = rmp_serde::from_slice(&bytes)?;
        assert_ne!(
            object_id_from_stored_bytes(&decoded, &bytes)?,
            expected,
            "changing one persisted byte must change the verified ID"
        );
        Ok(())
    }

    #[test]
    fn hash_theory_stability() -> Result<(), Box<dyn std::error::Error>> {
        let theory = panproto_gat::Theory::new(
            "ThTest",
            vec![panproto_gat::Sort::simple("Vertex")],
            vec![],
            vec![],
        );
        let h1 = hash_theory(&theory)?;
        let h2 = hash_theory(&theory)?;
        assert_eq!(h1, h2, "same theory should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_theory_morphism_stability() -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::Arc;
        let morph = panproto_gat::TheoryMorphism::new(
            "test",
            "A",
            "B",
            HashMap::from([(Arc::from("S"), Arc::from("T"))]),
            HashMap::<Arc<str>, Arc<str>>::new(),
        );
        let h1 = hash_theory_morphism(&morph)?;
        let h2 = hash_theory_morphism(&morph)?;
        assert_eq!(h1, h2, "same morphism should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_migration_includes_endpoints() -> Result<(), Box<dyn std::error::Error>> {
        let mig = Migration::empty();
        let src1 = ObjectId::from_bytes([1; 32]);
        let src2 = ObjectId::from_bytes([2; 32]);
        let tgt = ObjectId::from_bytes([3; 32]);

        let h1 = hash_migration(src1, tgt, &mig)?;
        let h2 = hash_migration(src2, tgt, &mig)?;
        assert_ne!(
            h1, h2,
            "different source schemas should produce different migration IDs"
        );
        Ok(())
    }

    #[test]
    fn hash_dataset_stability() -> Result<(), Box<dyn std::error::Error>> {
        let ds = crate::object::DataSetObject {
            schema_id: ObjectId::from_bytes([1; 32]),
            data: vec![10, 20, 30],
            record_count: 3,
            key: None,
            protocol_id: None,
        };
        let h1 = hash_dataset(&ds)?;
        let h2 = hash_dataset(&ds)?;
        assert_eq!(h1, h2, "same dataset should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_complement_stability() -> Result<(), Box<dyn std::error::Error>> {
        let comp = crate::object::ComplementObject {
            migration_id: ObjectId::from_bytes([1; 32]),
            data_id: ObjectId::from_bytes([2; 32]),
            complement: vec![42],
        };
        let h1 = hash_complement(&comp)?;
        let h2 = hash_complement(&comp)?;
        assert_eq!(h1, h2, "same complement should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_protocol_stability() -> Result<(), Box<dyn std::error::Error>> {
        let proto = panproto_schema::Protocol {
            name: "test-proto".into(),
            ..Default::default()
        };
        let h1 = hash_protocol(&proto)?;
        let h2 = hash_protocol(&proto)?;
        assert_eq!(h1, h2, "same protocol should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_expr_stability() -> Result<(), Box<dyn std::error::Error>> {
        let expr = panproto_expr::Expr::Lit(panproto_expr::Literal::Int(42));
        let h1 = hash_expr(&expr)?;
        let h2 = hash_expr(&expr)?;
        assert_eq!(h1, h2, "same expression should produce the same hash");
        Ok(())
    }

    #[test]
    fn hash_expr_differs_for_different_values() -> Result<(), Box<dyn std::error::Error>> {
        let e1 = panproto_expr::Expr::Lit(panproto_expr::Literal::Int(1));
        let e2 = panproto_expr::Expr::Lit(panproto_expr::Literal::Int(2));
        let h1 = hash_expr(&e1)?;
        let h2 = hash_expr(&e2)?;
        assert_ne!(
            h1, h2,
            "different expressions should produce different hashes"
        );
        Ok(())
    }

    #[test]
    fn schema_tree_directory_hash_ignores_wire_order() -> Result<(), Box<dyn std::error::Error>> {
        use crate::object::{SchemaTreeEntry, SchemaTreeObject};

        let a = ObjectId::from_bytes([1; 32]);
        let b = ObjectId::from_bytes([2; 32]);
        let c = ObjectId::from_bytes([3; 32]);

        let forward = SchemaTreeObject::Directory {
            entries: vec![
                ("a".to_owned(), SchemaTreeEntry::File(a)),
                ("b".to_owned(), SchemaTreeEntry::Tree(b)),
                ("c".to_owned(), SchemaTreeEntry::File(c)),
            ],
        };
        let shuffled = SchemaTreeObject::Directory {
            entries: vec![
                ("c".to_owned(), SchemaTreeEntry::File(c)),
                ("a".to_owned(), SchemaTreeEntry::File(a)),
                ("b".to_owned(), SchemaTreeEntry::Tree(b)),
            ],
        };
        assert_eq!(hash_schema_tree(&forward)?, hash_schema_tree(&shuffled)?);
        Ok(())
    }

    #[test]
    fn flat_schema_hash_stable_across_serde_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        // Serialize a Schema, deserialize it, and confirm the
        // content-addressed hash is identical to the original. This
        // guards against canonicalization drift introduced by the
        // serde round trip.
        let s = make_schema(&[("alpha", "record"), ("beta", "string")], &[]);
        let h1 = hash_schema(&s)?;
        let bytes = rmp_serde::to_vec(&s)?;
        let s2: Schema = rmp_serde::from_slice(&bytes)?;
        let h2 = hash_schema(&s2)?;
        assert_eq!(h1, h2);
        Ok(())
    }
}
