#![allow(clippy::expect_used, clippy::unwrap_used)]
//! The get of a chain of lens steps is the get of its steps in sequence, on
//! every chain of at most three steps from a pool, over a record whose fields
//! hold values that tell them apart. No field shows the value of another.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use panproto_gat::Name;
use panproto_inst::value::FieldPresence;
use panproto_inst::{Node, Value, WInstance};
use panproto_lens::protolens::{combinators, elementary};
use panproto_lens::{ComplementConstructor, ProtolensChain, get, put};
use panproto_schema::{Edge, Protocol, Schema, SchemaBuilder};

/// A record `r` with the string fields `a` and `b`, and a record field `d` with
/// the string fields `x` and `a`.
fn schema() -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol);
    for (vertex, kind) in [
        ("r", "object"),
        ("r.a", "string"),
        ("r.b", "string"),
        ("r.d", "object"),
        ("r.d.x", "string"),
    ] {
        builder = builder.vertex(vertex, kind, None).unwrap();
    }
    for (src, tgt, name) in [
        ("r", "r.a", "a"),
        ("r", "r.b", "b"),
        ("r", "r.d", "d"),
        ("r.d", "r.d.x", "x"),
    ] {
        builder = builder.edge(src, tgt, "prop", Some(name)).unwrap();
    }
    builder.build().unwrap()
}

fn record() -> WInstance {
    let s = schema();
    let text = |v: &str| FieldPresence::Present(Value::Str(v.to_owned()));
    let edge = |src: &str, tgt: &str| s.edges_between(src, tgt)[0].clone();
    let nodes = HashMap::from([
        (0, Node::new(0, "r")),
        (1, Node::new(1, "r.a").with_value(text("A"))),
        (2, Node::new(2, "r.b").with_value(text("B"))),
        (3, Node::new(3, "r.d")),
        (4, Node::new(4, "r.d.x").with_value(text("X"))),
    ]);
    let arcs = vec![
        (0, 1, edge("r", "r.a")),
        (0, 2, edge("r", "r.b")),
        (0, 3, edge("r", "r.d")),
        (3, 4, edge("r.d", "r.d.x")),
    ];
    WInstance::new(nodes, arcs, vec![], 0, "r".into())
}

fn steps() -> Vec<(&'static str, ProtolensChain)> {
    let one = |step| ProtolensChain::new(vec![step]);
    let text = |v: &str| Value::Str(v.to_owned());
    vec![
        ("remove a", combinators::remove_field("r.a")),
        ("remove b", combinators::remove_field("r.b")),
        ("remove d", combinators::remove_field("r.d")),
        (
            "rename a to c",
            combinators::rename_field("r", "r.a", "a", "c"),
        ),
        (
            "rename b to a",
            combinators::rename_field("r", "r.b", "b", "a"),
        ),
        (
            "add fresh",
            combinators::add_field_with_label("r", "r.fresh", "fresh", "string", text("F")),
        ),
        (
            "add a",
            combinators::add_field_with_label("r", "r.a", "a", "string", text("NEW")),
        ),
        (
            "add a under another vertex",
            combinators::add_field_with_label("r", "r.a2", "a", "string", text("NEW2")),
        ),
        (
            "drop edge a",
            one(elementary::drop_edge("r", "r.a", Some(Name::from("a")))),
        ),
        (
            "add edge c",
            one(elementary::add_edge("r", "r.a", "c", "prop")),
        ),
        (
            "rename kind",
            one(elementary::rename_sort("string", "text")),
        ),
        ("drop d", one(elementary::drop_sort("r.d"))),
        ("hoist x", combinators::hoist_field("r", "r.d", "r.d.x")),
        (
            "nest b",
            combinators::nest_field(
                "r",
                "r.b",
                "r.n",
                "object",
                "prop",
                Some(Name::from("b")),
                "n",
                "b",
            ),
        ),
    ]
}

/// The nodes of a view by the path of names to them, with the vertex and the
/// value of each, and the fields of its own.
fn fields(view: &WInstance) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pending = vec![(view.root, String::new())];
    while let Some((id, path)) = pending.pop() {
        let node = &view.nodes[&id];
        out.entry(path.clone())
            .or_default()
            .push(format!("{}: {:?}", node.anchor, node.value));
        for (name, value) in &node.extra_fields {
            out.entry(format!("{path}.{name}"))
                .or_default()
                .push(format!("{value:?}"));
        }
        for (parent, child, label) in &view.arcs {
            if *parent == id {
                let name = label.name.as_deref().unwrap_or("_");
                pending.push((*child, format!("{path}.{name}")));
            }
        }
    }
    for shown in out.values_mut() {
        shown.sort();
    }
    out
}

/// Gives the leaves of `view` that hold a value a new one, if `edit`.
fn edit_leaves(view: &mut WInstance, edit: bool) {
    for node in view.nodes.values_mut().filter(|_| edit) {
        if let Some(FieldPresence::Present(Value::Str(value))) = &mut node.value {
            value.push('2');
        }
    }
}

/// Whether a step of `chain` changes an edge into a vertex that an earlier step
/// adds. A step that adds a vertex with a default shows the default as a field
/// of the parent node, which no step of its own moves.
fn changes_an_added_field(chain: &ProtolensChain, schema: &Schema, protocol: &Protocol) -> bool {
    let mut running = schema.clone();
    let mut added: BTreeSet<Name> = BTreeSet::new();
    for step in &chain.steps {
        let next = step.target_schema(&running, protocol).unwrap();
        let into = |s: &Schema, v: &Name| -> BTreeSet<Edge> {
            s.incoming_edges(v).iter().cloned().collect()
        };
        if added.iter().any(|v| into(&running, v) != into(&next, v)) {
            return true;
        }
        added.extend(
            next.vertices
                .keys()
                .filter(|v| !running.vertices.contains_key(*v))
                .filter(|v| {
                    matches!(
                        &step.complement_constructor,
                        ComplementConstructor::Composite(_)
                    ) && next.incoming_edges(v).len() == 1
                })
                .cloned(),
        );
        running = next;
    }
    false
}

#[test]
fn every_chain_of_at_most_three_steps_has_the_get_of_its_steps_in_sequence() {
    let (s, protocol, source) = (schema(), Protocol::default(), record());
    let pool = steps();
    let mut words: Vec<Vec<usize>> = vec![];
    for i in 0..pool.len() {
        words.push(vec![i]);
        for j in 0..pool.len() {
            words.push(vec![i, j]);
            for k in 0..pool.len() {
                words.push(vec![i, j, k]);
            }
        }
    }
    let (mut compared, mut moved, mut put_compared) = (0usize, 0usize, 0usize);
    let (mut refused, mut wrong) = (0usize, Vec::new());
    for word in words {
        let names: Vec<&str> = word.iter().map(|i| pool[*i].0).collect();
        let chain = combinators::pipeline(word.iter().map(|i| pool[*i].1.clone()).collect());
        let Ok(path) = chain.instantiate_sequential(&s, &protocol) else {
            continue;
        };
        let sequential = path.get(&source).map(|(view, _)| fields(&view));
        let fused = chain.instantiate(&s, &protocol);
        // A chain that is refused has no get to compare.
        let Ok(fused) = fused else {
            refused += 1;
            continue;
        };
        let single = get(&fused, &source).map(|(view, _)| fields(&view));
        if changes_an_added_field(&chain, &s, &protocol) {
            moved += 1;
            // The view at once shows only fields that the target declares.
            let view = get(&fused, &source).map(|(view, _)| view);
            if let Ok(view) = view {
                for name in view.nodes[&view.root].extra_fields.keys() {
                    let declared = fused
                        .tgt_schema
                        .outgoing_edges("r")
                        .iter()
                        .any(|edge| edge.name.as_deref() == Some(name.as_str()));
                    assert!(declared, "{names:?} shows {name}");
                }
            }
            continue;
        }
        compared += 1;
        match (sequential, single) {
            (Ok(sequential), Ok(single)) if sequential == single => {
                // The put of every view whose leaves hold new values, too.
                for edit in [false, true] {
                    let at_once = {
                        let (mut view, complement) = get(&fused, &source).unwrap();
                        edit_leaves(&mut view, edit);
                        put(&fused, &view, &complement).map(|s| fields(&s))
                    };
                    let in_sequence = {
                        let (mut view, complement) = path.get(&source).unwrap();
                        edit_leaves(&mut view, edit);
                        path.put(&view, &complement).map(|s| fields(&s))
                    };
                    match (&at_once, &in_sequence) {
                        (Ok(a), Ok(b)) if a == b => put_compared += 1,
                        (Err(_), Err(_)) => {}
                        _ => wrong.push(format!(
                            "{names:?}, put, edited {edit}: in sequence {in_sequence:?}, at once {at_once:?}"
                        )),
                    }
                }
            }
            (Err(_), Err(_)) => {}
            (sequential, single) => wrong.push(format!(
                "{names:?}: in sequence {:?}, at once {:?}",
                sequential.map_err(|e| e.to_string()),
                single.map_err(|e| e.to_string())
            )),
        }
    }
    println!(
        "{compared} chains, {put_compared} puts, {moved} chains that change a field they add, \
         {refused} with no one lens"
    );
    assert!(compared > 500, "{compared}");
    assert!(
        wrong.is_empty(),
        "{} chains:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn a_removed_value_does_not_appear_in_an_added_field() {
    let chain = combinators::pipeline(vec![
        combinators::remove_field("r.a"),
        combinators::add_field_with_label(
            "r",
            "r.fresh",
            "fresh",
            "string",
            Value::Str("NEW".to_owned()),
        ),
    ]);
    let lens = chain.instantiate(&schema(), &Protocol::default()).unwrap();
    let view = fields(&get(&lens, &record()).unwrap().0);
    assert_eq!(view[".fresh"], vec!["Str(\"NEW\")".to_owned()]);
    assert!(!view.contains_key(".a"));
}
