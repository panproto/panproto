//! The CDDL reader and writer against the cddl reference.
//!
//! Each document of the reference scope is read through production and
//! through the reference; the outcome (the refusal's rule and class, or the
//! schema's vertices, ordered out-edges, constraints and entries) must be
//! the same, and each accepted document must write as the reference's
//! canonical text and read back as the same schema.

#![cfg(feature = "tree-sitter")]

use panproto_io::data_schema::cddl::{
    CddlError, CddlErrorKind, Lexical, NotRead, read_cddl, write_cddl,
};
use panproto_reference::enumerate::cddl::{
    GENERICS, GROUPS, MAPS, TRAILERS, TYPES, document_count, documents,
};
use panproto_reference::pages::cddl::{Class, Reading, canonical_text, read};
use panproto_schema::Schema;
use proptest::prelude::*;

/// Production's schema in the reference's form.
fn production_reading(schema: &Schema) -> Reading {
    let mut out = Reading::default();
    for (id, vertex) in &schema.vertices {
        out.vertices.insert(id.to_string(), vertex.kind.to_string());
        let edges: Vec<_> = schema
            .outgoing_edges(id)
            .iter()
            .map(|e| {
                (
                    e.kind.to_string(),
                    e.tgt.to_string(),
                    e.name.as_ref().map(ToString::to_string),
                )
            })
            .collect();
        if !edges.is_empty() {
            out.edges.insert(id.to_string(), edges);
        }
    }
    for (id, constraints) in &schema.constraints {
        if constraints.is_empty() {
            continue;
        }
        out.constraints.insert(
            id.to_string(),
            constraints
                .iter()
                .map(|c| (c.sort.to_string(), c.value.clone()))
                .collect(),
        );
    }
    out.entries = schema.entries.iter().map(ToString::to_string).collect();
    out
}

/// The reference's class of a production refusal, or `None` for a
/// refusal the page has no class for.
const fn class(error: &CddlError) -> Option<Class> {
    Some(match &error.kind {
        CddlErrorKind::NotRead(n) => Class::NotRead(match n {
            NotRead::UpperCase => "upper-case",
            NotRead::TagNumberBase => "tag-number-base",
            NotRead::EmptyGroupChoice => "empty-group-choice",
            _ => return None,
        }),
        CddlErrorKind::Lexical(l) => Class::Lexical(match l {
            Lexical::Number => "number",
            Lexical::Text => "text",
            Lexical::Bytes => "bytes",
            Lexical::Space => "space",
            Lexical::Tag => "tag",
            Lexical::Generic => "generic",
            Lexical::Cut => "cut",
            _ => return None,
        }),
        CddlErrorKind::Syntax(_) => Class::Syntax,
        CddlErrorKind::NoRule => Class::NoRule,
        CddlErrorKind::ControlOperator(_) => Class::ControlOperator,
        CddlErrorKind::Undefined(_) => Class::Undefined,
        CddlErrorKind::Redefined(_) => Class::Redefined,
        CddlErrorKind::Prelude(_) => Class::Prelude,
        CddlErrorKind::Extension(_) => Class::Extension,
        CddlErrorKind::Arity { .. } => Class::Arity,
        CddlErrorKind::GroupAsType => Class::GroupAsType,
        CddlErrorKind::Nesting => Class::Nesting,
        _ => return None,
    })
}

/// Whether production and the reference agree on one document, and
/// whether it was accepted; the message names the first difference.
fn agree(text: &str) -> Result<bool, String> {
    match (read_cddl(text.as_bytes()), read(text)) {
        (Err(p), Err(r)) => {
            let Some(c) = class(&p) else {
                return Err(format!("{text}\nproduction {p}"));
            };
            let same_rule = matches!(c, Class::Syntax | Class::NotRead(_)) || p.rule == r.rule;
            if c == r.class && same_rule {
                Ok(false)
            } else {
                Err(format!("{text}\nproduction {p}\nreference {r:?}"))
            }
        }
        (Ok(p), Ok(r)) => {
            let ours = production_reading(&p.schema);
            if ours != r {
                return Err(format!("{text}\nproduction {ours:#?}\nreference {r:#?}"));
            }
            let written = write_cddl(&p.schema).map_err(|e| format!("{text}\n{e}"))?;
            let expected = canonical_text(text).unwrap_or_default();
            if written != expected {
                return Err(format!("{text}\nwrote {written}\nexpected {expected}"));
            }
            let again = read_cddl(written.as_bytes()).map_err(|e| format!("{written}\n{e}"))?;
            if production_reading(&again.schema) != r {
                return Err(format!("{written}\nreads back as another schema"));
            }
            Ok(true)
        }
        (p, r) => Err(format!(
            "{text}\nproduction {}\nreference {}",
            p.map_or_else(|e| e.to_string(), |_| "reads".to_owned()),
            r.map_or_else(|e| format!("{e:?}"), |_| "reads".to_owned())
        )),
    }
}

#[test]
fn cddl_reading_and_canonical_writing_match_the_reference_on_every_bounded_document() {
    let mut accepted = 0;
    let mut total = 0;
    let mut failures = Vec::new();
    for text in documents() {
        total += 1;
        match agree(&text) {
            Ok(true) => accepted += 1,
            Ok(false) => {}
            Err(message) => failures.push(message),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {total} documents differ; the first:\n{}",
        failures.len(),
        failures[0]
    );
    assert_eq!(total, document_count());
    assert!(accepted > 0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn randomized_cddl_documents_read_and_write_as_the_reference(
        picks in proptest::collection::vec(0usize..16, 5),
        text in "[a-z0-9 \"\\\\u{}\u{e9}\t]{0,8}",
        bytes in "[0-9a-fA-F =;\n\\\\']{0,8}",
        comment in "[a-z \t\u{7f}\u{e9}]{0,6}",
    ) {
        let doc = format!(
            "{}{}{}{}{}t = \"{text}\" / h'{bytes}' ; {comment}\n",
            TYPES[picks[0] % TYPES.len()],
            MAPS[picks[1] % MAPS.len()],
            GROUPS[picks[2] % GROUPS.len()],
            GENERICS[picks[3] % GENERICS.len()],
            TRAILERS[picks[4] % TRAILERS.len()],
        );
        if let Err(message) = agree(&doc) {
            prop_assert!(false, "{}", message);
        }
    }
}
