//! The node-link JSON codec against its conformance set.
//!
//! No standard suite exists for the node-link vocabulary, so the set under
//! `fixtures/conformance/nodelink` is built from the rules the
//! node-link-json page cites, each case's rule and source recorded in its
//! `MANIFEST`. A positive case passes when the codec reads it, writes the
//! canonical text its `.expected` file holds, and reads that text back as
//! the same graph; a negative case passes when the codec refuses it with
//! the refusal the manifest names.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use panproto_inst::GInstance;
use panproto_io::ParseInstanceError;
use panproto_io::nodelink::{NodeLinkCodec, NodeLinkReadError, NodeLinkSchemaFault, write};
use panproto_schema::{Schema, SchemaBuilder};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/conformance/nodelink")
}

/// The schema the manifest names: vertices `a` and `b`, the hyper-edge
/// `h`, and the schema edges `a -prop x-> b` and `a -item-> a`.
fn schema() -> Schema {
    let protocol = panproto_protocols::text::nodelink::protocol();
    SchemaBuilder::new(&protocol)
        .vertex("a", "object", None)
        .unwrap()
        .vertex("b", "object", None)
        .unwrap()
        .edge("a", "b", "prop", Some("x"))
        .unwrap()
        .edge("a", "a", "item", None)
        .unwrap()
        .hyper_edge(
            "h",
            "fan",
            HashMap::from([("parent".to_owned(), "a".to_owned())]),
            "parent",
        )
        .unwrap()
        .build()
        .unwrap()
}

/// The refusal's name, as the manifest writes it.
fn refusal_name(error: &ParseInstanceError) -> &'static str {
    match error {
        ParseInstanceError::Json(_) => "Json",
        ParseInstanceError::DuplicateMember { .. } => "DuplicateMember",
        ParseInstanceError::NodeLink { error, .. } => match error {
            NodeLinkReadError::UnknownMember { .. } => "UnknownMember",
            NodeLinkReadError::MissingMember { .. } => "MissingMember",
            NodeLinkReadError::Form { .. } => "Form",
            NodeLinkReadError::Payload(_) => "Payload",
            NodeLinkReadError::DuplicateNode(_) => "DuplicateNode",
            NodeLinkReadError::DuplicateEdge(_) => "DuplicateEdge",
            NodeLinkReadError::DanglingEdge { .. } => "DanglingEdge",
            NodeLinkReadError::Schema(NodeLinkSchemaFault::UnknownAnchor { .. }) => {
                "UnknownAnchor"
            }
            NodeLinkReadError::Schema(NodeLinkSchemaFault::UnknownEdge { .. }) => "UnknownEdge",
            NodeLinkReadError::Schema(NodeLinkSchemaFault::EndpointMismatch { .. }) => {
                "EndpointMismatch"
            }
            other => panic!("unnamed refusal {other:?}"),
        },
        other => panic!("unexpected refusal {other}"),
    }
}

#[test]
fn every_node_link_conformance_case_reads_writes_or_refuses_as_its_manifest_states() {
    let manifest = std::fs::read_to_string(corpus().join("MANIFEST")).unwrap();
    let codec = NodeLinkCodec::new();
    let schema = schema();
    let (mut positive, mut negative) = (0, 0);
    for line in manifest.lines().filter(|line| !line.starts_with('#')) {
        let mut parts = line.split('\t');
        let (name, outcome) = (parts.next().unwrap(), parts.next().unwrap());
        assert!(parts.next().is_some_and(|rule| !rule.is_empty()), "{name}");
        let input = std::fs::read(corpus().join(name)).unwrap();
        let read = codec.read(&schema, &input);
        if outcome == "ok" {
            positive += 1;
            let graph = read.unwrap_or_else(|e| panic!("{name}: {e}"));
            let text = String::from_utf8(write(&schema, &graph).unwrap()).unwrap();
            let expected =
                std::fs::read_to_string(corpus().join(format!("{name}.expected"))).unwrap();
            assert_eq!(text, expected, "{name}");
            let again = codec.read(&schema, text.as_bytes()).unwrap();
            assert!(GInstance::identical(&again, &graph), "{name}");
        } else {
            negative += 1;
            let error = read.expect_err(name);
            assert_eq!(refusal_name(&error), outcome, "{name}: {error}");
        }
    }
    assert_eq!((positive, negative), (11, 17));
}

#[test]
fn the_registry_reads_and_writes_node_link_json_by_name() {
    let registry = panproto_io::default_registry();
    let schema = schema();
    let input = std::fs::read(corpus().join("vocabulary-shapes-and-fans.json")).unwrap();
    for name in ["nodelink", "node-link"] {
        let graph = registry.parse_graph(name, &schema, &input).unwrap();
        let text = registry.emit_graph(name, &schema, &graph).unwrap();
        let expected =
            std::fs::read(corpus().join("vocabulary-shapes-and-fans.json.expected")).unwrap();
        assert_eq!(text, expected);
    }
}
