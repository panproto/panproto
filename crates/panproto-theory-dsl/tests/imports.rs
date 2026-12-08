//! Integration tests for theory imports and namespacing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use panproto_gat::{Sort, Theory};
use panproto_theory_dsl::{TheoryDslError, compile, document::TheoryDocument};

fn th_x() -> Theory {
    let sorts = vec![Sort::simple("X")];
    Theory::new("ThX", sorts, vec![], vec![])
}

fn resolver_with(theories: Vec<(String, Theory)>) -> impl Fn(&str) -> Option<Theory> {
    move |name: &str| -> Option<Theory> {
        for (n, t) in &theories {
            if n == name {
                return Some(t.clone());
            }
        }
        None
    }
}

#[test]
fn imports_expose_names() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.imports_expose",
        "description": "Import ThX and expose X.",
        "theory": "ThB",
        "imports": [{ "from": "ThX", "expose": ["X"] }],
        "sorts": [{ "name": "Y", "params": [{ "name": "x", "sort": "X" }] }]
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let resolver = resolver_with(vec![("ThX".to_owned(), th_x())]);
    let compiled = compile(&doc, &resolver)?;
    let th_b = compiled.theories.get("ThB").expect("ThB compiled");
    // X is exposed: it appears as a sort in the merged theory under
    // its original name.
    assert!(th_b.find_sort("X").is_some());
    // Y has a dependent parameter of sort X.
    let y = th_b.find_sort("Y").expect("Y present");
    assert_eq!(y.params.len(), 1);
    assert_eq!(&*y.params[0].sort.head().clone(), "X");
    Ok(())
}

#[test]
fn imports_with_alias() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.imports_alias",
        "description": "Import ThX with an alias G and reference G.X.",
        "theory": "ThB",
        "imports": [{ "from": "ThX", "alias": "G" }],
        "sorts": [{ "name": "Y", "params": [{ "name": "x", "sort": "G.X" }] }]
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let resolver = resolver_with(vec![("ThX".to_owned(), th_x())]);
    let compiled = compile(&doc, &resolver)?;
    let th_b = compiled.theories.get("ThB").expect("ThB compiled");
    // The imported sort appears under its canonical aliased name
    // `G_X`.
    assert!(th_b.find_sort("G_X").is_some());
    let y = th_b.find_sort("Y").expect("Y present");
    assert_eq!(&*y.params[0].sort.head().clone(), "G_X");
    Ok(())
}

#[test]
fn imports_missing_theory_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.imports_missing",
        "description": "Import a nonexistent theory.",
        "theory": "ThB",
        "imports": [{ "from": "ThNope" }],
        "sorts": []
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let resolver = resolver_with(vec![]);
    let err = compile(&doc, &resolver).expect_err("should reject bad import");
    match err.unlocated() {
        TheoryDslError::TheoryNotFound { name, .. } => {
            assert_eq!(name, "ThNope");
        }
        other => panic!("expected TheoryNotFound, got {other:?}"),
    }
    let _ = Arc::<str>::from("unused");
    Ok(())
}

#[test]
fn a_nickel_theory_with_imports_passes_the_theory_contract_and_resolves_its_names()
-> Result<(), Box<dyn std::error::Error>> {
    let source = "let { Theory, .. } = import \"panproto/theory.ncl\" in\n\
        { id = \"x\", description = \"\", theory = \"T\",\n\
          imports = [{ from = \"ThGraph\", alias = \"G\", expose = [\"Vertex\"] }],\n\
          ops = [{ name = \"root\", input = \"G.Edge\", output = \"Vertex\" }] } | Theory";
    let compiled = panproto_theory_dsl::compile_source(
        source,
        panproto_theory_dsl::SourceFormat::Nickel,
        &panproto_theory_dsl::builtin_resolver(),
    )?;
    let theory = compiled.theories.get("T").ok_or("T is compiled")?;
    let sorts: Vec<&str> = theory.sorts.iter().map(|s| &*s.name).collect();
    assert!(
        sorts.contains(&"Vertex") && sorts.contains(&"G_Edge"),
        "{sorts:?}"
    );
    let root = theory.find_op("root").ok_or("root is compiled")?;
    assert_eq!(root.inputs[0].1.to_string(), "G_Edge");
    assert_eq!(root.output.to_string(), "Vertex");
    Ok(())
}

/// A monoid with associativity as an equation and the left unit law as a
/// rewrite rule.
fn th_monoid() -> Theory {
    use panproto_gat::{DirectedEquation, Equation, Operation, Term};
    let app = |op: &str, args: Vec<Term>| Term::App {
        op: Arc::from(op),
        args,
    };
    let var = |name: &str| Term::Var(Arc::from(name));
    Theory::full(
        "ThMonoid",
        vec![],
        vec![Sort::simple("M")],
        vec![
            Operation::new(
                "mul",
                vec![(Arc::from("a"), "M".into()), (Arc::from("b"), "M".into())],
                "M",
            ),
            Operation::nullary("unit", "M"),
        ],
        vec![Equation::new(
            "assoc",
            app("mul", vec![app("mul", vec![var("x"), var("y")]), var("z")]),
            app("mul", vec![var("x"), app("mul", vec![var("y"), var("z")])]),
        )],
        vec![DirectedEquation::new(
            "unit_left",
            app("mul", vec![app("unit", vec![]), var("x")]),
            var("x"),
            panproto_expr::Expr::Var("x".into()),
        )],
        vec![],
    )
}

#[test]
fn imports_keep_equations_and_directed_equations() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.imports_laws",
        "description": "Import a monoid under an alias; its laws come along, renamed.",
        "theory": "ThGroup",
        "imports": [{ "from": "ThMonoid", "alias": "G" }],
        "ops": [{ "name": "inv", "inputs": [{ "name": "a", "sort": "G.M" }], "output": "G.M" }]
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let resolver = resolver_with(vec![("ThMonoid".to_owned(), th_monoid())]);
    let compiled = compile(&doc, &resolver)?;
    let group = compiled.theories.get("ThGroup").ok_or("ThGroup compiled")?;
    assert_eq!(group.eqs.len(), 1);
    let assoc = &group.eqs[0];
    assert_eq!(&*assoc.name, "G_assoc");
    assert_eq!(assoc.lhs.to_string(), "G_mul(G_mul(x, y), z)");
    assert_eq!(assoc.rhs.to_string(), "G_mul(x, G_mul(y, z))");
    assert_eq!(group.directed_eqs.len(), 1);
    let unit_left = &group.directed_eqs[0];
    assert_eq!(&*unit_left.name, "G_unit_left");
    assert_eq!(unit_left.lhs.to_string(), "G_mul(G_unit(), x)");
    assert_eq!(unit_left.rhs.to_string(), "x");
    Ok(())
}

#[test]
fn exposed_imports_keep_laws_over_the_exposed_names() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.imports_laws_exposed",
        "description": "Import a monoid exposing its names.",
        "theory": "ThGroup",
        "imports": [{ "from": "ThMonoid", "expose": ["M", "mul", "unit"] }],
        "ops": [{ "name": "inv", "inputs": [{ "name": "a", "sort": "M" }], "output": "M" }]
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let resolver = resolver_with(vec![("ThMonoid".to_owned(), th_monoid())]);
    let compiled = compile(&doc, &resolver)?;
    let group = compiled.theories.get("ThGroup").ok_or("ThGroup compiled")?;
    let names: Vec<&str> = group.eqs.iter().map(|e| &*e.name).collect();
    assert_eq!(names, vec!["ThMonoid_assoc"]);
    assert_eq!(group.eqs[0].lhs.to_string(), "mul(mul(x, y), z)");
    assert_eq!(group.directed_eqs.len(), 1);
    assert_eq!(group.directed_eqs[0].lhs.to_string(), "mul(unit(), x)");
    Ok(())
}
