#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Inputs on which composition, existence checking or compilation once
//! disagreed with each other or with the migrations in sequence.

use std::collections::HashMap;

use panproto_gat::Name;
use panproto_inst::{Node, RestrictPlan, WInstance, wtype_restrict_with_plan};
use panproto_mig::{
    ComposeError, ComposeRefusal, ExistenceError, Migration, check_existence, compile, compose,
};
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

fn identity(schema: &Schema) -> Migration {
    Migration {
        vertex_map: schema
            .vertices
            .keys()
            .map(|v| (v.clone(), v.clone()))
            .collect(),
        edge_map: schema
            .edges
            .keys()
            .map(|e| (e.clone(), e.clone()))
            .collect(),
        ..Migration::empty()
    }
}

fn migration(vertices: &[&str], edges: &[(Edge, Edge)]) -> Migration {
    Migration {
        vertex_map: vertices
            .iter()
            .map(|v| (Name::from(*v), Name::from(*v)))
            .collect(),
        edge_map: edges.iter().cloned().collect(),
        ..Migration::empty()
    }
}

fn schema_with_wide_hyper_edges() -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol)
        .vertex("t", "table", None)
        .unwrap();
    let mut signature: HashMap<String, String> = HashMap::new();
    for i in 0..11 {
        let column = format!("t.c{i}");
        builder = builder.vertex(&column, "string", None).unwrap();
        builder = builder
            .edge("t", &column, "prop", Some(&format!("c{i}")))
            .unwrap();
        signature.insert(format!("c{i}"), column);
    }
    signature.insert("t".to_owned(), "t".to_owned());
    builder
        .hyper_edge("h", "table", signature.clone(), "t")
        .unwrap()
        .hyper_edge("retargeted", "table", signature, "t")
        .unwrap()
        .build()
        .unwrap()
}

#[test]
fn the_identity_composes_on_a_hyper_edge_of_many_labels() {
    let schema = schema_with_wide_hyper_edges();
    let mut migration = identity(&schema);
    migration.hyper_edge_map.insert("h".into(), "h".into());
    compose(&migration, &migration, &schema, &schema, &schema).expect("the identity is a unit");
}

#[test]
fn retargeting_a_wide_fan_still_hits_the_tabulation_bound() {
    let schema = schema_with_wide_hyper_edges();
    let unchanged = identity(&schema);
    let mut retarget = unchanged.clone();
    retarget.hyper_resolver.insert(
        ("h".into(), vec!["c0".into()]),
        ("retargeted".into(), HashMap::new()),
    );
    let composed = compose(&retarget, &unchanged, &schema, &schema, &schema);
    assert!(
        matches!(
            &composed,
            Err(ComposeError::Inexpressible(ComposeRefusal::FanTooLarge {
                hyper_edge,
                labels: 11,
                limit: 10,
            })) if hyper_edge == "h"
        ),
        "{composed:?}"
    );
}

#[test]
fn existence_reports_what_compilation_refuses_of_severed_edges() {
    let mapped = edge("a", "b", Some("x"));
    let missing = edge("a", "b", Some("y"));
    let schema = schema(&["a", "b"], std::slice::from_ref(&mapped));
    let protocol = Protocol::default();
    let registry = HashMap::new();

    let mut migration = identity(&schema);
    migration.severed.extend([missing.clone(), mapped.clone()]);
    let report = check_existence(&protocol, &schema, &schema, &migration, &registry);
    assert!(!report.valid, "{report:?}");
    assert!(
        matches!(
            report.errors.as_slice(),
            [
                ExistenceError::SeveredEdgeHasImage { edge, image },
                ExistenceError::UndeclaredSeveredEdge { edge: undeclared },
            ] if **edge == mapped && **image == mapped && **undeclared == missing
        ),
        "{report:?}"
    );
    let compiled = compile(&schema, &schema, &migration);
    assert!(
        matches!(
            &compiled,
            Err(ExistenceError::SeveredEdgeHasImage { edge, image })
                if **edge == mapped && **image == mapped
        ),
        "{compiled:?}"
    );

    migration.severed.remove(&mapped);
    let compiled = compile(&schema, &schema, &migration);
    assert!(
        matches!(
            &compiled,
            Err(ExistenceError::UndeclaredSeveredEdge { edge }) if **edge == missing
        ),
        "{compiled:?}"
    );

    migration.severed.remove(&missing);
    migration.edge_map.remove(&mapped);
    migration.severed.insert(mapped);
    let report = check_existence(&protocol, &schema, &schema, &migration, &registry);
    assert!(report.valid, "{report:?}");
    assert!(compile(&schema, &schema, &migration).is_ok());
}

#[test]
fn a_relabel_exposes_the_sibling_order_of_an_accepted_prefix() {
    let (ad, dx) = (edge("a", "d", Some("d")), edge("d", "x", Some("x")));
    let (aq, qy) = (edge("a", "q", Some("q")), edge("q", "y", Some("y")));
    let (ax, ay) = (edge("a", "x", Some("x")), edge("a", "y", None));
    let axu = edge("a", "x", None);
    let s = schema(
        &["a", "d", "x", "q", "y"],
        &[ad.clone(), dx.clone(), aq.clone(), qy.clone()],
    );
    let t = schema(&["a", "x", "q", "y"], &[ax.clone(), aq.clone(), qy.clone()]);
    let u = schema(&["a", "x", "y"], &[ax.clone(), ay.clone()]);
    let w = schema(&["a", "x", "y"], &[axu.clone(), ay.clone()]);
    let m1 = migration(
        &["a", "x", "q", "y"],
        &[(aq.clone(), aq.clone()), (qy.clone(), qy.clone())],
    );
    let m2 = migration(&["a", "x", "y"], &[(ax.clone(), ax.clone())]);
    let m3 = migration(&["a", "x", "y"], &[(ax, axu), (ay.clone(), ay)]);
    let nodes: HashMap<u32, Node> = [(0, "a"), (1, "d"), (2, "q"), (3, "y"), (4, "x")]
        .into_iter()
        .map(|(id, anchor)| (id, Node::new(id, anchor)))
        .collect();
    let arcs = vec![(0, 1, ad), (1, 4, dx), (0, 2, aq), (2, 3, qy)];
    let source = WInstance::new(nodes, arcs, vec![], 0, "a".into());
    let run = |m: &Migration, s: &Schema, t: &Schema, i: &WInstance| {
        let compiled = compile(s, t, m).unwrap();
        let plan = RestrictPlan::compile(s, t, &compiled).unwrap();
        wtype_restrict_with_plan(i, &plan).map(|(view, _)| view)
    };
    let first_view = run(&m1, &s, &t, &source).unwrap();
    let second_view = run(&m2, &t, &u, &first_view).unwrap();
    let sequence = run(&m3, &u, &w, &second_view).unwrap();
    let root_children = |view: &WInstance| {
        view.arcs
            .iter()
            .filter_map(|(parent, child, _)| (*parent == 0).then_some(*child))
            .collect::<Vec<_>>()
    };

    // The prefix's observation permits the swap because x has a named arc.
    // A path composer cannot reuse that prefix once the final relabel makes
    // x unnamed and the sibling order observable.
    let prefix = compose(&m1, &m2, &s, &t, &u).unwrap();
    let left_fold = compose(&prefix, &m3, &s, &u, &w).unwrap();
    assert_eq!(root_children(&sequence), [4, 3]);
    assert_eq!(
        root_children(&run(&left_fold, &s, &w, &source).unwrap()),
        [3, 4],
    );

    let suffix = compose(&m2, &m3, &t, &u, &w).unwrap();
    let right_fold = compose(&m1, &suffix, &s, &t, &w);
    assert!(
        matches!(
            &right_fold,
            Err(ComposeError::Inexpressible(ComposeRefusal::SiblingOrder { vertex }))
                if vertex == "a"
        ),
        "{right_fold:?}",
    );
}
