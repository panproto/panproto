//! The `case` step: its grammar, its compilation to one case transform at the
//! body anchor, the refusal of a schema-level step inside a branch, the byte
//! range each refusal points at, and get and put through a case composed with
//! a structural step.

use panproto_expr::{Expr, Literal};
use panproto_inst::FieldTransform;
use panproto_lens_dsl::shape::{Expected, ShapeProblem};
use panproto_lens_dsl::{
    CompiledLens, LensDocument, LensDslError, SourceFormat, compile_source, compile_with_refs,
};
use panproto_schema::{Protocol, Schema, SchemaBuilder};

const fn no_lenses(_id: &str) -> Option<CompiledLens> {
    None
}

/// A step-list document holding `steps`.
fn doc(steps: &str) -> String {
    format!(r#"{{"id": "x", "source": "s", "target": "t", "steps": [{steps}]}}"#)
}

fn compile(source: &str) -> Result<CompiledLens, LensDslError> {
    compile_source(source, SourceFormat::Json, "b", &no_lenses)
}

/// The refusal of `source`, with the path it names and the text it points at.
fn refusal(source: &str) -> (LensDslError, Option<String>, Option<String>) {
    let error = match compile(source) {
        Ok(compiled) => panic!("{source} must be refused, compiled {:?}", compiled.id),
        Err(error) => error,
    };
    let path = error.path().map(ToString::to_string);
    let text = match &error {
        LensDslError::Spanned { src, span, .. } => src
            .get(span.offset()..span.offset() + span.len())
            .map(str::to_owned),
        _ => None,
    };
    (error, path, text)
}

/// The value-level transforms of `compiled` at `anchor`, stage by stage.
fn stage_transforms(compiled: &CompiledLens, anchor: &str) -> Vec<Vec<FieldTransform>> {
    compiled
        .stages
        .iter()
        .map(|stage| {
            stage
                .field_transforms
                .get(anchor)
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// The branches of the one case transform `transforms` holds: each as its
/// predicate and the variant names of its transforms.
fn branches(transforms: &[FieldTransform]) -> Vec<(Expr, Vec<&'static str>)> {
    let [FieldTransform::Case { branches }] = transforms else {
        panic!("one case transform, got {transforms:?}");
    };
    branches
        .iter()
        .map(|branch| {
            let names = branch
                .transforms
                .iter()
                .map(|transform| match transform {
                    FieldTransform::ApplyExpr { .. } => "apply_expr",
                    FieldTransform::ComputeField { .. } => "compute_field",
                    FieldTransform::Case { .. } => "case",
                    _ => "other",
                })
                .collect();
            (branch.predicate.clone(), names)
        })
        .collect()
}

const REVIEW: &str = r#"{"case": {"branches": [
    {"when": "kind == \"review\"", "then": [
        {"apply_expr": {"field": "rating", "expr": "rating * 2", "inverse": "rating / 2", "coercion": "iso"}},
        {"compute_field": {"target": "reviewed", "expr": "True"}}
    ]},
    {"when": "kind == \"note\"", "then": []}
], "otherwise": [{"compute_field": {"target": "reviewed", "expr": "False"}}]}}"#;

#[test]
fn a_case_compiles_to_one_stage_holding_one_case_at_the_body_anchor() -> Result<(), LensDslError> {
    let compiled = compile(&doc(REVIEW))?;
    assert_eq!(compiled.stages.len(), 1);
    assert!(
        compiled.stages[0].chain.steps.is_empty(),
        "a case adds no protolens"
    );
    let stages = stage_transforms(&compiled, "b");
    let found = branches(&stages[0]);
    let names: Vec<&[&str]> = found.iter().map(|(_, names)| names.as_slice()).collect();
    assert_eq!(
        names,
        [
            &["apply_expr", "compute_field"][..],
            &[],
            &["compute_field"]
        ],
        "the branches in order, then otherwise"
    );
    assert_eq!(
        found[2].0,
        Expr::Lit(Literal::Bool(true)),
        "otherwise always holds"
    );
    Ok(())
}

#[test]
fn an_absent_or_empty_otherwise_adds_no_branch() -> Result<(), LensDslError> {
    for case in [
        r#"{"case": {"branches": [{"when": "a", "then": []}]}}"#,
        r#"{"case": {"branches": [{"when": "a", "then": []}], "otherwise": []}}"#,
    ] {
        let compiled = compile(&doc(case))?;
        let stages = stage_transforms(&compiled, "b");
        assert_eq!(branches(&stages[0]).len(), 1, "{case}");
    }
    let compiled = compile(&doc(r#"{"case": {"branches": []}}"#))?;
    let stages = stage_transforms(&compiled, "b");
    assert!(
        branches(&stages[0]).is_empty(),
        "a case with no branch is the identity"
    );
    Ok(())
}

#[test]
fn a_case_inside_a_scoped_step_runs_at_the_focus_and_cases_nest() -> Result<(), LensDslError> {
    let nested = r#"{"case": {"branches": [{"when": "a", "then": [
        {"case": {"branches": [{"when": "b", "then": [
            {"apply_expr": {"field": "x", "expr": "x + 1"}}
        ]}]}}
    ]}]}}"#;
    let scoped = format!(r#"{{"scoped": {{"focus": "item", "inner": [{nested}]}}}}"#);
    let compiled = compile(&doc(&scoped))?;
    assert!(stage_transforms(&compiled, "b").iter().all(Vec::is_empty));
    let stages = stage_transforms(&compiled, "item");
    let outer = branches(&stages[0]);
    assert_eq!(outer[0].1, ["case"]);
    let [FieldTransform::Case { branches: inner }] = stages[0].as_slice() else {
        panic!("one case at the focus");
    };
    assert_eq!(branches(&inner[0].transforms)[0].1, ["apply_expr"]);
    Ok(())
}

#[test]
fn a_case_composes_with_the_steps_around_it_in_order() -> Result<(), LensDslError> {
    let steps = format!(
        r#"{{"apply_expr": {{"field": "rating", "expr": "rating + 1"}}}}, {REVIEW}, {{"rename_field": {{"old": "a", "new": "c"}}}}"#
    );
    let compiled = compile(&doc(&steps))?;
    assert_eq!(compiled.stages.len(), 3, "one stage per step");
    let flat = compiled
        .field_transforms
        .get("b")
        .cloned()
        .unwrap_or_default();
    assert!(matches!(
        flat.as_slice(),
        [
            FieldTransform::ApplyExpr { .. },
            FieldTransform::Case { .. }
        ]
    ));
    assert_eq!(compiled.stages[2].chain.steps.len(), 1);
    Ok(())
}

#[test]
fn a_schema_level_step_in_a_branch_is_refused_where_it_stands() {
    let cases = [
        (
            r#"{"case": {"branches": [{"when": "a", "then": [{"remove_field": "x"}]}]}}"#,
            "/steps/0/case/branches/0/then/0",
            r#"{"remove_field": "x"}"#,
            "remove_field",
        ),
        (
            r#"{"case": {"branches": [], "otherwise": [{"apply_expr": {"field": "x", "expr": "x"}}, {"add_field": {"name": "n", "kind": "string"}}]}}"#,
            "/steps/0/case/otherwise/1",
            r#"{"add_field": {"name": "n", "kind": "string"}}"#,
            "add_field",
        ),
        (
            r#"{"case": {"branches": [{"when": "a", "then": [{"case": {"branches": [{"when": "b", "then": [{"scoped": {"focus": "f", "inner": []}}]}]}}]}]}}"#,
            "/steps/0/case/branches/0/then/0/case/branches/0/then/0",
            r#"{"scoped": {"focus": "f", "inner": []}}"#,
            "scoped",
        ),
    ];
    for (step, at, text, refused) in cases {
        let (error, path, pointed) = refusal(&doc(step));
        assert_eq!(path.as_deref(), Some(at), "{error:?}");
        assert_eq!(pointed.as_deref(), Some(text), "{error:?}");
        assert!(
            matches!(
                error.unlocated(),
                LensDslError::StructuralStepInCase { step } if *step == refused
            ),
            "{error:?}"
        );
    }
}

#[test]
fn a_case_refuses_its_predicate_and_branch_steps_in_document_order() {
    let (error, path, pointed) = refusal(&doc(
        r#"{"case": {"branches": [{"when": "(", "then": [{"remove_field": "x"}]}]}}"#,
    ));
    assert_eq!(path.as_deref(), Some("/steps/0/case/branches/0/when"));
    assert_eq!(pointed.as_deref(), Some(r#""(""#));
    assert!(
        matches!(error.unlocated(), LensDslError::ExprParse { .. }),
        "{error:?}"
    );

    let (error, path, _) = refusal(&doc(
        r#"{"case": {"branches": [{"when": "a", "then": [{"apply_expr": {"field": "x", "expr": ")"}}]}]}}"#,
    ));
    assert_eq!(
        path.as_deref(),
        Some("/steps/0/case/branches/0/then/0/apply_expr/expr")
    );
    assert!(
        matches!(error.unlocated(), LensDslError::ExprParse { .. }),
        "{error:?}"
    );
}

#[test]
fn the_grammar_refuses_a_malformed_case() {
    let cases = [
        (
            r#"{"case": {}}"#,
            "/steps/0/case",
            ShapeProblem::MissingField {
                field: "branches".to_owned(),
            },
        ),
        (
            r#"{"case": {"branches": [{"then": []}]}}"#,
            "/steps/0/case/branches/0",
            ShapeProblem::MissingField {
                field: "when".to_owned(),
            },
        ),
        (
            r#"{"case": {"branches": [{"when": 1, "then": []}]}}"#,
            "/steps/0/case/branches/0/when",
            ShapeProblem::WrongType {
                expected: Expected::String,
            },
        ),
        (
            r#"{"case": {"branches": [], "default": []}}"#,
            "/steps/0/case/default",
            ShapeProblem::UnknownField,
        ),
        (
            r#"{"case": {"branches": [], "otherwise": {}}}"#,
            "/steps/0/case/otherwise",
            ShapeProblem::WrongType {
                expected: Expected::Array,
            },
        ),
    ];
    for (step, at, problem) in cases {
        let (error, path, _) = refusal(&doc(step));
        assert_eq!(path.as_deref(), Some(at), "{error:?}");
        assert!(
            matches!(error.unlocated(), LensDslError::Shape { problem: found, .. } if *found == problem),
            "{error:?}"
        );
    }
}

fn protocol() -> Protocol {
    Protocol {
        name: "test".into(),
        schema_theory: "ThGraph".into(),
        instance_theory: "ThWType".into(),
        obj_kinds: vec!["object".into(), "string".into(), "integer".into()],
        ..Protocol::default()
    }
}

/// `b` with the string `label` and the integer `rating` as properties.
fn labelled_schema() -> Result<Schema, Box<dyn std::error::Error>> {
    Ok(SchemaBuilder::new(&protocol())
        .entry("b")
        .vertex("b", "object", None)?
        .vertex("b.label", "string", None)?
        .vertex("b.rating", "integer", None)?
        .edge("b", "b.label", "prop", Some("label"))?
        .edge("b", "b.rating", "prop", Some("rating"))?
        .build()?)
}

/// A case on `kind` that adds 1 to the rating of a review and 10 to that
/// of a note.
const RATINGS_CASE: &str = r#"{"case": {"branches": [
    {"when": "kind == \"review\"", "then": [{"apply_expr": {"field": "rating",
        "expr": "rating + 1", "inverse": "rating - 1", "coercion": "iso"}}]},
    {"when": "kind == \"note\"", "then": [{"apply_expr": {"field": "rating",
        "expr": "rating + 10", "inverse": "rating - 10", "coercion": "iso"}}]}
]}}"#;

/// Get `source` through `compiled` at [`labelled_schema`], check `GetPut`,
/// and put back each of `edits` with the source it must restore, checking
/// `PutGet` on each.
fn assert_round_trips(
    compiled: &CompiledLens,
    source: &serde_json::Value,
    view: &serde_json::Value,
    edits: &[(serde_json::Value, serde_json::Value)],
) -> Result<(), Box<dyn std::error::Error>> {
    let schema = labelled_schema()?;
    let protocol = protocol();
    let lens = compiled.instantiate(&schema, &protocol)?;
    let read = |schema: &Schema, json: &serde_json::Value| {
        panproto_inst::parse::parse_json(schema, &protocol, "b", json)
    };
    let instance = read(&schema, source)?;
    let (shown, complement) = lens.get(&instance)?;
    assert_eq!(&panproto_inst::to_json(lens.tgt_schema(), &shown)?, view);
    let restored = lens.put(&shown, &complement)?;
    assert_eq!(&panproto_inst::to_json(&schema, &restored)?, source);
    for (edited, expected) in edits {
        let restored = lens.put(&read(lens.tgt_schema(), edited)?, &complement)?;
        assert_eq!(&panproto_inst::to_json(&schema, &restored)?, expected);
        let (again, _) = lens.get(&restored)?;
        assert_eq!(&panproto_inst::to_json(lens.tgt_schema(), &again)?, edited);
    }
    Ok(())
}

#[test]
fn a_case_after_a_rename_puts_a_discriminator_edit_back_through_both()
-> Result<(), Box<dyn std::error::Error>> {
    // The rename is its own stage, so the case reads the renamed field and put
    // reads the branch off the view before the rename is undone.
    let compiled = compile(&doc(&format!(
        r#"{{"rename_field": {{"old": "label", "new": "kind"}}}}, {RATINGS_CASE}"#
    )))?;
    assert_eq!(compiled.stages.len(), 2);
    let edits = [
        (
            serde_json::json!({"kind": "review", "rating": 7}),
            serde_json::json!({"label": "review", "rating": 6}),
        ),
        (
            serde_json::json!({"kind": "note", "rating": 15}),
            serde_json::json!({"label": "note", "rating": 5}),
        ),
        (
            serde_json::json!({"kind": "memo", "rating": 4}),
            serde_json::json!({"label": "memo", "rating": 4}),
        ),
    ];
    assert_round_trips(
        &compiled,
        &serde_json::json!({"label": "review", "rating": 2}),
        &serde_json::json!({"kind": "review", "rating": 3}),
        &edits,
    )
}

#[test]
fn a_vertical_composition_of_a_case_and_a_rename_round_trips_like_the_step_list()
-> Result<(), Box<dyn std::error::Error>> {
    // The parts are composed in the opposite order: the case reads `label`
    // before the rename moves it to `kind`.
    let case = RATINGS_CASE.replace("kind ==", "label ==");
    let text = format!(
        r#"{{"id": "x", "source": "s", "target": "t", "compose": {{"mode": "vertical",
            "lenses": [{{"inline": {{"steps": [{case}]}}}},
                       {{"inline": {{"steps": [{{"rename_field": {{"old": "label", "new": "kind"}}}}]}}}}]}}}}"#
    );
    let document: LensDocument = panproto_lens_dsl::eval::eval_json(&text)?;
    let compiled = compile_with_refs(&document, "b", &std::collections::HashMap::new())?;
    assert_eq!(compiled.stages.len(), 2);
    let edits = [(
        serde_json::json!({"kind": "note", "rating": 15}),
        serde_json::json!({"label": "note", "rating": 5}),
    )];
    assert_round_trips(
        &compiled,
        &serde_json::json!({"label": "review", "rating": 2}),
        &serde_json::json!({"kind": "review", "rating": 3}),
        &edits,
    )
}
