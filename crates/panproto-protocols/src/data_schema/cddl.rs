//! CDDL (RFC 8610) protocol definition.
//!
//! Uses Group A theory: constrained multigraph + W-type.
//!
//! A `cddl` schema is read from CDDL text by `panproto_io::data_schema::cddl`
//! through the bundled tree-sitter CDDL grammar; this crate does not parse
//! CDDL, and its schema dispatches refuse the protocol and name that reader.
//! The constants here name what such a schema holds: each rule is a vertex
//! named by the rule, every other type or group a vertex whose kind is one of
//! [`KINDS`](crate::data_schema::cddl::KINDS) or a prelude type of
//! [`PRELUDE`](crate::data_schema::cddl::PRELUDE), joined by the edges of
//! [`EDGES`](crate::data_schema::cddl::EDGES) and annotated by the
//! constraints of [`SORTS`](crate::data_schema::cddl::SORTS).

use std::collections::HashMap;
use std::hash::BuildHasher;

use panproto_gat::Theory;
use panproto_schema::{EdgeRule, Protocol};

use crate::theories;

/// The edition of CDDL a `cddl` schema is read under: RFC 8610 with the
/// grammar as RFC 9682 updates it and the control operators RFC 9165 adds.
pub const EDITION: &str = "RFC 8610, RFC 9165, RFC 9682";

/// The types of the standard prelude (RFC 8610 Appendix D), each a vertex
/// kind of its own.
pub const PRELUDE: &[&str] = &[
    "any",
    "uint",
    "nint",
    "int",
    "bstr",
    "bytes",
    "tstr",
    "text",
    "tdate",
    "time",
    "number",
    "biguint",
    "bignint",
    "bigint",
    "integer",
    "unsigned",
    "decfrac",
    "bigfloat",
    "eb64url",
    "eb64legacy",
    "eb16",
    "encoded-cbor",
    "uri",
    "b64url",
    "b64legacy",
    "regexp",
    "mime-message",
    "cbor-any",
    "float16",
    "float32",
    "float64",
    "float16-32",
    "float32-64",
    "float",
    "false",
    "true",
    "bool",
    "nil",
    "null",
    "undefined",
];

/// The control operators of RFC 8610 (Section 3.8) and RFC 9165, as
/// written, with their point.
pub const CONTROL_OPERATORS: &[&str] = &[
    ".size", ".bits", ".regexp", ".cbor", ".cborseq", ".within", ".and", ".lt", ".le", ".gt",
    ".ge", ".eq", ".ne", ".default", ".plus", ".cat", ".det", ".abnf", ".abnfb", ".feature",
];

/// A map (`{ group }`).
pub const MAP: &str = "map";
/// An array (`[ group ]`).
pub const ARRAY: &str = "array";
/// A group: a group rule, a parenthesised group, or one alternative of a
/// group choice.
pub const GROUP: &str = "group";
/// A type choice (`a / b`), or a rule that names another rule.
pub const CHOICE: &str = "choice";
/// A group entry: its occurrence, key and value.
pub const ENTRY: &str = "entry";
/// A literal value (a number, a text string or a byte string) used as a
/// type.
pub const VALUE: &str = "value";
/// A range (`a..b`, `a...b`).
pub const RANGE: &str = "range";
/// A type with a control operator (`tstr .size 3`).
pub const CONTROL: &str = "control";
/// A tagged data item (`#6.32(tstr)`).
pub const TAGGED: &str = "tagged";
/// A major type, with its additional information or simple value (`#7.25`,
/// `#1`), or any data item (`#`).
pub const MAJOR: &str = "major";
/// An unwrapped map, array or tag (`~name`).
pub const UNWRAP: &str = "unwrap";
/// A choice built from the values of a group (`&name`, `&(group)`).
pub const CHOICE_FROM: &str = "choice-from";
/// A generic rule given its arguments (`name<int, tstr>`).
pub const GENERIC: &str = "generic";
/// A generic parameter of a rule.
pub const PARAMETER: &str = "parameter";

/// Every vertex kind other than the prelude types.
pub const KINDS: &[&str] = &[
    MAP,
    ARRAY,
    GROUP,
    CHOICE,
    ENTRY,
    VALUE,
    RANGE,
    CONTROL,
    TAGGED,
    MAJOR,
    UNWRAP,
    CHOICE_FROM,
    GENERIC,
    PARAMETER,
];

/// The edges, each with the vertex kinds it leaves; an edge leaving a rule
/// may leave a vertex of any kind.
pub const EDGES: &[(&str, &[&str])] = &[
    ("variant", &[CHOICE]),
    ("alternative", &[MAP, ARRAY, GROUP]),
    ("entry", &[MAP, ARRAY, GROUP]),
    ("key", &[ENTRY]),
    ("value", &[ENTRY]),
    ("min", &[RANGE]),
    ("max", &[RANGE]),
    ("target", &[CONTROL]),
    ("controller", &[CONTROL]),
    ("content", &[TAGGED, UNWRAP]),
    ("number", &[TAGGED, MAJOR]),
    ("group", &[CHOICE_FROM]),
    ("generic", &[GENERIC]),
    ("argument", &[GENERIC]),
    ("parameter", &[]),
];

/// The constraint sorts.
///
/// They are a value's literal text (`value`), an entry's
/// occurrence indicator, bareword or literal key and cut (`occurrence`,
/// `key`, `cut`), a range's operator (`range`), a control operator
/// (`operator`), and a major type and its number (`major`, `argument`).
pub const SORTS: &[&str] = &[
    "value",
    "occurrence",
    "key",
    "cut",
    "range",
    "operator",
    "major",
    "argument",
];

/// Returns the CDDL protocol definition.
#[must_use]
pub fn protocol() -> Protocol {
    let mut obj_kinds: Vec<String> = KINDS.iter().map(|k| (*k).to_owned()).collect();
    obj_kinds.extend(PRELUDE.iter().map(|k| (*k).to_owned()));
    let mut protocol = Protocol {
        name: "cddl".into(),
        schema_theory: "ThCddlSchema".into(),
        instance_theory: "ThCddlInstance".into(),
        edge_rules: EDGES
            .iter()
            .map(|(kind, sources)| EdgeRule {
                edge_kind: (*kind).into(),
                src_kinds: sources.iter().map(|k| (*k).to_owned()).collect(),
                tgt_kinds: vec![],
            })
            .collect(),
        obj_kinds,
        constraint_sorts: SORTS.iter().map(|s| (*s).to_owned()).collect(),
        has_order: true,
        has_coproducts: true,
        has_recursion: true,
        nominal_identity: true,
        ..Default::default()
    };
    crate::semantics::attach(&mut protocol);
    protocol
}

/// Register the component GATs for CDDL.
pub fn register_theories<S: BuildHasher>(registry: &mut HashMap<String, Theory, S>) {
    theories::register_constrained_multigraph_wtype(registry, "ThCddlSchema", "ThCddlInstance");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_def() {
        let p = protocol();
        assert_eq!(p.name, "cddl");
        assert_eq!(p.obj_kinds.len(), KINDS.len() + PRELUDE.len());
        assert_eq!(p.edge_rules.len(), EDGES.len());
    }

    #[test]
    fn register_theories_works() {
        let mut registry = HashMap::new();
        register_theories(&mut registry);
        assert!(registry.contains_key("ThCddlSchema"));
        assert!(registry.contains_key("ThCddlInstance"));
    }

    #[test]
    fn the_prelude_has_the_forty_types_of_rfc_8610() {
        assert_eq!(PRELUDE.len(), 40);
        let mut names = PRELUDE.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 40);
        assert!(names.iter().all(|n| !KINDS.contains(n)));
    }
}
