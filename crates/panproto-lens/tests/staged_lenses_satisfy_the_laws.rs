//! A lens of several stages satisfies the round-trip laws, in memory and
//! through JSON.
//!
//! Put of a `StagedLens` puts each stage, from the last, and returns the
//! source only where `get` of every stage in order shows the view again.
//! These tests run every lens of two stages, each stage one of a few
//! programs over the fields of a record, on records with each field null,
//! zero, three or absent, and on every edit of each view that sets one field
//! to null or to a small integer.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};

use panproto_expr::{BuiltinOp, Expr, Literal, Pattern};
use panproto_gat::{CoercionClass, Name};
use panproto_inst::{CompiledMigration, FieldTransform, WInstance, parse_json, to_json};
use panproto_lens::gate::SerializedPutError;
use panproto_lens::{Lens, LensShape, StagedLens, TreeShape};
use panproto_schema::{EdgeRule, Protocol, ScalarKind, Schema, SchemaBuilder};
use serde_json::{Value as Json, json};

const ROOT: &str = "r";
const FIELDS: [&str; 2] = ["n", "m"];

fn protocol() -> Protocol {
    Protocol {
        name: "records".into(),
        schema_theory: "ThConstrainedGraph".into(),
        instance_theory: "ThWType".into(),
        edge_rules: vec![EdgeRule {
            edge_kind: "prop".into(),
            src_kinds: vec![],
            tgt_kinds: vec![],
        }],
        obj_kinds: vec!["object".into(), "integer".into()],
        value_kinds: BTreeMap::from([(
            "integer".to_owned(),
            ScalarKind::Int {
                bits: 64,
                signed: true,
            },
        )]),
        ..Protocol::default()
    }
}

fn schema() -> Schema {
    let protocol = protocol();
    let mut builder = SchemaBuilder::new(&protocol)
        .vertex(ROOT, "object", None)
        .unwrap();
    for field in FIELDS {
        let leaf = format!("{ROOT}.{field}");
        builder = builder
            .vertex(&leaf, "integer", None)
            .unwrap()
            .edge(ROOT, &leaf, "prop", Some(field))
            .unwrap();
    }
    builder.build().unwrap()
}

fn lens(transforms: Vec<FieldTransform>) -> Lens {
    let schema = schema();
    let field_transforms: HashMap<Name, Vec<FieldTransform>> = if transforms.is_empty() {
        HashMap::new()
    } else {
        HashMap::from([(ROOT.into(), transforms)])
    };
    Lens {
        compiled: CompiledMigration {
            surviving_verts: schema.vertices.keys().cloned().collect::<HashSet<_>>(),
            surviving_edges: schema.edges.keys().cloned().collect(),
            field_transforms,
            ..CompiledMigration::default()
        },
        src_schema: schema.clone(),
        tgt_schema: schema,
    }
}

fn var(name: &str) -> Expr {
    Expr::Var(name.into())
}

const fn int(value: i64) -> Expr {
    Expr::Lit(Literal::Int(value))
}

const fn op(op: BuiltinOp, arguments: Vec<Expr>) -> Expr {
    Expr::Builtin(op, arguments)
}

/// `if condition then yes else no`, as the expression parser writes it.
fn branch(condition: Expr, yes: Expr, no: Expr) -> Expr {
    Expr::Match {
        scrutinee: Box::new(condition),
        arms: vec![
            (Pattern::Lit(Literal::Bool(true)), yes),
            (Pattern::Wildcard, no),
        ],
    }
}

fn rewrite(key: &str, expr: Expr, inverse: Option<Expr>) -> FieldTransform {
    FieldTransform::ApplyExpr {
        key: key.to_owned(),
        coercion_class: if inverse.is_some() {
            CoercionClass::Iso
        } else {
            CoercionClass::Opaque
        },
        expr,
        inverse,
    }
}

/// `n` as zero where it is null, and back as null where it is zero.
fn null_as_zero() -> FieldTransform {
    rewrite(
        "n",
        branch(op(BuiltinOp::IsNull, vec![var("n")]), int(0), var("n")),
        Some(branch(
            op(BuiltinOp::Eq, vec![var("n"), int(0)]),
            Expr::Lit(Literal::Null),
            var("n"),
        )),
    )
}

fn successor() -> FieldTransform {
    rewrite(
        "n",
        op(BuiltinOp::Add, vec![var("n"), int(1)]),
        Some(op(BuiltinOp::Sub, vec![var("n"), int(1)])),
    )
}

/// The programs a stage runs, by name.
fn programs() -> Vec<(&'static str, Vec<FieldTransform>)> {
    vec![
        ("unchanged", Vec::new()),
        ("null as zero", vec![null_as_zero()]),
        ("successor", vec![successor()]),
        (
            "successor, then dropped",
            vec![
                successor(),
                FieldTransform::DropField {
                    key: "n".to_owned(),
                },
            ],
        ),
        (
            "m doubled",
            vec![rewrite(
                "m",
                op(BuiltinOp::Mul, vec![var("m"), int(2)]),
                None,
            )],
        ),
        (
            "k computed",
            vec![FieldTransform::ComputeField {
                target_key: "k".to_owned(),
                expr: op(BuiltinOp::Add, vec![var("m"), int(1)]),
                inverse: None,
                coercion_class: CoercionClass::Projection,
            }],
        ),
        (
            "n dropped",
            vec![FieldTransform::DropField {
                key: "n".to_owned(),
            }],
        ),
    ]
}

fn records() -> Vec<Json> {
    vec![
        json!({"n": null, "m": 1}),
        json!({"n": 0, "m": 1}),
        json!({"n": 3, "m": 1}),
        json!({"m": 1}),
    ]
}

fn read(record: &Json) -> WInstance {
    parse_json(&schema(), &protocol(), ROOT, record).unwrap()
}

fn written(tree: &WInstance) -> Json {
    to_json(&schema(), tree).unwrap()
}

fn protocol_of(_: &Schema) -> Protocol {
    protocol()
}

/// A tree's nodes as JSON can hold them: each node's anchor, value and own
/// fields, without its id.
fn shape(tree: &WInstance) -> Vec<String> {
    let mut nodes: Vec<String> = tree
        .nodes
        .values()
        .map(|node| {
            let fields: BTreeMap<_, _> = node
                .extra_fields
                .iter()
                .map(|(key, value)| (key.clone(), format!("{value:?}")))
                .collect();
            format!("{} {:?} {fields:?}", node.anchor, node.value)
        })
        .collect();
    nodes.sort();
    nodes
}

/// Whether JSON holds `source` and the view of each stage as they are.
fn held_at_every_stage(stages: &[&Lens], source: &WInstance) -> bool {
    let mut tree = source.clone();
    for stage in stages {
        if shape(&read(&written(&tree))) != shape(&tree) {
            return false;
        }
        tree = panproto_lens::get(stage, &tree).unwrap().0;
    }
    shape(&read(&written(&tree))) == shape(&tree)
}

/// Every view that sets one field of `view` to null or to a small integer.
fn edits(view: &Json) -> Vec<Json> {
    let mut out = Vec::new();
    for key in ["n", "m", "k"] {
        for value in [json!(null), json!(0), json!(1), json!(4)] {
            let mut edited = view.clone();
            edited[key] = value;
            if edited != *view {
                out.push(edited);
            }
        }
    }
    out
}

/// What the laws were checked on.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    sources: usize,
    held: usize,
    puts_in_memory: usize,
    puts_through_json: usize,
}

#[test]
fn every_lens_of_two_stages_satisfies_the_laws_in_memory_and_through_json() {
    let mut counts = Counts::default();
    for (first_name, first) in programs() {
        for (second_name, second) in programs() {
            let (first, second) = (lens(first.clone()), lens(second));
            let staged = StagedLens::new(first.clone(), vec![second.clone()]).unwrap();
            assert_eq!(staged.stage_count(), 2);
            for record in records() {
                let case = format!("{first_name} | {second_name} | {record}");
                let source = read(&record);
                let Ok((view, complement)) = staged.get(&source) else {
                    continue;
                };
                counts.sources += 1;

                // GetPut in memory.
                let restored = staged.put(&view, &complement).unwrap();
                assert_eq!(shape(&restored), shape(&source), "{case}");
                assert_eq!(written(&restored), written(&source), "{case}");

                // GetPut through JSON, where JSON holds the source and the view
                // of each stage as they are.
                let shown = written(&view);
                if held_at_every_stage(&[&first, &second], &source) {
                    counts.held += 1;
                    let back = staged
                        .put_serialized(&protocol_of, &shown, &complement)
                        .unwrap();
                    assert_eq!(back, written(&source), "{case}");
                }

                for edited in std::iter::once(shown.clone()).chain(edits(&shown)) {
                    // PutGet in memory, for each view put accepts.
                    let aligned = staged.align_view(&read(&edited), &complement).unwrap();
                    if let Ok(put) = staged.put(&aligned, &complement) {
                        counts.puts_in_memory += 1;
                        let (again, taken) = staged.get(&put).unwrap();
                        assert!(
                            TreeShape::equivalent(
                                &aligned,
                                &TreeShape::synth_index(&aligned, complement.last().unwrap()),
                                &again,
                                &TreeShape::synth_index(&again, taken.last().unwrap()),
                            ),
                            "{case}: {edited}"
                        );
                    }
                    // PutGet through JSON, for each view put accepts.
                    if let Ok(put) = staged.put_serialized(&protocol_of, &edited, &complement) {
                        counts.puts_through_json += 1;
                        let (again, _) = staged.get(&read(&put)).unwrap();
                        assert_eq!(written(&again), written(&read(&edited)), "{case}: {edited}");
                    }
                }
            }
        }
    }
    assert_eq!(
        counts,
        Counts {
            sources: 126,
            held: 117,
            puts_in_memory: 1198,
            puts_through_json: 1238,
        }
    );
}

/// Null as zero, then the successor of `n` dropped: the view of the first
/// stage of `{n: null, m: 1}` holds `n` on the record as 0 and on its child
/// as null, and the second stage, dropping the record's field, shows the
/// child.
fn null_then_dropped() -> (Lens, Lens, StagedLens) {
    let first = lens(vec![null_as_zero()]);
    let second = lens(programs().swap_remove(3).1);
    let staged = StagedLens::new(first.clone(), vec![second.clone()]).unwrap();
    (first, second, staged)
}

#[test]
fn put_through_json_refuses_a_source_each_stage_puts_that_get_shows_otherwise() {
    let (first, second, staged) = null_then_dropped();
    let source = read(&json!({"n": 3, "m": 1}));
    let (middle, first_part) = panproto_lens::get(&first, &source).unwrap();
    let (_, second_part) = panproto_lens::get(&second, &middle).unwrap();
    let (_, complement) = staged.get(&source).unwrap();
    let view = json!({"n": 0, "m": 1});

    let put_second =
        panproto_lens::gate::put_serialized(&second, &protocol(), &protocol(), &view, &second_part)
            .unwrap();
    let stepwise = panproto_lens::gate::put_serialized(
        &first,
        &protocol(),
        &protocol(),
        &put_second,
        &first_part,
    )
    .unwrap();
    assert_eq!(stepwise, json!({"n": null, "m": 1}));

    let (shown, _) = staged.get(&read(&stepwise)).unwrap();
    assert_eq!(written(&shown), json!({"n": null, "m": 1}));
    let refused = staged.put_serialized(&protocol_of, &view, &complement);
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn json_does_not_hold_the_view_of_the_first_stage_of_a_null() {
    let (first, second, staged) = null_then_dropped();
    let source = read(&json!({"n": null, "m": 1}));
    assert!(!held_at_every_stage(&[&first, &second], &source));
    let (view, complement) = staged.get(&source).unwrap();
    assert_eq!(written(&view), json!({"n": null, "m": 1}));

    let restored = staged.put(&view, &complement).unwrap();
    assert_eq!(written(&restored), json!({"n": null, "m": 1}));
    let through_json = staged.put_serialized(&protocol_of, &written(&view), &complement);
    assert!(
        matches!(through_json, Err(SerializedPutError::Lens(_))),
        "{through_json:?}"
    );
}
