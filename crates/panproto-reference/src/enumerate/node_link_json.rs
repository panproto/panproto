//! Complete finite scopes for the node-link-json page.

use std::collections::{BTreeMap, BTreeSet};

use crate::json::{self, Value as Json};
use crate::pages::node_link_json::{
    CANONICAL_NAN_BITS, Edge, Graph, NEGATIVE_CANONICAL_NAN_BITS, Node, Presence, SchemaEdge,
    SchemaModel, Shape, Val, canonical_text, string_literal,
};

/// The finite floats of the value scope.
///
/// They are the zeros of both signs, each side of
/// every switch of the printing rule (the point at -5, 0, 16 and 17 digits
/// from the first digit, with one digit and with several), the least
/// subnormal and normal floats and the greatest finite float.
pub const FINITE_FLOATS: &[f64] = &[
    0.0,
    -0.0,
    1.0,
    0.1,
    -1.5,
    100.0,
    1234.5678,
    1e15,
    1.5e15,
    1e16,
    1.234_567_890_123_456_6e17,
    1e20,
    1e21,
    1e-4,
    1e-5,
    1.25e-5,
    1e-6,
    2.5e-7,
    5e-324,
    f64::MIN_POSITIVE,
    f64::MAX,
];

/// The floats of the value scope no JSON number writes, by bits: the
/// infinities, the two named NaNs, a signalling NaN and a negative NaN with
/// a payload.
pub const NON_FINITE_FLOATS: &[u64] = &[
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    CANONICAL_NAN_BITS,
    NEGATIVE_CANONICAL_NAN_BITS,
    0x7ff0_0000_0000_0001,
    0xfff8_0000_0000_0001,
];

/// The strings of the value scope: empty, every escaped character, every
/// other control character's form, characters past ASCII, and characters
/// JSON writes as themselves that other writers escape.
pub const STRINGS: &[&str] = &[
    "",
    "a\"b\\c",
    "\u{8}\t\n\u{c}\r",
    "\u{0}\u{1}\u{1f}\u{7f}",
    "\u{e9}\u{2603}\u{1d11e}",
    "\u{2028}/<>&'",
];

fn map(entries: &[(&str, Val)]) -> BTreeMap<String, Val> {
    entries
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// The values of the scope.
///
/// They are every variant of the reference's domain, each
/// numeric variant at its bounds, every float of [`FINITE_FLOATS`] and
/// [`NON_FINITE_FLOATS`], every string of [`STRINGS`], and lists, maps and
/// opaque records nesting them.
#[must_use]
pub fn values() -> Vec<Val> {
    let mut out = vec![
        Val::Bool(false),
        Val::Bool(true),
        Val::Int(0),
        Val::Int(-1),
        Val::Int(i64::MIN),
        Val::Int(i64::MAX),
    ];
    out.extend(FINITE_FLOATS.iter().map(|x| Val::Float(x.to_bits())));
    out.extend(NON_FINITE_FLOATS.iter().map(|bits| Val::Float(*bits)));
    out.extend(STRINGS.iter().map(|s| Val::Str((*s).to_owned())));
    out.extend([
        Val::Bytes(Vec::new()),
        Val::Bytes(vec![0, 7, 255]),
        Val::CidLink("bafyrei".to_owned()),
        Val::Blob("r\n".to_owned(), "text/plain".to_owned(), 0),
        Val::Blob(String::new(), String::new(), u64::MAX),
        Val::Token("tok\"en".to_owned()),
        Val::Null,
        Val::Opaque(
            "T".to_owned(),
            map(&[("b", Val::Null), ("a", Val::Int(1)), ("", Val::Bool(true))]),
        ),
        Val::Opaque(String::new(), BTreeMap::new()),
        Val::Unknown(BTreeMap::new()),
        Val::Unknown(map(&[
            ("z", Val::Str("\u{1}".to_owned())),
            ("Z", Val::List(Vec::new())),
            ("\u{e9}", Val::Float(0x8000_0000_0000_0000)),
        ])),
        Val::List(Vec::new()),
        Val::List(vec![
            Val::Null,
            Val::List(vec![Val::Bool(true), Val::Float(CANONICAL_NAN_BITS)]),
            Val::Unknown(map(&[("k", Val::LabeledNull(3))])),
        ]),
        Val::LabeledNull(0),
        Val::LabeledNull(u64::MAX),
    ]);
    out
}

/// The schema every scope is read under: vertices `a` and `b`, the
/// hyper-edge `h`, and the schema edges `a -prop x-> b` and `a -item-> a`.
#[must_use]
pub fn schema() -> SchemaModel {
    SchemaModel {
        vertices: ["a", "b"].into_iter().map(str::to_owned).collect(),
        hyper_edges: BTreeSet::from(["h".to_owned()]),
        edges: [prop(), item()].into_iter().collect(),
    }
}

/// The schema edge `a -prop x-> b`.
#[must_use]
pub fn prop() -> SchemaEdge {
    SchemaEdge(
        "a".to_owned(),
        "b".to_owned(),
        "prop".to_owned(),
        Some("x".to_owned()),
    )
}

/// The schema edge `a -item-> a`.
#[must_use]
pub fn item() -> SchemaEdge {
    SchemaEdge("a".to_owned(), "a".to_owned(), "item".to_owned(), None)
}

fn plain(id: u32, anchor: &str) -> Node {
    Node {
        id,
        anchor: anchor.to_owned(),
        value: None,
        discriminator: None,
        extra_fields: BTreeMap::new(),
        position: None,
        shape: Shape::Plain,
        annotations: BTreeMap::new(),
    }
}

/// The graphs of the scope, every one a graph of [`schema`].
///
/// They are the empty
/// graph, a graph at the id bounds, and for the `i`-th value `v` of
/// [`values`] a graph whose first node holds `v` (and, by `i`, holds it as
/// an extra field and an annotation, has a discriminator, a position and
/// each shape), whose second node has each presence, and which has a fan
/// node on every other value, with `prop`, `item` and fan edges.
#[must_use]
pub fn graphs() -> Vec<Graph> {
    let mut out = vec![Graph::default()];
    let mut bounds = Graph::default();
    bounds.nodes.insert(u32::MAX, plain(u32::MAX, "a"));
    bounds.edges.insert(
        u32::MAX,
        Edge {
            src: u32::MAX,
            tgt: u32::MAX,
            edge: item(),
            position: Some(u32::MAX),
        },
    );
    out.push(bounds);
    let shapes = [
        Shape::Plain,
        Shape::List,
        Shape::XmlElement("t<\u{1}".to_owned()),
        Shape::XmlTextSegment,
    ];
    let presences = [None, Some(Presence::Null), Some(Presence::Absent)];
    for (i, v) in values().into_iter().enumerate() {
        let n = u32::try_from(i).unwrap_or(u32::MAX);
        let mut first = plain(0, "a");
        first.value = Some(Presence::Present(v.clone()));
        if i % 2 == 1 {
            first.discriminator = Some("d\"q".to_owned());
        }
        if i % 3 == 0 {
            first.extra_fields.insert("x".to_owned(), v.clone());
            first.extra_fields.insert("$type".to_owned(), Val::Null);
        }
        if i % 4 == 1 {
            first.position = Some(n);
        }
        first.shape = shapes[i % shapes.len()].clone();
        if i % 5 == 0 {
            first.annotations.insert("note".to_owned(), v);
        }
        let mut second = plain(n + 1, "b");
        second.value.clone_from(&presences[i % presences.len()]);
        let mut graph = Graph::default();
        graph.nodes.insert(0, first);
        graph.nodes.insert(n + 1, second);
        graph.edges.insert(
            n + 2,
            Edge {
                src: 0,
                tgt: n + 1,
                edge: prop(),
                position: (i % 2 == 1).then_some(3),
            },
        );
        graph.edges.insert(
            0,
            Edge {
                src: 0,
                tgt: 0,
                edge: item(),
                position: None,
            },
        );
        if i % 2 == 0 {
            let mut fan = plain(n + 7, "h");
            fan.shape = Shape::HyperEdge;
            graph.nodes.insert(n + 7, fan);
            graph.edges.insert(
                n + 9,
                Edge {
                    src: n + 7,
                    tgt: 0,
                    edge: SchemaEdge(
                        "h".to_owned(),
                        "a".to_owned(),
                        "hyper_parent".to_owned(),
                        None,
                    ),
                    position: None,
                },
            );
        }
        out.push(graph);
    }
    out
}

/// Graphs outside [`schema`], one per schema refusal and one where two
/// refusals meet, so that the first in the page's order is the one given.
#[must_use]
pub fn graphs_outside_the_schema() -> Vec<Graph> {
    let mut out = Vec::new();
    let mut unknown_vertex = Graph::default();
    unknown_vertex.nodes.insert(4, plain(4, "zz"));
    out.push(unknown_vertex);

    let mut fan_on_a_vertex = Graph::default();
    let mut fan = plain(1, "a");
    fan.shape = Shape::HyperEdge;
    fan_on_a_vertex.nodes.insert(1, fan);
    out.push(fan_on_a_vertex);

    let mut vertex_named_as_fan = Graph::default();
    vertex_named_as_fan.nodes.insert(1, plain(1, "h"));
    out.push(vertex_named_as_fan);

    let mut base = Graph::default();
    base.nodes.insert(0, plain(0, "a"));
    base.nodes.insert(1, plain(1, "b"));
    for (id, src, tgt, edge) in [
        (
            2,
            0,
            1,
            SchemaEdge("a".into(), "b".into(), "prop".into(), None),
        ),
        (3, 1, 0, prop()),
        (4, 0, 1, item()),
        (
            5,
            0,
            0,
            SchemaEdge(
                "a".into(),
                "a".into(),
                "hyper_label".into(),
                Some("l".into()),
            ),
        ),
    ] {
        let mut graph = base.clone();
        graph.edges.insert(
            id,
            Edge {
                src,
                tgt,
                edge,
                position: None,
            },
        );
        out.push(graph);
    }
    // An unknown anchor on node 1 and an unknown edge: nodes come first.
    let mut both = base;
    both.nodes.insert(1, plain(1, "zz"));
    both.edges.insert(
        0,
        Edge {
            src: 0,
            tgt: 1,
            edge: SchemaEdge("a".into(), "b".into(), "other".into(), None),
            position: None,
        },
    );
    out.push(both);
    out
}

/// The text of a JSON value as the reference's reader holds it: members
/// and entries in order, strings by [`string_literal`], numbers as written.
#[must_use]
pub fn json_text(value: &Json) -> String {
    match value {
        Json::Null => "null".to_owned(),
        Json::Bool(b) => b.to_string(),
        Json::Number(text) => text.clone(),
        Json::String(s) => string_literal(s),
        Json::Array(items) => {
            let items: Vec<String> = items.iter().map(json_text).collect();
            format!("[{}]", items.join(","))
        }
        Json::Object(members) => {
            let members: Vec<String> = members
                .iter()
                .map(|(k, v)| format!("{}:{}", string_literal(k), json_text(v)))
                .collect();
            format!("{{{}}}", members.join(","))
        }
    }
}

/// The values a mutation puts in place of a member or entry: one of each
/// JSON kind, each number class at its bounds, and the strings and
/// one-member objects the vocabulary gives meaning to.
pub const REPLACEMENTS: &[&str] = &[
    "null",
    "true",
    "0",
    "-1",
    "-0",
    "1.5",
    "1e2",
    "255",
    "256",
    "4294967296",
    "9223372036854775808",
    "18446744073709551616",
    "-9223372036854775809",
    "\"s\"",
    "\"Null\"",
    "\"Absent\"",
    "\"NaN:0x7ff8000000000000\"",
    "[]",
    "[0]",
    "{}",
    "{\"Int\":1}",
    "{\"Null\":null}",
    "{\"Present\":\"Null\"}",
    "{\"kind\":\"xml_element\"}",
];

/// A step from a JSON value to one of its members or entries, by index.
#[derive(Clone, Copy, Debug)]
enum Step {
    Member(usize),
    Entry(usize),
}

fn paths(value: &Json, prefix: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    match value {
        Json::Object(members) => {
            for (i, (_, item)) in members.iter().enumerate() {
                prefix.push(Step::Member(i));
                out.push(prefix.clone());
                paths(item, prefix, out);
                prefix.pop();
            }
        }
        Json::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                prefix.push(Step::Entry(i));
                out.push(prefix.clone());
                paths(item, prefix, out);
                prefix.pop();
            }
        }
        _ => {}
    }
}

/// `value` with `edit` applied to the parent of `path`'s last step, given
/// that step.
fn edit_at(value: &Json, path: &[Step], edit: &dyn Fn(&mut Json, Step)) -> Json {
    let mut out = value.clone();
    let mut at = &mut out;
    for step in &path[..path.len() - 1] {
        at = match (at, step) {
            (Json::Object(members), Step::Member(i)) => &mut members[*i].1,
            (Json::Array(items), Step::Entry(i)) => &mut items[*i],
            (other, _) => other,
        };
    }
    edit(at, path[path.len() - 1]);
    out
}

/// Every single mutation of `text`, a JSON text.
///
/// A mutation has each member or entry
/// replaced by each of [`REPLACEMENTS`], each member removed, each entry
/// listed twice, and each object given a member `~` (after every name of
/// the vocabulary) and a member `A` (before every one).
#[must_use]
pub fn mutations(text: &str) -> Vec<String> {
    let Some(root) = json::parse(text) else {
        return Vec::new();
    };
    let replacements: Vec<Json> = REPLACEMENTS.iter().filter_map(|r| json::parse(r)).collect();
    let mut all = Vec::new();
    paths(&root, &mut Vec::new(), &mut all);
    let mut out = Vec::new();
    for path in &all {
        for replacement in &replacements {
            out.push(json_text(&edit_at(
                &root,
                path,
                &|parent, step| match (parent, step) {
                    (Json::Object(members), Step::Member(i)) => {
                        members[i].1 = replacement.clone();
                    }
                    (Json::Array(items), Step::Entry(i)) => items[i] = replacement.clone(),
                    _ => {}
                },
            )));
        }
        out.push(json_text(&edit_at(
            &root,
            path,
            &|parent, step| match (parent, step) {
                (Json::Object(members), Step::Member(i)) => {
                    members.remove(i);
                }
                (Json::Array(items), Step::Entry(i)) => {
                    let again = items[i].clone();
                    items.insert(i, again);
                }
                _ => {}
            },
        )));
    }
    let mut objects: Vec<Vec<Step>> = Vec::new();
    if matches!(root, Json::Object(_)) {
        objects.push(Vec::new());
    }
    objects.extend(
        all.iter()
            .filter(|path| matches!(at_path(&root, path), Some(Json::Object(_))))
            .cloned(),
    );
    for path in objects {
        for name in ["~", "A"] {
            let target = if path.is_empty() {
                let mut out = root.clone();
                if let Json::Object(members) = &mut out {
                    members.push((name.to_owned(), Json::Null));
                }
                out
            } else {
                edit_at(&root, &path, &|parent, step| {
                    let child = match (parent, step) {
                        (Json::Object(members), Step::Member(i)) => &mut members[i].1,
                        (Json::Array(items), Step::Entry(i)) => &mut items[i],
                        _ => return,
                    };
                    if let Json::Object(members) = child {
                        members.push((name.to_owned(), Json::Null));
                    }
                })
            };
            out.push(json_text(&target));
        }
    }
    out
}

/// The member or entry `path` leads to in `value`.
fn at_path<'a>(value: &'a Json, path: &[Step]) -> Option<&'a Json> {
    path.iter().try_fold(value, |at, step| match (at, step) {
        (Json::Object(members), Step::Member(i)) => members.get(*i).map(|(_, v)| v),
        (Json::Array(items), Step::Entry(i)) => items.get(*i),
        _ => None,
    })
}

/// The count of [`mutations`] of `text`, by its closed form.
///
/// A text with
/// `p` members and entries, `o` of them objects, and an object at the top,
/// has `p · (r + 1) + 2 · (o + 1)` mutations, `r` the count of
/// [`REPLACEMENTS`].
#[must_use]
pub fn mutations_count(text: &str) -> usize {
    fn count(value: &Json) -> (usize, usize) {
        let children: Vec<&Json> = match value {
            Json::Object(members) => members.iter().map(|(_, v)| v).collect(),
            Json::Array(items) => items.iter().collect(),
            _ => Vec::new(),
        };
        children.into_iter().fold((0, 0), |(p, o), child| {
            let (cp, co) = count(child);
            (
                p + 1 + cp,
                o + usize::from(matches!(child, Json::Object(_))) + co,
            )
        })
    }
    let Some(root) = json::parse(text) else {
        return 0;
    };
    let (p, o) = count(&root);
    let top = usize::from(matches!(root, Json::Object(_)));
    p * (REPLACEMENTS.len() + 1) + 2 * (o + top)
}

/// The JSON-level documents of the scope.
///
/// They are texts that are not one JSON
/// text, texts naming a member twice (at the top and nested, before and
/// after a nested object), numbers out of range, a byte order mark, and
/// whitespace around tokens.
pub const JSON_LEVEL: &[&str] = &[
    "",
    "{",
    "{\"nodes\":[],\"edges\":[]} x",
    "{\"nodes\":[],\"edges\":[],}",
    "{'nodes':[],'edges':[]}",
    "{\"nodes\":[],\"edges\":[],\"nodes\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{\"k\":\"Null\",\"k\":\"Null\"}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"id\":1}],\"edges\":[],\"edges\":[]}",
    "{\"edges\":[],\"edges\":[{\"a\":1,\"a\":2}]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":1e400}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":-1e309}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":1e-400}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":123456789012345678901234567890}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":-0}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Int\":-9223372036854775808}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":\"NaN:0x7FF0000000000001\"}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Float\":\"NaN:0x0000000000000001\"}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Str\":\"\\ud834\\udd1e\\u00e9\\/\"}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Str\":\"\\ud834\"}}}],\"edges\":[]}",
    "{\"nodes\":[{\"id\":0,\"anchor\":\"a\",\"extra_fields\":{},\"value\":{\"Present\":{\"Decimal\":{}}}}],\"edges\":[]}",
    "\u{feff}{\"nodes\":[],\"edges\":[]}",
    " \t\r\n{ \"edges\" : [ ] ,\n\"nodes\":[]}\n",
    "[]",
    "null",
];

/// The documents of the reading scope.
///
/// They are [`JSON_LEVEL`], the canonical text
/// of every graph of [`graphs`] and [`graphs_outside_the_schema`], and
/// every mutation of the canonical texts of the first `mutated` graphs of
/// [`graphs`] past the empty one and the one at the id bounds.
#[must_use]
pub fn documents(mutated: usize) -> Vec<String> {
    let mut out: Vec<String> = JSON_LEVEL.iter().map(|s| (*s).to_owned()).collect();
    let graphs = graphs();
    out.extend(graphs.iter().map(canonical_text));
    out.extend(graphs_outside_the_schema().iter().map(canonical_text));
    for graph in graphs.iter().skip(2).take(mutated) {
        out.extend(mutations(&canonical_text(graph)));
    }
    out
}

/// The count of [`values`]: six booleans and integers, the floats, the
/// strings, and fifteen values of the other variants.
#[must_use]
pub const fn values_count() -> usize {
    6 + FINITE_FLOATS.len() + NON_FINITE_FLOATS.len() + STRINGS.len() + 15
}

/// The count of [`graphs`]: the empty graph, the one at the id bounds, and
/// one per value.
#[must_use]
pub const fn graphs_count() -> usize {
    2 + values_count()
}

/// The count of [`documents`], each mutated text counted by
/// [`mutations_count`].
#[must_use]
pub fn documents_count(mutated: usize) -> usize {
    let graphs = graphs();
    JSON_LEVEL.len()
        + graphs_count()
        + graphs_outside_the_schema().len()
        + graphs
            .iter()
            .skip(2)
            .take(mutated)
            .map(|graph| mutations_count(&canonical_text(graph)))
            .sum::<usize>()
}
