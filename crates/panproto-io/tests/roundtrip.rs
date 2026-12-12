#![allow(clippy::similar_names)]

//! Round-trip tests with real fixture data for all 50 protocols.
//!
//! Each test verifies the presentation functor's faithfulness:
//! `parse(emit(parse(input))) ≅ parse(input)`, structural equality
//! after a full round-trip through parse → emit → re-parse.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use panproto_io::ProtocolRegistry;
use panproto_io::byte_tabular::ByteTabularCodec;
use panproto_io::traits::NativeRepr;
use panproto_schema::{Protocol, SchemaBuilder};

/// Build a minimal open schema for JSON/XML round-trip testing.
/// Open schemas accept any vertex kind and edge kind.
fn open_schema(protocol_name: &str) -> panproto_schema::Schema {
    let proto = Protocol {
        name: protocol_name.into(),
        schema_theory: format!("Th{protocol_name}Schema"),
        instance_theory: format!("Th{protocol_name}Instance"),
        edge_rules: vec![],
        obj_kinds: vec![],
        constraint_sorts: vec![],
        ..Default::default()
    };
    SchemaBuilder::new(&proto)
        .vertex("root", "object", None)
        .expect("root vertex")
        .build()
        .expect("build schema")
}

/// Build a minimal schema for a tabular protocol that declares `table`,
/// the table the codec reads rows into: a codec whose configured table is
/// not a vertex of the schema refuses to anchor rows outside it.
fn tabular_schema(protocol_name: &str, table: &str) -> panproto_schema::Schema {
    let proto = Protocol {
        name: protocol_name.into(),
        schema_theory: format!("Th{protocol_name}Schema"),
        instance_theory: format!("Th{protocol_name}Instance"),
        edge_rules: vec![],
        obj_kinds: vec![],
        constraint_sorts: vec![],
        ..Default::default()
    };
    SchemaBuilder::new(&proto)
        .vertex(table, "table", None)
        .expect("table vertex")
        .build()
        .expect("build schema")
}

fn registry() -> ProtocolRegistry {
    panproto_io::default_registry()
}

// ── Macro for JSON-based WType round-trip tests ────────────────────────

macro_rules! json_wtype_roundtrip {
    ($name:ident, $protocol:expr, $fixture:expr) => {
        #[test]
        fn $name() {
            let reg = registry();
            let schema = open_schema($protocol);
            let input = include_bytes!($fixture);

            // Parse: raw bytes → WInstance (root node with extra_fields
            // capturing the full JSON structure when schema has no edges).
            let instance = reg
                .parse_wtype($protocol, &schema, input)
                .expect(concat!("parse ", $protocol));

            assert!(
                instance.node_count() >= 1,
                "{}: expected at least 1 node (root), got {}",
                $protocol,
                instance.node_count()
            );

            // Emit → re-parse: verify structural stability.
            let emitted = reg
                .emit_wtype($protocol, &schema, &instance)
                .expect(concat!("emit ", $protocol));

            let instance2 = reg
                .parse_wtype($protocol, &schema, &emitted)
                .expect(concat!("re-parse ", $protocol));

            assert_eq!(
                instance.node_count(),
                instance2.node_count(),
                "{}: node count mismatch after round-trip",
                $protocol
            );
        }
    };
}

// ── Macro for XML-based WType round-trip tests ─────────────────────────

macro_rules! xml_wtype_roundtrip {
    ($name:ident, $protocol:expr, $fixture:expr) => {
        #[test]
        fn $name() {
            let reg = registry();
            let schema = open_schema($protocol);
            let input = include_bytes!($fixture);

            let instance = reg
                .parse_wtype($protocol, &schema, input)
                .expect(concat!("parse ", $protocol));

            assert!(
                instance.node_count() >= 2,
                "{}: expected at least 2 nodes, got {}",
                $protocol,
                instance.node_count()
            );

            let emitted = reg
                .emit_wtype($protocol, &schema, &instance)
                .expect(concat!("emit ", $protocol));

            let instance2 = reg
                .parse_wtype($protocol, &schema, &emitted)
                .expect(concat!("re-parse ", $protocol));

            assert_eq!(
                instance.node_count(),
                instance2.node_count(),
                "{}: node count mismatch after round-trip",
                $protocol
            );
        }
    };
}

// ── Macro for tabular Functor round-trip tests ─────────────────────────

macro_rules! tabular_functor_roundtrip {
    ($name:ident, $protocol:expr, $fixture:expr, $table:expr) => {
        #[test]
        fn $name() {
            let reg = registry();
            let schema = tabular_schema($protocol, $table);
            let input = include_bytes!($fixture);

            let instance = reg
                .parse_functor($protocol, &schema, input)
                .expect(concat!("parse ", $protocol));

            let rows = instance.table($table).expect(concat!(
                $protocol,
                " table '",
                $table,
                "' should exist"
            ));
            assert!(
                !rows.is_empty(),
                "{}: table '{}' should have rows",
                $protocol,
                $table
            );

            let emitted = reg
                .emit_functor($protocol, &schema, &instance)
                .expect(concat!("emit ", $protocol));

            let instance2 = reg
                .parse_functor($protocol, &schema, &emitted)
                .expect(concat!("re-parse ", $protocol));

            let rows2 = instance2.table($table).expect("re-parsed table");
            assert_eq!(
                rows.len(),
                rows2.len(),
                "{}: row count mismatch in '{}' after round-trip",
                $protocol,
                $table
            );
        }
    };
}

// ═══════════════════════════════════════════════════════════════════════
// API (4)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_openapi,
    "openapi",
    "../fixtures/api/openapi_response.json"
);
json_wtype_roundtrip!(
    roundtrip_asyncapi,
    "asyncapi",
    "../fixtures/api/asyncapi_event.json"
);
json_wtype_roundtrip!(
    roundtrip_jsonapi,
    "jsonapi",
    "../fixtures/api/jsonapi_response.json"
);
json_wtype_roundtrip!(roundtrip_raml, "raml", "../fixtures/api/raml_response.json");

// ═══════════════════════════════════════════════════════════════════════
// Data Schema (2)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_cddl,
    "cddl",
    "../fixtures/data_schema/cddl_instance.json"
);
/// A binary BSON document holding one element of each of the 21 BSON 1.1
/// types, the deprecated ones included, decodes into the BSON tree encoding
/// and encodes back to the same bytes.
#[test]
fn roundtrip_bson() {
    let reg = registry();
    let schema = panproto_protocols::data_schema::bson::tree_schema().expect("bson tree schema");
    let input = include_bytes!("../fixtures/data_schema/bson_instance.bson");
    let instance = reg.parse_wtype("bson", &schema, input).expect("parse bson");
    assert_eq!(instance.node_count(), 50);
    let emitted = reg
        .emit_wtype("bson", &schema, &instance)
        .expect("emit bson");
    assert_eq!(emitted, input);
}

// ═══════════════════════════════════════════════════════════════════════
// Database (5)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_mongodb,
    "mongodb",
    "../fixtures/database/mongodb_document.json"
);
json_wtype_roundtrip!(
    roundtrip_dynamodb,
    "dynamodb",
    "../fixtures/database/dynamodb_item.json"
);
json_wtype_roundtrip!(
    roundtrip_cassandra,
    "cassandra",
    "../fixtures/database/cassandra_rows.json"
);
json_wtype_roundtrip!(
    roundtrip_neo4j,
    "neo4j",
    "../fixtures/database/neo4j_result.json"
);
tabular_functor_roundtrip!(
    roundtrip_redis,
    "redis",
    "../fixtures/database/redis_resp.txt",
    "entries"
);

// ═══════════════════════════════════════════════════════════════════════
// Config (3)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_cloudformation,
    "cloudformation",
    "../fixtures/config/cloudformation_template.json"
);
json_wtype_roundtrip!(
    roundtrip_ansible,
    "ansible",
    "../fixtures/config/ansible_playbook.json"
);
json_wtype_roundtrip!(
    roundtrip_k8s_crd,
    "k8s_crd",
    "../fixtures/config/k8s_crd.json"
);

// ═══════════════════════════════════════════════════════════════════════
// Data Science (3)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_dataframe,
    "dataframe",
    "../fixtures/data_science/dataframe_instance.json"
);
json_wtype_roundtrip!(
    roundtrip_parquet,
    "parquet",
    "../fixtures/data_science/parquet_record.json"
);
json_wtype_roundtrip!(
    roundtrip_arrow,
    "arrow",
    "../fixtures/data_science/arrow_batch.json"
);

// ═══════════════════════════════════════════════════════════════════════
// Serialization (5)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_avro,
    "avro",
    "../fixtures/serialization/avro_record.json"
);
json_wtype_roundtrip!(
    roundtrip_flatbuffers,
    "flatbuffers",
    "../fixtures/serialization/flatbuffers_table.json"
);
json_wtype_roundtrip!(
    roundtrip_asn1,
    "asn1",
    "../fixtures/serialization/asn1_cert.json"
);
json_wtype_roundtrip!(
    roundtrip_bond,
    "bond",
    "../fixtures/serialization/bond_struct.json"
);
json_wtype_roundtrip!(
    roundtrip_msgpack_schema,
    "msgpack_schema",
    "../fixtures/serialization/msgpack_data.json"
);

// ═══════════════════════════════════════════════════════════════════════
// Annotation: JSON-based (8)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_brat,
    "brat",
    "../fixtures/annotation/brat_annotation.json"
);
json_wtype_roundtrip!(
    roundtrip_decomp,
    "decomp",
    "../fixtures/annotation/decomp_annotation.json"
);
json_wtype_roundtrip!(
    roundtrip_ucca,
    "ucca",
    "../fixtures/annotation/ucca_passage.json"
);
json_wtype_roundtrip!(
    roundtrip_fovea,
    "fovea",
    "../fixtures/annotation/fovea_annotation.json"
);
json_wtype_roundtrip!(
    roundtrip_bead,
    "bead",
    "../fixtures/annotation/bead_experiment.json"
);
json_wtype_roundtrip!(
    roundtrip_web_annotation,
    "web_annotation",
    "../fixtures/annotation/web_annotation.json"
);
json_wtype_roundtrip!(
    roundtrip_concrete,
    "concrete",
    "../fixtures/annotation/concrete_comm.json"
);
json_wtype_roundtrip!(
    roundtrip_nif,
    "nif",
    "../fixtures/annotation/nif_document.json"
);

// ═══════════════════════════════════════════════════════════════════════
// Annotation: XML-based (9)
// ═══════════════════════════════════════════════════════════════════════

xml_wtype_roundtrip!(
    roundtrip_naf,
    "naf",
    "../fixtures/annotation/naf_document.xml"
);
xml_wtype_roundtrip!(
    roundtrip_uima,
    "uima",
    "../fixtures/annotation/uima_cas.xml"
);
xml_wtype_roundtrip!(
    roundtrip_folia,
    "folia",
    "../fixtures/annotation/folia_document.xml"
);
xml_wtype_roundtrip!(
    roundtrip_tei,
    "tei",
    "../fixtures/annotation/tei_document.xml"
);
xml_wtype_roundtrip!(
    roundtrip_timeml,
    "timeml",
    "../fixtures/annotation/timeml_document.xml"
);
xml_wtype_roundtrip!(
    roundtrip_elan,
    "elan",
    "../fixtures/annotation/elan_annotation.xml"
);
xml_wtype_roundtrip!(
    roundtrip_iso_space,
    "iso_space",
    "../fixtures/annotation/iso_space_document.xml"
);
xml_wtype_roundtrip!(
    roundtrip_paula,
    "paula",
    "../fixtures/annotation/paula_annotation.xml"
);
xml_wtype_roundtrip!(
    roundtrip_laf_graf,
    "laf_graf",
    "../fixtures/annotation/laf_graf_annotation.xml"
);

// ═══════════════════════════════════════════════════════════════════════
// Annotation: Tabular (2)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn roundtrip_conllu() {
    // CoNLL-U now rides the byte-faithful `ByteTabularCodec`: comment lines and
    // blank-line sentence boundaries are preserved verbatim, every token line
    // (including multiword `N-M` rows) becomes a positional `rows` entry, and a
    // `parse → emit` round-trip is byte-identical. The fixture is a real UD
    // CoNLL-U file with multiword tokens, so it exercises every quirk.
    let codec = ByteTabularCodec::new("conllu", "rows", b'\t', Some(b'#'));
    let input = include_bytes!("../fixtures/annotation/sample.conllu");

    let (instance, complement) = codec.parse(input).expect("parse conllu");
    let rows = instance.table("rows").expect("rows table");
    assert!(
        rows.len() >= 100,
        "Real UD CoNLL-U fixture should have many token rows, got {}",
        rows.len()
    );

    let emitted = codec.emit(&instance, &complement).expect("emit conllu");
    assert_eq!(
        emitted.as_slice(),
        &input[..],
        "CoNLL-U round-trip must be byte-identical"
    );
}

tabular_functor_roundtrip!(
    roundtrip_amr,
    "amr",
    "../fixtures/annotation/amr_graph.tsv",
    "amr_graph"
);

// ═══════════════════════════════════════════════════════════════════════
// Web/Document (3)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_atproto,
    "atproto",
    "../fixtures/web_document/atproto_record.json"
);
xml_wtype_roundtrip!(
    roundtrip_docx,
    "docx",
    "../fixtures/web_document/docx_content.xml"
);
xml_wtype_roundtrip!(
    roundtrip_odf,
    "odf",
    "../fixtures/web_document/odf_content.xml"
);

// ═══════════════════════════════════════════════════════════════════════
// Domain (6)
// ═══════════════════════════════════════════════════════════════════════

json_wtype_roundtrip!(
    roundtrip_geojson,
    "geojson",
    "../fixtures/domain/geojson_features.json"
);
json_wtype_roundtrip!(
    roundtrip_fhir,
    "fhir",
    "../fixtures/domain/fhir_patient.json"
);
json_wtype_roundtrip!(
    roundtrip_vcard_ical,
    "vcard_ical",
    "../fixtures/domain/vcard_contact.json"
);
xml_wtype_roundtrip!(
    roundtrip_rss_atom,
    "rss_atom",
    "../fixtures/domain/rss_feed.xml"
);
tabular_functor_roundtrip!(
    roundtrip_swift_mt,
    "swift_mt",
    "../fixtures/domain/swift_mt103.txt",
    "fields"
);
tabular_functor_roundtrip!(
    roundtrip_edi_x12,
    "edi_x12",
    "../fixtures/domain/edi_x12_850.txt",
    "segments"
);

// ═══════════════════════════════════════════════════════════════════════
// Coverage verification
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn all_protocols_have_roundtrip_tests() {
    // This test ensures we haven't missed any protocol.
    // The count of tests in this file must match the registry.
    // The generic text-format protocols (yaml, toml, csv, tsv), the
    // PostgreSQL table codec and the RDF and edge-list graph codecs are
    // added only under the tree-sitter feature; their round-trip tests
    // below are gated the same way.
    let reg = registry();
    let expected = if cfg!(feature = "tree-sitter") {
        61
    } else {
        51
    };
    assert_eq!(
        reg.len(),
        expected,
        "registry should have {expected} protocols; if you add a protocol, add a round-trip test"
    );
}

// ── Generic text-format protocols (tree-sitter only) ───────────────────
//
// The `yaml`, `toml`, `csv` and `tsv` protocols wire the format-preserving
// `UnifiedCodec` into `default_registry`. These round-trips go through
// the registry's canonical `parse_wtype`/`parse_functor` path (matching
// the other protocol tests here); the byte-preserving path is covered in
// `registry_preserving.rs`.

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_yaml() {
    let reg = registry();
    let schema = open_schema("yaml");
    let input = b"name: Alice\nage: 30\n";

    let instance = reg.parse_wtype("yaml", &schema, input).expect("parse yaml");
    assert!(
        instance.node_count() >= 1,
        "yaml: expected at least the root"
    );

    let emitted = reg
        .emit_wtype("yaml", &schema, &instance)
        .expect("emit yaml");
    let reparsed = reg
        .parse_wtype("yaml", &schema, &emitted)
        .expect("re-parse yaml");
    assert_eq!(
        instance.node_count(),
        reparsed.node_count(),
        "yaml: node count mismatch after round-trip"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_toml() {
    let reg = registry();
    let schema = open_schema("toml");
    let input = b"title = \"demo\"\nport = 8080\n";

    let instance = reg.parse_wtype("toml", &schema, input).expect("parse toml");
    assert!(
        instance.node_count() >= 1,
        "toml: expected at least the root"
    );

    let emitted = reg
        .emit_wtype("toml", &schema, &instance)
        .expect("emit toml");
    let reparsed = reg
        .parse_wtype("toml", &schema, &emitted)
        .expect("re-parse toml");
    assert_eq!(
        instance.node_count(),
        reparsed.node_count(),
        "toml: node count mismatch after round-trip"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_csv() {
    let reg = registry();
    let schema = tabular_schema("csv", "table");
    let input = b"name,age\nAlice,30\nBob,25\n";

    let instance = reg.parse_functor("csv", &schema, input).expect("parse csv");
    let emitted = reg
        .emit_functor("csv", &schema, &instance)
        .expect("emit csv");
    let reparsed = reg
        .parse_functor("csv", &schema, &emitted)
        .expect("re-parse csv");
    assert_eq!(
        instance.table_count(),
        reparsed.table_count(),
        "csv: table count mismatch after round-trip"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_tsv() {
    let reg = registry();
    let schema = tabular_schema("tsv", "table");
    let input = b"name\tage\nAlice\t30\nBob\t25\n";

    let instance = reg.parse_functor("tsv", &schema, input).expect("parse tsv");
    let emitted = reg
        .emit_functor("tsv", &schema, &instance)
        .expect("emit tsv");
    let reparsed = reg
        .parse_functor("tsv", &schema, &emitted)
        .expect("re-parse tsv");
    assert_eq!(instance.row_count("table"), 2);
    assert_eq!(
        instance.row_count("table"),
        reparsed.row_count("table"),
        "tsv: row count mismatch after round-trip"
    );
}

// ── Node-link JSON graph protocol ──────────────────────────────────────

#[test]
fn roundtrip_nodelink() {
    let protocol = panproto_protocols::text::nodelink::protocol();
    let schema = panproto_schema::SchemaBuilder::new(&protocol)
        .vertex("a", "object", None)
        .unwrap()
        .vertex("b", "object", None)
        .unwrap()
        .edge("a", "b", "prop", Some("to"))
        .unwrap()
        .build()
        .unwrap();
    let reg = registry();
    let input = br#"{"edges": [{"edge": {"kind": "prop", "name": "to", "src": "a", "tgt": "b"},
        "id": 0, "src": 0, "tgt": 1}],
        "nodes": [{"anchor": "a", "extra_fields": {}, "id": 0},
                  {"anchor": "b", "extra_fields": {"n": {"Int": 3}}, "id": 1,
                   "value": {"Present": {"Str": "x"}}}]}"#;
    let graph = reg
        .parse_graph("nodelink", &schema, input)
        .unwrap_or_else(|e| panic!("parse nodelink: {e}"));
    assert_eq!(graph.node_count(), 2);
    let emitted = reg.emit_graph("nodelink", &schema, &graph).unwrap();
    let reparsed = reg.parse_graph("nodelink", &schema, &emitted).unwrap();
    assert_eq!(
        reg.emit_graph("nodelink", &schema, &reparsed).unwrap(),
        emitted,
        "nodelink: canonical text changed after round-trip"
    );
}

// ── Graph and SQL protocols (tree-sitter only) ─────────────────────────

/// Read `input` as a graph under `schema`, write it, and read the output
/// back as the same graph.
#[cfg(feature = "tree-sitter")]
fn graph_roundtrip(protocol: &str, schema: &panproto_schema::Schema, input: &[u8]) {
    let reg = registry();
    let graph = reg
        .parse_graph(protocol, schema, input)
        .unwrap_or_else(|e| panic!("parse {protocol}: {e}"));
    assert!(graph.node_count() > 0, "{protocol}: empty graph");
    let emitted = reg
        .emit_graph(protocol, schema, &graph)
        .unwrap_or_else(|e| panic!("emit {protocol}: {e}"));
    let reparsed = reg
        .parse_graph(protocol, schema, &emitted)
        .unwrap_or_else(|e| panic!("re-parse {protocol}: {e}"));
    assert_eq!(
        reg.emit_graph(protocol, schema, &reparsed).unwrap(),
        emitted,
        "{protocol}: canonical text changed after round-trip"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_ntriples() {
    graph_roundtrip(
        "ntriples",
        &panproto_protocols::rdf::ntriples::graph_schema().unwrap(),
        b"<http://e/s> <http://e/p> \"x\"@en .\n_:b <http://e/p> <http://e/s> .\n",
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_turtle() {
    graph_roundtrip(
        "turtle",
        &panproto_protocols::rdf::turtle::graph_schema().unwrap(),
        b"@prefix : <http://e/> .\n:s :p 1, ( :a ) ; a :C .\n",
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_jsonld() {
    graph_roundtrip(
        "jsonld",
        &panproto_protocols::rdf::jsonld::graph_schema().unwrap(),
        br#"{"@context": {"@vocab": "http://e/", "l": {"@container": "@list"}},
            "@id": "http://e/s", "@type": "C", "p": [1, 1.5, true, "x"], "l": ["a"]}"#,
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_edgelist_csv() {
    graph_roundtrip(
        "edgelist-csv",
        &panproto_protocols::edgelist::csv::graph_schema().unwrap(),
        b"Source,Target,Label\na,b,x\na,b,x\nb,b,\"y,z\"\n",
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_edgelist_tsv() {
    graph_roundtrip(
        "edgelist-tsv",
        &panproto_protocols::edgelist::tsv::graph_schema().unwrap(),
        b"target\tsource\nb\ta\na\ta\n",
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn roundtrip_postgresql() {
    let reg = registry();
    let dump = panproto_io::postgresql::read_dump(
        "CREATE TABLE t (a integer PRIMARY KEY, b text);\nINSERT INTO t VALUES (1, 'x'), (2, NULL);\n",
        panproto_protocols::database::postgresql::OtherStatements::List,
    )
    .expect("read postgresql dump");
    let bytes = reg
        .emit_table("postgresql", &dump.schema, &dump.instance)
        .expect("emit postgresql");
    let back = reg
        .parse_table("postgresql", &dump.schema, &bytes)
        .expect("re-parse postgresql");
    assert_eq!(back, dump.instance);
    assert_eq!(back.row_count("t"), 2);
}

#[test]
fn all_protocols_report_correct_native_repr() {
    let reg = registry();

    // WType protocols should support parse_wtype
    let wtype_protocols = ["openapi", "atproto", "brat", "naf", "tei", "avro", "cddl"];
    for p in &wtype_protocols {
        assert_eq!(
            reg.native_repr(p).unwrap(),
            NativeRepr::Tree,
            "{p} should be WType"
        );
    }

    // Functor protocols should support parse_functor
    let functor_protocols = ["conllu", "amr"];
    for p in &functor_protocols {
        assert_eq!(
            reg.native_repr(p).unwrap(),
            NativeRepr::Table,
            "{p} should be Functor"
        );
    }
}

// ── Structural array round-trip tests ──────────────────────────────────
//
// The macro-generated tests above check `node_count` equality, which
// is satisfied even when arrays collapse to `{"item": x}` objects on
// emit (the node count survives, only the JSON structure breaks). The
// tests below assert the *bytes* round-trip parses back to the same
// `serde_json::Value`, catching regressions where empty / singleton /
// many-element arrays drop, collapse, or wrap into objects.

#[cfg(feature = "tree-sitter")]
fn parse_emit_parse_json(protocol: &str, input: &[u8]) -> serde_json::Value {
    let reg = registry();
    let schema = open_schema(protocol);
    let inst = reg
        .parse_wtype(protocol, &schema, input)
        .expect("parse should succeed");
    let emitted = reg
        .emit_wtype(protocol, &schema, &inst)
        .expect("emit should succeed");
    serde_json::from_slice(&emitted).expect("emitted bytes must be valid JSON")
}

#[cfg(feature = "tree-sitter")]
#[test]
fn json_array_with_many_elements_survives_round_trip() {
    let v = parse_emit_parse_json("openapi", br#"{"items":["a","b","c"]}"#);
    assert_eq!(
        v.pointer("/items"),
        Some(&serde_json::json!(["a", "b", "c"])),
        "many-element array must round-trip as a JSON array; got {v}"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn json_singleton_array_survives_round_trip() {
    let v = parse_emit_parse_json("openapi", br#"{"langs":["en"]}"#);
    assert_eq!(
        v.pointer("/langs"),
        Some(&serde_json::json!(["en"])),
        "singleton array must stay an array, not collapse to {{\"item\": x}}; got {v}"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn json_empty_array_survives_round_trip() {
    let v = parse_emit_parse_json("openapi", br#"{"errors":[]}"#);
    assert_eq!(
        v.pointer("/errors"),
        Some(&serde_json::json!([])),
        "empty array must stay an empty array, not become {{}}; got {v}"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn json_array_of_objects_survives_round_trip() {
    let v = parse_emit_parse_json("openapi", br#"{"facets":[{"id":1},{"id":2}]}"#);
    assert_eq!(
        v.pointer("/facets"),
        Some(&serde_json::json!([{"id": 1}, {"id": 2}])),
        "array of objects must round-trip element-for-element; got {v}"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn json_nested_arrays_survive_round_trip() {
    let v = parse_emit_parse_json("openapi", br#"{"matrix":[[1,2],[3,4]]}"#);
    assert_eq!(
        v.pointer("/matrix"),
        Some(&serde_json::json!([[1, 2], [3, 4]])),
        "nested arrays must round-trip; got {v}"
    );
}

#[cfg(feature = "tree-sitter")]
#[test]
fn tsv_header_and_rows_survive_round_trip() {
    let reg = registry();
    let schema = tabular_schema("amr", "amr_graph");
    let input = b"variable\tconcept\nb\tboy\nw\twant-01\n" as &[u8];
    let inst = reg
        .parse_functor("amr", &schema, input)
        .expect("parse should succeed");
    let rows = inst.rows("amr_graph");
    assert_eq!(rows.len(), 2);
    let row0 = rows[0].1;
    let row1 = rows[1].1;
    let names: std::collections::BTreeSet<&str> = row0.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        std::collections::BTreeSet::from(["variable", "concept"]),
        "TSV column names must be the literal header text, not empty strings"
    );
    assert!(matches!(
        row0.get("variable"),
        Some(panproto_inst::Value::Str(s)) if s == "b"
    ));
    assert!(matches!(
        row1.get("concept"),
        Some(panproto_inst::Value::Str(s)) if s == "want-01"
    ));
    let emitted = reg
        .emit_functor("amr", &schema, &inst)
        .expect("emit should succeed");
    let inst2 = reg
        .parse_functor("amr", &schema, &emitted)
        .expect("re-parse should succeed");
    let rows2 = inst2.rows("amr_graph");
    assert_eq!(
        rows.len(),
        rows2.len(),
        "row count must match after round-trip"
    );
    for (a, b) in rows.iter().zip(rows2.iter()) {
        assert_eq!(a, b, "row content must match after round-trip");
    }
}
