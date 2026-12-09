#![allow(clippy::redundant_closure_for_method_calls, clippy::type_complexity)]

//! Structural-equality round-trip tests across every protocol fixture.
//!
//! The macro-generated `roundtrip.rs` tests check `node_count` parity
//! after a parse → emit → re-parse cycle. That misses bugs where the
//! number of nodes survives but the *shape* corrupts (singleton
//! arrays collapsing to `{"item": x}` objects, empty arrays becoming
//! `{}`, TSV columns folding under an empty-string key, etc.).
//!
//! Each test below runs a single fixture through the registry and
//! asserts that the emitted bytes parse back to a `serde_json::Value`
//! / TSV row table that is *structurally equal* to the original
//! input, modulo:
//!
//! - JSON object key order (objects are unordered by spec).
//! - Whitespace inside JSON.
//! - Numeric literal normalisation (`1.0` and `1` compare equal).
//!
//! When a fixture fails, the assertion message points at the first
//! diverging path so the underlying parse-or-emit bug is easy to
//! locate.
//!
//! XML structural round-trip is covered separately in the existing
//! `roundtrip.rs` macro suite; quick-xml's `Reader` event stream is
//! the right comparison primitive there but is not yet exposed by
//! the registry helpers.

#![cfg(feature = "tree-sitter")]
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use panproto_io::ProtocolRegistry;
use panproto_io::traits::NativeRepr;
use panproto_schema::{Protocol, Schema, SchemaBuilder};

fn open_schema(name: &str) -> Schema {
    let proto = Protocol {
        name: name.into(),
        schema_theory: format!("Th{name}Schema"),
        instance_theory: format!("Th{name}Instance"),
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

fn registry() -> ProtocolRegistry {
    panproto_io::default_registry()
}

/// Recursively normalise a `serde_json::Value` for order-independent
/// comparison: object keys are sorted and integer-valued numbers
/// collapse to a single integer representation.
fn normalise(v: &serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = serde_json::Map::new();
            for k in keys {
                out.insert(k.clone(), normalise(&map[k]));
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(normalise).collect())
        }
        serde_json::Value::Number(n) => n.as_f64().map_or_else(
            || serde_json::Value::Number(n.clone()),
            |f| {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e15 {
                    #[allow(clippy::cast_possible_truncation)]
                    let as_i = f as i64;
                    serde_json::json!(as_i)
                } else {
                    serde_json::json!(f)
                }
            },
        ),
        other => other.clone(),
    }
}

fn assert_json_round_trip(protocol: &str, input: &[u8]) {
    let reg = registry();
    let schema = open_schema(protocol);
    let inst = reg
        .parse_wtype(protocol, &schema, input)
        .unwrap_or_else(|e| panic!("{protocol}: parse failed: {e}"));
    let emitted = reg
        .emit_wtype(protocol, &schema, &inst)
        .unwrap_or_else(|e| panic!("{protocol}: emit failed: {e}"));
    let original: serde_json::Value = serde_json::from_slice(input)
        .unwrap_or_else(|e| panic!("{protocol}: fixture is not valid JSON: {e}"));
    let recovered: serde_json::Value = serde_json::from_slice(&emitted).unwrap_or_else(|e| {
        let preview = std::str::from_utf8(&emitted).unwrap_or("<non-utf8>");
        let preview = if preview.len() > 600 {
            format!("{}...", &preview[..600])
        } else {
            preview.to_owned()
        };
        panic!("{protocol}: emitted bytes do not parse as JSON: {e}\nemitted:\n{preview}")
    });
    let n_orig = normalise(&original);
    let n_recovered = normalise(&recovered);
    if n_orig != n_recovered {
        let orig_pp = serde_json::to_string_pretty(&n_orig).unwrap();
        let rec_pp = serde_json::to_string_pretty(&n_recovered).unwrap();
        panic!(
            "{protocol}: structural divergence after round-trip\n\
             ── original ──\n{orig_pp}\n── recovered ──\n{rec_pp}",
        );
    }
}

macro_rules! json_structural {
    ($name:ident, $protocol:expr, $fixture:expr) => {
        #[test]
        fn $name() {
            let input: &[u8] = include_bytes!($fixture);
            assert_json_round_trip($protocol, input);
        }
    };
}

// API
json_structural!(
    struct_openapi,
    "openapi",
    "../fixtures/api/openapi_response.json"
);
json_structural!(
    struct_asyncapi,
    "asyncapi",
    "../fixtures/api/asyncapi_event.json"
);
json_structural!(
    struct_jsonapi,
    "jsonapi",
    "../fixtures/api/jsonapi_response.json"
);
json_structural!(struct_raml, "raml", "../fixtures/api/raml_response.json");

// Data Schema
json_structural!(
    struct_cddl,
    "cddl",
    "../fixtures/data_schema/cddl_instance.json"
);

// Database
json_structural!(
    struct_mongodb,
    "mongodb",
    "../fixtures/database/mongodb_document.json"
);
json_structural!(
    struct_dynamodb,
    "dynamodb",
    "../fixtures/database/dynamodb_item.json"
);
json_structural!(
    struct_cassandra,
    "cassandra",
    "../fixtures/database/cassandra_rows.json"
);
json_structural!(
    struct_neo4j,
    "neo4j",
    "../fixtures/database/neo4j_result.json"
);

// Config
json_structural!(
    struct_cloudformation,
    "cloudformation",
    "../fixtures/config/cloudformation_template.json"
);
json_structural!(
    struct_ansible,
    "ansible",
    "../fixtures/config/ansible_playbook.json"
);
json_structural!(struct_k8s, "k8s_crd", "../fixtures/config/k8s_crd.json");

// Data Science
json_structural!(
    struct_dataframe,
    "dataframe",
    "../fixtures/data_science/dataframe_instance.json"
);
json_structural!(
    struct_parquet,
    "parquet",
    "../fixtures/data_science/parquet_record.json"
);
json_structural!(
    struct_arrow,
    "arrow",
    "../fixtures/data_science/arrow_batch.json"
);

// Domain
json_structural!(
    struct_geojson,
    "geojson",
    "../fixtures/domain/geojson_features.json"
);
json_structural!(struct_fhir, "fhir", "../fixtures/domain/fhir_patient.json");
json_structural!(
    struct_vcard,
    "vcard_ical",
    "../fixtures/domain/vcard_contact.json"
);

// Serialization
json_structural!(
    struct_avro,
    "avro",
    "../fixtures/serialization/avro_record.json"
);
json_structural!(
    struct_flatbuffers,
    "flatbuffers",
    "../fixtures/serialization/flatbuffers_table.json"
);
json_structural!(
    struct_asn1,
    "asn1",
    "../fixtures/serialization/asn1_cert.json"
);
json_structural!(
    struct_bond,
    "bond",
    "../fixtures/serialization/bond_struct.json"
);
json_structural!(
    struct_msgpack,
    "msgpack_schema",
    "../fixtures/serialization/msgpack_data.json"
);

// Web Document
json_structural!(
    struct_atproto,
    "atproto",
    "../fixtures/web_document/atproto_record.json"
);

// Annotation (JSON-flavoured)
json_structural!(
    struct_brat,
    "brat",
    "../fixtures/annotation/brat_annotation.json"
);
json_structural!(
    struct_decomp,
    "decomp",
    "../fixtures/annotation/decomp_annotation.json"
);
json_structural!(
    struct_ucca,
    "ucca",
    "../fixtures/annotation/ucca_passage.json"
);
json_structural!(
    struct_fovea,
    "fovea",
    "../fixtures/annotation/fovea_annotation.json"
);
json_structural!(
    struct_bead,
    "bead",
    "../fixtures/annotation/bead_experiment.json"
);
json_structural!(
    struct_web_annotation,
    "web_annotation",
    "../fixtures/annotation/web_annotation.json"
);
json_structural!(
    struct_concrete,
    "concrete",
    "../fixtures/annotation/concrete_comm.json"
);
json_structural!(
    struct_nif,
    "nif",
    "../fixtures/annotation/nif_document.json"
);

// ── Tabular structural round-trip ──────────────────────────────────────

fn assert_tabular_round_trip(protocol: &str, input: &[u8], table: &str) {
    let reg = registry();
    if reg.native_repr(protocol).expect("known protocol") != NativeRepr::Table {
        return;
    }
    let proto = Protocol {
        name: protocol.into(),
        schema_theory: format!("Th{protocol}Schema"),
        instance_theory: format!("Th{protocol}Instance"),
        edge_rules: vec![],
        obj_kinds: vec![],
        constraint_sorts: vec![],
        ..Default::default()
    };
    // The schema declares the table the rows are read into: a codec whose
    // configured table is not a vertex of the schema refuses to anchor rows
    // outside it.
    let schema = SchemaBuilder::new(&proto)
        .vertex(table, "table", None)
        .expect("table vertex")
        .build()
        .expect("build schema");
    let inst = reg
        .parse_functor(protocol, &schema, input)
        .unwrap_or_else(|e| panic!("{protocol}: parse_functor failed: {e}"));
    let emitted = reg
        .emit_functor(protocol, &schema, &inst)
        .unwrap_or_else(|e| panic!("{protocol}: emit_functor failed: {e}"));
    let inst2 = reg
        .parse_functor(protocol, &schema, &emitted)
        .unwrap_or_else(|e| panic!("{protocol}: re-parse_functor failed: {e}"));
    assert!(inst.has_table(table), "table missing in original");
    assert!(inst2.has_table(table), "table missing after round-trip");
    let rows1 = inst.rows(table);
    let rows2 = inst2.rows(table);
    assert_eq!(rows1.len(), rows2.len(), "{protocol}: row count diverged");
    for (i, (a, b)) in rows1.iter().zip(rows2.iter()).enumerate() {
        assert_eq!(a, b, "{protocol}: row {i} content diverged");
    }
}

#[test]
fn struct_amr_tsv() {
    assert_tabular_round_trip(
        "amr",
        include_bytes!("../fixtures/annotation/amr_graph.tsv"),
        "amr_graph",
    );
}

// ── XML structural round-trip ──────────────────────────────────────────
//
// XML round-trip cannot use byte equality because attribute order is
// not significant per spec, and quick-xml does not emit empty-element
// `<foo/>` shorthand by default. Instead we canonicalise both sides:
// each element becomes `(tag, sorted_attrs, children)` recursively,
// whitespace-only text nodes are dropped, and resulting trees compare
// for equality.

#[derive(Debug, PartialEq, Eq)]
enum XmlNode {
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
        children: Vec<Self>,
    },
    Text(String),
}

fn collect_attrs(e: &quick_xml::events::BytesStart<'_>) -> Vec<(String, String)> {
    e.attributes()
        .filter_map(Result::ok)
        .map(|a| {
            let k = std::str::from_utf8(a.key.as_ref()).unwrap().to_owned();
            // Decode entity escapes inside attribute values so
            // `&apos;` and `'` compare equal across the round-trip.
            let raw = std::str::from_utf8(&a.value).unwrap_or_default();
            let decoded = quick_xml::escape::unescape(raw)
                .map_or_else(|_| raw.to_owned(), |c| c.into_owned());
            (k, decoded)
        })
        .collect()
}

/// Push accumulated character data onto the innermost open element, if
/// it is more than layout whitespace, and clear the buffer.
fn flush_canonical_text(
    text: &mut String,
    stack: &mut [(String, Vec<(String, String)>, Vec<XmlNode>)],
) {
    let s = text.trim().to_owned();
    if !s.is_empty() {
        stack.last_mut().unwrap().2.push(XmlNode::Text(s));
    }
    text.clear();
}

fn parse_xml_canonical(input: &[u8]) -> XmlNode {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_reader(input);
    // Not `trim_text(true)`: a reference is its own event, so trimming
    // each event separately would eat the spaces around it and make
    // `a &apos; b` compare equal to `a&apos;b`. Text is accumulated and
    // trimmed once, when the element it belongs to closes.
    reader.config_mut().trim_text(false);
    let mut stack: Vec<(String, Vec<(String, String)>, Vec<XmlNode>)> =
        vec![("__doc__".into(), Vec::new(), Vec::new())];
    let mut buf = Vec::new();
    let mut text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                flush_canonical_text(&mut text, &mut stack);
                let tag = std::str::from_utf8(e.name().as_ref()).unwrap().to_owned();
                let mut attrs = collect_attrs(&e);
                attrs.sort();
                stack.push((tag, attrs, Vec::new()));
            }
            Ok(Event::Empty(e)) => {
                flush_canonical_text(&mut text, &mut stack);
                let tag = std::str::from_utf8(e.name().as_ref()).unwrap().to_owned();
                let mut attrs = collect_attrs(&e);
                attrs.sort();
                let node = XmlNode::Element {
                    tag,
                    attrs,
                    children: Vec::new(),
                };
                stack.last_mut().unwrap().2.push(node);
            }
            Ok(Event::End(_)) => {
                flush_canonical_text(&mut text, &mut stack);
                let (tag, attrs, children) = stack.pop().unwrap();
                let node = XmlNode::Element {
                    tag,
                    attrs,
                    children,
                };
                stack.last_mut().unwrap().2.push(node);
            }
            Ok(Event::Text(t)) => {
                text.push_str(&t.decode().expect("XML text decode"));
            }
            Ok(Event::GeneralRef(r)) => {
                // Resolving here is what makes `&apos;` and `'` compare
                // equal, which is the point of this canonicalization:
                // quick-xml's writer emits `&apos;` for a literal
                // apostrophe, so the two spellings must not read as
                // different documents.
                if let Some(ch) = r.resolve_char_ref().expect("character reference") {
                    text.push(ch);
                } else {
                    let name = r.decode().expect("entity name decode");
                    text.push_str(
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .expect("a predefined entity"),
                    );
                }
            }
            Ok(_) => {} // ignore CDATA, comments, declarations, etc.
            Err(e) => panic!("XML parse error: {e}"),
        }
        buf.clear();
    }
    flush_canonical_text(&mut text, &mut stack);
    let (_, _, mut roots) = stack.pop().unwrap();
    if roots.len() == 1 {
        roots.pop().unwrap()
    } else {
        XmlNode::Element {
            tag: "__doc__".into(),
            attrs: Vec::new(),
            children: roots,
        }
    }
}

fn assert_xml_round_trip(protocol: &str, input: &[u8]) {
    let reg = registry();
    let schema = open_schema(protocol);
    let inst = reg
        .parse_wtype(protocol, &schema, input)
        .unwrap_or_else(|e| panic!("{protocol}: parse failed: {e}"));
    let emitted = reg
        .emit_wtype(protocol, &schema, &inst)
        .unwrap_or_else(|e| panic!("{protocol}: emit failed: {e}"));
    let orig = parse_xml_canonical(input);
    let recv = parse_xml_canonical(&emitted);
    if orig != recv {
        let preview = std::str::from_utf8(&emitted).unwrap_or("<non-utf8>");
        let preview = if preview.len() > 1200 {
            format!("{}...", &preview[..1200])
        } else {
            preview.to_owned()
        };
        panic!(
            "{protocol}: XML structural divergence after round-trip\n\
             ── original (canonical) ──\n{orig:#?}\n\
             ── recovered (canonical) ──\n{recv:#?}\n\
             ── emitted bytes ──\n{preview}"
        );
    }
}

macro_rules! xml_structural {
    ($name:ident, $protocol:expr, $fixture:expr) => {
        #[test]
        fn $name() {
            let input: &[u8] = include_bytes!($fixture);
            assert_xml_round_trip($protocol, input);
        }
    };
}

// XML annotation
xml_structural!(struct_naf, "naf", "../fixtures/annotation/naf_document.xml");
xml_structural!(struct_uima, "uima", "../fixtures/annotation/uima_cas.xml");
xml_structural!(
    struct_folia,
    "folia",
    "../fixtures/annotation/folia_document.xml"
);
xml_structural!(struct_tei, "tei", "../fixtures/annotation/tei_document.xml");
xml_structural!(
    struct_timeml,
    "timeml",
    "../fixtures/annotation/timeml_document.xml"
);
xml_structural!(
    struct_elan,
    "elan",
    "../fixtures/annotation/elan_annotation.xml"
);
xml_structural!(
    struct_iso_space,
    "iso_space",
    "../fixtures/annotation/iso_space_document.xml"
);
xml_structural!(
    struct_paula,
    "paula",
    "../fixtures/annotation/paula_annotation.xml"
);
xml_structural!(
    struct_laf_graf,
    "laf_graf",
    "../fixtures/annotation/laf_graf_annotation.xml"
);

// XML domain / web document
xml_structural!(
    struct_rss_atom,
    "rss_atom",
    "../fixtures/domain/rss_feed.xml"
);
xml_structural!(
    struct_docx,
    "docx",
    "../fixtures/web_document/docx_content.xml"
);
xml_structural!(
    struct_odf,
    "odf",
    "../fixtures/web_document/odf_content.xml"
);

// ── Preserving (CST-complement) round-trip ─────────────────────────────
//
// Format-preserving emission with the CST complement should produce
// byte-identical output for an unmodified instance. The complement
// holds the original whitespace / comments / interstitials, so the
// parser → emitter round-trip is the identity functor when nothing
// in the instance changed between calls.

fn assert_preserving_byte_equal(protocol: &str, input: &[u8]) {
    let reg = registry();
    let schema = open_schema(protocol);
    let (inst, comp) = reg
        .parse_wtype_preserving(protocol, &schema, input)
        .unwrap_or_else(|e| panic!("{protocol}: parse_wtype_preserving failed: {e}"));
    let emitted = reg
        .emit_wtype_preserving(protocol, &schema, &inst, comp.as_ref())
        .unwrap_or_else(|e| panic!("{protocol}: emit_wtype_preserving failed: {e}"));
    if emitted != input {
        let preview_orig = std::str::from_utf8(input).unwrap_or("<non-utf8>");
        let preview_emit = std::str::from_utf8(&emitted).unwrap_or("<non-utf8>");
        let mut first_diff = 0;
        for (i, (a, b)) in input.iter().zip(emitted.iter()).enumerate() {
            if a != b {
                first_diff = i;
                break;
            }
        }
        let lo = first_diff.saturating_sub(40);
        let hi_o = (first_diff + 40).min(input.len());
        let hi_e = (first_diff + 40).min(emitted.len());
        panic!(
            "{protocol}: preserving emit not byte-identical
\
             input len {}, emitted len {}, first diff at byte {}
\
             input ctx: {:?}
\
             emitted ctx: {:?}",
            preview_orig.len(),
            preview_emit.len(),
            first_diff,
            std::str::from_utf8(&input[lo..hi_o]).unwrap_or("<non-utf8>"),
            std::str::from_utf8(&emitted[lo..hi_e]).unwrap_or("<non-utf8>"),
        );
    }
}

macro_rules! preserving_byte_equal {
    ($name:ident, $protocol:expr, $fixture:expr) => {
        #[test]
        fn $name() {
            let input: &[u8] = include_bytes!($fixture);
            assert_preserving_byte_equal($protocol, input);
        }
    };
}

preserving_byte_equal!(
    pres_openapi,
    "openapi",
    "../fixtures/api/openapi_response.json"
);
preserving_byte_equal!(
    pres_asyncapi,
    "asyncapi",
    "../fixtures/api/asyncapi_event.json"
);
preserving_byte_equal!(
    pres_jsonapi,
    "jsonapi",
    "../fixtures/api/jsonapi_response.json"
);
preserving_byte_equal!(pres_raml, "raml", "../fixtures/api/raml_response.json");
preserving_byte_equal!(
    pres_cddl,
    "cddl",
    "../fixtures/data_schema/cddl_instance.json"
);
preserving_byte_equal!(
    pres_mongodb,
    "mongodb",
    "../fixtures/database/mongodb_document.json"
);
preserving_byte_equal!(
    pres_dynamodb,
    "dynamodb",
    "../fixtures/database/dynamodb_item.json"
);
preserving_byte_equal!(
    pres_cassandra,
    "cassandra",
    "../fixtures/database/cassandra_rows.json"
);
preserving_byte_equal!(
    pres_neo4j,
    "neo4j",
    "../fixtures/database/neo4j_result.json"
);
preserving_byte_equal!(
    pres_cloudformation,
    "cloudformation",
    "../fixtures/config/cloudformation_template.json"
);
preserving_byte_equal!(
    pres_cloudformation_yaml,
    "cloudformation",
    "../fixtures/config/cloudformation_compact.yaml"
);

/// A `CloudFormation` template is JSON or YAML, and the protocol's codec
/// reads a YAML template through the shared YAML route as the template its
/// JSON form states.
#[test]
fn cloudformation_reads_a_yaml_template_as_its_json_form() {
    let schema = open_schema("cloudformation");
    let instance = registry()
        .parse_wtype(
            "cloudformation",
            &schema,
            include_bytes!("../fixtures/config/cloudformation_compact.yaml"),
        )
        .unwrap_or_else(|e| panic!("the YAML template: {e}"));
    let yaml_route = panproto_io::unified_codec::UnifiedCodec::yaml("cloudformation")
        .unwrap_or_else(|e| panic!("the YAML route: {e}"));
    let written = panproto_io::traits::InstanceEmitter::emit_wtype(&yaml_route, &schema, &instance)
        .unwrap_or_else(|e| panic!("the YAML reading does not write: {e}"));
    let read: serde_json::Value = serde_json::from_slice(&written)
        .unwrap_or_else(|e| panic!("the written template is not JSON: {e}"));
    let json_form: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../fixtures/config/cloudformation_compact.json"
    ))
    .unwrap_or_else(|e| panic!("the JSON template: {e}"));
    assert_eq!(normalise(&read), normalise(&json_form));
}

/// The YAML codecs of the configuration protocols refuse a plain scalar
/// that the protocol's YAML 1.1 loader reads as another value than YAML 1.2
/// (`CloudFormation`'s YAML 1.1, ansible-core's `PyYAML`, Kubernetes' go-yaml
/// v2), and read it quoted.
#[test]
fn yaml_1_1_codecs_refuse_a_plain_scalar_their_loader_reads_otherwise() {
    let cases = [
        (
            "cloudformation",
            "Resources:\n  B:\n    Type: AWS::S3::Bucket\n    Properties:\n      V: ",
            "yes",
        ),
        ("ansible", "- hosts: all\n  vars:\n    size: ", "1e3"),
        (
            "k8s_crd",
            "apiVersion: v1\nkind: ConfigMap\ndata:\n  mode: ",
            "0755",
        ),
    ];
    for (protocol, prefix, scalar) in cases {
        let schema = open_schema(protocol);
        let plain = format!("{prefix}{scalar}\n");
        match registry().parse_wtype(protocol, &schema, plain.as_bytes()) {
            Ok(_) => panic!("{protocol} read the plain scalar {scalar}"),
            Err(error) => assert!(
                error
                    .to_string()
                    .contains(&format!("the plain scalar {scalar:?}")),
                "{protocol}: {error}"
            ),
        }
        let quoted = format!("{prefix}'{scalar}'\n");
        if let Err(error) = registry().parse_wtype(protocol, &schema, quoted.as_bytes()) {
            panic!("{protocol} refused the quoted scalar: {error}");
        }
    }
}

preserving_byte_equal!(
    pres_ansible,
    "ansible",
    "../fixtures/config/ansible_playbook.json"
);
preserving_byte_equal!(pres_k8s, "k8s_crd", "../fixtures/config/k8s_crd.json");
preserving_byte_equal!(
    pres_dataframe,
    "dataframe",
    "../fixtures/data_science/dataframe_instance.json"
);
preserving_byte_equal!(
    pres_parquet,
    "parquet",
    "../fixtures/data_science/parquet_record.json"
);
preserving_byte_equal!(
    pres_arrow,
    "arrow",
    "../fixtures/data_science/arrow_batch.json"
);
preserving_byte_equal!(
    pres_geojson,
    "geojson",
    "../fixtures/domain/geojson_features.json"
);
preserving_byte_equal!(pres_fhir, "fhir", "../fixtures/domain/fhir_patient.json");
preserving_byte_equal!(
    pres_vcard,
    "vcard_ical",
    "../fixtures/domain/vcard_contact.json"
);
preserving_byte_equal!(
    pres_avro,
    "avro",
    "../fixtures/serialization/avro_record.json"
);
preserving_byte_equal!(
    pres_flatbuffers,
    "flatbuffers",
    "../fixtures/serialization/flatbuffers_table.json"
);
preserving_byte_equal!(
    pres_asn1,
    "asn1",
    "../fixtures/serialization/asn1_cert.json"
);
preserving_byte_equal!(
    pres_bond,
    "bond",
    "../fixtures/serialization/bond_struct.json"
);
preserving_byte_equal!(
    pres_msgpack,
    "msgpack_schema",
    "../fixtures/serialization/msgpack_data.json"
);
preserving_byte_equal!(
    pres_atproto,
    "atproto",
    "../fixtures/web_document/atproto_record.json"
);
preserving_byte_equal!(
    pres_brat,
    "brat",
    "../fixtures/annotation/brat_annotation.json"
);
preserving_byte_equal!(
    pres_decomp,
    "decomp",
    "../fixtures/annotation/decomp_annotation.json"
);
preserving_byte_equal!(
    pres_ucca,
    "ucca",
    "../fixtures/annotation/ucca_passage.json"
);
preserving_byte_equal!(
    pres_fovea,
    "fovea",
    "../fixtures/annotation/fovea_annotation.json"
);
preserving_byte_equal!(
    pres_bead,
    "bead",
    "../fixtures/annotation/bead_experiment.json"
);
preserving_byte_equal!(
    pres_web_annotation,
    "web_annotation",
    "../fixtures/annotation/web_annotation.json"
);
preserving_byte_equal!(
    pres_concrete,
    "concrete",
    "../fixtures/annotation/concrete_comm.json"
);
preserving_byte_equal!(pres_nif, "nif", "../fixtures/annotation/nif_document.json");
preserving_byte_equal!(pres_naf, "naf", "../fixtures/annotation/naf_document.xml");
preserving_byte_equal!(pres_uima, "uima", "../fixtures/annotation/uima_cas.xml");
preserving_byte_equal!(
    pres_folia,
    "folia",
    "../fixtures/annotation/folia_document.xml"
);
preserving_byte_equal!(pres_tei, "tei", "../fixtures/annotation/tei_document.xml");
preserving_byte_equal!(
    pres_timeml,
    "timeml",
    "../fixtures/annotation/timeml_document.xml"
);
preserving_byte_equal!(
    pres_elan,
    "elan",
    "../fixtures/annotation/elan_annotation.xml"
);
preserving_byte_equal!(
    pres_iso_space,
    "iso_space",
    "../fixtures/annotation/iso_space_document.xml"
);
preserving_byte_equal!(
    pres_paula,
    "paula",
    "../fixtures/annotation/paula_annotation.xml"
);
preserving_byte_equal!(
    pres_laf_graf,
    "laf_graf",
    "../fixtures/annotation/laf_graf_annotation.xml"
);
preserving_byte_equal!(pres_rss_atom, "rss_atom", "../fixtures/domain/rss_feed.xml");
preserving_byte_equal!(
    pres_docx,
    "docx",
    "../fixtures/web_document/docx_content.xml"
);
preserving_byte_equal!(pres_odf, "odf", "../fixtures/web_document/odf_content.xml");
