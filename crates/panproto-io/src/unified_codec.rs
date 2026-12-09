//! Unified tree-sitter-based codec for all protocols.
//!
//! The `UnifiedCodec` replaces format-specific codecs (`JsonCodec`, `XmlCodec`,
//! `TabularCodec`) with a single implementation that:
//!
//! 1. Parses raw bytes via tree-sitter to a lossless CST Schema
//! 2. Extracts a domain-level WInstance/FInstance via the CST extraction lens
//! 3. Emits bytes by injecting instance data back into the CST Schema
//!
//! Format preservation comes for free: the CST Schema stores formatting
//! as constraints (interstitials, byte positions, indentation), and
//! `emit_from_schema` reconstructs the original bytes exactly.
//!
//! ## Text routes and their declared domains
//!
//! Every YAML, TOML, CSV and TSV source must be UTF-8; any other byte
//! sequence is refused with [`ParseInstanceError::Parse`] naming the first
//! invalid byte. A leading UTF-8 byte-order mark is not part of the data:
//! [`CstComplement::byte_order_mark`] records it and the preserving emitters
//! write it back.
//!
//! The CSV route reads one fixed dialect, the RFC 4180 grammar with a header
//! record: fields separated by `,`; a field quoted with `"` may hold `,`, a
//! line break and a doubled `""` for one quote; records end in LF or CRLF,
//! and the last may end the file without one. The first record names the
//! columns and its names must be distinct. Every later record must have as
//! many fields as the header. Nothing is trimmed, no line is a comment, and
//! no field is a null or missing token: a field is read as text under its
//! column's declared kind, and an empty field is the empty string. The route
//! does not detect another delimiter, so a `;`-separated file is a
//! one-column CSV.
//!
//! The TSV route reads the IANA `text/tab-separated-values` dialect with a
//! header record: fields separated by a tab, no quoting (a `"` is ordinary
//! field text), records ending in LF or CRLF, and the same header, field
//! count, comment and null rules as CSV. A field cannot hold a tab or a line
//! break.
//!
//! ## Feature gate
//!
//! This module requires the `tree-sitter` feature flag, which brings in
//! `panproto-parse` and `panproto-grammars` as dependencies.

use panproto_inst::{FInstance, WInstance};
use panproto_parse::languages::common::LanguageParser;
use panproto_parse::registry::AstParser;
use panproto_schema::Schema;

use crate::cst_extract::{
    CstCodecError, CstComplement, FormatKind, extract_json_cst_with_protocol,
    extract_tabular_cst_with_protocol, extract_toml_cst_with_protocol,
    extract_xml_cst_with_protocol, extract_yaml_cst_with_protocol, inject_json_cst_with_protocol,
    inject_tabular_cst_with_protocol, inject_toml_cst_with_protocol, inject_xml_cst_with_protocol,
    inject_yaml_cst_with_protocol,
};
use crate::error::{EmitInstanceError, ParseInstanceError, UnifiedCodecError};
use crate::json_codec::{missing_entry_message, resolve_entry_vertex};
use crate::json_pathway::protocol_definition;
use crate::traits::{InstanceEmitter, InstanceParser, NativeRepr};

/// The CST parser of the bundled tree-sitter grammar `grammar_name`.
///
/// # Errors
///
/// Returns [`UnifiedCodecError::MissingGrammar`] if the grammar is not
/// compiled in, or [`UnifiedCodecError::ParserInit`] if its initialization
/// fails.
pub(crate) fn language_parser(grammar_name: &str) -> Result<LanguageParser, UnifiedCodecError> {
    let grammar = panproto_grammars::grammars()
        .into_iter()
        .find(|g| g.name == grammar_name)
        .ok_or_else(|| UnifiedCodecError::MissingGrammar {
            format: grammar_name.to_owned(),
        })?;

    let config = panproto_parse::languages::walker_configs::walker_config_for(grammar_name);
    LanguageParser::from_language_with_grammar_json(
        grammar_name,
        grammar.extensions.to_vec(),
        grammar.language,
        grammar.node_types,
        grammar.tags_query,
        config,
        grammar.grammar_json,
    )
    .map_err(|e| UnifiedCodecError::ParserInit {
        format: grammar_name.to_owned(),
        source: Box::new(e),
    })
}

/// A unified codec backed by tree-sitter parsing and CST extraction.
///
/// Supports format-preserving round-trips: `parse → modify → emit` produces
/// output with the original formatting intact.
pub struct UnifiedCodec {
    protocol: String,
    format: FormatKind,
    native_repr: NativeRepr,
    /// The tree-sitter language parser for the underlying format.
    lang_parser: LanguageParser,
    /// For tabular codecs: the table vertex name in the `FInstance`.
    table_vertex: Option<String>,
}

impl UnifiedCodec {
    /// Create a new unified codec for a JSON-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError::MissingGrammar`] if the tree-sitter
    /// JSON grammar is not compiled in (enable
    /// `panproto-grammars/lang-json`), or [`UnifiedCodecError::ParserInit`]
    /// if the grammar is present but parser initialization fails.
    pub fn json(protocol: impl Into<String>) -> Result<Self, UnifiedCodecError> {
        Self::new(protocol, FormatKind::Json, NativeRepr::Tree)
    }

    /// Create a new unified codec for an XML-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError`] if the tree-sitter XML grammar is
    /// unavailable or parser initialization fails.
    pub fn xml(protocol: impl Into<String>) -> Result<Self, UnifiedCodecError> {
        Self::new(protocol, FormatKind::Xml, NativeRepr::Tree)
    }

    /// Create a new unified codec for a YAML-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError`] if the tree-sitter YAML grammar is
    /// unavailable or parser initialization fails.
    pub fn yaml(protocol: impl Into<String>) -> Result<Self, UnifiedCodecError> {
        Self::new(protocol, FormatKind::Yaml, NativeRepr::Tree)
    }

    /// Create a new unified codec for a TOML-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError`] if the tree-sitter TOML grammar is
    /// unavailable or parser initialization fails.
    pub fn toml(protocol: impl Into<String>) -> Result<Self, UnifiedCodecError> {
        Self::new(protocol, FormatKind::Toml, NativeRepr::Tree)
    }

    /// Create a new unified codec for a CSV-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError`] if the tree-sitter CSV grammar is
    /// unavailable or parser initialization fails.
    pub fn csv(protocol: impl Into<String>) -> Result<Self, UnifiedCodecError> {
        Self::new(protocol, FormatKind::Csv, NativeRepr::Table)
    }

    /// Create a new unified codec for a TSV-based protocol.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError`] if the tree-sitter TSV grammar is
    /// unavailable or parser initialization fails.
    pub fn tsv(
        protocol: impl Into<String>,
        table_vertex: impl Into<String>,
    ) -> Result<Self, UnifiedCodecError> {
        let mut codec = Self::new(protocol, FormatKind::Tsv, NativeRepr::Table)?;
        codec.table_vertex = Some(table_vertex.into());
        Ok(codec)
    }

    /// Create a new unified codec with explicit format and representation.
    ///
    /// # Errors
    ///
    /// Returns [`UnifiedCodecError::MissingGrammar`] if the required
    /// tree-sitter grammar is not compiled in, or
    /// [`UnifiedCodecError::ParserInit`] if grammar initialization fails.
    pub fn new(
        protocol: impl Into<String>,
        format: FormatKind,
        native_repr: NativeRepr,
    ) -> Result<Self, UnifiedCodecError> {
        let protocol = protocol.into();
        let lang_parser = language_parser(format.grammar_name())?;

        Ok(Self {
            protocol,
            format,
            native_repr,
            lang_parser,
            table_vertex: None,
        })
    }

    /// Parse raw bytes and return both the instance and the CST complement.
    ///
    /// The complement enables format-preserving emission via
    /// [`emit_wtype_preserving`](Self::emit_wtype_preserving).
    ///
    /// # Errors
    ///
    /// Returns [`ParseInstanceError`] if parsing or extraction fails.
    pub fn parse_wtype_preserving(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<(WInstance, CstComplement), ParseInstanceError> {
        let root = resolve_entry_vertex(None, schema).ok_or_else(|| {
            ParseInstanceError::SchemaMismatch {
                protocol: self.protocol.clone(),
                message: missing_entry_message(None, schema),
            }
        })?;
        let cst_schema = self.parse_to_cst(input)?;
        let protocol = protocol_definition(&self.protocol);

        let (instance, mut complement) = match self.format {
            FormatKind::Json => {
                extract_json_cst_with_protocol(&cst_schema, schema, &protocol, root)
                    .map_err(|error| map_cst_parse_error(error, &self.protocol))?
            }
            FormatKind::Toml => {
                extract_toml_cst_with_protocol(&cst_schema, schema, &protocol, root)
                    .map_err(|error| map_cst_parse_error(error, &self.protocol))?
            }
            FormatKind::Xml => extract_xml_cst_with_protocol(&cst_schema, schema, &protocol, root)
                .map_err(|error| map_cst_parse_error(error, &self.protocol))?,
            FormatKind::Yaml => {
                extract_yaml_cst_with_protocol(&cst_schema, schema, &protocol, root)
                    .map_err(|error| map_cst_parse_error(error, &self.protocol))?
            }
            FormatKind::Csv | FormatKind::Tsv => {
                return Err(ParseInstanceError::UnsupportedRepresentation {
                    protocol: self.protocol.clone(),
                    requested: NativeRepr::Tree,
                    native: NativeRepr::Table,
                });
            }
        };
        complement.byte_order_mark = self.keeps_byte_order_mark(input);

        Ok((instance, complement))
    }

    /// Parse YAML as [`parse_wtype_preserving`](Self::parse_wtype_preserving)
    /// does, but keep a tag on a mapping or sequence rather than refuse it,
    /// returning with the instance and complement the tag of each tagged
    /// collection and its byte offset, by node. The instance alone does not
    /// carry those tags.
    ///
    /// # Errors
    ///
    /// Returns [`ParseInstanceError`] if the codec is not a YAML codec, or
    /// if parsing or extraction fails.
    pub(crate) fn parse_yaml_keeping_tags(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<
        (
            WInstance,
            CstComplement,
            crate::cst_extract::YamlCollectionTags,
        ),
        ParseInstanceError,
    > {
        if self.format != FormatKind::Yaml {
            return Err(ParseInstanceError::Parse {
                protocol: self.protocol.clone(),
                message: "collection tags are kept only by a YAML codec".into(),
            });
        }
        let root = resolve_entry_vertex(None, schema).ok_or_else(|| {
            ParseInstanceError::SchemaMismatch {
                protocol: self.protocol.clone(),
                message: missing_entry_message(None, schema),
            }
        })?;
        let cst_schema = self.parse_to_cst(input)?;
        let protocol = protocol_definition(&self.protocol);
        let (instance, mut complement, tags) =
            crate::cst_extract::extract_yaml_cst_keeping_tags(&cst_schema, schema, &protocol, root)
                .map_err(|error| map_cst_parse_error(error, &self.protocol))?;
        complement.byte_order_mark = self.keeps_byte_order_mark(input);
        Ok((instance, complement, tags))
    }

    /// Emit bytes from a `WInstance` using the CST complement for format preservation.
    ///
    /// If the complement is available, the instance data is injected back into
    /// the CST Schema and emitted with original formatting. Otherwise, falls
    /// back to canonical emission.
    ///
    /// # Errors
    ///
    /// Returns [`EmitInstanceError`] if emission fails.
    pub fn emit_wtype_preserving(
        &self,
        schema: &Schema,
        instance: &WInstance,
        complement: &CstComplement,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        let protocol = protocol_definition(&self.protocol);
        let updated_cst = match self.format {
            FormatKind::Json => {
                inject_json_cst_with_protocol(instance, complement, schema, &protocol)
            }
            FormatKind::Toml => {
                inject_toml_cst_with_protocol(instance, complement, schema, &protocol)
            }
            FormatKind::Xml => {
                inject_xml_cst_with_protocol(instance, complement, schema, &protocol)
            }
            FormatKind::Yaml => {
                inject_yaml_cst_with_protocol(instance, complement, schema, &protocol)
            }
            FormatKind::Csv | FormatKind::Tsv => {
                return Err(EmitInstanceError::UnsupportedRepresentation {
                    protocol: self.protocol.clone(),
                    requested: NativeRepr::Tree,
                    native: NativeRepr::Table,
                });
            }
        }
        .map_err(|error| map_cst_emit_error(error, &self.protocol))?;

        self.lang_parser
            .emit(&updated_cst)
            .map(|bytes| with_byte_order_mark(bytes, complement))
            .map_err(|e| EmitInstanceError::Emit {
                protocol: self.protocol.clone(),
                message: e.to_string(),
            })
    }

    /// Parse raw bytes for a tabular (CSV/TSV) format, returning both the
    /// `FInstance` and the CST complement needed for byte-preserving emission.
    ///
    /// Unlike [`InstanceParser::parse_functor`], which discards formatting
    /// (and therefore loses column order on re-emit), this retains the CST
    /// complement so [`emit_functor_preserving`](Self::emit_functor_preserving)
    /// can reproduce the original bytes exactly.
    ///
    /// # Errors
    ///
    /// Returns [`ParseInstanceError`] if the format is not tabular or parsing
    /// fails.
    pub fn parse_functor_preserving(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<(FInstance, CstComplement), ParseInstanceError> {
        let complement_format = match self.format {
            FormatKind::Csv => "csv",
            FormatKind::Tsv => "tsv",
            _ => {
                return Err(ParseInstanceError::UnsupportedRepresentation {
                    protocol: self.protocol.clone(),
                    requested: NativeRepr::Table,
                    native: self.native_repr,
                });
            }
        };
        let table_vertex =
            resolve_entry_vertex(self.table_vertex.as_deref(), schema).ok_or_else(|| {
                ParseInstanceError::SchemaMismatch {
                    protocol: self.protocol.clone(),
                    message: missing_entry_message(self.table_vertex.as_deref(), schema),
                }
            })?;
        let cst_schema = self.parse_to_cst(input)?;
        let protocol = protocol_definition(&self.protocol);
        let (instance, mut complement) =
            extract_tabular_cst_with_protocol(&cst_schema, schema, &protocol, table_vertex)
                .map_err(|error| map_cst_parse_error(error, &self.protocol))?;
        complement.format = complement_format.into();
        complement.byte_order_mark = self.keeps_byte_order_mark(input);
        Ok((instance, complement))
    }

    /// Emit bytes from a tabular (CSV/TSV) `FInstance` using the CST complement
    /// for byte-faithful format preservation.
    ///
    /// The instance's cell values are spliced back into the preserved CST
    /// (retaining column order, quoting, and line endings), then emitted via
    /// the unified replay path.
    ///
    /// # Errors
    ///
    /// Returns [`EmitInstanceError`] if the format is not tabular or emission
    /// fails.
    pub fn emit_functor_preserving(
        &self,
        schema: &Schema,
        instance: &FInstance,
        complement: &CstComplement,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        let expected_complement_format = match self.format {
            FormatKind::Csv => "csv",
            FormatKind::Tsv => "tsv",
            _ => {
                return Err(EmitInstanceError::UnsupportedRepresentation {
                    protocol: self.protocol.clone(),
                    requested: NativeRepr::Table,
                    native: self.native_repr,
                });
            }
        };
        if complement.format != expected_complement_format {
            return Err(EmitInstanceError::UnsupportedStructuralEdit {
                format: expected_complement_format.to_owned(),
                detail: format!(
                    "complement format is '{}' rather than '{expected_complement_format}'",
                    complement.format
                ),
            });
        }
        let expected_table = resolve_entry_vertex(self.table_vertex.as_deref(), schema)
            .ok_or_else(|| EmitInstanceError::Emit {
                protocol: self.protocol.clone(),
                message: missing_entry_message(self.table_vertex.as_deref(), schema),
            })?;
        if complement.source_vertex().map(AsRef::as_ref) != Some(expected_table) {
            return Err(EmitInstanceError::UnsupportedStructuralEdit {
                format: expected_complement_format.to_owned(),
                detail: format!(
                    "complement source table is {:?} rather than codec table '{expected_table}'",
                    complement.source_vertex().map(AsRef::as_ref)
                ),
            });
        }
        let protocol = protocol_definition(&self.protocol);
        let updated_cst = inject_tabular_cst_with_protocol(instance, complement, schema, &protocol)
            .map_err(|error| map_cst_emit_error(error, &self.protocol))?;
        self.lang_parser
            .emit(&updated_cst)
            .map(|bytes| with_byte_order_mark(bytes, complement))
            .map_err(|e| EmitInstanceError::Emit {
                protocol: self.protocol.clone(),
                message: e.to_string(),
            })
    }

    /// Parse raw bytes to a CST Schema via tree-sitter.
    fn parse_to_cst(&self, input: &[u8]) -> Result<Schema, ParseInstanceError> {
        self.require_utf8(input)?;
        self.require_xml_characters(input)?;
        self.require_stream_characters(input)?;
        let file_name = format!("input.{}", self.format.extensions()[0]);
        self.lang_parser
            .parse(input, &file_name)
            .map_err(|e| match e {
                panproto_parse::ParseError::NestingTooDeep { limit, byte, .. } => {
                    ParseInstanceError::LimitExceeded {
                        protocol: self.protocol.clone(),
                        resource: panproto_expr::limits::Resource::Depth.as_str().to_owned(),
                        bound: u64::try_from(limit).unwrap_or(u64::MAX),
                        byte_offset: u64::try_from(byte).ok(),
                    }
                }
                other => ParseInstanceError::Parse {
                    protocol: self.protocol.clone(),
                    message: other.to_string(),
                },
            })
    }

    /// Whether a YAML, TOML, CSV or TSV source begins with a UTF-8
    /// byte-order mark that preserving emission must write back.
    fn keeps_byte_order_mark(&self, input: &[u8]) -> bool {
        !matches!(self.format, FormatKind::Json | FormatKind::Xml)
            && input.starts_with(UTF8_BYTE_ORDER_MARK)
    }

    /// Refuse a YAML, TOML, CSV or TSV source that is not UTF-8.
    ///
    /// Each of these routes reads UTF-8 text only (YAML 1.2.2 Sec 5.2 also
    /// admits UTF-16 and UTF-32, which this route does not). The tree-sitter
    /// grammar would otherwise lex an invalid sequence as no token, so a
    /// cell or scalar holding one would read as empty text and an unedited
    /// emission would not reproduce the source. The refusal names the
    /// offset of the first byte that is not part of a valid sequence.
    fn require_utf8(&self, input: &[u8]) -> Result<(), ParseInstanceError> {
        if matches!(self.format, FormatKind::Json | FormatKind::Xml) {
            return Ok(());
        }
        std::str::from_utf8(input)
            .map(|_| ())
            .map_err(|error| ParseInstanceError::Parse {
                protocol: self.protocol.clone(),
                message: format!(
                    "{} source is not UTF-8: invalid byte sequence at byte {}",
                    self.format.grammar_name(),
                    error.valid_up_to()
                ),
            })
    }

    /// Refuse an XML source that is not UTF-8 or that holds a character
    /// outside XML 1.0's `Char` production (Sec 2.2), before the tree-sitter
    /// grammar sees it.
    ///
    /// The preserving XML route reads UTF-8 only, so any other byte sequence
    /// is refused as an invalid encoding at its first byte. A document
    /// holding a character outside `Char` (a C0 control other than tab, line
    /// feed and carriage return, U+FFFE or U+FFFF) is not well-formed, and
    /// the grammar is not run on it.
    fn require_xml_characters(&self, input: &[u8]) -> Result<(), ParseInstanceError> {
        if self.format != FormatKind::Xml {
            return Ok(());
        }
        let text = std::str::from_utf8(input).map_err(|error| {
            crate::xml_pathway::invalid_xml_encoding(&self.protocol, error.valid_up_to())
        })?;
        match text.char_indices().find(|(_, character)| {
            !crate::xml_pathway::is_xml_10_text(character.encode_utf8(&mut [0; 4]))
        }) {
            None => Ok(()),
            Some((byte, character)) => Err(ParseInstanceError::Parse {
                protocol: self.protocol.clone(),
                message: format!(
                    "XML source holds U+{:04X}, which XML 1.0 Sec 2.2 does not admit, at byte {byte}",
                    u32::from(character)
                ),
            }),
        }
    }

    /// Refuse a JSON, TOML or YAML source holding a character its
    /// specification admits nowhere, before the tree-sitter grammar, whose
    /// lexer is more permissive, sees it.
    ///
    /// - JSON (RFC 8259 Sec 2): outside a string, only the four whitespace
    ///   characters, the six structural characters and the characters of
    ///   numbers and the three literal names may appear; the grammar's
    ///   whitespace class also takes vertical tab, form feed and Unicode
    ///   spaces. A leading byte-order mark is skipped (Sec 8.1).
    /// - TOML 1.0: no control character other than tab, line feed and a
    ///   carriage return that begins a CRLF newline, and no DEL, may appear
    ///   anywhere, comments and strings included.
    /// - YAML 1.2.2: no C0 control character other than tab, line feed and
    ///   carriage return may appear anywhere: both `c-printable`, which
    ///   bounds the stream (Sec 5.1), and `nb-json`, which bounds quoted
    ///   scalars (Sec 5.2), exclude them.
    fn require_stream_characters(&self, input: &[u8]) -> Result<(), ParseInstanceError> {
        let refuse = |byte: usize, what: &str| ParseInstanceError::Parse {
            protocol: self.protocol.clone(),
            message: format!(
                "{} source holds {what} at byte {byte}",
                self.format.grammar_name()
            ),
        };
        match self.format {
            FormatKind::Json => json_lexical_fault(input).map_or(Ok(()), |byte| {
                Err(refuse(
                    byte,
                    "a character RFC 8259 admits only inside a string",
                ))
            }),
            FormatKind::Toml => input
                .iter()
                .enumerate()
                .find(|&(index, &byte)| match byte {
                    b'\t' | b'\n' => false,
                    b'\r' => input.get(index + 1) != Some(&b'\n'),
                    0x00..=0x1f | 0x7f => true,
                    _ => false,
                })
                .map_or(Ok(()), |(byte, _)| {
                    Err(refuse(byte, "a control character TOML 1.0 does not admit"))
                }),
            FormatKind::Yaml => input
                .iter()
                .position(|&byte| byte < 0x20 && !matches!(byte, b'\t' | b'\n' | b'\r'))
                .map_or(Ok(()), |byte| {
                    Err(refuse(
                        byte,
                        "a C0 control character YAML 1.2.2 does not admit",
                    ))
                }),
            FormatKind::Xml | FormatKind::Csv | FormatKind::Tsv => Ok(()),
        }
    }

    /// Parse raw bytes to an `FInstance` for tabular formats.
    fn parse_functor_from_cst(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<FInstance, ParseInstanceError> {
        let table_vertex =
            resolve_entry_vertex(self.table_vertex.as_deref(), schema).ok_or_else(|| {
                ParseInstanceError::SchemaMismatch {
                    protocol: self.protocol.clone(),
                    message: missing_entry_message(self.table_vertex.as_deref(), schema),
                }
            })?;
        let cst_schema = self.parse_to_cst(input)?;

        let protocol = protocol_definition(&self.protocol);
        let (instance, _complement) =
            extract_tabular_cst_with_protocol(&cst_schema, schema, &protocol, table_vertex)
                .map_err(|error| map_cst_parse_error(error, &self.protocol))?;

        Ok(instance)
    }
}

/// The UTF-8 encoding of U+FEFF.
const UTF8_BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// The offset of the first byte outside a JSON string that RFC 8259 admits
/// in no token and no whitespace, if any. Strings are skipped by their
/// quote and backslash escape structure alone; their content is the
/// grammar's to judge.
fn json_lexical_fault(input: &[u8]) -> Option<usize> {
    let start = if input.starts_with(UTF8_BYTE_ORDER_MARK) {
        UTF8_BYTE_ORDER_MARK.len()
    } else {
        0
    };
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in input.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            // Whitespace and structural characters, then the characters of
            // numbers and of `true`, `false` and `null`.
            b' '
            | b'\t'
            | b'\n'
            | b'\r'
            | b'{'
            | b'}'
            | b'['
            | b']'
            | b':'
            | b','
            | b'-'
            | b'+'
            | b'.'
            | b'0'..=b'9'
            | b'e'
            | b'E'
            | b't'
            | b'r'
            | b'u'
            | b'f'
            | b'a'
            | b'l'
            | b's'
            | b'n' => {}
            _ => return Some(index),
        }
    }
    None
}

/// `bytes` with the source's byte-order mark restored in front.
///
/// Tree-sitter skips a leading mark, so the CST replays every source byte
/// after it but not the mark itself.
fn with_byte_order_mark(bytes: Vec<u8>, complement: &CstComplement) -> Vec<u8> {
    if !complement.byte_order_mark || bytes.starts_with(UTF8_BYTE_ORDER_MARK) {
        return bytes;
    }
    let mut marked = Vec::with_capacity(UTF8_BYTE_ORDER_MARK.len() + bytes.len());
    marked.extend_from_slice(UTF8_BYTE_ORDER_MARK);
    marked.extend_from_slice(&bytes);
    marked
}

fn map_cst_parse_error(error: CstCodecError, protocol: &str) -> ParseInstanceError {
    match error {
        CstCodecError::Fidelity(errors) => ParseInstanceError::Fidelity(errors),
        CstCodecError::UnsupportedTaggedContainer {
            tag,
            container_kind,
            byte_offset,
        } => ParseInstanceError::UnsupportedTaggedContainer {
            protocol: protocol.to_owned(),
            tag,
            container_kind,
            byte_offset,
        },
        CstCodecError::NestingTooDeep { limit } => ParseInstanceError::LimitExceeded {
            protocol: protocol.to_owned(),
            resource: panproto_expr::limits::Resource::Depth.as_str().to_owned(),
            bound: u64::try_from(limit).unwrap_or(u64::MAX),
            byte_offset: None,
        },
        CstCodecError::UnsupportedAlias { byte_offset } => ParseInstanceError::UnsupportedFeature {
            protocol: protocol.to_owned(),
            feature: "YAML alias".to_owned(),
            byte_offset,
        },
        other => ParseInstanceError::Parse {
            protocol: protocol.to_owned(),
            message: other.to_string(),
        },
    }
}

fn map_cst_emit_error(error: CstCodecError, protocol: &str) -> EmitInstanceError {
    match error {
        CstCodecError::Value(error) => EmitInstanceError::Value(error),
        CstCodecError::UnsupportedStructuralEdit { format, detail } => {
            EmitInstanceError::UnsupportedStructuralEdit { format, detail }
        }
        other => EmitInstanceError::Emit {
            protocol: protocol.to_owned(),
            message: other.to_string(),
        },
    }
}

impl InstanceParser for UnifiedCodec {
    fn protocol_name(&self) -> &str {
        &self.protocol
    }

    fn native_repr(&self) -> NativeRepr {
        self.native_repr
    }

    /// Read `input` through the format's complement-free route.
    ///
    /// JSON and XML read through their canonical pathway readers, the
    /// inverses of the canonical emitters [`emit_wtype`] writes with, so
    /// these protocols read the same instance whether or not the
    /// `tree-sitter` feature replaces their direct codecs with this one.
    /// YAML and TOML, which have no direct codec, read through the CST.
    ///
    /// [`emit_wtype`]: InstanceEmitter::emit_wtype
    fn parse_wtype(&self, schema: &Schema, input: &[u8]) -> Result<WInstance, ParseInstanceError> {
        match self.format {
            FormatKind::Json => {
                let root = resolve_entry_vertex(None, schema).ok_or_else(|| {
                    ParseInstanceError::SchemaMismatch {
                        protocol: self.protocol.clone(),
                        message: missing_entry_message(None, schema),
                    }
                })?;
                crate::json_pathway::parse_json_bytes(schema, root, input, &self.protocol)
            }
            FormatKind::Xml => crate::xml_pathway::parse_xml_bytes(schema, input, &self.protocol),
            _ => self
                .parse_wtype_preserving(schema, input)
                .map(|(instance, _complement)| instance),
        }
    }

    fn parse_functor(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<FInstance, ParseInstanceError> {
        match self.format {
            FormatKind::Csv | FormatKind::Tsv => self.parse_functor_from_cst(schema, input),
            _ => Err(ParseInstanceError::UnsupportedRepresentation {
                protocol: self.protocol.clone(),
                requested: NativeRepr::Table,
                native: self.native_repr,
            }),
        }
    }
}

impl InstanceEmitter for UnifiedCodec {
    fn protocol_name(&self) -> &str {
        &self.protocol
    }

    fn emit_wtype(
        &self,
        schema: &Schema,
        instance: &WInstance,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        // Without a complement, fall back to canonical emission via legacy pathways.
        // For format-preserving emission, use `ProtocolCodec::emit_wtype_preserving`
        // which takes an explicit complement argument.
        match self.format {
            FormatKind::Json => {
                crate::json_pathway::emit_json_bytes(schema, instance, &self.protocol)
            }
            FormatKind::Yaml => crate::json_pathway::emit_json_bytes_read_back_by(
                schema,
                instance,
                &self.protocol,
                crate::json_pathway::TreeReader::Cst,
            ),
            FormatKind::Toml => {
                crate::toml_pathway::emit_toml_bytes(schema, instance, &self.protocol)
            }
            FormatKind::Xml => crate::xml_pathway::emit_xml_bytes(schema, instance, &self.protocol),
            FormatKind::Csv | FormatKind::Tsv => {
                Err(EmitInstanceError::UnsupportedRepresentation {
                    protocol: self.protocol.clone(),
                    requested: NativeRepr::Tree,
                    native: NativeRepr::Table,
                })
            }
        }
    }

    fn emit_functor(
        &self,
        schema: &Schema,
        instance: &FInstance,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        match self.format {
            FormatKind::Csv | FormatKind::Tsv => {
                // Without a complement, fall back to legacy tabular emission.
                let delimiter = match self.format {
                    FormatKind::Tsv => b'\t',
                    _ => b',',
                };
                let table_vertex = resolve_entry_vertex(self.table_vertex.as_deref(), schema)
                    .ok_or_else(|| EmitInstanceError::Emit {
                        protocol: self.protocol.clone(),
                        message: missing_entry_message(self.table_vertex.as_deref(), schema),
                    })?;
                crate::tabular_pathway::validate_canonical_tabular_structure(
                    instance,
                    table_vertex,
                    if delimiter == b',' { "csv" } else { "tsv" },
                )?;
                crate::tabular_pathway::emit_tsv_with_schema(
                    schema,
                    instance,
                    &self.protocol,
                    table_vertex,
                    delimiter,
                )
            }
            _ => Err(EmitInstanceError::UnsupportedRepresentation {
                protocol: self.protocol.clone(),
                requested: NativeRepr::Table,
                native: self.native_repr,
            }),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use panproto_schema::SchemaBuilder;

    fn test_protocol() -> panproto_schema::Protocol {
        panproto_schema::Protocol {
            name: "test".into(),
            schema_theory: "ThTestSchema".into(),
            instance_theory: "ThTestInstance".into(),
            edge_rules: vec![],
            obj_kinds: vec!["object".into(), "string".into(), "number".into()],
            constraint_sorts: vec![],
            ..Default::default()
        }
    }

    fn test_schema() -> Schema {
        SchemaBuilder::new(&test_protocol())
            .vertex("root", "object", None)
            .unwrap()
            .vertex("root:name", "string", None)
            .unwrap()
            .vertex("root:value", "number", None)
            .unwrap()
            .edge("root", "root:name", "prop", Some("name"))
            .unwrap()
            .edge("root", "root:value", "prop", Some("value"))
            .unwrap()
            .build()
            .unwrap()
    }

    #[test]
    fn unified_json_parse_and_emit() {
        let codec = UnifiedCodec::json("test").unwrap();
        let schema = test_schema();
        let input = br#"{"name": "Alice", "value": 42}"#;

        let (instance, complement) = codec.parse_wtype_preserving(&schema, input).unwrap();
        assert_eq!(instance.node_count(), 3, "expected root + 2 children");

        let emitted = codec
            .emit_wtype_preserving(&schema, &instance, &complement)
            .unwrap();
        assert_eq!(
            std::str::from_utf8(input).unwrap(),
            std::str::from_utf8(&emitted).unwrap(),
            "format-preserving round-trip should produce identical bytes"
        );
    }

    fn open_schema() -> Schema {
        SchemaBuilder::new(&test_protocol())
            .vertex("root", "object", None)
            .unwrap()
            .build()
            .unwrap()
    }

    /// A tree's nodes and arcs as sorted renderings of their anchors, values
    /// and edges, which is the tree up to the numbering of its nodes.
    fn labelled_tree(tree: &WInstance) -> (Vec<String>, Vec<String>) {
        let mut nodes = tree
            .nodes
            .values()
            .map(|node| serde_json::to_string(&(&node.anchor, &node.value, &node.shape)).unwrap())
            .collect::<Vec<_>>();
        nodes.sort_unstable();
        let mut arcs = tree
            .arcs
            .iter()
            .map(|(parent, child, edge)| {
                serde_json::to_string(&(
                    &tree.nodes[parent].anchor,
                    edge,
                    &tree.nodes[child].anchor,
                    &tree.nodes[child].value,
                ))
                .unwrap()
            })
            .collect::<Vec<_>>();
        arcs.sort_unstable();
        (nodes, arcs)
    }

    /// Canonical emission of what `codec` reads under `schema` reads back
    /// to the same tree, and emitting that again gives the same bytes.
    fn assert_canonical_emission_reads_back(
        codec: &UnifiedCodec,
        schema: &Schema,
        input: &[u8],
    ) -> WInstance {
        let instance = codec.parse_wtype(schema, input).unwrap();
        let emitted = codec.emit_wtype(schema, &instance).unwrap();
        let reread = codec.parse_wtype(schema, &emitted).unwrap();
        assert_eq!(
            labelled_tree(&reread),
            labelled_tree(&instance),
            "canonical emission of what this codec reads must read back to the same labelled tree"
        );
        assert_eq!(
            codec.emit_wtype(schema, &reread).unwrap(),
            emitted,
            "canonical emission is a fixed point of reading back"
        );
        instance
    }

    #[test]
    fn complement_free_json_reads_as_the_canonical_reader_does() {
        let schema = open_schema();
        let input = br#"{"name": "Alice", "tags": ["a", "b"], "nested": {"n": 1}}"#;
        let instance = assert_canonical_emission_reads_back(
            &UnifiedCodec::json("test").unwrap(),
            &schema,
            input,
        );
        let canonical =
            crate::json_pathway::parse_json_bytes(&schema, "root", input, "test").unwrap();
        assert_eq!(labelled_tree(&instance), labelled_tree(&canonical));
        assert_eq!(
            instance.nodes[&instance.root].extra_fields,
            canonical.nodes[&canonical.root].extra_fields
        );
    }

    #[test]
    fn complement_free_xml_reads_as_the_canonical_reader_does() {
        let schema = open_schema();
        let input = br#"<doc lang="en"><text><w id="w1">Hi</w>tail</text><empty/></doc>"#;
        let instance = assert_canonical_emission_reads_back(
            &UnifiedCodec::xml("test").unwrap(),
            &schema,
            input,
        );
        let canonical = crate::xml_pathway::parse_xml_bytes(&schema, input, "test").unwrap();
        assert_eq!(labelled_tree(&instance), labelled_tree(&canonical));
    }

    #[test]
    fn complement_free_yaml_open_members_read_back_unchanged() {
        let schema = open_schema();
        let instance = assert_canonical_emission_reads_back(
            &UnifiedCodec::yaml("test").unwrap(),
            &schema,
            b"name: Alice\ntags:\n  - a\n  - b\nnested:\n  n: 1\n",
        );
        assert!(
            instance
                .arcs
                .iter()
                .any(|(_, _, edge)| !schema.edges.contains_key(edge)),
            "the YAML reader makes an open mapping's members child nodes"
        );
    }

    #[test]
    fn yaml_open_mapping_fields_that_would_read_back_as_nodes_are_refused() {
        let codec = UnifiedCodec::yaml("test").unwrap();
        let schema = open_schema();
        let mut instance = codec.parse_wtype(&schema, b"{}\n").unwrap();
        instance
            .nodes
            .get_mut(&instance.root)
            .unwrap()
            .extra_fields
            .insert(
                "name".into(),
                panproto_inst::value::Value::Str("Alice".into()),
            );

        let error = codec.emit_wtype(&schema, &instance).unwrap_err();
        assert!(
            error.to_string().contains("would reparse as child nodes"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn unified_json_preserves_formatting() {
        let codec = UnifiedCodec::json("test").unwrap();
        let schema = test_schema();
        let input = b"{\n  \"name\": \"Alice\",\n  \"value\": 42\n}";

        let (instance, complement) = codec.parse_wtype_preserving(&schema, input).unwrap();
        assert_eq!(instance.node_count(), 3);

        let emitted = codec
            .emit_wtype_preserving(&schema, &instance, &complement)
            .unwrap();
        assert_eq!(
            std::str::from_utf8(input).unwrap(),
            std::str::from_utf8(&emitted).unwrap(),
            "format-preserving emit should reconstruct original formatting"
        );
    }

    #[test]
    fn unified_root_selection_is_deterministic() {
        let schema = SchemaBuilder::new(&test_protocol())
            .vertex("declared", "object", None)
            .unwrap()
            .vertex("configured", "object", None)
            .unwrap()
            .entry("declared")
            .build()
            .unwrap();
        let codec = UnifiedCodec::tsv("test", "configured").unwrap();
        let (instance, complement) = codec
            .parse_functor_preserving(&schema, b"value\ncell\n")
            .unwrap();

        assert_eq!(resolve_entry_vertex(None, &schema), Some("declared"));
        assert_eq!(
            complement.source_vertex().map(AsRef::as_ref),
            Some("configured")
        );
        assert_eq!(instance.rows("configured").len(), 1);
        assert_eq!(instance.rows("declared"), []);

        let insertion_order_a = SchemaBuilder::new(&test_protocol())
            .vertex("b", "object", None)
            .unwrap()
            .vertex("a", "object", None)
            .unwrap()
            .build()
            .unwrap();
        let insertion_order_b = SchemaBuilder::new(&test_protocol())
            .vertex("a", "object", None)
            .unwrap()
            .vertex("b", "object", None)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(resolve_entry_vertex(None, &insertion_order_a), Some("a"));
        assert_eq!(resolve_entry_vertex(None, &insertion_order_b), Some("a"));

        let cyclic = SchemaBuilder::new(&test_protocol())
            .vertex("b", "object", None)
            .unwrap()
            .vertex("a", "object", None)
            .unwrap()
            .edge("b", "a", "prop", Some("a"))
            .unwrap()
            .edge("a", "b", "prop", Some("b"))
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(resolve_entry_vertex(None, &cyclic), Some("a"));

        let mut stale = SchemaBuilder::new(&test_protocol())
            .vertex("a", "object", None)
            .unwrap()
            .build()
            .unwrap();
        stale.entries = vec!["ghost".into()];
        assert_eq!(resolve_entry_vertex(None, &stale), None);
        let refused = UnifiedCodec::json("test")
            .unwrap()
            .parse_wtype_preserving(&stale, b"{}");
        assert!(matches!(
            refused,
            Err(ParseInstanceError::SchemaMismatch { ref message, .. })
                if message == "declared entry vertex 'ghost' is not a vertex of the schema"
        ));
    }

    #[test]
    fn explicit_tsv_rejects_an_empty_schema_before_cst_parsing() {
        let codec = UnifiedCodec::tsv("test", "configured").unwrap();
        let result = codec.parse_functor_preserving(&Schema::default(), b"\0\"unterminated");

        assert!(matches!(
            result,
            Err(ParseInstanceError::SchemaMismatch { ref message, .. })
                if message.contains("configured") && message.contains("does not exist")
        ));
    }

    #[test]
    fn explicit_tsv_rejects_a_missing_configured_vertex_before_cst_parsing() {
        let schema = SchemaBuilder::new(&test_protocol())
            .vertex("declared", "object", None)
            .unwrap()
            .entry("declared")
            .build()
            .unwrap();
        let codec = UnifiedCodec::tsv("test", "missing").unwrap();
        let result = codec.parse_functor_preserving(&schema, b"\0\"unterminated");

        assert!(matches!(
            result,
            Err(ParseInstanceError::SchemaMismatch { ref message, .. })
                if message.contains("missing") && message.contains("does not exist")
        ));
    }
}
