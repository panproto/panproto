//! JSON put of a lens whose source and target schemas are read under
//! different protocols.
//!
//! The source protocol classifies an `object` vertex as holding a value of
//! any shape, a record held whole; the target protocol does not. The lens
//! drops that vertex and computes a field of the root from it. `put_serialized`
//! writes the source it restores as JSON and reads it back before its gate,
//! and must read it under the source protocol: under the target's, the
//! record is read as a subtree, and its field `a`, at a union vertex, is
//! refused for holding no discriminator.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, HashSet};

use panproto_gat::Name;
use panproto_inst::{CompiledMigration, parse_json, to_json};
use panproto_lens::{Lens, get};
use panproto_schema::{EdgeRule, Protocol, ScalarKind, Schema, SchemaBuilder};

const ROOT: &str = "rec:body";

fn protocol(name: &str, record_is_a_value: bool) -> Protocol {
    Protocol {
        name: name.into(),
        schema_theory: "ThConstrainedGraph".into(),
        instance_theory: "ThWType".into(),
        edge_rules: vec![EdgeRule {
            edge_kind: "prop".into(),
            src_kinds: vec![],
            tgt_kinds: vec![],
        }],
        obj_kinds: ["rec:body", "rec:body.text", "object", "union"]
            .into_iter()
            .map(Into::into)
            .collect(),
        value_kinds: if record_is_a_value {
            BTreeMap::from([("object".to_owned(), ScalarKind::Any)])
        } else {
            BTreeMap::new()
        },
        ..Protocol::default()
    }
}

fn schema(protocol: &Protocol, with_record: bool) -> Schema {
    let mut builder = SchemaBuilder::new(protocol)
        .vertex(ROOT, "rec:body", None)
        .unwrap()
        .vertex("rec:body.text", "rec:body.text", None)
        .unwrap()
        .edge(ROOT, "rec:body.text", "prop", Some("text"))
        .unwrap();
    if !with_record {
        builder = builder
            .vertex("rec:body.h", "object", None)
            .unwrap()
            .edge(ROOT, "rec:body.h", "prop", Some("h"))
            .unwrap();
    }
    if with_record {
        builder = builder
            .vertex("rec:body.g", "object", None)
            .unwrap()
            .edge(ROOT, "rec:body.g", "prop", Some("g"))
            .unwrap()
            .vertex("rec:body.g.a", "union", None)
            .unwrap()
            .edge("rec:body.g", "rec:body.g.a", "prop", Some("a"))
            .unwrap()
            .vertex("rec:body.g.a.x", "rec:body.text", None)
            .unwrap()
            .variant("rec:body.g.a", "rec:body.g.a.x", Some("x"));
    }
    builder.entry(ROOT).build().unwrap()
}

/// The source holds a record `g` as a value under its protocol; the lens
/// keeps `text` and computes `h` from `g`, so the complement holds `g`, and
/// put gives it back.
#[test]
fn put_serialized_reads_the_source_it_restores_under_the_source_protocol() {
    let source_protocol = protocol("source-protocol", true);
    let target_protocol = protocol("target-protocol", false);
    let src_schema = schema(&source_protocol, true);
    let tgt_schema = schema(&target_protocol, false);
    let lens = Lens {
        compiled: CompiledMigration {
            surviving_verts: tgt_schema
                .vertices
                .keys()
                .cloned()
                .collect::<HashSet<Name>>(),
            surviving_edges: tgt_schema
                .edges
                .keys()
                .filter(|edge| edge.name.as_deref() == Some("text"))
                .cloned()
                .collect(),
            field_transforms: [(
                Name::from(ROOT),
                vec![panproto_inst::FieldTransform::ComputeField {
                    target_key: "h".to_owned(),
                    expr: panproto_expr::Expr::Var("g".into()),
                    inverse: None,
                    coercion_class: panproto_gat::CoercionClass::Projection,
                }],
            )]
            .into(),
            ..CompiledMigration::default()
        },
        src_schema,
        tgt_schema,
    };
    let record = serde_json::json!({"text": "hello", "g": {"a": "kept"}});
    let source = parse_json(&lens.src_schema, &source_protocol, ROOT, &record).unwrap();
    let (view, complement) = get(&lens, &source).unwrap();
    let shown = to_json(&lens.tgt_schema, &view).unwrap();
    assert_eq!(
        shown,
        serde_json::json!({"text": "hello", "h": {"a": "kept"}})
    );

    let restored = panproto_lens::gate::put_serialized(
        &lens,
        &source_protocol,
        &target_protocol,
        &shown,
        &complement,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(restored, record);

    let edited = serde_json::json!({"text": "edited", "h": {"a": "kept"}});
    let restored = panproto_lens::gate::put_serialized(
        &lens,
        &source_protocol,
        &target_protocol,
        &edited,
        &complement,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        restored,
        serde_json::json!({"text": "edited", "g": {"a": "kept"}})
    );
}
