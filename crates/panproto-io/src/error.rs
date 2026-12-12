//! Error types for instance parse and emit operations.

use panproto_inst::{RowId, ValueFidelityError, ValueSite};
use serde::{Deserialize, Serialize};

/// Why a value cannot be represented by an output format.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum EmitValueReason {
    /// The format has no representation for this value type.
    #[error("the value is not representable")]
    NotRepresentable,
    /// The format cannot represent a non-finite floating-point value.
    #[error("the format cannot represent a non-finite number")]
    NonFinite,
    /// The format has no null representation at this site.
    #[error("the format cannot represent null")]
    NullNotRepresentable,
    /// The format has no representation for an absent value at this site.
    #[error("the format cannot represent absence")]
    AbsentNotRepresentable,
    /// Writing the value would exceed a configured resource allowance.
    #[error("{0}")]
    LimitExceeded(LimitExceeded),
}

/// A bounded output resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    /// Bytes emitted by one operation.
    OutputBytes,
}

impl std::fmt::Display for Resource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutputBytes => f.write_str("output bytes"),
        }
    }
}

/// A bounded emit resource ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[error("{resource} limit exceeded: the configured bound is {limit}")]
pub struct LimitExceeded {
    /// Which allowance ran out.
    pub resource: Resource,
    /// The configured upper bound.
    pub limit: u64,
}

#[cfg(test)]
mod emit_value_error_tests {
    use super::{LimitExceeded, Resource};

    /// Resource names are part of the typed limit error's public diagnostic:
    /// keep both the resource label and its placement in the complete error.
    #[test]
    fn output_byte_limit_has_a_stable_diagnostic() {
        assert_eq!(Resource::OutputBytes.to_string(), "output bytes");
        assert_eq!(
            LimitExceeded {
                resource: Resource::OutputBytes,
                limit: 67_108_864,
            }
            .to_string(),
            "output bytes limit exceeded: the configured bound is 67108864"
        );
    }
}

/// A value that cannot be emitted without losing its meaning.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[error("{value_type} at {site} cannot be emitted as {format}: {reason}")]
pub struct EmitValueError {
    /// The schema vertex and source offset, when known.
    pub site: ValueSite,
    /// The stable [`panproto_inst::Value::type_name`] of the value.
    pub value_type: String,
    /// The destination format.
    pub format: String,
    /// Why that format cannot carry the value.
    pub reason: EmitValueReason,
}

impl EmitValueError {
    /// Describe why `value_type` cannot be written at `site` in `format`.
    #[must_use]
    pub fn new(
        site: ValueSite,
        value_type: impl Into<String>,
        format: impl Into<String>,
        reason: EmitValueReason,
    ) -> Self {
        Self {
            site,
            value_type: value_type.into(),
            format: format.into(),
            reason,
        }
    }
}

/// Errors that can occur when parsing raw format bytes into an instance.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ParseInstanceError {
    /// The input bytes could not be parsed as the expected format.
    #[error("parse error for protocol '{protocol}': {message}")]
    Parse {
        /// The protocol that was being parsed.
        protocol: String,
        /// A human-readable description of the parse failure.
        message: String,
    },

    /// Parsing exceeded a fixed resource allowance.
    #[error(
        "resource limit exceeded for protocol '{protocol}' at byte {byte_offset:?}: {resource} is bounded at {bound}"
    )]
    LimitExceeded {
        /// The protocol that was being parsed.
        protocol: String,
        /// Stable name of the bounded resource.
        resource: String,
        /// The inclusive resource bound.
        bound: u64,
        /// Zero-based offset of the construct that exceeded the bound.
        byte_offset: Option<u64>,
    },

    /// The input requests a feature that this parser deliberately does not
    /// evaluate.
    #[error("unsupported feature for protocol '{protocol}' at byte {byte_offset:?}: {feature}")]
    UnsupportedFeature {
        /// The protocol that was being parsed.
        protocol: String,
        /// Stable description of the unsupported construct.
        feature: String,
        /// Zero-based offset of the unsupported construct.
        byte_offset: Option<u64>,
    },

    /// One JSON object or one XML start tag names the same member twice.
    ///
    /// Names are compared after unescaping, and XML attribute names by their
    /// expanded name, so `name` is the decoded name (an XML attribute in a
    /// namespace is written `{uri}local`). The offset is that of the second
    /// occurrence's name token, counted from byte 0 of the input.
    #[error("duplicate member {name:?} for protocol '{protocol}' at byte {byte_offset:?}")]
    DuplicateMember {
        /// The protocol that was being parsed.
        protocol: String,
        /// The decoded member name.
        name: String,
        /// Zero-based offset of the second occurrence's name token.
        byte_offset: Option<u64>,
    },

    /// A value at a union names no arm of it: its discriminant is one no
    /// arm is tagged with and the union has no untagged arm, or it carries
    /// no discriminant at all, as a value that is not an object never
    /// does.
    #[error(
        "no arm of union '{union}' reads the value at byte {byte_offset:?} for protocol '{protocol}' (discriminant {found:?})"
    )]
    NoUnionVariant {
        /// The protocol that was being parsed.
        protocol: String,
        /// The union vertex.
        union: String,
        /// The value's discriminant, absent when it carries none.
        found: Option<String>,
        /// Zero-based offset of the value.
        byte_offset: Option<u64>,
    },

    /// The parsed data does not conform to the provided schema.
    #[error("schema mismatch for protocol '{protocol}': {message}")]
    SchemaMismatch {
        /// The protocol that was being parsed.
        protocol: String,
        /// A human-readable description of the mismatch.
        message: String,
    },

    /// The requested representation (`WType` or `Functor`) is not supported
    /// by this protocol's instance theory.
    #[error(
        "protocol '{protocol}' does not support {requested:?} representation (native: {native:?})"
    )]
    UnsupportedRepresentation {
        /// The protocol name.
        protocol: String,
        /// The representation that was requested.
        requested: super::NativeRepr,
        /// The protocol's native representation.
        native: super::NativeRepr,
    },

    /// The protocol is not registered in the registry.
    #[error("unknown protocol: '{0}'")]
    UnknownProtocol(String),

    /// An I/O error occurred while reading the input.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON parsing failed.
    #[error("JSON parse error: {0}")]
    Json(String),

    /// One or more scalar lexemes cannot be held exactly by their declared kinds.
    #[error("value fidelity errors: {0:?}")]
    Fidelity(Vec<ValueFidelityError>),

    /// A YAML tag was attached to a mapping or sequence whose tag semantics
    /// the instance model cannot represent.
    #[error(
        "protocol '{protocol}' cannot represent YAML tag {tag:?} on {container_kind} at byte {byte_offset:?}"
    )]
    UnsupportedTaggedContainer {
        /// The protocol that was being parsed.
        protocol: String,
        /// The source tag spelling.
        tag: String,
        /// The tagged YAML container kind.
        container_kind: String,
        /// Zero-based byte offset of the tag, when recorded by the CST.
        byte_offset: Option<u64>,
    },

    /// An edge-list document the protocol's reader refuses.
    #[error("protocol '{protocol}' refuses the edge list: {error}")]
    EdgeList {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::edgelist::EdgeListReadError,
    },

    /// A node-link JSON document the protocol's reader refuses after
    /// reading it as JSON.
    #[error("protocol '{protocol}' refuses the node-link document: {error}")]
    NodeLink {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::nodelink::NodeLinkReadError,
    },

    /// A binary BSON document the decoder refuses, with the byte offset at
    /// fault.
    #[error("protocol '{protocol}' refuses the BSON document at {error}")]
    Bson {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::data_schema::bson::BsonDecodeError,
    },

    /// An RDF document the protocol's reader refuses, with the byte offset
    /// of the token at fault.
    #[error("protocol '{protocol}' refuses the document {error}")]
    Rdf {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::rdf::RdfReadError,
    },

    /// The syntactic source parsed, and resolving it into its semantic
    /// shape failed with this typed error.
    #[error("resolution error: {0}")]
    Resolution(#[from] Box<crate::resolution::ResolveError>),
}

/// Errors that can occur when emitting an instance to raw format bytes.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EmitInstanceError {
    /// The instance could not be serialized to the target format.
    #[error("emit error for protocol '{protocol}': {message}")]
    Emit {
        /// The protocol that was being emitted.
        protocol: String,
        /// A human-readable description of the emit failure.
        message: String,
    },

    /// The requested representation (`WType` or `Functor`) is not supported
    /// by this protocol's instance theory.
    #[error(
        "protocol '{protocol}' does not support {requested:?} representation (native: {native:?})"
    )]
    UnsupportedRepresentation {
        /// The protocol name.
        protocol: String,
        /// The representation that was requested.
        requested: super::NativeRepr,
        /// The protocol's native representation.
        native: super::NativeRepr,
    },

    /// The protocol is not registered in the registry.
    #[error("unknown protocol: '{0}'")]
    UnknownProtocol(String),

    /// An I/O error occurred while writing the output.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization failed.
    #[error("JSON emit error: {0}")]
    Json(String),

    /// A value has no faithful representation in the output format.
    #[error(transparent)]
    Value(#[from] EmitValueError),

    /// A format-preserving writer cannot express a structural edit using the
    /// source document's fixed CST or byte layout.
    #[error("{format} format-preserving emission cannot represent structural edit: {detail}")]
    UnsupportedStructuralEdit {
        /// The output format whose preserved layout cannot carry the edit.
        format: String,
        /// The first unsupported structural difference found.
        detail: String,
    },

    /// A table emitter encountered a chase placeholder, which has no literal form.
    #[error("labeled null at row {row:?}, column {column:?} cannot be emitted")]
    LabeledNull {
        /// The row containing the placeholder.
        row: RowId,
        /// The column containing the placeholder.
        column: String,
    },

    /// A graph the protocol's edge-list writer refuses, with the node at
    /// fault.
    #[error("protocol '{protocol}' cannot write the graph: {error}")]
    EdgeList {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::edgelist::EdgeListWriteError,
    },

    /// A graph the node-link writer refuses because it is not a graph of
    /// the schema.
    #[error("protocol '{protocol}' cannot write the graph: {error}")]
    NodeLink {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::nodelink::NodeLinkSchemaFault,
    },

    /// An instance the BSON tree encoding refuses, with the node at fault.
    #[error("protocol '{protocol}' cannot write the instance: {error}")]
    BsonInstance {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::data_schema::bson::BsonInstanceError,
    },

    /// A document the binary BSON writer refuses, with the path at fault.
    #[error("protocol '{protocol}' cannot write the document: {error}")]
    BsonWrite {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::data_schema::bson::BsonWriteError,
    },

    /// A graph the protocol's RDF writer refuses, with the node at fault.
    #[error("protocol '{protocol}' cannot write the graph: {error}")]
    Rdf {
        /// The protocol name.
        protocol: String,
        /// The refusal.
        error: crate::rdf::RdfWriteError,
    },

    /// Putting the semantic instance back to its syntactic source failed
    /// with this typed error.
    #[error("resolution error: {0}")]
    Resolution(#[from] Box<crate::resolution::ResolveError>),
}

/// Errors that can occur when constructing a [`UnifiedCodec`](super::unified_codec::UnifiedCodec).
///
/// Returned by `UnifiedCodec::new` and the format-specific convenience
/// constructors (`json`, `xml`, `yaml`, `toml`, `csv`, `tsv`) when the
/// requested tree-sitter grammar is not available at runtime or when
/// the grammar's parser-init machinery rejects it.
#[cfg(feature = "tree-sitter")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum UnifiedCodecError {
    /// The tree-sitter grammar for the requested format is not compiled in.
    ///
    /// Enable the corresponding `panproto-grammars/lang-<format>` feature
    /// (transitively via `panproto-io/tree-sitter`) to make the codec
    /// available.
    #[error(
        "tree-sitter grammar '{format}' not available; \
         enable panproto-grammars/lang-{format}"
    )]
    MissingGrammar {
        /// Grammar / format name (`json`, `xml`, `yaml`, `toml`, `csv`, `tsv`).
        format: String,
    },

    /// The grammar is compiled in but its parser failed to initialize.
    ///
    /// Typical causes: malformed bundled `node-types.json`, a `tags.scm`
    /// query that fails to compile against the grammar, or a tree-sitter
    /// version mismatch between the compiled grammar and the runtime.
    #[error("failed to initialize grammar '{format}': {source}")]
    ParserInit {
        /// Grammar / format name.
        format: String,
        /// Underlying parse-error from `LanguageParser::from_language`.
        #[source]
        source: Box<panproto_parse::error::ParseError>,
    },

    /// The fixed schema a codec reads its text under could not be built.
    #[error("failed to build the {format} table schema: {source}")]
    SchemaInit {
        /// Grammar / format name.
        format: String,
        /// The schema builder's refusal.
        #[source]
        source: Box<panproto_schema::SchemaError>,
    },
}

#[cfg(all(test, feature = "tree-sitter"))]
mod unified_codec_error_tests {
    use super::UnifiedCodecError;

    #[test]
    fn missing_grammar_message_names_format_and_feature() {
        let err = UnifiedCodecError::MissingGrammar {
            format: "json".into(),
        };
        let msg = err.to_string();
        assert!(msg.contains("json"), "format name in message: {msg:?}");
        assert!(
            msg.contains("panproto-grammars/lang-json"),
            "feature hint in message: {msg:?}"
        );
    }

    #[test]
    fn parser_init_carries_source_chain() {
        use std::error::Error as _;
        let inner = panproto_parse::error::ParseError::TheoryExtraction {
            reason: "synthetic test".to_owned(),
        };
        let err = UnifiedCodecError::ParserInit {
            format: "yaml".into(),
            source: Box::new(inner),
        };
        let msg = err.to_string();
        assert!(msg.contains("yaml"), "format name in message: {msg:?}");
        assert!(err.source().is_some(), "source chain must be exposed");
    }
}
