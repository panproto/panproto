//! Asymmetric lenses over graph-shaped instances.
//!
//! The forward direction is the graph restrict engine. The backward
//! direction restores the source coordinates recorded by
//! [`GraphComplement`], while preserving edits to coordinates the view
//! determines.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use panproto_gat::Name;
use panproto_inst::identity::{
    ComplementShape, IdentityCarrier, IdentityPolicy, IdentityStatus, compose_identities,
};
use panproto_inst::{
    BoundaryProtocols, ContractionMode, ContractionPlan, EdgeFate, EdgeId, FanResolver, GEdge,
    GInstance, GraphComplement, HYPER_LABEL_KIND, HYPER_PARENT_KIND, IdAllocator, IdRange,
    InstError, PairResolution, PutDomainError, RestrictPlan, SynthKey, ViewRef,
    canonical_label_shape, graph_restrict_with_plan,
};
use panproto_schema::{Edge, Schema};

use crate::asymmetric::{
    ComplementCompose, TransformTrace, extra_fields_equiv, node_equiv, presence_equiv,
};
use crate::compose::{check_boundary, duplicate, tree_fusion};
use crate::{Lens, LensError};

type KeyBuckets = BTreeMap<(Option<u32>, Vec<u8>), (Vec<panproto_inst::Value>, Vec<u32>)>;

/// Forward graph-lens direction.
///
/// The graph restrict is compiled once for this call and its complement is
/// stamped with the graph identity of `lens`.
///
/// # Errors
///
/// Returns the plan compilation or graph restrict error.
pub fn get(lens: &Lens, source: &GInstance) -> Result<(GInstance, GraphComplement), LensError> {
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled)?;
    get_with_plan(lens, source, &plan)
}

/// Forward graph-lens direction with explicit boundary protocols.
///
/// This additive companion to [`get`] installs the plan's cell layer, so a
/// value written by a transform is checked against the declared target
/// column kind. The protocol-free base API remains the structural graph
/// path. Both paths stamp the same graph-lens identity.
///
/// # Errors
///
/// Returns the boundary-aware plan compilation or graph restrict error,
/// including typed value-fidelity failures at target column vertices.
pub fn get_with_protocols(
    lens: &Lens,
    source: &GInstance,
    protocols: BoundaryProtocols<'_>,
) -> Result<(GInstance, GraphComplement), LensError> {
    let plan = RestrictPlan::compile_with_protocols(
        &lens.src_schema,
        &lens.tgt_schema,
        &lens.compiled,
        protocols,
    )?;
    get_with_plan(lens, source, &plan)
}

fn get_with_plan(
    lens: &Lens,
    source: &GInstance,
    plan: &RestrictPlan,
) -> Result<(GInstance, GraphComplement), LensError> {
    let (view, mut complement) = graph_restrict_with_plan(source, plan)?;
    complement.stamp(lens.identity(ComplementShape::Graph), &lens.src_schema);
    Ok((view, complement))
}

/// Run the gating graph-lens laws over the finite single-step basis.
///
/// A pass means "no counterexample found" for `source`; it is not a
/// proof over all graph instances.
///
/// # Errors
///
/// The first law violation in the specified gate order.
pub fn check_laws(
    lens: &Lens,
    source: &GInstance,
) -> Result<crate::laws::LawReport, crate::LawViolation> {
    crate::laws::check_laws_report::<crate::GraphShape>(lens, source, &())
}

/// Check graph `GetPut`.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// An operational error or `GetPut` violation.
pub fn check_get_put(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_get_put_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check strict graph `PutGet` over the finite single-step basis.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// An operational error or `PutGet` violation.
pub fn check_put_get(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_put_get_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph put totality over its generated admitted views.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// The first admitted mutation on which put fails.
pub fn check_totality(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_totality_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph `PutTwice` over the finite single-step basis.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// The first repeated-put drift.
pub fn check_put_twice(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_put_twice_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph presentation congruence.
///
/// A pass means "no counterexample found" among the coherent
/// presentation witnesses for `source`.
///
/// # Errors
///
/// The first domain or put result that is not congruent.
pub fn check_congruence(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_congruence_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph `WeakPutGet` over the finite single-step basis.
///
/// A pass means "no counterexample found" for `source`. This is a
/// named non-gating check.
///
/// # Errors
///
/// The first weak round-trip violation.
pub fn check_weak_put_get(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_weak_put_get_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph put injectivity on generated distinct admitted views.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// The first pair of inequivalent views with one put result.
pub fn check_put_injectivity(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_put_injectivity_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check graph put locality against the exact inverse-image-plus-cascade
/// footprint.
///
/// A pass means "no counterexample found" for `source`.
///
/// # Errors
///
/// The first mutation whose actual and specified footprints differ.
pub fn check_locality(lens: &Lens, source: &GInstance) -> Result<(), crate::LawViolation> {
    crate::laws::check_locality_for_shape::<crate::GraphShape>(lens, source, &())
}

/// Check the gating laws on every labelled graph in a finite canonical scope.
///
/// No labelled isomorphs are pruned. Each value-bearing coordinate is checked
/// against every other admitted member of the fixed six-value alphabet. A
/// pass means "no counterexample found" in `scope`; it is not a proof outside
/// that finite universe. At each graph the Single-Step Basis covers only its
/// single-edit neighbourhood; `PutTwice`, the `PutPut` classifications and the edit-lens laws
/// exercise multi-step behaviour separately.
///
/// # Errors
///
/// The first law violation in deterministic enumeration order.
pub fn check_laws_exhaustive(
    lens: &Lens,
    schema: &Schema,
    scope: crate::laws::SmallScope,
) -> Result<Vec<crate::laws::LawReport>, crate::LawViolation> {
    <crate::GraphShape as crate::laws::LawShape>::enumerate_small(schema, scope, &())
        .iter()
        .map(|source| {
            crate::laws::check_laws_report_exhaustive::<crate::GraphShape>(lens, source, &())
        })
        .collect()
}

/// Backward graph-lens direction under the default identity policy.
///
/// Removing a surviving view node applies an SPO-style deletion in the
/// unknown context carried by the complement. Once the incident hidden
/// edges have been read, the reconstructed source is a DPO rule satisfying
/// the dangling condition by construction (`harmer2020reversibility`, Remark
/// 2.2; `brown2022computational`, Equations 3--4).
///
/// On the Delta fragment -- subschema restriction and monic deletions, with
/// no contraction, expansion, or survival predicate -- the cascade for a
/// deletion-only view edit is the largest source subinstance whose
/// restriction is the edited view. Indeed, put keeps every source node whose
/// surviving image remains in the view, every dropped node, and exactly the
/// source edges whose endpoints remain; any other source subinstance with
/// that restriction can contain no deleted surviving node or incident edge,
/// so it is contained in this result. The same argument proves the universal
/// form: the union of all source subinstances whose restriction is contained
/// in the edit still has restriction contained in it and equals the cascade.
/// This proof was checked against the independent exhaustive oracle of
/// [L-lenses-4](https://panproto.dev/book/correctness/lenses.html#L-lenses-4).
///
/// Its correspondence to the propagatable delete (cartesian lift) of
/// `johnsonrosebrugh2007fibrations` is inferred. The mono-restricted lift is
/// the cascade where the inclusion of path categories is full and faithful,
/// following `weighill2014bifibrational`, Theorem 18 and Proposition 29.
/// Outside the Delta fragment this cartesian reading remains a conjecture.
///
/// # Errors
///
/// Identity errors precede put-domain errors. Otherwise this is total on
/// the domain accepted by [`check_put_domain`].
pub fn put(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
) -> Result<GInstance, LensError> {
    put_checked(lens, view, complement, IdentityPolicy::AllowLegacy).map(|(source, _)| source)
}

/// Backward graph-lens direction under an explicit identity policy.
///
/// # Errors
///
/// As [`put`], and returns the accepted identity status.
pub fn put_checked(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    policy: IdentityPolicy,
) -> Result<(GInstance, IdentityStatus), LensError> {
    let status = crate::identity::verify_with_identity(
        complement,
        lens,
        &lens.identity(ComplementShape::Graph),
        policy,
    )?;
    if let Err(found) = check_put_domain(lens, view, complement) {
        return Err(LensError::PutDomain(Box::new(found[0].clone())));
    }
    let source = restore(lens, view, complement).map_err(first_put_error)?;
    #[cfg(any(test, feature = "fault-injection"))]
    let source = crate::fault::apply_graph(source);
    check_put_get_of(lens, view, complement, &source)?;
    Ok((source, status))
}

/// Refuse `source`, restored from `view`, unless get of it shows `view`,
/// naming the first node and field at which it does not, as tree put does.
/// This is the last step of graph put, so every source it returns is one
/// whose get shows the view.
fn check_put_get_of(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    source: &GInstance,
) -> Result<(), LensError> {
    use crate::lens_shape::{GraphShape, LensShape};
    let (again, taken) = get(lens, source)?;
    let difference = crate::lens_shape::graph_difference(
        view,
        &GraphShape::synth_index(view, complement),
        &again,
        &GraphShape::synth_index(&again, &taken),
        None,
    );
    difference.map_or(Ok(()), |difference| {
        let whole = view.nodes().keys().copied().min().unwrap_or(0);
        Err(crate::gate::refusal(whole, difference))
    })
}

/// Reconstruct a graph through an isomorphism without a complement.
///
/// # Errors
///
/// [`LensError::NotAnIsomorphism`] when the lens has non-terminal residue,
/// or an ordinary graph put error.
pub fn put_without_complement(lens: &Lens, view: &GInstance) -> Result<GInstance, LensError> {
    if let Some(detail) = obstruction_to_isomorphism(lens) {
        return Err(LensError::NotAnIsomorphism { detail });
    }
    let mut complement = GraphComplement::empty();
    complement.stamp(lens.identity(ComplementShape::Graph), &lens.src_schema);
    put(lens, view, &complement)
}

/// Whether graph get is bijective with no source information in its complement.
///
/// This classifies bijective lenses whose complement is `Unit`, a class
/// narrower than isomorphism in the category of lenses. A `false` result is
/// an obstruction to complement-free put, not the absence of an inverse lens,
/// and does not decide whether the lens is forgetful. This is the graph
/// counterpart of [`Lens::is_isomorphism`]. In addition
/// to the ordinary vertex, edge and value coordinates, it accounts for
/// reified hyper-edges: a non-identity resolver changes a fan anchor or child
/// label and graph get records that source coordinate in its complement.
/// Both schema maps must also be onto: a target-only vertex or edge makes
/// `get` non-surjective even though it does not add source residue.
#[must_use]
pub fn is_isomorphism(lens: &Lens) -> bool {
    obstruction_to_isomorphism(lens).is_none()
}

/// The first graph coordinate that prevents complement-free reconstruction.
///
/// The result is deterministic and concerns the same narrower, bijective
/// (complement `Unit`) class as [`is_isomorphism`]. The classified maps are
/// bijections on source and target vertices and edges. The certified fragment
/// is transform-free: even an apparently identity transform is refused until
/// its operational semantics has a separate proof, since a transform that
/// changes a value makes `get` record its source snapshot as residue. This
/// reports an obstruction to complement-free put, not proof that no inverse
/// lens exists, and does not decide whether the lens is forgetful. A pass is
/// not a claim about lenses outside the graph restrict domain.
#[must_use]
pub fn obstruction_to_isomorphism(lens: &Lens) -> Option<String> {
    let plan = match RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled) {
        Ok(plan) => plan,
        Err(error) => {
            return Some(format!(
                "the migration is not executable as a graph lens: {error}"
            ));
        }
    };

    let mut vertices = lens.src_schema.vertices.keys().collect::<Vec<_>>();
    vertices.sort();
    let mut vertex_images = BTreeMap::new();
    for source in vertices {
        if !crate::asymmetric::vertex_survives(lens, source) {
            return Some(format!(
                "vertex `{source}` does not survive, so a graph node over it cannot be reconstructed"
            ));
        }
        if lens.compiled.conditional_survival.contains_key(source) {
            return Some(format!(
                "vertex `{source}` survives conditionally, so some graph nodes over it are dropped"
            ));
        }
        let image = lens.compiled.vertex_remap.get(source).unwrap_or(source);
        if !lens.tgt_schema.vertices.contains_key(image) {
            return Some(format!(
                "vertex `{source}` maps to `{image}`, which is absent from the target schema"
            ));
        }
        if let Some(other) = vertex_images.insert(image, source) {
            return Some(format!(
                "vertices `{other}` and `{source}` both map to `{image}`, so a view node does not determine its source anchor"
            ));
        }
    }
    let mut target_vertices = lens.tgt_schema.vertices.keys().collect::<Vec<_>>();
    target_vertices.sort();
    if let Some(target) = target_vertices
        .into_iter()
        .find(|target| !vertex_images.keys().any(|image| *image == *target))
    {
        return Some(format!(
            "target vertex `{target}` has no source preimage, so the vertex map is not bijective"
        ));
    }
    if let Some(detail) = graph_transform_program_obstruction(lens) {
        return Some(detail);
    }

    for (source, fate) in &plan.edge_image.fates {
        let EdgeFate::Keep(image) = fate else {
            return Some(format!(
                "edge `{:?}` is not kept as one graph edge, so it cannot be reconstructed without a complement",
                source.name
            ));
        };
        if plan.edge_image.preimages(image).len() != 1 {
            return Some(format!(
                "more than one source edge maps to `{:?}`, so a view edge does not determine its source label",
                image.name
            ));
        }
    }
    let mut target_edges = lens.tgt_schema.edges.keys().collect::<Vec<_>>();
    target_edges.sort();
    if let Some(target) = target_edges
        .into_iter()
        .find(|target| plan.edge_image.preimages(target).is_empty())
    {
        return Some(format!(
            "target edge `{:?}` has no source preimage, so the edge map is not bijective",
            target.name
        ));
    }

    if let Some(source) = lens.src_schema.hyper_edges.keys().min() {
        return Some(format!(
            "hyper-edge `{source}` admits a schema-valid parent-only fan, which graph restrict currently drops"
        ));
    }
    if let Some(target) = lens.tgt_schema.hyper_edges.keys().min() {
        return Some(format!(
            "target hyper-edge `{target}` has no admitted source preimage, so graph get is not surjective"
        ));
    }
    if let Some(detail) = graph_validation_obstruction(&lens.src_schema, "source") {
        return Some(detail);
    }
    if let Some(detail) = graph_validation_obstruction(&lens.tgt_schema, "target") {
        return Some(detail);
    }
    None
}

fn graph_transform_program_obstruction(lens: &Lens) -> Option<String> {
    let mut term_anchors = lens.compiled.op_term_assignments.keys().collect::<Vec<_>>();
    term_anchors.sort();
    if let Some(anchor) = term_anchors
        .into_iter()
        .find(|anchor| !lens.compiled.op_term_assignments[*anchor].is_empty())
    {
        return Some(format!(
            "vertex `{anchor}` has op-to-term assignments outside the certified transform-free graph fragment"
        ));
    }
    let mut field_anchors = lens.compiled.field_transforms.keys().collect::<Vec<_>>();
    field_anchors.sort();
    field_anchors
        .into_iter()
        .find(|anchor| !lens.compiled.field_transforms[*anchor].is_empty())
        .map(|anchor| {
            format!(
                "vertex `{anchor}` has value transforms outside the certified transform-free graph fragment"
            )
        })
}

fn graph_validation_obstruction(schema: &panproto_schema::Schema, side: &str) -> Option<String> {
    let mut required = schema
        .required
        .iter()
        .filter(|(vertex, _)| schema.vertices.contains_key(*vertex))
        .flat_map(|(vertex, edges)| edges.iter().map(move |edge| (vertex, edge)))
        .filter(|(_, edge)| !schema.defaults.contains_key(&edge.tgt))
        .collect::<Vec<_>>();
    required.sort();
    if let Some((vertex, edge)) = required.first() {
        let field = edge
            .name
            .as_ref()
            .map_or_else(|| edge.tgt.to_string(), Name::to_string);
        return Some(format!(
            "{side} vertex `{vertex}` requires field `{field}`, so the graph carrier is not the unconstrained bijective fragment"
        ));
    }

    let mut keys = schema
        .declarations
        .keys
        .iter()
        .filter(|(vertex, _)| schema.vertices.contains_key(*vertex))
        .flat_map(|(vertex, keys)| keys.iter().map(move |key| (vertex, &key.id)))
        .collect::<Vec<_>>();
    keys.sort();
    keys.first().map(|(vertex, key)| {
        format!(
            "{side} vertex `{vertex}` declares key `{key}`, so the graph carrier is not the unconstrained bijective fragment"
        )
    })
}

/// Every reason `view` lies outside the graph put domain.
///
/// Reports are sorted by variant and then by their graph element. Duplicate
/// keys at one element are ordered by table and canonical key; missing cells
/// at one element are ordered by field. Other ties retain discovery order. A
/// successful result guarantees that [`put`] has a determined source
/// anchor and edge label for every restored object. Decidable put domains
/// follow the precedents of `kohu2018axiomatic`, Definition 3.2 and Theorems
/// 2.2 and 3.3, and `trankatohu2020programmable`. Returning every violation
/// in this stable order is panproto policy; XSLT (`w3c2017xslt30`, Section
/// 2.14) and BIRDS instead report the first error only.
///
/// # Errors
///
/// Every violation in report order.
pub fn check_put_domain(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
) -> Result<(), Vec<PutDomainError>> {
    let plan = match RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled) {
        Ok(plan) => plan,
        Err(error) => {
            return Err(vec![PutDomainError::PlanCompilation {
                detail: error.to_string(),
            }]);
        }
    };
    let mut found = id_collisions(view, complement);
    found.extend(synthesized_edits(view, complement, &plan));
    let restored = restore_with_plan(lens, view, complement, &plan);
    let restored_view_node =
        |id: u32| restored.determined.node(id).is_some() && restored.source.node(id).is_some();
    let moved = moved_residue(lens, &restored.determined, complement, &restored.source);
    let has_moved = !moved.is_empty();
    found.extend(moved);
    found.extend(next_get_violations(complement, &restored, &plan, has_moved));
    found.extend(replay_violations(lens, complement, &restored));
    found.extend(schema_violations(
        &restored.source,
        &lens.src_schema,
        &restored_view_node,
    ));
    found.extend(fan_violations(&restored.source, &lens.src_schema));
    found.extend(restored.errors);
    sort_violations(&mut found);
    if found.is_empty() { Ok(()) } else { Err(found) }
}

/// The dropped edges that `source` holds at a view node whose anchor is not the
/// endpoint of the edge. The view gave the node another anchor, and an edge of
/// the source schema has the endpoints its label says.
fn moved_residue(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    source: &GInstance,
) -> Vec<PutDomainError> {
    complement
        .dropped_edges
        .iter()
        .filter(|(id, edge)| {
            lens.src_schema.edges.contains_key(&edge.edge) && source.edge(**id) == Some(*edge)
        })
        .flat_map(|(_, edge)| {
            [
                (edge.src, &edge.edge.src, &edge.edge),
                (edge.tgt, &edge.edge.tgt, &edge.edge),
            ]
        })
        .filter(|(node, _, _)| {
            view.nodes().contains_key(node) && !complement.dropped_nodes.contains_key(node)
        })
        .filter_map(|(node, expected, label)| {
            let found = &source.node(node)?.anchor;
            (found != expected).then(|| PutDomainError::ResidueEndpointMoved {
                elem: ViewRef::Node(node),
                edge: label.clone(),
                found: found.clone(),
            })
        })
        .collect()
}

/// The part of `view` put can restore given the restoration violations
/// `errors`: the view without each node that has no single source anchor
/// (with its incident edges) and without each edge that maps back to no
/// single source label. A view node whose id collides with a dropped node
/// stays: restoration puts it in the dropped node's place.
fn restorable_part(view: &GInstance, errors: &[PutDomainError]) -> GInstance {
    let mut restorable = view.clone();
    for error in errors {
        match error {
            PutDomainError::AmbiguousReverseAnchor {
                elem: ViewRef::Node(id),
                ..
            } => {
                let incident: Vec<EdgeId> = restorable
                    .out_edges(*id)
                    .iter()
                    .chain(restorable.in_edges(*id))
                    .copied()
                    .collect();
                for edge in incident {
                    let _ = restorable.remove_edge(edge);
                }
                let _ = restorable.remove_node(*id);
            }
            PutDomainError::UnrepresentableViewEdge {
                elem: ViewRef::Edge(id),
            }
            | PutDomainError::ContractedEdgeInserted {
                elem: ViewRef::Edge(id),
            } => {
                let _ = restorable.remove_edge(*id);
            }
            _ => {}
        }
    }
    restorable
}

/// A deterministic node id for a single writer adding to a graph view.
///
/// It avoids every id in the view, every id reserved by dropped source
/// objects, and every synthesized presentation id. Concurrent writers must
/// still coordinate: the guarantee is for one writer observing one view.
///
/// # Errors
///
/// [`InstError::NodeIdsExhausted`] when no id below `u32::MAX` remains.
pub fn fresh_view_node_id(
    view: &GInstance,
    complement: &GraphComplement,
) -> Result<u32, InstError> {
    let allocator = IdAllocator::from_floor(IdRange::FULL, complement.id_floor.node);
    let taken = view
        .nodes()
        .keys()
        .copied()
        .chain(complement.dropped_nodes.keys().copied())
        .chain(complement.synthesized_nodes.keys().copied());
    allocator
        .fresh(taken)
        .map_err(|_| InstError::NodeIdsExhausted)
}

/// A deterministic edge id for a single writer adding to a graph view.
///
/// It avoids every view, reserved and synthesized edge id. Concurrent
/// writers must coordinate separately.
///
/// # Errors
///
/// [`InstError::EdgeIdsExhausted`] when no id below `u32::MAX` remains.
pub fn fresh_view_edge_id(
    view: &GInstance,
    complement: &GraphComplement,
) -> Result<EdgeId, InstError> {
    let allocator = IdAllocator::from_floor(IdRange::FULL, complement.id_floor.edge);
    let taken = view
        .edges()
        .keys()
        .map(|id| id.0)
        .chain(complement.dropped_edges.keys().map(|id| id.0))
        .chain(complement.synthesized_edges.keys().map(|id| id.0));
    allocator
        .fresh(taken)
        .map(EdgeId)
        .map_err(|_| InstError::EdgeIdsExhausted)
}

impl ComplementCompose for GraphComplement {
    fn compose(&self, other: &Self) -> Result<Self, LensError> {
        let (identity, _) = compose_identities(self, other)?;
        let mut result = self.clone();
        merge_map(
            &mut result.dropped_nodes,
            &other.dropped_nodes,
            "dropped_nodes",
            node_equiv,
        )?;
        merge_map(
            &mut result.dropped_edges,
            &other.dropped_edges,
            "dropped_edges",
            PartialEq::eq,
        )?;
        merge_map(
            &mut result.original_edges,
            &other.original_edges,
            "original_edges",
            PartialEq::eq,
        )?;
        merge_map(
            &mut result.original_anchors,
            &other.original_anchors,
            "original_anchors",
            PartialEq::eq,
        )?;
        merge_map(
            &mut result.original_extra_fields,
            &other.original_extra_fields,
            "original_extra_fields",
            btree_values_equiv,
        )?;
        merge_map(
            &mut result.original_values,
            &other.original_values,
            "original_values",
            |a, b| presence_equiv(a.as_ref(), b.as_ref()),
        )?;
        merge_synth_map(
            &mut result.synthesized_nodes,
            &other.synthesized_nodes,
            "synthesized_nodes",
        )?;
        merge_synth_map(
            &mut result.synthesized_edges,
            &other.synthesized_edges,
            "synthesized_edges",
        )?;
        result.id_floor = result.id_floor.max(other.id_floor);
        result.identity = identity;
        Ok(result)
    }

    fn is_compatible(&self, other: &Self) -> bool {
        self.compose(other).is_ok()
    }
}

/// A compiled or deliberately sequential graph composite.
#[derive(Debug)]
pub enum GraphComposite {
    /// One lens proven equivalent to the pair on graphs.
    Compiled(Box<Lens>),
    /// The pair must execute in sequence.
    Sequential(Box<SequentialGraphLens>),
}

/// Two graph lenses executed in sequence.
#[derive(Debug)]
pub struct SequentialGraphLens {
    /// Earlier stage.
    pub first: Lens,
    /// Later stage.
    pub second: Lens,
}

impl GraphComposite {
    /// Run the composite's forward direction.
    ///
    /// # Errors
    ///
    /// A stage's graph get error.
    pub fn get(
        &self,
        source: &GInstance,
    ) -> Result<(GInstance, GraphCompositeComplement), LensError> {
        match self {
            Self::Compiled(lens) => {
                let (view, complement) = get(lens, source)?;
                Ok((
                    view,
                    GraphCompositeComplement::Compiled(Box::new(complement)),
                ))
            }
            Self::Sequential(pair) => {
                let (middle, first) = get(&pair.first, source)?;
                let (view, second) = get(&pair.second, &middle)?;
                Ok((
                    view,
                    GraphCompositeComplement::Sequential(Box::new((first, second))),
                ))
            }
        }
    }

    /// Run the composite's backward direction.
    ///
    /// # Errors
    ///
    /// A mismatched complement form or a stage's graph put error.
    pub fn put(
        &self,
        view: &GInstance,
        complement: &GraphCompositeComplement,
    ) -> Result<GInstance, LensError> {
        match (self, complement) {
            (Self::Compiled(lens), GraphCompositeComplement::Compiled(complement)) => {
                put(lens, view, complement)
            }
            (Self::Sequential(pair), GraphCompositeComplement::Sequential(complements)) => {
                let (first, second) = &**complements;
                let middle = put(&pair.second, view, second)?;
                put(&pair.first, &middle, first)
            }
            _ => Err(LensError::ComplementMismatch {
                detail: "graph composite and complement have different forms".to_owned(),
            }),
        }
    }
}

/// Complement of a [`GraphComposite`].
#[derive(Clone, Debug)]
pub enum GraphCompositeComplement {
    /// Complement of a fused composite.
    Compiled(Box<GraphComplement>),
    /// Complements of the first and second stages.
    Sequential(Box<(GraphComplement, GraphComplement)>),
}

/// Compose two graph lenses using the graph fusion predicate.
///
/// # Errors
///
/// [`LensError::CompositionMismatch`] when the schemas do not meet.
pub fn compose(l1: &Lens, l2: &Lens) -> Result<GraphComposite, LensError> {
    check_boundary(&l1.tgt_schema, &l2.src_schema)?;
    Ok(graph_fusion(l1, l2).map_or_else(
        || {
            GraphComposite::Sequential(Box::new(SequentialGraphLens {
                first: duplicate(l1),
                second: duplicate(l2),
            }))
        },
        |lens| GraphComposite::Compiled(Box::new(lens)),
    ))
}

/// The graph fusion rule used by graph path normalization.
#[must_use]
pub(crate) fn graph_fusion(l1: &Lens, l2: &Lens) -> Option<Lens> {
    tree_fusion(l1, l2)
}

impl Lens {
    /// Compile this lens's total edge-image plan.
    ///
    /// # Errors
    ///
    /// The restrict-plan compilation error.
    pub fn edge_image(&self) -> Result<panproto_inst::EdgeImage, LensError> {
        Ok(RestrictPlan::compile(&self.src_schema, &self.tgt_schema, &self.compiled)?.edge_image)
    }

    /// Compile this lens's contraction plan.
    ///
    /// The path search is the vertex-elimination path lemma of
    /// `rosetarjan1978algorithmic`, Lemma 1; condition C.3 excludes a direct
    /// edge between the endpoints. Writable contractions are contrasted with
    /// the read-only case by `hidaka2010bidirectionalizing`, Theorem 1.
    ///
    /// # Errors
    ///
    /// The restrict-plan compilation error.
    pub fn contraction_plan(&self) -> Result<ContractionPlan, LensError> {
        Ok(RestrictPlan::compile(&self.src_schema, &self.tgt_schema, &self.compiled)?.contraction)
    }

    /// Classify this lens's contraction behavior.
    ///
    /// # Errors
    ///
    /// The restrict-plan compilation error.
    pub fn contraction_mode(&self) -> Result<ContractionMode, LensError> {
        Ok(self.contraction_plan()?.mode())
    }
}

/// A partial injection from new graph ids to prior graph ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alignment {
    /// New node id to old node id.
    pub nodes: BTreeMap<u32, u32>,
    /// New edge id to old edge id.
    pub edges: BTreeMap<EdgeId, EdgeId>,
}

/// A strategy for aligning a newly loaded view with a previous one.
pub trait Aligner {
    /// Propose a partial injection from `new` ids to `old` ids.
    fn align(&self, old: &GInstance, new: &GInstance) -> Alignment;
}

/// Alignment by equal ids.
#[derive(Clone, Copy, Debug, Default)]
pub struct IdAligner;

impl Aligner for IdAligner {
    fn align(&self, old: &GInstance, new: &GInstance) -> Alignment {
        Alignment {
            nodes: new
                .nodes()
                .keys()
                .filter(|id| old.node(**id).is_some())
                .map(|&id| (id, id))
                .collect(),
            edges: new
                .edges()
                .keys()
                .filter(|id| old.edge(**id).is_some())
                .map(|&id| (id, id))
                .collect(),
        }
    }
}

/// Why an alignment was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AlignError {
    /// Two new objects claim one old id.
    #[error("alignment is not injective for {kind} id {id}")]
    NotInjective {
        /// `node` or `edge`.
        kind: &'static str,
        /// Reused old id.
        id: u32,
    },
    /// An alignment names an object absent from one side.
    #[error("alignment names a missing {kind} id {id}")]
    Missing {
        /// `old node`, `new node`, `old edge` or `new edge`.
        kind: &'static str,
        /// Missing id.
        id: u32,
    },
    /// Self-alignment is not the identity.
    #[error("self-alignment changes {kind} id {from} to {to}")]
    SelfMismatch {
        /// `node` or `edge`.
        kind: &'static str,
        /// New id.
        from: u32,
        /// Proposed old id.
        to: u32,
    },
    /// Rekeying would collide with an unaligned object.
    #[error("alignment rekeys {kind} id {from} onto occupied id {to}")]
    Collision {
        /// `node` or `edge`.
        kind: &'static str,
        /// New id.
        from: u32,
        /// Old id.
        to: u32,
    },
    /// The aligned graphs have incompatible object content.
    #[error("aligned {kind} {id} differs from the previous view")]
    ContentMismatch {
        /// `node` or `edge`.
        kind: &'static str,
        /// New id.
        id: u32,
    },
}

/// Check the identity law of an aligner on `view`.
///
/// # Errors
///
/// A missing, non-injective, content-changing or non-identity mapping.
pub fn check_aligner(view: &GInstance, aligner: &dyn Aligner) -> Result<(), AlignError> {
    let alignment = aligner.align(view, view);
    validate_alignment(view, view, &alignment)?;
    for &id in view.nodes().keys() {
        if !alignment.nodes.contains_key(&id) {
            return Err(AlignError::Missing {
                kind: "self node",
                id,
            });
        }
    }
    for &id in view.edges().keys() {
        if !alignment.edges.contains_key(&id) {
            return Err(AlignError::Missing {
                kind: "self edge",
                id: id.0,
            });
        }
    }
    for (&from, &to) in &alignment.nodes {
        if from != to {
            return Err(AlignError::SelfMismatch {
                kind: "node",
                from,
                to,
            });
        }
    }
    for (&from, &to) in &alignment.edges {
        if from != to {
            return Err(AlignError::SelfMismatch {
                kind: "edge",
                from: from.0,
                to: to.0,
            });
        }
    }
    Ok(())
}

/// Align `view` to durable ids in `previous_view`.
///
/// # Errors
///
/// A proposed mapping is not a content-preserving partial injection or its
/// rekeying collides with an unaligned object.
pub fn align(
    view: &GInstance,
    previous_view: &GInstance,
    aligner: &dyn Aligner,
) -> Result<GInstance, AlignError> {
    let alignment = aligner.align(previous_view, view);
    validate_alignment(previous_view, view, &alignment)?;
    rekey(view, &alignment)
}

/// The BFS-tree witness for each contraction edge synthesized by `get`.
///
/// The path is derived from the source and is never complement residue.
/// Bounded regions cost their region depth; an unbounded dropped SCC may
/// require visiting the whole SCC, so the cost is not bounded by edit size.
/// This writable witness is the contrast with the read-only bidirectional
/// transformation of `hidaka2010bidirectionalizing`, Theorem 1.
///
/// # Errors
///
/// Plan compilation or graph restrict failure.
pub fn contraction_witnesses(
    lens: &Lens,
    source: &GInstance,
) -> Result<BTreeMap<SynthKey, Vec<EdgeId>>, LensError> {
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled)?;
    let (view, complement) = graph_restrict_with_plan(source, &plan)?;
    let wanted: BTreeSet<SynthKey> = complement
        .synthesized_edges
        .values()
        .filter(|key| {
            matches!(
                key,
                SynthKey::Contract { .. } | SynthKey::ContractExpand { .. }
            )
        })
        .cloned()
        .collect();
    let mut result = BTreeMap::new();
    for key in wanted {
        let endpoints = match &key {
            SynthKey::Contract { src, tgt, .. } | SynthKey::ContractExpand { src, tgt, .. } => {
                Some((*src, *tgt))
            }
            SynthKey::Expand { .. }
            | SynthKey::ResolutionReference { .. }
            | SynthKey::ResolutionSpan { .. } => None,
        };
        if let Some((src, tgt)) = endpoints
            && let Some(path) = bfs_contraction_path(source, &view, src, tgt)
        {
            result.insert(key, path);
        }
    }
    Ok(result)
}

fn restore(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
) -> Result<GInstance, Vec<PutDomainError>> {
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).map_err(
        |error| {
            vec![PutDomainError::PlanCompilation {
                detail: error.to_string(),
            }]
        },
    )?;
    let restored = restore_with_plan(lens, view, complement, &plan);
    if restored.errors.is_empty() {
        Ok(restored.source)
    } else {
        Err(restored.errors)
    }
}

/// The restorable counterfactual of a view: what put restores of it,
/// whatever violations the view has.
struct Restoration {
    /// The restored source, without the view nodes that have no single
    /// source anchor (and their incident edges) and the view edges that
    /// have no single source label.
    source: GInstance,
    /// The part of the view `source` restores.
    determined: GInstance,
    /// The run of each restored view node's transforms on the baseline
    /// source, or `None` where they refuse it.
    baseline: HashMap<u32, Option<TransformTrace>>,
    /// The violations that leave a node without a source anchor or an edge
    /// without a source label.
    errors: Vec<PutDomainError>,
}

fn restore_nodes(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
) -> (GInstance, Vec<PutDomainError>) {
    let reverse = reverse_anchors(lens);
    let mut source = GInstance::new();
    let mut errors = Vec::new();
    let mut ids: Vec<u32> = view.nodes().keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if complement.synthesized_nodes.contains_key(&id) {
            continue;
        }
        let node = &view.nodes()[&id];
        let candidates = reverse.get(&node.anchor).cloned().unwrap_or_else(|| {
            if (lens.src_schema.vertices.contains_key(&node.anchor)
                && lens.tgt_schema.vertices.contains_key(&node.anchor)
                && lens.compiled.surviving_verts.contains(&node.anchor))
                || (lens.src_schema.hyper_edges.contains_key(&node.anchor)
                    && lens.tgt_schema.hyper_edges.contains_key(&node.anchor))
            {
                vec![node.anchor.clone()]
            } else {
                Vec::new()
            }
        });
        let recorded = complement.original_anchors.get(&id).filter(|recorded| {
            recorded_anchor_maps_to(lens, view, complement, id, recorded, &node.anchor)
        });
        let Some(anchor) = recorded.or_else(|| single(&candidates)) else {
            errors.push(PutDomainError::AmbiguousReverseAnchor {
                elem: ViewRef::Node(id),
                candidates,
            });
            continue;
        };
        let anchor = anchor.clone();
        let mut restored = node.clone();
        restored.anchor = anchor;
        let transforms = lens.compiled.value_transforms(&restored.anchor);
        if let Some(original) = complement.original_extra_fields.get(&id) {
            restored.extra_fields = original
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            crate::asymmetric::seed_new_baseline_inputs(&mut restored, node, &transforms);
        }
        if let Some(value) = complement.original_values.get(&id).filter(|_| {
            transforms
                .iter()
                .any(crate::asymmetric::transforms_node_value)
        }) {
            restored.value.clone_from(value);
        }
        let _ = source.insert_node(restored);
    }
    for (&id, node) in &complement.dropped_nodes {
        if source.node(id).is_none() {
            let _ = source.insert_node(node.clone());
        }
    }
    (source, errors)
}

fn restore_edges(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    source: &mut GInstance,
    errors: &mut Vec<PutDomainError>,
) {
    let undetermined: HashSet<u32> = errors
        .iter()
        .filter_map(|error| match error {
            PutDomainError::AmbiguousReverseAnchor {
                elem: ViewRef::Node(id),
                ..
            } => Some(*id),
            _ => None,
        })
        .collect();
    let mut edge_ids: Vec<EdgeId> = view.edges().keys().copied().collect();
    edge_ids.sort_unstable();
    for id in edge_ids {
        if complement.synthesized_edges.contains_key(&id) {
            continue;
        }
        let edge = &view.edges()[&id];
        if source.node(edge.src).is_none() || source.node(edge.tgt).is_none() {
            // An endpoint that restores to no node has no source anchor; the
            // edge is not restored, and is refused unless it still maps back.
            if !maps_back_without_endpoint(lens, view, complement, plan, id, edge) {
                errors.push(PutDomainError::UnrepresentableViewEdge {
                    elem: ViewRef::Edge(id),
                });
            }
            continue;
        }
        match source_edge(lens, view, complement, plan, id, edge, source) {
            // A dropped node holds the id of an endpoint with no source
            // anchor: the view edge is not one of its edges.
            Ok(_) if undetermined.contains(&edge.src) || undetermined.contains(&edge.tgt) => {}
            Ok(label) => {
                let restored = GEdge {
                    src: edge.src,
                    tgt: edge.tgt,
                    edge: label,
                    position: edge.position,
                };
                if source.insert_edge(id, restored).is_err() {
                    errors.push(PutDomainError::IdCollision {
                        elem: ViewRef::Edge(id),
                    });
                }
            }
            Err(error) => errors.push(*error),
        }
    }
    for (&id, edge) in &complement.dropped_edges {
        if source.node(edge.src).is_some()
            && source.node(edge.tgt).is_some()
            && source.edge(id).is_none()
        {
            let _ = source.insert_edge(id, edge.clone());
        }
    }
}

/// Restore `view` by the baseline-and-pullback rule.
///
/// A node whose transforms refuse the baseline source keeps its baseline
/// fields and value: the run executed no operation, so there is none to
/// carry an edit back through.
fn restore_with_plan(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
) -> Restoration {
    let (mut source, mut errors) = restore_nodes(lens, view, complement);
    restore_edges(lens, view, complement, plan, &mut source, &mut errors);
    let determined = restorable_part(view, &errors);
    let reference = source.clone();
    let mut baseline = HashMap::new();
    for (&id, shown) in determined.nodes() {
        if complement.synthesized_nodes.contains_key(&id) {
            continue;
        }
        let trace = graph_transform_trace(lens, &reference, id)
            .ok()
            .inspect(|trace| {
                if let Some(node) = source.node_mut(id) {
                    crate::asymmetric::restore_traced_fields(
                        node,
                        shown,
                        trace,
                        complement.original_extra_fields.contains_key(&id)
                            || complement.identity.is_some(),
                        &|expr, env| invert_in(&reference, id, expr, env),
                    );
                }
            });
        baseline.insert(id, trace);
    }
    invert_graph_child_scalars(&determined, &baseline, &reference, &mut source);
    Restoration {
        source,
        determined,
        baseline,
        errors,
    }
}

/// The transforms of node `id` run on `source` as get runs them: the
/// operations that executed, and the fields and value they give. Get
/// transforms no fan node, and a node with no transforms keeps its payload.
fn graph_transform_trace(
    lens: &Lens,
    source: &GInstance,
    id: u32,
) -> Result<TransformTrace, panproto_inst::RestrictError> {
    let Some(node) = source.node(id) else {
        return Ok(TransformTrace::default());
    };
    let mut node = node.clone();
    let transforms = lens.compiled.value_transforms(&node.anchor);
    let (operations, choices) =
        if node.shape != panproto_inst::NodeShape::HyperEdge && !transforms.is_empty() {
            let ctx = panproto_inst::TransformContext::for_graph(
                Some(&lens.src_schema),
                source,
                id,
                &transforms,
            );
            panproto_inst::apply_field_transforms_chosen(&mut node, &transforms, &ctx)?
        } else {
            (Vec::new(), Vec::new())
        };
    let columns = source
        .out_edges(id)
        .iter()
        .filter_map(|edge| source.edge(*edge))
        .map(|edge| {
            edge.edge
                .name
                .as_ref()
                .map_or_else(|| edge.edge.tgt.to_string(), ToString::to_string)
        })
        .collect();
    Ok(TransformTrace {
        operations,
        fields: node.extra_fields,
        value: node.value,
        columns,
        refused: false,
        choices,
    })
}

/// `expr`, an inverse, evaluated in `env` at node `id`, with the graph
/// builtins reading `reference`, the baseline source the node's baseline run
/// read; `None` where it does not evaluate.
fn invert_in(
    reference: &GInstance,
    id: u32,
    expr: &panproto_expr::Expr,
    env: &panproto_expr::Env,
) -> Option<panproto_expr::Literal> {
    let config = panproto_expr::EvalConfig::default();
    panproto_inst::eval_with_element_ops(expr, env, &config, reference, Some(id)).ok()
}

/// Carry the edit of a computed child scalar back through the inverse of a
/// computation of the parent that reads that child alone, evaluated at the
/// parent in `reference`, the baseline source.
fn invert_graph_child_scalars(
    view: &GInstance,
    traces: &HashMap<u32, Option<TransformTrace>>,
    reference: &GInstance,
    source: &mut GInstance,
) {
    use panproto_inst::{FieldPresence, FieldTransform};

    let mut parent_ids: Vec<u32> = view.nodes().keys().copied().collect();
    parent_ids.sort_unstable();
    for parent_id in parent_ids {
        let Some(parent) = view.node(parent_id) else {
            continue;
        };
        let Some(Some(trace)) = traces.get(&parent_id) else {
            continue;
        };
        let child_of: HashMap<String, (u32, panproto_inst::Value)> = view
            .out_edges(parent_id)
            .iter()
            .filter_map(|id| {
                let edge = view.edge(*id)?;
                let child = view.node(edge.tgt)?;
                let Some(FieldPresence::Present(value)) = &child.value else {
                    return None;
                };
                let field = edge
                    .edge
                    .name
                    .as_ref()
                    .map_or_else(|| edge.edge.tgt.to_string(), Name::to_string);
                Some((field, (edge.tgt, value.clone())))
            })
            .collect();
        let env_fields: HashMap<String, panproto_inst::Value> = child_of
            .iter()
            .map(|(name, (_, value))| (name.clone(), value.clone()))
            .collect();
        for transform in &trace.operations {
            let FieldTransform::ComputeField {
                target_key,
                expr,
                inverse: Some(inverse),
                ..
            } = transform
            else {
                continue;
            };
            // A result the program moved or dropped is on no child.
            if !trace.fields.contains_key(target_key) {
                continue;
            }
            if parent.extra_fields.contains_key(target_key) || !child_of.contains_key(target_key) {
                continue;
            }
            let Some(source_key) = crate::derived::sole_source_var(expr) else {
                continue;
            };
            // A distinct source shown in the view stays authoritative, as
            // for a field source: forward replay checks the shown output
            // against it, so only a self-reading computation is inverted.
            if source_key != *target_key {
                continue;
            }
            let Some((target_child, _)) = child_of.get(&source_key) else {
                continue;
            };
            let env = panproto_inst::build_env_from_extra_fields(&env_fields);
            if let Some(result) = invert_in(reference, parent_id, inverse, &env)
                && let Some(node) = source.node_mut(*target_child)
            {
                node.value = Some(FieldPresence::Present(
                    panproto_inst::expr_literal_to_value(&result),
                ));
            }
        }
    }
}

/// The source label the complement records for view edge `id`, when the
/// recorded edge has the view edge's endpoints and its forward image is the
/// view edge's label.
fn recorded_label(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    id: EdgeId,
    edge: &GEdge,
) -> Option<Edge> {
    complement
        .original_edges
        .get(&id)
        .filter(|recorded| {
            recorded.src == edge.src
                && recorded.tgt == edge.tgt
                && (matches!(plan.edge_image.fate(&recorded.edge), Some(EdgeFate::Keep(image)) if image == &edge.edge)
                    || expected_view_fan_label(lens, view, complement, recorded).as_ref()
                        == Some(&edge.edge))
        })
        .map(|recorded| recorded.edge.clone())
}

/// Whether a view edge one of whose endpoints restores to no node maps back
/// to a source label: to the label its complement records, or, for an edge
/// that is not fan vocabulary, to the one source edge whose fate keeps its
/// label between vertices whose images are its endpoints' view anchors.
fn maps_back_without_endpoint(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    id: EdgeId,
    edge: &GEdge,
) -> bool {
    if recorded_label(lens, view, complement, plan, id, edge).is_some() {
        return true;
    }
    if is_fan_edge(&edge.edge) {
        return false;
    }
    let (Some(src), Some(tgt)) = (view.node(edge.src), view.node(edge.tgt)) else {
        return false;
    };
    let image = |vertex: &Name| {
        lens.compiled
            .vertex_remap
            .get(vertex)
            .unwrap_or(vertex)
            .clone()
    };
    plan.edge_image
        .preimages(&edge.edge)
        .into_iter()
        .filter(|candidate| {
            image(&candidate.src) == src.anchor && image(&candidate.tgt) == tgt.anchor
        })
        .count()
        == 1
}

fn source_edge(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    id: EdgeId,
    edge: &GEdge,
    source: &GInstance,
) -> Result<Edge, Box<PutDomainError>> {
    if let Some(recorded) = recorded_label(lens, view, complement, plan, id, edge) {
        return Ok(recorded);
    }
    if is_fan_edge(&edge.edge) {
        return fan_edge_back(lens, view, complement, edge, source).ok_or_else(|| {
            Box::new(PutDomainError::UnrepresentableViewEdge {
                elem: ViewRef::Edge(id),
            })
        });
    }
    let src_anchor = &source.nodes()[&edge.src].anchor;
    let tgt_anchor = &source.nodes()[&edge.tgt].anchor;
    let candidates: Vec<&Edge> = plan
        .edge_image
        .preimages(&edge.edge)
        .into_iter()
        .filter(|candidate| &candidate.src == src_anchor && &candidate.tgt == tgt_anchor)
        .collect();
    match candidates.as_slice() {
        [only] => Ok((*only).clone()),
        [] if plan.contraction.pair(src_anchor, tgt_anchor).is_some_and(
            |pair| matches!(&pair.resolution, PairResolution::Label(label) if label == &edge.edge),
        ) =>
        {
            Err(Box::new(PutDomainError::ContractedEdgeInserted {
                elem: ViewRef::Edge(id),
            }))
        }
        _ => Err(Box::new(PutDomainError::UnrepresentableViewEdge {
            elem: ViewRef::Edge(id),
        })),
    }
}

fn expected_view_fan_label(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    recorded: &GEdge,
) -> Option<Edge> {
    if !is_fan_edge(&recorded.edge) {
        return None;
    }
    let fan = complement
        .original_anchors
        .get(&recorded.src)
        .or_else(|| view.node(recorded.src).map(|node| &node.anchor))?;
    let target = view.node(recorded.tgt)?;
    let (surviving, full) = source_fan_shapes(view, complement, recorded.src);
    let entry = FanResolver::new(&lens.compiled).resolve(fan, &surviving, &full);
    let hyper = entry.map_or_else(|| fan.clone(), |(hyper, _)| hyper.clone());
    let name = if recorded.edge.kind == HYPER_PARENT_KIND {
        recorded.edge.name.as_ref().map(|_| {
            lens.tgt_schema.hyper_edges.get(&hyper).map_or_else(
                || recorded.edge.name.clone().unwrap_or_default(),
                |target_hyper| target_hyper.parent_label.clone(),
            )
        })
    } else {
        recorded.edge.name.as_ref().map(|name| {
            entry
                .and_then(|(_, labels)| labels.get(name))
                .cloned()
                .unwrap_or_else(|| name.clone())
        })
    };
    Some(Edge {
        src: hyper,
        tgt: target.anchor.clone(),
        kind: recorded.edge.kind.clone(),
        name,
    })
}

fn source_fan_shapes(
    view: &GInstance,
    complement: &GraphComplement,
    fan: u32,
) -> (Vec<Name>, Vec<Name>) {
    let mut surviving = Vec::new();
    let mut full = Vec::new();
    for (&id, edge) in view.edges() {
        if edge.src != fan || edge.edge.kind != HYPER_LABEL_KIND {
            continue;
        }
        let source = complement.original_edges.get(&id).unwrap_or(edge);
        if let Some(name) = &source.edge.name {
            surviving.push(name.clone());
            full.push(name.clone());
        }
    }
    full.extend(
        complement
            .dropped_edges
            .values()
            .filter(|edge| edge.src == fan && edge.edge.kind == HYPER_LABEL_KIND)
            .filter_map(|edge| edge.edge.name.clone()),
    );
    (
        canonical_label_shape(surviving),
        canonical_label_shape(full),
    )
}

fn recorded_anchor_maps_to(
    lens: &Lens,
    view: &GInstance,
    complement: &GraphComplement,
    id: u32,
    recorded: &Name,
    view_anchor: &Name,
) -> bool {
    if lens.compiled.vertex_remap.get(recorded).unwrap_or(recorded) == view_anchor {
        return true;
    }
    if !lens.src_schema.hyper_edges.contains_key(recorded) {
        return false;
    }
    let (surviving, full) = source_fan_shapes(view, complement, id);
    FanResolver::new(&lens.compiled)
        .resolve(recorded, &surviving, &full)
        .is_some_and(|(target, _)| target == view_anchor)
}

fn fan_edge_back(
    lens: &Lens,
    _view: &GInstance,
    _complement: &GraphComplement,
    edge: &GEdge,
    source: &GInstance,
) -> Option<Edge> {
    let fan = source.node(edge.src)?;
    let target = source.node(edge.tgt)?;
    let name = if edge.edge.kind.as_str() == "hyper_parent" {
        edge.edge.name.as_ref().map(|_| {
            lens.src_schema.hyper_edges.get(&fan.anchor).map_or_else(
                || edge.edge.name.clone().unwrap_or_default(),
                |hyper| hyper.parent_label.clone(),
            )
        })
    } else {
        edge.edge.name.clone()
    };
    let label = Edge {
        src: fan.anchor.clone(),
        tgt: target.anchor.clone(),
        kind: edge.edge.kind.clone(),
        name,
    };
    let hyper = lens.src_schema.hyper_edges.get(&fan.anchor)?;
    let valid = if label.kind.as_str() == "hyper_parent" {
        true
    } else {
        label
            .name
            .as_ref()
            .is_some_and(|name| hyper.signature.get(name) == Some(&target.anchor))
    };
    valid.then_some(label)
}

fn id_collisions(view: &GInstance, complement: &GraphComplement) -> Vec<PutDomainError> {
    let mut found = Vec::new();
    found.extend(
        view.nodes()
            .keys()
            .filter(|id| complement.dropped_nodes.contains_key(id))
            .map(|&id| PutDomainError::IdCollision {
                elem: ViewRef::Node(id),
            }),
    );
    found.extend(
        view.edges()
            .keys()
            .filter(|id| complement.dropped_edges.contains_key(id))
            .map(|&id| PutDomainError::IdCollision {
                elem: ViewRef::Edge(id),
            }),
    );
    found
}

/// Clause 2: every synthesized node or edge the view changed, holds while an
/// endpoint of its chain is missing from the view, or left out while every
/// endpoint of its chain remains in the view. No source has a get that
/// synthesizes an object whose chain has lost an endpoint.
fn synthesized_edits(
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
) -> Vec<PutDomainError> {
    let edited = |held: bool, matches: bool, key: &SynthKey| {
        let broken = chain_endpoint_removed(view, complement, key);
        if held { !matches || broken } else { !broken }
    };
    let edited_nodes: HashSet<u32> = complement
        .synthesized_nodes
        .iter()
        .filter_map(|(&id, key)| {
            edited(
                view.node(id).is_some(),
                synth_node_matches(view, complement, plan, id, key),
                key,
            )
            .then_some(id)
        })
        .collect();
    let mut found: Vec<PutDomainError> = edited_nodes
        .iter()
        .map(|&id| PutDomainError::SynthesizedEdited {
            elem: ViewRef::Node(id),
        })
        .collect();
    for (&id, key) in &complement.synthesized_edges {
        if edited(
            view.edge(id).is_some(),
            synth_edge_matches(view, complement, plan, id, key),
            key,
        ) {
            found.push(PutDomainError::SynthesizedEdited {
                elem: ViewRef::Edge(id),
            });
        }
    }
    found
}

fn synth_node_matches(
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    id: u32,
    key: &SynthKey,
) -> bool {
    let Some(node) = view.node(id) else {
        return false;
    };
    let expected = match key {
        SynthKey::Expand { source_edge, hop } => complement
            .dropped_edges
            .get(source_edge)
            .and_then(|source| match plan.edge_image.fate(&source.edge) {
                Some(EdgeFate::Expand { intermediates, .. }) => {
                    intermediates.get(usize::from(*hop))
                }
                _ => None,
            }),
        SynthKey::ContractExpand { src, tgt, hop } => {
            let endpoints = view.node(*src).zip(view.node(*tgt));
            endpoints.and_then(|(src, tgt)| {
                plan.contraction.pairs.values().find_map(|pair| {
                    (pair.target == (src.anchor.clone(), tgt.anchor.clone()))
                        .then_some(&pair.resolution)
                        .and_then(|resolution| match resolution {
                            PairResolution::Expand { intermediates, .. } => {
                                intermediates.get(usize::from(*hop))
                            }
                            _ => None,
                        })
                })
            })
        }
        SynthKey::Contract { .. }
        | SynthKey::ResolutionReference { .. }
        | SynthKey::ResolutionSpan { .. } => None,
    };
    expected.is_some_and(|anchor| {
        &node.anchor == anchor
            && node.value.is_none()
            && node.extra_fields.is_empty()
            && node.discriminator.is_none()
            && node.position.is_none()
            && node.annotations.is_empty()
    })
}

fn synth_edge_matches(
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    id: EdgeId,
    key: &SynthKey,
) -> bool {
    let Some(edge) = view.edge(id) else {
        return false;
    };
    let expected = expected_synth_edge(view, complement, plan, key);
    expected.is_some_and(|(src, tgt, label)| {
        edge.src == src && edge.tgt == tgt && edge.edge == label && edge.position.is_none()
    })
}

fn expected_synth_edge(
    view: &GInstance,
    complement: &GraphComplement,
    plan: &RestrictPlan,
    key: &SynthKey,
) -> Option<(u32, u32, Edge)> {
    match key {
        SynthKey::Contract { src, tgt, edge } => Some((*src, *tgt, edge.clone())),
        SynthKey::Expand { source_edge, hop } => {
            let source = complement.dropped_edges.get(source_edge)?;
            let EdgeFate::Expand {
                intermediates,
                labels,
            } = plan.edge_image.fate(&source.edge)?
            else {
                return None;
            };
            chain_hop(
                source.src,
                source.tgt,
                intermediates.len(),
                labels,
                |h| {
                    complement.synth_node_id(&SynthKey::Expand {
                        source_edge: *source_edge,
                        hop: h,
                    })
                },
                *hop,
            )
        }
        SynthKey::ContractExpand { src, tgt, hop } => {
            let src_anchor = view.node(*src)?.anchor.clone();
            let tgt_anchor = view.node(*tgt)?.anchor.clone();
            let PairResolution::Expand {
                intermediates,
                labels,
            } = &plan
                .contraction
                .pairs
                .values()
                .find(|pair| pair.target == (src_anchor.clone(), tgt_anchor.clone()))?
                .resolution
            else {
                return None;
            };
            chain_hop(
                *src,
                *tgt,
                intermediates.len(),
                labels,
                |h| {
                    complement.synth_node_id(&SynthKey::ContractExpand {
                        src: *src,
                        tgt: *tgt,
                        hop: h,
                    })
                },
                *hop,
            )
        }
        SynthKey::ResolutionReference { .. } | SynthKey::ResolutionSpan { .. } => None,
    }
}

fn chain_hop(
    src: u32,
    tgt: u32,
    inner_len: usize,
    labels: &[Edge],
    node: impl Fn(u16) -> Option<u32>,
    hop: u16,
) -> Option<(u32, u32, Edge)> {
    let h = usize::from(hop);
    let from = if h == 0 { src } else { node(hop - 1)? };
    let to = if h == inner_len { tgt } else { node(hop)? };
    Some((from, to, labels.get(h)?.clone()))
}

fn chain_endpoint_removed(view: &GInstance, complement: &GraphComplement, key: &SynthKey) -> bool {
    match key {
        SynthKey::Contract { src, tgt, .. } | SynthKey::ContractExpand { src, tgt, .. } => {
            view.node(*src).is_none() || view.node(*tgt).is_none()
        }
        SynthKey::Expand { source_edge, .. } => complement
            .dropped_edges
            .get(source_edge)
            .is_some_and(|edge| view.node(edge.src).is_none() || view.node(edge.tgt).is_none()),
        SynthKey::ResolutionReference { .. } | SynthKey::ResolutionSpan { .. } => false,
    }
}

/// Clause 5: get of the restored source, run once. When it returns, a
/// restored view node it does not keep is `SurvivalPredicateFails`; when it
/// refuses, its refusal is the clause's only report. Where the source holds
/// a dropped edge at a moved endpoint (`has_moved`), a contraction pair the
/// plan does not resolve is that endpoint's violation, already reported.
fn next_get_violations(
    complement: &GraphComplement,
    restored: &Restoration,
    plan: &RestrictPlan,
    has_moved: bool,
) -> Vec<PutDomainError> {
    let next = match graph_restrict_with_plan(&restored.source, plan) {
        Ok((next, _)) => next,
        // An edge at a moved endpoint gives a contraction pair that the plan
        // need not resolve; the endpoint is the violation.
        Err(error) if has_moved && is_unresolved_pair(&error) => return Vec::new(),
        Err(error) => return refusal_from_restrict(error),
    };
    restored
        .determined
        .nodes()
        .keys()
        .filter(|id| !complement.synthesized_nodes.contains_key(id) && next.node(**id).is_none())
        .map(|&id| PutDomainError::SurvivalPredicateFails {
            elem: ViewRef::Node(id),
        })
        .collect()
}

/// Clause 6: the transforms replayed at each restored view node, whatever
/// get makes of the restored source, and compared with the view.
///
/// A node whose transforms refuse the restored source has no replay to
/// compare: when get keeps that node the refusal is clause 5's, and when it
/// does not the node is already refused.
fn replay_violations(
    lens: &Lens,
    complement: &GraphComplement,
    restored: &Restoration,
) -> Vec<PutDomainError> {
    let view = &restored.determined;
    let mut found = Vec::new();
    for (&id, shown) in view.nodes() {
        if complement.synthesized_nodes.contains_key(&id) {
            continue;
        }
        let Some(baseline) = restored.baseline.get(&id) else {
            continue;
        };
        let Ok(replay) = graph_transform_trace(lens, &restored.source, id) else {
            continue;
        };
        let children: Vec<(&panproto_schema::Edge, &panproto_inst::Node)> = view
            .out_edges(id)
            .iter()
            .filter_map(|edge_id| {
                let edge = view.edge(*edge_id)?;
                Some((&edge.edge, view.node(edge.tgt)?))
            })
            .collect();
        let disagreements = crate::asymmetric::replay_disagreements(
            id,
            &children,
            shown,
            baseline.as_ref().map(|trace| trace.operations.as_slice()),
            &replay,
            &BTreeMap::new(),
        );
        found.extend(crate::asymmetric::branch_switch_or(
            ViewRef::Node(id),
            baseline
                .as_ref()
                .map_or(&[][..], |trace| trace.choices.as_slice()),
            &replay.choices,
            disagreements,
        ));
    }
    found
}

/// Whether `error` refuses a contraction pair that the plan does not resolve.
pub(crate) fn is_unresolved_pair(error: &panproto_inst::RestrictError) -> bool {
    match error {
        panproto_inst::RestrictError::At { error, .. } => is_unresolved_pair(error),
        error => matches!(error, panproto_inst::RestrictError::NoEdgeFound { .. }),
    }
}

pub(crate) fn refusal_from_restrict(error: panproto_inst::RestrictError) -> Vec<PutDomainError> {
    use panproto_inst::{PredicateRefusal, RestrictError};
    let (error, location) = match error {
        RestrictError::At { key, error } => (
            *error,
            Some(if key.stage == 1 {
                ViewRef::Edge(EdgeId(key.id))
            } else {
                ViewRef::Node(key.id)
            }),
        ),
        other => (other, None),
    };
    match error {
        RestrictError::SurvivalPredicateFailed { node, source } => {
            let refusal = match source {
                panproto_expr::ExprError::TypeError { expected, got } if expected == "bool" => {
                    PredicateRefusal::NotBoolean { got }
                }
                other => PredicateRefusal::EvaluationFailed {
                    message: other.to_string(),
                },
            };
            vec![PutDomainError::SurvivalPredicateRefused {
                elem: ViewRef::Node(node),
                refusal,
            }]
        }
        RestrictError::AmbiguousChildField { node, field } => {
            vec![PutDomainError::SurvivalPredicateRefused {
                elem: ViewRef::Node(node),
                refusal: PredicateRefusal::AmbiguousChildField { field },
            }]
        }
        RestrictError::StructuralChildNotATree { node, field } => {
            vec![PutDomainError::SurvivalPredicateRefused {
                elem: ViewRef::Node(node),
                refusal: PredicateRefusal::StructuralChildNotATree { field },
            }]
        }
        RestrictError::ValueNotExpressible {
            node,
            field,
            value_type,
        } => vec![PutDomainError::SurvivalPredicateRefused {
            elem: ViewRef::Node(node),
            refusal: PredicateRefusal::ValueNotExpressible { field, value_type },
        }],
        // `fan_violations` reports every malformed fan of the restored
        // source, in fan-domain order, beside this replay; a second, untyped
        // refusal of the same fan would only restate it.
        RestrictError::MalformedFan { .. } => Vec::new(),
        RestrictError::FieldTransformFailed { source, .. } => {
            vec![PutDomainError::SurvivalPredicateRefused {
                elem: location.unwrap_or(ViewRef::Node(0)),
                refusal: PredicateRefusal::EvaluationFailed {
                    message: source.to_string(),
                },
            }]
        }
        other => vec![PutDomainError::SurvivalPredicateRefused {
            elem: location.unwrap_or(ViewRef::Node(0)),
            refusal: PredicateRefusal::EvaluationFailed {
                message: other.to_string(),
            },
        }],
    }
}

pub(crate) fn fan_violations(
    source: &GInstance,
    schema: &panproto_schema::Schema,
) -> Vec<PutDomainError> {
    let mut nodes: Vec<u32> = source.nodes().keys().copied().collect();
    nodes.sort_unstable();
    nodes
        .into_iter()
        .flat_map(|node| {
            panproto_inst::FanDomain::violations_at(source, node, Some(schema))
                .into_iter()
                .map(move |reason| PutDomainError::MalformedFan { node, reason })
        })
        .collect()
}

/// The violations of the source schema's declarations read on a restored
/// source: required cells, and the uniqueness keys with their primary-key
/// presence rule, which applies to the restored elements `in_view` admits.
pub(crate) fn schema_violations(
    source: &GInstance,
    schema: &panproto_schema::Schema,
    in_view: &dyn Fn(u32) -> bool,
) -> Vec<PutDomainError> {
    let mut found = required_violations(source, schema);
    found.extend(key_violations(source, schema, in_view));
    found
}

fn required_violations(
    source: &GInstance,
    schema: &panproto_schema::Schema,
) -> Vec<PutDomainError> {
    let mut found = Vec::new();
    let mut ids: Vec<u32> = source.nodes().keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let node = &source.nodes()[&id];
        let Some(required) = schema.required.get(&node.anchor) else {
            continue;
        };
        let mut required = required.clone();
        required.sort();
        for edge in required {
            let has_edge = source
                .out_edges(id)
                .iter()
                .any(|edge_id| source.edges()[edge_id].edge == edge);
            let field = edge
                .name
                .as_ref()
                .map_or_else(|| edge.tgt.to_string(), Name::to_string);
            let has_field = node.extra_fields.contains_key(&field);
            let has_default = schema.defaults.contains_key(&edge.tgt);
            if !has_edge && !has_field && !has_default {
                found.push(PutDomainError::MissingRequiredCell {
                    elem: ViewRef::Node(id),
                    field,
                });
            }
        }
    }
    found
}

/// Whether a declared key role makes its key a uniqueness constraint.
const fn uniqueness_role(role: &panproto_schema::KeyRole) -> bool {
    matches!(
        role,
        panproto_schema::KeyRole::Primary
            | panproto_schema::KeyRole::Unique
            | panproto_schema::KeyRole::Identifier
    )
}

/// The key clause of the put domain on a restored source.
///
/// Every uniqueness key buckets the non-fan elements of its vertex whose
/// key tuple is complete (a part without a value, or with `Null`, is SQL
/// NULL) and, for a `Within` key, that have a scope element. The bucket
/// bytes are those of the shared keying kernel
/// [`panproto_inst::key::canonical_key_bytes`], so the key's declared
/// equality decides duplicates. When the kernel refuses an element's tuple
/// the key is undecided: it reports [`PutDomainError::KeyRefused`] with the
/// refusal at the least such element, and no duplicates. A primary key
/// further requires each of its parts at every restored element that
/// `in_view` admits.
fn key_violations(
    source: &GInstance,
    schema: &panproto_schema::Schema,
    in_view: &dyn Fn(u32) -> bool,
) -> Vec<PutDomainError> {
    let mut found = Vec::new();
    for (vertex, keys) in &schema.declarations.keys {
        let mut ids: Vec<u32> = source
            .nodes()
            .iter()
            .filter_map(|(&id, node)| (&node.anchor == vertex).then_some(id))
            .collect();
        ids.sort_unstable();
        for key in keys {
            if uniqueness_role(&key.role) {
                found.extend(key_uniqueness_violations(source, vertex, key, &ids));
            }
            if key.role == panproto_schema::KeyRole::Primary {
                for &id in ids.iter().filter(|&&id| in_view(id)) {
                    for part in &key.parts {
                        if part_value(source, id, part).is_none() {
                            found.push(PutDomainError::MissingRequiredCell {
                                elem: ViewRef::Node(id),
                                field: key_part_name(part),
                            });
                        }
                    }
                }
            }
        }
    }
    found
}

/// The duplicate-key verdicts of one uniqueness key over the elements
/// `ids` (ascending) of `vertex`, or its keying refusal.
fn key_uniqueness_violations(
    source: &GInstance,
    vertex: &Name,
    key: &panproto_schema::Key,
    ids: &[u32],
) -> Vec<PutDomainError> {
    let mut buckets: KeyBuckets = BTreeMap::new();
    for &id in ids {
        if source
            .node(id)
            .is_some_and(|node| node.shape == panproto_inst::NodeShape::HyperEdge)
        {
            continue;
        }
        let Some(values) = key_values(source, id, &key.parts) else {
            continue;
        };
        let scope = match &key.scope {
            panproto_schema::KeyScope::Within(scope_vertex) => {
                let Some(scope) = nearest_ancestor(source, id, scope_vertex) else {
                    continue;
                };
                Some(scope)
            }
            panproto_schema::KeyScope::Global | panproto_schema::KeyScope::Document => None,
        };
        let bytes = match panproto_inst::key::canonical_key_bytes(key, &values) {
            Ok(bytes) => bytes,
            Err(error) => {
                return vec![PutDomainError::KeyRefused {
                    table: vertex.clone(),
                    key: key.id.clone(),
                    reason: error.into(),
                }];
            }
        };
        buckets
            .entry((scope, bytes))
            .or_insert_with(|| (values, Vec::new()))
            .1
            .push(id);
    }
    buckets
        .into_values()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(values, ids)| PutDomainError::DuplicateKey {
            table: vertex.clone(),
            key: key.parts.iter().map(key_part_name).zip(values).collect(),
            elems: ids.into_iter().map(ViewRef::Node).collect(),
        })
        .collect()
}

fn key_values(
    source: &GInstance,
    node: u32,
    parts: &[panproto_schema::KeyPart],
) -> Option<Vec<panproto_inst::Value>> {
    parts
        .iter()
        .map(|part| part_value(source, node, part))
        .collect()
}

/// The value of one key part at `node`, or `None` for SQL NULL.
fn part_value(
    source: &GInstance,
    node: u32,
    part: &panproto_schema::KeyPart,
) -> Option<panproto_inst::Value> {
    match part {
        panproto_schema::KeyPart::Path(path) => path_value(source, node, path),
        panproto_schema::KeyPart::Position { within } => graph_position(source, node, within)
            .map(|position| panproto_inst::Value::Int(i64::from(position))),
    }
}

/// Whether an edge is an arc between two ordinary nodes rather than fan
/// incidence vocabulary.
fn ordinary_arc(source: &GInstance, edge: &GEdge) -> bool {
    !is_fan_edge(&edge.edge)
        && [edge.src, edge.tgt].into_iter().all(|id| {
            source
                .node(id)
                .is_some_and(|node| node.shape != panproto_inst::NodeShape::HyperEdge)
        })
}

/// The index of `node` among the targets of its parent's ordinary `within`
/// edges, ordered by position (absent first) and then edge id. The parent
/// is the source of the least-id ordinary `within` edge into `node`.
fn graph_position(source: &GInstance, node: u32, within: &Edge) -> Option<u32> {
    let incoming = source.in_edges(node).iter().copied().find(|id| {
        source
            .edge(*id)
            .is_some_and(|edge| &edge.edge == within && ordinary_arc(source, edge))
    })?;
    let parent = source.edge(incoming)?.src;
    let mut siblings: Vec<(Option<u32>, EdgeId)> = source
        .out_edges(parent)
        .iter()
        .filter_map(|id| {
            let edge = source.edge(*id)?;
            (&edge.edge == within && ordinary_arc(source, edge)).then_some((edge.position, *id))
        })
        .collect();
    siblings.sort_unstable();
    let index = siblings.iter().position(|(_, id)| *id == incoming)?;
    u32::try_from(index).ok()
}

/// The non-`Null` value a node carries itself.
fn own_value(source: &GInstance, node: u32) -> Option<panproto_inst::Value> {
    match source.node(node)?.value.as_ref()? {
        panproto_inst::FieldPresence::Present(value) if *value != panproto_inst::Value::Null => {
            Some(value.clone())
        }
        _ => None,
    }
}

/// The value of a key path at `start`, or `None` for SQL NULL. The empty
/// path reads the node's own value. Otherwise the hops are followed in edge
/// order, and the last hop reads, at the first frontier node with one, the
/// first of its targets with a value, or the node's field of that name when
/// the node has no such edge.
fn path_value(source: &GInstance, start: u32, path: &[Edge]) -> Option<panproto_inst::Value> {
    let Some((last, hops)) = path.split_last() else {
        return own_value(source, start);
    };
    let mut frontier = vec![start];
    for hop in hops {
        frontier = frontier
            .into_iter()
            .flat_map(|node| source.out_edges(node).iter().copied())
            .filter_map(|id| {
                let edge = source.edge(id)?;
                (edge.edge == *hop).then_some(edge.tgt)
            })
            .collect();
    }
    let field = last
        .name
        .as_ref()
        .map_or_else(|| last.tgt.to_string(), Name::to_string);
    frontier.into_iter().find_map(|node| {
        let targets: Vec<u32> = source
            .out_edges(node)
            .iter()
            .filter_map(|id| {
                let edge = source.edge(*id)?;
                (edge.edge == *last).then_some(edge.tgt)
            })
            .collect();
        if targets.is_empty() {
            source
                .node(node)?
                .extra_fields
                .get(&field)
                .filter(|value| **value != panproto_inst::Value::Null)
                .cloned()
        } else {
            targets
                .into_iter()
                .find_map(|target| own_value(source, target))
        }
    })
}

/// The nearest node anchored at `vertex` reached backwards from `start`
/// along ordinary arcs, the least such node when several are equally near.
fn nearest_ancestor(source: &GInstance, start: u32, vertex: &Name) -> Option<u32> {
    let mut seen = BTreeSet::from([start]);
    let mut frontier = vec![start];
    while !frontier.is_empty() {
        let mut next: Vec<u32> = frontier
            .iter()
            .flat_map(|id| source.in_edges(*id).iter().copied())
            .filter_map(|id| source.edge(id))
            .filter(|edge| ordinary_arc(source, edge))
            .map(|edge| edge.src)
            .filter(|id| seen.insert(*id))
            .collect();
        next.sort_unstable();
        if let Some(found) = next.iter().find(|id| {
            source.node(**id).is_some_and(|node| {
                &node.anchor == vertex && node.shape != panproto_inst::NodeShape::HyperEdge
            })
        }) {
            return Some(*found);
        }
        frontier = next;
    }
    None
}

fn key_part_name(part: &panproto_schema::KeyPart) -> String {
    let edge_name = |edge: &Edge| {
        edge.name
            .as_ref()
            .map_or_else(|| edge.tgt.to_string(), Name::to_string)
    };
    match part {
        panproto_schema::KeyPart::Path(path) => {
            path.iter().map(edge_name).collect::<Vec<_>>().join("/")
        }
        panproto_schema::KeyPart::Position { within } => {
            format!("position({})", edge_name(within))
        }
    }
}

fn reverse_anchors(lens: &Lens) -> BTreeMap<Name, Vec<Name>> {
    let mut reverse: BTreeMap<Name, Vec<Name>> = BTreeMap::new();
    let mut sources: Vec<Name> = lens.src_schema.vertices.keys().cloned().collect();
    sources.sort();
    for source in sources {
        let image = lens.compiled.vertex_remap.get(&source).unwrap_or(&source);
        if lens.compiled.surviving_verts.contains(image) {
            reverse.entry(image.clone()).or_default().push(source);
        }
    }
    reverse
}

const fn single<T>(values: &[T]) -> Option<&T> {
    match values {
        [only] => Some(only),
        _ => None,
    }
}

fn is_fan_edge(edge: &Edge) -> bool {
    matches!(edge.kind.as_str(), "hyper_parent" | "hyper_label")
}

fn first_put_error(mut errors: Vec<PutDomainError>) -> LensError {
    sort_violations(&mut errors);
    errors.into_iter().next().map_or_else(
        || LensError::ComplementMismatch {
            detail: "graph restoration was not determined".to_owned(),
        },
        |error| LensError::PutDomain(Box::new(error)),
    )
}

fn sort_violations(found: &mut Vec<PutDomainError>) {
    PutDomainError::sort_report(found);
}

fn merge_map<K, V, F>(
    target: &mut BTreeMap<K, V>,
    source: &BTreeMap<K, V>,
    kind: &'static str,
    equal: F,
) -> Result<(), LensError>
where
    K: Ord + Clone + std::fmt::Debug,
    V: Clone,
    F: Fn(&V, &V) -> bool,
{
    for (key, value) in source {
        match target.get(key) {
            None => {
                target.insert(key.clone(), value.clone());
            }
            Some(existing) if equal(existing, value) => {}
            Some(_) => {
                return Err(LensError::ComplementConflict {
                    kind,
                    key: format!("{key:?}"),
                });
            }
        }
    }
    Ok(())
}

fn merge_synth_map<K: Ord + Clone + std::fmt::Debug>(
    target: &mut BTreeMap<K, SynthKey>,
    source: &BTreeMap<K, SynthKey>,
    kind: &'static str,
) -> Result<(), LensError> {
    let mut inverse: BTreeMap<SynthKey, K> = target
        .iter()
        .map(|(id, key)| (key.clone(), id.clone()))
        .collect();
    for (id, key) in source {
        let conflicts = target.get(id).is_some_and(|mine| mine != key)
            || inverse.get(key).is_some_and(|mine| mine != id);
        if conflicts {
            return Err(LensError::ComplementConflict {
                kind,
                key: format!("{id:?} {key:?}"),
            });
        }
        target.insert(id.clone(), key.clone());
        inverse.insert(key.clone(), id.clone());
    }
    Ok(())
}

fn btree_values_equiv(
    a: &BTreeMap<String, panproto_inst::Value>,
    b: &BTreeMap<String, panproto_inst::Value>,
) -> bool {
    let a: HashMap<String, panproto_inst::Value> =
        a.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let b: HashMap<String, panproto_inst::Value> =
        b.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    extra_fields_equiv(&a, &b)
}

fn validate_alignment(
    old: &GInstance,
    new: &GInstance,
    alignment: &Alignment,
) -> Result<(), AlignError> {
    let mut old_nodes = BTreeSet::new();
    for (&new_id, &old_id) in &alignment.nodes {
        let new_node = new.node(new_id).ok_or(AlignError::Missing {
            kind: "new node",
            id: new_id,
        })?;
        let old_node = old.node(old_id).ok_or(AlignError::Missing {
            kind: "old node",
            id: old_id,
        })?;
        if !old_nodes.insert(old_id) {
            return Err(AlignError::NotInjective {
                kind: "node",
                id: old_id,
            });
        }
        let mut rekeyed = new_node.clone();
        rekeyed.id = old_id;
        if !node_equiv(&rekeyed, old_node) {
            return Err(AlignError::ContentMismatch {
                kind: "node",
                id: new_id,
            });
        }
    }
    let mut old_edges = BTreeSet::new();
    for (&new_id, &old_id) in &alignment.edges {
        let new_edge = new.edge(new_id).ok_or(AlignError::Missing {
            kind: "new edge",
            id: new_id.0,
        })?;
        let old_edge = old.edge(old_id).ok_or(AlignError::Missing {
            kind: "old edge",
            id: old_id.0,
        })?;
        if !old_edges.insert(old_id) {
            return Err(AlignError::NotInjective {
                kind: "edge",
                id: old_id.0,
            });
        }
        let endpoints = (
            alignment
                .nodes
                .get(&new_edge.src)
                .copied()
                .unwrap_or(new_edge.src),
            alignment
                .nodes
                .get(&new_edge.tgt)
                .copied()
                .unwrap_or(new_edge.tgt),
        );
        if (old_edge.src, old_edge.tgt) != endpoints
            || old_edge.edge != new_edge.edge
            || old_edge.position != new_edge.position
        {
            return Err(AlignError::ContentMismatch {
                kind: "edge",
                id: new_id.0,
            });
        }
    }
    Ok(())
}

fn rekey(view: &GInstance, alignment: &Alignment) -> Result<GInstance, AlignError> {
    let mut result = GInstance::new();
    let mapped_nodes: BTreeSet<u32> = alignment.nodes.values().copied().collect();
    for node in view.nodes().values() {
        let id = alignment.nodes.get(&node.id).copied().unwrap_or(node.id);
        if id != node.id && view.node(id).is_some() && !alignment.nodes.contains_key(&id) {
            return Err(AlignError::Collision {
                kind: "node",
                from: node.id,
                to: id,
            });
        }
        if result.node(id).is_some() || (!mapped_nodes.contains(&id) && id != node.id) {
            return Err(AlignError::Collision {
                kind: "node",
                from: node.id,
                to: id,
            });
        }
        let mut copy = node.clone();
        copy.id = id;
        let _ = result.insert_node(copy);
    }
    for (id, edge) in view.edges_sorted() {
        let new_id = alignment.edges.get(&id).copied().unwrap_or(id);
        if result.edge(new_id).is_some() {
            return Err(AlignError::Collision {
                kind: "edge",
                from: id.0,
                to: new_id.0,
            });
        }
        let copy = GEdge {
            src: alignment.nodes.get(&edge.src).copied().unwrap_or(edge.src),
            tgt: alignment.nodes.get(&edge.tgt).copied().unwrap_or(edge.tgt),
            edge: edge.edge.clone(),
            position: edge.position,
        };
        result
            .insert_edge(new_id, copy)
            .map_err(|_| AlignError::Collision {
                kind: "edge",
                from: id.0,
                to: new_id.0,
            })?;
    }
    Ok(result)
}

fn bfs_contraction_path(
    source: &GInstance,
    view: &GInstance,
    start: u32,
    target: u32,
) -> Option<Vec<EdgeId>> {
    source.node(start)?;
    source.node(target)?;
    let mut queue = VecDeque::new();
    let mut previous: HashMap<u32, (u32, EdgeId)> = HashMap::new();
    let mut seen = HashSet::from([start]);
    for &edge_id in source.out_edges(start) {
        let edge = source.edge(edge_id)?;
        if view.node(edge.tgt).is_none()
            && source
                .node(edge.tgt)
                .is_some_and(|node| node.shape != panproto_inst::NodeShape::HyperEdge)
            && seen.insert(edge.tgt)
        {
            previous.insert(edge.tgt, (start, edge_id));
            queue.push_back(edge.tgt);
        }
    }
    while let Some(at) = queue.pop_front() {
        for &edge_id in source.out_edges(at) {
            let edge = source.edge(edge_id)?;
            if edge.tgt == target {
                let mut path = Vec::new();
                let mut cursor = at;
                while cursor != start {
                    let (parent, edge) = previous[&cursor];
                    path.push(edge);
                    cursor = parent;
                }
                path.reverse();
                path.push(edge_id);
                return Some(path);
            }
            if view.node(edge.tgt).is_some() {
                continue;
            }
            if source
                .node(edge.tgt)
                .is_some_and(|node| node.shape == panproto_inst::NodeShape::HyperEdge)
            {
                continue;
            }
            if !seen.insert(edge.tgt) {
                continue;
            }
            previous.insert(edge.tgt, (at, edge_id));
            queue.push_back(edge.tgt);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use panproto_inst::identity::{ComplementShape, IdentityCarrier};
    use panproto_inst::{GInstance, GraphComplement, PutDomainError};

    use super::{check_put_domain, get, put};
    use crate::LensError;
    use crate::tests::{identity_lens, three_node_schema};

    /// Graph put with every candidate corrupted, its first integer moved:
    /// the check graph put ends with refuses the source, since get of it
    /// shows another value; unedited and uncorrupted, the source comes
    /// back.
    #[test]
    fn graph_put_ends_with_its_check_under_an_injected_fault() {
        let schema = three_node_schema();
        let lens = identity_lens(&schema);
        let source = GInstance::new()
            .with_node(panproto_inst::Node::new(0, "post:body"))
            .with_node(panproto_inst::Node::new(1, "post:body.text"))
            .with_value(1, panproto_inst::Value::Int(3));
        let (view, complement) = get(&lens, &source).unwrap_or_else(|error| panic!("{error}"));
        let back = put(&lens, &view, &complement).unwrap_or_else(|error| panic!("{error}"));
        assert!(GInstance::identical(&back, &source));
        let corrupted =
            crate::fault::with_graph_fault(crate::fault::faults::moved_graph_integer, || {
                put(&lens, &view, &complement)
            });
        assert!(
            matches!(&corrupted, Err(LensError::PutDomain(violation))
                if matches!(**violation, PutDomainError::ViewNotReproduced { .. })),
            "{corrupted:?}"
        );
    }

    #[test]
    fn a_plan_compilation_failure_is_outside_the_graph_put_domain() {
        let schema = three_node_schema();
        let mut lens = identity_lens(&schema);
        let Some(source_edge) = schema.edges.keys().next().cloned() else {
            panic!("the fixture must contain a schema edge");
        };
        let mut incoherent_image = source_edge.clone();
        incoherent_image.tgt = "missing-target".into();
        lens.compiled
            .edge_remap
            .insert(source_edge, incoherent_image);

        let view = GInstance::new();
        let mut complement = GraphComplement::empty();
        complement.stamp(lens.identity(ComplementShape::Graph), &lens.src_schema);

        let Err(errors) = check_put_domain(&lens, &view, &complement) else {
            panic!("an unexecutable lens must have no admitted graph views");
        };
        assert_eq!(errors.len(), 1);
        assert!(matches!(
            &errors[0],
            PutDomainError::PlanCompilation { detail }
                if detail.contains("incoherent") || detail.contains("missing-target")
        ));

        let Err(error) = put(&lens, &view, &complement) else {
            panic!("put must return the same typed plan-domain refusal");
        };
        assert!(matches!(
            error,
            LensError::PutDomain(error)
                if matches!(*error, PutDomainError::PlanCompilation { .. })
        ));
    }

    #[test]
    fn an_edge_at_a_node_with_no_source_anchor_is_reported_unrepresentable()
    -> Result<(), Box<dyn std::error::Error>> {
        use panproto_inst::{EdgeId, GEdge, Node, ViewRef};
        use panproto_schema::{Edge, Protocol, SchemaBuilder};

        let schema = SchemaBuilder::new(&Protocol::default())
            .vertex("a", "s", None)?
            .vertex("b", "t", None)?
            .edge("a", "b", "p", Some("x"))?
            .build()?;
        let lens = crate::protolens::elementary::drop_sort("t")
            .instantiate_checked(&schema, &Protocol::default())?;
        let (_, complement) = super::get(&lens, &GInstance::new())?;
        let mut view = GInstance::new();
        view.insert_node(Node::new(0, "a"))?;
        view.insert_node(Node::new(1, "b"))?;
        let label = Edge {
            src: "a".into(),
            tgt: "b".into(),
            kind: "p".into(),
            name: Some("x".into()),
        };
        view.insert_edge(EdgeId(0), GEdge::new(0, 1, label))?;
        assert_eq!(
            check_put_domain(&lens, &view, &complement),
            Err(vec![
                PutDomainError::UnrepresentableViewEdge {
                    elem: ViewRef::Edge(EdgeId(0)),
                },
                PutDomainError::AmbiguousReverseAnchor {
                    elem: ViewRef::Node(1),
                    candidates: Vec::new(),
                },
            ])
        );
        assert!(matches!(
            put(&lens, &view, &complement),
            Err(LensError::PutDomain(first))
                if matches!(*first, PutDomainError::UnrepresentableViewEdge { .. })
        ));
        Ok(())
    }
}
