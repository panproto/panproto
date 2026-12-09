//! Complete reference operations assigned to `node-link-json`.
//!
//! A node-link JSON document is read from its characters: the crate's own
//! RFC 8259 reader, the number classes of the `node-link-json` page, and
//! the vocabulary of that page member by member, transcribed into the
//! reference's own types. The canonical text is written from those types by
//! the page's printing rules. It shares no code with production, which
//! reads through the crate's lossless JSON reader and `serde_json`,
//! checks the form over a `serde_json::Value`, and builds the graph with
//! serde's derived deserializers for nodes, edges and values.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::json::{self, Value as Json};

/// The bits of the NaN the page spells `NaN`: the quiet NaN with no payload
/// and the sign clear.
pub const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;
/// The bits of the NaN the page spells `-NaN`: the same NaN with the sign
/// set.
pub const NEGATIVE_CANONICAL_NAN_BITS: u64 = 0xfff8_0000_0000_0000;

/// A value of the vocabulary, within the reference's domain (every variant
/// but `Decimal`, `BigInt` and `Temporal`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Val {
    /// `{"Bool": b}`.
    Bool(bool),
    /// `{"Int": n}`.
    Int(i64),
    /// `{"Float": x}`, by the float's bits.
    Float(u64),
    /// `{"Str": s}`.
    Str(String),
    /// `{"Bytes": [b, ...]}`.
    Bytes(Vec<u8>),
    /// `{"CidLink": s}`.
    CidLink(String),
    /// `{"Blob": {"mime": m, "ref_": r, "size": n}}`, as (reference, MIME
    /// type, size).
    Blob(String, String, u64),
    /// `{"Token": s}`.
    Token(String),
    /// `"Null"`.
    Null,
    /// `{"Opaque": {"fields": {...}, "type_": t}}`, as (type, fields).
    Opaque(String, BTreeMap<String, Self>),
    /// `{"Unknown": {...}}`.
    Unknown(BTreeMap<String, Self>),
    /// `{"List": [...]}`.
    List(Vec<Self>),
    /// `{"LabeledNull": n}`.
    LabeledNull(u64),
}

/// A node's value member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Presence {
    /// `{"Present": v}`.
    Present(Val),
    /// `"Null"`.
    Null,
    /// `"Absent"`.
    Absent,
}

/// A node's shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `{"kind": "plain"}`, the shape of a node without a `shape` member.
    Plain,
    /// `{"kind": "list"}`.
    List,
    /// `{"kind": "xml_element", "tag": t}`.
    XmlElement(String),
    /// `{"kind": "xml_text_segment"}`.
    XmlTextSegment,
    /// `{"kind": "hyper_edge"}`.
    HyperEdge,
}

/// A node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// `id`.
    pub id: u32,
    /// `anchor`.
    pub anchor: String,
    /// `value`: `None` when the member is missing or `null`.
    pub value: Option<Presence>,
    /// `discriminator`: `None` when missing or `null`.
    pub discriminator: Option<String>,
    /// `extra_fields`.
    pub extra_fields: BTreeMap<String, Val>,
    /// `position`: `None` when missing or `null`.
    pub position: Option<u32>,
    /// `shape`: [`Shape::Plain`] when missing.
    pub shape: Shape,
    /// `annotations`: empty when missing.
    pub annotations: BTreeMap<String, Val>,
}

/// The schema edge an edge instantiates: (source vertex, target vertex,
/// kind, name).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SchemaEdge(pub String, pub String, pub String, pub Option<String>);

/// An edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// `src`.
    pub src: u32,
    /// `tgt`.
    pub tgt: u32,
    /// `edge`.
    pub edge: SchemaEdge,
    /// `position`: `None` when missing or `null`.
    pub position: Option<u32>,
}

/// A graph: its nodes and edges by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    /// The nodes.
    pub nodes: BTreeMap<u32, Node>,
    /// The edges.
    pub edges: BTreeMap<u32, Edge>,
}

/// The parts of a schema a node-link document is checked against.
#[derive(Clone, Debug, Default)]
pub struct SchemaModel {
    /// The vertices.
    pub vertices: BTreeSet<String>,
    /// The hyper-edges.
    pub hyper_edges: BTreeSet<String>,
    /// The edges.
    pub edges: BTreeSet<SchemaEdge>,
}

/// What a member that does not have its form should have been.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expected {
    /// An object.
    Object,
    /// An array.
    Array,
    /// A string.
    String,
    /// `null` or a string.
    OptionalString,
    /// An integer from 0 to 2^32 - 1.
    Id,
    /// `null` or an id.
    OptionalId,
    /// `true` or `false`.
    Boolean,
    /// An integer from -2^63 to 2^63 - 1.
    Integer,
    /// An integer from 0 to 2^64 - 1.
    Unsigned,
    /// An integer from 0 to 255.
    Byte,
    /// A number, or a spelling of a float no number writes.
    Float,
    /// A value.
    Value,
    /// `null` or a presence.
    Presence,
    /// A shape kind.
    ShapeKind,
}

impl Expected {
    /// The words the page names it by.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Object => "an object",
            Self::Array => "an array",
            Self::String => "a string",
            Self::OptionalString => "null or a string",
            Self::Id => "an id",
            Self::OptionalId => "null or an id",
            Self::Boolean => "a boolean",
            Self::Integer => "an integer",
            Self::Unsigned => "an unsigned integer",
            Self::Byte => "a byte",
            Self::Float => "a float",
            Self::Value => "a value",
            Self::Presence => "null or a presence",
            Self::ShapeKind => "a shape kind",
        }
    }
}

/// Why a document is refused, in the order the page states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not one JSON text, or a number out of the range of a binary64 float.
    Json,
    /// An object names a member twice: the name, at the first point in the
    /// text where a name repeats one of its object's earlier names.
    DuplicateMember(String),
    /// A member the vocabulary does not give its object, by path.
    UnknownMember(String),
    /// A member the vocabulary requires and its object lacks, by path.
    MissingMember(String),
    /// A member or entry without its form, by path.
    Form(String, Expected),
    /// A node id listed twice.
    DuplicateNode(u32),
    /// An edge id listed twice.
    DuplicateEdge(u32),
    /// An edge, then the endpoint it names that no node has.
    DanglingEdge(u32, u32),
    /// A node anchored to no vertex (a fan node: to no hyper-edge).
    UnknownAnchor(u32),
    /// An edge instantiating no schema edge, or a fan edge not leaving a
    /// fan node.
    UnknownEdge(u32),
    /// An edge joining nodes not anchored to its schema edge's ends.
    EndpointMismatch(u32),
    /// The document holds a `Decimal`, `BigInt` or `Temporal` value, which
    /// the reference does not model.
    OutsideDomain,
}

/// The class a JSON number falls in, as the page states it: an integer
/// spelling (no fraction, no exponent) is unsigned when it has no sign and
/// is below 2^64, signed when it has a sign, a magnitude from 1 to 2^63;
/// every other number is a float, the binary64 float nearest it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Number {
    Unsigned(u64),
    Signed(i64),
    Float(f64),
}

/// The class of the number spelled `text`, or `None` when it is out of the
/// range of a binary64 float.
fn number(text: &str) -> Option<Number> {
    let integral = !text.contains(['.', 'e', 'E']);
    if integral {
        if let Some(magnitude) = text.strip_prefix('-') {
            if let Ok(m) = magnitude.parse::<u128>()
                && (1..=1_u128 << 63).contains(&m)
            {
                let signed = i64::try_from(-i128::try_from(m).ok()?).ok()?;
                return Some(Number::Signed(signed));
            }
        } else if let Ok(n) = text.parse::<u64>() {
            return Some(Number::Unsigned(n));
        }
    }
    let x: f64 = text.parse().ok()?;
    x.is_finite().then_some(Number::Float(x))
}

/// The float a number names: an integer's nearest float, a float itself.
fn number_float(n: Number) -> f64 {
    match n {
        Number::Unsigned(u) => u.to_string().parse().unwrap_or(f64::NAN),
        Number::Signed(i) => i.to_string().parse().unwrap_or(f64::NAN),
        Number::Float(x) => x,
    }
}

/// The first fault of the JSON level: a repeated member name in text
/// order, then a number out of range.
fn json_level(value: &Json) -> Result<(), Refusal> {
    fn names(value: &Json) -> Result<(), Refusal> {
        match value {
            Json::Object(members) => {
                for (index, (name, item)) in members.iter().enumerate() {
                    if members[..index].iter().any(|(earlier, _)| earlier == name) {
                        return Err(Refusal::DuplicateMember(name.clone()));
                    }
                    names(item)?;
                }
                Ok(())
            }
            Json::Array(items) => items.iter().try_for_each(names),
            _ => Ok(()),
        }
    }
    fn ranges(value: &Json) -> Result<(), Refusal> {
        match value {
            Json::Number(text) => number(text).map(|_| ()).ok_or(Refusal::Json),
            Json::Object(members) => members.iter().try_for_each(|(_, item)| ranges(item)),
            Json::Array(items) => items.iter().try_for_each(ranges),
            _ => Ok(()),
        }
    }
    names(value)?;
    ranges(value)
}

fn form(path: &str, expected: Expected) -> Refusal {
    Refusal::Form(path.to_owned(), expected)
}

fn at(path: &str, name: &str) -> String {
    format!("{path}.{name}")
}

/// The members of an object sorted by name (names are distinct by then).
fn sorted(members: &[(String, Json)]) -> Vec<(&str, &Json)> {
    let mut out: Vec<(&str, &Json)> = members.iter().map(|(k, v)| (k.as_str(), v)).collect();
    out.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    out
}

/// The page's record rule: the least name not in `known`, then the first
/// required name, in ascending order, that is missing; then the members,
/// in ascending order.
fn record<'a>(
    value: &'a Json,
    path: &str,
    known: &[&str],
    required: &[&str],
) -> Result<BTreeMap<&'a str, &'a Json>, Refusal> {
    let Json::Object(members) = value else {
        return Err(form(path, Expected::Object));
    };
    let mut unknown: Vec<&str> = members
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !known.contains(k))
        .collect();
    unknown.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    if let Some(name) = unknown.first() {
        return Err(Refusal::UnknownMember(at(path, name)));
    }
    let mut needed: Vec<&str> = required.to_vec();
    needed.sort_unstable();
    for name in needed {
        if !members.iter().any(|(k, _)| k == name) {
            return Err(Refusal::MissingMember(at(path, name)));
        }
    }
    Ok(sorted(members).into_iter().collect())
}

fn string(value: &Json, path: &str) -> Result<String, Refusal> {
    match value {
        Json::String(s) => Ok(s.clone()),
        _ => Err(form(path, Expected::String)),
    }
}

fn optional_string(value: &Json, path: &str) -> Result<Option<String>, Refusal> {
    match value {
        Json::Null => Ok(None),
        Json::String(s) => Ok(Some(s.clone())),
        _ => Err(form(path, Expected::OptionalString)),
    }
}

fn unsigned_of(value: &Json) -> Option<u64> {
    match value {
        Json::Number(text) => match number(text)? {
            Number::Unsigned(n) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

fn id(value: &Json, path: &str) -> Result<u32, Refusal> {
    unsigned_of(value)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| form(path, Expected::Id))
}

fn optional_id(value: &Json, path: &str) -> Result<Option<u32>, Refusal> {
    match value {
        Json::Null => Ok(None),
        _ => unsigned_of(value)
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| form(path, Expected::OptionalId)),
    }
}

fn unsigned(value: &Json, path: &str) -> Result<u64, Refusal> {
    unsigned_of(value).ok_or_else(|| form(path, Expected::Unsigned))
}

/// The float a `"Float"` string spells, by bits.
fn spelled_float(text: &str) -> Option<u64> {
    match text {
        "NaN" => Some(CANONICAL_NAN_BITS),
        "-NaN" => Some(NEGATIVE_CANONICAL_NAN_BITS),
        "Infinity" => Some(0x7ff0_0000_0000_0000),
        "-Infinity" => Some(0xfff0_0000_0000_0000),
        _ => {
            let hex = text.strip_prefix("NaN:0x")?;
            if hex.len() != 16 || !hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
                return None;
            }
            let bits = u64::from_str_radix(hex, 16).ok()?;
            let exponent_all_ones = bits & 0x7ff0_0000_0000_0000 == 0x7ff0_0000_0000_0000;
            let fraction_nonzero = bits & 0x000f_ffff_ffff_ffff != 0;
            (exponent_all_ones
                && fraction_nonzero
                && bits != CANONICAL_NAN_BITS
                && bits != NEGATIVE_CANONICAL_NAN_BITS)
                .then_some(bits)
        }
    }
}

fn values(value: &Json, path: &str) -> Result<BTreeMap<String, Val>, Refusal> {
    let Json::Object(members) = value else {
        return Err(form(path, Expected::Object));
    };
    let mut out = BTreeMap::new();
    for (name, item) in sorted(members) {
        out.insert(name.to_owned(), val(item, &at(path, name))?);
    }
    Ok(out)
}

fn val(value: &Json, path: &str) -> Result<Val, Refusal> {
    if *value == Json::String("Null".to_owned()) {
        return Ok(Val::Null);
    }
    let (tag, payload) = match value {
        Json::Object(members) if members.len() == 1 => (&members[0].0, &members[0].1),
        _ => return Err(form(path, Expected::Value)),
    };
    let p = at(path, tag);
    Ok(match tag.as_str() {
        "Bool" => match payload {
            Json::Bool(b) => Val::Bool(*b),
            _ => return Err(form(&p, Expected::Boolean)),
        },
        "Int" => {
            let n = match payload {
                Json::Number(text) => number(text),
                _ => None,
            };
            match n {
                Some(Number::Unsigned(u)) if i64::try_from(u).is_ok() => {
                    Val::Int(i64::try_from(u).unwrap_or_default())
                }
                Some(Number::Signed(i)) => Val::Int(i),
                _ => return Err(form(&p, Expected::Integer)),
            }
        }
        "Float" => match payload {
            Json::Number(text) => Val::Float(
                number(text)
                    .map(number_float)
                    .ok_or_else(|| form(&p, Expected::Float))?
                    .to_bits(),
            ),
            Json::String(text) => {
                Val::Float(spelled_float(text).ok_or_else(|| form(&p, Expected::Float))?)
            }
            _ => return Err(form(&p, Expected::Float)),
        },
        "Str" => Val::Str(string(payload, &p)?),
        "CidLink" => Val::CidLink(string(payload, &p)?),
        "Token" => Val::Token(string(payload, &p)?),
        "Bytes" => {
            let Json::Array(items) = payload else {
                return Err(form(&p, Expected::Array));
            };
            let mut bytes = Vec::new();
            for (index, item) in items.iter().enumerate() {
                let byte = unsigned_of(item)
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| form(&format!("{p}[{index}]"), Expected::Byte))?;
                bytes.push(byte);
            }
            Val::Bytes(bytes)
        }
        "Blob" => {
            let m = record(
                payload,
                &p,
                &["mime", "ref_", "size"],
                &["mime", "ref_", "size"],
            )?;
            let mime = string(m["mime"], &at(&p, "mime"))?;
            let reference = string(m["ref_"], &at(&p, "ref_"))?;
            let size = unsigned(m["size"], &at(&p, "size"))?;
            Val::Blob(reference, mime, size)
        }
        "Opaque" => {
            let m = record(payload, &p, &["fields", "type_"], &["fields", "type_"])?;
            let fields = values(m["fields"], &at(&p, "fields"))?;
            let ty = string(m["type_"], &at(&p, "type_"))?;
            Val::Opaque(ty, fields)
        }
        "Unknown" => Val::Unknown(values(payload, &p)?),
        "List" => {
            let Json::Array(items) = payload else {
                return Err(form(&p, Expected::Array));
            };
            let mut out = Vec::new();
            for (index, item) in items.iter().enumerate() {
                out.push(val(item, &format!("{p}[{index}]"))?);
            }
            Val::List(out)
        }
        "LabeledNull" => Val::LabeledNull(unsigned(payload, &p)?),
        "Decimal" | "BigInt" | "Temporal" => return Err(Refusal::OutsideDomain),
        _ => return Err(form(path, Expected::Value)),
    })
}

fn presence(value: &Json, path: &str) -> Result<Option<Presence>, Refusal> {
    match value {
        Json::Null => Ok(None),
        Json::String(s) if s == "Null" => Ok(Some(Presence::Null)),
        Json::String(s) if s == "Absent" => Ok(Some(Presence::Absent)),
        Json::Object(members) if members.len() == 1 && members[0].0 == "Present" => Ok(Some(
            Presence::Present(val(&members[0].1, &at(path, "Present"))?),
        )),
        _ => Err(form(path, Expected::Presence)),
    }
}

fn shape(value: &Json, path: &str) -> Result<Shape, Refusal> {
    let Json::Object(members) = value else {
        return Err(form(path, Expected::Object));
    };
    let Some((_, kind)) = members.iter().find(|(k, _)| k == "kind") else {
        return Err(Refusal::MissingMember(at(path, "kind")));
    };
    let kind = match kind {
        Json::String(s) => s.as_str(),
        _ => return Err(form(&at(path, "kind"), Expected::ShapeKind)),
    };
    let bare = |shape: Shape| -> Result<Shape, Refusal> {
        record(value, path, &["kind"], &["kind"])?;
        Ok(shape)
    };
    match kind {
        "plain" => bare(Shape::Plain),
        "list" => bare(Shape::List),
        "xml_text_segment" => bare(Shape::XmlTextSegment),
        "hyper_edge" => bare(Shape::HyperEdge),
        "xml_element" => {
            let m = record(value, path, &["kind", "tag"], &["kind", "tag"])?;
            Ok(Shape::XmlElement(string(m["tag"], &at(path, "tag"))?))
        }
        _ => Err(form(&at(path, "kind"), Expected::ShapeKind)),
    }
}

fn node(value: &Json, path: &str) -> Result<Node, Refusal> {
    let m = record(
        value,
        path,
        &[
            "annotations",
            "anchor",
            "discriminator",
            "extra_fields",
            "id",
            "position",
            "shape",
            "value",
        ],
        &["anchor", "extra_fields", "id"],
    )?;
    let mut node = Node {
        id: 0,
        anchor: String::new(),
        value: None,
        discriminator: None,
        extra_fields: BTreeMap::new(),
        position: None,
        shape: Shape::Plain,
        annotations: BTreeMap::new(),
    };
    for (name, item) in m {
        let p = at(path, name);
        match name {
            "annotations" => node.annotations = values(item, &p)?,
            "anchor" => node.anchor = string(item, &p)?,
            "discriminator" => node.discriminator = optional_string(item, &p)?,
            "extra_fields" => node.extra_fields = values(item, &p)?,
            "id" => node.id = id(item, &p)?,
            "position" => node.position = optional_id(item, &p)?,
            "shape" => node.shape = shape(item, &p)?,
            _ => node.value = presence(item, &p)?,
        }
    }
    Ok(node)
}

fn edge(value: &Json, path: &str) -> Result<(u32, Edge), Refusal> {
    let m = record(
        value,
        path,
        &["edge", "id", "position", "src", "tgt"],
        &["edge", "id", "src", "tgt"],
    )?;
    let mut schema_edge = None;
    let (mut edge_id, mut src, mut tgt, mut position) = (0, 0, 0, None);
    for (name, item) in m {
        let p = at(path, name);
        match name {
            "edge" => {
                let e = record(
                    item,
                    &p,
                    &["kind", "name", "src", "tgt"],
                    &["kind", "src", "tgt"],
                )?;
                let kind = string(e["kind"], &at(&p, "kind"))?;
                let label = match e.get("name") {
                    Some(item) => optional_string(item, &at(&p, "name"))?,
                    None => None,
                };
                let from = string(e["src"], &at(&p, "src"))?;
                let to = string(e["tgt"], &at(&p, "tgt"))?;
                schema_edge = Some(SchemaEdge(from, to, kind, label));
            }
            "id" => edge_id = id(item, &p)?,
            "position" => position = optional_id(item, &p)?,
            "src" => src = id(item, &p)?,
            _ => tgt = id(item, &p)?,
        }
    }
    let edge = schema_edge.ok_or_else(|| Refusal::MissingMember(at(path, "edge")))?;
    Ok((
        edge_id,
        Edge {
            src,
            tgt,
            edge,
            position,
        },
    ))
}

/// Read `bytes` under `schema` by the page's four steps: the JSON level,
/// the vocabulary, the ids, the schema.
///
/// # Errors
///
/// The first [`Refusal`] in the order the page states it.
pub fn read(bytes: &[u8], schema: &SchemaModel) -> Result<Graph, Refusal> {
    let text = std::str::from_utf8(bytes).map_err(|_| Refusal::Json)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let document = json::parse(text).ok_or(Refusal::Json)?;
    json_level(&document)?;
    let m = record(&document, "$", &["edges", "nodes"], &["edges", "nodes"])?;
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (name, item) in m {
        let p = at("$", name);
        let Json::Array(items) = item else {
            return Err(form(&p, Expected::Array));
        };
        for (index, entry) in items.iter().enumerate() {
            let q = format!("{p}[{index}]");
            if name == "edges" {
                edges.push(edge(entry, &q)?);
            } else {
                nodes.push(node(entry, &q)?);
            }
        }
    }
    let mut graph = Graph::default();
    for n in nodes {
        if graph.nodes.contains_key(&n.id) {
            return Err(Refusal::DuplicateNode(n.id));
        }
        graph.nodes.insert(n.id, n);
    }
    for (edge_id, e) in edges {
        if graph.edges.contains_key(&edge_id) {
            return Err(Refusal::DuplicateEdge(edge_id));
        }
        for endpoint in [e.src, e.tgt] {
            if !graph.nodes.contains_key(&endpoint) {
                return Err(Refusal::DanglingEdge(edge_id, endpoint));
            }
        }
        graph.edges.insert(edge_id, e);
    }
    check_schema(&graph, schema)?;
    Ok(graph)
}

/// The page's schema rule: nodes in ascending id order, then edges.
///
/// # Errors
///
/// The refusal of the first node or edge outside `schema`.
pub fn check_schema(graph: &Graph, schema: &SchemaModel) -> Result<(), Refusal> {
    for (id, n) in &graph.nodes {
        let declared = if n.shape == Shape::HyperEdge {
            schema.hyper_edges.contains(&n.anchor)
        } else {
            schema.vertices.contains(&n.anchor)
        };
        if !declared {
            return Err(Refusal::UnknownAnchor(*id));
        }
    }
    for (id, e) in &graph.edges {
        let kind = e.edge.2.as_str();
        if kind == "hyper_parent" || kind == "hyper_label" {
            if graph.nodes.get(&e.src).map(|n| &n.shape) != Some(&Shape::HyperEdge) {
                return Err(Refusal::UnknownEdge(*id));
            }
            continue;
        }
        if !schema.edges.contains(&e.edge) {
            return Err(Refusal::UnknownEdge(*id));
        }
        let anchor = |node: u32| graph.nodes.get(&node).map(|n| n.anchor.as_str());
        if anchor(e.src) != Some(e.edge.0.as_str()) || anchor(e.tgt) != Some(e.edge.1.as_str()) {
            return Err(Refusal::EndpointMismatch(*id));
        }
    }
    Ok(())
}

/// A JSON string literal by the page's escaping rule.
///
/// `"` and `\` are escaped
/// with a backslash; backspace, tab, line feed, form feed and carriage
/// return as `\b`, `\t`, `\n`, `\f`, `\r`; every other character below
/// U+0020 as `\u00` and two lowercase hexadecimal digits; every other
/// character as itself.
#[must_use]
pub fn string_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A finite float by the page's printing rule.
///
/// Its shortest round-tripping
/// digits `d` (`n` of them) and the position `k` of the decimal point
/// relative to their start (so the float is `0.d × 10^k`) are laid out as:
/// `d`, `k - n` zeros and `.0` when `n <= k <= 16`; `d` with a point after
/// its first `k` digits when `0 < k < n` (so `k <= 16`); `0.`, `-k` zeros
/// and `d` when `-5 < k <= 0`; otherwise `d` (with a point after its first
/// digit when `n > 1`), `e`, and `k - 1` with its sign, `+` included. A
/// negative float, negative zero included, has a leading `-`.
#[must_use]
pub fn float_literal(x: f64) -> String {
    // `{:e}` writes the shortest round-tripping digits as `D[.DDD]eE`.
    let sci = format!("{:e}", x.abs());
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let e: i64 = exponent.parse().unwrap_or(0);
    let n = i64::try_from(digits.len()).unwrap_or(0);
    let k = e + 1;
    let zeros = |count: i64| "0".repeat(usize::try_from(count).unwrap_or(0));
    let body = if n <= k && k <= 16 {
        format!("{digits}{}.0", zeros(k - n))
    } else if 0 < k && k <= 16 {
        let split = usize::try_from(k).unwrap_or(0);
        format!("{}.{}", &digits[..split], &digits[split..])
    } else if -5 < k && k <= 0 {
        format!("0.{}{digits}", zeros(-k))
    } else if n == 1 {
        format!("{digits}e{:+}", k - 1)
    } else {
        format!("{}.{}e{:+}", &digits[..1], &digits[1..], k - 1)
    };
    if x.is_sign_negative() {
        format!("-{body}")
    } else {
        body
    }
}

/// The text of a float under `"Float"`: its literal, or its spelling when
/// it is not finite.
fn float_text(bits: u64) -> String {
    let x = f64::from_bits(bits);
    if x.is_finite() {
        return float_literal(x);
    }
    let word = match bits {
        CANONICAL_NAN_BITS => "NaN".to_owned(),
        NEGATIVE_CANONICAL_NAN_BITS => "-NaN".to_owned(),
        0x7ff0_0000_0000_0000 => "Infinity".to_owned(),
        0xfff0_0000_0000_0000 => "-Infinity".to_owned(),
        _ => format!("NaN:0x{bits:016x}"),
    };
    string_literal(&word)
}

fn object(members: &[(&str, String)]) -> String {
    let mut sorted: Vec<&(&str, String)> = members.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let inner: Vec<String> = sorted
        .iter()
        .map(|(k, v)| format!("{}:{v}", string_literal(k)))
        .collect();
    format!("{{{}}}", inner.join(","))
}

fn map_text(map: &BTreeMap<String, Val>) -> String {
    // A `BTreeMap<String, _>` iterates in byte order of its keys.
    let inner: Vec<String> = map
        .iter()
        .map(|(k, v)| format!("{}:{}", string_literal(k), val_text(v)))
        .collect();
    format!("{{{}}}", inner.join(","))
}

fn optional_text(s: Option<&String>) -> String {
    s.map_or_else(|| "null".to_owned(), |s| string_literal(s))
}

fn optional_id_text(n: Option<u32>) -> String {
    n.map_or_else(|| "null".to_owned(), |n| n.to_string())
}

/// The canonical text of a value.
#[must_use]
pub fn val_text(v: &Val) -> String {
    let tagged = |tag: &str, payload: String| format!("{{{}:{payload}}}", string_literal(tag));
    match v {
        Val::Bool(b) => tagged("Bool", b.to_string()),
        Val::Int(i) => tagged("Int", i.to_string()),
        Val::Float(bits) => tagged("Float", float_text(*bits)),
        Val::Str(s) => tagged("Str", string_literal(s)),
        Val::Bytes(bytes) => {
            let items: Vec<String> = bytes.iter().map(u8::to_string).collect();
            tagged("Bytes", format!("[{}]", items.join(",")))
        }
        Val::CidLink(s) => tagged("CidLink", string_literal(s)),
        Val::Blob(reference, mime, size) => tagged(
            "Blob",
            object(&[
                ("mime", string_literal(mime)),
                ("ref_", string_literal(reference)),
                ("size", size.to_string()),
            ]),
        ),
        Val::Token(s) => tagged("Token", string_literal(s)),
        Val::Null => string_literal("Null"),
        Val::Opaque(ty, fields) => tagged(
            "Opaque",
            object(&[("fields", map_text(fields)), ("type_", string_literal(ty))]),
        ),
        Val::Unknown(map) => tagged("Unknown", map_text(map)),
        Val::List(items) => {
            let items: Vec<String> = items.iter().map(val_text).collect();
            tagged("List", format!("[{}]", items.join(",")))
        }
        Val::LabeledNull(n) => tagged("LabeledNull", n.to_string()),
    }
}

fn presence_text(p: Option<&Presence>) -> String {
    match p {
        None => "null".to_owned(),
        Some(Presence::Null) => string_literal("Null"),
        Some(Presence::Absent) => string_literal("Absent"),
        Some(Presence::Present(v)) => object(&[("Present", val_text(v))]),
    }
}

fn shape_text(s: &Shape) -> String {
    let kind = |k: &str| ("kind", string_literal(k));
    match s {
        Shape::Plain => object(&[kind("plain")]),
        Shape::List => object(&[kind("list")]),
        Shape::XmlElement(tag) => object(&[kind("xml_element"), ("tag", string_literal(tag))]),
        Shape::XmlTextSegment => object(&[kind("xml_text_segment")]),
        Shape::HyperEdge => object(&[kind("hyper_edge")]),
    }
}

/// The canonical text of `graph`: compact, nodes and edges in ascending id
/// order, every member written, every object's members in ascending order.
#[must_use]
pub fn canonical_text(graph: &Graph) -> String {
    let nodes: Vec<String> = graph
        .nodes
        .values()
        .map(|n| {
            object(&[
                ("annotations", map_text(&n.annotations)),
                ("anchor", string_literal(&n.anchor)),
                ("discriminator", optional_text(n.discriminator.as_ref())),
                ("extra_fields", map_text(&n.extra_fields)),
                ("id", n.id.to_string()),
                ("position", optional_id_text(n.position)),
                ("shape", shape_text(&n.shape)),
                ("value", presence_text(n.value.as_ref())),
            ])
        })
        .collect();
    let edges: Vec<String> = graph
        .edges
        .iter()
        .map(|(id, e)| {
            let SchemaEdge(src, tgt, kind, name) = &e.edge;
            object(&[
                (
                    "edge",
                    object(&[
                        ("kind", string_literal(kind)),
                        ("name", optional_text(name.as_ref())),
                        ("src", string_literal(src)),
                        ("tgt", string_literal(tgt)),
                    ]),
                ),
                ("id", id.to_string()),
                ("position", optional_id_text(e.position)),
                ("src", e.src.to_string()),
                ("tgt", e.tgt.to_string()),
            ])
        })
        .collect();
    object(&[
        ("edges", format!("[{}]", edges.join(","))),
        ("nodes", format!("[{}]", nodes.join(","))),
    ])
}

/// Write `graph` under `schema`: the schema rule, then the canonical text.
///
/// # Errors
///
/// The refusal of the first node or edge outside `schema`.
pub fn write(graph: &Graph, schema: &SchemaModel) -> Result<String, Refusal> {
    check_schema(graph, schema)?;
    Ok(canonical_text(graph))
}
