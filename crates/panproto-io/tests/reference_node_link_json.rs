//! The node-link JSON codec against the independent reference of the
//! node-link-json page: canonical writing on every bounded graph, reading
//! on every bounded document, and both on generated floats and strings.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap};

use panproto_inst::{EdgeId, FieldPresence, GEdge, GInstance, Node, NodeShape, Value};
use panproto_io::ParseInstanceError;
use panproto_io::nodelink::{NodeLinkCodec, NodeLinkReadError, NodeLinkSchemaFault, write};
use panproto_reference::enumerate::node_link_json as scope;
use panproto_reference::pages::node_link_json::{
    self as reference, Expected, Graph, Presence, Refusal, SchemaEdge, SchemaModel, Shape, Val,
};
use panproto_schema::{Edge, Schema, SchemaBuilder};
use proptest::prelude::*;

/// The production schema [`scope::schema`] models.
fn production_schema() -> Schema {
    let protocol = panproto_protocols::text::nodelink::protocol();
    let model = scope::schema();
    let mut builder = SchemaBuilder::new(&protocol);
    for vertex in &model.vertices {
        builder = builder.vertex(vertex, "object", None).unwrap();
    }
    for SchemaEdge(src, tgt, kind, name) in &model.edges {
        builder = builder.edge(src, tgt, kind, name.as_deref()).unwrap();
    }
    for hyper_edge in &model.hyper_edges {
        builder = builder
            .hyper_edge(
                hyper_edge,
                "fan",
                HashMap::from([("parent".to_owned(), "a".to_owned())]),
                "parent",
            )
            .unwrap();
    }
    builder.build().unwrap()
}

fn to_value(v: &Val) -> Value {
    let map = |m: &BTreeMap<String, Val>| m.iter().map(|(k, v)| (k.clone(), to_value(v))).collect();
    match v {
        Val::Bool(b) => Value::Bool(*b),
        Val::Int(i) => Value::Int(*i),
        Val::Float(bits) => Value::Float(f64::from_bits(*bits)),
        Val::Str(s) => Value::Str(s.clone()),
        Val::Bytes(b) => Value::Bytes(b.clone()),
        Val::CidLink(s) => Value::CidLink(s.clone()),
        Val::Blob(reference, mime, size) => Value::Blob {
            ref_: reference.clone(),
            mime: mime.clone(),
            size: *size,
        },
        Val::Token(s) => Value::Token(s.clone()),
        Val::Null => Value::Null,
        Val::Opaque(ty, fields) => Value::Opaque {
            type_: ty.clone(),
            fields: map(fields),
        },
        Val::Unknown(m) => Value::Unknown(map(m)),
        Val::List(items) => Value::List(items.iter().map(to_value).collect()),
        Val::LabeledNull(n) => Value::LabeledNull(*n),
    }
}

fn from_value(v: &Value) -> Val {
    let map = |m: &HashMap<String, Value>| {
        m.iter()
            .map(|(k, v)| (k.clone(), from_value(v)))
            .collect()
    };
    match v {
        Value::Bool(b) => Val::Bool(*b),
        Value::Int(i) => Val::Int(*i),
        Value::Float(x) => Val::Float(x.to_bits()),
        Value::Str(s) => Val::Str(s.clone()),
        Value::Bytes(b) => Val::Bytes(b.clone()),
        Value::CidLink(s) => Val::CidLink(s.clone()),
        Value::Blob { ref_, mime, size } => Val::Blob(ref_.clone(), mime.clone(), *size),
        Value::Token(s) => Val::Token(s.clone()),
        Value::Null => Val::Null,
        Value::Opaque { type_, fields } => Val::Opaque(type_.clone(), map(fields)),
        Value::Unknown(m) => Val::Unknown(map(m)),
        Value::List(items) => Val::List(items.iter().map(from_value).collect()),
        Value::LabeledNull(n) => Val::LabeledNull(*n),
        other => panic!("a value outside the reference's domain: {other:?}"),
    }
}

fn to_graph(graph: &Graph) -> GInstance {
    let mut out = GInstance::new();
    for n in graph.nodes.values() {
        let mut node = Node::new(n.id, n.anchor.as_str());
        node.value = n.value.as_ref().map(|p| match p {
            Presence::Present(v) => FieldPresence::Present(to_value(v)),
            Presence::Null => FieldPresence::Null,
            Presence::Absent => FieldPresence::Absent,
        });
        node.discriminator = n.discriminator.as_deref().map(Into::into);
        node.extra_fields = n
            .extra_fields
            .iter()
            .map(|(k, v)| (k.clone(), to_value(v)))
            .collect();
        node.position = n.position;
        node.shape = match &n.shape {
            Shape::Plain => NodeShape::Plain,
            Shape::List => NodeShape::List,
            Shape::XmlElement(tag) => NodeShape::XmlElement {
                tag: tag.as_str().into(),
            },
            Shape::XmlTextSegment => NodeShape::XmlTextSegment,
            Shape::HyperEdge => NodeShape::HyperEdge,
        };
        node.annotations = n
            .annotations
            .iter()
            .map(|(k, v)| (k.clone(), to_value(v)))
            .collect();
        out.insert_node(node).unwrap();
    }
    for (id, e) in &graph.edges {
        let SchemaEdge(src, tgt, kind, name) = &e.edge;
        out.insert_edge(
            EdgeId(*id),
            GEdge {
                src: e.src,
                tgt: e.tgt,
                edge: Edge {
                    src: src.as_str().into(),
                    tgt: tgt.as_str().into(),
                    kind: kind.as_str().into(),
                    name: name.as_deref().map(Into::into),
                },
                position: e.position,
            },
        )
        .unwrap();
    }
    out
}

fn from_graph(graph: &GInstance) -> Graph {
    let values = |m: &HashMap<String, Value>| {
        m.iter()
            .map(|(k, v)| (k.clone(), from_value(v)))
            .collect()
    };
    let mut out = Graph::default();
    for node in graph.nodes().values() {
        out.nodes.insert(
            node.id,
            reference::Node {
                id: node.id,
                anchor: node.anchor.to_string(),
                value: node.value.as_ref().map(|p| match p {
                    FieldPresence::Present(v) => Presence::Present(from_value(v)),
                    FieldPresence::Null => Presence::Null,
                    FieldPresence::Absent => Presence::Absent,
                }),
                discriminator: node.discriminator.as_ref().map(ToString::to_string),
                extra_fields: values(&node.extra_fields),
                position: node.position,
                shape: match &node.shape {
                    NodeShape::Plain => Shape::Plain,
                    NodeShape::List => Shape::List,
                    NodeShape::XmlElement { tag } => Shape::XmlElement(tag.to_string()),
                    NodeShape::XmlTextSegment => Shape::XmlTextSegment,
                    NodeShape::HyperEdge => Shape::HyperEdge,
                },
                annotations: values(&node.annotations),
            },
        );
    }
    for (id, e) in graph.edges_sorted() {
        out.edges.insert(
            id.0,
            reference::Edge {
                src: e.src,
                tgt: e.tgt,
                edge: SchemaEdge(
                    e.edge.src.to_string(),
                    e.edge.tgt.to_string(),
                    e.edge.kind.to_string(),
                    e.edge.name.as_ref().map(ToString::to_string),
                ),
                position: e.position,
            },
        );
    }
    out
}

const EXPECTED: &[Expected] = &[
    Expected::Object,
    Expected::Array,
    Expected::String,
    Expected::OptionalString,
    Expected::Id,
    Expected::OptionalId,
    Expected::Boolean,
    Expected::Integer,
    Expected::Unsigned,
    Expected::Byte,
    Expected::Float,
    Expected::Value,
    Expected::Presence,
    Expected::ShapeKind,
];

fn schema_refusal(fault: &NodeLinkSchemaFault) -> Refusal {
    match fault {
        NodeLinkSchemaFault::UnknownAnchor { node, .. } => Refusal::UnknownAnchor(*node),
        NodeLinkSchemaFault::UnknownEdge { edge } => Refusal::UnknownEdge(*edge),
        NodeLinkSchemaFault::EndpointMismatch { edge } => Refusal::EndpointMismatch(*edge),
        other => panic!("an unnamed schema fault {other:?}"),
    }
}

/// The production refusal in the reference's terms.
fn production_refusal(error: &ParseInstanceError) -> Refusal {
    match error {
        ParseInstanceError::Json(_) => Refusal::Json,
        ParseInstanceError::DuplicateMember { name, .. } => Refusal::DuplicateMember(name.clone()),
        ParseInstanceError::NodeLink { error, .. } => match error {
            NodeLinkReadError::UnknownMember { path } => Refusal::UnknownMember(path.clone()),
            NodeLinkReadError::MissingMember { path } => Refusal::MissingMember(path.clone()),
            NodeLinkReadError::Form { path, expected } => Refusal::Form(
                path.clone(),
                *EXPECTED
                    .iter()
                    .find(|e| e.words() == *expected)
                    .unwrap_or_else(|| panic!("the page names no form {expected:?}")),
            ),
            NodeLinkReadError::DuplicateNode(id) => Refusal::DuplicateNode(*id),
            NodeLinkReadError::DuplicateEdge(id) => Refusal::DuplicateEdge(*id),
            NodeLinkReadError::DanglingEdge { edge, endpoint } => {
                Refusal::DanglingEdge(*edge, *endpoint)
            }
            NodeLinkReadError::Schema(fault) => schema_refusal(fault),
            other => panic!("a refusal the reference does not model: {other}"),
        },
        other => panic!("an unexpected refusal: {other}"),
    }
}

/// Check one document against the reference, returning whether it was
/// inside the reference's domain.
fn agree(codec: &NodeLinkCodec, schema: &Schema, model: &SchemaModel, text: &str) -> bool {
    let expected = reference::read(text.as_bytes(), model);
    if expected == Err(Refusal::OutsideDomain) {
        return false;
    }
    let actual = codec
        .read(schema, text.as_bytes())
        .map(|graph| from_graph(&graph));
    match (&actual, &expected) {
        (Ok(graph), Ok(want)) => assert_eq!(graph, want, "{text}"),
        (Err(error), Err(Refusal::Json)) => assert!(
            matches!(
                error,
                ParseInstanceError::Json(_) | ParseInstanceError::DuplicateMember { .. }
            ),
            "{text}: {error}"
        ),
        (Err(error), Err(want)) => assert_eq!(&production_refusal(error), want, "{text}: {error}"),
        _ => panic!("{text}: production {actual:?}, reference {expected:?}"),
    }
    true
}

#[test]
fn canonical_node_link_text_matches_the_reference_on_every_bounded_graph() {
    let schema = production_schema();
    let model = scope::schema();
    let graphs = scope::graphs();
    assert_eq!(graphs.len(), scope::graphs_count());
    for graph in &graphs {
        let written = write(&schema, &to_graph(graph)).unwrap();
        assert_eq!(
            String::from_utf8(written).unwrap(),
            reference::write(graph, &model).unwrap()
        );
    }
    for graph in scope::graphs_outside_the_schema() {
        let refused = write(&schema, &to_graph(&graph)).expect_err("outside the schema");
        assert_eq!(Err(schema_refusal(&refused)), reference::write(&graph, &model));
    }
}

#[test]
fn node_link_documents_read_as_the_reference_on_every_bounded_document() {
    let codec = NodeLinkCodec::new();
    let schema = production_schema();
    let model = scope::schema();
    let documents = scope::documents(usize::MAX);
    assert_eq!(documents.len(), scope::documents_count(usize::MAX));
    let inside = documents
        .iter()
        .filter(|text| agree(&codec, &schema, &model, text))
        .count();
    assert_eq!((documents.len(), inside), (78_488, 78_487));
}

#[test]
fn node_link_graphs_read_back_as_written_on_every_bounded_graph() {
    let codec = NodeLinkCodec::new();
    let schema = production_schema();
    for graph in scope::graphs() {
        let instance = to_graph(&graph);
        let written = write(&schema, &instance).unwrap();
        let read = codec.read(&schema, &written).unwrap();
        assert!(GInstance::identical(&read, &instance), "{graph:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]

    #[test]
    fn randomized_floats_and_strings_write_and_read_as_the_reference(
        bits in any::<u64>(),
        text in ".{0,8}",
        key in "[\\x00-\\x7f]{0,4}",
    ) {
        let codec = NodeLinkCodec::new();
        let schema = production_schema();
        let model = scope::schema();
        let mut graph = Graph::default();
        graph.nodes.insert(0, reference::Node {
            id: 0,
            anchor: "a".to_owned(),
            value: Some(Presence::Present(Val::Float(bits))),
            discriminator: None,
            extra_fields: BTreeMap::from([(key, Val::Str(text))]),
            position: None,
            shape: Shape::Plain,
            annotations: BTreeMap::new(),
        });
        let written = String::from_utf8(write(&schema, &to_graph(&graph)).unwrap()).unwrap();
        prop_assert_eq!(&written, &reference::write(&graph, &model).unwrap());
        prop_assert!(agree(&codec, &schema, &model, &written));
        let read = codec.read(&schema, written.as_bytes()).unwrap();
        prop_assert_eq!(from_graph(&read), graph);
    }
}
