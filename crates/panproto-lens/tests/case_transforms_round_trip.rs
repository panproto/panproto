//! Put through a case transform, and the class a case transform claims.
//!
//! A case transform runs the first branch whose predicate holds on the full
//! fiber of the node. The class a case reports must agree with what put does:
//! a case that claims `Iso` must put back every view its branches' inverses
//! reach, the views that change which branch get selects included.

use std::collections::{BTreeSet, HashMap, HashSet};

use panproto_expr::{BuiltinOp, Expr, Literal};
use panproto_gat::{CoercionClass, Name};
use panproto_inst::value::Value;
use panproto_inst::{CaseBranch, CompiledMigration, FieldTransform, Node, WInstance};
use panproto_lens::{Lens, LensError, asymmetric};
use panproto_schema::{Protocol, SchemaBuilder};

type Fields = HashMap<String, Value>;

fn protocol() -> Protocol {
    Protocol {
        name: "generic".into(),
        schema_theory: "ThGraph".into(),
        instance_theory: "ThWType".into(),
        obj_kinds: vec!["record".into(), "string".into(), "integer".into()],
        ..Protocol::default()
    }
}

fn var(name: &str) -> Expr {
    Expr::Var(name.into())
}

fn int(value: i64) -> Expr {
    Expr::Lit(Literal::Int(value))
}

fn text(value: &str) -> Expr {
    Expr::Lit(Literal::Str(value.into()))
}

fn op(op: BuiltinOp, arguments: Vec<Expr>) -> Expr {
    Expr::Builtin(op, arguments)
}

/// `rating + by`, put back by `rating - by`, an isomorphism of integers.
fn shift(by: i64) -> FieldTransform {
    FieldTransform::ApplyExpr {
        key: "rating".to_owned(),
        expr: op(BuiltinOp::Add, vec![var("rating"), int(by)]),
        inverse: Some(op(BuiltinOp::Sub, vec![var("rating"), int(by)])),
        coercion_class: CoercionClass::Iso,
    }
}

/// The branch taken when `kind` is `value`.
fn when_kind(value: &str, transforms: Vec<FieldTransform>) -> CaseBranch {
    CaseBranch {
        predicate: op(BuiltinOp::Eq, vec![var("kind"), text(value)]),
        transforms,
    }
}

/// A lens over a bare `user` record whose program at `user` is `program`,
/// with `rating` declared in the target as every written field must be.
fn lens(program: Vec<FieldTransform>) -> Result<Lens, Box<dyn std::error::Error>> {
    let protocol = protocol();
    let src_schema = SchemaBuilder::new(&protocol)
        .vertex("user", "record", None::<&str>)?
        .build()?;
    let tgt_schema = SchemaBuilder::new(&protocol)
        .vertex("user", "record", None::<&str>)?
        .vertex("user.rating", "integer", None::<&str>)?
        .edge("user", "user.rating", "prop", Some("rating"))?
        .build()?;
    let compiled = CompiledMigration {
        surviving_verts: HashSet::from([Name::from("user")]),
        surviving_edges: HashSet::new(),
        vertex_remap: HashMap::new(),
        edge_remap: HashMap::new(),
        resolver: HashMap::new(),
        hyper_resolver: HashMap::new(),
        field_transforms: HashMap::from([(Name::from("user"), program)]),
        conditional_survival: HashMap::new(),
        op_term_assignments: HashMap::new(),
        expansion_path: HashMap::new(),
        severed: BTreeSet::new(),
    };
    Ok(Lens {
        compiled,
        src_schema,
        tgt_schema,
    })
}

fn fields(kind: &str, rating: i64) -> Fields {
    HashMap::from([
        ("kind".to_owned(), Value::Str(kind.into())),
        ("rating".to_owned(), Value::Int(rating)),
    ])
}

fn record(fields: Fields) -> WInstance {
    let mut node = Node::new(0, "user");
    node.extra_fields = fields;
    WInstance::new(
        HashMap::from([(0, node)]),
        Vec::new(),
        Vec::new(),
        0,
        Name::from("user"),
    )
}

fn root_fields(instance: &WInstance) -> Option<&Fields> {
    instance.nodes.get(&instance.root).map(|node| &node.extra_fields)
}

/// Put `shown` back against the complement of `source`, and get the result:
/// the view get shows of the restored source, or the refusal.
fn round_trip(lens: &Lens, source: &Fields, shown: Fields) -> Result<Fields, LensError> {
    let (_, complement) = asymmetric::get(lens, &record(source.clone()))?;
    let restored = asymmetric::put(lens, &record(shown), &complement)?;
    let (view, _) = asymmetric::get(lens, &restored)?;
    Ok(root_fields(&view).cloned().unwrap_or_default())
}

#[test]
fn a_case_claims_iso_only_where_put_inverts_every_edit()
-> Result<(), Box<dyn std::error::Error>> {
    // Both branches are isomorphisms, and the predicate reads a field no
    // branch writes: the view shows which branch get selected.
    let case = FieldTransform::Case {
        branches: vec![when_kind("a", vec![shift(1)]), when_kind("b", vec![shift(10)])],
    };
    let lens = lens(vec![case.clone()])?;
    let source = fields("a", 1);
    // The unedited view, an edit within the selected branch, and edits that
    // move the record to the other branch and to no branch.
    let views = [
        fields("a", 2),
        fields("a", 7),
        fields("b", 12),
        fields("c", 5),
    ];
    for shown in views {
        let outcome = round_trip(&lens, &source, shown.clone());
        if case.coercion_class() == CoercionClass::Iso {
            assert_eq!(outcome.ok(), Some(shown), "an Iso case puts every view back");
        }
    }
    assert_eq!(
        lens.compiled.coercion_class(),
        case.coercion_class(),
        "the migration's class is its one transform's"
    );
    Ok(())
}
