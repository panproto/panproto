//! Graph-lens restoration and its put-domain checks.

use std::collections::{BTreeMap, BTreeSet};

use super::domain::{
    PutDomainError, ViewRef, key_part_present, key_uniqueness_violations, moved_residue,
    part_column, required_value_violations, structural_required_cell_violations, uniqueness_role,
};
use super::tree::TreeOperationalError;
use crate::fan::{candidates, violations_at};
use crate::migration::Migration;
use crate::model::{GEdge, Graph, Name, Node, SEdge};
use crate::pages::representation::canonical::{ComplementShape, IdentityEnvelope};
use crate::restrict::{
    Complement, EdgeFate, PairResolution, Plan, PlanError, PutFieldRefusal, SynthKey, ValueLayer,
    is_fan_kind, is_fan_node, map_back, reverse_anchor,
};
use crate::schema::{KeyRole, Schema};
use crate::value::{Presence, Value};

const SCHEMA_CONTEXT: &str = "panproto 2026-09 schema identity v2";
const LENS_CONTEXT: &str = "panproto 2026-09 compiled lens identity v1";
/// The label of a node's own value in a put-domain report.
const OWN_VALUE: &str = "__value__";
const GRAPH_COMPLEMENT_FORMAT_VERSION: u16 = 1;

/// The exact durable identity of a graph or tree complement made by a lens.
///
/// Boundary digests cover every canonical schema field. The lens digest
/// covers both boundaries followed by every field of the finite reference
/// migration, under the same contexts as production.
#[must_use]
pub fn graph_lens_identity(
    source: &Schema,
    target: &Schema,
    migration: &Migration,
    shape: ComplementShape,
) -> IdentityEnvelope {
    let source_schema =
        crate::blake3_ref::derive_key(SCHEMA_CONTEXT, &crate::schema::canonical_bytes(source));
    let target_schema =
        crate::blake3_ref::derive_key(SCHEMA_CONTEXT, &crate::schema::canonical_bytes(target));
    let mut lens = crate::blake3_ref::Hasher::new_derive_key(LENS_CONTEXT);
    lens.update(&source_schema);
    lens.update(&target_schema);
    lens.update(&crate::restrict::canonical_migration_bytes(migration));
    IdentityEnvelope {
        source_schema,
        target_schema,
        lens: lens.finalize(),
        shape,
        format_version: GRAPH_COMPLEMENT_FORMAT_VERSION,
    }
}

/// The identity state accepted by a checked graph or tree put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityStatus {
    /// The complement carries the exact expected identity.
    Verified,
    /// The complement is empty and carries no identity.
    Unbound,
}

/// Why a complement cannot be used by this lens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdentityError {
    /// A stamped complement names another boundary, lens, shape, or format.
    Mismatch {
        /// Identity expected by the receiving lens and shape.
        expected: Box<IdentityEnvelope>,
        /// Identity carried by the complement.
        found: Box<IdentityEnvelope>,
    },
    /// A complement records residue but has no identity.
    UnboundComplement,
}

/// A graph- or tree-lens refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LensError {
    /// Complement identity is checked before the put domain.
    Identity(IdentityError),
    /// The first graph put-domain violation in report order.
    PutDomain(PutDomainError),
    /// Every graph put-domain violation in report order.
    PutDomainReport(Vec<PutDomainError>),
    /// Tree carrier construction or readback failed operationally.
    TreeOperational(TreeOperationalError),
}

impl LensError {
    /// Whether this error report contains a put-domain violation.
    #[must_use]
    pub fn contains(&self, error: &PutDomainError) -> bool {
        match self {
            Self::PutDomain(found) => found == error,
            Self::PutDomainReport(found) => found.contains(error),
            Self::Identity(_) | Self::TreeOperational(_) => false,
        }
    }
}

/// The lens: two schemas, a migration, its compiled plan and its value
/// layer.
pub struct GraphLens<'a> {
    /// Source schema.
    pub(super) src: &'a Schema,
    /// Target schema.
    pub(super) tgt: &'a Schema,
    /// Migration.
    pub(super) m: &'a Migration,
    /// Compiled plan.
    pub(super) plan: &'a Plan,
    /// Source protocol meanings for declared constraint sorts.
    constraint_semantics: BTreeMap<Name, crate::validation::Semantics>,
    /// Value layer.
    pub(super) vl: &'a dyn ValueLayer,
    /// Boundary- and migration-bound graph identity.
    identity: IdentityEnvelope,
}

impl<'a> GraphLens<'a> {
    /// Build a graph lens only when `plan` was compiled for these exact
    /// source and target schemas and migration.
    ///
    /// The caller must satisfy the [`ValueLayer`] metadata contract: `m`
    /// lists every possible output of `vl`, including inactive branches and
    /// transient fields. Construction checks plan binding, not the behavior
    /// of this opaque layer.
    ///
    /// # Errors
    ///
    /// [`PlanError::SourceSchemaMismatch`] or
    /// [`PlanError::TargetSchemaMismatch`] when a plan is reused across a
    /// different schema endpoint, or [`PlanError::MigrationMismatch`] when
    /// it is reused with a different migration.
    pub fn new(
        src: &'a Schema,
        tgt: &'a Schema,
        m: &'a Migration,
        plan: &'a Plan,
        constraint_semantics: &BTreeMap<Name, crate::validation::Semantics>,
        vl: &'a dyn ValueLayer,
    ) -> Result<Self, PlanError> {
        plan.validate_for(src, tgt, m)?;
        Ok(Self {
            src,
            tgt,
            m,
            plan,
            constraint_semantics: constraint_semantics.clone(),
            vl,
            identity: graph_lens_identity(src, tgt, m, ComplementShape::Graph),
        })
    }

    /// Exact graph-complement identity of this lens.
    #[must_use]
    pub const fn identity(&self) -> &IdentityEnvelope {
        &self.identity
    }

    /// Run graph get and stamp its complement with this lens's exact
    /// boundary and migration identity.
    ///
    /// # Errors
    ///
    /// The first restrict refusal.
    pub fn get(
        &self,
        source: &Graph,
    ) -> Result<(Graph, Complement), crate::restrict::RestrictError> {
        let (view, mut complement) =
            crate::restrict::get_with_plan(self.src, self.tgt, self.m, self.plan, self.vl, source)?;
        complement.identity = Some(self.identity);
        Ok((view, complement))
    }

    pub(super) fn identity_for_shape(&self, shape: ComplementShape) -> IdentityEnvelope {
        if shape == ComplementShape::Graph {
            self.identity
        } else {
            graph_lens_identity(self.src, self.tgt, self.m, shape)
        }
    }

    /// Source-protocol meanings needed by the independent tree domain
    /// checker. The checker shares these immutable declarations, not the
    /// graph restoration engine.
    pub(super) const fn constraint_semantics(
        &self,
    ) -> &BTreeMap<Name, crate::validation::Semantics> {
        &self.constraint_semantics
    }
}

/// A view node or edge reusing the id of a dropped source node or edge.
fn id_collisions(view: &Graph, c: &Complement) -> Vec<PutDomainError> {
    let nodes = view
        .nodes
        .keys()
        .filter(|i| c.dropped_nodes.contains_key(i))
        .map(|id| ViewRef::Node(*id));
    let edges = view
        .edges
        .keys()
        .filter(|i| c.dropped_edges.contains_key(i))
        .map(|id| ViewRef::Edge(*id));
    nodes
        .chain(edges)
        .map(|elem| PutDomainError::IdCollision { elem })
        .collect()
}

/// The clause (5) refusal of a view whose restored source get refuses:
/// `SurvivalPredicateRefused` at the element the refusal names (an edge at
/// the edge stage, a node otherwise, node 0 when it names none), carrying a
/// predicate's typed refusal as it is and any other refusal as
/// `EvaluationFailed` with that refusal's message. A malformed fan is
/// clause (8)'s, which reports it on its own, so it gives nothing here.
/// An incoherent edge image, a plan refusal, a pruned root and a
/// multiple-arc refusal do not arise on a restored source: every restored
/// edge carries a source schema label, the plan is the lens's own, and
/// graph get has no root and holds parallel arcs. They are carried with
/// the reference's own description.
pub(super) fn next_get_refusal(refusal: crate::restrict::RestrictError) -> Option<PutDomainError> {
    use crate::restrict::{EngineError, PredicateRefusal, RestrictError};
    let evaluation = |message: String| PredicateRefusal::EvaluationFailed { message };
    let (elem, refusal) = match refusal {
        RestrictError::MalformedFan { .. } => return None,
        RestrictError::At { key, error } => {
            let elem = if key.stage == 1 {
                ViewRef::Edge(key.id)
            } else {
                ViewRef::Node(key.id)
            };
            let refusal = match error {
                EngineError::Predicate(refusal) => refusal,
                EngineError::NoEdgeFound { src, tgt } => evaluation(format!(
                    "no edge found between {src} and {tgt} in target schema"
                )),
                EngineError::AmbiguousEdge { src, tgt, count } => evaluation(format!(
                    "ambiguous edge between {src} and {tgt}: {count} candidates"
                )),
                EngineError::Layer(layer) => evaluation(layer.detail),
                EngineError::IdsExhausted { nodes } => evaluation(format!(
                    "no {} id is free for a synthesized element",
                    if nodes { "node" } else { "edge" }
                )),
                EngineError::ExpansionTooLong { src, tgt, hops } => evaluation(format!(
                    "the expansion from `{src}` to `{tgt}` has {hops} hops, more than the 65536 a synthesized key can number"
                )),
                EngineError::FanReconstructionFailed { hyper_edge, label } => evaluation(format!(
                    "fan reconstruction failed for hyper-edge {hyper_edge}: two children are relabelled `{label}`"
                )),
                incoherent @ EngineError::IncoherentEdgeImage { .. } => {
                    evaluation(format!("{incoherent:?}"))
                }
            };
            (elem, refusal)
        }
        other => (ViewRef::Node(0), evaluation(format!("{other:?}"))),
    };
    Some(PutDomainError::SurvivalPredicateRefused { elem, refusal })
}

/// Whether get refuses a pair it finds no target edge for.
const fn unresolved_pair(refusal: &crate::restrict::RestrictError) -> bool {
    matches!(
        refusal,
        crate::restrict::RestrictError::At {
            error: crate::restrict::EngineError::NoEdgeFound { .. },
            ..
        }
    )
}

/// The put-domain error of a value layer's field refusal at `elem`.
fn field_refusal(elem: ViewRef, refusal: PutFieldRefusal) -> PutDomainError {
    match refusal {
        PutFieldRefusal::DerivedCellEdited { field } => {
            PutDomainError::DerivedCellEdited { elem, field }
        }
        PutFieldRefusal::TransformNotInvertible { field } => {
            PutDomainError::TransformNotInvertible { elem, field }
        }
        PutFieldRefusal::CaseBranchSwitched { inverted, selected } => {
            PutDomainError::CaseBranchSwitched {
                elem,
                inverted,
                selected,
            }
        }
    }
}

/// The expected content of a synthesized object.
enum Expected {
    /// A node with this anchor.
    Node(Name),
    /// An edge with this label and endpoints.
    Edge(SEdge, SynthOrId, SynthOrId),
}

/// Builds the synthesized key of each hop of a chain.
type KeyOf = Box<dyn Fn(u16) -> SynthKey>;

/// The expected content of a synthesized object, read from its key, the
/// plan and the source anchors.
fn expected_synth(
    lens: &GraphLens<'_>,
    c: &Complement,
    key: &SynthKey,
    is_node: bool,
    anchor_of: &dyn Fn(u32) -> Option<Name>,
) -> Option<Expected> {
    let (s, t, inter, labels, hop, key_of): (u32, u32, Vec<Name>, Vec<SEdge>, u16, KeyOf) =
        match key {
            SynthKey::Contract { src, tgt, edge } => {
                return (!is_node).then(|| {
                    Expected::Edge(edge.clone(), SynthOrId::Id(*src), SynthOrId::Id(*tgt))
                });
            }
            SynthKey::Expand { source_edge, hop } => {
                let e = c.dropped_edges.get(source_edge)?;
                let EdgeFate::Expand {
                    intermediates,
                    labels,
                } = lens.plan.fates.get(&e.label)?
                else {
                    return None;
                };
                let se = *source_edge;
                (
                    e.src,
                    e.tgt,
                    intermediates.clone(),
                    labels.clone(),
                    *hop,
                    Box::new(move |h| SynthKey::Expand {
                        source_edge: se,
                        hop: h,
                    }),
                )
            }
            SynthKey::ContractExpand { src, tgt, hop } => {
                let pair = lens.plan.pairs.get(&(anchor_of(*src)?, anchor_of(*tgt)?))?;
                let PairResolution::Expand {
                    intermediates,
                    labels,
                } = &pair.resolution
                else {
                    return None;
                };
                let (s, t) = (*src, *tgt);
                (
                    s,
                    t,
                    intermediates.clone(),
                    labels.clone(),
                    *hop,
                    Box::new(move |h| SynthKey::ContractExpand {
                        src: s,
                        tgt: t,
                        hop: h,
                    }),
                )
            }
        };
    let h = usize::from(hop);
    if is_node {
        return inter.get(h).map(|a| Expected::Node(a.clone()));
    }
    let label = labels.get(h)?;
    let from = if h == 0 {
        SynthOrId::Id(s)
    } else {
        SynthOrId::Synth(Box::new(key_of(hop - 1)))
    };
    let to = if h == inter.len() {
        SynthOrId::Id(t)
    } else {
        SynthOrId::Synth(Box::new(key_of(hop)))
    };
    Some(Expected::Edge(label.clone(), from, to))
}

/// An endpoint named by id or by synthesized key.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SynthOrId {
    Id(u32),
    Synth(Box<SynthKey>),
}

/// The source-origin endpoints of a synthesized object's chain.
fn chain_ends(c: &Complement, key: &SynthKey) -> Vec<u32> {
    match key {
        SynthKey::Contract { src, tgt, .. } | SynthKey::ContractExpand { src, tgt, .. } => {
            vec![*src, *tgt]
        }
        SynthKey::Expand { source_edge, .. } => c
            .dropped_edges
            .get(source_edge)
            .map(|e| vec![e.src, e.tgt])
            .unwrap_or_default(),
    }
}

impl GraphLens<'_> {
    /// The source anchor of a view node: its recorded anchor when the image
    /// of that anchor is its view anchor, else the unique preimage of its
    /// view anchor; `Err` with the candidates when there are several.
    fn source_anchor(&self, c: &Complement, n: &Node) -> Result<Name, Vec<Name>> {
        if let Some(a) = c.original_anchors.get(&n.id)
            && self.m.vertex_image(a) == n.anchor
        {
            return Ok(a.clone());
        }
        let pre = reverse_anchor(self.src, self.m, &n.anchor);
        match pre.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(pre),
        }
    }

    /// The source label of a non-synthesized view edge: the recorded one
    /// when the view label is its image and the endpoints are unchanged,
    /// else the put rule's unique preimage. `Err` with the domain error.
    fn edge_label(
        &self,
        c: &Complement,
        view: &Graph,
        id: u32,
        e: &GEdge,
        anchor: &dyn Fn(u32) -> Option<Name>,
    ) -> Result<SEdge, PutDomainError> {
        if let Some(r) = c.original_edges.get(&id)
            && r.src == e.src
            && r.tgt == e.tgt
            && self.image_of(c, view, r, e)
        {
            return Ok(r.label.clone());
        }
        match map_back(self.src, self.m, self.plan, view, e, anchor) {
            Ok(l) => Ok(l),
            Err(0) if !is_fan_kind(&e.label.kind) => {
                let planned = anchor(e.src)
                    .zip(anchor(e.tgt))
                    .and_then(|p| self.plan.pairs.get(&p));
                if planned.is_some_and(|p| p.resolution == PairResolution::Label(e.label.clone())) {
                    Err(PutDomainError::ContractedEdgeInserted {
                        elem: ViewRef::Edge(id),
                    })
                } else {
                    Err(PutDomainError::UnrepresentableViewEdge {
                        elem: ViewRef::Edge(id),
                    })
                }
            }
            Err(_) => Err(PutDomainError::UnrepresentableViewEdge {
                elem: ViewRef::Edge(id),
            }),
        }
    }

    /// Whether the view label of `e` is the image of the recorded edge
    /// `r`: for a non-fan edge, the label its fate keeps; for a fan edge,
    /// the complete label selected by the fan's governing surviving/full
    /// shape, target hyper-edge and endpoint anchors.
    fn image_of(&self, c: &Complement, view: &Graph, r: &GEdge, e: &GEdge) -> bool {
        if is_fan_kind(&r.label.kind) {
            return self.expected_view_fan_label(c, view, r).as_ref() == Some(&e.label);
        }
        matches!(self.plan.fates.get(&r.label), Some(EdgeFate::Keep(i)) if *i == e.label)
    }

    /// The exact forward label of a recorded source fan edge in `view`.
    fn expected_view_fan_label(
        &self,
        c: &Complement,
        view: &Graph,
        recorded: &GEdge,
    ) -> Option<SEdge> {
        let fan = c
            .original_anchors
            .get(&recorded.src)
            .or_else(|| view.nodes.get(&recorded.src).map(|node| &node.anchor))?;
        let target = view.nodes.get(&recorded.tgt)?;
        let (surviving, full) = source_fan_shapes(view, c, recorded.src);
        let entry = fan_resolver_entry(self.m, fan, &surviving, &full);
        let hyper = entry.map_or_else(|| fan.clone(), |(target, _)| target.clone());
        let name = if recorded.label.kind == crate::restrict::HYPER_PARENT {
            recorded.label.name.as_ref().map(|_| {
                self.tgt.hyper_edges.get(&hyper).map_or_else(
                    || recorded.label.name.clone().unwrap_or_default(),
                    |h| h.parent_label.clone(),
                )
            })
        } else {
            recorded.label.name.as_ref().map(|name| {
                entry
                    .and_then(|(_, labels)| labels.get(name))
                    .cloned()
                    .unwrap_or_else(|| name.clone())
            })
        };
        Some(SEdge {
            src: hyper,
            tgt: target.anchor.clone(),
            kind: recorded.label.kind.clone(),
            name,
        })
    }

    /// Definition: The graph put domain is empty exactly when restoration
    /// has no violation; otherwise return every violation in report order.
    ///
    /// # Errors
    ///
    /// The sorted violations.
    ///
    /// Book anchors: `L-lenses-1`, `L-lenses-2`, `L-lenses-3`,
    /// `L-lenses-4`, `L-lenses-5`, `L-lenses-6`, `L-lenses-7`,
    /// `L-lenses-8`, `L-lenses-9`, `L-lenses-10`.
    pub fn check_put_domain(
        &self,
        view: &Graph,
        c: &Complement,
    ) -> Result<(), Vec<PutDomainError>> {
        self.restore_unchecked(view, c)
            .map(|_| ())
            .map_err(|mut errors| {
                PutDomainError::sort_report(&mut errors);
                errors
            })
    }

    /// Definition: Graph put is the restored source, or the first domain violation.
    ///
    /// # Errors
    ///
    /// The first violation in report order.
    ///
    /// Book anchors: `L-lenses-1`, `L-lenses-2`, `L-lenses-3`,
    /// `L-lenses-4`, `L-lenses-5`, `L-lenses-6`, `L-lenses-7`,
    /// `L-lenses-8`, `L-lenses-9`, `L-lenses-10`.
    pub fn put(&self, view: &Graph, c: &Complement) -> Result<Graph, LensError> {
        self.put_checked_for_shape(view, c, ComplementShape::Graph)
            .map(|(source, _)| source)
    }

    /// Graph put with the accepted complement-identity state.
    ///
    /// # Errors
    ///
    /// Identity mismatch or the first put-domain violation, in that order.
    pub fn put_checked(
        &self,
        view: &Graph,
        c: &Complement,
    ) -> Result<(Graph, IdentityStatus), LensError> {
        self.put_checked_for_shape(view, c, ComplementShape::Graph)
    }

    pub(super) fn put_checked_for_shape(
        &self,
        view: &Graph,
        c: &Complement,
        shape: ComplementShape,
    ) -> Result<(Graph, IdentityStatus), LensError> {
        let status = self.verify_identity(c, shape)?;
        self.restore_unchecked(view, c)
            .map(|source| (source, status))
            .map_err(|mut errors| {
                PutDomainError::sort_report(&mut errors);
                LensError::PutDomain(errors.remove(0))
            })
    }

    pub(super) fn verify_identity(
        &self,
        complement: &Complement,
        shape: ComplementShape,
    ) -> Result<IdentityStatus, LensError> {
        let expected = self.identity_for_shape(shape);
        match complement.identity {
            Some(found) if found == expected => Ok(IdentityStatus::Verified),
            Some(found) => Err(LensError::Identity(IdentityError::Mismatch {
                expected: Box::new(expected),
                found: Box::new(found),
            })),
            None if complement_records_nothing(complement) => Ok(IdentityStatus::Unbound),
            None => Err(LensError::Identity(IdentityError::UnboundComplement)),
        }
    }
}

fn complement_records_nothing(complement: &Complement) -> bool {
    complement.dropped_nodes.is_empty()
        && complement.dropped_edges.is_empty()
        && complement.original_edges.is_empty()
        && complement.original_anchors.is_empty()
        && complement.original_fields.is_empty()
        && complement.original_values.is_empty()
        && complement.synthesized_nodes.is_empty()
        && complement.synthesized_edges.is_empty()
}

impl GraphLens<'_> {
    fn synth_violations(
        &self,
        view: &Graph,
        comp: &Complement,
        anchor_of: &dyn Fn(u32) -> Option<Name>,
    ) -> Vec<PutDomainError> {
        let mut out = Vec::new();
        let id_of_key = |key: &SynthKey| {
            comp.synthesized_nodes
                .iter()
                .find(|(_, other)| *other == key)
                .map(|(id_found, _)| *id_found)
        };
        let resolve = |end: &SynthOrId| match end {
            SynthOrId::Id(node) => Some(*node),
            SynthOrId::Synth(key) => id_of_key(key),
        };
        let explained = |key: &SynthKey| {
            chain_ends(comp, key)
                .iter()
                .any(|node| !view.nodes.contains_key(node))
        };
        // A view may leave out a synthesized object whose chain has lost an
        // endpoint, and may not hold it: get of no source synthesizes it.
        for (id, key) in &comp.synthesized_nodes {
            let ok = view.nodes.get(id).map_or_else(
                || explained(key),
                |node| !explained(key) && matches!(expected_synth(self, comp, key, true, anchor_of), Some(Expected::Node(anchor)) if anchor == node.anchor
                    && node.value.is_none()
                    && node.fields.is_empty()
                    && node.discriminator.is_none()
                    && node.position.is_none()
                    && node.shape == crate::model::NodeShape::Plain
                    && node.annotations.is_empty()),
            );
            if !ok {
                out.push(PutDomainError::SynthesizedEdited {
                    elem: ViewRef::Node(*id),
                });
            }
        }
        for (id, key) in &comp.synthesized_edges {
            let ok = view.edges.get(id).map_or_else(
                || explained(key),
                |edge| {
                    !explained(key) && matches!(expected_synth(self, comp, key, false, anchor_of),
                        Some(Expected::Edge(label, from, to)) if label == edge.label && resolve(&from) == Some(edge.src) && resolve(&to) == Some(edge.tgt) && edge.position.is_none())
                },
            );
            if !ok {
                out.push(PutDomainError::SynthesizedEdited {
                    elem: ViewRef::Edge(*id),
                });
            }
        }
        out
    }

    /// Restoration and every put-domain violation.
    ///
    /// Clauses (1) to (4) read the view and the complement. The clauses read
    /// on the restored source, (5) to (9), read the restorable
    /// counterfactual: the restored source without the view nodes that have
    /// no single source anchor, their incident edges, and the view edges
    /// that have no single source label. A view node whose id collides with
    /// a dropped node is restored in that node's place, and a view node with
    /// refused fields is restored with the fields its layer gives it.
    pub(super) fn restore_unchecked(
        &self,
        view: &Graph,
        c: &Complement,
    ) -> Result<Graph, Vec<PutDomainError>> {
        let mut errs = id_collisions(view, c);
        let mut anchors: BTreeMap<u32, Name> = BTreeMap::new();
        let mut out = Graph::default();
        for (id, n) in view
            .nodes
            .iter()
            .filter(|(i, _)| !c.synthesized_nodes.contains_key(i))
        {
            match self.source_anchor(c, n) {
                Ok(a) => {
                    anchors.insert(*id, a);
                }
                Err(candidates) => errs.push(PutDomainError::AmbiguousReverseAnchor {
                    elem: ViewRef::Node(*id),
                    candidates,
                }),
            }
        }
        let anchor_of = |n: u32| {
            anchors
                .get(&n)
                .cloned()
                .or_else(|| c.dropped_nodes.get(&n).map(|x| x.anchor.clone()))
        };
        errs.extend(self.synth_violations(view, c, &anchor_of));
        for (id, anchor) in &anchors {
            let n = &view.nodes[id];
            let mut node = Node {
                anchor: anchor.clone(),
                ..n.clone()
            };
            if let Some(fields) = c.original_fields.get(id) {
                node.fields.clone_from(fields);
            }
            if let Some(value) = c.original_values.get(id) {
                node.value.clone_from(value);
            }
            out.nodes.insert(*id, node);
        }
        for (id, e) in view
            .edges
            .iter()
            .filter(|(i, _)| !c.synthesized_edges.contains_key(i))
        {
            match self.edge_label(c, view, *id, e, &anchor_of) {
                Ok(label) if anchors.contains_key(&e.src) && anchors.contains_key(&e.tgt) => {
                    out.edges.insert(*id, GEdge { label, ..e.clone() });
                }
                Ok(_) => {}
                Err(err) => errs.push(err),
            }
        }
        let removed: BTreeSet<u32> = c
            .dropped_edges
            .values()
            .flat_map(|e| [e.src, e.tgt])
            .filter(|n| !c.dropped_nodes.contains_key(n) && !anchors.contains_key(n))
            .collect();
        for (id, n) in &c.dropped_nodes {
            out.nodes.entry(*id).or_insert_with(|| n.clone());
        }
        for (id, e) in &c.dropped_edges {
            if !removed.contains(&e.src) && !removed.contains(&e.tgt) {
                out.edges.entry(*id).or_insert_with(|| e.clone());
            }
        }
        let restored: BTreeSet<u32> = anchors.into_keys().collect();
        let baseline = out.clone();
        let mut refusals = BTreeMap::new();
        for id in restored.iter().filter(|id| !is_fan_node(view, **id)) {
            let layer = self.vl.restore_from(
                &baseline,
                &view.nodes[id],
                c.original_fields.get(id),
                c.original_values.get(id),
            );
            if let Some(node) = out.nodes.get_mut(id) {
                node.fields = layer.fields;
                node.value = layer.value;
            }
            refusals.insert(*id, layer.refusals);
        }
        let moved = moved_residue(self.src, view, c, &out);
        let has_moved = !moved.is_empty();
        errs.extend(moved);
        errs.extend(self.next_get_violations(&restored, &out, has_moved));
        errs.extend(self.replay_violations(view, &out, &refusals));
        errs.extend(self.source_violations(&restored, &out));
        if errs.is_empty() { Ok(out) } else { Err(errs) }
    }

    /// Clause (5), read on one get of the restored source: a restored view
    /// node that get does not keep is `SurvivalPredicateFails`, whether a
    /// survival predicate or the restriction itself (for instance a fan with
    /// no surviving child) drops it. A get that refuses the restored source
    /// puts the view outside the domain, since `PutGet` asks that get return
    /// the view: its refusal is [`next_get_refusal`], and the clause reports
    /// nothing else. Where the restored source holds a dropped edge at a
    /// moved endpoint (`moved`), a pair get finds no edge for is that
    /// endpoint's violation, reported by [`moved_residue`], and not a
    /// refusal of get.
    pub(super) fn next_get_violations(
        &self,
        restored: &BTreeSet<u32>,
        out: &Graph,
        moved: bool,
    ) -> Vec<PutDomainError> {
        let next = match self.get(out) {
            Ok((next, _)) => next,
            Err(refusal) if moved && unresolved_pair(&refusal) => return Vec::new(),
            Err(refusal) => return next_get_refusal(refusal).into_iter().collect(),
        };
        restored
            .iter()
            .filter(|id| !next.nodes.contains_key(id))
            .map(|id| PutDomainError::SurvivalPredicateFails {
                elem: ViewRef::Node(*id),
            })
            .collect()
    }

    /// Clause (6), node by node: what the layer refuses of each restored
    /// view node, then every other coordinate at which the node's transform
    /// on the restored source differs from the view. The second part finds
    /// what a layer that reads other nodes cannot judge from the node alone.
    /// A node whose transform refuses the restored source has no replay to
    /// compare, and a branch switch stands alone for its node.
    pub(super) fn replay_violations(
        &self,
        view: &Graph,
        out: &Graph,
        refusals: &BTreeMap<u32, Vec<PutFieldRefusal>>,
    ) -> Vec<PutDomainError> {
        let mut errs = Vec::new();
        for (id, refused) in refusals {
            let elem = ViewRef::Node(*id);
            if let Some(switch) = refused
                .iter()
                .find(|refusal| refusal.field().is_none())
            {
                errs.push(field_refusal(elem, switch.clone()));
                continue;
            }
            errs.extend(
                refused
                    .iter()
                    .map(|refusal| field_refusal(elem.clone(), refusal.clone())),
            );
            let node = &out.nodes[id];
            if !self.m.transformed.contains(&node.anchor) {
                continue;
            }
            let Ok((fields, value)) = self.vl.transform(out, node) else {
                continue;
            };
            let shown = &view.nodes[id];
            errs.extend(
                payload_differences(shown, &fields, value.as_ref())
                    .into_iter()
                    .filter(|field| {
                        refused
                            .iter()
                            .all(|refusal| refusal.field() != Some(field.as_str()))
                    })
                    .map(|field| field_refusal(elem.clone(), self.vl.replay_refusal(node, &field))),
            );
        }
        errs
    }

    /// The violations read on the restored source beside clauses (5) and
    /// (6): required cells, declared keys and the fan domain.
    fn source_violations(&self, restored: &BTreeSet<u32>, out: &Graph) -> Vec<PutDomainError> {
        let mut errs = Vec::new();
        errs.extend(required_value_violations(
            self.src,
            &self.constraint_semantics,
            out,
            ViewRef::Node,
        ));
        errs.extend(structural_required_cell_violations(
            self.src,
            out,
            ViewRef::Node,
        ));
        for (vertex, ks) in &self.src.keys {
            for key in ks {
                if uniqueness_role(key.role) {
                    errs.extend(key_uniqueness_violations(out, vertex, key, ViewRef::Node));
                }
                if key.role != KeyRole::Primary {
                    continue;
                }
                for id in restored.iter().filter(|id| out.nodes[id].anchor == *vertex) {
                    for p in &key.parts {
                        if !key_part_present(out, *id, p) {
                            errs.push(PutDomainError::MissingRequiredCell {
                                elem: ViewRef::Node(*id),
                                field: part_column(p),
                            });
                        }
                    }
                }
            }
        }
        errs.extend(candidates(out).into_iter().flat_map(|node| {
            violations_at(out, node, Some(self.src))
                .into_iter()
                .map(move |reason| PutDomainError::MalformedFan { node, reason })
        }));
        errs
    }
}

/// The coordinates at which a view node differs from a replayed payload:
/// its fields in ascending order, then its own value.
fn payload_differences(
    shown: &Node,
    fields: &BTreeMap<String, Value>,
    value: Option<&Presence>,
) -> Vec<String> {
    let keys: BTreeSet<&String> = shown.fields.keys().chain(fields.keys()).collect();
    keys.into_iter()
        .filter(|key| shown.fields.get(*key) != fields.get(*key))
        .cloned()
        .chain((shown.value.as_ref() != value).then(|| OWN_VALUE.to_owned()))
        .collect()
}

/// The source child-label shapes of a view fan after and before pruning.
fn source_fan_shapes(
    view: &Graph,
    complement: &Complement,
    fan: u32,
) -> (BTreeSet<Name>, BTreeSet<Name>) {
    let mut surviving = BTreeSet::new();
    let mut full = BTreeSet::new();
    for (id, edge) in &view.edges {
        if edge.src != fan || edge.label.kind != crate::restrict::HYPER_LABEL {
            continue;
        }
        let source = complement.original_edges.get(id).unwrap_or(edge);
        if let Some(name) = &source.label.name {
            surviving.insert(name.clone());
            full.insert(name.clone());
        }
    }
    full.extend(
        complement
            .dropped_edges
            .values()
            .filter(|edge| edge.src == fan && edge.label.kind == crate::restrict::HYPER_LABEL)
            .filter_map(|edge| edge.label.name.clone()),
    );
    (surviving, full)
}

/// Select the resolver for a fan: surviving shape, full shape, then the
/// source hyper-edge's sole unambiguous entry.
fn fan_resolver_entry<'a>(
    migration: &'a Migration,
    fan: &str,
    surviving: &BTreeSet<Name>,
    full: &BTreeSet<Name>,
) -> Option<&'a (Name, BTreeMap<Name, Name>)> {
    let surviving_key = (fan.to_owned(), surviving.clone());
    if let Some(entry) = migration.hyper_resolver.get(&surviving_key) {
        return Some(entry);
    }
    let full_key = (fan.to_owned(), full.clone());
    if full != surviving
        && let Some(entry) = migration.hyper_resolver.get(&full_key)
    {
        return Some(entry);
    }
    let mut entries = migration
        .hyper_resolver
        .iter()
        .filter(|((source, _), _)| source == fan)
        .map(|(_, entry)| entry);
    let only = entries.next()?;
    entries.next().is_none().then_some(only)
}

/// Read a value's presence as a plain value, for the tests.
#[must_use]
pub fn present(n: &Node) -> Option<&Value> {
    match n.value.as_ref()? {
        Presence::Present(v) => Some(v),
        _ => None,
    }
}

/// Whether a lens lies on the Delta fragment of L-lenses-4: a subschema
/// restriction with monic deletions and no contraction, expansion, fan
/// retargeting, survival predicate, transform or severed edge.
///
/// Every surviving source vertex keeps its own name and every surviving
/// source edge is kept as itself, the target schema's vertices and edges are
/// among the source schema's, and the migration states no resolver,
/// expansion path, hyper-edge resolver, survival predicate, transform or
/// severed edge.
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn on_delta_fragment(lens: &GraphLens<'_>) -> bool {
    let m = lens.m;
    m.vertex_remap.is_empty()
        && m.edge_remap.is_empty()
        && m.resolver.is_empty()
        && m.expansion_path.is_empty()
        && m.hyper_resolver.is_empty()
        && m.conditional.is_empty()
        && m.transformed.is_empty()
        && m.severed.is_empty()
        && lens
            .tgt
            .vertices
            .iter()
            .all(|(v, kind)| lens.src.vertices.get(v) == Some(kind))
        && lens.tgt.edges.iter().all(|e| lens.src.edges.contains(e))
}

/// Whether `part` is a subinstance of `whole`.
///
/// Every node of `part` is a
/// node of `whole` with the same id and content, and every edge of `part`
/// is an edge of `whole` with the same id, endpoints, label and position.
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn is_subinstance(part: &Graph, whole: &Graph) -> bool {
    part.nodes
        .iter()
        .all(|(id, node)| whole.nodes.get(id) == Some(node))
        && part
            .edges
            .iter()
            .all(|(id, edge)| whole.edges.get(id) == Some(edge))
}

/// Every endpoint-closed subinstance of `source`: each set of its nodes
/// together with each set of the edges whose endpoints are both kept, in
/// ascending node-mask and then edge-mask order.
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn subinstances(source: &Graph) -> Vec<Graph> {
    let nodes: Vec<(&u32, &Node)> = source.nodes.iter().collect();
    let edges: Vec<(&u32, &GEdge)> = source.edges.iter().collect();
    let mut out = Vec::new();
    for node_mask in 0..(1_u64 << nodes.len()) {
        let mut base = Graph::default();
        for (index, (id, node)) in nodes.iter().enumerate() {
            if node_mask & (1 << index) != 0 {
                base.nodes.insert(**id, (*node).clone());
            }
        }
        let eligible: Vec<&(&u32, &GEdge)> = edges
            .iter()
            .filter(|(_, edge)| {
                base.nodes.contains_key(&edge.src) && base.nodes.contains_key(&edge.tgt)
            })
            .collect();
        for edge_mask in 0..(1_u64 << eligible.len()) {
            let mut graph = base.clone();
            for (index, (id, edge)) in eligible.iter().enumerate() {
                if edge_mask & (1 << index) != 0 {
                    graph.edges.insert(**id, (*edge).clone());
                }
            }
            out.push(graph);
        }
    }
    out
}

/// Definition: on the Delta fragment, the largest source subinstance whose
/// restriction is exactly the edited view.
///
/// For a lens on [`on_delta_fragment`] and a source `s`, the candidates are
/// the endpoint-closed subinstances of `s` whose reference get view equals
/// `edited`. The result is the candidate that contains every other
/// candidate, which is the cartesian reading of the L-lenses-4 cascade for
/// deletion-only view edits.
///
/// `None` when the lens is off the fragment, when a candidate's get refuses,
/// or when no candidate contains every other one (in particular when there
/// is no candidate, as for a view that is not a deletion of `get(s)`).
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn largest_exact_preimage(
    lens: &GraphLens<'_>,
    source: &Graph,
    edited: &Graph,
) -> Option<Graph> {
    if !on_delta_fragment(lens) {
        return None;
    }
    let mut exact = Vec::new();
    for candidate in subinstances(source) {
        let (view, _) = lens.get(&candidate).ok()?;
        if view == *edited {
            exact.push(candidate);
        }
    }
    exact
        .iter()
        .find(|largest| exact.iter().all(|other| is_subinstance(other, largest)))
        .cloned()
}

/// Definition: the universal property of the L-lenses-4 cascade on the Delta
/// fragment.
///
/// `result` is a subinstance of `source`, and every endpoint-closed
/// subinstance of `source` whose reference get view is a subinstance of
/// `edited` is a subinstance of `result`. `false` off the fragment or when a
/// candidate's get refuses.
///
/// Book anchors: `L-lenses-4`.
#[must_use]
pub fn cascade_universal_property(
    lens: &GraphLens<'_>,
    source: &Graph,
    edited: &Graph,
    result: &Graph,
) -> bool {
    if !on_delta_fragment(lens) || !is_subinstance(result, source) {
        return false;
    }
    subinstances(source)
        .iter()
        .all(|candidate| match lens.get(candidate) {
            Ok((view, _)) => !is_subinstance(&view, edited) || is_subinstance(candidate, result),
            Err(_) => false,
        })
}
