//! Morphism and instance documents that send operations to derived terms.

use std::sync::Arc;

use panproto_gat::{OpAssignment, Operation, Sort, Term, Theory};
use panproto_theory_dsl::{TheoryDslError, compile, document::TheoryDocument};

fn binary(name: &str, sort: &str) -> Operation {
    Operation::new(
        name,
        vec![(Arc::from("a"), sort.into()), (Arc::from("b"), sort.into())],
        sort,
    )
}

fn th_magma() -> Theory {
    Theory::new(
        "ThMagma",
        vec![Sort::simple("M")],
        vec![binary("mul", "M")],
        vec![],
    )
}

fn th_ints() -> Theory {
    Theory::new(
        "ThInts",
        vec![Sort::simple("Z")],
        vec![binary("add", "Z"), Operation::nullary("zero", "Z")],
        vec![],
    )
}

fn resolver(name: &str) -> Option<Theory> {
    match name {
        "ThMagma" => Some(th_magma()),
        "ThInts" => Some(th_ints()),
        _ => None,
    }
}

fn swapped() -> Term {
    Term::App {
        op: Arc::from("add"),
        args: vec![Term::Var(Arc::from("b")), Term::Var(Arc::from("a"))],
    }
}

#[test]
fn morphism_op_map_accepts_a_derived_term() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.morphism_term",
        "description": "Interpret mul by addition with its arguments swapped.",
        "morphism": "swap",
        "domain": "ThMagma",
        "codomain": "ThInts",
        "sort_map": { "M": "Z" },
        "op_map": { "mul": { "term": "add(b, a)" } }
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let compiled = compile(&doc, &resolver)?;
    let morphism = compiled.morphisms.get("swap").ok_or("swap compiled")?;
    assert_eq!(
        morphism.op_map.get(&Arc::from("mul")),
        Some(&OpAssignment::Term(swapped()))
    );
    Ok(())
}

#[test]
fn instance_binding_accepts_a_derived_term() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.instance_term",
        "description": "A magma instance on the integers by swapped addition.",
        "instance": "SwapInts",
        "class": "ThMagma",
        "target": "ThInts",
        "bindings": { "M": "Z", "mul": { "term": "add(b, a)" } }
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let compiled = compile(&doc, &resolver)?;
    let morphism = compiled
        .morphisms
        .get("SwapInts")
        .ok_or("SwapInts compiled")?;
    assert_eq!(
        morphism.op_map.get(&Arc::from("mul")),
        Some(&OpAssignment::Term(swapped()))
    );
    assert_eq!(
        morphism.sort_map.get(&Arc::from("M")).map(|s| &**s),
        Some("Z")
    );
    Ok(())
}

#[test]
fn an_ill_typed_derived_term_is_refused_by_the_morphism_check()
-> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.morphism_bad_term",
        "description": "A derived term that uses a variable mul does not bind.",
        "morphism": "bad",
        "domain": "ThMagma",
        "codomain": "ThInts",
        "sort_map": { "M": "Z" },
        "op_map": { "mul": { "term": "add(c, a)" } }
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let refusal = compile(&doc, &resolver).err();
    match refusal.as_ref().map(TheoryDslError::unlocated) {
        Some(TheoryDslError::MorphismCheck { morphism, error }) => {
            assert_eq!(morphism, "bad");
            let message = error.to_string();
            assert!(message.contains('c'), "{message}");
            Ok(())
        }
        other => Err(format!("expected MorphismCheck, got {other:?}").into()),
    }
}

#[test]
fn a_sort_binding_must_be_a_name() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"{
        "id": "dev.panproto.test.instance_sort_term",
        "description": "A sort cannot be bound to a term.",
        "instance": "Bad",
        "class": "ThMagma",
        "target": "ThInts",
        "bindings": { "M": { "term": "zero()" }, "mul": "add" }
    }"#;
    let doc: TheoryDocument = serde_json::from_str(source)?;
    let refusal = compile(&doc, &resolver).err();
    match refusal.as_ref().map(TheoryDslError::unlocated) {
        Some(TheoryDslError::InstanceSortBinding { sort, .. }) => {
            assert_eq!(sort, "M");
            let path = refusal
                .as_ref()
                .and_then(TheoryDslError::path)
                .map(ToString::to_string)
                .unwrap_or_default();
            assert!(path.ends_with("/bindings/M"), "{path}");
            Ok(())
        }
        other => Err(format!("expected InstanceSortBinding, got {other:?}").into()),
    }
}

#[test]
fn the_nickel_contracts_accept_derived_terms_and_names() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"
        let { Instance, .. } = import "panproto/theory.ncl" in
        {
          id = "test.nickel-instance-term",
          description = "a magma instance by swapped addition",
          instance = "SwapInts",
          class = "ThMagma",
          target = "ThInts",
          bindings = { M = "Z", mul = { term = "add(b, a)" } },
        } | Instance
    "#;
    let doc = panproto_theory_dsl::eval::eval_nickel(source, &[])?;
    let compiled = compile(&doc, &resolver)?;
    let morphism = compiled
        .morphisms
        .get("SwapInts")
        .ok_or("SwapInts compiled")?;
    assert_eq!(
        morphism.op_map.get(&Arc::from("mul")),
        Some(&OpAssignment::Term(swapped()))
    );
    Ok(())
}

#[test]
fn the_nickel_contracts_refuse_an_image_that_is_neither() {
    let source = r#"
        let { Morphism, .. } = import "panproto/theory.ncl" in
        {
          id = "test.nickel-morphism-bad",
          description = "an image that is a number",
          morphism = "m",
          domain = "ThMagma",
          codomain = "ThInts",
          sort_map = { M = "Z" },
          op_map = { mul = 3 },
        } | Morphism
    "#;
    assert!(panproto_theory_dsl::eval::eval_nickel(source, &[]).is_err());
}
