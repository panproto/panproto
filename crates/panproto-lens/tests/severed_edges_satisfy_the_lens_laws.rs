#![allow(clippy::expect_used, clippy::unwrap_used)]
//! A lens that severs edges restores what it dropped: the law gates hold on
//! every small tree and graph, over every severing migration of the release
//! scope of restriction, and `remove_field` keeps a removed field in the
//! complement.

use std::collections::{BTreeSet, HashMap};

use panproto_gat::Name;
use panproto_inst::value::FieldPresence;
use panproto_inst::{GInstance, Node, Value, WInstance};
use panproto_lens::laws::check_laws_report;
use panproto_lens::protolens::{combinators, elementary};
use panproto_lens::{GraphShape, Lens, LensError, ProtolensChain, TreeShape, get, graph_lens, put};
use panproto_schema::{Edge, Protocol, Schema, SchemaBuilder};

fn edge(src: &str, tgt: &str, name: Option<&str>) -> Edge {
    Edge {
        src: src.into(),
        tgt: tgt.into(),
        kind: "prop".into(),
        name: name.map(Name::from),
    }
}

fn schema(vertices: &[&str], edges: &[Edge]) -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol);
    for vertex in vertices {
        builder = builder.vertex(vertex, "object", None).unwrap();
    }
    for edge in edges {
        builder = builder
            .edge(&edge.src, &edge.tgt, &edge.kind, edge.name.as_deref())
            .unwrap();
    }
    builder.build().unwrap()
}

/// Every lens over `s` that keeps some of its vertices, whose target has the
/// edges between them, and that severs a nonempty set of edges.
fn severing_lenses(s: &Schema) -> Vec<Lens> {
    let mut vertices: Vec<Name> = s.vertices.keys().cloned().collect();
    vertices.sort();
    let mut edges: Vec<Edge> = s.edges.keys().cloned().collect();
    edges.sort();
    let mut out = Vec::new();
    for keep in 1u32..1 << vertices.len() {
        let kept: BTreeSet<Name> = (0..vertices.len())
            .filter(|i| keep >> i & 1 == 1)
            .map(|i| vertices[i].clone())
            .collect();
        let within: Vec<Edge> = edges
            .iter()
            .filter(|e| kept.contains(&e.src) && kept.contains(&e.tgt))
            .cloned()
            .collect();
        let names: Vec<&str> = kept.iter().map(Name::as_str).collect();
        let target = schema(&names, &within);
        for cut in 1u32..1 << edges.len() {
            out.push(Lens {
                compiled: panproto_inst::CompiledMigration {
                    surviving_verts: kept.iter().cloned().collect(),
                    surviving_edges: within.iter().cloned().collect(),
                    severed: (0..edges.len())
                        .filter(|i| cut >> i & 1 == 1)
                        .map(|i| edges[i].clone())
                        .collect(),
                    ..panproto_inst::CompiledMigration::default()
                },
                src_schema: s.clone(),
                tgt_schema: target.clone(),
            });
        }
    }
    out
}

/// The anchors and arcs of a tree that is still growing.
type Grown = (Vec<Name>, Vec<(u32, u32, Edge)>);

/// Every tree over `s` with at most `nodes` nodes.
fn trees(s: &Schema, nodes: usize) -> Vec<WInstance> {
    let mut vertices: Vec<&Name> = s.vertices.keys().collect();
    vertices.sort();
    let mut labels: Vec<&Edge> = s.edges.keys().collect();
    labels.sort();
    let mut out = Vec::new();
    let mut growing: Vec<Grown> = vertices
        .iter()
        .map(|v| (vec![(*v).clone()], Vec::new()))
        .collect();
    while let Some((anchors, arcs)) = growing.pop() {
        if anchors.len() < nodes {
            let first = arcs.last().map_or(0, |(parent, _, _)| *parent);
            let child = u32::try_from(anchors.len()).unwrap();
            for (parent, anchor) in (0u32..).zip(&anchors).skip(first as usize) {
                for label in labels.iter().filter(|label| label.src == *anchor) {
                    let (mut anchors, mut arcs) = (anchors.clone(), arcs.clone());
                    anchors.push(label.tgt.clone());
                    arcs.push((parent, child, (*label).clone()));
                    growing.push((anchors, arcs));
                }
            }
        }
        let nodes: HashMap<u32, Node> = (0u32..)
            .zip(&anchors)
            .map(|(id, anchor)| (id, Node::new(id, anchor.clone())))
            .collect();
        out.push(WInstance::new(nodes, arcs, vec![], 0, anchors[0].clone()));
    }
    out
}

/// Checks the law gates of `lens` at each of `sources` as a tree and as a graph,
/// and counts those on which get is defined.
fn law_gates_pass(lens: &Lens, sources: &[WInstance]) -> (usize, usize) {
    let (mut trees, mut graphs) = (0, 0);
    for source in sources {
        if get(lens, source).is_ok() {
            let report = check_laws_report::<TreeShape>(lens, source, &());
            assert!(
                report.is_ok(),
                "{:?}\n{source:?}\n{report:?}",
                lens.compiled
            );
            trees += 1;
        }
        let graph = GInstance::from_wtype(source).unwrap();
        if graph_lens::get(lens, &graph).is_ok() {
            let report = check_laws_report::<GraphShape>(lens, &graph, &());
            assert!(
                report.is_ok(),
                "{:?}\n{source:?}\n{report:?}",
                lens.compiled
            );
            graphs += 1;
        }
    }
    (trees, graphs)
}

#[test]
fn every_severing_lens_passes_the_law_gates_on_every_small_tree_and_graph() {
    let pool = [
        edge("a", "b", Some("ab")),
        edge("b", "c", Some("bc")),
        edge("a", "c", Some("ac")),
        edge("c", "b", None),
    ];
    let mut cases: Vec<(Lens, Vec<WInstance>)> = Vec::new();
    for bits in 1u32..1 << pool.len() {
        let chosen: Vec<Edge> = (0..pool.len())
            .filter(|i| bits >> i & 1 == 1)
            .map(|i| pool[i].clone())
            .collect();
        if chosen.len() > 3 {
            continue;
        }
        let s = schema(&["a", "b", "c"], &chosen);
        let sources = trees(&s, 3);
        cases.extend(
            severing_lenses(&s)
                .into_iter()
                .map(|lens| (lens, sources.clone())),
        );
    }
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let (trees_passed, graphs_passed) = std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers)
            .map(|worker| {
                let cases = &cases;
                scope.spawn(move || {
                    let (mut trees, mut graphs) = (0usize, 0usize);
                    for (lens, sources) in cases.iter().skip(worker).step_by(workers) {
                        let passed = law_gates_pass(lens, sources);
                        trees += passed.0;
                        graphs += passed.1;
                    }
                    (trees, graphs)
                })
            })
            .collect();
        let mut sum = (0usize, 0usize);
        for worker in running {
            let part = worker.join().unwrap();
            sum = (sum.0 + part.0, sum.1 + part.1);
        }
        sum
    });
    println!(
        "{} lenses, {trees_passed} trees, {graphs_passed} graphs",
        cases.len()
    );
    assert!(trees_passed > 1_000 && graphs_passed > 1_000);
}

// ---------------------------------------------------------------------------
// remove_field
// ---------------------------------------------------------------------------

/// A record body with an optional author and a list of tags, both of them
/// labels, as a lexicon with a shared definition gives.
fn note() -> Schema {
    note_without(&[])
}

/// [`note`] without some of its vertices.
fn note_without(gone: &[&str]) -> Schema {
    let protocol = Protocol::default();
    let vertices = [
        ("body", "object"),
        ("body.text", "string"),
        ("body.author", "ref"),
        ("body.tags", "array"),
        ("body.tags:items", "ref"),
        ("label", "object"),
        ("label.name", "string"),
    ];
    let edges = [
        ("body", "body.text", "prop", Some("text")),
        ("body", "body.author", "prop", Some("author")),
        ("body", "body.tags", "prop", Some("tags")),
        ("body.author", "label", "ref", None),
        ("body.tags", "body.tags:items", "item", None),
        ("body.tags:items", "label", "ref", None),
        ("label", "label.name", "prop", Some("name")),
    ];
    let mut builder = SchemaBuilder::new(&protocol);
    for (vertex, kind) in vertices {
        if !gone.contains(&vertex) {
            builder = builder.vertex(vertex, kind, None).unwrap();
        }
    }
    for (src, tgt, kind, name) in edges {
        if gone.contains(&src) || gone.contains(&tgt) {
            continue;
        }
        builder = builder.edge(src, tgt, kind, name).unwrap();
    }
    builder.build().unwrap()
}

/// A record with one author and `tags` tags.
fn note_record(tags: u32) -> WInstance {
    let s = note();
    let label_of = |src: &str, tgt: &str| s.edges_between(src, tgt)[0].clone();
    let text = |v: &str| FieldPresence::Present(Value::Str(v.to_owned()));
    let mut nodes = HashMap::from([
        (0, Node::new(0, "body")),
        (1, Node::new(1, "body.text").with_value(text("hi"))),
        (2, Node::new(2, "body.author")),
        (3, Node::new(3, "label")),
        (4, Node::new(4, "label.name").with_value(text("a"))),
        (5, Node::new(5, "body.tags")),
    ]);
    let mut arcs = vec![
        (0, 1, label_of("body", "body.text")),
        (0, 2, label_of("body", "body.author")),
        (2, 3, label_of("body.author", "label")),
        (3, 4, label_of("label", "label.name")),
        (0, 5, label_of("body", "body.tags")),
    ];
    for tag in 0..tags {
        let base = 6 + 3 * tag;
        nodes.insert(base, Node::new(base, "body.tags:items"));
        nodes.insert(base + 1, Node::new(base + 1, "label"));
        nodes.insert(
            base + 2,
            Node::new(base + 2, "label.name").with_value(text(&format!("t{tag}"))),
        );
        arcs.push((5, base, label_of("body.tags", "body.tags:items")));
        arcs.push((base, base + 1, label_of("body.tags:items", "label")));
        arcs.push((base + 1, base + 2, label_of("label", "label.name")));
    }
    WInstance::new(nodes, arcs, vec![], 0, "body".into())
}

fn removing() -> Lens {
    combinators::remove_field("body.tags")
        .instantiate(&note(), &Protocol::default())
        .unwrap()
}

#[test]
fn remove_field_drops_the_field_and_what_lies_below_it() {
    let lens = removing();
    assert_eq!(
        lens.compiled.severed,
        BTreeSet::from([note().edges_between("body", "body.tags")[0].clone()])
    );
    let bare = get(&lens, &note_record(0)).unwrap().0;
    for tags in 0..3 {
        let source = note_record(tags);
        let (view, complement) = get(&lens, &source).unwrap();
        assert_eq!(
            view.nodes.keys().copied().collect::<BTreeSet<u32>>(),
            bare.nodes.keys().copied().collect::<BTreeSet<u32>>()
        );
        assert_eq!(view.arcs, bare.arcs);
        // The labels below the tags are in the complement, whose vertex
        // survives below the author.
        assert_eq!(complement.dropped_nodes.len(), 1 + 3 * tags as usize);
        let report = check_laws_report::<TreeShape>(&lens, &source, &());
        assert!(report.is_ok(), "{report:?}");
        let mut edited = view;
        edited.nodes.get_mut(&4).unwrap().value =
            Some(FieldPresence::Present(Value::Str("b".into())));
        let restored = put(&lens, &edited, &complement).unwrap();
        assert_eq!(restored.nodes.len(), source.nodes.len());
        assert_eq!(restored.arcs, source.arcs);
        let graph = GInstance::from_wtype(&source).unwrap();
        let report = check_laws_report::<GraphShape>(&lens, &graph, &());
        assert!(report.is_ok(), "{report:?}");
    }
}

#[test]
fn removing_another_field_keeps_the_edited_order_of_array_items() {
    let lens = combinators::remove_field("body.author")
        .instantiate(&note(), &Protocol::default())
        .unwrap();
    let source = note_record(2);
    let (view, complement) = get(&lens, &source).unwrap();
    let array = 5;
    assert_eq!(view.children_map[&array].as_slice(), &[6, 9]);
    assert!(!view.nodes.contains_key(&2));

    let mut arcs = view.arcs;
    let indices: Vec<_> = arcs
        .iter()
        .enumerate()
        .filter_map(|(i, (parent, _, _))| (*parent == array).then_some(i))
        .collect();
    let [first, second] = indices[..] else {
        panic!("the view should have two array items");
    };
    assert_eq!(arcs[first].2, arcs[second].2);
    arcs.swap(first, second);
    let edited = WInstance::new(view.nodes, arcs, view.fans, view.root, view.schema_root);

    let restored = put(&lens, &edited, &complement).unwrap();
    assert_eq!(restored.nodes[&4].value, source.nodes[&4].value);
    assert_eq!(restored.children_map[&array].as_slice(), &[9, 6]);
    let (shown, _) = get(&lens, &restored).unwrap();
    assert_eq!(shown.children_map[&array], edited.children_map[&array]);
}

/// `drop_sort` contracts across the field, which the target does not resolve,
/// and says what a migration may do about it.
#[test]
fn drop_sort_still_contracts() {
    let lens = ProtolensChain::new(vec![elementary::drop_sort("body.tags")])
        .instantiate(&note(), &Protocol::default())
        .unwrap();
    assert!(lens.compiled.severed.is_empty());
    let error = get(&lens, &note_record(1)).unwrap_err();
    assert!(matches!(error, LensError::Restrict(_)));
    assert!(error.to_string().contains("sever"), "{error}");
}

/// Removing a field with nothing that survives below it severs nothing: no
/// contraction could run along an edge into it.
#[test]
fn removing_a_leaf_severs_nothing() {
    let lens = combinators::remove_field("body.text")
        .instantiate(&note(), &Protocol::default())
        .unwrap();
    assert!(lens.compiled.severed.is_empty());
}

/// A lens from a schema diff severs the edges into the removed field, where
/// no contraction through them resolves, and contracts where one does.
#[test]
fn a_diff_lens_severs_exactly_where_no_contraction_resolves() {
    let old = note();
    let new = note_without(&["body.tags", "body.tags:items"]);
    let removed = |old: &Schema, new: &Schema| panproto_lens::DiffSpec {
        added_vertices: vec![],
        removed_vertices: {
            let mut gone: Vec<String> = old
                .vertices
                .keys()
                .filter(|v| !new.vertices.contains_key(*v))
                .map(ToString::to_string)
                .collect();
            gone.sort();
            gone
        },
        kind_changes: vec![],
        added_edges: {
            let mut added: Vec<Edge> = new
                .edges
                .keys()
                .filter(|e| !old.edges.contains_key(*e))
                .cloned()
                .collect();
            added.sort();
            added
        },
        removed_edges: {
            let mut gone: Vec<Edge> = old
                .edges
                .keys()
                .filter(|e| !new.edges.contains_key(*e))
                .cloned()
                .collect();
            gone.sort();
            gone
        },
    };
    let lens = panproto_lens::diff_to_protolens(&removed(&old, &new), &old, &new)
        .unwrap()
        .instantiate(&old, &Protocol::default())
        .unwrap();
    assert!(
        lens.compiled
            .severed
            .contains(&old.edges_between("body", "body.tags")[0])
    );
    let (view, _) = get(&lens, &note_record(2)).unwrap();
    assert_eq!(view.node_count(), 5);

    // `a -> d -> b` with `d` removed and `a -> b` added: the pair resolves.
    let old = schema(
        &["a", "b", "d"],
        &[edge("a", "d", Some("d")), edge("d", "b", Some("b"))],
    );
    let new = schema(&["a", "b"], &[edge("a", "b", Some("b"))]);
    let lens = panproto_lens::diff_to_protolens(&removed(&old, &new), &old, &new)
        .unwrap()
        .instantiate(&old, &Protocol::default())
        .unwrap();
    assert!(lens.compiled.severed.is_empty());
    let nodes = HashMap::from([
        (0, Node::new(0, "a")),
        (1, Node::new(1, "d")),
        (2, Node::new(2, "b")),
    ]);
    let source = WInstance::new(
        nodes,
        vec![
            (0, 1, edge("a", "d", Some("d"))),
            (1, 2, edge("d", "b", Some("b"))),
        ],
        vec![],
        0,
        "a".into(),
    );
    let (view, _) = get(&lens, &source).unwrap();
    assert_eq!(view.arcs, vec![(0, 2, edge("a", "b", Some("b")))]);
}
