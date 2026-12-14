//! Composing migrations must land their fan resolvers in the first one's label
//! space.
//!
//! `compose(m1, m2)` is a migration `S -> U`, so every key it holds is read
//! against `S` data: the label set that selects an entry, and the label
//! remapping's own keys, which name the children of an `S` fan. An entry of
//! `m2` that names labels of the middle schema would never match anything the
//! composite is applied to.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a fixture that will not build is a defect in this file"
)]

use std::collections::HashMap;

use panproto_gat::Name;
use panproto_inst::{Fan, GInstance, Node, RestrictPlan, WInstance};
use panproto_mig::{ComposeError, ComposeRefusal, Migration, compile, compose};
use panproto_schema::{Protocol, Schema, SchemaBuilder};

/// A schema over `root` and `children`, with a hyper-edge `id` whose label `l`
/// is at the vertex `v` for each `(l, v)`.
fn schema(id: &str, labels: &[(&str, &str)]) -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol)
        .vertex("root", "record", None)
        .unwrap();
    for (_, vertex) in labels {
        builder = builder.vertex(vertex, "record", None).unwrap();
    }
    let mut signature: HashMap<String, String> = labels
        .iter()
        .map(|(l, v)| ((*l).to_owned(), (*v).to_owned()))
        .collect();
    signature.insert("parent".to_owned(), "root".to_owned());
    builder
        .hyper_edge(id, "fan", signature, "parent")
        .unwrap()
        .build()
        .unwrap()
}

fn keeping(vertices: &[&str]) -> Migration {
    let mut m = Migration::empty();
    for v in vertices {
        m.vertex_map.insert(Name::from(*v), Name::from(*v));
    }
    m
}

fn resolving(mut m: Migration, from: (&str, &[&str]), to: (&str, &[(&str, &str)])) -> Migration {
    m.hyper_resolver.insert(
        (
            Name::from(from.0),
            from.1.iter().map(|l| Name::from(*l)).collect(),
        ),
        (
            Name::from(to.0),
            to.1.iter()
                .map(|(a, b)| (Name::from(*a), Name::from(*b)))
                .collect(),
        ),
    );
    m
}

/// `m1` retargets `fan` to `fan_mid` and its labels `a`, `b` to `A`, `B`;
/// `m2` retargets `fan_mid` to `fan_out` and `A`, `B` to `x`, `y`.
fn steps() -> ([Schema; 3], Migration, Migration) {
    let schemas = [
        schema("fan", &[("a", "p"), ("b", "q")]),
        schema("fan_mid", &[("A", "p"), ("B", "q")]),
        schema("fan_out", &[("x", "p"), ("y", "q")]),
    ];
    let vertices = ["root", "p", "q"];
    let m1 = resolving(
        keeping(&vertices),
        ("fan", &["a", "b"]),
        ("fan_mid", &[("a", "A"), ("b", "B")]),
    );
    let m2 = resolving(
        keeping(&vertices),
        ("fan_mid", &["A", "B"]),
        ("fan_out", &[("A", "x"), ("B", "y")]),
    );
    (schemas, m1, m2)
}

#[test]
fn every_entry_is_keyed_and_renamed_in_source_labels() {
    let ([s, t, u], m1, m2) = steps();
    let composed = compose(&m1, &m2, &s, &t, &u).expect("the two migrations compose");
    for ((hyper_edge, labels), (target, renames)) in &composed.hyper_resolver {
        assert_eq!(*hyper_edge, Name::from("fan"));
        assert_eq!(*target, Name::from("fan_out"));
        for label in labels {
            let last = match label.as_str() {
                "a" => "x",
                "b" => "y",
                other => panic!("`{other}` is no label of the source hyper-edge"),
            };
            assert_eq!(renames.get(label), Some(&Name::from(last)));
        }
    }
    let both = (Name::from("fan"), vec![Name::from("a"), Name::from("b")]);
    assert!(composed.hyper_resolver.contains_key(&both));
}

/// Every fan of the source hyper-edge, as a tree and as that tree's graph,
/// along the composite and along the two migrations in sequence.
#[test]
fn a_fan_takes_the_labels_the_two_migrations_give_it_in_sequence() {
    let ([s, t, u], m1, m2) = steps();
    let composed = compose(&m1, &m2, &s, &t, &u).expect("the two migrations compose");
    let plan = |src: &Schema, tgt: &Schema, m: &Migration| {
        RestrictPlan::compile(src, tgt, &compile(src, tgt, m).unwrap()).unwrap()
    };
    let (first, second, whole) = (
        plan(&s, &t, &m1),
        plan(&t, &u, &m2),
        plan(&s, &u, &composed),
    );
    for labels in [vec!["a"], vec!["b"], vec!["a", "b"]] {
        let nodes: HashMap<u32, Node> = [(0, "root"), (1, "p"), (2, "q")]
            .into_iter()
            .map(|(id, anchor)| (id, Node::new(id, anchor)))
            .collect();
        let children: HashMap<String, u32> = labels
            .iter()
            .map(|l| ((*l).to_owned(), if *l == "a" { 1 } else { 2 }))
            .collect();
        let fan = Fan {
            hyper_edge_id: "fan".to_owned(),
            parent: 0,
            children,
        };
        let source = WInstance::new(nodes, vec![], vec![fan], 0, Name::from("root"));
        let graph = GInstance::from_wtype(&source).unwrap();
        let in_sequence = panproto_inst::graph_restrict_with_plan(
            &panproto_inst::graph_restrict_with_plan(&graph, &first)
                .unwrap()
                .0,
            &second,
        )
        .unwrap()
        .0;
        let single = panproto_inst::graph_restrict_with_plan(&graph, &whole)
            .unwrap()
            .0;
        assert!(GInstance::identical(&in_sequence, &single), "{labels:?}");
    }
}

#[test]
fn labels_that_one_step_merges_are_merged_by_the_composite() {
    let s = schema("fan", &[("a", "p"), ("b", "q")]);
    let mut t = schema("mid", &[("x", "p")]);
    let u = schema("out", &[("y", "p")]);
    t.vertices.insert("q".into(), s.vertices["q"].clone());
    let mut last = u.clone();
    last.vertices.insert("q".into(), s.vertices["q"].clone());
    let m1 = resolving(
        keeping(&["root", "p", "q"]),
        ("fan", &["a", "b"]),
        ("mid", &[("a", "x"), ("b", "x")]),
    );
    let m2 = resolving(
        keeping(&["root", "p", "q"]),
        ("mid", &["x"]),
        ("out", &[("x", "y")]),
    );
    let composed = compose(&m1, &m2, &s, &t, &last).expect("the two migrations compose");
    let entry =
        &composed.hyper_resolver[&(Name::from("fan"), vec![Name::from("a"), Name::from("b")])];
    assert_eq!(
        *entry,
        (
            Name::from("out"),
            HashMap::from([
                (Name::from("a"), Name::from("y")),
                (Name::from("b"), Name::from("y")),
            ])
        )
    );

    // When the second migration drops one of the merged children, the first
    // refuses a fan that one migration would accept.
    let drops = resolving(
        keeping(&["root", "p"]),
        ("mid", &["x"]),
        ("out", &[("x", "y")]),
    );
    let error = compose(&m1, &drops, &s, &t, &u).unwrap_err();
    assert!(
        matches!(
            error,
            ComposeError::Inexpressible(ComposeRefusal::FanLabelsCollide { .. })
        ),
        "{error}"
    );
}

#[test]
fn a_fan_the_middle_schema_has_no_hyper_edge_for_is_refused() {
    // `fan` keeps its name along the first migration, whose target does not
    // have it, and the final schema does.
    let s = schema("fan", &[("a", "p")]);
    let t = schema("other", &[("a", "p")]);
    let error = compose(
        &keeping(&["root", "p"]),
        &keeping(&["root", "p"]),
        &s,
        &t,
        &s,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            ComposeError::Inexpressible(ComposeRefusal::FanLeavesTarget { .. })
        ),
        "{error}"
    );
}
