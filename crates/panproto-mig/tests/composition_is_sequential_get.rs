#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines
)]
//! `get` along the composite of two migrations is `get` along the first and
//! then the second, on graphs, trees and tables: both are defined on the same
//! instances, and their views are equal modulo synthesis keys.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use panproto_gat::Name;
use panproto_inst::{
    BoundaryProtocols, CompiledMigration, EdgeId, FInstance, GEdge, GInstance, Node, RestrictPlan,
    RowId, Value, WInstance, functor_restrict_finite_with_plan, graph_restrict_with_plan,
    wtype_restrict_with_plan,
};
use panproto_mig::{ComposeError, ComposeRefusal, Migration, compile, compose, compose_compiled};
use panproto_schema::{Edge, Protocol, ScalarKind, Schema, SchemaBuilder};
use proptest::prelude::*;

// ---------------------------------------------------------------------------
// Schemas, migrations and the three executions
// ---------------------------------------------------------------------------

fn protocol() -> Protocol {
    Protocol {
        value_kinds: BTreeMap::from([("string".to_owned(), ScalarKind::Str)]),
        non_value_kinds: BTreeSet::from(["record".to_owned()]),
        ..Protocol::default()
    }
}

fn schema(vertices: &BTreeMap<Name, bool>, edges: &BTreeSet<Edge>) -> Schema {
    let protocol = protocol();
    let mut builder = SchemaBuilder::new(&protocol);
    for (vertex, leaf) in vertices {
        let kind = if *leaf { "string" } else { "record" };
        builder = builder.vertex(vertex, kind, None).unwrap();
    }
    for edge in edges {
        builder = builder
            .edge(&edge.src, &edge.tgt, &edge.kind, edge.name.as_deref())
            .unwrap();
    }
    builder.build().unwrap()
}

fn edge(src: &str, tgt: &str, name: Option<&str>) -> Edge {
    Edge {
        src: src.into(),
        tgt: tgt.into(),
        kind: "prop".into(),
        name: name.map(Name::from),
    }
}

/// A triple of schemas with a migration along each step.
struct Case {
    s: Schema,
    t: Schema,
    u: Schema,
    m1: Migration,
    m2: Migration,
}

fn show(edge: &Edge) -> String {
    format!(
        "{}-{}->{}",
        edge.src,
        edge.name.as_deref().unwrap_or("_"),
        edge.tgt
    )
}

impl std::fmt::Display for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (name, schema) in [("S", &self.s), ("T", &self.t), ("U", &self.u)] {
            let mut vertices: Vec<&Name> = schema.vertices.keys().collect();
            vertices.sort();
            let mut edges: Vec<String> = schema.edges.keys().map(show).collect();
            edges.sort();
            writeln!(f, "{name}: {vertices:?} {edges:?}")?;
        }
        for (name, m) in [("m1", &self.m1), ("m2", &self.m2)] {
            let vertices: BTreeMap<&Name, &Name> = m.vertex_map.iter().collect();
            let mut edges: Vec<(String, String)> =
                m.edge_map.iter().map(|(e, i)| (show(e), show(i))).collect();
            edges.sort();
            let resolver: Vec<String> = m.resolver.values().map(show).collect();
            let severed: Vec<String> = m.severed.iter().map(show).collect();
            writeln!(
                f,
                "{name}: {vertices:?} edges {edges:?} resolver {resolver:?} severed {severed:?}"
            )?;
        }
        Ok(())
    }
}

/// The plans of a triple: the two steps, and the composite.
struct Plans {
    first: RestrictPlan,
    second: RestrictPlan,
    composite: RestrictPlan,
}

impl Case {
    /// The plans when both steps compile and compose, the refusal when they
    /// only compile, and nothing otherwise.
    fn plans(&self) -> Option<Result<Plans, ComposeRefusal>> {
        let c1 = compile(&self.s, &self.t, &self.m1).ok()?;
        let c2 = compile(&self.t, &self.u, &self.m2).ok()?;
        let first = RestrictPlan::compile(&self.s, &self.t, &c1).ok()?;
        let second = RestrictPlan::compile(&self.t, &self.u, &c2).ok()?;
        match compose(&self.m1, &self.m2, &self.s, &self.t, &self.u) {
            Ok(m) => {
                let c = compile(&self.s, &self.u, &m).expect("the composite compiles");
                let composite =
                    RestrictPlan::compile(&self.s, &self.u, &c).expect("the composite has a plan");
                let compiled = compose_compiled(&c1, &c2, &self.s, &self.t, &self.u)
                    .expect("the compiled migrations compose when the documents do");
                let other = RestrictPlan::compile(&self.s, &self.u, &compiled)
                    .expect("the compiled composite has a plan");
                assert_eq!(other.edge_image, composite.edge_image);
                assert_eq!(other.contraction, composite.contraction);
                Some(Ok(Plans {
                    first,
                    second,
                    composite,
                }))
            }
            Err(ComposeError::Inexpressible(refusal)) => Some(Err(refusal)),
            Err(other) => panic!("both steps compile, and composition gives {other}"),
        }
    }
}

/// A view graph modulo synthesis keys: the nodes, the kept edges under their
/// ids, and the synthesized edges without theirs.
type GraphView = (
    BTreeMap<u32, Name>,
    BTreeMap<EdgeId, GEdge>,
    Vec<(u32, u32, Edge, Option<u32>)>,
);

fn graph_view(synthesized_ids: &BTreeSet<EdgeId>, view: &GInstance) -> GraphView {
    let nodes = view
        .nodes()
        .iter()
        .map(|(id, node)| (*id, node.anchor.clone()))
        .collect();
    let mut kept = BTreeMap::new();
    let mut synthesized = Vec::new();
    for (id, edge) in view.edges_sorted() {
        if synthesized_ids.contains(&id) {
            synthesized.push((edge.src, edge.tgt, edge.edge.clone(), edge.position));
        } else {
            kept.insert(id, edge.clone());
        }
    }
    synthesized.sort();
    (nodes, kept, synthesized)
}

fn sequential_graph(
    first: &RestrictPlan,
    second: &RestrictPlan,
    g: &GInstance,
) -> Option<GraphView> {
    // An edge the first step synthesizes and the second keeps holds its id; the
    // second step may give an edge it synthesizes the id of an edge of `g` that
    // the first step dropped.
    let (middle, residue) = graph_restrict_with_plan(g, first).ok()?;
    let (view, last) = graph_restrict_with_plan(&middle, second).ok()?;
    let synthesized = residue
        .synthesized_edges
        .keys()
        .chain(last.synthesized_edges.keys())
        .copied()
        .collect();
    Some(graph_view(&synthesized, &view))
}

fn single_graph(plan: &RestrictPlan, g: &GInstance) -> Option<GraphView> {
    let (view, residue) = graph_restrict_with_plan(g, plan).ok()?;
    let synthesized = residue.synthesized_edges.keys().copied().collect();
    Some(graph_view(&synthesized, &view))
}

/// A view tree up to the order of siblings on differently labelled arcs one of
/// which is named: the nodes, the root, the arcs as a set, the unnamed arcs
/// below each node in order, and the arcs of each label below each node in
/// order.
type TreeView = (
    BTreeMap<u32, Name>,
    u32,
    Name,
    BTreeSet<(u32, u32, Edge)>,
    BTreeMap<u32, Vec<(u32, Edge)>>,
    BTreeMap<(u32, Edge), Vec<u32>>,
);

fn tree_view(view: &WInstance) -> TreeView {
    let mut unnamed: BTreeMap<u32, Vec<(u32, Edge)>> = BTreeMap::new();
    let mut by_label: BTreeMap<(u32, Edge), Vec<u32>> = BTreeMap::new();
    for (parent, child, label) in &view.arcs {
        if label.name.is_none() {
            unnamed
                .entry(*parent)
                .or_default()
                .push((*child, label.clone()));
        }
        by_label
            .entry((*parent, label.clone()))
            .or_default()
            .push(*child);
    }
    (
        view.nodes
            .iter()
            .map(|(id, node)| (*id, node.anchor.clone()))
            .collect(),
        view.root,
        view.schema_root.clone(),
        view.arcs.iter().cloned().collect(),
        unnamed,
        by_label,
    )
}

fn sequential_tree(
    first: &RestrictPlan,
    second: &RestrictPlan,
    tree: &WInstance,
) -> Option<TreeView> {
    let (middle, _) = wtype_restrict_with_plan(tree, first).ok()?;
    let (view, _) = wtype_restrict_with_plan(&middle, second).ok()?;
    Some(tree_view(&view))
}

fn single_tree(plan: &RestrictPlan, tree: &WInstance) -> Option<TreeView> {
    let (view, _) = wtype_restrict_with_plan(tree, plan).ok()?;
    Some(tree_view(&view))
}

type TableView = (
    BTreeMap<RowId, (Name, BTreeMap<String, String>)>,
    BTreeSet<(Edge, RowId, RowId)>,
);

fn table_view(view: &FInstance) -> TableView {
    let rows = view
        .row_ids()
        .into_iter()
        .map(|id| {
            let cells = view.row(id).expect("a row").iter();
            let cells = cells
                .map(|(column, value)| (column.clone(), format!("{value:?}")))
                .collect();
            (id, (view.table_of(id).expect("a table").clone(), cells))
        })
        .collect();
    let pairs = view
        .foreign_keys()
        .into_iter()
        .flat_map(|(edge, pairs)| pairs.iter().map(move |&(a, b)| (edge.clone(), a, b)))
        .collect();
    (rows, pairs)
}

// ---------------------------------------------------------------------------
// Instances
// ---------------------------------------------------------------------------

fn graph(anchors: &[&Name], edges: &[(u32, u32, Edge)]) -> GInstance {
    let mut g = GInstance::new();
    for (id, anchor) in (0u32..).zip(anchors) {
        g = g.with_node(Node::new(id, (*anchor).clone()));
    }
    for (src, tgt, edge) in edges {
        g = g.with_edge(*src, *tgt, edge.clone());
    }
    g
}

/// Every graph over `s` with at most `nodes` nodes and `edges` edges.
fn graphs(s: &Schema, nodes: usize, edges: usize) -> Vec<GInstance> {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let mut out = Vec::new();
    for count in 0..=nodes {
        for code in 0..vertices.len().pow(u32::try_from(count).unwrap()) {
            let mut rest = code;
            let anchors: Vec<&Name> = (0..count)
                .map(|_| {
                    let vertex = vertices[rest % vertices.len()];
                    rest /= vertices.len();
                    vertex
                })
                .collect();
            // One graph per multiset of anchors: node ids play no part.
            if anchors.windows(2).any(|w| w[0] > w[1]) {
                continue;
            }
            let mut slots = Vec::new();
            for (i, a) in (0u32..).zip(&anchors) {
                for (j, b) in (0u32..).zip(&anchors) {
                    for label in &labels {
                        if label.src == **a && label.tgt == **b {
                            slots.push((i, j, (*label).clone()));
                        }
                    }
                }
            }
            subsets(slots.len(), edges, &mut |chosen| {
                let picked: Vec<(u32, u32, Edge)> =
                    chosen.iter().map(|&i| slots[i].clone()).collect();
                out.push(graph(&anchors, &picked));
            });
        }
    }
    out
}

/// Call `f` on every subset of `0..n` with at most `size` elements.
fn subsets(n: usize, size: usize, f: &mut dyn FnMut(&[usize])) {
    fn go(
        from: usize,
        n: usize,
        size: usize,
        chosen: &mut Vec<usize>,
        f: &mut dyn FnMut(&[usize]),
    ) {
        f(chosen);
        if chosen.len() == size {
            return;
        }
        for i in from..n {
            chosen.push(i);
            go(i + 1, n, size, chosen, f);
            chosen.pop();
        }
    }
    go(0, n, size, &mut Vec::new(), f);
}

/// The anchors and arcs of a tree that is still growing.
type Grown = (Vec<Name>, Vec<(u32, u32, Edge)>);

/// Every tree over `s` with at most `nodes` nodes, whose ids run against the
/// order in which they were added when `reversed`.
fn trees(s: &Schema, nodes: usize, reversed: bool) -> Vec<WInstance> {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let mut out = Vec::new();
    let mut grow: Vec<Grown> = vertices
        .iter()
        .map(|v| (vec![(*v).clone()], vec![]))
        .collect();
    while let Some((anchors, arcs)) = grow.pop() {
        out.push(tree(&anchors, &arcs, reversed));
        if anchors.len() == nodes {
            continue;
        }
        let child = u32::try_from(anchors.len()).unwrap();
        // Children are added in order of parent, so that each tree shape is
        // grown along one sequence only.
        let first = arcs.last().map_or(0, |(parent, _, _)| *parent);
        for (parent, anchor) in (0u32..).zip(&anchors) {
            if parent < first {
                continue;
            }
            for label in labels.iter().filter(|label| label.src == *anchor) {
                let mut anchors = anchors.clone();
                let mut arcs = arcs.clone();
                anchors.push(label.tgt.clone());
                arcs.push((parent, child, (*label).clone()));
                grow.push((anchors, arcs));
            }
        }
    }
    out
}

fn tree(anchors: &[Name], arcs: &[(u32, u32, Edge)], reversed: bool) -> WInstance {
    let top = u32::try_from(anchors.len()).unwrap();
    let id = |n: u32| if reversed { top - n } else { n };
    let nodes: HashMap<u32, Node> = (0u32..)
        .zip(anchors)
        .map(|(n, anchor)| (id(n), Node::new(id(n), anchor.clone())))
        .collect();
    let arcs = arcs
        .iter()
        .map(|(parent, child, label)| (id(*parent), id(*child), label.clone()))
        .collect();
    WInstance::new(nodes, arcs, vec![], id(0), anchors[0].clone())
}

// ---------------------------------------------------------------------------
// The exhaustive differential
// ---------------------------------------------------------------------------

/// The edges of a schema over `a`, `b` and `c` that the exhaustive carrier
/// draws from: every ordered pair of distinct vertices, unnamed.
fn pool(vertices: &[&str]) -> Vec<Edge> {
    let mut out = Vec::new();
    for x in vertices {
        for y in vertices {
            if x != y {
                out.push(edge(x, y, None));
            }
        }
    }
    out
}

fn powerset(pool: &[Edge]) -> Vec<BTreeSet<Edge>> {
    (0..1usize << pool.len())
        .map(|mask| {
            pool.iter()
                .enumerate()
                .filter(|(i, _)| mask >> i & 1 == 1)
                .map(|(_, e)| e.clone())
                .collect()
        })
        .collect()
}

/// The migrations from `src` to the schema over `kept` with `edges`, each
/// vertex and edge kept under its own name, that sever one of the subsets of
/// `severed`.
fn migrations(
    src: &BTreeSet<Edge>,
    kept: &BTreeSet<Name>,
    edges: &BTreeSet<Edge>,
) -> Vec<Migration> {
    let all: Vec<Edge> = src.iter().cloned().collect();
    powerset(&all)
        .into_iter()
        .map(|severed| Migration {
            vertex_map: kept.iter().map(|v| (v.clone(), v.clone())).collect(),
            edge_map: src
                .iter()
                .filter(|e| edges.contains(*e) && !severed.contains(*e))
                .map(|e| (e.clone(), e.clone()))
                .collect(),
            severed,
            ..Migration::empty()
        })
        .collect()
}

#[derive(Default, Debug)]
struct Census {
    triples: usize,
    composed: usize,
    refused: BTreeMap<String, usize>,
    graphs: usize,
    trees: usize,
    tables: usize,
    defined: usize,
}

fn refusal_name(refusal: &ComposeRefusal) -> String {
    format!("{refusal:?}")
        .split([' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn check(case: &Case, graphs: &[GInstance], trees: &[WInstance], census: &mut Census) {
    census.triples += 1;
    let Some(outcome) = case.plans() else {
        return;
    };
    match outcome {
        Err(refusal) => {
            *census.refused.entry(refusal_name(&refusal)).or_default() += 1;
        }
        Ok(plans) => {
            census.composed += 1;
            for g in graphs {
                let sequential = sequential_graph(&plans.first, &plans.second, g);
                let single = single_graph(&plans.composite, g);
                census.graphs += 1;
                census.defined += usize::from(single.is_some());
                assert!(
                    sequential == single,
                    "{case}\ngraph {g:?}\nsequential {sequential:?}\nsingle {single:?}"
                );
            }
            for tree in trees {
                let sequential = sequential_tree(&plans.first, &plans.second, tree);
                let single = single_tree(&plans.composite, tree);
                census.trees += 1;
                census.defined += usize::from(single.is_some());
                assert!(
                    sequential == single,
                    "{case}\ntree {:?} {:?} root {}\nsequential {sequential:?}\nsingle {single:?}",
                    tree.nodes
                        .values()
                        .map(|n| (n.id, &n.anchor))
                        .collect::<Vec<_>>(),
                    tree.arcs
                        .iter()
                        .map(|(p, c, e)| (*p, show(e), *c))
                        .collect::<Vec<_>>(),
                    tree.root
                );
            }
        }
    }
}

fn names(vertices: &[&str]) -> BTreeSet<Name> {
    vertices.iter().map(|v| Name::from(*v)).collect()
}

fn over(vertices: &BTreeSet<Name>, edges: &BTreeSet<Edge>) -> Schema {
    schema(
        &vertices.iter().map(|v| (v.clone(), false)).collect(),
        edges,
    )
}

/// A carrier of triples: the edges each schema may have, and the vertices each
/// step keeps under their names.
struct Carrier<'c> {
    source: &'c [&'c str],
    source_pool: Vec<Edge>,
    first: &'c [&'c str],
    middle_pool: Vec<Edge>,
    second: &'c [&'c str],
    final_pool: Vec<Edge>,
    graph_edges: usize,
    tree_nodes: usize,
}

impl Carrier<'_> {
    /// Call `f` on every triple of the carrier: every set of edges of the
    /// three schemas, and every severed set of both migrations.
    fn each(&self, mut f: impl FnMut(&Case, &[GInstance], &[WInstance])) {
        let (kept1, kept2) = (names(self.first), names(self.second));
        for source_edges in powerset(&self.source_pool) {
            let s = over(&names(self.source), &source_edges);
            let graphs = graphs(&s, 3, self.graph_edges);
            let mut all_trees = trees(&s, self.tree_nodes, false);
            all_trees.extend(trees(&s, self.tree_nodes, true));
            for middle_edges in powerset(&self.middle_pool) {
                let t = over(&kept1, &middle_edges);
                for m1 in migrations(&source_edges, &kept1, &middle_edges) {
                    for final_edges in powerset(&self.final_pool) {
                        let u = over(&kept2, &final_edges);
                        for m2 in migrations(&middle_edges, &kept2, &final_edges) {
                            let case = Case {
                                s: s.clone(),
                                t: t.clone(),
                                u: u.clone(),
                                m1: m1.clone(),
                                m2,
                            };
                            f(&case, &graphs, &all_trees);
                        }
                    }
                }
            }
        }
    }
}

/// The first migration drops `b`.
fn first_drops<'c>() -> Carrier<'c> {
    Carrier {
        source: &["a", "b", "c"],
        source_pool: pool(&["a", "b", "c"]),
        first: &["a", "c"],
        middle_pool: pool(&["a", "c"]),
        second: &["a", "c"],
        final_pool: pool(&["a", "c"]),
        graph_edges: 2,
        tree_nodes: 3,
    }
}

/// The second migration drops `b`.
fn second_drops<'c>() -> Carrier<'c> {
    let edges = || {
        [("a", "b"), ("b", "c"), ("b", "a"), ("a", "c")]
            .iter()
            .map(|(x, y)| edge(x, y, None))
            .collect()
    };
    Carrier {
        source: &["a", "b", "c"],
        source_pool: edges(),
        first: &["a", "b", "c"],
        middle_pool: edges(),
        second: &["a", "c"],
        final_pool: pool(&["a", "c"]),
        graph_edges: 2,
        tree_nodes: 3,
    }
}

/// The first migration drops `d` and the second drops `q`.
fn both_drop<'c>() -> Carrier<'c> {
    let edges = |pairs: &[(&str, &str)]| pairs.iter().map(|(x, y)| edge(x, y, None)).collect();
    Carrier {
        source: &["d", "q", "x", "z"],
        source_pool: edges(&[
            ("x", "d"),
            ("d", "z"),
            ("x", "q"),
            ("q", "z"),
            ("d", "q"),
            ("q", "d"),
        ]),
        first: &["q", "x", "z"],
        middle_pool: edges(&[("x", "q"), ("q", "z"), ("x", "z")]),
        second: &["x", "z"],
        final_pool: edges(&[("x", "z")]),
        graph_edges: 3,
        tree_nodes: 4,
    }
}

fn exhaust(carrier: &Carrier<'_>) -> Census {
    let mut census = Census::default();
    carrier.each(|case, graphs, trees| check(case, graphs, trees, &mut census));
    println!("{census:?}");
    census
}

#[test]
fn the_composite_is_the_sequence_when_the_first_migration_drops_a_vertex() {
    let census = exhaust(&first_drops());
    assert_eq!(census.triples, 26_244);
    assert_eq!(census.composed, 23_628);
}

#[test]
fn the_composite_is_the_sequence_when_the_second_migration_drops_a_vertex() {
    let census = exhaust(&second_drops());
    assert_eq!(census.triples, 26_244);
}

#[test]
fn the_composite_is_the_sequence_when_each_migration_drops_a_vertex() {
    let census = exhaust(&both_drop());
    assert_eq!(census.triples, 39_366);
}

// ---------------------------------------------------------------------------
// A refusal means no migration has the sequential get
// ---------------------------------------------------------------------------

/// Every migration from `case.s` to `case.u` with the vertex map the sequence
/// forces: every image or no image for each edge between kept vertices, every
/// severed set, and every resolver choice.
fn candidates(case: &Case, kept: &BTreeSet<Name>) -> Vec<CompiledMigration> {
    let mut source: Vec<&Edge> = case.s.edges.keys().collect();
    source.sort();
    // Each source edge: severed, or else left to the rules, or sent to one of
    // the edges between its ends.
    let mut choices: Vec<Vec<(bool, Option<Edge>)>> = Vec::new();
    for edge in &source {
        let mut options = vec![(true, None), (false, None)];
        if kept.contains(&edge.src) && kept.contains(&edge.tgt) {
            options.extend(
                case.u
                    .edges_between(&edge.src, &edge.tgt)
                    .iter()
                    .map(|image| (false, Some(image.clone()))),
            );
        }
        choices.push(options);
    }
    let mut out = vec![CompiledMigration {
        surviving_verts: kept.iter().cloned().collect(),
        ..CompiledMigration::default()
    }];
    for (edge, options) in source.into_iter().zip(choices) {
        let mut next = Vec::new();
        for base in &out {
            for (severed, image) in &options {
                let mut m = base.clone();
                if *severed {
                    m.severed.insert(edge.clone());
                }
                if let Some(image) = image {
                    m.edge_remap.insert(edge.clone(), image.clone());
                }
                next.push(m);
            }
        }
        out = next;
    }
    for a in kept {
        for b in kept {
            let mut next = out.clone();
            for label in case.u.edges_between(a, b) {
                next.extend(out.iter().map(|m| {
                    let mut m = m.clone();
                    m.resolver.insert((a.clone(), b.clone()), label.clone());
                    m
                }));
            }
            out = next;
        }
    }
    out
}

/// Every tree over `s` that is a path of at most `nodes` nodes.
fn path_trees(s: &Schema, nodes: usize) -> Vec<WInstance> {
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut out = Vec::new();
    let mut grow: Vec<Grown> = vertices
        .iter()
        .map(|v| (vec![(*v).clone()], vec![]))
        .collect();
    while let Some((anchors, arcs)) = grow.pop() {
        out.push(tree(&anchors, &arcs, false));
        if anchors.len() == nodes {
            continue;
        }
        let parent = u32::try_from(anchors.len() - 1).unwrap();
        for label in labels
            .iter()
            .filter(|label| Some(&label.src) == anchors.last())
        {
            let (mut anchors, mut arcs) = (anchors.clone(), arcs.clone());
            anchors.push(label.tgt.clone());
            arcs.push((parent, parent + 1, (*label).clone()));
            grow.push((anchors, arcs));
        }
    }
    out
}

/// Every graph over `s` with one node at each vertex and at most one edge of
/// each label.
fn schema_graphs(s: &Schema) -> Vec<GInstance> {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let at = |vertex: &Name| {
        let index = vertices
            .iter()
            .position(|v| *v == vertex)
            .expect("a vertex");
        u32::try_from(index).unwrap()
    };
    let mut edges: Vec<Edge> = s.edges.keys().cloned().collect();
    edges.sort();
    powerset(&edges)
        .into_iter()
        .map(|chosen| {
            let placed: Vec<(u32, u32, Edge)> = chosen
                .into_iter()
                .map(|e| (at(&e.src), at(&e.tgt), e))
                .collect();
            graph(&vertices, &placed)
        })
        .collect()
}

/// Whether no migration has the sequential get of `case` on `graphs`.
fn no_migration_is_the_sequence(
    case: &Case,
    kept: &BTreeSet<Name>,
    graphs: &[GInstance],
    trees: &[WInstance],
) -> bool {
    let plan = |src: &Schema, tgt: &Schema, m: &Migration| {
        RestrictPlan::compile(src, tgt, &compile(src, tgt, m).unwrap()).unwrap()
    };
    let (first, second) = (
        plan(&case.s, &case.t, &case.m1),
        plan(&case.t, &case.u, &case.m2),
    );
    let on_graphs: Vec<Option<GraphView>> = graphs
        .iter()
        .map(|g| sequential_graph(&first, &second, g))
        .collect();
    let on_trees: Vec<Option<TreeView>> = trees
        .iter()
        .map(|t| sequential_tree(&first, &second, t))
        .collect();
    !candidates(case, kept).iter().any(|candidate| {
        let Ok(plan) = RestrictPlan::compile(&case.s, &case.u, candidate) else {
            return false;
        };
        graphs
            .iter()
            .zip(&on_graphs)
            .all(|(g, expected)| single_graph(&plan, g) == *expected)
            && trees
                .iter()
                .zip(&on_trees)
                .all(|(t, expected)| single_tree(&plan, t) == *expected)
    })
}

#[test]
fn a_refused_composite_is_the_get_of_no_migration() {
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    // The first carrier with four of its six source edges.
    let smaller = Carrier {
        source_pool: [("a", "b"), ("b", "c"), ("b", "a"), ("c", "a")]
            .iter()
            .map(|(x, y)| edge(x, y, None))
            .collect(),
        ..first_drops()
    };
    for carrier in [smaller, both_drop()] {
        let kept = names(carrier.second);
        let mut wider: BTreeMap<BTreeSet<Edge>, (Vec<GInstance>, Vec<WInstance>)> = BTreeMap::new();
        carrier.each(|case, graphs, trees| {
            if let Some(Err(refusal)) = case.plans() {
                // A refusal below a cut shows on a tree with an arc above the
                // cut and a contraction below it.
                let (graphs, trees) = wider
                    .entry(case.s.edges.keys().cloned().collect())
                    .or_insert_with(|| {
                        let mut graphs = graphs.to_vec();
                        graphs.extend(schema_graphs(&case.s));
                        let mut trees = trees.to_vec();
                        trees.extend(path_trees(&case.s, 7));
                        (graphs, trees)
                    });
                assert!(
                    no_migration_is_the_sequence(case, &kept, graphs, trees),
                    "{refusal}: some migration has the sequential get\n{case}"
                );
                *refused.entry(refusal_name(&refusal)).or_default() += 1;
            }
        });
    }
    println!("{refused:?}");
    for reason in [
        "TwoRoutes",
        "UnresolvedBeforeDrop",
        "UnresolvedBecomesResolved",
    ] {
        assert!(refused.contains_key(reason), "{reason} is never refused");
    }
}

fn fixed(
    schemas: [(&[&str], &[Edge]); 3],
    kept: [&[(&str, &str)]; 2],
    maps: [&[(Edge, Edge)]; 2],
) -> Case {
    let [s, t, u] =
        schemas.map(|(vertices, edges)| over(&names(vertices), &edges.iter().cloned().collect()));
    let [m1, m2] = [0, 1].map(|i| Migration {
        vertex_map: kept[i]
            .iter()
            .map(|(a, b)| (Name::from(*a), Name::from(*b)))
            .collect(),
        edge_map: maps[i].iter().cloned().collect(),
        ..Migration::empty()
    });
    Case { s, t, u, m1, m2 }
}

/// `x -> d -> y` and `x -> q -> z`, where the first migration drops `d` and
/// the second drops `q`: in sequence the arc to `y` comes before the arc to
/// `z`, whatever their ids.
#[test]
fn unnamed_arcs_that_both_migrations_contract_below_one_vertex_are_refused() {
    let e = |a, b| edge(a, b, None);
    let same = |v: &'static str| (v, v);
    let case = fixed(
        [
            (
                &["d", "q", "x", "y", "z"],
                &[e("x", "d"), e("d", "y"), e("x", "q"), e("q", "z")],
            ),
            (
                &["q", "x", "y", "z"],
                &[e("x", "y"), e("x", "q"), e("q", "z")],
            ),
            (&["x", "y", "z"], &[e("x", "y"), e("x", "z")]),
        ],
        [
            &[same("q"), same("x"), same("y"), same("z")],
            &[same("x"), same("y"), same("z")],
        ],
        [
            &[(e("x", "q"), e("x", "q")), (e("q", "z"), e("q", "z"))],
            &[(e("x", "y"), e("x", "y"))],
        ],
    );
    assert!(matches!(
        case.plans(),
        Some(Err(ComposeRefusal::SiblingOrder { .. }))
    ));
    let mut all = trees(&case.s, 5, false);
    all.extend(trees(&case.s, 5, true));
    assert!(no_migration_is_the_sequence(
        &case,
        &names(&["x", "y", "z"]),
        &schema_graphs(&case.s),
        &all
    ));

    // Under two names the two fields are in no order.
    let n = |a, b, name| edge(a, b, Some(name));
    let named = fixed(
        [
            (
                &["d", "q", "x", "y", "z"],
                &[e("x", "d"), e("d", "y"), e("x", "q"), e("q", "z")],
            ),
            (
                &["q", "x", "y", "z"],
                &[n("x", "y", "y"), e("x", "q"), e("q", "z")],
            ),
            (&["x", "y", "z"], &[n("x", "y", "y"), n("x", "z", "z")]),
        ],
        [
            &[same("q"), same("x"), same("y"), same("z")],
            &[same("x"), same("y"), same("z")],
        ],
        [
            &[(e("x", "q"), e("x", "q")), (e("q", "z"), e("q", "z"))],
            &[(n("x", "y", "y"), n("x", "y", "y"))],
        ],
    );
    let mut all = trees(&named.s, 5, false);
    all.extend(trees(&named.s, 5, true));
    let mut census = Census::default();
    check(&named, &schema_graphs(&named.s), &all, &mut census);
    assert_eq!(census.composed, 1);
}

/// `a` and `b` lead to `x` and `y` through `d`, which the first migration
/// drops, and the second drops the edge from `a` to `x` that the first
/// contracts to: every edge through `d` is on a walk that stays.
#[test]
fn a_contraction_whose_every_edge_is_on_a_walk_that_stays_is_refused() {
    let e = |a, b| edge(a, b, None);
    let same = |v: &'static str| (v, v);
    let id = |x: Edge| (x.clone(), x);
    let case = fixed(
        [
            (
                &["a", "b", "d", "x", "y"],
                &[e("a", "d"), e("b", "d"), e("d", "x"), e("d", "y")],
            ),
            (
                &["a", "b", "x", "y"],
                &[e("a", "x"), e("a", "y"), e("b", "x"), e("b", "y")],
            ),
            (
                &["a", "b", "x", "y"],
                &[e("a", "y"), e("b", "x"), e("b", "y")],
            ),
        ],
        [
            &[same("a"), same("b"), same("x"), same("y")],
            &[same("a"), same("b"), same("x"), same("y")],
        ],
        [&[], &[id(e("a", "y")), id(e("b", "x")), id(e("b", "y"))]],
    );
    assert!(matches!(
        case.plans(),
        Some(Err(ComposeRefusal::SeveredContraction { .. }))
    ));
    assert!(no_migration_is_the_sequence(
        &case,
        &names(&["a", "b", "x", "y"]),
        &schema_graphs(&case.s),
        &[]
    ));
}

/// A migration keeps every vertex whose name is an image, so none drops `b`
/// and sends `a` to `b`.
#[test]
fn a_dropped_vertex_whose_name_is_an_image_is_refused() {
    let case = fixed(
        [(&["a", "b"], &[]), (&["x"], &[]), (&["b"], &[])],
        [&[("a", "x")], &[("x", "b")]],
        [&[], &[]],
    );
    assert!(matches!(
        case.plans(),
        Some(Err(ComposeRefusal::DroppedVertexNamesAnImage { vertex })) if vertex == "b"
    ));
    // The only vertex map that sends a node at `a` where the sequence does.
    let m = Migration {
        vertex_map: HashMap::from([("a".into(), "b".into())]),
        ..Migration::empty()
    };
    let plan =
        RestrictPlan::compile(&case.s, &case.u, &compile(&case.s, &case.u, &m).unwrap()).unwrap();
    let (a, b) = (Name::from("a"), Name::from("b"));
    let (view, _) = graph_restrict_with_plan(&graph(&[&a, &b], &[]), &plan).unwrap();
    assert_eq!(view.node_count(), 2);
}

/// Two contractions to one pair of final anchors with different labels: a
/// resolver holds one label for the pair.
#[test]
fn contractions_to_one_pair_of_anchors_with_two_labels_are_refused() {
    let n = |a, b, name| edge(a, b, Some(name));
    let e = |a, b| edge(a, b, None);
    let case = fixed(
        [
            (
                &["a", "a2", "d", "z"],
                &[e("a", "d"), e("a2", "d"), e("d", "z")],
            ),
            (&["a", "a2", "z"], &[n("a", "z", "p"), n("a2", "z", "q")]),
            (&["a", "z"], &[n("a", "z", "p"), n("a", "z", "q")]),
        ],
        [
            &[("a", "a"), ("a2", "a2"), ("z", "z")],
            &[("a", "a"), ("a2", "a"), ("z", "z")],
        ],
        [
            &[],
            &[
                (n("a", "z", "p"), n("a", "z", "p")),
                (n("a2", "z", "q"), n("a", "z", "q")),
            ],
        ],
    );
    assert!(matches!(
        case.plans(),
        Some(Err(ComposeRefusal::ConflictingResolutions { .. }))
    ));
}

/// The first migration merges two fields, and the second drops the field they
/// are merged on: the first refuses a record that holds both.
#[test]
fn fields_merged_by_the_first_migration_and_dropped_by_the_second_are_refused() {
    let n = |a, b, name| edge(a, b, Some(name));
    let case = fixed(
        [
            (&["a", "b", "c"], &[n("a", "b", "x"), n("a", "c", "y")]),
            (&["a", "b"], &[n("a", "b", "x")]),
            (&["a"], &[]),
        ],
        [&[("a", "a"), ("b", "b"), ("c", "b")], &[("a", "a")]],
        [
            &[
                (n("a", "b", "x"), n("a", "b", "x")),
                (n("a", "c", "y"), n("a", "b", "x")),
            ],
            &[],
        ],
    );
    assert!(matches!(
        case.plans(),
        Some(Err(ComposeRefusal::MergedField { .. }))
    ));
    assert!(no_migration_is_the_sequence(
        &case,
        &names(&["a"]),
        &schema_graphs(&case.s),
        &trees(&case.s, 3, false)
    ));
}

// ---------------------------------------------------------------------------
// The randomized differential
// ---------------------------------------------------------------------------

/// A generator of schemas, migrations and instances from one seed.
struct Rng(u64);

impl Rng {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n.max(1)).unwrap()).unwrap()
    }

    fn percent(&mut self, p: usize) -> bool {
        self.below(100) < p
    }

    fn pick<'x, X>(&mut self, items: &'x [X]) -> &'x X {
        let index = self.below(items.len());
        &items[index]
    }

    fn label(&mut self) -> Option<&'static str> {
        *self.pick(&[None, Some("x"), Some("y"), Some("z")])
    }
}

const VERTICES: [&str; 7] = ["v0", "v1", "v2", "v3", "v4", "v5", "v6"];

/// A schema as its vertices, each a leaf or not, and its edges. No edge leaves
/// a leaf.
#[derive(Clone)]
struct Shape {
    vertices: BTreeMap<Name, bool>,
    edges: BTreeSet<Edge>,
}

impl Shape {
    fn random(rng: &mut Rng) -> Self {
        let count = 3 + rng.below(4);
        let vertices: BTreeMap<Name, bool> = VERTICES[..count]
            .iter()
            .map(|v| (Name::from(*v), rng.percent(20)))
            .collect();
        let mut shape = Self {
            vertices,
            edges: BTreeSet::new(),
        };
        for _ in 0..2 + rng.below(8) {
            shape.add_random_edge(rng);
        }
        shape
    }

    fn add_random_edge(&mut self, rng: &mut Rng) {
        let sources: Vec<Name> = self
            .vertices
            .iter()
            .filter(|(_, leaf)| !**leaf)
            .map(|(v, _)| v.clone())
            .collect();
        let targets: Vec<Name> = self.vertices.keys().cloned().collect();
        if sources.is_empty() {
            return;
        }
        let (src, tgt) = (rng.pick(&sources).clone(), rng.pick(&targets).clone());
        let name = if self.vertices[&tgt] {
            Some(rng.label().unwrap_or("w"))
        } else {
            rng.label()
        };
        self.edges.insert(edge(&src, &tgt, name));
    }

    fn schema(&self) -> Schema {
        schema(&self.vertices, &self.edges)
    }
}

/// A migration out of `source`, with the schema it goes to. A dense one keeps
/// names, and its target has most edges, so it contracts often and resolves
/// most contractions.
fn random_migration(rng: &mut Rng, source: &Shape, dense: bool) -> (Shape, Migration) {
    let mut target = Shape {
        vertices: BTreeMap::new(),
        edges: BTreeSet::new(),
    };
    let mut m = Migration::empty();
    for (vertex, leaf) in &source.vertices {
        if rng.percent(35) {
            continue;
        }
        let image = if rng.percent(if dense { 95 } else { 75 }) {
            vertex.clone()
        } else {
            Name::from(*rng.pick(&VERTICES))
        };
        // A leaf goes to a leaf, and a table to a table.
        if *target.vertices.entry(image.clone()).or_insert(*leaf) == *leaf {
            m.vertex_map.insert(vertex.clone(), image);
        }
    }
    for _ in 0..rng.below(2).max(usize::from(target.vertices.is_empty())) {
        target
            .vertices
            .entry(Name::from(*rng.pick(&VERTICES)))
            .or_insert(false);
    }
    for edge_ in &source.edges {
        let ends = m
            .vertex_map
            .get(&edge_.src)
            .zip(m.vertex_map.get(&edge_.tgt))
            .map(|(a, b)| (a.clone(), b.clone()));
        let Some((a, b)) = ends else {
            if rng.percent(25) {
                m.severed.insert(edge_.clone());
            }
            continue;
        };
        match rng.below(10) {
            0..5 => {
                let name = if rng.percent(if dense { 95 } else { 70 }) {
                    edge_.name.clone()
                } else if target.vertices[&b] {
                    Some(Name::from(rng.label().unwrap_or("w")))
                } else {
                    rng.label().map(Name::from)
                };
                let image = edge(&a, &b, name.as_deref());
                target.edges.insert(image.clone());
                m.edge_map.insert(edge_.clone(), image);
            }
            5..7 => {
                target.edges.insert(edge(&a, &b, edge_.name.as_deref()));
            }
            7..9 => {}
            _ => {
                m.severed.insert(edge_.clone());
                if rng.percent(50) {
                    target.edges.insert(edge(&a, &b, edge_.name.as_deref()));
                }
            }
        }
    }
    for _ in 0..rng.below(5) {
        target.add_random_edge(rng);
    }
    if dense {
        let vertices: Vec<(Name, bool)> = target
            .vertices
            .iter()
            .map(|(v, leaf)| (v.clone(), *leaf))
            .collect();
        for (a, leaf) in &vertices {
            for (b, _) in &vertices {
                if !leaf && rng.percent(65) && target.schema().edges_between(a, b).is_empty() {
                    target
                        .edges
                        .insert(edge(a, b, rng.label().filter(|_| rng.percent(50))));
                }
            }
        }
    }
    let edges: Vec<Edge> = target.edges.iter().cloned().collect();
    if !edges.is_empty() {
        for _ in 0..rng.below(4) {
            let label = rng.pick(&edges).clone();
            m.resolver
                .insert((label.src.clone(), label.tgt.clone()), label);
        }
    }
    (target, m)
}

fn random_case(rng: &mut Rng) -> Case {
    let dense = rng.percent(50);
    let s = Shape::random(rng);
    let (t, m1) = random_migration(rng, &s, dense);
    let (u, m2) = random_migration(rng, &t, dense);
    Case {
        s: s.schema(),
        t: t.schema(),
        u: u.schema(),
        m1,
        m2,
    }
}

fn random_graph(rng: &mut Rng, s: &Schema) -> GInstance {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let anchors: Vec<&Name> = (0..=rng.below(6)).map(|_| *rng.pick(&vertices)).collect();
    let mut edges = Vec::new();
    for (i, a) in (0u32..).zip(&anchors) {
        for (j, b) in (0u32..).zip(&anchors) {
            for label in &labels {
                if label.src == **a && label.tgt == **b && rng.percent(35) {
                    edges.push((i, j, (*label).clone()));
                }
            }
        }
    }
    graph(&anchors, &edges)
}

fn random_tree(rng: &mut Rng, s: &Schema) -> WInstance {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let mut anchors = vec![(*rng.pick(&vertices)).clone()];
    let mut arcs = Vec::new();
    for _ in 0..rng.below(9) {
        let parent = rng.below(anchors.len());
        let out: Vec<&&Edge> = labels
            .iter()
            .filter(|label| label.src == anchors[parent])
            .collect();
        if out.is_empty() {
            continue;
        }
        let label: Edge = (**rng.pick(&out)).clone();
        arcs.push((
            u32::try_from(parent).unwrap(),
            u32::try_from(anchors.len()).unwrap(),
            label.clone(),
        ));
        anchors.push(label.tgt);
    }
    tree(&anchors, &arcs, rng.percent(50))
}

fn random_table(rng: &mut Rng, s: &Schema) -> FInstance {
    let protocol = protocol();
    let mut instance = FInstance::new();
    // A schema with two columns of one name has no relational form, and no
    // table plan either.
    let Ok(rel) = panproto_inst::RelSchema::new(s, &protocol) else {
        return instance;
    };
    let tables: Vec<&Name> = rel.tables().iter().collect();
    if tables.is_empty() {
        return instance;
    }
    let mut rows: Vec<(RowId, Name)> = Vec::new();
    for _ in 0..=rng.below(6) {
        let table = *rng.pick(&tables);
        let mut row = HashMap::new();
        for column in rel.columns(table).keys() {
            if rng.percent(70) {
                row.insert(
                    column.clone(),
                    Value::Str(format!("{column}{}", rows.len())),
                );
            }
        }
        let id = instance.push_row(table.clone(), row).unwrap();
        rows.push((id, table.clone()));
    }
    let mut relations: Vec<&Edge> = rel.relations().iter().collect();
    relations.sort();
    for (a, at) in &rows {
        for (b, bt) in &rows {
            for relation in &relations {
                if relation.src == *at && relation.tgt == *bt && rng.percent(40) {
                    instance = instance
                        .with_foreign_key((*relation).clone(), [(*a, *b)])
                        .unwrap();
                }
            }
        }
    }
    instance
}

/// The table plans of the three migrations, when each compiles for tables.
fn table_plans(case: &Case) -> Option<[RestrictPlan; 3]> {
    let protocol = protocol();
    let protocols = BoundaryProtocols {
        src: &protocol,
        tgt: &protocol,
    };
    let plan = |src: &Schema, tgt: &Schema, m: &Migration| {
        let compiled = compile(src, tgt, m).ok()?;
        RestrictPlan::compile_for_tables(src, tgt, &compiled, protocols).ok()
    };
    let composite = compose(&case.m1, &case.m2, &case.s, &case.t, &case.u).ok()?;
    Some([
        plan(&case.s, &case.t, &case.m1)?,
        plan(&case.t, &case.u, &case.m2)?,
        plan(&case.s, &case.u, &composite)?,
    ])
}

fn check_tables(case: &Case, tables: &[FInstance], census: &mut Census) {
    let Some([first, second, whole]) = table_plans(case) else {
        return;
    };
    for source in tables {
        let sequential = functor_restrict_finite_with_plan(source, &first)
            .and_then(|(middle, _)| functor_restrict_finite_with_plan(&middle, &second))
            .ok()
            .map(|(view, _)| table_view(&view));
        let single = functor_restrict_finite_with_plan(source, &whole)
            .ok()
            .map(|(view, _)| table_view(&view));
        census.tables += 1;
        census.defined += usize::from(single.is_some());
        assert!(
            sequential == single,
            "{case}\ntable {source:?}\nsequential {sequential:?}\nsingle {single:?}"
        );
    }
}

fn check_random(seed: u64, census: &mut Census) {
    let mut rng = Rng(seed);
    let case = random_case(&mut rng);
    let graphs: Vec<GInstance> = (0..12).map(|_| random_graph(&mut rng, &case.s)).collect();
    let trees: Vec<WInstance> = (0..12).map(|_| random_tree(&mut rng, &case.s)).collect();
    let tables: Vec<FInstance> = (0..8).map(|_| random_table(&mut rng, &case.s)).collect();
    check(&case, &graphs, &trees, census);
    check_tables(&case, &tables, census);
}

#[test]
fn the_composite_is_the_sequence_on_random_triples() {
    let mut census = Census::default();
    for seed in 0..40_000 {
        check_random(seed, &mut census);
    }
    println!("{census:?}");
    assert!(
        census.composed > 5_000 && census.tables > 5_000,
        "{census:?}"
    );
    for reason in [
        "ConflictingResolutions",
        "DroppedVertexNamesAnImage",
        "MergedField",
        "SeveredContraction",
        "TwoRoutes",
        "UnresolvedBeforeDrop",
        "UnresolvedBecomesResolved",
    ] {
        assert!(census.refused.contains_key(reason), "{reason}: {census:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn the_composite_is_the_sequence_on_triples_from_new_seeds(seed in any::<u64>()) {
        check_random(seed, &mut Census::default());
    }
}

// ---------------------------------------------------------------------------
// Units and associativity
// ---------------------------------------------------------------------------

fn identity(s: &Schema) -> Migration {
    let vertices: Vec<Name> = s.vertices.keys().cloned().collect();
    let edges: Vec<Edge> = s.edges.keys().cloned().collect();
    Migration::identity(&vertices, &edges)
}

#[test]
fn the_identity_is_a_unit_and_composition_is_associative() {
    let mut units = 0;
    let mut triples = 0;
    for seed in 0..12_000u64 {
        let mut rng = Rng(seed ^ 0x5EED);
        let s = Shape::random(&mut rng);
        let dense = rng.percent(50);
        let (t, m1) = random_migration(&mut rng, &s, dense);
        let (u, m2) = random_migration(&mut rng, &t, dense);
        let (w, m3) = random_migration(&mut rng, &u, dense);
        let (s, t, u, w) = (s.schema(), t.schema(), u.schema(), w.schema());
        let graphs: Vec<GInstance> = (0..6).map(|_| random_graph(&mut rng, &s)).collect();
        let trees: Vec<WInstance> = (0..6).map(|_| random_tree(&mut rng, &s)).collect();
        let plan = |tgt: &Schema, m: &Migration| {
            RestrictPlan::compile(&s, tgt, &compile(&s, tgt, m).ok()?).ok()
        };
        let same = |one: &RestrictPlan, other: &RestrictPlan, what: &str| {
            for g in &graphs {
                assert!(
                    single_graph(one, g) == single_graph(other, g),
                    "{what} {seed}"
                );
            }
            for tree in &trees {
                assert!(
                    single_tree(one, tree) == single_tree(other, tree),
                    "{what} {seed}"
                );
            }
        };
        if let Some(alone) = plan(&t, &m1) {
            for (composite, what) in [
                (compose(&identity(&s), &m1, &s, &s, &t), "left unit"),
                (compose(&m1, &identity(&t), &s, &t, &t), "right unit"),
            ] {
                let composite = composite.unwrap_or_else(|e| panic!("{what} {seed}: {e}"));
                same(&alone, &plan(&t, &composite).expect("a plan"), what);
                units += 1;
            }
        }
        let left = compose(&m1, &m2, &s, &t, &u).and_then(|m| compose(&m, &m3, &s, &u, &w));
        let right = compose(&m2, &m3, &t, &u, &w).and_then(|m| compose(&m1, &m, &s, &t, &w));
        if let (Ok(left), Ok(right)) = (left, right) {
            same(
                &plan(&w, &left).expect("a plan"),
                &plan(&w, &right).expect("a plan"),
                "associativity",
            );
            triples += 1;
        }
    }
    println!("{units} unit laws, {triples} associated triples");
    assert!(units > 1_000 && triples > 500, "{units} {triples}");
}
