//! Put through a case transform, and the class a case transform claims.
//!
//! A case transform runs the first branch whose predicate holds on the full
//! fiber of the node, and leaves a node no predicate selects unchanged. Put
//! pulls a view back through the inverses of one branch: the branch the view
//! shows when every predicate reads fields the program leaves as they are,
//! and otherwise the branch get selected on the recorded source, refusing
//! with `CaseBranchSwitched` a view whose restored source selects another.
//! The class a case reports must agree: a case that claims `Iso` must put
//! back every view its branches' inverses reach, the views that change which
//! branch get selects included.

use std::collections::{BTreeSet, HashMap, HashSet};

use panproto_expr::{BuiltinOp, Expr, Literal};
use panproto_gat::{CoercionClass, Name};
use panproto_inst::value::Value;
use panproto_inst::{
    CaseBranch, CompiledMigration, FieldTransform, GInstance, Node, PutDomainError, ViewRef,
    WInstance,
};
use panproto_lens::{Lens, LensError, asymmetric, graph_lens};
use panproto_schema::{Protocol, SchemaBuilder};

type Fields = HashMap<String, Value>;

fn protocol() -> Protocol {
    Protocol {
        name: "generic".into(),
        schema_theory: "ThGraph".into(),
        instance_theory: "ThWType".into(),
        obj_kinds: vec![
            "record".into(),
            "string".into(),
            "integer".into(),
            "boolean".into(),
        ],
        ..Protocol::default()
    }
}

fn var(name: &str) -> Expr {
    Expr::Var(name.into())
}

const fn int(value: i64) -> Expr {
    Expr::Lit(Literal::Int(value))
}

fn text(value: &str) -> Expr {
    Expr::Lit(Literal::Str(value.into()))
}

const fn op(op: BuiltinOp, arguments: Vec<Expr>) -> Expr {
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
/// with `rating`, `reviewed` and `kind` declared in the target as every
/// written field must be.
fn lens(program: Vec<FieldTransform>) -> Result<Lens, Box<dyn std::error::Error>> {
    let protocol = protocol();
    let src_schema = SchemaBuilder::new(&protocol)
        .vertex("user", "record", None::<&str>)?
        .build()?;
    let tgt_schema = SchemaBuilder::new(&protocol)
        .vertex("user", "record", None::<&str>)?
        .vertex("user.rating", "integer", None::<&str>)?
        .edge("user", "user.rating", "prop", Some("rating"))?
        .vertex("user.reviewed", "boolean", None::<&str>)?
        .edge("user", "user.reviewed", "prop", Some("reviewed"))?
        .vertex("user.kind", "string", None::<&str>)?
        .edge("user", "user.kind", "prop", Some("kind"))?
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
    instance
        .nodes
        .get(&instance.root)
        .map(|node| &node.extra_fields)
}

/// Put `shown` back against the complement of `source`, and get the result:
/// the view get shows of the restored source, or the refusal.
fn round_trip(lens: &Lens, source: &Fields, shown: Fields) -> Result<Fields, LensError> {
    let (_, complement) = asymmetric::get(lens, &record(source.clone()))?;
    let restored = asymmetric::put(lens, &record(shown), &complement)?;
    let (view, _) = asymmetric::get(lens, &restored)?;
    Ok(root_fields(&view).cloned().unwrap_or_default())
}

/// The tree and graph get of `source`: the root's view fields in each.
fn views(lens: &Lens, source: &Fields) -> Result<[Fields; 2], LensError> {
    let tree = record(source.clone());
    let (view, _) = asymmetric::get(lens, &tree)?;
    let graph = GInstance::from_wtype(&tree).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    let (graph_view, _) = graph_lens::get(lens, &graph)?;
    Ok([
        root_fields(&view).cloned().unwrap_or_default(),
        graph_view
            .node(0)
            .map(|node| node.extra_fields.clone())
            .unwrap_or_default(),
    ])
}

/// Put `shown` back against the complement of `source` in the tree and the
/// graph shape: the restored source's fields in each, or the refusal.
fn puts(lens: &Lens, source: &Fields, shown: &Fields) -> [Result<Fields, LensError>; 2] {
    let tree = || -> Result<Fields, LensError> {
        let (_, complement) = asymmetric::get(lens, &record(source.clone()))?;
        let restored = asymmetric::put(lens, &record(shown.clone()), &complement)?;
        Ok(root_fields(&restored).cloned().unwrap_or_default())
    };
    let graph = || -> Result<Fields, LensError> {
        let to_graph = |fields: &Fields| {
            GInstance::from_wtype(&record(fields.clone())).map_err(|e| {
                LensError::ComplementMismatch {
                    detail: e.to_string(),
                }
            })
        };
        let (_, complement) = graph_lens::get(lens, &to_graph(source)?)?;
        let restored = graph_lens::put(lens, &to_graph(shown)?, &complement)?;
        Ok(restored
            .node(0)
            .map(|node| node.extra_fields.clone())
            .unwrap_or_default())
    };
    [tree(), graph()]
}

/// The put-domain violation a put refused with.
fn refusal(outcome: &Result<Fields, LensError>) -> Option<&PutDomainError> {
    match outcome {
        Err(LensError::PutDomain(error)) => Some(error.as_ref()),
        _ => None,
    }
}

fn kinded(kind: Option<&str>, rating: i64) -> Fields {
    let mut fields = HashMap::from([("rating".to_owned(), Value::Int(rating))]);
    if let Some(kind) = kind {
        fields.insert("kind".to_owned(), Value::Str(kind.into()));
    }
    fields
}

const KINDS: [&str; 3] = ["a", "b", "c"];
const RATINGS: [i64; 4] = [-3, 0, 1, 5];

/// Every source of the carrier: a kind of `KINDS` and a rating of `RATINGS`.
fn sources() -> Vec<Fields> {
    KINDS
        .iter()
        .flat_map(|kind| RATINGS.iter().map(|rating| kinded(Some(kind), *rating)))
        .collect()
}

/// `GetPut` in both shapes on every source, and `PutGet` on every view that sets
/// the kind and the rating to any values of the carrier: the unedited view,
/// edits within the selected branch, and every discriminator edit.
fn assert_round_trips(lens: &Lens) -> Result<(), LensError> {
    for source in sources() {
        let [tree_view, graph_view] = views(lens, &source)?;
        assert_eq!(tree_view, graph_view, "both shapes show {source:?} alike");
        for restored in puts(lens, &source, &tree_view) {
            assert_eq!(restored?, source, "GetPut of {source:?}");
        }
        for kind in KINDS {
            for rating in RATINGS.iter().chain(&[7, 12]) {
                let shown = kinded(Some(kind), *rating);
                for outcome in puts(lens, &source, &shown) {
                    let restored = outcome?;
                    let [again, _] = views(lens, &restored)?;
                    assert_eq!(again, shown, "PutGet of {shown:?} against {source:?}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_case_claims_iso_only_where_put_inverts_every_edit() -> Result<(), Box<dyn std::error::Error>> {
    // Both branches are isomorphisms, and the predicate reads a field no
    // branch writes: the view shows which branch get selected.
    let case = FieldTransform::Case {
        branches: vec![
            when_kind("a", vec![shift(1)]),
            when_kind("b", vec![shift(10)]),
        ],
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
            assert_eq!(
                outcome.ok(),
                Some(shown),
                "an Iso case puts every view back"
            );
        }
    }
    assert_eq!(
        lens.compiled.coercion_class(),
        case.coercion_class(),
        "the migration's class is its one transform's"
    );
    Ok(())
}

#[test]
fn a_case_the_view_shows_puts_back_every_view_its_inverses_reach() -> Result<(), LensError> {
    let case = FieldTransform::Case {
        branches: vec![
            when_kind("a", vec![shift(1)]),
            when_kind("b", vec![shift(10)]),
        ],
    };
    assert_eq!(case.coercion_class(), CoercionClass::Iso);
    assert_round_trips(
        &lens(vec![case]).map_err(|e| LensError::ComplementMismatch {
            detail: e.to_string(),
        })?,
    )
}

#[test]
fn otherwise_runs_where_no_branch_holds_and_round_trips() -> Result<(), LensError> {
    let otherwise = CaseBranch {
        predicate: Expr::Lit(Literal::Bool(true)),
        transforms: vec![shift(100)],
    };
    let case = FieldTransform::Case {
        branches: vec![when_kind("a", vec![shift(1)]), otherwise],
    };
    let lens = lens(vec![case]).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    assert_eq!(
        views(&lens, &kinded(Some("c"), 1))?[0],
        kinded(Some("c"), 101)
    );
    assert_round_trips(&lens)
}

#[test]
fn the_first_branch_whose_predicate_holds_runs_and_no_match_passes_through() -> Result<(), LensError>
{
    // Both predicates hold of a rating above 2; the first wins. A rating of
    // at most 0 matches neither and passes through.
    let above = |bound: i64, transforms| CaseBranch {
        predicate: op(BuiltinOp::Gt, vec![var("rating"), int(bound)]),
        transforms,
    };
    let case = FieldTransform::Case {
        branches: vec![above(2, vec![shift(1)]), above(0, vec![shift(10)])],
    };
    let lens = lens(vec![case.clone()]).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    for (rating, shown) in [(3, 4), (1, 11), (0, 0), (-3, -3)] {
        assert_eq!(
            views(&lens, &kinded(None, rating))?,
            [kinded(None, shown), kinded(None, shown)]
        );
    }
    // The predicates read the field the branches rewrite: put cannot read the
    // branch off the view, and the case claims no more than Opaque.
    assert_eq!(case.coercion_class(), CoercionClass::Opaque);
    let source = kinded(None, 3);
    // An edit within the selected branch goes back through its inverse.
    for outcome in puts(&lens, &source, &kinded(None, 6)) {
        assert_eq!(outcome?, kinded(None, 5));
    }
    // An edit whose pullback the other branch selects is refused as a branch
    // switch, in both shapes.
    for outcome in puts(&lens, &source, &kinded(None, 2)) {
        assert_eq!(
            refusal(&outcome),
            Some(&PutDomainError::CaseBranchSwitched {
                elem: ViewRef::Node(0),
                inverted: Some(0),
                selected: Some(1),
            }),
            "{outcome:?}"
        );
    }
    // An edit whose pullback no branch selects, and the unedited view.
    for outcome in puts(&lens, &source, &kinded(None, 0)) {
        assert_eq!(
            refusal(&outcome),
            Some(&PutDomainError::CaseBranchSwitched {
                elem: ViewRef::Node(0),
                inverted: Some(0),
                selected: None,
            }),
            "{outcome:?}"
        );
    }
    for outcome in puts(&lens, &source, &kinded(None, 4)) {
        assert_eq!(outcome?, source);
    }
    Ok(())
}

#[test]
fn a_branch_of_several_transforms_puts_back_through_all_of_them() -> Result<(), LensError> {
    let reviewed = FieldTransform::ComputeField {
        target_key: "reviewed".to_owned(),
        expr: Expr::Lit(Literal::Bool(true)),
        inverse: None,
        coercion_class: CoercionClass::Projection,
    };
    let case = FieldTransform::Case {
        branches: vec![when_kind("a", vec![shift(1), shift(2), reviewed])],
    };
    assert_eq!(case.coercion_class(), CoercionClass::Projection);
    let lens = lens(vec![case]).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    let source = kinded(Some("a"), 1);
    let mut shown = kinded(Some("a"), 4);
    shown.insert("reviewed".to_owned(), Value::Bool(true));
    assert_eq!(views(&lens, &source)?[0], shown);
    // Both rewrites are inverted, latest first.
    let mut edited = kinded(Some("a"), 10);
    edited.insert("reviewed".to_owned(), Value::Bool(true));
    for outcome in puts(&lens, &source, &edited) {
        assert_eq!(outcome?, kinded(Some("a"), 7));
    }
    // The computed field is derived: an edit of it is refused.
    let mut derived = shown.clone();
    derived.insert("reviewed".to_owned(), Value::Bool(false));
    for outcome in puts(&lens, &source, &derived) {
        assert!(
            matches!(
                refusal(&outcome),
                Some(PutDomainError::DerivedCellEdited { field, .. }) if field == "reviewed"
            ),
            "{outcome:?}"
        );
    }
    // Moving the record out of the branch leaves the field the branch computed
    // in the view; no branch of the restored source writes it, so it is a field
    // of the restored source.
    let mut moved = shown;
    moved.insert("kind".to_owned(), Value::Str("b".into()));
    for outcome in puts(&lens, &source, &moved) {
        assert_eq!(outcome?, moved);
    }
    // Without the computed field the move round-trips.
    for outcome in puts(&lens, &source, &kinded(Some("b"), 4)) {
        assert_eq!(outcome?, kinded(Some("b"), 4));
    }
    Ok(())
}

#[test]
fn nested_cases_are_recognized_from_the_view_at_every_level() -> Result<(), LensError> {
    let positive = |transforms| CaseBranch {
        predicate: op(BuiltinOp::Eq, vec![var("tier"), int(1)]),
        transforms,
    };
    let inner = FieldTransform::Case {
        branches: vec![positive(vec![shift(1000)])],
    };
    let case = FieldTransform::Case {
        branches: vec![
            when_kind("a", vec![shift(1), inner]),
            when_kind("b", vec![shift(10)]),
        ],
    };
    assert_eq!(case.coercion_class(), CoercionClass::Iso);
    let lens = lens(vec![case]).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    let tiered = |kind: &str, tier: i64, rating: i64| {
        let mut fields = kinded(Some(kind), rating);
        fields.insert("tier".to_owned(), Value::Int(tier));
        fields
    };
    assert_eq!(views(&lens, &tiered("a", 1, 0))?[0], tiered("a", 1, 1001));
    // Every edit of the two discriminators and the rating round-trips.
    let source = tiered("a", 1, 0);
    for kind in KINDS {
        for tier in [0, 1] {
            for rating in [0, 5, 1001] {
                let shown = tiered(kind, tier, rating);
                for outcome in puts(&lens, &source, &shown) {
                    let [again, _] = views(&lens, &outcome?)?;
                    assert_eq!(again, shown);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_case_after_a_transform_writing_its_discriminator_keeps_the_recorded_branch()
-> Result<(), LensError> {
    // The program renames `label` to `kind` and then cases on `kind`: the view
    // shows the discriminator only as the rename made it, so put keeps the
    // branch get selected and refuses a view that would switch it.
    let rename = FieldTransform::RenameField {
        old_key: "label".to_owned(),
        new_key: "kind".to_owned(),
    };
    let case = FieldTransform::Case {
        branches: vec![when_kind("a", vec![shift(1)])],
    };
    assert_eq!(
        case.coercion_class(),
        CoercionClass::Iso,
        "alone, the case is recognized"
    );
    let program = vec![rename, case.clone()];
    assert_eq!(case.coercion_class_in(&program), CoercionClass::Opaque);
    let lens = lens(program).map_err(|e| LensError::ComplementMismatch {
        detail: e.to_string(),
    })?;
    assert_eq!(lens.compiled.coercion_class(), CoercionClass::Opaque);
    let source = HashMap::from([
        ("label".to_owned(), Value::Str("a".into())),
        ("rating".to_owned(), Value::Int(1)),
    ]);
    for outcome in puts(&lens, &source, &kinded(Some("a"), 5)) {
        assert_eq!(
            outcome?,
            HashMap::from([
                ("label".to_owned(), Value::Str("a".into())),
                ("rating".to_owned(), Value::Int(4)),
            ])
        );
    }
    for outcome in puts(&lens, &source, &kinded(Some("b"), 5)) {
        assert_eq!(
            refusal(&outcome),
            Some(&PutDomainError::CaseBranchSwitched {
                elem: ViewRef::Node(0),
                inverted: Some(0),
                selected: None,
            }),
            "{outcome:?}"
        );
    }
    Ok(())
}

#[test]
fn a_predicate_that_fails_refuses_get_at_the_node() -> Result<(), Box<dyn std::error::Error>> {
    let lens = lens(vec![FieldTransform::Case {
        branches: vec![when_kind("a", vec![shift(1)])],
    }])?;
    let outcome = asymmetric::get(&lens, &record(kinded(None, 1)));
    assert!(
        outcome.is_err(),
        "a predicate reading an absent field refuses: {outcome:?}"
    );
    Ok(())
}
