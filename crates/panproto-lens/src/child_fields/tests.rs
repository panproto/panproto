//! The cost of the search for the fields children hold, counted in node
//! runs, and the coordinates it searches together.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};

use panproto_expr::{BuiltinOp, Expr, Literal};
use panproto_gat::CoercionClass;
use panproto_inst::value::FieldPresence;
use panproto_inst::{CompiledMigration, FieldTransform, Node, RestrictPlan, Value, WInstance};
use panproto_schema::{Edge, Protocol, Schema, SchemaBuilder};

use super::Search;
use crate::Lens;

fn var(name: &str) -> Expr {
    Expr::Var(name.into())
}

const fn lit(value: i64) -> Expr {
    Expr::Lit(Literal::Int(value))
}

const fn op(op: BuiltinOp, arguments: Vec<Expr>) -> Expr {
    Expr::Builtin(op, arguments)
}

fn rewrite(key: &str, expr: Expr, inverse: Expr) -> FieldTransform {
    FieldTransform::ApplyExpr {
        key: key.to_owned(),
        expr,
        inverse: Some(inverse),
        coercion_class: CoercionClass::Iso,
    }
}

/// `key * 2`, declared inverted by `key / 2`, which no odd value is the
/// image of.
fn doubled(key: &str) -> FieldTransform {
    rewrite(
        key,
        op(BuiltinOp::Mul, vec![var(key), lit(2)]),
        op(BuiltinOp::Div, vec![var(key), lit(2)]),
    )
}

fn edge(src: &str, tgt: &str, kind: &str, name: Option<&str>) -> Edge {
    Edge {
        src: src.into(),
        tgt: tgt.into(),
        kind: kind.into(),
        name: name.map(Into::into),
    }
}

fn lens(schema: Schema, anchor: &str, transforms: Vec<FieldTransform>) -> Lens {
    Lens {
        compiled: CompiledMigration {
            surviving_verts: schema.vertices.keys().cloned().collect::<HashSet<_>>(),
            surviving_edges: schema.edges.keys().cloned().collect(),
            field_transforms: [(anchor.into(), transforms)].into(),
            ..CompiledMigration::default()
        },
        src_schema: schema.clone(),
        tgt_schema: schema,
    }
}

fn leaf(nodes: &mut HashMap<u32, Node>, id: u32, anchor: &str, value: i64) {
    let mut node = Node::new(id, anchor);
    node.value = Some(FieldPresence::Present(Value::Int(value)));
    nodes.insert(id, node);
}

/// A list `s` of `items` records, record `i` holding `n` and `m` equal to
/// `i`; the record of item `i` is node `3 i + 1`, its `n` node `3 i + 2`.
fn list(items: u32) -> (Schema, WInstance) {
    list_keyed(items, false)
}

/// [`list`], with `m` a unique key of the records where `keyed` says so.
fn list_keyed(items: u32, keyed: bool) -> (Schema, WInstance) {
    let protocol = Protocol::default();
    let key = panproto_schema::Key {
        id: "m".into(),
        parts: vec![panproto_schema::KeyPart::Path(vec![edge(
            "r",
            "r.m",
            "prop",
            Some("m"),
        )])],
        role: panproto_schema::KeyRole::Unique,
        scope: panproto_schema::KeyScope::Document,
        equality: Vec::new(),
    };
    let schema = SchemaBuilder::new(&protocol)
        .vertex("s", "object", None)
        .and_then(|b| b.vertex("r", "object", None))
        .and_then(|b| b.vertex("r.n", "integer", None))
        .and_then(|b| b.vertex("r.m", "integer", None))
        .and_then(|b| b.edge("s", "r", "item", None))
        .and_then(|b| b.edge("r", "r.n", "prop", Some("n")))
        .and_then(|b| b.edge("r", "r.m", "prop", Some("m")))
        .map(|b| if keyed { b.key("r", key) } else { b })
        .and_then(SchemaBuilder::build)
        .unwrap();
    let mut nodes = HashMap::from([(0, Node::new(0, "s"))]);
    let mut arcs = Vec::new();
    for item in 0..items {
        let record = 3 * item + 1;
        nodes.insert(record, Node::new(record, "r"));
        leaf(&mut nodes, record + 1, "r.n", i64::from(item));
        leaf(&mut nodes, record + 2, "r.m", i64::from(item));
        arcs.push((0, record, edge("s", "r", "item", None)));
        arcs.push((record, record + 1, edge("r", "r.n", "prop", Some("n"))));
        arcs.push((record, record + 2, edge("r", "r.m", "prop", Some("m"))));
    }
    (
        schema,
        WInstance::new(nodes, arcs, Vec::new(), 0, "s".into()),
    )
}

/// A record holding the fields `k0` to `k{fields - 1}`, each 1; field `i`
/// is node `i + 1`.
fn record(fields: u32) -> (Schema, WInstance) {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol).vertex("rec", "object", None);
    for field in 0..fields {
        let (key, vertex) = (format!("k{field}"), format!("rec.k{field}"));
        builder = builder
            .and_then(|b| b.vertex(&vertex, "integer", None))
            .and_then(|b| b.edge("rec", &vertex, "prop", Some(&key)));
    }
    let schema = builder.and_then(SchemaBuilder::build).unwrap();
    let mut nodes = HashMap::from([(0, Node::new(0, "rec"))]);
    let mut arcs = Vec::new();
    for field in 0..fields {
        let (key, vertex) = (format!("k{field}"), format!("rec.k{field}"));
        leaf(&mut nodes, field + 1, &vertex, 1);
        arcs.push((0, field + 1, edge("rec", &vertex, "prop", Some(&key))));
    }
    (
        schema,
        WInstance::new(nodes, arcs, Vec::new(), 0, "rec".into()),
    )
}

/// Put of `source`'s view with the child `child` set to `value`: the
/// restored source, or none for a refusal, and the node runs it took.
fn put_with(lens: &Lens, source: &WInstance, child: u32, value: i64) -> (Option<WInstance>, usize) {
    let (mut view, complement) = crate::get(lens, source).unwrap();
    view.nodes.get_mut(&child).unwrap().value = Some(FieldPresence::Present(Value::Int(value)));
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let search = Search::new(lens, &view, &complement, &plan).unwrap();
    let restored = search.source().ok();
    let runs = search.runs.get();
    println!("{runs} node runs");
    (restored, runs)
}

fn value_of(tree: &WInstance, id: u32) -> Option<&Value> {
    match &tree.nodes[&id].value {
        Some(FieldPresence::Present(value)) => Some(value),
        _ => None,
    }
}

#[test]
fn an_unreachable_edit_of_one_item_of_a_long_list_is_refused_in_runs_linear_in_the_list() {
    let items = 1000;
    let (schema, source) = list(items);
    let lens = lens(schema, "r", vec![doubled("n"), doubled("n")]);
    let (restored, runs) = put_with(&lens, &source, 2, 7);
    assert!(restored.is_none(), "no source shows 7 at the first item");
    assert!(runs <= 100 * items as usize, "{runs} node runs");
}

#[test]
fn an_unreachable_edit_of_one_of_many_independent_fields_is_refused_in_few_runs() {
    let fields = 64;
    let (schema, source) = record(fields);
    let transforms = (0..fields)
        .flat_map(|field| {
            let key = format!("k{field}");
            [doubled(&key), doubled(&key), doubled(&key)]
        })
        .collect();
    let lens = lens(schema, "rec", transforms);
    let (restored, runs) = put_with(&lens, &source, 1, 9);
    assert!(restored.is_none(), "no source shows 9 at k0");
    assert!(runs <= 400 * fields as usize, "{runs} node runs");
}

#[test]
fn a_reachable_edit_of_one_item_of_a_long_list_is_put_back_alone() {
    let items = 1000;
    let (schema, source) = list(items);
    let lens = lens(schema, "r", vec![doubled("n"), doubled("n")]);
    let (restored, runs) = put_with(&lens, &source, 3 * 7 + 2, 8);
    let restored = restored.expect("2 shows 8");
    assert_eq!(value_of(&restored, 3 * 7 + 2), Some(&Value::Int(2)));
    for item in (0..items).filter(|item| *item != 7) {
        assert_eq!(
            value_of(&restored, 3 * item + 2),
            Some(&Value::Int(i64::from(item)))
        );
    }
    assert!(runs <= 20 * items as usize, "{runs} node runs");
}

/// `k0` is rewritten only where `k1`, rewritten first, shows 10, so the
/// candidates of `k0` depend on those of `k1` and the two are searched
/// together.
#[test]
fn fields_one_rewrite_reads_together_are_searched_together() {
    let (schema, source) = record(2);
    let tenfold = rewrite(
        "k1",
        op(BuiltinOp::Mul, vec![var("k1"), lit(10)]),
        op(BuiltinOp::Div, vec![var("k1"), lit(10)]),
    );
    let guarded = FieldTransform::Case {
        branches: vec![panproto_inst::CaseBranch {
            predicate: op(BuiltinOp::Eq, vec![var("k1"), lit(10)]),
            transforms: vec![rewrite(
                "k0",
                op(BuiltinOp::Add, vec![var("k0"), lit(1)]),
                op(BuiltinOp::Sub, vec![var("k0"), lit(1)]),
            )],
        }],
    };
    let lens = lens(schema, "rec", vec![tenfold, guarded]);
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let (mut view, complement) = crate::get(&lens, &source).unwrap();
    assert_eq!(value_of(&view, 1), Some(&Value::Int(2)));
    assert_eq!(value_of(&view, 2), Some(&Value::Int(10)));
    view.nodes.get_mut(&1).unwrap().value = Some(FieldPresence::Present(Value::Int(9)));
    view.nodes.get_mut(&2).unwrap().value = Some(FieldPresence::Present(Value::Int(20)));
    let search = Search::new(&lens, &view, &complement, &plan).unwrap();
    assert_eq!(search.parts(), vec![vec![0, 1]]);
    let restored = search.source().unwrap();
    assert_eq!(value_of(&restored, 1), Some(&Value::Int(9)));
    assert_eq!(value_of(&restored, 2), Some(&Value::Int(2)));
}

#[test]
fn fields_no_operation_reads_together_are_searched_apart() {
    let (schema, source) = record(3);
    let lens = lens(
        schema,
        "rec",
        vec![doubled("k0"), doubled("k1"), doubled("k1"), doubled("k2")],
    );
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let (view, complement) = crate::get(&lens, &source).unwrap();
    let search = Search::new(&lens, &view, &complement, &plan).unwrap();
    assert_eq!(search.parts(), vec![vec![0], vec![1], vec![2]]);
}

/// A guard that reads only the structure of the instance, through a graph
/// builtin, sees no field's value: the items are still searched apart, and
/// an unreachable edit is refused in runs linear in the list.
#[test]
fn a_guard_on_the_structure_alone_leaves_the_items_apart() {
    let items = 1000;
    let (schema, source) = list(items);
    let structural = FieldTransform::Case {
        branches: vec![panproto_inst::CaseBranch {
            predicate: op(
                BuiltinOp::Eq,
                vec![
                    op(
                        BuiltinOp::Anchor,
                        vec![Expr::Lit(Literal::Str("self".into()))],
                    ),
                    Expr::Lit(Literal::Str("nothing".into())),
                ],
            ),
            transforms: Vec::new(),
        }],
    };
    let lens = lens(schema, "r", vec![doubled("n"), doubled("n"), structural]);
    let (restored, runs) = put_with(&lens, &source, 2, 7);
    assert!(restored.is_none(), "no source shows 7 at the first item");
    assert!(runs <= 100 * items as usize, "{runs} node runs");
}

/// A unique key compares the records, so every coordinate is in one part
/// and an unreachable edit is refused by the search of every coordinate
/// together, which ends at the first source it would try again: the runs
/// grow with the list as a single search of it does.
#[test]
fn an_unreachable_edit_under_a_unique_key_is_refused_by_one_search() {
    for items in [32, 64, 128] {
        let (schema, source) = list_keyed(items, true);
        let lens = lens(schema, "r", vec![doubled("n"), doubled("n")]);
        let (restored, runs) = put_with(&lens, &source, 2, 7);
        assert!(restored.is_none(), "no source shows 7 at the first item");
        assert!(
            runs <= 100 * items as usize,
            "{items} items: {runs} node runs"
        );
    }
}

/// Put of `source`'s view with each child of `edits` set to its value: the
/// restored source, or none for a refusal, and the node runs it took.
fn put_edits(lens: &Lens, source: &WInstance, edits: &[(u32, i64)]) -> (Option<WInstance>, usize) {
    let (mut view, complement) = crate::get(lens, source).unwrap();
    for &(child, value) in edits {
        view.nodes.get_mut(&child).unwrap().value = Some(FieldPresence::Present(Value::Int(value)));
    }
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let search = Search::new(lens, &view, &complement, &plan).unwrap();
    let restored = search.source().ok();
    let runs = search.runs.get();
    println!("{runs} node runs");
    (restored, runs)
}

/// The value and fields of every node of `tree`, by id.
fn canonical(tree: &WInstance) -> Vec<(u32, String)> {
    let mut nodes: Vec<(u32, String)> = tree
        .nodes
        .iter()
        .map(|(id, node)| {
            let fields: std::collections::BTreeMap<&String, &Value> =
                node.extra_fields.iter().collect();
            (*id, format!("{:?} {fields:?}", node.value))
        })
        .collect();
    nodes.sort();
    nodes
}

/// Put of `source`'s view with each child of `edits` set to its value,
/// searched by parts and searched together on the whole tree: the two
/// restored sources, or none for a refusal.
fn put_both_ways(
    lens: &Lens,
    source: &WInstance,
    edits: &[(u32, i64)],
) -> (Option<WInstance>, Option<WInstance>) {
    let (mut view, complement) = crate::get(lens, source).unwrap();
    for &(child, value) in edits {
        view.nodes.get_mut(&child).unwrap().value = Some(FieldPresence::Present(Value::Int(value)));
    }
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let apart = Search::new(lens, &view, &complement, &plan)
        .unwrap()
        .source()
        .ok();
    let search = Search::new(lens, &view, &complement, &plan).unwrap();
    search.together.set(true);
    (apart, search.source().ok())
}

/// The invertible rewrites `key + 1`, `key * 2`, `key + 3`, `key * 3` and
/// `key + 5`, the first `count` of them.
fn invertible(key: &str, count: usize) -> Vec<FieldTransform> {
    let step = |forward: BuiltinOp, backward: BuiltinOp, by: i64| {
        rewrite(
            key,
            op(forward, vec![var(key), lit(by)]),
            op(backward, vec![var(key), lit(by)]),
        )
    };
    [
        step(BuiltinOp::Add, BuiltinOp::Sub, 1),
        step(BuiltinOp::Mul, BuiltinOp::Div, 2),
        step(BuiltinOp::Add, BuiltinOp::Sub, 3),
        step(BuiltinOp::Mul, BuiltinOp::Div, 3),
        step(BuiltinOp::Add, BuiltinOp::Sub, 5),
    ]
    .into_iter()
    .take(count)
    .collect()
}

/// `key % 1000`, with no inverse.
fn thousandths(key: &str) -> FieldTransform {
    FieldTransform::ApplyExpr {
        key: key.to_owned(),
        expr: op(BuiltinOp::Mod, vec![var(key), lit(1000)]),
        inverse: None,
        coercion_class: CoercionClass::Opaque,
    }
}

/// A record of 128 fields, field `i` rewritten by `(i % 5) + 1` invertible
/// rewrites and then reduced modulo 1000, with every field edited to a value
/// no source gives: each field is a part whose candidates cycle with a
/// period of its own, and the first part that accepts nothing refuses.
#[test]
fn every_field_edited_out_of_reach_is_refused_in_runs_linear_in_the_fields() {
    let fields = 128;
    let (schema, source) = record(fields);
    let transforms = (0..fields)
        .flat_map(|field| {
            let key = format!("k{field}");
            let mut program = invertible(&key, (field % 5) as usize + 1);
            program.push(thousandths(&key));
            program
        })
        .collect();
    let lens = lens(schema, "rec", transforms);
    let edits: Vec<(u32, i64)> = (0..fields)
        .map(|field| (field + 1, 5000 + i64::from(field)))
        .collect();
    let (restored, runs) = put_edits(&lens, &source, &edits);
    assert!(restored.is_none());
    assert!(runs <= RECORD_RUNS_AT_010D408D * 4, "{runs} node runs");
}

/// A list of 1600 records, each rewriting `n` by two, three or four
/// invertible rewrites as `m % 3` says and then reducing it modulo 1000,
/// with every `n` edited to a value no source gives.
#[test]
fn every_item_edited_out_of_reach_is_refused_in_runs_linear_in_the_list() {
    let items = 1600;
    let (schema, source) = list(items);
    let branch = |test: Expr, count: usize| panproto_inst::CaseBranch {
        predicate: test,
        transforms: invertible("n", count),
    };
    let modulo = |residue: i64| {
        op(
            BuiltinOp::Eq,
            vec![op(BuiltinOp::Mod, vec![var("m"), lit(3)]), lit(residue)],
        )
    };
    let guarded = FieldTransform::Case {
        branches: vec![
            branch(modulo(0), 2),
            branch(modulo(1), 3),
            branch(Expr::Lit(Literal::Bool(true)), 4),
        ],
    };
    let lens = lens(schema, "r", vec![guarded, thousandths("n")]);
    let edits: Vec<(u32, i64)> = (0..items)
        .map(|item| (3 * item + 2, 5000 + i64::from(item)))
        .collect();
    let (restored, runs) = put_edits(&lens, &source, &edits);
    assert!(restored.is_none());
    assert!(runs <= LIST_RUNS_AT_010D408D * 4, "{runs} node runs");
}

/// The list above with each record's guards also counting the arcs out of
/// the list, node 0, by its id: each part is searched in its record's
/// subtree, reading the list in the whole tree. With every `n` edited to a
/// value no source gives put refuses, and with every `n` edited to what a
/// source gives every part finds it, in runs linear in the list and as many
/// as with no guard reading by id.
#[test]
fn every_item_edited_under_a_guard_reading_by_id_is_put_in_runs_linear_in_the_list() {
    for items in [100, 1600] {
        let (schema, source) = list(items);
        let counted = op(
            BuiltinOp::Gt,
            vec![op(BuiltinOp::EdgeCount, vec![lit(0)]), lit(0)],
        );
        let branch = |test: Expr, count: usize| panproto_inst::CaseBranch {
            predicate: op(BuiltinOp::And, vec![test, counted.clone()]),
            transforms: invertible("n", count),
        };
        let modulo = |residue: i64| {
            op(
                BuiltinOp::Eq,
                vec![op(BuiltinOp::Mod, vec![var("m"), lit(3)]), lit(residue)],
            )
        };
        let guarded = FieldTransform::Case {
            branches: vec![
                branch(modulo(0), 2),
                branch(modulo(1), 3),
                branch(Expr::Lit(Literal::Bool(true)), 4),
            ],
        };
        let lens = lens(schema, "r", vec![guarded, thousandths("n")]);
        let edits: Vec<(u32, i64)> = (0..items)
            .map(|item| (3 * item + 2, 5000 + i64::from(item)))
            .collect();
        let started = std::time::Instant::now();
        let (restored, runs) = put_edits(&lens, &source, &edits);
        println!("{items} items: {runs} node runs in {:?}", started.elapsed());
        assert!(restored.is_none());
        // The same list with no guard reading by id: 12,834 at 1600 items.
        assert!(
            runs <= 9 * items as usize,
            "{items} items: {runs} node runs"
        );
        // Every `n` edited to what get shows of `n % 20 + 1`, which the
        // inverses carry back to: each part finds it.
        let mut moved = source.clone();
        for item in 0..items {
            moved.nodes.get_mut(&(3 * item + 2)).unwrap().value =
                Some(FieldPresence::Present(Value::Int(i64::from(item % 20) + 1)));
        }
        let (shown, _) = crate::get(&lens, &moved).unwrap();
        let edits: Vec<(u32, i64)> = (0..items)
            .map(|item| {
                let Some(FieldPresence::Present(Value::Int(value))) =
                    &shown.nodes[&(3 * item + 2)].value
                else {
                    panic!("get shows an integer n");
                };
                (3 * item + 2, *value)
            })
            .collect();
        let started = std::time::Instant::now();
        let (restored, runs) = put_edits(&lens, &source, &edits);
        println!(
            "{items} items reachable: {runs} node runs in {:?}",
            started.elapsed()
        );
        assert!(restored.is_some());
        // The same list with no guard reading by id: 19,202 at 1600 items.
        assert!(
            runs <= 13 * items as usize,
            "{items} items: {runs} node runs"
        );
    }
}

/// Guards reading nodes by id: the list's arcs, the first record's, a
/// record's own by a computed id, and the children of the list and of a
/// record by a computed id.
fn by_id_reads() -> [Expr; 5] {
    [
        op(
            BuiltinOp::Gt,
            vec![op(BuiltinOp::EdgeCount, vec![lit(0)]), lit(0)],
        ),
        op(
            BuiltinOp::Gt,
            vec![op(BuiltinOp::EdgeCount, vec![lit(1)]), lit(1)],
        ),
        op(
            BuiltinOp::Eq,
            vec![
                op(
                    BuiltinOp::EdgeCount,
                    vec![op(
                        BuiltinOp::Add,
                        vec![op(BuiltinOp::Mul, vec![var("m"), lit(3)]), lit(1)],
                    )],
                ),
                lit(2),
            ],
        ),
        op(
            BuiltinOp::Gt,
            vec![
                op(
                    BuiltinOp::Length,
                    vec![op(BuiltinOp::Children, vec![lit(0)])],
                ),
                lit(0),
            ],
        ),
        op(
            BuiltinOp::Eq,
            vec![
                op(
                    BuiltinOp::Length,
                    vec![op(
                        BuiltinOp::Children,
                        vec![op(
                            BuiltinOp::Add,
                            vec![op(BuiltinOp::Mul, vec![var("m"), lit(3)]), lit(1)],
                        )],
                    )],
                ),
                lit(2),
            ],
        ),
    ]
}

/// A list whose records' guards read nodes by id: the list (node 0), the
/// first record (node 1), which is inside the first record's own subtree,
/// and a record named by a computed id, its own. The search by parts gives
/// what the search of every coordinate together on the whole tree gives,
/// edit by edit, with each item's `n` left, edited to what a source gives,
/// or edited to what none gives.
#[test]
fn a_search_by_parts_reading_by_id_puts_what_the_whole_tree_search_puts() {
    let items = 12;
    let (schema, source) = list(items);
    let reads = by_id_reads();
    let mut compared = 0;
    for read in reads {
        let branch = |test: Expr, count: usize| panproto_inst::CaseBranch {
            predicate: op(BuiltinOp::And, vec![test, read.clone()]),
            transforms: invertible("n", count),
        };
        let modulo = |residue: i64| {
            op(
                BuiltinOp::Eq,
                vec![op(BuiltinOp::Mod, vec![var("m"), lit(3)]), lit(residue)],
            )
        };
        let guarded = FieldTransform::Case {
            branches: vec![
                branch(modulo(0), 2),
                branch(modulo(1), 3),
                branch(Expr::Lit(Literal::Bool(true)), 1),
            ],
        };
        let lens = lens(schema.clone(), "r", vec![guarded, thousandths("n")]);
        let mut moved = source.clone();
        for item in 0..items {
            moved.nodes.get_mut(&(3 * item + 2)).unwrap().value =
                Some(FieldPresence::Present(Value::Int(i64::from(item) + 2)));
        }
        let (shown, _) = crate::get(&lens, &moved).unwrap();
        let reachable = |item: u32| {
            let Some(FieldPresence::Present(Value::Int(value))) =
                &shown.nodes[&(3 * item + 2)].value
            else {
                panic!("get shows an integer n");
            };
            *value
        };
        for pattern in 0..27_u32 {
            let edits: Vec<(u32, i64)> = (0..3)
                .filter_map(|at| {
                    let item = at * 5;
                    match pattern / 3_u32.pow(at) % 3 {
                        0 => None,
                        1 => Some((3 * item + 2, reachable(item))),
                        _ => Some((3 * item + 2, 5000)),
                    }
                })
                .collect();
            let (apart, together) = put_both_ways(&lens, &source, &edits);
            assert_eq!(
                apart.as_ref().map(canonical),
                together.as_ref().map(canonical),
                "{edits:?}"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 135);
}

/// Groups `g` of a list `s`, each holding `k` and records `r` that hold `n`
/// and `m`, `groups` groups of `items` records; the `n` nodes in order.
fn grouped(groups: u32, items: u32) -> (Schema, WInstance, Vec<u32>) {
    let protocol = Protocol::default();
    let schema = SchemaBuilder::new(&protocol)
        .vertex("s", "object", None)
        .and_then(|b| b.vertex("g", "object", None))
        .and_then(|b| b.vertex("g.k", "integer", None))
        .and_then(|b| b.vertex("r", "object", None))
        .and_then(|b| b.vertex("r.n", "integer", None))
        .and_then(|b| b.vertex("r.m", "integer", None))
        .and_then(|b| b.edge("s", "g", "item", None))
        .and_then(|b| b.edge("g", "g.k", "prop", Some("k")))
        .and_then(|b| b.edge("g", "r", "item", None))
        .and_then(|b| b.edge("r", "r.n", "prop", Some("n")))
        .and_then(|b| b.edge("r", "r.m", "prop", Some("m")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    let mut nodes = HashMap::from([(0, Node::new(0, "s"))]);
    let mut arcs = Vec::new();
    let mut next = 1;
    let mut ns = Vec::new();
    for group in 0..groups {
        let g = next;
        nodes.insert(g, Node::new(g, "g"));
        leaf(&mut nodes, g + 1, "g.k", i64::from(group));
        arcs.push((0, g, edge("s", "g", "item", None)));
        arcs.push((g, g + 1, edge("g", "g.k", "prop", Some("k"))));
        next += 2;
        for item in 0..items {
            let record = next;
            nodes.insert(record, Node::new(record, "r"));
            leaf(&mut nodes, record + 1, "r.n", i64::from(item));
            leaf(&mut nodes, record + 2, "r.m", i64::from(item));
            arcs.push((g, record, edge("g", "r", "item", None)));
            arcs.push((record, record + 1, edge("r", "r.n", "prop", Some("n"))));
            arcs.push((record, record + 2, edge("r", "r.m", "prop", Some("m"))));
            ns.push(record + 1);
            next += 3;
        }
    }
    (
        schema,
        WInstance::new(nodes, arcs, Vec::new(), 0, "s".into()),
        ns,
    )
}

/// Groups that rewrite their own `k`, of records whose guards read the
/// groups' fields through the list by id: a record's group is an ancestor
/// that runs a program, so each record's part is searched on the whole tree,
/// and puts what the search of every coordinate together puts.
#[test]
fn a_part_below_an_ancestor_whose_fields_are_read_by_id_is_searched_on_the_whole_tree() {
    let (schema, source, ns) = grouped(2, 4);
    let read = op(
        BuiltinOp::Gt,
        vec![
            op(
                BuiltinOp::Length,
                vec![op(BuiltinOp::Children, vec![lit(0)])],
            ),
            lit(0),
        ],
    );
    let guarded = FieldTransform::Case {
        branches: vec![
            panproto_inst::CaseBranch {
                predicate: op(
                    BuiltinOp::And,
                    vec![
                        op(
                            BuiltinOp::Eq,
                            vec![op(BuiltinOp::Mod, vec![var("m"), lit(2)]), lit(0)],
                        ),
                        read,
                    ],
                ),
                transforms: invertible("n", 2),
            },
            panproto_inst::CaseBranch {
                predicate: Expr::Lit(Literal::Bool(true)),
                transforms: invertible("n", 1),
            },
        ],
    };
    let mut lens = lens(schema, "r", vec![guarded, thousandths("n")]);
    lens.compiled
        .field_transforms
        .insert("g".into(), invertible("k", 1));
    let mut moved = source.clone();
    for (&n, value) in ns.iter().zip(3_i64..) {
        moved.nodes.get_mut(&n).unwrap().value = Some(FieldPresence::Present(Value::Int(value)));
    }
    let (shown, _) = crate::get(&lens, &moved).unwrap();
    let mut compared = 0;
    for pattern in 0..27_u32 {
        let edits: Vec<(u32, i64)> = (0_u32..)
            .zip([0, 3, 5])
            .filter_map(|(at, item)| {
                let n = ns[item];
                match pattern / 3_u32.pow(at) % 3 {
                    0 => None,
                    1 => {
                        let Some(FieldPresence::Present(Value::Int(value))) =
                            &shown.nodes[&n].value
                        else {
                            panic!("get shows an integer n");
                        };
                        Some((n, *value))
                    }
                    _ => Some((n, 5000)),
                }
            })
            .collect();
        let (apart, together) = put_both_ways(&lens, &source, &edits);
        assert_eq!(
            apart.as_ref().map(canonical),
            together.as_ref().map(canonical),
            "{edits:?}"
        );
        compared += 1;
    }
    assert_eq!(compared, 27);
}

/// The node runs of the two refusals above at 010d408d.
const RECORD_RUNS_AT_010D408D: usize = 780;
const LIST_RUNS_AT_010D408D: usize = 12_958;

/// Two contents equal but for the order their nested records were built in
/// digest alike, so a search finds a source it has tried again.
#[test]
fn equal_contents_digest_alike_whatever_order_their_records_were_built_in() {
    let nested = |keys: Vec<u32>| {
        let mut inner = HashMap::new();
        for key in keys {
            inner.insert(format!("f{key}"), Value::Int(i64::from(key)));
        }
        let mut fields = HashMap::new();
        fields.insert("r".to_owned(), Value::Unknown(inner));
        super::Content {
            value: None,
            fields,
        }
    };
    let forward = nested((0..64).collect());
    let backward = nested((0..64).rev().collect());
    assert!(forward.same(&backward));
    assert_eq!(super::digest(&[forward]), super::digest(&[backward]));
}

/// A guard whose part is searched on the whole tree: on the children of a
/// node named by a computed id, more than 100 of them.
fn many_children_of_a_computed_id() -> Expr {
    let children = op(
        BuiltinOp::Children,
        vec![op(
            BuiltinOp::Sub,
            vec![op(BuiltinOp::EdgeCount, vec![lit(0)]), lit(1)],
        )],
    );
    op(
        BuiltinOp::Gt,
        vec![op(BuiltinOp::Length, vec![children]), lit(100)],
    )
}

/// A program on `n` and `m` whose guard reads the children of a node named
/// by a computed id, before rewrites of each.
fn exposed_program() -> Vec<FieldTransform> {
    vec![
        FieldTransform::Case {
            branches: vec![panproto_inst::CaseBranch {
                predicate: many_children_of_a_computed_id(),
                transforms: invertible("n", 1),
            }],
        },
        doubled("n"),
        thousandths("m"),
    ]
}

/// `list(items)` with every other record, from the first, holding a field
/// of its own, which a graph builtin reaching the record returns.
fn list_half_holding_fields(items: u32) -> (Schema, WInstance) {
    let (schema, mut source) = list(items);
    for item in (0..items).step_by(2) {
        source
            .nodes
            .get_mut(&(3 * item + 1))
            .unwrap()
            .extra_fields
            .insert("f".into(), Value::Int(i64::from(item)));
    }
    (schema, source)
}

/// Records half of which hold fields of their own, which a builtin sees,
/// under guards reading by a literal id, by a computed id, the children of
/// a computed id and the children of the list: the search by parts puts
/// what the search of every coordinate together on the whole tree puts,
/// edit by edit.
#[test]
fn parts_seen_and_unseen_by_builtins_put_what_the_whole_tree_search_puts() {
    let items = 10;
    let (schema, source) = list_half_holding_fields(items);
    let mut compared = 0;
    for read in by_id_reads() {
        let branch = |test: Expr, count: usize| panproto_inst::CaseBranch {
            predicate: op(BuiltinOp::And, vec![test, read.clone()]),
            transforms: invertible("n", count),
        };
        let guarded = FieldTransform::Case {
            branches: vec![
                branch(
                    op(
                        BuiltinOp::Eq,
                        vec![op(BuiltinOp::Mod, vec![var("m"), lit(2)]), lit(0)],
                    ),
                    2,
                ),
                branch(Expr::Lit(Literal::Bool(true)), 1),
            ],
        };
        let lens = lens(schema.clone(), "r", vec![guarded, thousandths("m")]);
        let mut moved = source.clone();
        for item in 0..items {
            moved.nodes.get_mut(&(3 * item + 2)).unwrap().value =
                Some(FieldPresence::Present(Value::Int(i64::from(item) + 2)));
        }
        let (shown, _) = crate::get(&lens, &moved).unwrap();
        for pattern in 0..27_u32 {
            let edits: Vec<(u32, i64)> = (0_u32..)
                .zip([0, 3, 4])
                .filter_map(|(at, item)| {
                    let n = 3 * item + 2;
                    match pattern / 3_u32.pow(at) % 3 {
                        0 => None,
                        1 => match &shown.nodes[&n].value {
                            Some(FieldPresence::Present(Value::Int(value))) => Some((n, *value)),
                            _ => panic!("an integer n"),
                        },
                        _ => Some((n, 5001)),
                    }
                })
                .collect();
            let (apart, together) = put_both_ways(&lens, &source, &edits);
            assert_eq!(
                apart.as_ref().map(canonical),
                together.as_ref().map(canonical),
                "{edits:?}"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 135);
}

/// Every record's guard reads the children of a node named by a computed
/// id, the records' values only: no builtin sees a coordinate, so each part
/// is searched in its record's subtree, and put of the unedited view, of
/// every `n` reachably edited, and of every `n` edited out of reach takes
/// runs linear in the list.
#[test]
fn a_guard_reading_children_by_a_computed_id_leaves_value_parts_in_their_subtrees() {
    let items = 1600;
    let (schema, source) = list(items);
    let lens = lens(schema, "r", exposed_program());
    let (shown, _) = crate::get(&lens, &source).unwrap();
    let mut moved = source.clone();
    for item in 0..items {
        moved.nodes.get_mut(&(3 * item + 2)).unwrap().value =
            Some(FieldPresence::Present(Value::Int(i64::from(item % 20) + 1)));
    }
    let (reached, _) = crate::get(&lens, &moved).unwrap();
    let value_of = |tree: &WInstance, id: u32| match &tree.nodes[&id].value {
        Some(FieldPresence::Present(Value::Int(value))) => *value,
        _ => panic!("an integer n"),
    };
    let unedited: Vec<(u32, i64)> = Vec::new();
    let reachable: Vec<(u32, i64)> = (0..items)
        .map(|item| (3 * item + 2, value_of(&reached, 3 * item + 2)))
        .collect();
    let unreachable: Vec<(u32, i64)> = (0..items).map(|item| (3 * item + 2, 3)).collect();
    let _ = value_of(&shown, 2);
    for (edits, admitted) in [(unedited, true), (reachable, true), (unreachable, false)] {
        let (restored, runs) = put_edits(&lens, &source, &edits);
        assert_eq!(restored.is_some(), admitted);
        // 6,401, 19,202 and 12,818 node runs at 1600 items.
        assert!(runs <= 15 * items as usize, "{runs} node runs");
    }
}

/// One group that rewrites its own `k`, of records whose guards read the
/// group's fields through the list by id: the group is an ancestor whose run
/// may depend on every record, so with every `n` reachably edited each
/// record's part is searched on the whole tree, in runs quadratic in the
/// number of records; with one edited, in runs linear in them.
#[test]
fn parts_below_an_ancestor_read_by_id_are_searched_in_runs_quadratic_in_the_records() {
    let mut runs_at = Vec::new();
    for items in [100, 200, 400] {
        let (schema, source, ns) = grouped(1, items);
        let read = op(
            BuiltinOp::Gt,
            vec![
                op(
                    BuiltinOp::Length,
                    vec![op(BuiltinOp::Children, vec![lit(0)])],
                ),
                lit(0),
            ],
        );
        let guarded = FieldTransform::Case {
            branches: vec![panproto_inst::CaseBranch {
                predicate: read,
                transforms: invertible("n", 1),
            }],
        };
        let mut lens = lens(schema, "r", vec![guarded, thousandths("m")]);
        lens.compiled
            .field_transforms
            .insert("g".into(), invertible("k", 1));
        let mut moved = source.clone();
        for &n in &ns {
            let FieldPresence::Present(Value::Int(value)) = moved.nodes[&n].value.clone().unwrap()
            else {
                panic!("an integer n");
            };
            moved.nodes.get_mut(&n).unwrap().value =
                Some(FieldPresence::Present(Value::Int(value + 3)));
        }
        let (reached, _) = crate::get(&lens, &moved).unwrap();
        let edits: Vec<(u32, i64)> = ns
            .iter()
            .map(|&n| match &reached.nodes[&n].value {
                Some(FieldPresence::Present(Value::Int(value))) => (n, *value),
                _ => panic!("an integer n"),
            })
            .collect();
        let (restored, runs) = put_edits(&lens, &source, &edits);
        assert!(restored.is_some());
        // 31,208, 122,408 and 484,808 node runs at 100, 200 and 400 records.
        assert!(
            runs <= 4 * (items as usize).pow(2),
            "{items} items: {runs} node runs"
        );
        runs_at.push(runs);
        // The unedited view is the first source tried, admitted at once,
        // and with one record edited only that record's part is searched.
        let (restored, runs) = put_edits(&lens, &source, &[]);
        assert!(restored.is_some());
        assert!(
            runs <= 8 * items as usize,
            "{items} items unedited: {runs} node runs"
        );
        let (restored, runs) = put_edits(&lens, &source, &edits[..1]);
        assert!(restored.is_some());
        assert!(
            runs <= 16 * items as usize,
            "{items} items, one edited: {runs} node runs"
        );
    }
    // Quadratic, not cubic: doubling the records at most quadruples the
    // runs, with a margin.
    for pair in runs_at.windows(2) {
        assert!(pair[1] * 2 <= pair[0] * 9, "{runs_at:?}");
    }
}

/// A group whose guard reads, by the literal id of the first record, whether
/// that record's first child holds the field `z`, over records whose `n` a
/// rewrite increments where it holds an integer. A view whose first `n`
/// holds the record `{z: 1}` makes the group's run depend on that part,
/// which the view's content of the child shows a builtin though the
/// recorded content is a value: the part is searched on the whole tree by
/// the search by parts itself, and puts what the search of every coordinate
/// together puts.
#[test]
fn a_part_whose_view_child_holds_fields_a_reader_by_id_sees_is_searched_on_the_whole_tree() {
    let (schema, source, ns) = grouped(1, 2);
    let first_record = ns[0] - 1;
    let guard = op(
        BuiltinOp::HasField,
        vec![
            op(
                BuiltinOp::Head,
                vec![op(BuiltinOp::Children, vec![lit(i64::from(first_record))])],
            ),
            Expr::Lit(Literal::Str("z".into())),
        ],
    );
    let integer = |then: Expr| Expr::Match {
        scrutinee: Box::new(op(
            BuiltinOp::Eq,
            vec![
                op(BuiltinOp::TypeOf, vec![var("n")]),
                Expr::Lit(Literal::Str("int".into())),
            ],
        )),
        arms: vec![
            (panproto_expr::Pattern::Lit(Literal::Bool(true)), then),
            (panproto_expr::Pattern::Wildcard, var("n")),
        ],
    };
    let mut lens = lens(
        schema,
        "r",
        vec![FieldTransform::ApplyExpr {
            key: "n".into(),
            expr: integer(op(BuiltinOp::Add, vec![var("n"), lit(1)])),
            inverse: Some(integer(op(BuiltinOp::Sub, vec![var("n"), lit(1)]))),
            coercion_class: CoercionClass::Iso,
        }],
    );
    lens.compiled.field_transforms.insert(
        "g".into(),
        vec![FieldTransform::Case {
            branches: vec![panproto_inst::CaseBranch {
                predicate: guard,
                transforms: invertible("k", 1),
            }],
        }],
    );
    let (mut view, complement) = crate::get(&lens, &source).unwrap();
    let child = view.nodes.get_mut(&ns[0]).unwrap();
    child.value = None;
    child.extra_fields.insert("z".into(), Value::Int(1));
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let search = Search::new(&lens, &view, &complement, &plan).unwrap();
    let exposure = search.exposure();
    let (_, exposed) = exposure
        .iter()
        .find(|(part, _)| part.iter().any(|&at| search.child_of(at) == ns[0]))
        .unwrap();
    assert!(exposed, "{exposure:?}");
    let apart = search.source().ok();
    let together = Search::new(&lens, &view, &complement, &plan).unwrap();
    together.together.set(true);
    assert_eq!(
        apart.as_ref().map(canonical),
        together.source().ok().as_ref().map(canonical)
    );
    assert!(apart.is_some());
}

/// A search tries at most the sources its bound allows, the first among
/// them: with the bound lowered to two, an unreachable edit, whose searches
/// would otherwise run more rounds, tries two sources a search.
#[test]
fn a_search_tries_no_more_sources_than_its_bound() {
    let (schema, source) = list(3);
    let lens = lens(schema, "r", vec![doubled("n"), doubled("n")]);
    let (mut view, complement) = crate::get(&lens, &source).unwrap();
    view.nodes.get_mut(&2).unwrap().value = Some(FieldPresence::Present(Value::Int(7)));
    let plan = RestrictPlan::compile(&lens.src_schema, &lens.tgt_schema, &lens.compiled).unwrap();
    let natural = Search::new(&lens, &view, &complement, &plan).unwrap();
    assert!(natural.source().is_err());
    let searches = natural.searches.borrow().clone();
    assert!(
        searches.iter().all(|(tried, most)| tried <= most),
        "{searches:?}"
    );
    assert!(searches.iter().any(|(tried, _)| *tried > 2), "{searches:?}");
    let capped = Search::new(&lens, &view, &complement, &plan).unwrap();
    capped.most.set(Some(2));
    assert!(capped.source().is_err());
    let searches = capped.searches.borrow().clone();
    assert!(
        searches
            .iter()
            .all(|(tried, most)| *most == 2 && *tried <= 2),
        "{searches:?}"
    );
}
