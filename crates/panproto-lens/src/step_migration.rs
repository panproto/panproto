//! The migration that a step of a protolens chain states.
//!
//! A step says what becomes of each vertex and edge through the elementary
//! transforms it consists of, which edges are severed and which data is nested
//! through its complement constructor. Nothing is inferred from the schemas at
//! the two ends.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use panproto_gat::{Name, TheoryTransform};
use panproto_inst::CompiledMigration;
use panproto_schema::{Edge, Protocol, Schema};

use crate::error::LensError;
use crate::protolens::{
    ComplementConstructor, Composition, Protolens, ProtolensChain, SeveredEdges,
    apply_theory_transform_to_schema, join, scope_of, scoped_schema,
};

/// What a step does with each vertex and edge of the schema it is applied to.
///
/// A step keeps a vertex when every elementary transform does, and then under
/// its id, since no elementary transform renames a vertex. It keeps an edge when
/// every one does, under the edge its renames give it. A vertex that one
/// transform removes is not the vertex of that id that a later one adds.
pub struct StepStatement {
    /// The schema the step gives.
    pub target: Schema,
    /// The source vertices that the step keeps.
    vertices: HashSet<Name>,
    /// The source edges that the step keeps, with their images.
    edges: HashMap<Edge, Edge>,
    /// The source edges that the step severs.
    severed: BTreeSet<Edge>,
    /// The edges of the source schema, standing or not.
    source_edges: HashSet<Edge>,
    /// The source edges whose data the step nests, with the vertices it is
    /// nested under, the parent first.
    nested: BTreeMap<Edge, Vec<Name>>,
}

impl StepStatement {
    /// The identity of `schema`.
    fn identity(schema: &Schema) -> Self {
        Self {
            target: schema.clone(),
            vertices: schema.vertices.keys().cloned().collect(),
            edges: schema
                .edges
                .keys()
                .map(|edge| (edge.clone(), edge.clone()))
                .collect(),
            severed: BTreeSet::new(),
            source_edges: schema.edges.keys().cloned().collect(),
            nested: BTreeMap::new(),
        }
    }

    /// What `step` states at `schema`, its source endofunctor the identity.
    ///
    /// # Errors
    ///
    /// The error of evaluating a transform, and with `check`, the refusal of a
    /// part that is not applicable at its running schema.
    pub fn of(
        step: &Protolens,
        schema: &Schema,
        protocol: &Protocol,
        check: bool,
    ) -> Result<Self, LensError> {
        let mut statement = Self::identity(schema);
        statement.follow(step, protocol, check)?;
        Ok(statement)
    }

    /// What a pair of schemas that no transform relates step by step states: the
    /// vertices and edges they share keep their names.
    pub fn between(src: &Schema, tgt: Schema, constructor: &ComplementConstructor) -> Self {
        let mut statement = Self::identity(src);
        statement.drop_data(constructor, src, None);
        statement.target = tgt;
        let target = &statement.target;
        statement
            .vertices
            .retain(|id| target.vertices.contains_key(id));
        statement
            .edges
            .retain(|edge, _| target.edges.contains_key(edge));
        statement
    }

    fn follow(
        &mut self,
        step: &Protolens,
        protocol: &Protocol,
        check: bool,
    ) -> Result<(), LensError> {
        if check {
            step.check_applicability(&self.target).map_err(|reasons| {
                LensError::ProtolensError(format!(
                    "chain not applicable at its running schema: {}",
                    reasons.join("; ")
                ))
            })?;
        }
        if let Composition::Together(parts) = &step.composition {
            return parts
                .iter()
                .try_for_each(|part| self.follow(part, protocol, check));
        }
        let running = self.target.clone();
        self.drop_data(&step.complement_constructor, &running, None);
        let (target, images) = element_images(&step.target.transform, &running, protocol)?;
        self.target = target;
        let Images { vertices, edges } = images;
        self.vertices.retain(|id| vertices.contains(id));
        let kept = &self.vertices;
        self.edges.retain(|_, image| {
            let Some(next) = edges.get(image) else {
                return false;
            };
            image.clone_from(next);
            kept.contains(&image.src) && kept.contains(&image.tgt)
        });
        Ok(())
    }

    /// The source edges that stand at the running schema as one of which `is`
    /// holds.
    fn standing_as(&self, is: impl Fn(&Edge) -> bool) -> Vec<Edge> {
        self.edges
            .iter()
            .filter(|(_, image)| is(image))
            .map(|(edge, _)| edge.clone())
            .collect()
    }

    /// Reads off `constructor`, at the running schema, what is severed and
    /// nested. `scope` is the set of vertices it is confined to.
    fn drop_data(
        &mut self,
        constructor: &ComplementConstructor,
        running: &Schema,
        scope: Option<&HashSet<Name>>,
    ) {
        let in_scope = |vertex: &Name| scope.is_none_or(|scope| scope.contains(vertex));
        match constructor {
            ComplementConstructor::SeveredSortData { sort, edges } => {
                let severed = match edges {
                    SeveredEdges::All => {
                        let removed: HashSet<&Name> = running
                            .vertices
                            .iter()
                            .filter(|(id, vertex)| {
                                in_scope(id) && (*id == sort || vertex.kind == *sort)
                            })
                            .map(|(id, _)| id)
                            .collect();
                        self.standing_as(|edge| removed.contains(&edge.tgt))
                    }
                    // Named edges of the source, which an earlier step may
                    // have dropped already.
                    SeveredEdges::These(these) => these
                        .iter()
                        .filter(|edge| self.source_edges.contains(*edge))
                        .cloned()
                        .collect(),
                };
                self.severed.extend(severed);
            }
            ComplementConstructor::DroppedEdge {
                src,
                tgt,
                edge_name,
                edge_kind,
                through,
            } if !through.is_empty() => {
                for (edge, path) in &mut self.nested {
                    lengthen(path, (&edge.src, &edge.tgt), (src, tgt), through);
                }
                let nested = self.standing_as(|edge| {
                    edge.src == *src
                        && edge.tgt == *tgt
                        && edge.name == *edge_name
                        && (edge_kind.is_empty() || edge.kind == *edge_kind)
                });
                for edge in nested {
                    self.nested.insert(edge, through.clone());
                }
            }
            ComplementConstructor::Composite(parts) => {
                for part in parts {
                    self.drop_data(part, running, scope);
                }
            }
            ComplementConstructor::Scoped { focus, inner } => {
                let scope = scope_of(running, focus, scope);
                self.drop_data(inner, running, Some(&scope));
            }
            _ => {}
        }
    }

    /// The migration from `src` that the statement describes.
    ///
    /// Every source vertex and edge has the image stated. Of the severed edges
    /// the migration severs those that decide something, and none of them has an
    /// image. An edge that the step drops between two vertices that stay is
    /// severed where the target has an edge between them: the rules for an edge
    /// without an image would find it.
    ///
    /// # Errors
    ///
    /// [`LensError::ProtolensError`] where the data of an edge is nested while
    /// another edge stays between the same vertices, since expansions are by
    /// pair of vertices.
    pub fn migration(&self, src: &Schema) -> Result<CompiledMigration, LensError> {
        let tgt = &self.target;
        let mut edge_remap: HashMap<Edge, Edge> = HashMap::new();
        let mut surviving_edges: HashSet<Edge> = HashSet::new();
        for (edge, image) in &self.edges {
            if self.severed.contains(edge) {
                continue;
            }
            surviving_edges.insert(edge.clone());
            // A renamed edge survives under another name. Recording both keeps
            // the rename visible to what reasons about the migration.
            surviving_edges.insert(image.clone());
            if edge != image {
                edge_remap.insert(edge.clone(), image.clone());
            }
        }

        let mut expansion_path: HashMap<(Name, Name), Vec<Name>> = HashMap::new();
        for (edge, through) in &self.nested {
            let (parent, child) = (&edge.src, &edge.tgt);
            let mut path = vec![parent];
            path.extend(through.iter());
            path.push(child);
            let stands = !self.edges.contains_key(edge)
                && self.vertices.contains(parent)
                && self.vertices.contains(child)
                && path
                    .windows(2)
                    .all(|hop| !tgt.edges_between(hop[0], hop[1]).is_empty());
            if !stands {
                continue;
            }
            if !tgt.edges_between(parent, child).is_empty() {
                return Err(LensError::ProtolensError(format!(
                    "the data of the edge from `{parent}` to `{child}` cannot be nested while \
                     another edge between them stays"
                )));
            }
            expansion_path.insert((parent.clone(), child.clone()), through.clone());
        }

        let mut migration = CompiledMigration {
            surviving_verts: self.vertices.clone(),
            surviving_edges,
            edge_remap,
            resolver: unique_edges(tgt, &self.vertices),
            expansion_path,
            ..CompiledMigration::default()
        };
        let unkept_between_kept = |edge: &&Edge| {
            !self.edges.contains_key(*edge)
                && self.vertices.contains(&edge.src)
                && self.vertices.contains(&edge.tgt)
        };
        let cut: BTreeSet<Edge> = src
            .edges
            .keys()
            .filter(unkept_between_kept)
            .filter(|edge| {
                let pair = (edge.src.clone(), edge.tgt.clone());
                !tgt.edges_between(&edge.src, &edge.tgt).is_empty()
                    || (migration.expansion_path.contains_key(&pair)
                        && !self.nested.contains_key(*edge))
            })
            .cloned()
            .collect();
        migration.severed = deciding_severed_edges(src, &self.vertices, &self.severed);
        migration.severed.extend(cut);
        Ok(migration)
    }
}

/// `path`, from the first to the second of `ends`, with `through` inserted
/// wherever it runs directly along `pair`.
fn lengthen(path: &mut Vec<Name>, ends: (&Name, &Name), pair: (&Name, &Name), through: &[Name]) {
    let mut stations = vec![ends.0.clone()];
    stations.append(path);
    stations.push(ends.1.clone());
    let mut longer = Vec::with_capacity(stations.len() + through.len());
    for hop in stations.windows(2) {
        longer.push(hop[0].clone());
        if hop[0] == *pair.0 && hop[1] == *pair.1 {
            longer.extend(through.iter().cloned());
        }
    }
    path.extend(longer.into_iter().skip(1));
}

/// The only edge of `tgt` between each pair of the vertices. A generated
/// resolver must not choose one of several parallel edges.
fn unique_edges(tgt: &Schema, vertices: &HashSet<Name>) -> HashMap<(Name, Name), Edge> {
    let mut candidates: HashMap<(Name, Name), Option<Edge>> = HashMap::new();
    for edge in tgt.edges.keys() {
        if vertices.contains(&edge.src) && vertices.contains(&edge.tgt) {
            candidates
                .entry((edge.src.clone(), edge.tgt.clone()))
                .and_modify(|candidate| *candidate = None)
                .or_insert_with(|| Some(edge.clone()));
        }
    }
    candidates
        .into_iter()
        .filter_map(|(pair, candidate)| candidate.map(|edge| (pair, edge)))
        .collect()
}

/// What a transform does with the vertices and edges of a schema.
struct Images {
    vertices: HashSet<Name>,
    edges: HashMap<Edge, Edge>,
}

/// The target schema of a transform, and the images of the elements of
/// `schema`. Every elementary transform is evaluated once.
fn element_images(
    transform: &TheoryTransform,
    schema: &Schema,
    protocol: &Protocol,
) -> Result<(Schema, Images), LensError> {
    match transform {
        TheoryTransform::Compose(first, second) => {
            let (middle, one) = element_images(first, schema, protocol)?;
            let (target, two) = element_images(second, &middle, protocol)?;
            let vertices: HashSet<Name> = one
                .vertices
                .into_iter()
                .filter(|id| two.vertices.contains(id))
                .collect();
            let edges = one
                .edges
                .into_iter()
                .filter_map(|(edge, image)| Some((edge, two.edges.get(&image)?.clone())))
                .filter(|(_, image)| vertices.contains(&image.src) && vertices.contains(&image.tgt))
                .collect();
            Ok((target, Images { vertices, edges }))
        }
        TheoryTransform::ScopedTransform { focus, inner } => {
            let scope = scope_of(schema, &Name::from(&**focus), None);
            let sub = scoped_schema(schema, &scope);
            let (inner_target, inner_images) = element_images(inner, &sub, protocol)?;
            let target = crate::protolens::replace_scope(schema, &scope, inner_target, protocol)?;
            let vertices: HashSet<Name> = schema
                .vertices
                .keys()
                .filter(|id| {
                    if scope.contains(*id) {
                        inner_images.vertices.contains(*id)
                    } else {
                        target.vertices.contains_key(*id)
                    }
                })
                .cloned()
                .collect();
            let edges = schema
                .edges
                .keys()
                .filter_map(|edge| {
                    let image = if sub.edges.contains_key(edge) {
                        inner_images.edges.get(edge)?.clone()
                    } else {
                        edge.clone()
                    };
                    (target.edges.contains_key(&image)
                        && vertices.contains(&image.src)
                        && vertices.contains(&image.tgt))
                    .then(|| (edge.clone(), image))
                })
                .collect();
            Ok((target, Images { vertices, edges }))
        }
        transform => {
            let target = apply_theory_transform_to_schema(transform, schema, protocol)?;
            let vertices: HashSet<Name> = schema
                .vertices
                .keys()
                .filter(|id| target.vertices.contains_key(*id))
                .cloned()
                .collect();
            let edges = schema
                .edges
                .keys()
                .map(|edge| (edge.clone(), renamed_edge(transform, edge, schema)))
                .filter(|(_, image)| {
                    target.edges.contains_key(image)
                        && vertices.contains(&image.src)
                        && vertices.contains(&image.tgt)
                })
                .collect();
            Ok((target, Images { vertices, edges }))
        }
    }
}

/// The name an elementary transform gives `edge`, an edge of `schema`, if it
/// keeps it.
fn renamed_edge(transform: &TheoryTransform, edge: &Edge, schema: &Schema) -> Edge {
    match transform {
        TheoryTransform::RenameEdgeName {
            src_sort,
            tgt_sort,
            old_name,
            new_name,
        } => {
            let mut renamed = edge.clone();
            if *edge.src == **src_sort
                && *edge.tgt == **tgt_sort
                && edge.name.as_deref() == Some(&**old_name)
            {
                renamed.name = Some(Name::from(&**new_name));
            }
            if renamed != *edge && schema.edges.contains_key(&renamed) {
                edge.clone()
            } else {
                renamed
            }
        }
        TheoryTransform::RenameOp { old, new } => renamed_kind(edge, old, new),
        // A morphism renames all of its operations at once, so a swap is a
        // swap: an edge takes the image of its own kind and no other.
        TheoryTransform::Pullback(morphism) => morphism
            .op_map
            .iter()
            .find(|(old, _)| ***old == *edge.kind)
            .and_then(|(old, assignment)| Some((old, assignment.as_op()?)))
            .map_or_else(|| edge.clone(), |(old, new)| renamed_kind(edge, old, new)),
        _ => edge.clone(),
    }
}

fn renamed_kind(edge: &Edge, old: &str, new: &str) -> Edge {
    let mut renamed = edge.clone();
    if *edge.kind == *old {
        renamed.kind = Name::from(new);
    }
    renamed
}

/// The severed edges that decide something: those into a vertex that stays, and
/// those on a walk between two vertices that stay whose inner vertices do not.
/// Severing any other edge into a dropped vertex changes no view.
fn deciding_severed_edges(
    src: &Schema,
    vertices: &HashSet<Name>,
    severed: &BTreeSet<Edge>,
) -> BTreeSet<Edge> {
    if severed.is_empty() {
        return BTreeSet::new();
    }
    // The dropped vertices that a kept vertex reaches through dropped ones
    // (forward), and those that reach one.
    let reached = |forward: bool| {
        let mut reached: HashSet<Name> = HashSet::new();
        let mut pending: Vec<Name> = vertices.iter().cloned().collect();
        while let Some(vertex) = pending.pop() {
            let next: Vec<Name> = if forward {
                src.outgoing_edges(&vertex)
                    .iter()
                    .map(|e| e.tgt.clone())
                    .collect()
            } else {
                src.incoming_edges(&vertex)
                    .iter()
                    .map(|e| e.src.clone())
                    .collect()
            };
            for far in next {
                if !vertices.contains(&far) && reached.insert(far.clone()) {
                    pending.push(far);
                }
            }
        }
        reached
    };
    let (from_kept, to_kept) = (reached(true), reached(false));
    severed
        .iter()
        .filter(|edge| {
            vertices.contains(&edge.tgt)
                || ((vertices.contains(&edge.src) || from_kept.contains(&edge.src))
                    && to_kept.contains(&edge.tgt))
        })
        .cloned()
        .collect()
}

/// `chain` with what its steps say of the elements they drop and add together:
/// an edge dropped between two vertices that the target joins only through
/// added ones is nested along that path, and the edges into dropped vertices
/// are severed as [`sever_unresolved_drops`] says.
///
/// This reads the steps of a difference of schemas, which do not say where the
/// data of a dropped edge goes.
///
/// # Errors
///
/// The errors of evaluating the chain's transforms at `src`.
pub fn state_dropped_data(
    mut chain: ProtolensChain,
    src: &Schema,
    protocol: &Protocol,
) -> Result<ProtolensChain, LensError> {
    let mut running = src.clone();
    let mut schemas = vec![running.clone()];
    for step in &chain.steps {
        running = apply_theory_transform_to_schema(&step.target.transform, &running, protocol)?;
        schemas.push(running.clone());
    }
    let mut paths: Vec<_> = compute_expansion_paths(src, &running).into_iter().collect();
    paths.sort();
    for ((parent, child), through) in paths {
        // The step after which no edge joins the pair.
        let Some(step) = schemas.windows(2).rposition(|pair| {
            !pair[0].edges_between(&parent, &child).is_empty()
                && pair[1].edges_between(&parent, &child).is_empty()
        }) else {
            continue;
        };
        // Of several edges between the pair, none says which is nested.
        let [edge] = src.edges_between(&parent, &child) else {
            continue;
        };
        let edge = edge.clone();
        let constructor = &mut chain.steps[step].complement_constructor;
        let nested = ComplementConstructor::DroppedEdge {
            src: parent,
            tgt: child,
            edge_name: edge.name,
            edge_kind: edge.kind,
            through,
        };
        *constructor = match std::mem::replace(constructor, ComplementConstructor::Empty) {
            ComplementConstructor::DroppedEdge { .. } => nested,
            other => ComplementConstructor::Composite(vec![other, nested]),
        };
    }
    sever_unresolved_drops(chain, src, protocol).map(ProtolensChain::joined)
}

/// `chain` with the edges into the vertices it drops severed, exactly where no
/// contraction through them resolves in its target.
///
/// A vertex that the chain drops leaves what lies below it to contraction. An
/// edge into it lies on the walks of some contraction pairs; when the target
/// determines an edge for none of them, contraction along the edge refuses
/// every instance it runs on, and the edge is severed instead. Where the target
/// determines one, as after a hoist, the chain contracts.
///
/// # Errors
///
/// The errors of evaluating the chain's transforms at `src`.
fn sever_unresolved_drops(
    mut chain: ProtolensChain,
    src: &Schema,
    protocol: &Protocol,
) -> Result<ProtolensChain, LensError> {
    let drops = |step: &Protolens| {
        matches!(
            step.complement_constructor,
            ComplementConstructor::DroppedSortData { .. }
        )
    };
    if !chain.steps.iter().any(drops) {
        return Ok(chain);
    }
    let parts: Vec<&Protolens> = chain.steps.iter().collect();
    let statement = StepStatement::of(&join(&parts), src, protocol, false)?;
    let (tgt, migration) = (&statement.target, statement.migration(src)?);
    let Ok(plan) = panproto_inst::ContractionPlan::compile(src, tgt, &migration) else {
        return Ok(chain);
    };
    let mut through: BTreeSet<&Edge> = BTreeSet::new();
    let mut resolved: BTreeSet<&Edge> = BTreeSet::new();
    for pair in plan.pairs.values() {
        through.extend(&pair.region);
        if !matches!(
            pair.resolution,
            panproto_inst::PairResolution::Unresolved(_)
        ) {
            resolved.extend(&pair.region);
        }
    }
    let removed = |vertex: &Name| !migration.surviving_verts.contains(vertex);
    let severed: Vec<Edge> = through
        .difference(&resolved)
        .filter(|edge| removed(&edge.tgt))
        .map(|edge| (*edge).clone())
        .collect();
    if severed.is_empty() {
        return Ok(chain);
    }
    let first = chain.steps.iter().position(drops).unwrap_or_default();
    let mut by_step: BTreeMap<usize, Vec<Edge>> = BTreeMap::new();
    for edge in severed {
        let step = chain
            .steps
            .iter()
            .position(|step| {
                matches!(
                    &step.complement_constructor,
                    ComplementConstructor::DroppedSortData { sort } if *sort == edge.tgt
                )
            })
            .unwrap_or(first);
        by_step.entry(step).or_default().push(edge);
    }
    for (step, edges) in by_step {
        if let ComplementConstructor::DroppedSortData { sort } =
            chain.steps[step].complement_constructor.clone()
        {
            chain.steps[step].complement_constructor = ComplementConstructor::SeveredSortData {
                sort,
                edges: SeveredEdges::These(edges),
            };
        }
    }
    Ok(chain)
}

/// Detect `(src_parent, src_child)` pairs that had a direct arc in the
/// source schema but only a multi-hop path in the target, and record the
/// sequence of intermediate target anchor ids to insert during forward
/// evaluation.
///
/// The algorithm:
///
/// 1. Collect vertex ids that exist in `tgt` but not `src` (the "new"
///    intermediates introduced by nest-style transforms).
/// 2. For every `(u, v)` pair such that `src` has an edge `u -> v` that
///    no longer exists in `tgt`, BFS outward from `u` in `tgt`, walking
///    only through new intermediates, until `v` is reached.
/// 3. Record the intermediate path (endpoints excluded) in
///    `expansion_path[(u, v)]`.
fn compute_expansion_paths(src: &Schema, tgt: &Schema) -> HashMap<(Name, Name), Vec<Name>> {
    let mut paths: HashMap<(Name, Name), Vec<Name>> = HashMap::new();

    // Vertices added by the migration (present in tgt but not src).
    // These are the only vertices we'll route through when synthesizing
    // an expansion path; otherwise we'd pick up pre-existing paths that
    // were never meant as nest intermediates.
    let new_in_tgt: HashSet<Name> = tgt
        .vertices
        .keys()
        .filter(|v| !src.vertices.contains_key(*v))
        .cloned()
        .collect();

    if new_in_tgt.is_empty() {
        return paths;
    }

    // Source vertex pairs that had a direct arc.
    let mut src_pairs: HashSet<(Name, Name)> = HashSet::new();
    for edge in src.edges.keys() {
        src_pairs.insert((edge.src.clone(), edge.tgt.clone()));
    }

    // Target vertex pairs that still have a direct arc.
    let mut tgt_pairs: HashSet<(Name, Name)> = HashSet::new();
    for edge in tgt.edges.keys() {
        tgt_pairs.insert((edge.src.clone(), edge.tgt.clone()));
    }

    for (src_v, tgt_v) in src_pairs {
        // Only consider pairs that survived as vertices in tgt (otherwise
        // the arc has nothing to expand into).
        if !tgt.vertices.contains_key(&src_v) || !tgt.vertices.contains_key(&tgt_v) {
            continue;
        }
        // If the direct arc still exists in tgt, no expansion is needed.
        if tgt_pairs.contains(&(src_v.clone(), tgt_v.clone())) {
            continue;
        }
        // BFS from `src_v` to `tgt_v` in tgt, restricted to interior hops
        // through new-in-tgt intermediates.
        if let Some(intermediates) = bfs_through_new(tgt, &src_v, &tgt_v, &new_in_tgt) {
            paths.insert((src_v, tgt_v), intermediates);
        }
    }

    paths
}

/// BFS in `tgt` from `start` to `end`, allowing interior hops only
/// through vertices in `new_verts`. Returns the interior of the path
/// (start and end excluded). Returns `None` if no such path exists or
/// if the only path is a direct arc (in which case no expansion is
/// needed and the caller handles it via `resolve_edge`).
fn bfs_through_new(
    tgt: &Schema,
    start: &Name,
    end: &Name,
    new_verts: &HashSet<Name>,
) -> Option<Vec<Name>> {
    use std::collections::VecDeque;

    let mut prev: HashMap<Name, Name> = HashMap::new();
    let mut visited: HashSet<Name> = HashSet::new();
    let mut queue: VecDeque<Name> = VecDeque::new();
    visited.insert(start.clone());
    queue.push_back(start.clone());

    while let Some(v) = queue.pop_front() {
        if v == *end {
            // Reconstruct the interior by walking `prev` backwards.
            let mut interior: Vec<Name> = Vec::new();
            let mut cursor = v;
            while let Some(p) = prev.get(&cursor) {
                if *p == *start {
                    break;
                }
                interior.push(p.clone());
                cursor = p.clone();
            }
            interior.reverse();
            return if interior.is_empty() {
                // No interior: the only path is a direct arc, which
                // resolve_edge already handles.
                None
            } else {
                Some(interior)
            };
        }
        if let Some(out_edges) = tgt.outgoing.get(&v) {
            for edge in out_edges {
                let next = &edge.tgt;
                if visited.contains(next) {
                    continue;
                }
                // The terminal step must land on `end`. Interior hops
                // must go through vertices newly added in tgt.
                let interior_ok = *next == *end || new_verts.contains(next);
                if !interior_ok {
                    continue;
                }
                visited.insert(next.clone());
                prev.insert(next.clone(), v.clone());
                queue.push_back(next.clone());
            }
        }
    }
    None
}
