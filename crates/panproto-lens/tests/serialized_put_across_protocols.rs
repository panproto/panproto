//! JSON put of a lens whose source and target schemas are read under
//! different protocols.
//!
//! The source protocol classifies an `object` vertex as holding a value, a
//! record held whole; the target protocol does not, and the lens drops that
//! vertex. `put_serialized` writes the source it restores as JSON and reads
//! it back before its gate, and must read it under the source protocol: under
//! the target's, the record is read as a subtree whose fields the source
//! schema has no edges for.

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
        obj_kinds: ["rec:body", "rec:body.text", "object"]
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
    if with_record {
        builder = builder
            .vertex("rec:body.g", "object", None)
            .unwrap()
            .edge(ROOT, "rec:body.g", "prop", Some("g"))
            .unwrap();
    }
    builder.entry(ROOT).build().unwrap()
}

/// The source holds a record `g` as a value under its protocol; the lens
/// keeps only `text`, so the complement holds `g`, and put gives it back.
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
            surviving_edges: tgt_schema.edges.keys().cloned().collect(),
            ..CompiledMigration::default()
        },
        src_schema,
        tgt_schema,
    };
    let record = serde_json::json!({"text": "hello", "g": {"a": "kept"}});
    let source = parse_json(&lens.src_schema, &source_protocol, ROOT, &record).unwrap();
    let (view, complement) = get(&lens, &source).unwrap();
    let shown = to_json(&lens.tgt_schema, &view).unwrap();
    assert_eq!(shown, serde_json::json!({"text": "hello"}));

    let restored =
        panproto_lens::gate::put_serialized(&lens, &target_protocol, &shown, &complement)
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(restored, record);

    let edited = serde_json::json!({"text": "edited"});
    let restored =
        panproto_lens::gate::put_serialized(&lens, &target_protocol, &edited, &complement)
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        restored,
        serde_json::json!({"text": "edited", "g": {"a": "kept"}})
    );
}
