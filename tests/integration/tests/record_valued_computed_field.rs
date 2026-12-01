#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A computed field survives a JSON round trip of its view.
//!
//! This is the path a binding takes: `get` on a parsed record, the view
//! written to JSON, the JSON read back under the target schema and aligned
//! to the positions the complement records, the computed field that
//! `parse_json` reads as a child folded back into its node's fields, and
//! `put` with the complement from `get`. Putting back the
//! unedited view must restore the source, and putting back a view whose
//! computed field was edited must be refused, whether the field holds a
//! record or a string. Core `put` itself refuses the view as `parse_json`
//! reads it, before the fold, as the reference lens does, unless the
//! source held a child on the computed field's edge, which `put` gives
//! back.

use panproto_inst::{parse_json, to_json};
use panproto_lens::{
    Lens, LensError, PutDomainError, align_view_to_complement, fold_computed_children_into_fields,
};
use panproto_schema::{EdgeRule, Protocol, SchemaBuilder};

/// A protocol that classifies no value kind, as a binding falls back to
/// for a protocol it does not know.
fn protocol() -> Protocol {
    Protocol {
        name: "demo-dsl".into(),
        schema_theory: "ThConstrainedGraph".into(),
        instance_theory: "ThWType".into(),
        edge_rules: vec![
            EdgeRule {
                edge_kind: "record-schema".into(),
                src_kinds: vec![],
                tgt_kinds: vec![],
            },
            EdgeRule {
                edge_kind: "prop".into(),
                src_kinds: vec![],
                tgt_kinds: vec![],
            },
        ],
        obj_kinds: [
            "rec",
            "rec:body",
            "rec:body.text",
            "string",
            "record",
            "object",
        ]
        .into_iter()
        .map(Into::into)
        .collect(),
        ..Protocol::default()
    }
}

/// The lens computing `g` from `text` by `expr`, over a body whose `g`
/// vertex has kind `g_kind`.
fn lens(protocol: &Protocol, g_kind: &str, expr: &str) -> Lens {
    let schema = SchemaBuilder::new(protocol)
        .vertex("rec", "rec", None)
        .unwrap()
        .vertex("rec:body", "rec:body", None)
        .unwrap()
        .vertex("rec:body.text", "rec:body.text", None)
        .unwrap()
        .vertex("rec:body.g", g_kind, None)
        .unwrap()
        .edge("rec", "rec:body", "record-schema", None)
        .unwrap()
        .edge("rec:body", "rec:body.text", "prop", Some("text"))
        .unwrap()
        .edge("rec:body", "rec:body.g", "prop", Some("g"))
        .unwrap()
        .build()
        .unwrap();
    let document = panproto_lens_dsl::eval::eval_json(
        &serde_json::json!({
            "id": "demo.compute-roundtrip",
            "source": "v1",
            "target": "v2",
            "steps": [{ "compute_field": { "target": "g", "expr": expr } }],
        })
        .to_string(),
    )
    .unwrap();
    panproto_lens_dsl::compile(&document, "rec:body", &|_| None)
        .unwrap()
        .instantiate(&schema, protocol)
        .unwrap()
        .into_single()
        .unwrap()
}

/// The lens that renames `text` to `amount` and computes `g` from `text` by
/// `expr` in one stage, over the schema of [`lens`].
///
/// The rename moves the `amount` edge after `g` in the target schema's edge
/// order, so `parse_json` gives the computed child `g` the id the source
/// child `text` holds in the complement; alignment gives `amount` that id
/// back and `g` a fresh one.
fn renaming_lens(protocol: &Protocol, expr: &str) -> Lens {
    let base = lens(protocol, "string", expr);
    let rename = panproto_lens_dsl::eval::eval_json(
        &serde_json::json!({
            "id": "demo.rename-and-compute",
            "source": "v1",
            "target": "v2",
            "steps": [{ "rename_field": { "old": "text", "new": "amount" } }],
        })
        .to_string(),
    )
    .unwrap();
    let mut renaming = panproto_lens_dsl::compile(&rename, "rec:body", &|_| None)
        .unwrap()
        .instantiate(&base.src_schema, protocol)
        .unwrap()
        .into_single()
        .unwrap();
    renaming.compiled.field_transforms = base.compiled.field_transforms;
    renaming
}

/// Get, write the view to JSON, check it is `expected_view`, then read
/// back `shown` (the view as a client returns it), align it to the
/// complement, check that core `put` refuses it as aligned, and put it
/// after folding its computed field back into its node's fields.
fn round_trip(
    protocol: &Protocol,
    lens: &Lens,
    expected_view: &serde_json::Value,
    shown: &serde_json::Value,
) -> Result<serde_json::Value, LensError> {
    round_trip_from(
        protocol,
        lens,
        &serde_json::json!({ "text": "hello" }),
        expected_view,
        shown,
    )
}

/// [`round_trip`] from the source record `source`.
fn round_trip_from(
    protocol: &Protocol,
    lens: &Lens,
    source: &serde_json::Value,
    expected_view: &serde_json::Value,
    shown: &serde_json::Value,
) -> Result<serde_json::Value, LensError> {
    let source = parse_json(&lens.src_schema, protocol, "rec:body", source).unwrap();
    let (view, complement) = panproto_lens::get(lens, &source).unwrap();
    assert_eq!(&to_json(&lens.tgt_schema, &view).unwrap(), expected_view);
    let reparsed = parse_json(&lens.tgt_schema, protocol, "rec:body", shown).unwrap();
    let aligned = align_view_to_complement(lens, &reparsed, &complement)?;
    let direct = panproto_lens::put(lens, &aligned, &complement);
    assert!(
        matches!(&direct, Err(LensError::PutDomain(_))),
        "core put refuses the computed field read back as a child: {direct:?}"
    );
    let folded = fold_computed_children_into_fields(lens, &aligned, &complement);
    panproto_lens::put(lens, &folded, &complement)
        .map(|restored| to_json(&lens.src_schema, &restored).unwrap())
}

#[test]
fn an_unedited_view_with_a_record_valued_computed_field_puts_back() {
    let protocol = protocol();
    let lens = lens(&protocol, "object", "{ a = text }");
    let view = serde_json::json!({ "text": "hello", "g": { "a": "hello" } });
    assert_eq!(
        round_trip(&protocol, &lens, &view, &view).unwrap(),
        serde_json::json!({ "text": "hello" })
    );
}

#[test]
fn an_edited_record_valued_computed_field_is_refused() {
    let protocol = protocol();
    let lens = lens(&protocol, "object", "{ a = text }");
    let view = serde_json::json!({ "text": "hello", "g": { "a": "hello" } });
    let edited = serde_json::json!({ "text": "hello", "g": { "a": "bye" } });
    let refused = round_trip(&protocol, &lens, &view, &edited).unwrap_err();
    assert!(
        matches!(
            &refused,
            LensError::PutDomain(error)
                if matches!(&**error, PutDomainError::DerivedCellEdited { field, .. } if field == "g")
        ),
        "{refused:?}"
    );
}

#[test]
fn an_unedited_view_with_a_string_valued_computed_field_puts_back() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let view = serde_json::json!({ "text": "hello", "g": "HELLO" });
    assert_eq!(
        round_trip(&protocol, &lens, &view, &view).unwrap(),
        serde_json::json!({ "text": "hello" })
    );
}

#[test]
fn an_edited_string_valued_computed_field_is_refused() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let view = serde_json::json!({ "text": "hello", "g": "HELLO" });
    let edited = serde_json::json!({ "text": "hello", "g": "BYE" });
    let refused = round_trip(&protocol, &lens, &view, &edited).unwrap_err();
    assert!(
        matches!(
            &refused,
            LensError::PutDomain(error)
                if matches!(&**error, PutDomainError::DerivedCellEdited { field, .. } if field == "g")
        ),
        "{refused:?}"
    );
}

#[test]
fn an_edited_source_beside_an_unedited_computed_field_is_refused() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let view = serde_json::json!({ "text": "hello", "g": "HELLO" });
    let edited = serde_json::json!({ "text": "bye", "g": "HELLO" });
    let refused = round_trip(&protocol, &lens, &view, &edited).unwrap_err();
    assert!(
        matches!(
            &refused,
            LensError::PutDomain(error)
                if matches!(&**error, PutDomainError::DerivedCellEdited { field, .. } if field == "g")
        ),
        "{refused:?}"
    );
}

#[test]
fn an_edited_source_with_its_recomputed_field_puts_back() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let view = serde_json::json!({ "text": "hello", "g": "HELLO" });
    let edited = serde_json::json!({ "text": "bye", "g": "BYE" });
    assert_eq!(
        round_trip(&protocol, &lens, &view, &edited).unwrap(),
        serde_json::json!({ "text": "bye" })
    );
}

#[test]
fn an_unedited_view_with_a_renamed_field_and_a_computed_field_puts_back() {
    let protocol = protocol();
    let lens = renaming_lens(&protocol, "upper text");
    let view = serde_json::json!({ "amount": "hello", "g": "HELLO" });
    assert_eq!(
        round_trip(&protocol, &lens, &view, &view).unwrap(),
        serde_json::json!({ "text": "hello" })
    );
}

#[test]
fn an_edited_computed_field_beside_a_renamed_field_is_refused() {
    let protocol = protocol();
    let lens = renaming_lens(&protocol, "upper text");
    let view = serde_json::json!({ "amount": "hello", "g": "HELLO" });
    let edited = serde_json::json!({ "amount": "hello", "g": "BYE" });
    let refused = round_trip(&protocol, &lens, &view, &edited).unwrap_err();
    assert!(
        matches!(
            &refused,
            LensError::PutDomain(error)
                if matches!(&**error, PutDomainError::DerivedCellEdited { field, .. } if field == "g")
        ),
        "{refused:?}"
    );
}

/// A source that holds a child on the computed field's own edge presents
/// the child and the computed field under one JSON key. Get records the
/// shadowed child, so the JSON put gives it back: the unedited view
/// restores the source child. In memory, the view read from JSON, aligned
/// or folded, holds the field otherwise than get does, and put refuses it.
#[test]
fn a_computed_field_whose_edge_carries_a_source_child_gives_it_back() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let source_json = serde_json::json!({ "text": "hello", "g": "x" });
    let view = serde_json::json!({ "text": "hello", "g": "HELLO" });
    let source = parse_json(&lens.src_schema, &protocol, "rec:body", &source_json).unwrap();
    let (got, complement) = panproto_lens::get(&lens, &source).unwrap();
    assert_eq!(to_json(&lens.tgt_schema, &got).unwrap(), view);
    let reparsed = parse_json(&lens.tgt_schema, &protocol, "rec:body", &view).unwrap();
    let aligned = align_view_to_complement(&lens, &reparsed, &complement).unwrap();
    assert!(panproto_lens::put(&lens, &aligned, &complement).is_err());
    let folded = fold_computed_children_into_fields(&lens, &aligned, &complement);
    assert!(panproto_lens::put(&lens, &folded, &complement).is_err());
    let restored =
        panproto_lens::gate::put_serialized(&lens, &protocol, &protocol, &view, &complement)
            .unwrap();
    assert_eq!(restored, source_json);
}

/// Editing the computed field over a shadowed source child names a view no
/// source gets, so `put` refuses it.
#[test]
fn an_edited_computed_field_whose_edge_carries_a_source_child_is_refused() {
    let protocol = protocol();
    let lens = lens(&protocol, "string", "upper text");
    let source = parse_json(
        &lens.src_schema,
        &protocol,
        "rec:body",
        &serde_json::json!({ "text": "hello", "g": "x" }),
    )
    .unwrap();
    let (_, complement) = panproto_lens::get(&lens, &source).unwrap();
    let edited = serde_json::json!({ "text": "hello", "g": "BYE" });
    let reparsed = parse_json(&lens.tgt_schema, &protocol, "rec:body", &edited).unwrap();
    let aligned = align_view_to_complement(&lens, &reparsed, &complement).unwrap();
    let folded = fold_computed_children_into_fields(&lens, &aligned, &complement);
    for view in [&aligned, &folded] {
        let refused = panproto_lens::put(&lens, view, &complement).unwrap_err();
        assert!(matches!(&refused, LensError::PutDomain(_)), "{refused:?}");
    }
}
