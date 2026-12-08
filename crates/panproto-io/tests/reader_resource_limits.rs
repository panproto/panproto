//! Every reader is held to a resource budget.
//!
//! A parse through the protocol registry is refused when its input is longer
//! than `input_bytes`, before any codec reads it, and when the instance it
//! decodes has more than `graph_elements` elements or a tree node more than
//! `depth` arcs below the root. A schema document, a bundle and a table
//! directory are refused on their bytes, documents and elements the same
//! way. Each bound is checked on both sides: the input at the bound is read,
//! and the input one past it is refused with the resource and the bound.

#![cfg(feature = "tree-sitter")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use panproto_expr::limits::{Budget, LimitExceeded, Resource, ResourceLimits};
use panproto_inst::{AnyInstance, FInstance, GInstance, WInstance};
use panproto_io::error::ParseInstanceError;
use panproto_io::postgresql::{
    Dialect, TableDirectoryError, load_table_directory_within, read_dump,
    read_table_directory_within, store_table_directory, write_dump, write_table_directory,
};
use panproto_io::resolution::{ResolveContext, ResolveOptions};
use panproto_io::schema_documents::{
    BundleSource, ReadOptions, SchemaReadError, parse_schema_bundle_within,
    parse_schema_document_text_within, parse_schema_source_within,
};
use panproto_io::unified_codec::UnifiedCodec;
use panproto_io::{ProtocolRegistry, default_registry};
use panproto_protocols::ProtocolError;
use panproto_protocols::database::postgresql::OtherStatements;
use panproto_schema::{Protocol, Schema, SchemaBuilder};

fn open_schema() -> Schema {
    let proto = Protocol {
        name: "limits".into(),
        schema_theory: "ThLimitsSchema".into(),
        instance_theory: "ThLimitsInstance".into(),
        ..Default::default()
    };
    SchemaBuilder::new(&proto)
        .vertex("root", "object", None)
        .expect("root vertex")
        .build()
        .expect("build schema")
}

/// A schema whose object `root` holds an object `a` under the member `a`,
/// recursively: every level of `{"a": {"a": ...}}` is a node.
fn recursive_schema() -> Schema {
    let proto = Protocol {
        name: "limits".into(),
        schema_theory: "ThLimitsSchema".into(),
        instance_theory: "ThLimitsInstance".into(),
        ..Default::default()
    };
    SchemaBuilder::new(&proto)
        .vertex("root", "object", None)
        .expect("root vertex")
        .edge("root", "root", "prop", Some("a"))
        .expect("recursive edge")
        .build()
        .expect("build schema")
}

/// The default limits with one bound replaced.
const fn limits(resource: Resource, bound: u64) -> ResourceLimits {
    let mut limits = ResourceLimits::defaults();
    match resource {
        Resource::InputBytes => limits.input_bytes = bound,
        Resource::BundleEntries => limits.bundle_entries = bound,
        Resource::GraphElements => limits.graph_elements = bound,
        Resource::MetadataBytes => limits.metadata_bytes = bound,
        Resource::Depth => limits.depth = bound,
        Resource::Steps => limits.steps = bound,
        Resource::OutputBytes => limits.output_bytes = bound,
    }
    limits
}

/// A registry holding the JSON, YAML, TOML and XML tree codecs, each under
/// its format's name.
fn tree_registry() -> ProtocolRegistry {
    let mut registry = ProtocolRegistry::new();
    registry.register(UnifiedCodec::json("json").expect("JSON codec"));
    registry.register(UnifiedCodec::yaml("yaml").expect("YAML codec"));
    registry.register(UnifiedCodec::toml("toml").expect("TOML codec"));
    registry.register(UnifiedCodec::xml("xml").expect("XML codec"));
    registry
}

/// Assert that `result` is the registry's refusal of `resource` at `bound`.
fn assert_refused<T: std::fmt::Debug>(
    result: Result<T, ParseInstanceError>,
    protocol: &str,
    resource: Resource,
    bound: u64,
) {
    let expected_offset = (resource == Resource::InputBytes).then_some(bound);
    match result {
        Err(ParseInstanceError::LimitExceeded {
            protocol: refused,
            resource: name,
            bound: limit,
            byte_offset,
        }) => {
            assert_eq!(refused, protocol);
            assert_eq!(name, resource.as_str());
            assert_eq!(limit, bound);
            assert_eq!(byte_offset, expected_offset);
        }
        other => panic!("expected a {resource} refusal at {bound}, got {other:?}"),
    }
}

/// The elements of a tree, counted from its fields.
fn tree_elements(tree: &WInstance) -> u64 {
    (tree.nodes.len() + tree.arcs.len() + tree.fans.len()) as u64
}

/// The most arcs from the root to a node, found by walking each node's
/// parents up to the root.
fn tree_depth(tree: &WInstance) -> u64 {
    let parent: HashMap<u32, u32> = tree.arcs.iter().map(|(from, to, _)| (*to, *from)).collect();
    tree.nodes
        .keys()
        .map(|node| {
            let mut steps = 0;
            let mut at = *node;
            while let Some(up) = parent.get(&at) {
                steps += 1;
                at = *up;
            }
            steps
        })
        .max()
        .unwrap_or(0)
}

fn table_elements(table: &FInstance) -> u64 {
    (table.total_row_count() + table.pair_count()) as u64
}

fn graph_elements(graph: &GInstance) -> u64 {
    (graph.node_count() + graph.edge_count()) as u64
}

#[test]
fn input_past_the_byte_bound_is_refused_before_a_codec_reads_it() {
    let schema = open_schema();
    let document = br#"{"name": "Ada", "tags": [1, 2, 3]}"#;
    let length = document.len() as u64;
    let registry = tree_registry().with_limits(limits(Resource::InputBytes, length));
    registry
        .parse_wtype("json", &schema, document)
        .expect("a document at the bound is read");
    registry
        .parse_wtype_preserving("json", &schema, document)
        .expect("a document at the bound is read preserving");
    let registry = registry.with_limits(limits(Resource::InputBytes, length - 1));
    assert_refused(
        registry.parse_wtype("json", &schema, document),
        "json",
        Resource::InputBytes,
        length - 1,
    );
    assert_refused(
        registry.parse_wtype_preserving("json", &schema, document),
        "json",
        Resource::InputBytes,
        length - 1,
    );
    // Bytes no codec reads are refused on their length, not their syntax.
    let garbage = vec![0xFF_u8; 64];
    let registry = registry.with_limits(limits(Resource::InputBytes, 63));
    for protocol in ["json", "yaml", "toml", "xml"] {
        assert_refused(
            registry.parse_wtype(protocol, &schema, &garbage),
            protocol,
            Resource::InputBytes,
            63,
        );
    }
}

#[test]
fn a_tree_past_the_element_bound_is_refused() {
    let schema = recursive_schema();
    let document = br#"{"a": {"a": {"a": {"a": {}}}}}"#;
    let registry = tree_registry().with_limits(ResourceLimits::unbounded());
    let tree = registry.parse_wtype("json", &schema, document).unwrap();
    let elements = tree_elements(&tree);
    assert!(elements >= 5, "{elements}");
    let registry = registry.with_limits(limits(Resource::GraphElements, elements));
    assert_eq!(
        tree_elements(&registry.parse_wtype("json", &schema, document).unwrap()),
        elements
    );
    let registry = registry.with_limits(limits(Resource::GraphElements, elements - 1));
    assert_refused(
        registry.parse_wtype("json", &schema, document),
        "json",
        Resource::GraphElements,
        elements - 1,
    );
    assert_refused(
        registry.parse_wtype_preserving("json", &schema, document),
        "json",
        Resource::GraphElements,
        elements - 1,
    );
}

#[test]
fn a_tree_past_the_depth_bound_is_refused() {
    let schema = recursive_schema();
    let documents: [(&str, &[u8]); 4] = [
        ("json", br#"{"a": {"a": {"a": {}}}}"#),
        ("yaml", b"a:\n  a:\n    a: {}\n"),
        ("toml", b"[a.a.a]\n"),
        ("xml", b"<root><a><a><a/></a></a></root>"),
    ];
    for (protocol, document) in documents {
        let registry = tree_registry().with_limits(ResourceLimits::unbounded());
        let tree = registry.parse_wtype(protocol, &schema, document).unwrap();
        let depth = tree_depth(&tree);
        assert!(depth >= 3, "{protocol}: {depth}");
        let registry = registry.with_limits(limits(Resource::Depth, depth));
        assert_eq!(
            tree_depth(&registry.parse_wtype(protocol, &schema, document).unwrap()),
            depth,
            "{protocol}"
        );
        let registry = registry.with_limits(limits(Resource::Depth, depth - 1));
        assert_refused(
            registry.parse_wtype(protocol, &schema, document),
            protocol,
            Resource::Depth,
            depth - 1,
        );
    }
}

/// The deepest document of each tree format its codec reads is read
/// through the registry under the default limits: the default depth bound
/// refuses nothing a reader's own nesting bound admits.
#[test]
fn the_default_depth_admits_every_tree_a_reader_admits() {
    type Nest = fn(usize) -> String;
    let nests: [(&str, Nest); 4] = [
        ("json", |n| {
            format!("{}{{}}{}", "{\"a\": ".repeat(n), "}".repeat(n))
        }),
        ("yaml", |n| {
            format!("{}{{}}{}\n", "{a: ".repeat(n), "}".repeat(n))
        }),
        ("toml", |n| format!("[{}]\n", vec!["a"; n].join("."))),
        ("xml", |n| {
            format!("<root>{}{}</root>", "<a>".repeat(n), "</a>".repeat(n))
        }),
    ];
    let schema = recursive_schema();
    let registry = tree_registry();
    let unbounded = tree_registry().with_limits(ResourceLimits::unbounded());
    for (protocol, nest) in nests {
        // The codec's own bound, found by bisection between a depth it
        // reads and one it refuses.
        let reads = |n: usize| {
            unbounded
                .parse_wtype_preserving(protocol, &schema, nest(n).as_bytes())
                .is_ok()
        };
        let (mut low, mut high) = (1, 4096);
        assert!(reads(low), "{protocol} reads one level");
        assert!(!reads(high), "{protocol} refuses {high} levels");
        while high - low > 1 {
            let middle = usize::midpoint(low, high);
            if reads(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        let deepest = nest(low);
        assert!(low >= 32, "{protocol} reads only {low} levels");
        let (tree, _) = registry
            .parse_wtype_preserving(protocol, &schema, deepest.as_bytes())
            .unwrap_or_else(|e| panic!("{protocol} at {low} levels: {e}"));
        assert!(
            tree_depth(&tree) <= ResourceLimits::defaults().depth,
            "{protocol}: {}",
            tree_depth(&tree)
        );
        registry
            .parse_wtype(protocol, &schema, deepest.as_bytes())
            .unwrap_or_else(|e| panic!("{protocol} canonical at {low} levels: {e}"));
    }
}

const DUMP: &str = "CREATE TABLE p (id integer PRIMARY KEY);
CREATE TABLE c (id integer PRIMARY KEY, p integer REFERENCES p);
INSERT INTO p VALUES (1), (2);
INSERT INTO c VALUES (10, 1), (11, 2);
";

#[test]
fn a_table_counts_its_rows() {
    let reading = read_dump(DUMP, OtherStatements::List).unwrap();
    assert_eq!(reading.instance.total_row_count(), 4);
    let elements = table_elements(&reading.instance);
    let bytes = write_dump(&reading.schema, &reading.instance).unwrap();
    let registry = default_registry().with_limits(limits(Resource::GraphElements, elements));
    let table = registry
        .parse_table("postgresql", &reading.schema, bytes.as_bytes())
        .unwrap();
    assert_eq!(table, reading.instance);
    let registry = registry.with_limits(limits(Resource::GraphElements, elements - 1));
    assert_refused(
        registry.parse_table("postgresql", &reading.schema, bytes.as_bytes()),
        "postgresql",
        Resource::GraphElements,
        elements - 1,
    );
    let length = bytes.len() as u64;
    let registry = registry.with_limits(limits(Resource::InputBytes, length - 1));
    assert_refused(
        registry.parse_table("postgresql", &reading.schema, bytes.as_bytes()),
        "postgresql",
        Resource::InputBytes,
        length - 1,
    );
}

/// The semantic view a resolution route returns is bounded as the source
/// it resolves: the rows resolve to a graph of their nodes and edges.
#[test]
fn a_resolved_view_counts_its_own_elements() {
    let reading = read_dump(DUMP, OtherStatements::List).unwrap();
    let bytes = write_dump(&reading.schema, &reading.instance).unwrap();
    let parse = |registry: &ProtocolRegistry| {
        registry.parse_semantic(
            "postgresql",
            &reading.schema,
            bytes.as_bytes(),
            &ResolveOptions::default(),
            &ResolveContext::empty(),
        )
    };
    let unbounded = default_registry().with_limits(ResourceLimits::unbounded());
    let elements = match parse(&unbounded).unwrap() {
        AnyInstance::Graph(graph) => graph_elements(&graph),
        AnyInstance::Table(table) => table_elements(&table),
        AnyInstance::Tree(tree) => tree_elements(&tree),
    };
    assert!(elements > table_elements(&reading.instance), "{elements}");
    let registry = default_registry().with_limits(limits(Resource::GraphElements, elements));
    parse(&registry).unwrap();
    let registry = registry.with_limits(limits(Resource::GraphElements, elements - 1));
    assert_refused(
        parse(&registry),
        "postgresql",
        Resource::GraphElements,
        elements - 1,
    );
}

#[test]
fn a_graph_counts_its_nodes_and_edges() {
    let document = b"<http://e/a> <http://e/p> <http://e/b> .\n\
<http://e/b> <http://e/p> \"x\" .\n";
    let schema = panproto_protocols::rdf::ntriples::graph_schema().unwrap();
    let unbounded = default_registry().with_limits(ResourceLimits::unbounded());
    let graph = unbounded
        .parse_graph("ntriples", &schema, document)
        .unwrap();
    let elements = graph_elements(&graph);
    assert!(elements >= 5, "{elements}");
    let registry = default_registry().with_limits(limits(Resource::GraphElements, elements));
    assert_eq!(
        graph_elements(&registry.parse_graph("ntriples", &schema, document).unwrap()),
        elements
    );
    let registry = registry.with_limits(limits(Resource::GraphElements, elements - 1));
    assert_refused(
        registry.parse_graph("ntriples", &schema, document),
        "ntriples",
        Resource::GraphElements,
        elements - 1,
    );
}

#[test]
fn a_registry_starts_at_the_defaults_and_zero_lifts_a_bound() {
    assert_eq!(
        *ProtocolRegistry::new().limits(),
        ResourceLimits::defaults()
    );
    assert_eq!(*default_registry().limits(), ResourceLimits::defaults());
    let schema = open_schema();
    let document = br#"{"a": [1, 2, 3]}"#;
    let mut registry = tree_registry();
    registry.set_limits(limits(Resource::InputBytes, 0));
    registry.parse_wtype("json", &schema, document).unwrap();
    registry.set_limits(limits(Resource::GraphElements, 0));
    registry.parse_wtype("json", &schema, document).unwrap();
    registry.set_limits(limits(Resource::Depth, 0));
    registry.parse_wtype("json", &schema, document).unwrap();
}

/// Assert that `result` is a schema reader's refusal of `resource` at
/// `bound`.
fn assert_schema_refused<T: std::fmt::Debug>(
    result: Result<T, SchemaReadError>,
    resource: Resource,
    bound: u64,
) {
    match result {
        Err(SchemaReadError::Protocol(ProtocolError::LimitExceeded(LimitExceeded {
            resource: refused,
            limit,
        }))) => {
            assert_eq!(refused, resource);
            assert_eq!(limit, bound);
        }
        other => panic!("expected a {resource} refusal at {bound}, got {other:?}"),
    }
}

#[test]
fn a_schema_source_is_bounded_on_its_bytes_and_elements() {
    let sources = [
        (
            "postgresql",
            "CREATE TABLE p (id integer PRIMARY KEY, name text);",
        ),
        ("graphql", "type Query { name: String, count: Int }"),
        (
            "protobuf",
            "syntax = \"proto3\";\nmessage M { string a = 1; int32 b = 2; }\n",
        ),
    ];
    let options = ReadOptions::default();
    for (protocol, source) in sources {
        let length = source.len() as u64;
        let at = Budget::new(limits(Resource::InputBytes, length));
        let schema = parse_schema_source_within(protocol, source, &options, &at)
            .unwrap_or_else(|e| panic!("{protocol}: {e}"));
        let past = Budget::new(limits(Resource::InputBytes, length - 1));
        assert_schema_refused(
            parse_schema_source_within(protocol, source, &options, &past),
            Resource::InputBytes,
            length - 1,
        );
        let elements = (schema.vertex_count() + schema.edge_count()) as u64;
        let at = Budget::new(limits(Resource::GraphElements, elements));
        parse_schema_source_within(protocol, source, &options, &at)
            .unwrap_or_else(|e| panic!("{protocol}: {e}"));
        let past = Budget::new(limits(Resource::GraphElements, elements - 1));
        assert_schema_refused(
            parse_schema_source_within(protocol, source, &options, &past),
            Resource::GraphElements,
            elements - 1,
        );
    }
}

#[test]
fn a_document_text_is_measured_before_it_is_parsed() {
    let text = "x".repeat(100);
    let budget = Budget::new(limits(Resource::InputBytes, 99));
    assert_schema_refused(
        parse_schema_document_text_within("atproto", &text, &ReadOptions::default(), &budget),
        Resource::InputBytes,
        99,
    );
    let budget = Budget::new(limits(Resource::InputBytes, 99));
    assert_schema_refused(
        parse_schema_document_text_within("openapi", &text, &ReadOptions::default(), &budget),
        Resource::InputBytes,
        99,
    );
}

#[test]
fn a_bundle_is_bounded_on_its_documents() {
    let docs = [
        BundleSource {
            retrieval_uri: None,
            source: "type Query { a: A }",
        },
        BundleSource {
            retrieval_uri: None,
            source: "type A { b: String }",
        },
    ];
    let at = Budget::new(limits(Resource::BundleEntries, 2));
    parse_schema_bundle_within("graphql", &docs, &at).unwrap();
    let past = Budget::new(limits(Resource::BundleEntries, 1));
    assert_schema_refused(
        parse_schema_bundle_within("graphql", &docs, &past),
        Resource::BundleEntries,
        1,
    );
}

/// Assert that `result` is a table directory's refusal of `resource` at
/// `bound`.
fn assert_directory_refused<T: std::fmt::Debug>(
    result: Result<T, TableDirectoryError>,
    resource: Resource,
    bound: u64,
) {
    assert_eq!(
        result.unwrap_err(),
        TableDirectoryError::LimitExceeded(LimitExceeded {
            resource,
            limit: bound,
        })
    );
}

#[test]
fn a_table_directory_is_bounded_on_its_files_bytes_and_rows() {
    let reading = read_dump(DUMP, OtherStatements::List).unwrap();
    let files: BTreeMap<String, Vec<u8>> =
        write_table_directory(&reading.schema, &reading.instance, Dialect::Csv).unwrap();
    let count = files.len() as u64;
    let bytes: u64 = files.values().map(|file| file.len() as u64).sum();
    let elements = table_elements(&reading.instance);
    for (resource, bound) in [
        (Resource::BundleEntries, count),
        (Resource::InputBytes, bytes),
        (Resource::GraphElements, elements),
    ] {
        let (_, instance) =
            read_table_directory_within(&files, &Budget::new(limits(resource, bound))).unwrap();
        assert_eq!(instance, reading.instance);
        assert_directory_refused(
            read_table_directory_within(&files, &Budget::new(limits(resource, bound - 1))),
            resource,
            bound - 1,
        );
    }

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("reader-resource-limits");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    store_table_directory(&dir, &files).unwrap();
    for (resource, bound) in [
        (Resource::BundleEntries, count),
        (Resource::InputBytes, bytes),
    ] {
        let loaded =
            load_table_directory_within(&dir, &Budget::new(limits(resource, bound))).unwrap();
        assert_eq!(loaded, files);
        assert_directory_refused(
            load_table_directory_within(&dir, &Budget::new(limits(resource, bound - 1))),
            resource,
            bound - 1,
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
