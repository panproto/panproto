//! Node-link JSON: a graph instance written as the JSON lists of its nodes
//! and its edges.
//!
//! # The form
//!
//! A node-link JSON document is the form
//! [`to_node_link_json`](panproto_inst::to_node_link_json) gives a graph
//! instance: an object with a `nodes` array and an `edges` array, each
//! entry an object whose members are the fields of a node or an edge, and
//! each value written as serde writes a [`Value`](panproto_inst::Value) in
//! a human-readable format. The book's node-link JSON page states the
//! vocabulary member by member. A reader may list members in any order,
//! list nodes and edges in any order, leave out a member the vocabulary
//! makes optional and spell a number in any JSON spelling of it; nothing
//! else outside the vocabulary is read.
//!
//! # Reading
//!
//! [`NodeLinkCodec`] reads a document in four steps and reports the first
//! fault:
//!
//! 1. the bytes are one JSON text (RFC 8259) with no object naming a member
//!    twice and no number out of the range of a binary64 float, refused
//!    with [`ParseInstanceError::Json`] or
//!    [`ParseInstanceError::DuplicateMember`];
//! 2. the text has the form of the vocabulary, refused with
//!    [`NodeLinkReadError::UnknownMember`],
//!    [`NodeLinkReadError::MissingMember`] or [`NodeLinkReadError::Form`]
//!    naming the member at fault;
//! 3. every node id and edge id is listed once and every edge names listed
//!    nodes, refused with [`NodeLinkReadError::DuplicateNode`],
//!    [`NodeLinkReadError::DuplicateEdge`] and
//!    [`NodeLinkReadError::DanglingEdge`];
//! 4. the graph is a graph of the schema it is read under, refused with
//!    [`NodeLinkReadError::Schema`] carrying a [`NodeLinkSchemaFault`].
//!
//! Step 2 checks an object's members in a fixed order, so the fault it
//! reports does not depend on the order the document lists them in: the
//! least member name (by bytes) the object may not have, then the first
//! required member, in ascending order, that it lacks, then each member it
//! has, in ascending order. Arrays are checked entry by entry.
//!
//! # Writing
//!
//! [`write`](fn@write) refuses a graph that is not a graph of the schema
//! with the same [`NodeLinkSchemaFault`], and otherwise prints the canonical
//! text: the compact JSON text of the node-link form, with no whitespace
//! and no line ending, nodes and edges in ascending id order and the
//! members of every object in ascending order.

use panproto_inst::{
    GInstance, HYPER_LABEL_KIND, HYPER_PARENT_KIND, InstError, NodeShape, from_node_link_json,
    to_node_link_json,
};
use panproto_schema::Schema;
use serde_json::{Map, Value as Json};

use crate::error::{EmitInstanceError, ParseInstanceError};
use crate::traits::{GraphInstanceEmitter, GraphInstanceParser};

/// The protocol name the codec registers under.
pub const PROTOCOL: &str = "nodelink";

/// The UTF-8 encoding of U+FEFF, which RFC 8259 Sec 8.1 lets a reader skip.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// What a member that does not have its form should have been, as
/// [`NodeLinkReadError::Form`] names it.
pub mod expected {
    /// An object.
    pub const OBJECT: &str = "an object";
    /// An array.
    pub const ARRAY: &str = "an array";
    /// A string.
    pub const STRING: &str = "a string";
    /// `null` or a string.
    pub const OPTIONAL_STRING: &str = "null or a string";
    /// A node or edge id: an integer from 0 to 2^32 - 1.
    pub const ID: &str = "an id";
    /// `null` or an id.
    pub const OPTIONAL_ID: &str = "null or an id";
    /// `true` or `false`.
    pub const BOOLEAN: &str = "a boolean";
    /// An integer from -2^63 to 2^63 - 1.
    pub const INTEGER: &str = "an integer";
    /// An integer from 0 to 2^64 - 1.
    pub const UNSIGNED: &str = "an unsigned integer";
    /// An integer from 0 to 255.
    pub const BYTE: &str = "a byte";
    /// A number, or a spelling of a float no JSON number writes.
    pub const FLOAT: &str = "a float";
    /// A value of the vocabulary.
    pub const VALUE: &str = "a value";
    /// `null`, `"Null"`, `"Absent"` or a `Present` value.
    pub const PRESENCE: &str = "null or a presence";
    /// One of the node shape kinds.
    pub const SHAPE_KIND: &str = "a shape kind";
}

/// The members of the document object, with whether each is required.
const DOCUMENT: &[(&str, bool)] = &[("edges", true), ("nodes", true)];
/// The members of a node.
const NODE: &[(&str, bool)] = &[
    ("annotations", false),
    ("anchor", true),
    ("discriminator", false),
    ("extra_fields", true),
    ("id", true),
    ("position", false),
    ("shape", false),
    ("value", false),
];
/// The members of an edge.
const EDGE: &[(&str, bool)] = &[
    ("edge", true),
    ("id", true),
    ("position", false),
    ("src", true),
    ("tgt", true),
];
/// The members of the schema edge an edge instantiates.
const SCHEMA_EDGE: &[(&str, bool)] = &[
    ("kind", true),
    ("name", false),
    ("src", true),
    ("tgt", true),
];
/// The members of a `Blob` value.
const BLOB: &[(&str, bool)] = &[("mime", true), ("ref_", true), ("size", true)];
/// The members of an `Opaque` value.
const OPAQUE: &[(&str, bool)] = &[("fields", true), ("type_", true)];
/// The node shape kinds that carry nothing else.
const BARE_SHAPES: &[&str] = &["hyper_edge", "list", "plain", "xml_text_segment"];
/// The spellings of the floats no JSON number writes, other than the
/// `NaN:0x` spelling of a NaN with a payload.
const FLOAT_WORDS: &[&str] = &["-Infinity", "-NaN", "Infinity", "NaN"];

/// A graph that is not a graph of the schema it is read under or written
/// from.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NodeLinkSchemaFault {
    /// A node anchored to no vertex of the schema (a fan node: to no
    /// hyper-edge of it).
    #[error("node {node} is anchored to {anchor:?}, which the schema does not declare")]
    UnknownAnchor {
        /// The node.
        node: u32,
        /// Its anchor.
        anchor: String,
    },
    /// An edge instantiating no edge of the schema, or a fan edge that does
    /// not leave a fan node.
    #[error("edge {edge} instantiates no edge of the schema")]
    UnknownEdge {
        /// The edge.
        edge: u32,
    },
    /// An edge of the schema joining nodes not anchored to its source and
    /// target vertices.
    #[error("edge {edge} joins nodes not anchored to its schema edge's ends")]
    EndpointMismatch {
        /// The edge.
        edge: u32,
    },
}

/// Why a node-link JSON document is refused after it is read as JSON.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NodeLinkReadError {
    /// An object has a member the vocabulary does not give it.
    #[error("{path} is not part of the node-link form")]
    UnknownMember {
        /// The member's path: `$.nodes[0].colour`, for instance.
        path: String,
    },
    /// An object lacks a member the vocabulary requires.
    #[error("{path} is missing")]
    MissingMember {
        /// The missing member's path.
        path: String,
    },
    /// A member or entry that does not have its form.
    #[error("{path} is not {expected}")]
    Form {
        /// The member's or entry's path.
        path: String,
        /// What it should have been, one of the strings of [`expected`].
        expected: &'static str,
    },
    /// A `Decimal`, `BigInt` or `Temporal` payload its own form refuses.
    #[error("an exact value payload is refused: {0}")]
    Payload(String),
    /// A node id listed twice.
    #[error("node {0} is listed twice")]
    DuplicateNode(u32),
    /// An edge id listed twice.
    #[error("edge {0} is listed twice")]
    DuplicateEdge(u32),
    /// An edge naming a node the document does not list.
    #[error("edge {edge} names node {endpoint}, which is not listed")]
    DanglingEdge {
        /// The edge.
        edge: u32,
        /// The node it names.
        endpoint: u32,
    },
    /// The graph is not a graph of the schema.
    #[error(transparent)]
    Schema(NodeLinkSchemaFault),
}

/// The node-link JSON graph codec.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeLinkCodec;

impl NodeLinkCodec {
    /// The codec.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Read a document under `schema`.
    ///
    /// # Errors
    ///
    /// [`ParseInstanceError::Json`] or
    /// [`ParseInstanceError::DuplicateMember`] for bytes that are not one
    /// JSON text with distinct member names and numbers in range, and
    /// [`ParseInstanceError::NodeLink`] for a document outside the
    /// vocabulary or a graph of another schema.
    pub fn read(&self, schema: &Schema, input: &[u8]) -> Result<GInstance, ParseInstanceError> {
        crate::json_pathway::check_json_text(input, PROTOCOL)?;
        let body = input.strip_prefix(BYTE_ORDER_MARK).unwrap_or(input);
        let document: Json = serde_json::from_slice(body)
            .map_err(|e| ParseInstanceError::Json(format!("node-link JSON: {e}")))?;
        let refuse = |error| ParseInstanceError::NodeLink {
            protocol: PROTOCOL.to_owned(),
            error,
        };
        check_document(&document).map_err(refuse)?;
        let graph = from_node_link_json(&document).map_err(|e| {
            refuse(match e {
                InstError::DuplicateNode(id) => NodeLinkReadError::DuplicateNode(id),
                InstError::DuplicateEdge(id) => NodeLinkReadError::DuplicateEdge(id.0),
                InstError::DanglingEdge { edge, endpoint } => NodeLinkReadError::DanglingEdge {
                    edge: edge.0,
                    endpoint,
                },
                other => NodeLinkReadError::Payload(other.to_string()),
            })
        })?;
        check_schema(schema, &graph).map_err(|fault| refuse(NodeLinkReadError::Schema(fault)))?;
        Ok(graph)
    }
}

impl GraphInstanceParser for NodeLinkCodec {
    fn protocol_name(&self) -> &str {
        PROTOCOL
    }

    fn parse_graph(&self, schema: &Schema, input: &[u8]) -> Result<GInstance, ParseInstanceError> {
        self.read(schema, input)
    }
}

impl GraphInstanceEmitter for NodeLinkCodec {
    fn protocol_name(&self) -> &str {
        PROTOCOL
    }

    fn emit_graph(
        &self,
        schema: &Schema,
        instance: &GInstance,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        write(schema, instance).map_err(|error| EmitInstanceError::NodeLink {
            protocol: PROTOCOL.to_owned(),
            error,
        })
    }
}

/// Register the node-link JSON graph codec with the registry's graph table.
pub fn register_all(registry: &mut crate::ProtocolRegistry) {
    registry.register_graph(NodeLinkCodec::new());
}

/// The canonical node-link JSON text of `graph`, a graph of `schema`.
///
/// # Errors
///
/// The [`NodeLinkSchemaFault`] of the first node, then edge, in ascending
/// id order, that is not part of a graph of `schema`.
pub fn write(schema: &Schema, graph: &GInstance) -> Result<Vec<u8>, NodeLinkSchemaFault> {
    check_schema(schema, graph)?;
    // A `serde_json::Value` always serializes: its map keys are strings.
    Ok(serde_json::to_vec(&to_node_link_json(graph)).unwrap_or_default())
}

/// The result of checking one member or entry.
type Checked = Result<(), NodeLinkReadError>;

/// `path` extended by the member `name`.
fn member(path: &str, name: &str) -> String {
    format!("{path}.{name}")
}

/// `path` extended by the array index `index`.
fn entry(path: &str, index: usize) -> String {
    format!("{path}[{index}]")
}

/// The refusal of the member or entry at `path` for want of `expected`.
fn form(path: &str, expected: &'static str) -> NodeLinkReadError {
    NodeLinkReadError::Form {
        path: path.to_owned(),
        expected,
    }
}

/// The members of `map` in ascending order of name.
fn sorted(map: &Map<String, Json>) -> Vec<(&str, &Json)> {
    let mut members: Vec<(&str, &Json)> = map.iter().map(|(k, v)| (k.as_str(), v)).collect();
    members.sort_unstable_by_key(|(name, _)| *name);
    members
}

/// Check the members `json` has against `members`, the members it may have
/// with whether each is required: its least member name not among them,
/// then the first required one it lacks. On success, the members it has,
/// in ascending order.
fn record<'a>(
    json: &'a Json,
    path: &str,
    members: &[(&str, bool)],
) -> Result<Vec<(&'a str, &'a Json)>, NodeLinkReadError> {
    let Json::Object(map) = json else {
        return Err(form(path, expected::OBJECT));
    };
    if let Some(name) = map
        .keys()
        .filter(|name| !members.iter().any(|(known, _)| known == name))
        .min()
    {
        return Err(NodeLinkReadError::UnknownMember {
            path: member(path, name),
        });
    }
    if let Some((name, _)) = members
        .iter()
        .find(|(name, required)| *required && !map.contains_key(*name))
    {
        return Err(NodeLinkReadError::MissingMember {
            path: member(path, name),
        });
    }
    Ok(sorted(map))
}

/// Check every entry of the array `json` with `each`.
fn entries(json: &Json, path: &str, each: fn(&Json, &str) -> Checked) -> Checked {
    json.as_array()
        .ok_or_else(|| form(path, expected::ARRAY))?
        .iter()
        .enumerate()
        .try_for_each(|(index, item)| each(item, &entry(path, index)))
}

/// Check that `json` is a string.
fn string(json: &Json, path: &str) -> Checked {
    if json.is_string() {
        Ok(())
    } else {
        Err(form(path, expected::STRING))
    }
}

/// Check that `json` is `null` or a string.
fn optional_string(json: &Json, path: &str) -> Checked {
    if json.is_null() || json.is_string() {
        Ok(())
    } else {
        Err(form(path, expected::OPTIONAL_STRING))
    }
}

/// Whether `json` is an id: an integer from 0 to 2^32 - 1.
fn is_id(json: &Json) -> bool {
    json.as_u64().is_some_and(|n| u32::try_from(n).is_ok())
}

/// Check that `json` is an id.
fn id(json: &Json, path: &str) -> Checked {
    if is_id(json) {
        Ok(())
    } else {
        Err(form(path, expected::ID))
    }
}

/// Check that `json` is `null` or an id.
fn optional_id(json: &Json, path: &str) -> Checked {
    if json.is_null() || is_id(json) {
        Ok(())
    } else {
        Err(form(path, expected::OPTIONAL_ID))
    }
}

/// Check that `json` is an unsigned 64-bit integer.
fn unsigned(json: &Json, path: &str) -> Checked {
    if json.is_u64() {
        Ok(())
    } else {
        Err(form(path, expected::UNSIGNED))
    }
}

/// Check that `json` is a byte.
fn byte(json: &Json, path: &str) -> Checked {
    if json.as_u64().is_some_and(|n| n <= 255) {
        Ok(())
    } else {
        Err(form(path, expected::BYTE))
    }
}

/// Check that `json` is an object of values.
fn values(json: &Json, path: &str) -> Checked {
    let Json::Object(map) = json else {
        return Err(form(path, expected::OBJECT));
    };
    sorted(map)
        .into_iter()
        .try_for_each(|(name, item)| value(item, &member(path, name)))
}

/// Whether `text` spells a float no JSON number writes: one of the four
/// words, or `NaN:0x` and the sixteen lowercase hexadecimal digits of the
/// bits of a NaN other than the two the words name.
fn spells_float(text: &str) -> bool {
    FLOAT_WORDS.contains(&text)
        || text.strip_prefix("NaN:0x").is_some_and(|hex| {
            hex.len() == 16
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && u64::from_str_radix(hex, 16).is_ok_and(|bits| {
                    f64::from_bits(bits).is_nan()
                        && bits != 0x7ff8_0000_0000_0000
                        && bits != 0xfff8_0000_0000_0000
                })
        })
}

/// Check that `json` is a float: a number, or a spelling of a float no
/// JSON number writes.
fn float(json: &Json, path: &str) -> Checked {
    if json.is_number() || json.as_str().is_some_and(spells_float) {
        Ok(())
    } else {
        Err(form(path, expected::FLOAT))
    }
}

/// Check that `json` is a value of the vocabulary: the string `"Null"`, or
/// an object of one member naming the value's variant and holding its
/// payload.
fn value(json: &Json, path: &str) -> Checked {
    if json.as_str() == Some("Null") {
        return Ok(());
    }
    let Some((tag, payload)) = json
        .as_object()
        .filter(|map| map.len() == 1)
        .and_then(|map| map.iter().next())
    else {
        return Err(form(path, expected::VALUE));
    };
    let at = member(path, tag);
    match tag.as_str() {
        "Bool" if payload.is_boolean() => Ok(()),
        "Bool" => Err(form(&at, expected::BOOLEAN)),
        "Int" if payload.is_i64() => Ok(()),
        "Int" => Err(form(&at, expected::INTEGER)),
        "Float" => float(payload, &at),
        "Str" | "CidLink" | "Token" => string(payload, &at),
        "Bytes" => entries(payload, &at, byte),
        "Blob" => record(payload, &at, BLOB)?
            .into_iter()
            .try_for_each(|(name, item)| match name {
                "size" => unsigned(item, &member(&at, name)),
                _ => string(item, &member(&at, name)),
            }),
        "Opaque" => {
            record(payload, &at, OPAQUE)?
                .into_iter()
                .try_for_each(|(name, item)| match name {
                    "fields" => values(item, &member(&at, name)),
                    _ => string(item, &member(&at, name)),
                })
        }
        "Unknown" => values(payload, &at),
        "List" => entries(payload, &at, value),
        "LabeledNull" => unsigned(payload, &at),
        // Each exact payload is a record its own deserializer checks.
        "Decimal" | "BigInt" | "Temporal" => Ok(()),
        _ => Err(form(path, expected::VALUE)),
    }
}

/// Check that `json` is `null` or a presence.
fn presence(json: &Json, path: &str) -> Checked {
    if json.is_null() || matches!(json.as_str(), Some("Null" | "Absent")) {
        return Ok(());
    }
    json.as_object()
        .filter(|map| map.len() == 1)
        .and_then(|map| map.get("Present"))
        .map_or_else(
            || Err(form(path, expected::PRESENCE)),
            |present| value(present, &member(path, "Present")),
        )
}

/// Check that `json` is a node shape: its `kind` first, then the members
/// that kind allows.
fn shape(json: &Json, path: &str) -> Checked {
    let Json::Object(map) = json else {
        return Err(form(path, expected::OBJECT));
    };
    let Some(kind) = map.get("kind") else {
        return Err(NodeLinkReadError::MissingMember {
            path: member(path, "kind"),
        });
    };
    let members: &[(&str, bool)] = match kind.as_str() {
        Some("xml_element") => &[("kind", true), ("tag", true)],
        Some(kind) if BARE_SHAPES.contains(&kind) => &[("kind", true)],
        _ => return Err(form(&member(path, "kind"), expected::SHAPE_KIND)),
    };
    record(json, path, members)?
        .into_iter()
        .filter(|(name, _)| *name == "tag")
        .try_for_each(|(name, item)| string(item, &member(path, name)))
}

/// Check that `json` is a node.
fn node(json: &Json, path: &str) -> Checked {
    record(json, path, NODE)?
        .into_iter()
        .try_for_each(|(name, item)| {
            let at = member(path, name);
            match name {
                "annotations" | "extra_fields" => values(item, &at),
                "anchor" => string(item, &at),
                "discriminator" => optional_string(item, &at),
                "id" => id(item, &at),
                "position" => optional_id(item, &at),
                "shape" => shape(item, &at),
                _ => presence(item, &at),
            }
        })
}

/// Check that `json` is the schema edge of an edge.
fn schema_edge(json: &Json, path: &str) -> Checked {
    record(json, path, SCHEMA_EDGE)?
        .into_iter()
        .try_for_each(|(name, item)| match name {
            "name" => optional_string(item, &member(path, name)),
            _ => string(item, &member(path, name)),
        })
}

/// Check that `json` is an edge.
fn edge(json: &Json, path: &str) -> Checked {
    record(json, path, EDGE)?
        .into_iter()
        .try_for_each(|(name, item)| {
            let at = member(path, name);
            match name {
                "edge" => schema_edge(item, &at),
                "position" => optional_id(item, &at),
                _ => id(item, &at),
            }
        })
}

/// Check that `json` has the form of the vocabulary, in the order the
/// module states.
fn check_document(json: &Json) -> Checked {
    record(json, "$", DOCUMENT)?
        .into_iter()
        .try_for_each(|(name, item)| match name {
            "edges" => entries(item, "$.edges", edge),
            _ => entries(item, "$.nodes", node),
        })
}

/// Check that `graph` is a graph of `schema`, nodes then edges in
/// ascending id order: a node is anchored to a vertex of the schema (a fan
/// node to a hyper-edge of it); an edge of a fan kind leaves a fan node,
/// and any other edge instantiates an edge of the schema whose source and
/// target vertices anchor the nodes it joins.
fn check_schema(schema: &Schema, graph: &GInstance) -> Result<(), NodeLinkSchemaFault> {
    let mut nodes: Vec<_> = graph.nodes().values().collect();
    nodes.sort_unstable_by_key(|node| node.id);
    for node in nodes {
        let declared = if node.shape == NodeShape::HyperEdge {
            schema.hyper_edges.contains_key(&node.anchor)
        } else {
            schema.has_vertex(&node.anchor)
        };
        if !declared {
            return Err(NodeLinkSchemaFault::UnknownAnchor {
                node: node.id,
                anchor: node.anchor.to_string(),
            });
        }
    }
    let anchor = |id: u32| graph.node(id).map(|node| &node.anchor);
    for (id, edge) in graph.edges_sorted() {
        let kind = edge.edge.kind.as_ref();
        if kind == HYPER_PARENT_KIND || kind == HYPER_LABEL_KIND {
            let from_fan = graph
                .node(edge.src)
                .is_some_and(|node| node.shape == NodeShape::HyperEdge);
            if !from_fan {
                return Err(NodeLinkSchemaFault::UnknownEdge { edge: id.0 });
            }
            continue;
        }
        if !schema.edges.contains_key(&edge.edge) {
            return Err(NodeLinkSchemaFault::UnknownEdge { edge: id.0 });
        }
        if anchor(edge.src) != Some(&edge.edge.src) || anchor(edge.tgt) != Some(&edge.edge.tgt) {
            return Err(NodeLinkSchemaFault::EndpointMismatch { edge: id.0 });
        }
    }
    Ok(())
}
