//! The structural part of a composite: vertices, edges, severed edges and
//! contraction resolutions, read off the two plans.
//!
//! Fix migrations `m1` from `S` to `T` and `m2` from `T` to `U` with no
//! expansion and no conditional survival. A vertex of `S` is *kept* when `m1`
//! keeps it and `m2` keeps its image, *passed* when `m1` keeps it and `m2`
//! drops its image, and *inner* when `m1` drops it. `get` along the two
//! migrations in sequence joins the kept nodes of an instance in three ways:
//! along an edge both migrations keep, along a contraction of `m1` whose label
//! `m2` keeps, and along a contraction of `m2`, which runs through passed
//! nodes over *segments*: edges that `m1` keeps, and contractions of `m1`.
//! Such a segment is *killed* when `m2` severs its label, or drops it between
//! two vertices it keeps.

use std::collections::{BTreeMap, BTreeSet};

use panproto_gat::Name;
use panproto_inst::{CompiledMigration, EdgeFate, PairResolution, RestrictPlan};
use panproto_schema::{Edge, Schema};

use crate::error::{ComposeRefusal, ComposeStage};

/// One migration between its schemas, with its plan.
pub struct Stage<'a> {
    pub src: &'a Schema,
    pub tgt: &'a Schema,
    pub compiled: &'a CompiledMigration,
    pub plan: &'a RestrictPlan,
}

impl Stage<'_> {
    /// The image of a source vertex, when it survives.
    pub fn vertex(&self, vertex: &Name) -> Option<&Name> {
        let image = self
            .compiled
            .vertex_remap
            .get_key_value(vertex)
            .map(|(_, image)| image)
            .or_else(|| self.compiled.surviving_verts.get(vertex))?;
        self.compiled.surviving_verts.get(image)
    }
}

/// The structure of the composite.
#[derive(Debug, Default)]
pub struct Structure {
    /// Every kept vertex with its final image.
    pub vertices: BTreeMap<Name, Name>,
    /// Every edge both migrations keep, with its final image.
    pub edges: BTreeMap<Edge, Edge>,
    /// The severed edges.
    pub severed: BTreeSet<Edge>,
    /// The label of each contracted pair of final anchors.
    pub resolver: BTreeMap<(Name, Name), Edge>,
    /// The vertices the first migration keeps below an arc that the second
    /// removes: a tree loses such a subtree, and the first migration has run
    /// on it.
    pub below_cuts: BTreeSet<Name>,
}

/// What a segment of a contraction of the second migration runs along.
enum Along {
    /// A source edge that the first migration keeps.
    Edge(Edge),
    /// A pair of source vertices that the first migration contracts.
    Pair,
}

/// A segment from one vertex that `m1` keeps to another, which is not killed.
struct Segment {
    from: Name,
    to: Name,
    label: Edge,
    along: Along,
}

/// What a contraction resolves to in the composite.
#[derive(Clone, PartialEq, Eq)]
enum Resolution {
    Label(Edge),
    Unresolved,
}

/// The structure of the composite of two stages.
pub fn compose_structure(
    first: &Stage<'_>,
    second: &Stage<'_>,
) -> Result<Structure, ComposeRefusal> {
    for (stage, which) in [(first, ComposeStage::First), (second, ComposeStage::Second)] {
        refuse_expansions(stage, which)?;
    }
    Composition {
        first,
        second,
        out: Structure::default(),
        pairs: BTreeMap::new(),
        killed: BTreeSet::new(),
        segments: Vec::new(),
    }
    .run()
}

/// Refuse a stage that expands a path or keeps a vertex conditionally.
fn refuse_expansions(stage: &Stage<'_>, which: ComposeStage) -> Result<(), ComposeRefusal> {
    let expansion = |a: &Name, b: &Name| ComposeRefusal::Expansion {
        stage: which,
        src: a.to_string(),
        tgt: b.to_string(),
    };
    if let Some((a, b)) = stage.compiled.expansion_path.keys().min() {
        return Err(expansion(a, b));
    }
    if let Some(vertex) = stage.compiled.conditional_survival.keys().min() {
        return Err(ComposeRefusal::ConditionalSurvival {
            stage: which,
            vertex: vertex.to_string(),
        });
    }
    Ok(())
}

/// The arcs two migrations put below one kept vertex, by the final edge each
/// lands on: the source edge and the middle edge it counts under, and whether
/// the middle edge leaves that vertex.
type Landings<'l> = BTreeMap<Edge, BTreeSet<(&'l Edge, &'l Edge, bool)>>;

struct Composition<'s, 'a> {
    first: &'s Stage<'a>,
    second: &'s Stage<'a>,
    out: Structure,
    /// The contraction pairs of the first migration that are not killed, each
    /// with its label, or none when it is unresolved.
    pairs: BTreeMap<(Name, Name), Option<Edge>>,
    /// The contraction pairs of the first migration that are killed.
    killed: BTreeSet<(Name, Name)>,
    /// The segments with at least one passed end.
    segments: Vec<Segment>,
}

impl Composition<'_, '_> {
    fn run(mut self) -> Result<Structure, ComposeRefusal> {
        self.vertices()?;
        self.edges();
        self.pairs()?;
        self.find_below_cuts();
        self.refuse_unresolved_below_cuts()?;
        let live = self.live_edges();
        self.cut_killed_pairs(&live)?;
        let through = self.contractions_through_passed();
        self.resolutions(&through)?;
        self.sibling_order(&through)?;
        self.merged_fields(&through)?;
        self.merged_columns()?;
        Ok(self.out)
    }

    /// Whether the first migration keeps the vertex.
    fn first_keeps(&self, vertex: &Name) -> bool {
        self.first.vertex(vertex).is_some()
    }

    /// Whether the vertex is kept.
    fn kept(&self, vertex: &Name) -> bool {
        self.out.vertices.contains_key(vertex)
    }

    /// Whether the vertex is passed.
    fn passed(&self, vertex: &Name) -> bool {
        self.first_keeps(vertex) && !self.kept(vertex)
    }

    fn vertices(&mut self) -> Result<(), ComposeRefusal> {
        let sources: BTreeSet<&Name> = self.first.src.vertices.keys().collect();
        for &vertex in &sources {
            if let Some(image) = self
                .first
                .vertex(vertex)
                .and_then(|v| self.second.vertex(v))
            {
                self.out.vertices.insert(vertex.clone(), image.clone());
            }
        }
        let images: BTreeSet<&Name> = self.out.vertices.values().collect();
        let resurrected = sources
            .into_iter()
            .find(|v| !self.out.vertices.contains_key(*v) && images.contains(v));
        resurrected.map_or(Ok(()), |vertex| {
            Err(ComposeRefusal::DroppedVertexNamesAnImage {
                vertex: vertex.to_string(),
            })
        })
    }

    /// Whether the second migration removes the elements of `label`, an edge
    /// of the middle schema, without dropping an end of them.
    fn kills(&self, label: &Edge) -> bool {
        self.second.compiled.severed.contains(label)
            || (self.second.vertex(&label.src).is_some()
                && self.second.vertex(&label.tgt).is_some()
                && self.second.plan.edge_image.fate(label) == Some(&EdgeFate::Drop))
    }

    /// Decide every source edge: an image, severed, or a segment.
    fn edges(&mut self) {
        for edge in self.first.src.edges.keys() {
            if self.first.compiled.severed.contains(edge) {
                self.out.severed.insert(edge.clone());
                continue;
            }
            if !(self.first_keeps(&edge.src) && self.first_keeps(&edge.tgt)) {
                continue;
            }
            let Some(EdgeFate::Keep(label)) = self.first.plan.edge_image.fate(edge) else {
                self.out.severed.insert(edge.clone());
                continue;
            };
            if self.kills(label) {
                self.out.severed.insert(edge.clone());
            } else if self.kept(&edge.src) && self.kept(&edge.tgt) {
                if let Some(EdgeFate::Keep(image)) = self.second.plan.edge_image.fate(label) {
                    self.out.edges.insert(edge.clone(), image.clone());
                }
            } else {
                self.segments.push(Segment {
                    from: edge.src.clone(),
                    to: edge.tgt.clone(),
                    label: label.clone(),
                    along: Along::Edge(edge.clone()),
                });
            }
        }
    }

    /// Decide every contraction pair of the first migration.
    fn pairs(&mut self) -> Result<(), ComposeRefusal> {
        for ((a, b), pair) in &self.first.plan.contraction.pairs {
            let both_kept = self.kept(a) && self.kept(b);
            match &pair.resolution {
                PairResolution::Label(label) if self.kills(label) => {
                    self.killed.insert((a.clone(), b.clone()));
                }
                PairResolution::Label(label) => {
                    if !both_kept {
                        self.segments.push(Segment {
                            from: a.clone(),
                            to: b.clone(),
                            label: label.clone(),
                            along: Along::Pair,
                        });
                    }
                    self.pairs
                        .insert((a.clone(), b.clone()), Some(label.clone()));
                }
                _ if both_kept => {
                    self.pairs.insert((a.clone(), b.clone()), None);
                }
                _ => {
                    return Err(ComposeRefusal::UnresolvedBeforeDrop {
                        src: a.to_string(),
                        tgt: b.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Find the vertices below the arcs that the second migration removes.
    fn find_below_cuts(&mut self) {
        // The arcs of trees that the first migration leaves, between vertices
        // it keeps, with whether the second removes them.
        let mut arcs: Vec<(&Name, &Name, bool)> = Vec::new();
        for (edge, fate) in &self.first.plan.edge_image.fates {
            if let EdgeFate::Keep(label) = fate {
                arcs.push((&edge.src, &edge.tgt, self.kills(label)));
            }
        }
        for pair in self.first.plan.contraction.pairs.keys() {
            arcs.push((&pair.0, &pair.1, self.killed.contains(pair)));
        }
        let closure = |start: BTreeSet<Name>| {
            let mut reached = start;
            loop {
                let next: Vec<Name> = arcs
                    .iter()
                    .filter(|(from, to, _)| reached.contains(*from) && !reached.contains(*to))
                    .map(|(_, to, _)| (*to).clone())
                    .collect();
                if next.is_empty() {
                    return reached;
                }
                reached.extend(next);
            }
        };
        // A tree that the second migration accepts has a kept root.
        let from_kept = closure(self.out.vertices.keys().cloned().collect());
        let below = arcs
            .iter()
            .filter(|(from, _, cut)| *cut && from_kept.contains(*from))
            .map(|(_, to, _)| (*to).clone())
            .collect();
        self.out.below_cuts = closure(below);
    }

    /// Refuse a contraction that the first migration does not resolve below an
    /// arc that the second removes: the first refuses a tree that realizes it
    /// there, and one migration prunes the subtree.
    fn refuse_unresolved_below_cuts(&self) -> Result<(), ComposeRefusal> {
        self.pairs
            .iter()
            .find(|((a, _), label)| label.is_none() && self.out.below_cuts.contains(a))
            .map_or(Ok(()), |((a, b), _)| {
                Err(ComposeRefusal::UnresolvedBeforeDrop {
                    src: a.to_string(),
                    tgt: b.to_string(),
                })
            })
    }

    /// The passed vertices that segments reach from the kept vertices
    /// (`forward`) or along which they reach them.
    fn passed_reached(&self, forward: bool) -> BTreeSet<&Name> {
        let mut reached: BTreeSet<&Name> = BTreeSet::new();
        loop {
            let before = reached.len();
            for segment in &self.segments {
                let (near, far) = if forward {
                    (&segment.from, &segment.to)
                } else {
                    (&segment.to, &segment.from)
                };
                if self.passed(far) && (self.kept(near) || reached.contains(near)) {
                    reached.insert(far);
                }
            }
            if reached.len() == before {
                return reached;
            }
        }
    }

    /// The region of a contraction pair of the first migration.
    fn region(&self, pair: &(Name, Name)) -> Option<&BTreeSet<Edge>> {
        self.first
            .plan
            .contraction
            .pairs
            .get(pair)
            .map(|planned| &planned.region)
    }

    /// The source edges on a walk that the two migrations contract in
    /// sequence, or refuse to contract.
    fn live_edges(&self) -> BTreeSet<Edge> {
        let from_kept = self.passed_reached(true);
        let to_kept = self.passed_reached(false);
        let mut live = BTreeSet::new();
        let mut keep_region = |pair: &(Name, Name)| {
            live.extend(self.region(pair).into_iter().flatten().cloned());
        };
        for pair in self.pairs.keys() {
            if self.kept(&pair.0) && self.kept(&pair.1) {
                keep_region(pair);
            }
        }
        let mut direct = Vec::new();
        for segment in &self.segments {
            let useful = (self.kept(&segment.from) || from_kept.contains(&segment.from))
                && (self.kept(&segment.to) || to_kept.contains(&segment.to));
            if useful {
                match &segment.along {
                    Along::Edge(edge) => direct.push(edge.clone()),
                    Along::Pair => keep_region(&(segment.from.clone(), segment.to.clone())),
                }
            }
        }
        live.extend(direct);
        live
    }

    /// Sever the edges that lie on killed contractions and on no live walk,
    /// and refuse a killed contraction that this leaves a walk of.
    fn cut_killed_pairs(&mut self, live: &BTreeSet<Edge>) -> Result<(), ComposeRefusal> {
        let mut cut = BTreeSet::new();
        for pair in &self.killed {
            let Some(region) = self.region(pair) else {
                continue;
            };
            if self.inner_walk_within(pair, live) {
                return Err(ComposeRefusal::SeveredContraction {
                    src: pair.0.to_string(),
                    tgt: pair.1.to_string(),
                });
            }
            cut.extend(region.difference(live).cloned());
        }
        self.out.severed.extend(cut);
        Ok(())
    }

    /// Whether some walk from `pair.0` to `pair.1` through at least one inner
    /// vertex, and only inner vertices between, has all its edges in `edges`.
    fn inner_walk_within(&self, pair: &(Name, Name), edges: &BTreeSet<Edge>) -> bool {
        let inner = |v: &Name| !self.first_keeps(v);
        let mut reached: BTreeSet<&Name> = edges
            .iter()
            .filter(|e| e.src == pair.0 && inner(&e.tgt))
            .map(|e| &e.tgt)
            .collect();
        loop {
            let next: Vec<&Name> = edges
                .iter()
                .filter(|e| reached.contains(&e.src) && inner(&e.tgt))
                .map(|e| &e.tgt)
                .filter(|v| !reached.contains(v))
                .collect();
            if next.is_empty() {
                break;
            }
            reached.extend(next);
        }
        edges
            .iter()
            .any(|e| reached.contains(&e.src) && e.tgt == pair.1)
    }

    /// The pairs of kept vertices that the second migration contracts, each
    /// with the segments that enter its end.
    fn contractions_through_passed(&self) -> BTreeMap<(Name, Name), Vec<usize>> {
        let mut through: BTreeMap<(Name, Name), Vec<usize>> = BTreeMap::new();
        for a in self.out.vertices.keys() {
            let mut reached: BTreeSet<&Name> = BTreeSet::from([a]);
            loop {
                let before = reached.len();
                for segment in &self.segments {
                    if reached.contains(&segment.from) && self.passed(&segment.to) {
                        reached.insert(&segment.to);
                    }
                }
                if reached.len() == before {
                    break;
                }
            }
            for (index, segment) in self.segments.iter().enumerate() {
                if self.passed(&segment.from)
                    && reached.contains(&segment.from)
                    && self.kept(&segment.to)
                {
                    through
                        .entry((a.clone(), segment.to.clone()))
                        .or_default()
                        .push(index);
                }
            }
        }
        through
    }

    /// The label the second migration contracts the images of a kept pair to.
    fn second_resolution(&self, pair: &(Name, Name)) -> Resolution {
        let label = self
            .first
            .vertex(&pair.0)
            .zip(self.first.vertex(&pair.1))
            .and_then(|(a, b)| self.second.plan.contraction.pair(a, b))
            .map(|planned| &planned.resolution);
        match label {
            Some(PairResolution::Label(label)) => Resolution::Label(label.clone()),
            _ => Resolution::Unresolved,
        }
    }

    /// The label the two migrations give a pair of kept vertices that the
    /// first contracts.
    fn first_resolution(&self, label: Option<&Edge>) -> Resolution {
        match label.and_then(|label| self.second.plan.edge_image.fate(label)) {
            Some(EdgeFate::Keep(image)) => Resolution::Label(image.clone()),
            _ => Resolution::Unresolved,
        }
    }

    /// The resolver of the composite.
    fn resolutions(
        &mut self,
        through: &BTreeMap<(Name, Name), Vec<usize>>,
    ) -> Result<(), ComposeRefusal> {
        let mut found: BTreeMap<(Name, Name), Resolution> = BTreeMap::new();
        let mut unresolved: BTreeMap<(Name, Name), (Name, Name)> = BTreeMap::new();
        let image = |pair: &(Name, Name)| {
            (
                self.out.vertices[&pair.0].clone(),
                self.out.vertices[&pair.1].clone(),
            )
        };
        let mut record = |pair: &(Name, Name), resolution: Resolution| {
            let target = image(pair);
            match found.get(&target) {
                Some(other) if *other != resolution => {
                    Err(ComposeRefusal::ConflictingResolutions {
                        src: target.0.to_string(),
                        tgt: target.1.to_string(),
                    })
                }
                _ => {
                    found.insert(target, resolution);
                    Ok(())
                }
            }
        };
        for (pair, label) in &self.pairs {
            if !(self.kept(&pair.0) && self.kept(&pair.1)) {
                continue;
            }
            let resolution = self.first_resolution(label.as_ref());
            if through.contains_key(pair)
                && (resolution != Resolution::Unresolved
                    || self.second_resolution(pair) != Resolution::Unresolved)
            {
                return Err(ComposeRefusal::TwoRoutes {
                    src: pair.0.to_string(),
                    tgt: pair.1.to_string(),
                });
            }
            if resolution == Resolution::Unresolved {
                unresolved
                    .entry(image(pair))
                    .or_insert_with(|| pair.clone());
            }
            record(pair, resolution)?;
        }
        for pair in through.keys() {
            record(pair, self.second_resolution(pair))?;
        }
        for (target, pair) in unresolved {
            if self.second.tgt.edges_between(&target.0, &target.1).len() == 1 {
                return Err(ComposeRefusal::UnresolvedBecomesResolved {
                    src: pair.0.to_string(),
                    tgt: pair.1.to_string(),
                });
            }
        }
        self.out.resolver = found
            .into_iter()
            .filter_map(|(target, resolution)| match resolution {
                Resolution::Label(label) => Some((target, label)),
                Resolution::Unresolved => None,
            })
            .collect();
        Ok(())
    }

    /// Refuse a kept vertex below which both migrations contract unnamed
    /// arcs: the first migration's come first in sequence, and one migration
    /// orders them all by the node they end at.
    fn sibling_order(
        &self,
        through: &BTreeMap<(Name, Name), Vec<usize>>,
    ) -> Result<(), ComposeRefusal> {
        let unnamed = |resolution: &Resolution| matches!(resolution, Resolution::Label(label) if label.name.is_none());
        for vertex in self.out.vertices.keys() {
            let by_first = self.pairs.iter().any(|((a, b), label)| {
                a == vertex && self.kept(b) && unnamed(&self.first_resolution(label.as_ref()))
            });
            let by_second = through
                .keys()
                .any(|pair| pair.0 == *vertex && unnamed(&self.second_resolution(pair)));
            if by_first && by_second {
                return Err(ComposeRefusal::SiblingOrder {
                    vertex: vertex.to_string(),
                });
            }
        }
        Ok(())
    }

    /// The source edges that enter `pair.1` at the end of a contraction of
    /// the first migration from `pair.0`.
    fn entering(&self, pair: &(Name, Name)) -> Vec<&Edge> {
        self.region(pair)
            .into_iter()
            .flatten()
            .filter(|e| e.tgt == pair.1 && !self.first_keeps(&e.src))
            .collect()
    }

    /// Refuse a vertex below which one of the two executions sees two values
    /// of a named edge and the other does not.
    ///
    /// A tree restrict refuses a view with arcs from two distinct source edges
    /// on one named edge below one node, an arc counting under the source edge
    /// that enters its end. In sequence the second migration counts an arc
    /// under the middle edge that enters its end.
    fn merged_fields(
        &self,
        through: &BTreeMap<(Name, Name), Vec<usize>>,
    ) -> Result<(), ComposeRefusal> {
        let refuse = |vertex: &Name, edge: &Edge| {
            Err(ComposeRefusal::MergedField {
                vertex: vertex.to_string(),
                edge: Box::new(edge.clone()),
            })
        };
        // The arcs the first migration puts below each vertex it keeps: the
        // middle edge each lands on, with the source edges it counts under.
        let mut direct: BTreeMap<&Name, BTreeMap<&Edge, BTreeSet<&Edge>>> = BTreeMap::new();
        for (edge, fate) in &self.first.plan.edge_image.fates {
            if let EdgeFate::Keep(label) = fate {
                direct
                    .entry(&edge.src)
                    .or_default()
                    .entry(label)
                    .or_default()
                    .insert(edge);
            }
        }
        for (pair, planned) in &self.first.plan.contraction.pairs {
            if let PairResolution::Label(label) = &planned.resolution {
                direct
                    .entry(&pair.0)
                    .or_default()
                    .entry(label)
                    .or_default()
                    .extend(self.entering(pair));
            }
        }
        for (vertex, landing) in &direct {
            for (label, sources) in landing {
                let merged = label.name.is_some() && sources.len() > 1;
                let stays = self.kept(vertex)
                    && !self.out.below_cuts.contains(*vertex)
                    && matches!(
                        self.second.plan.edge_image.fate(label),
                        Some(EdgeFate::Keep(image)) if image.name.is_some()
                    );
                if merged && !stays {
                    return refuse(vertex, label);
                }
            }
        }
        for vertex in self.out.vertices.keys() {
            let mut landings: Landings<'_> = BTreeMap::new();
            for (label, sources) in direct.get(vertex).into_iter().flatten() {
                if self.kills(label) {
                    continue;
                }
                if let Some(EdgeFate::Keep(image)) = self.second.plan.edge_image.fate(label) {
                    landings
                        .entry(image.clone())
                        .or_default()
                        .extend(sources.iter().map(|source| (*source, *label, true)));
                }
            }
            for (pair, indices) in through.iter().filter(|(pair, _)| pair.0 == *vertex) {
                let Resolution::Label(image) = self.second_resolution(pair) else {
                    continue;
                };
                let landing = landings.entry(image).or_default();
                for &index in indices {
                    let segment = &self.segments[index];
                    match &segment.along {
                        Along::Edge(edge) => {
                            landing.insert((edge, &segment.label, false));
                        }
                        Along::Pair => {
                            let ends = (segment.from.clone(), segment.to.clone());
                            landing.extend(
                                self.entering(&ends)
                                    .into_iter()
                                    .map(|edge| (edge, &segment.label, false)),
                            );
                        }
                    }
                }
            }
            for (image, landing) in &landings {
                if image.name.is_none() {
                    continue;
                }
                for (i, one) in landing.iter().enumerate() {
                    for other in landing.iter().skip(i + 1) {
                        let same_source = one.0 == other.0;
                        let same_middle = one.1 == other.1;
                        let refused_by_first =
                            same_middle && one.2 && other.2 && one.1.name.is_some();
                        if same_source != same_middle && !refused_by_first {
                            return refuse(vertex, image);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Refuse a kept vertex two of whose columns land on one final column, where
    /// the cell that wins in sequence is not the one that wins at once.
    ///
    /// The columns of a row that land on one column are placed in order, a
    /// column that keeps its name before every renamed one and the renamed ones
    /// by name, and the last placed wins. In sequence the first migration
    /// places the columns that land on one middle column, and the second the
    /// middle columns.
    fn merged_columns(&self) -> Result<(), ComposeRefusal> {
        fn column(edge: &Edge) -> &Name {
            edge.name.as_ref().unwrap_or(&edge.tgt)
        }
        fn rank<'e>(edge: &'e Edge, image: &Edge) -> (bool, &'e Name) {
            (column(edge) != column(image), column(edge))
        }
        let mut by_image: BTreeMap<(&Name, &Edge), Vec<(&Edge, &Edge)>> = BTreeMap::new();
        for (edge, image) in &self.out.edges {
            if let Some(EdgeFate::Keep(label)) = self.first.plan.edge_image.fate(edge) {
                by_image
                    .entry((&edge.src, image))
                    .or_default()
                    .push((edge, label));
            }
        }
        let agrees = |image: &Edge, (e1, f1): (&Edge, &Edge), (e2, f2): (&Edge, &Edge)| {
            let in_sequence = if f1 == f2 {
                rank(e1, f1).cmp(&rank(e2, f2))
            } else {
                rank(f1, image).cmp(&rank(f2, image))
            };
            in_sequence == rank(e1, image).cmp(&rank(e2, image))
        };
        let offending = by_image.into_iter().find(|((_, image), landing)| {
            landing
                .iter()
                .any(|one| landing.iter().any(|other| !agrees(image, *one, *other)))
        });
        offending.map_or(Ok(()), |((vertex, edge), _)| {
            Err(ComposeRefusal::MergedColumns {
                vertex: vertex.to_string(),
                edge: Box::new(edge.clone()),
            })
        })
    }
}
