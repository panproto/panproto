//! Turtle (W3C Recommendation RDF 1.1 Turtle, 25 February 2014).
//!
//! # Reading
//!
//! The reader parses the document with the tree-sitter Turtle grammar and
//! walks the tree in document order. Directives update the base IRI and the
//! prefix table from the point they appear; a relative IRI reference is
//! resolved against the base IRI in force by
//! [`resolve_uri_reference`](crate::resolution::resolve_uri_reference)
//! (RFC 3986 Sec 5.2), the resolver every route shares, and a prefixed name is its prefix's IRI followed by its local
//! name with the local name's `\` escapes removed (a `%` escape is kept as
//! written). A document read with no base IRI refuses every relative
//! reference with `RelativeIri`.
//!
//! A blank node written with a label keeps the label. Each blank node the
//! document writes without one (`[]`, a blank node property list, and each
//! cell of a collection) gets a fresh label: `b` followed by a decimal
//! counter starting at 0 and incremented on every allocation, skipping any
//! label the document writes, so no fresh label names a labelled node.
//! Labels are allocated in document order: a blank node property list's at
//! its `[`, and a collection's cells all at its `(`, first to last.
//!
//! Triples are listed in the order the walk completes them: an object's
//! own triples (those of a blank node property list or a collection)
//! before the triple that has it as object, a subject's own triples before
//! the subject's first predicate, and a collection's triples cell by cell,
//! each element's own triples then the cell's `rdf:first` and `rdf:rest`
//! triples. An integer, decimal, double or boolean keeps its token as its
//! lexical form, with the datatype `xsd:integer`, `xsd:decimal`,
//! `xsd:double` or `xsd:boolean`.
//!
//! Beyond the grammar, the reader refuses an undefined prefix
//! (`UndefinedPrefix`), a graph block of `TriG` (`NotInFormat`), an IRI whose
//! escapes decode to a character `IRIREF` excludes, and a numeric escape
//! that names a surrogate; and, as the N-Triples reader does, a raw U+0000
//! or U+007F, which the grammar cannot read inside a string.
//!
//! # Canonical output
//!
//! [`write`](fn@write) prints triples as canonical Turtle: no directives; the subjects
//! in ascending code point order of their N-Triples text, each written once
//! and followed by its predicates in ascending order, separated by ` ;`,
//! a line feed and four spaces; each predicate followed by its objects in
//! ascending order, separated by `, `; the subject's block ended by ` .`
//! and a line feed. Terms are written as canonical N-Triples writes them,
//! so canonical Turtle reads back as the same triples with or without a
//! base IRI.

use std::collections::BTreeMap;

use super::ntriples::push_term;
use super::{Term, Triple};

#[cfg(feature = "tree-sitter")]
pub use reader::{TermOccurrences, TokenKind, TokenOccurrence, TurtleCodec, TurtleComplement};

/// `rdf:type`, which the keyword `a` names.
pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
/// `rdf:first`.
pub const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
/// `rdf:rest`.
pub const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
/// `rdf:nil`, the empty collection.
pub const RDF_NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
/// `xsd:integer`, the datatype of an integer token.
pub const XSD_INTEGER: &str = "http://www.w3.org/2001/XMLSchema#integer";
/// `xsd:decimal`, the datatype of a decimal token.
pub const XSD_DECIMAL: &str = "http://www.w3.org/2001/XMLSchema#decimal";
/// `xsd:double`, the datatype of a double token.
pub const XSD_DOUBLE: &str = "http://www.w3.org/2001/XMLSchema#double";
/// `xsd:boolean`, the datatype of `true` and `false`.
pub const XSD_BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";

/// A base IRI that is not an absolute IRI.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the base IRI {base:?} is not an absolute IRI")]
pub struct InvalidBaseIri {
    /// The base IRI given.
    pub base: String,
}

/// The text of `term` as canonical N-Triples writes it.
fn term_text(term: &Term) -> String {
    let mut out = String::new();
    push_term(&mut out, term);
    out
}

/// The canonical Turtle document of `triples`, each written once.
#[must_use]
pub fn write(triples: &[Triple]) -> String {
    let mut subjects: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    for triple in triples {
        let objects = subjects
            .entry(term_text(&triple.subject))
            .or_default()
            .entry(format!("<{}>", triple.predicate))
            .or_default();
        let object = term_text(&triple.object);
        if !objects.contains(&object) {
            objects.push(object);
        }
    }
    let mut out = String::new();
    for (subject, predicates) in subjects {
        out.push_str(&subject);
        for (i, (predicate, mut objects)) in predicates.into_iter().enumerate() {
            out.push_str(if i == 0 { " " } else { " ;\n    " });
            out.push_str(&predicate);
            objects.sort_unstable();
            for (j, object) in objects.iter().enumerate() {
                out.push_str(if j == 0 { " " } else { ", " });
                out.push_str(object);
            }
        }
        out.push_str(" .\n");
    }
    out
}

/// Decode a `PN_LOCAL`: each `PN_LOCAL_ESC` (`\` and one of
/// `_~.-!$&'()*+,;=/?#@%`) is replaced by its character, and every other
/// character, a `%` escape included, is kept.
#[must_use]
pub fn decode_local(local: &str) -> String {
    let mut out = String::with_capacity(local.len());
    let mut chars = local.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(feature = "tree-sitter")]
pub(super) mod reader;
