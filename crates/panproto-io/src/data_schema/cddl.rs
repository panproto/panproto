//! The CDDL reader and its canonical writer.
//!
//! [`read_cddl`] reads one CDDL document (RFC 8610, with the grammar as
//! RFC 9682 updates it and the control operators of RFC 9165) through the
//! bundled tree-sitter CDDL grammar
//! ([nodeve-com/zed-cddl](https://github.com/nodeve-com/zed-cddl)) into a
//! schema of the `cddl` protocol ([`panproto_protocols::data_schema::cddl`]),
//! and refuses with a [`CddlError`] naming the rule at fault, the byte offset
//! and the reason every document it does not carry exactly.
//! [`write_cddl`] writes such a schema back as canonical CDDL text.
//!
//! Every rule is a vertex named by the rule, and an entry of the schema in
//! the order the rules first appear. The type or group a rule defines is
//! that vertex: a map, an array, a group, a type choice, a literal value, a
//! range, a control, a tag, a major type, an unwrap, a choice from a group,
//! a generic rule given its arguments, or a prelude type (a vertex of that
//! type's kind). A name is an edge to the rule, parameter or socket it
//! names. A rule extended with `/=` or `//=` is the type or group choice of
//! all its right-hand sides, in the order of the rules.
//!
//! The grammar parses more than the ABNF of RFC 9682 admits (leading zeros,
//! a hexadecimal float without an exponent, control characters and invalid
//! escapes in strings, tabs, a tag number missing after its point, a cut
//! before `:`, a space between a name and its generic arguments); each such
//! text is refused as [`CddlErrorKind::Lexical`]. Where the grammar parses
//! less than the ABNF admits, the document is refused as
//! [`CddlErrorKind::NotRead`] naming the construct.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;

use panproto_protocols::data_schema::cddl::{
    ARRAY, CHOICE, CHOICE_FROM, CONTROL, CONTROL_OPERATORS, ENTRY, GENERIC, GROUP, MAJOR, MAP,
    PARAMETER, PRELUDE, RANGE, TAGGED, UNWRAP, VALUE, protocol,
};
use panproto_schema::{Schema, SchemaBuilder};
use tree_sitter::{Node, Parser, Tree};

/// The name the grammar is bundled under.
const GRAMMAR: &str = "cddl";

/// The deepest nesting of types and groups read.
pub const MAX_NESTING: usize = 256;

thread_local! {
    /// The parser over the bundled grammar, made once per thread.
    static PARSER: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

/// A refusal of the CDDL reader: what is wrong, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CddlError {
    /// The name of the rule at fault, empty where the fault lies outside
    /// every rule or the text does not parse.
    pub rule: String,
    /// The byte offset of the text at fault.
    pub offset: usize,
    /// What is wrong.
    pub kind: CddlErrorKind,
}

impl fmt::Display for CddlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.rule.is_empty() {
            write!(f, "CDDL refused at byte {}: {}", self.offset, self.kind)
        } else {
            write!(
                f,
                "CDDL rule {} refused at byte {}: {}",
                self.rule, self.offset, self.kind
            )
        }
    }
}

impl std::error::Error for CddlError {}

/// What a [`CddlError`] refuses.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CddlErrorKind {
    /// The document is not UTF-8.
    #[error("the document is not UTF-8")]
    Encoding,
    /// The text is not CDDL syntax.
    #[error("not CDDL syntax: {0}")]
    Syntax(&'static str),
    /// A construct of the ABNF the bundled grammar does not parse.
    #[error("{0}")]
    NotRead(NotRead),
    /// Text the grammar parses that the ABNF of RFC 9682 does not admit.
    #[error("{0}")]
    Lexical(Lexical),
    /// The document has no rule.
    #[error("the document has no rule")]
    NoRule,
    /// A control operator outside RFC 8610 and RFC 9165.
    #[error("the control operator {0} is not one of RFC 8610 or RFC 9165")]
    ControlOperator(String),
    /// A name that no rule, prelude type or generic parameter defines.
    #[error("no rule defines {0}")]
    Undefined(String),
    /// A rule defined with `=` twice, by different expressions.
    #[error("the rule {0} is defined twice, by different expressions")]
    Redefined(String),
    /// A rule that defines a prelude type.
    #[error("the rule {0} redefines a type of the standard prelude")]
    Prelude(String),
    /// An extension (`/=`, `//=`) the reader does not read: one with generic
    /// parameters, one of a name extended both ways, or a `/=` of a group.
    #[error("{0}")]
    Extension(&'static str),
    /// A name given another number of generic arguments than its rule has
    /// generic parameters.
    #[error("{name} takes {expected} generic arguments, given {found}")]
    Arity {
        /// The name.
        name: String,
        /// The number of generic parameters of its rule.
        expected: usize,
        /// The number of arguments given.
        found: usize,
    },
    /// A group where the ABNF requires a type.
    #[error("a group stands where a type is required")]
    GroupAsType,
    /// Types or groups nested deeper than [`MAX_NESTING`].
    #[error("nested deeper than {MAX_NESTING} levels")]
    Nesting,
    /// The schema the document describes cannot be built.
    #[error("the schema cannot be built: {0}")]
    Build(String),
}

/// A construct of the ABNF the bundled grammar does not parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NotRead {
    /// An upper-case `0X`, `0B`, hexadecimal exponent `P`, or byte string
    /// prefix `H` or `B64`, which the ABNF admits and the grammar spells in
    /// lower case only.
    #[error("an upper-case number or byte string prefix, which the bundled grammar does not parse")]
    UpperCase,
    /// A tag number or simple value written in hexadecimal or binary
    /// (`#6.0x20`), which the grammar parses in decimal only.
    #[error("a tag number not in decimal, which the bundled grammar does not parse")]
    TagNumberBase,
    /// An empty alternative of a group choice (`{ a // }`).
    #[error("an empty alternative of a group choice, which the bundled grammar does not parse")]
    EmptyGroupChoice,
}

/// Text the grammar parses that the ABNF of RFC 9682 does not admit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Lexical {
    /// A number or occurrence bound with a leading zero, or a hexadecimal
    /// float with a fraction and no exponent.
    #[error("a number the ABNF does not admit")]
    Number,
    /// A character or escape a text string does not admit.
    #[error("a character or escape a text string does not admit")]
    Text,
    /// A character or escape a byte string does not admit, or base16 or
    /// base64 content that is not.
    #[error("a character, escape or content a byte string does not admit")]
    Bytes,
    /// Whitespace other than space and line breaks, a comment character
    /// outside the ABNF's, or a comment not ended by a line break.
    #[error("whitespace or a comment the ABNF does not admit")]
    Space,
    /// A tag or major type in a form the ABNF does not admit (`#6.`,
    /// `#7(tstr)`, `#6.<t>` with no content).
    #[error("a tag or major type in a form the ABNF does not admit")]
    Tag,
    /// Space between a name and its generic parameters or arguments.
    #[error("space between a name and its generic parameters or arguments")]
    Generic,
    /// A cut (`^`) before `:`, which the ABNF admits before `=>` only.
    #[error("a cut before ':'")]
    Cut,
}

/// The reading of a CDDL document.
#[derive(Clone, Debug)]
pub struct CddlReading {
    /// The schema of the `cddl` protocol.
    pub schema: Schema,
}

type R<T> = Result<T, CddlError>;

/// Read one CDDL document into a `cddl` schema.
///
/// # Errors
///
/// Returns a [`CddlError`] naming the first fault: the encoding, then the
/// first place the grammar cannot parse, then the first lexical fault in
/// document order, then the rules' definitions and extensions in the order
/// of the rules, then each rule's expression, rule by rule in the order the
/// rules first appear and depth first in source order.
pub fn read_cddl(source: &[u8]) -> R<CddlReading> {
    let src = std::str::from_utf8(source).map_err(|e| CddlError {
        rule: String::new(),
        offset: e.valid_up_to(),
        kind: CddlErrorKind::Encoding,
    })?;
    let tree = parse(src)?;
    let root = tree.root_node();
    lexical(src, root)?;
    let rules = rules(src, root)?;
    let schema = Reader::new(rules)?.build()?;
    Ok(CddlReading { schema })
}

// ---------------------------------------------------------------------------
// Parsing and the grammar's gaps.
// ---------------------------------------------------------------------------

/// Parse `src` with the bundled grammar, refusing a tree with an error at
/// its first one.
fn parse(src: &str) -> R<Tree> {
    let unavailable = |reason: &'static str| CddlError {
        rule: String::new(),
        offset: 0,
        kind: CddlErrorKind::Build(reason.to_owned()),
    };
    let tree = PARSER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let grammar = panproto_grammars::grammars()
                .into_iter()
                .find(|g| g.name == GRAMMAR)
                .ok_or_else(|| unavailable("this build did not compile the CDDL grammar"))?;
            let mut parser = Parser::new();
            parser
                .set_language(&grammar.language)
                .map_err(|_| unavailable("the CDDL grammar does not load"))?;
            *slot = Some(parser);
        }
        slot.as_mut()
            .and_then(|parser| parser.parse(src, None))
            .ok_or_else(|| unavailable("the parser returned no tree"))
    })?;
    if let Some(node) = first_error(tree.root_node()) {
        let (offset, kind) = match grammar_gap(src) {
            Some((offset, gap)) => (offset, CddlErrorKind::NotRead(gap)),
            None => (
                node.start_byte(),
                CddlErrorKind::Syntax(if node.is_missing() {
                    "a token is missing"
                } else {
                    "the grammar cannot parse the text here"
                }),
            ),
        };
        return Err(CddlError {
            rule: String::new(),
            offset,
            kind,
        });
    }
    Ok(tree)
}

/// The first error or missing node of the tree in document order, found
/// without recursion.
fn first_error(root: Node<'_>) -> Option<Node<'_>> {
    if !root.has_error() {
        return None;
    }
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            return Some(node);
        }
        if node.has_error() && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return None;
            }
        }
    }
}

/// A significant token of the gap scan.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// `(`, `{` or `[`.
    Open,
    /// `)`, `}` or `]`.
    Close,
    /// `//`.
    GroupChoice,
    /// Anything else.
    Other,
}

/// The first construct, in document order, that the ABNF admits and the
/// grammar does not parse, with its offset.
///
/// The constructs are an upper-case number or byte
/// string prefix, a tag number not in decimal, or an empty alternative of a
/// group choice. Strings and comments are skipped.
fn grammar_gap(src: &str) -> Option<(usize, NotRead)> {
    let b = src.as_bytes();
    let id_byte =
        |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'@' | b'_' | b'$' | b'-' | b'.');
    let mut marks: Vec<(usize, Mark)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let starts_word = i == 0 || !id_byte(b[i - 1]);
        match c {
            b';' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'"' | b'\'' => {
                marks.push((i, Mark::Other));
                i = string_end(b, i);
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
                continue;
            }
            _ => {}
        }
        if starts_word && (c == b'H' || c == b'h' || c == b'B' || c == b'b') {
            let word_end = (i..b.len()).find(|&j| !id_byte(b[j])).unwrap_or(b.len());
            let word = &src[i..word_end];
            if b.get(word_end) == Some(&b'\'')
                && (word == "H" || (word.eq_ignore_ascii_case("b64") && word != "b64"))
            {
                return Some((i, NotRead::UpperCase));
            }
        }
        let signed = c == b'-' && b.get(i + 1).is_some_and(u8::is_ascii_digit);
        if starts_word && (c.is_ascii_digit() || signed) {
            let start = i;
            let digits = if c == b'-' { i + 1 } else { i };
            if b[digits] == b'0' && matches!(b.get(digits + 1), Some(b'X' | b'B')) {
                return Some((start, NotRead::UpperCase));
            }
            if b[digits] == b'0' && b.get(digits + 1) == Some(&b'x') {
                let mut j = digits + 2;
                while j < b.len() && (b[j].is_ascii_hexdigit() || b[j] == b'.') {
                    j += 1;
                }
                if b.get(j) == Some(&b'P') {
                    return Some((start, NotRead::UpperCase));
                }
            }
        }
        if c == b'#'
            && b.get(i + 1).is_some_and(u8::is_ascii_digit)
            && b.get(i + 2) == Some(&b'.')
            && b.get(i + 3) == Some(&b'0')
            && matches!(b.get(i + 4), Some(b'x' | b'X' | b'b' | b'B'))
        {
            return Some((i, NotRead::TagNumberBase));
        }
        let (mark, width) = match c {
            b'(' | b'{' | b'[' => (Mark::Open, 1),
            b')' | b'}' | b']' => (Mark::Close, 1),
            b'/' if b.get(i + 1) == Some(&b'/') && b.get(i + 2) != Some(&b'=') => {
                (Mark::GroupChoice, 2)
            }
            _ => (Mark::Other, 1),
        };
        marks.push((i, mark));
        i += width;
    }
    for (k, &(offset, mark)) in marks.iter().enumerate() {
        if mark != Mark::GroupChoice {
            continue;
        }
        let before = k.checked_sub(1).map(|p| marks[p].1);
        let after = marks.get(k + 1).map(|m| m.1);
        if matches!(before, Some(Mark::Open | Mark::GroupChoice))
            || matches!(after, Some(Mark::Close | Mark::GroupChoice))
        {
            return Some((offset, NotRead::EmptyGroupChoice));
        }
    }
    None
}

/// The offset just past the string opening at `start`, honouring
/// backslash escapes.
const fn string_end(b: &[u8], start: usize) -> usize {
    let quote = b[start];
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            q if q == quote => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

// ---------------------------------------------------------------------------
// The lexical checks: what the grammar parses and the ABNF does not admit.
// ---------------------------------------------------------------------------

/// The name of the top-level rule whose text holds `offset`, or empty.
fn rule_at(src: &str, root: Node<'_>, offset: usize) -> String {
    let mut cursor = root.walk();
    for rule in root.named_children(&mut cursor) {
        if rule.kind() == "rule" && rule.start_byte() <= offset && offset < rule.end_byte() {
            return rule
                .child_by_field_name("name")
                .map(|n| text(src, n).to_owned())
                .unwrap_or_default();
        }
    }
    String::new()
}

/// Refuse the first lexical fault of the document in document order.
fn lexical(src: &str, root: Node<'_>) -> R<()> {
    let fault = |offset: usize, kind: Lexical| CddlError {
        rule: rule_at(src, root, offset),
        offset,
        kind: CddlErrorKind::Lexical(kind),
    };
    let b = src.as_bytes();
    let mut leaves = Vec::new();
    let mut cursor = root.walk();
    'walk: loop {
        let node = cursor.node();
        if node.child_count() == 0 || matches!(node.kind(), "text" | "bytes" | "comment") {
            if node.end_byte() > node.start_byte() {
                leaves.push(node);
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    let mut at = 0;
    for leaf in &leaves {
        space(b, at, leaf.start_byte()).map_err(|o| fault(o, Lexical::Space))?;
        let token = text(src, *leaf);
        let start = leaf.start_byte();
        match leaf.kind() {
            "comment" => {
                let body = token.strip_suffix('\r').unwrap_or(token);
                let ends = start + body.len();
                if let Some(bad) = body.char_indices().skip(1).find(|(_, ch)| !pchar(*ch)) {
                    return Err(fault(start + bad.0, Lexical::Space));
                }
                let next = &b[ends..];
                if !(next.starts_with(b"\n") || next.starts_with(b"\r\n")) {
                    return Err(fault(ends, Lexical::Space));
                }
                at = ends;
                continue;
            }
            "number" => {
                if !number_ok(token) {
                    return Err(fault(start, Lexical::Number));
                }
            }
            "occurrence" => {
                let bound = |b: &str| b.is_empty() || uint_ok(b);
                if let Some((lo, hi)) = token.split_once('*')
                    && !(bound(lo) && bound(hi))
                {
                    return Err(fault(start, Lexical::Number));
                }
            }
            "text" => {
                if let Some(bad) = text_fault(&token[1..token.len() - 1]) {
                    return Err(fault(start + 1 + bad, Lexical::Text));
                }
            }
            "bytes" => {
                if let Some(bad) = bytes_fault(token) {
                    return Err(fault(start + bad, Lexical::Bytes));
                }
            }
            _ => {}
        }
        at = leaf.end_byte();
    }
    space(b, at, b.len()).map_err(|o| fault(o, Lexical::Space))?;
    structure(src, root, &fault)
}

/// Check that `b[from..to]` is CDDL whitespace (space, LF, CR LF), giving
/// the offset of the first byte that is not.
const fn space(b: &[u8], from: usize, to: usize) -> Result<(), usize> {
    let mut i = from;
    while i < to {
        match b[i] {
            b' ' | b'\n' => i += 1,
            b'\r' if i + 1 < to && b[i + 1] == b'\n' => i += 2,
            _ => return Err(i),
        }
    }
    Ok(())
}

/// Whether `ch` is a `PCHAR` of the ABNF.
const fn pchar(ch: char) -> bool {
    matches!(ch, '\x20'..='\x7e') || nonascii(ch)
}

/// Whether `ch` is a `NONASCII` of the ABNF.
const fn nonascii(ch: char) -> bool {
    matches!(ch, '\u{a0}'..='\u{d7ff}' | '\u{e000}'..='\u{10fffd}')
}

/// Whether `t` is a `uint` of the ABNF.
fn uint_ok(t: &str) -> bool {
    match t.as_bytes() {
        [b'0', b'x', hex @ ..] => !hex.is_empty() && hex.iter().all(u8::is_ascii_hexdigit),
        [b'0', b'b', bin @ ..] => !bin.is_empty() && bin.iter().all(|c| matches!(c, b'0' | b'1')),
        [b'0'] => true,
        [first, rest @ ..] => (b'1'..=b'9').contains(first) && rest.iter().all(u8::is_ascii_digit),
        [] => false,
    }
}

/// Whether a number token of the grammar is a `number` of the ABNF: the
/// grammar admits leading zeros and a hexadecimal fraction with no
/// exponent.
fn number_ok(t: &str) -> bool {
    let unsigned = t.strip_prefix('-').unwrap_or(t);
    if let Some(hex) = unsigned.strip_prefix("0x") {
        return !hex.contains('.') || hex.contains('p');
    }
    if unsigned.starts_with("0b") {
        return true;
    }
    let int_end = unsigned
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(unsigned.len());
    uint_ok(&unsigned[..int_end])
}

/// The offset in `body` of the first character or escape a text string
/// does not admit.
fn text_fault(body: &str) -> Option<usize> {
    let mut chars = body.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        if ch == '\\' {
            if !escape(&mut chars, false) {
                return Some(i);
            }
        } else if !(matches!(ch, '\x20'..='\x21' | '\x23'..='\x5b' | '\x5d'..='\x7e')
            || nonascii(ch))
        {
            return Some(i);
        }
    }
    None
}

/// Read the escape after a backslash, reporting whether the ABNF admits
/// it; `quote` admits `\'`, as a byte string does.
fn escape(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>, quote: bool) -> bool {
    match chars.next().map(|(_, c)| c) {
        Some('"' | '/' | '\\' | 'b' | 'f' | 'n' | 'r' | 't') => true,
        Some('\'') => quote,
        Some('u') => hexchar(chars),
        _ => false,
    }
}

/// Read the `hexchar` after `\u`, reporting whether the ABNF admits it.
fn hexchar(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> bool {
    if chars.peek().map(|(_, c)| *c) == Some('{') {
        chars.next();
        let mut digits = String::new();
        loop {
            match chars.next().map(|(_, c)| c) {
                Some('}') => break,
                Some(c) if c.is_ascii_hexdigit() => digits.push(c),
                _ => return false,
            }
        }
        let significant = digits.trim_start_matches('0');
        if digits.is_empty() {
            return false;
        }
        if significant.is_empty() {
            return true;
        }
        return significant.len() <= 6
            && u32::from_str_radix(significant, 16)
                .is_ok_and(|v| v <= 0x10_ffff && !(0xd800..=0xdfff).contains(&v));
    }
    let Some(v) = four_hex(chars) else {
        return false;
    };
    match v {
        0xd800..=0xdbff => {
            chars.next().map(|(_, c)| c) == Some('\\')
                && chars.next().map(|(_, c)| c) == Some('u')
                && four_hex(chars).is_some_and(|low| (0xdc00..=0xdfff).contains(&low))
        }
        0xdc00..=0xdfff => false,
        _ => true,
    }
}

/// Four hexadecimal digits, as a number.
fn four_hex(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> Option<u32> {
    let mut v = 0;
    for _ in 0..4 {
        let d = chars.next()?.1.to_digit(16)?;
        v = v * 16 + d;
    }
    Some(v)
}

/// The offset in the byte string token `token` of the first character,
/// escape or content the ABNF and RFC 8610 Section 3.1 do not admit.
fn bytes_fault(token: &str) -> Option<usize> {
    let open = token.find('\'')?;
    let prefix = &token[..open];
    let body = &token[open + 1..token.len() - 1];
    let mut chars = body.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        let ok = match ch {
            '\\' => escape(&mut chars, true),
            '\n' => true,
            '\r' => chars.next_if(|(_, c)| *c == '\n').is_some(),
            c => matches!(c, '\x20'..='\x26' | '\x28'..='\x5b' | '\x5d'..='\x7e') || nonascii(c),
        };
        if !ok {
            return Some(open + 1 + i);
        }
    }
    let content = qualified_content(body);
    let valid = match prefix {
        "h" => content.len().is_multiple_of(2) && content.bytes().all(|c| c.is_ascii_hexdigit()),
        "b64" => base64_ok(&content),
        _ => true,
    };
    (!valid).then_some(open)
}

/// The content of a prefixed byte string with its whitespace and comments
/// removed.
fn qualified_content(body: &str) -> String {
    let mut out = String::new();
    let mut in_comment = false;
    for ch in body.chars() {
        match ch {
            '\n' => in_comment = false,
            _ if in_comment => {}
            ';' => in_comment = true,
            ' ' | '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether `content` is base64 or base64url (RFC 4648 Sections 4 and 5),
/// padded or not.
fn base64_ok(content: &str) -> bool {
    let data = content.trim_end_matches('=');
    let padding = content.len() - data.len();
    let standard = data.bytes().any(|c| c == b'+' || c == b'/');
    let url = data.bytes().any(|c| c == b'-' || c == b'_');
    if standard && url {
        return false;
    }
    if !data
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'-' | b'_'))
    {
        return false;
    }
    if data.len() % 4 == 1 {
        return false;
    }
    padding == 0 || (padding <= 2 && content.len().is_multiple_of(4))
}

/// The lexical checks that look at more than one token: tags, generic
/// parameters and arguments, and cuts, in document order.
fn structure(src: &str, root: Node<'_>, fault: &dyn Fn(usize, Lexical) -> CddlError) -> R<()> {
    let mut stack = vec![root];
    let mut found: Option<(usize, Lexical)> = None;
    let mut note = |offset: usize, kind: Lexical| {
        if found.is_none_or(|(o, _)| offset < o) {
            found = Some((offset, kind));
        }
    };
    while let Some(node) = stack.pop() {
        match node.kind() {
            "tagged" => {
                if !tag_ok(src, node) {
                    note(node.start_byte(), Lexical::Tag);
                }
            }
            "rule" => {
                if let (Some(name), Some(params)) = (
                    node.child_by_field_name("name"),
                    node.child_by_field_name("parameters"),
                ) && params.start_byte() != name.end_byte()
                {
                    note(params.start_byte(), Lexical::Generic);
                }
            }
            "reference" => {
                let mut c = node.walk();
                let parts: Vec<Node<'_>> = node.children(&mut c).collect();
                if let (Some(name), Some(args)) = (
                    parts.first(),
                    parts.iter().find(|p| p.kind() == "generic_args"),
                ) && args.start_byte() != name.end_byte()
                {
                    note(args.start_byte(), Lexical::Generic);
                }
            }
            "member_key" => {
                let mut c = node.walk();
                let parts: Vec<Node<'_>> = node.children(&mut c).collect();
                if let Some(cut) = parts.iter().find(|p| p.kind() == "cut")
                    && parts.last().is_some_and(|p| p.kind() == ":")
                {
                    note(cut.start_byte(), Lexical::Cut);
                }
            }
            _ => {}
        }
        let mut c = node.walk();
        stack.extend(node.children(&mut c));
    }
    match found {
        Some((offset, kind)) => Err(fault(offset, kind)),
        None => Ok(()),
    }
}

/// Whether a `tagged` node has a form the ABNF admits: `#`, `#d`,
/// `#d.uint`, `#6[.uint](type)`, `#6.<type>(type)` or `#7.<type>`.
fn tag_ok(src: &str, node: Node<'_>) -> bool {
    let mut c = node.walk();
    let parts: Vec<Node<'_>> = node.children(&mut c).collect();
    let Some(tag) = parts.first() else {
        return false;
    };
    let head = parts.iter().any(|p| p.kind() == "<");
    let content = parts.iter().any(|p| p.kind() == "(");
    let rest = &text(src, *tag)[1..];
    let Some(major) = rest.chars().next() else {
        return !head && !content;
    };
    match rest[1..].strip_prefix('.') {
        None => !head && (!content || major == '6'),
        Some("") => {
            head && match major {
                '6' => content,
                '7' => !content,
                _ => false,
            }
        }
        Some(number) => !head && uint_ok(number) && (!content || major == '6'),
    }
}

/// The text of `node`.
fn text<'s>(src: &'s str, node: Node<'_>) -> &'s str {
    &src[node.start_byte()..node.end_byte()]
}

// ---------------------------------------------------------------------------
// The document as the reader sees it.
// ---------------------------------------------------------------------------

/// How a rule assigns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Assign {
    /// `=`.
    Define,
    /// `/=`.
    Types,
    /// `//=`.
    Groups,
}

/// A rule as written.
#[derive(Clone, Debug)]
struct Rule {
    name: String,
    offset: usize,
    params: Vec<String>,
    assign: Assign,
    entry: Entry,
    /// The tokens of the right-hand side, comments left out, to compare two
    /// definitions.
    tokens: Vec<String>,
}

/// A group entry.
#[derive(Clone, Debug)]
struct Entry {
    occurrence: Option<String>,
    key: Option<Key>,
    ty: Type,
}

/// The key of an entry.
#[derive(Clone, Debug)]
enum Key {
    /// A bareword or literal before `:`, as written.
    Text(String),
    /// A type before `=>`, and whether a cut precedes the arrow.
    Type(Box<Type1>, bool),
}

/// A type: its alternatives.
#[derive(Clone, Debug)]
struct Type(Vec<Type1>);

/// A type with an optional range or control operator.
#[derive(Clone, Debug)]
struct Type1 {
    left: Type2,
    op: Option<(Op, Type2)>,
}

/// A range or control operator.
#[derive(Clone, Debug)]
enum Op {
    Range(&'static str),
    Control(String, usize),
}

/// A name as written, with its offset and generic arguments.
#[derive(Clone, Debug)]
struct NameUse {
    name: String,
    offset: usize,
    args: Vec<Type1>,
}

/// The alternatives of a group, each a list of entries.
type Group = Vec<Vec<Entry>>;

/// A `type2` of the ABNF.
#[derive(Clone, Debug)]
enum Type2 {
    Value(String),
    Name(NameUse),
    Paren(Group, usize),
    Map(Group),
    Array(Group),
    Unwrap(NameUse),
    ChoiceFromGroup(Group),
    ChoiceFromName(NameUse),
    Tag {
        major: Option<char>,
        number: Option<String>,
        head: Option<Box<Type>>,
        content: Option<Box<Type>>,
    },
}

/// The rules of the document, in source order.
fn rules(src: &str, root: Node<'_>) -> R<Vec<Rule>> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        if node.kind() != "rule" {
            continue;
        }
        let name = node
            .child_by_field_name("name")
            .map(|n| text(src, n).to_owned())
            .unwrap_or_default();
        let fault = |offset: usize, kind: CddlErrorKind| CddlError {
            rule: name.clone(),
            offset,
            kind,
        };
        let params = node
            .child_by_field_name("parameters")
            .map_or_else(Vec::new, |p| {
                let mut c = p.walk();
                p.named_children(&mut c)
                    .map(|n| text(src, n).to_owned())
                    .collect()
            });
        let assign = match node.child_by_field_name("operator").map(|n| text(src, n)) {
            Some("/=") => Assign::Types,
            Some("//=") => Assign::Groups,
            _ => Assign::Define,
        };
        let value = node.child_by_field_name("value").ok_or_else(|| {
            fault(
                node.start_byte(),
                CddlErrorKind::Syntax("a rule has no value"),
            )
        })?;
        let mut tree = TreeReader { src, rule: &name };
        let entry = tree.entry(value, 0)?;
        let tokens = leaf_texts(src, value);
        out.push(Rule {
            offset: node.start_byte(),
            name,
            params,
            assign,
            entry,
            tokens,
        });
    }
    if out.is_empty() {
        return Err(CddlError {
            rule: String::new(),
            offset: src.len(),
            kind: CddlErrorKind::NoRule,
        });
    }
    Ok(out)
}

/// The texts of the leaves under `node`, comments left out.
fn leaf_texts(src: &str, node: Node<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let mut cursor = node.walk();
    'walk: loop {
        let at = cursor.node();
        if at.child_count() == 0 {
            if at.kind() != "comment" {
                out.push(text(src, at).to_owned());
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.node() == node {
                break 'walk;
            }
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    out
}

/// Reads the syntax tree of one rule into its [`Entry`].
struct TreeReader<'a> {
    src: &'a str,
    rule: &'a str,
}

impl TreeReader<'_> {
    fn fault(&self, offset: usize, kind: CddlErrorKind) -> CddlError {
        CddlError {
            rule: self.rule.to_owned(),
            offset,
            kind,
        }
    }

    /// The depth of a `type2` inside one at `depth`, refusing one deeper
    /// than [`MAX_NESTING`].
    fn deeper(&self, node: Node<'_>, depth: usize) -> R<usize> {
        if depth >= MAX_NESTING {
            return Err(self.fault(node.start_byte(), CddlErrorKind::Nesting));
        }
        Ok(depth + 1)
    }

    fn named(node: Node<'_>) -> Vec<Node<'_>> {
        let mut c = node.walk();
        node.named_children(&mut c)
            .filter(|n| n.kind() != "comment")
            .collect()
    }

    fn entry(&mut self, node: Node<'_>, depth: usize) -> R<Entry> {
        let occurrence = node
            .child_by_field_name("occurrence")
            .map(|n| text(self.src, n).to_owned());
        let key = match node.child_by_field_name("key") {
            Some(k) => Some(self.key(k, depth)?),
            None => None,
        };
        let ty = node.child_by_field_name("type").ok_or_else(|| {
            self.fault(
                node.start_byte(),
                CddlErrorKind::Syntax("an entry has no type"),
            )
        })?;
        Ok(Entry {
            occurrence,
            key,
            ty: self.ty(ty, depth)?,
        })
    }

    fn key(&mut self, node: Node<'_>, depth: usize) -> R<Key> {
        let mut c = node.walk();
        let parts: Vec<Node<'_>> = node
            .children(&mut c)
            .filter(|n| n.kind() != "comment")
            .collect();
        let arrow = parts.last().is_some_and(|p| p.kind() == "=>");
        let first = parts[0];
        if arrow {
            let cut = parts.iter().any(|p| p.kind() == "cut");
            Ok(Key::Type(Box::new(self.ty1(first, depth)?), cut))
        } else {
            Ok(Key::Text(text(self.src, first).to_owned()))
        }
    }

    fn ty(&mut self, node: Node<'_>, depth: usize) -> R<Type> {
        Self::named(node)
            .into_iter()
            .map(|n| self.ty1(n, depth))
            .collect::<R<_>>()
            .map(Type)
    }

    fn ty1(&mut self, node: Node<'_>, depth: usize) -> R<Type1> {
        let parts = Self::named(node);
        let left = self.ty2(parts[0], depth)?;
        let op = match parts.get(1) {
            Some(op) => {
                let right = self.ty2(parts[2], depth)?;
                let op = if op.kind() == "range_operator" {
                    Op::Range(if text(self.src, *op) == "..." {
                        "..."
                    } else {
                        ".."
                    })
                } else {
                    Op::Control(text(self.src, *op).to_owned(), op.start_byte())
                };
                Some((op, right))
            }
            None => None,
        };
        Ok(Type1 { left, op })
    }

    fn name(&mut self, node: Node<'_>, depth: usize) -> R<NameUse> {
        let parts = Self::named(node);
        let args = match parts.get(1) {
            Some(args) => Self::named(*args)
                .into_iter()
                .map(|a| self.ty1(a, depth))
                .collect::<R<_>>()?,
            None => Vec::new(),
        };
        Ok(NameUse {
            name: text(self.src, parts[0]).to_owned(),
            offset: node.start_byte(),
            args,
        })
    }

    fn group_of(&mut self, node: Node<'_>, depth: usize) -> R<Group> {
        Self::named(node)
            .into_iter()
            .find(|n| n.kind() == "group")
            .map_or_else(|| Ok(vec![Vec::new()]), |group| self.group(group, depth))
    }

    fn group(&mut self, node: Node<'_>, depth: usize) -> R<Group> {
        Self::named(node)
            .into_iter()
            .map(|choice| {
                Self::named(choice)
                    .into_iter()
                    .map(|e| self.entry(e, depth))
                    .collect::<R<Vec<_>>>()
            })
            .collect()
    }

    fn ty2(&mut self, node: Node<'_>, depth: usize) -> R<Type2> {
        let depth = self.deeper(node, depth)?;
        Ok(match node.kind() {
            "number" | "text" | "bytes" => Type2::Value(text(self.src, node).to_owned()),
            "reference" => Type2::Name(self.name(node, depth)?),
            "parenthesized" => Type2::Paren(self.group_of(node, depth)?, node.start_byte()),
            "map" => Type2::Map(self.group_of(node, depth)?),
            "array" => Type2::Array(self.group_of(node, depth)?),
            "unwrap" => {
                let target = Self::named(node)[0];
                Type2::Unwrap(self.name(target, depth)?)
            }
            "choice_from" => {
                let target = Self::named(node)[0];
                if target.kind() == "parenthesized" {
                    Type2::ChoiceFromGroup(self.group_of(target, depth)?)
                } else {
                    Type2::ChoiceFromName(self.name(target, depth)?)
                }
            }
            "tagged" => {
                let mut c = node.walk();
                let parts: Vec<Node<'_>> = node
                    .children(&mut c)
                    .filter(|n| n.kind() != "comment")
                    .collect();
                let tag = text(self.src, parts[0]);
                let major = tag[1..].chars().next();
                let number = tag
                    .get(2..)
                    .and_then(|r| r.strip_prefix('.'))
                    .filter(|n| !n.is_empty())
                    .map(str::to_owned);
                let mut head = None;
                let mut content = None;
                let mut k = 1;
                while k < parts.len() {
                    match parts[k].kind() {
                        "<" => {
                            head = Some(Box::new(self.ty(parts[k + 1], depth)?));
                            k += 3;
                        }
                        "(" => {
                            content = Some(Box::new(self.ty(parts[k + 1], depth)?));
                            k += 3;
                        }
                        _ => k += 1,
                    }
                }
                Type2::Tag {
                    major,
                    number,
                    head,
                    content,
                }
            }
            other => {
                return Err(self.fault(
                    node.start_byte(),
                    CddlErrorKind::Build(format!("an unexpected {other} node")),
                ));
            }
        })
    }
}

// ---------------------------------------------------------------------------
// From rules to the schema.
// ---------------------------------------------------------------------------

/// What a rule, merged over its definition and extensions, defines.
#[derive(Clone, Debug)]
enum Shape {
    /// A type: its alternatives.
    Type(Vec<Type1>),
    /// A group: its alternatives.
    Group(Group),
}

/// The alternatives of the group an entry stands for, when it is a lone
/// parenthesised group with no occurrence or key.
const fn lone_group(entry: &Entry) -> Option<&Group> {
    if entry.occurrence.is_some() || entry.key.is_some() {
        return None;
    }
    match entry.ty.0.as_slice() {
        [
            Type1 {
                left: Type2::Paren(group, _),
                op: None,
            },
        ] => Some(group),
        _ => None,
    }
}

/// Whether `entry` is a type alone: no occurrence and no key.
const fn plain(entry: &Entry) -> bool {
    entry.occurrence.is_none() && entry.key.is_none()
}

/// The shape of a group, its parentheses unwrapped.
///
/// A group of one alternative of one entry with no occurrence or key is that entry's type,
/// unless that type is itself a parenthesised group, which is unwrapped in
/// turn.
fn shape_of_group(group: &Group) -> Shape {
    let mut group = group;
    loop {
        match group.as_slice() {
            [alt] if alt.len() == 1 && plain(&alt[0]) => match lone_group(&alt[0]) {
                Some(inner) => group = inner,
                None => return Shape::Type(alt[0].ty.0.clone()),
            },
            _ => return Shape::Group(group.clone()),
        }
    }
}

/// The shape of an entry standing alone: a rule's right-hand side, or an
/// entry with no key.
fn shape_of_entry(entry: &Entry) -> Shape {
    if plain(entry) {
        lone_group(entry).map_or_else(|| Shape::Type(entry.ty.0.clone()), shape_of_group)
    } else {
        Shape::Group(vec![vec![entry.clone()]])
    }
}

/// A rule merged over its definition and extensions.
struct Merged {
    name: String,
    params: Vec<String>,
    shape: Shape,
}

/// A vertex, edge or constraint to add, in order.
#[derive(Default)]
struct Plan {
    vertices: Vec<(String, String)>,
    edges: Vec<(String, String, &'static str, Option<String>)>,
    constraints: Vec<(String, &'static str, String)>,
}

/// What a name refers to.
#[derive(Clone)]
enum Target {
    /// A rule, with its number of generic parameters.
    Rule(usize),
    /// A generic parameter of the rule being read, by its vertex.
    Param(String),
    /// A prelude type.
    Prelude,
    /// An undefined socket.
    Socket,
}

/// The shape of the rules of one name, in rule order: the type choice of
/// all their types when one is a `/=`, the group choice of all their
/// groups when one is a `//=`, else the one rule's shape.
fn merged_shape(name: &str, rules: &[Rule]) -> R<Shape> {
    let types = rules.iter().any(|r| r.assign == Assign::Types);
    let groups = rules.iter().any(|r| r.assign == Assign::Groups);
    if types {
        let mut alts = Vec::new();
        for rule in rules {
            match shape_of_entry(&rule.entry) {
                Shape::Type(t) => alts.extend(t),
                Shape::Group(_) => {
                    return Err(CddlError {
                        rule: name.to_owned(),
                        offset: rule.offset,
                        kind: CddlErrorKind::Extension(
                            "a type choice extended by a group is not read",
                        ),
                    });
                }
            }
        }
        Ok(Shape::Type(alts))
    } else if groups {
        let mut alts: Group = Vec::new();
        for rule in rules {
            match lone_group(&rule.entry) {
                Some(group) => alts.extend(group.iter().cloned()),
                None => alts.push(vec![rule.entry.clone()]),
            }
        }
        Ok(shape_of_group(&alts))
    } else {
        Ok(rules.first().map_or_else(
            || Shape::Group(vec![Vec::new()]),
            |rule| shape_of_entry(&rule.entry),
        ))
    }
}

/// Builds the schema from the merged rules.
struct Reader {
    merged: Vec<Merged>,
    arity: HashMap<String, usize>,
    sockets: Vec<(String, &'static str)>,
    plan: Plan,
    rule: String,
    params: HashMap<String, String>,
}

impl Reader {
    /// Merge the rules, checking their definitions and extensions in the
    /// order of the rules.
    fn new(rules: Vec<Rule>) -> R<Self> {
        let mut order: Vec<String> = Vec::new();
        let mut by_name: HashMap<String, Vec<Rule>> = HashMap::new();
        for rule in rules {
            let fault = |kind| CddlError {
                rule: rule.name.clone(),
                offset: rule.offset,
                kind,
            };
            if PRELUDE.contains(&rule.name.as_str()) {
                return Err(fault(CddlErrorKind::Prelude(rule.name.clone())));
            }
            if rule.assign != Assign::Define && !rule.params.is_empty() {
                return Err(fault(CddlErrorKind::Extension(
                    "an extension with generic parameters is not read",
                )));
            }
            let earlier = by_name.entry(rule.name.clone()).or_default();
            if earlier.is_empty() {
                order.push(rule.name.clone());
            }
            if rule.assign == Assign::Define
                && let Some(first) = earlier.iter().find(|r| r.assign == Assign::Define)
            {
                if first.tokens != rule.tokens || first.params != rule.params {
                    return Err(fault(CddlErrorKind::Redefined(rule.name.clone())));
                }
                continue;
            }
            let extensions = |a: Assign| earlier.iter().any(|r| r.assign == a);
            if (rule.assign == Assign::Types && extensions(Assign::Groups))
                || (rule.assign == Assign::Groups && extensions(Assign::Types))
            {
                return Err(fault(CddlErrorKind::Extension(
                    "a name extended with both /= and //= is not read",
                )));
            }
            let extends_generic =
                earlier.iter().any(|r| !r.params.is_empty()) && rule.assign != Assign::Define;
            let generic_after_extension = rule.assign == Assign::Define
                && !rule.params.is_empty()
                && earlier.iter().any(|r| r.assign != Assign::Define);
            if extends_generic || generic_after_extension {
                return Err(fault(CddlErrorKind::Extension(
                    "an extension of a generic rule is not read",
                )));
            }
            earlier.push(rule);
        }
        let mut merged = Vec::new();
        for name in order {
            let rules = by_name.remove(&name).unwrap_or_default();
            let params = rules.first().map(|r| r.params.clone()).unwrap_or_default();
            let shape = merged_shape(&name, &rules)?;
            merged.push(Merged {
                name,
                params,
                shape,
            });
        }
        let arity = merged
            .iter()
            .map(|m| (m.name.clone(), m.params.len()))
            .collect();
        Ok(Self {
            merged,
            arity,
            sockets: Vec::new(),
            plan: Plan::default(),
            rule: String::new(),
            params: HashMap::new(),
        })
    }

    fn fault(&self, offset: usize, kind: CddlErrorKind) -> CddlError {
        CddlError {
            rule: self.rule.clone(),
            offset,
            kind,
        }
    }

    fn vertex(&mut self, id: &str, kind: &str) {
        self.plan.vertices.push((id.to_owned(), kind.to_owned()));
    }

    fn edge(&mut self, src: &str, tgt: &str, kind: &'static str, name: Option<String>) {
        self.plan
            .edges
            .push((src.to_owned(), tgt.to_owned(), kind, name));
    }

    fn constraint(&mut self, id: &str, sort: &'static str, value: &str) {
        self.plan
            .constraints
            .push((id.to_owned(), sort, value.to_owned()));
    }

    /// Build the schema: each rule's vertex, its parameters, then its
    /// expression, rule by rule.
    fn build(mut self) -> R<Schema> {
        let merged = std::mem::take(&mut self.merged);
        for rule in &merged {
            self.rule.clone_from(&rule.name);
            self.params = rule
                .params
                .iter()
                .map(|p| (p.clone(), format!("{}<{p}>", rule.name)))
                .collect();
            let kind = self.shape_kind(&rule.shape)?;
            self.vertex(&rule.name, kind);
            for (param, id) in rule
                .params
                .iter()
                .map(|p| (p, format!("{}<{p}>", rule.name)))
            {
                self.vertex(&id, PARAMETER);
                self.edge(&rule.name, &id, "parameter", Some(param.clone()));
            }
            let id = rule.name.clone();
            match &rule.shape {
                Shape::Type(alts) => {
                    if alts.len() == 1
                        && let Some(target) = self.reference(&alts[0])?
                    {
                        self.edge(&id, &target, "variant", Some("0".into()));
                    } else {
                        self.fill_type(alts, &id)?;
                    }
                }
                Shape::Group(group) => self.fill_group(group, &id)?,
            }
        }
        let proto = protocol();
        let mut builder = SchemaBuilder::new(&proto);
        let build = |e: panproto_schema::SchemaError| CddlError {
            rule: String::new(),
            offset: 0,
            kind: CddlErrorKind::Build(e.to_string()),
        };
        for (id, kind) in self
            .sockets
            .iter()
            .map(|(id, kind)| (id.clone(), (*kind).to_owned()))
            .chain(self.plan.vertices.iter().cloned())
        {
            builder = builder.vertex(&id, &kind, None).map_err(build)?;
        }
        for (src, tgt, kind, name) in &self.plan.edges {
            builder = builder
                .edge(src, tgt, kind, name.as_deref())
                .map_err(build)?;
        }
        for (id, sort, value) in &self.plan.constraints {
            builder = builder.constraint(id, sort, value);
        }
        for rule in &merged {
            builder = builder.entry(&rule.name);
        }
        builder.build().map_err(build)
    }

    /// The kind of a rule's own vertex.
    fn shape_kind(&mut self, shape: &Shape) -> R<&'static str> {
        Ok(match shape {
            Shape::Group(_) => GROUP,
            Shape::Type(alts) if alts.len() == 1 => {
                if self.reference(&alts[0])?.is_some() {
                    CHOICE
                } else {
                    self.kind1(&alts[0])?
                }
            }
            Shape::Type(_) => CHOICE,
        })
    }

    /// The vertex a type names directly, when it is a name alone (of a
    /// rule, a parameter or a socket) rather than a vertex of its own.
    fn reference(&mut self, ty: &Type1) -> R<Option<String>> {
        let Type1 {
            left: Type2::Name(name),
            op: None,
        } = ty
        else {
            return Ok(None);
        };
        if !name.args.is_empty() {
            return Ok(None);
        }
        Ok(match self.resolve(name)? {
            Target::Rule(_) | Target::Socket => Some(name.name.clone()),
            Target::Param(id) => Some(id),
            Target::Prelude => None,
        })
    }

    /// What `name` refers to, refusing an undefined name and a wrong number
    /// of generic arguments.
    fn resolve(&mut self, name: &NameUse) -> R<Target> {
        let target = if let Some(id) = self.params.get(&name.name) {
            Target::Param(id.clone())
        } else if let Some(&n) = self.arity.get(&name.name) {
            Target::Rule(n)
        } else if PRELUDE.contains(&name.name.as_str()) {
            Target::Prelude
        } else if name.name.starts_with('$') {
            if !self.sockets.iter().any(|(s, _)| *s == name.name) {
                let kind = if name.name.starts_with("$$") {
                    GROUP
                } else {
                    CHOICE
                };
                self.sockets.push((name.name.clone(), kind));
            }
            Target::Socket
        } else {
            return Err(self.fault(name.offset, CddlErrorKind::Undefined(name.name.clone())));
        };
        let expected = match target {
            Target::Rule(n) => n,
            _ => 0,
        };
        if expected != name.args.len() {
            return Err(self.fault(
                name.offset,
                CddlErrorKind::Arity {
                    name: name.name.clone(),
                    expected,
                    found: name.args.len(),
                },
            ));
        }
        Ok(target)
    }

    /// The kind of the vertex a `type1` that is not a name alone makes.
    fn kind1(&mut self, ty: &Type1) -> R<&'static str> {
        match &ty.op {
            Some((Op::Range(_), _)) => return Ok(RANGE),
            Some((Op::Control(..), _)) => return Ok(CONTROL),
            None => {}
        }
        Ok(match &ty.left {
            Type2::Value(_) => VALUE,
            Type2::Name(name) => {
                if name.args.is_empty() {
                    match self.resolve(name)? {
                        Target::Prelude => PRELUDE
                            .iter()
                            .find(|p| **p == name.name)
                            .copied()
                            .unwrap_or(CHOICE),
                        _ => CHOICE,
                    }
                } else {
                    GENERIC
                }
            }
            Type2::Paren(group, _) => match shape_of_group(group) {
                Shape::Type(alts) if alts.len() == 1 => {
                    if self.reference(&alts[0])?.is_some() {
                        CHOICE
                    } else {
                        self.kind1(&alts[0])?
                    }
                }
                Shape::Type(_) => CHOICE,
                Shape::Group(_) => GROUP,
            },
            Type2::Map(_) => MAP,
            Type2::Array(_) => ARRAY,
            Type2::Unwrap(_) => UNWRAP,
            Type2::ChoiceFromGroup(_) | Type2::ChoiceFromName(_) => CHOICE_FROM,
            Type2::Tag { content, .. } => {
                if content.is_some() {
                    TAGGED
                } else {
                    MAJOR
                }
            }
        })
    }

    /// Point at a value of type `alts` placed at `id`: the vertex a name
    /// alone refers to, or a new vertex `id`. Returns the target.
    fn place_type(&mut self, alts: &[Type1], id: &str) -> R<String> {
        if let [one] = alts
            && let Some(target) = self.reference(one)?
        {
            return Ok(target);
        }
        if let [one] = alts
            && let Type1 {
                left: Type2::Paren(group, offset),
                op: None,
            } = one
        {
            return match shape_of_group(group) {
                Shape::Type(inner) => self.place_type(&inner, id),
                Shape::Group(_) => Err(self.fault(*offset, CddlErrorKind::GroupAsType)),
            };
        }
        let kind = if alts.len() == 1 {
            self.kind1(&alts[0])?
        } else {
            CHOICE
        };
        self.vertex(id, kind);
        self.fill_type(alts, id)?;
        Ok(id.to_owned())
    }

    /// Point at a `type1` placed at `id`.
    fn place1(&mut self, ty: &Type1, id: &str) -> R<String> {
        self.place_type(std::slice::from_ref(ty), id)
    }

    /// Point at a `type2` placed at `id`.
    fn place2(&mut self, ty: &Type2, id: &str) -> R<String> {
        self.place1(
            &Type1 {
                left: ty.clone(),
                op: None,
            },
            id,
        )
    }

    /// Point at the value of an entry with no key placed at `id`: a group
    /// vertex for a parenthesised group, or the type.
    fn place_entry_value(&mut self, entry: &Entry, id: &str) -> R<String> {
        if entry.key.is_none()
            && let [
                Type1 {
                    left: Type2::Paren(group, _),
                    op: None,
                },
            ] = entry.ty.0.as_slice()
        {
            return match shape_of_group(group) {
                Shape::Type(inner) => self.place_type(&inner, id),
                Shape::Group(inner) => {
                    self.vertex(id, GROUP);
                    self.fill_group(&inner, id)?;
                    Ok(id.to_owned())
                }
            };
        }
        self.place_type(&entry.ty.0, id)
    }

    /// Add to the vertex `id` the alternatives or parts of the type `alts`.
    fn fill_type(&mut self, alts: &[Type1], id: &str) -> R<()> {
        if alts.len() > 1 {
            for (i, alt) in alts.iter().enumerate() {
                let target = self.place1(alt, &format!("{id}/{i}"))?;
                self.edge(id, &target, "variant", Some(i.to_string()));
            }
            return Ok(());
        }
        let ty = &alts[0];
        match &ty.op {
            Some((Op::Range(op), right)) => {
                self.constraint(id, "range", op);
                let min = self.place2(&ty.left, &format!("{id}/min"))?;
                self.edge(id, &min, "min", None);
                let max = self.place2(right, &format!("{id}/max"))?;
                self.edge(id, &max, "max", None);
                return Ok(());
            }
            Some((Op::Control(op, offset), right)) => {
                let target = self.place2(&ty.left, &format!("{id}/target"))?;
                if !CONTROL_OPERATORS.contains(&op.as_str()) {
                    return Err(self.fault(*offset, CddlErrorKind::ControlOperator(op.clone())));
                }
                self.constraint(id, "operator", op);
                self.edge(id, &target, "target", None);
                let controller = self.place2(right, &format!("{id}/controller"))?;
                self.edge(id, &controller, "controller", None);
                return Ok(());
            }
            None => {}
        }
        match &ty.left {
            Type2::Value(v) => self.constraint(id, "value", v),
            Type2::Name(name) => {
                self.resolve(name)?;
                if !name.args.is_empty() {
                    self.edge(id, &name.name, "generic", None);
                    for (i, arg) in name.args.iter().enumerate() {
                        let target = self.place1(arg, &format!("{id}<{i}>"))?;
                        self.edge(id, &target, "argument", Some(i.to_string()));
                    }
                }
            }
            Type2::Paren(group, offset) => match shape_of_group(group) {
                Shape::Type(inner) => self.fill_type(&inner, id)?,
                Shape::Group(_) => {
                    return Err(self.fault(*offset, CddlErrorKind::GroupAsType));
                }
            },
            Type2::Map(group) | Type2::Array(group) => self.fill_group(group, id)?,
            Type2::Unwrap(name) => {
                let target = self.place2(&Type2::Name(name.clone()), &format!("{id}/content"))?;
                self.edge(id, &target, "content", None);
            }
            Type2::ChoiceFromName(name) => {
                let target = self.place2(&Type2::Name(name.clone()), &format!("{id}/group"))?;
                self.edge(id, &target, "group", None);
            }
            Type2::ChoiceFromGroup(group) => {
                let gid = format!("{id}/group");
                self.vertex(&gid, GROUP);
                self.fill_group(group, &gid)?;
                self.edge(id, &gid, "group", None);
            }
            Type2::Tag {
                major,
                number,
                head,
                content,
            } => {
                if content.is_none()
                    && let Some(major) = major
                {
                    self.constraint(id, "major", &major.to_string());
                }
                if let Some(number) = number {
                    self.constraint(id, "argument", number);
                }
                if let Some(head) = head {
                    let target = self.place_type(&head.0, &format!("{id}/number"))?;
                    self.edge(id, &target, "number", None);
                }
                if let Some(content) = content {
                    let target = self.place_type(&content.0, &format!("{id}/content"))?;
                    self.edge(id, &target, "content", None);
                }
            }
        }
        Ok(())
    }

    /// Add to the container `id` the entries of `group`, or its
    /// alternatives when it has more than one.
    fn fill_group(&mut self, group: &Group, id: &str) -> R<()> {
        if group.len() > 1 {
            for (j, alt) in group.iter().enumerate() {
                let aid = format!("{id}//{j}");
                self.vertex(&aid, GROUP);
                self.fill_entries(alt, &aid)?;
                self.edge(id, &aid, "alternative", Some(j.to_string()));
            }
            return Ok(());
        }
        self.fill_entries(&group[0], id)
    }

    fn fill_entries(&mut self, entries: &[Entry], id: &str) -> R<()> {
        for (i, entry) in entries.iter().enumerate() {
            let eid = format!("{id}[{i}]");
            self.vertex(&eid, ENTRY);
            if let Some(occurrence) = &entry.occurrence {
                self.constraint(&eid, "occurrence", occurrence);
            }
            match &entry.key {
                Some(Key::Text(key)) => self.constraint(&eid, "key", key),
                Some(Key::Type(key, cut)) => {
                    if *cut {
                        self.constraint(&eid, "cut", "^");
                    }
                    let target = self.place1(key, &format!("{eid}/key"))?;
                    self.edge(&eid, &target, "key", None);
                }
                None => {}
            }
            let value = if entry.key.is_some() || entry.occurrence.is_some() {
                self.place_value_of_keyed(entry, &format!("{eid}/value"))?
            } else {
                self.place_entry_value(entry, &format!("{eid}/value"))?
            };
            self.edge(&eid, &value, "value", None);
            self.edge(id, &eid, "entry", Some(i.to_string()));
        }
        Ok(())
    }

    /// The value of an entry with an occurrence or a key: with a key it is a
    /// type; with an occurrence alone it may be a parenthesised group.
    fn place_value_of_keyed(&mut self, entry: &Entry, id: &str) -> R<String> {
        if entry.key.is_none() {
            let bare = Entry {
                occurrence: None,
                key: None,
                ty: entry.ty.clone(),
            };
            return self.place_entry_value(&bare, id);
        }
        self.place_type(&entry.ty.0, id)
    }
}

// ---------------------------------------------------------------------------
// The canonical writer.
// ---------------------------------------------------------------------------

/// A schema the writer cannot write as CDDL.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CddlWriteError {
    /// A vertex an edge or entry names is missing.
    #[error("no vertex {0}")]
    Missing(String),
    /// A vertex of a kind, or with edges or constraints, the reader does not
    /// make.
    #[error("the vertex {0} has no CDDL text")]
    Malformed(String),
}

/// Write a `cddl` schema as its canonical text: each entry of the schema a
/// rule on its own line, in entry order.
///
/// A type rule is `name = type`, a group rule `name = (group)`, a generic
/// rule's parameters after its name; within a rule, a choice's alternatives
/// are joined by ` / `, a group's entries by `, ` and its alternatives by
/// ` // `, an entry is its occurrence, its key with `:` or `=>`, then its
/// value, and every literal, occurrence and key is written as it was read.
/// A choice inside an operand, a generic argument or a key is
/// parenthesised, as is a range or control inside an operand.
///
/// # Errors
///
/// Returns a [`CddlWriteError`] for a schema the reader does not produce.
pub fn write_cddl(schema: &Schema) -> Result<String, CddlWriteError> {
    let w = Writer { schema };
    let mut out = String::new();
    for rule in &schema.entries {
        let params: Vec<String> = w
            .edges(rule, "parameter")
            .iter()
            .map(|e| e.name.as_deref().unwrap_or_default().to_owned())
            .collect();
        out.push_str(rule);
        if !params.is_empty() {
            out.push('<');
            out.push_str(&params.join(", "));
            out.push('>');
        }
        out.push_str(" = ");
        if w.kind(rule)? == GROUP {
            out.push('(');
            out.push_str(&w.group(rule)?);
            out.push(')');
        } else {
            out.push_str(&w.ty(rule, Ctx::Type, true)?);
        }
        out.push('\n');
    }
    Ok(out)
}

/// Where a type is written, which decides what it must be parenthesised
/// as.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ctx {
    /// An operand of a range or control (`type2`).
    Type2,
    /// A generic argument or a key (`type1`).
    Type1,
    /// A whole type.
    Type,
}

struct Writer<'a> {
    schema: &'a Schema,
}

impl Writer<'_> {
    fn kind(&self, id: &str) -> Result<&str, CddlWriteError> {
        self.schema
            .vertices
            .get(id)
            .map(|v| v.kind.as_ref())
            .ok_or_else(|| CddlWriteError::Missing(id.to_owned()))
    }

    fn edges(&self, id: &str, kind: &str) -> Vec<&panproto_schema::Edge> {
        self.schema
            .outgoing_edges(id)
            .iter()
            .filter(|e| e.kind == kind)
            .collect()
    }

    fn one(&self, id: &str, kind: &str) -> Result<String, CddlWriteError> {
        match self.edges(id, kind).as_slice() {
            [e] => Ok(e.tgt.to_string()),
            _ => Err(CddlWriteError::Malformed(id.to_owned())),
        }
    }

    fn constraint(&self, id: &str, sort: &str) -> Option<String> {
        self.schema
            .constraints
            .get(id)?
            .iter()
            .find(|c| c.sort == sort)
            .map(|c| c.value.clone())
    }

    /// Whether `id` is a name: a rule, a socket or a generic parameter.
    fn named(&self, id: &str) -> Option<String> {
        if self.schema.entries.iter().any(|e| e == id) {
            return Some(id.to_owned());
        }
        if self.kind(id).ok() == Some(PARAMETER) {
            return id
                .split_once('<')
                .map(|(_, p)| p.trim_end_matches('>').to_owned());
        }
        let socket = id.starts_with('$')
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '_' | '$' | '-' | '.'));
        socket.then(|| id.to_owned())
    }

    fn ty(&self, id: &str, ctx: Ctx, definition: bool) -> Result<String, CddlWriteError> {
        if !definition && let Some(name) = self.named(id) {
            return Ok(name);
        }
        let kind = self.kind(id)?;
        let wrap = |text: String, at: Ctx| if ctx < at { format!("({text})") } else { text };
        Ok(match kind {
            CHOICE => {
                let alts: Vec<String> = self
                    .edges(id, "variant")
                    .iter()
                    .map(|e| self.ty(&e.tgt, Ctx::Type1, false))
                    .collect::<Result<_, _>>()?;
                if alts.is_empty() {
                    return Err(CddlWriteError::Malformed(id.to_owned()));
                }
                if alts.len() == 1 {
                    alts[0].clone()
                } else {
                    wrap(alts.join(" / "), Ctx::Type)
                }
            }
            RANGE => {
                let op = self
                    .constraint(id, "range")
                    .ok_or_else(|| CddlWriteError::Malformed(id.to_owned()))?;
                let min = self.ty(&self.one(id, "min")?, Ctx::Type2, false)?;
                let max = self.ty(&self.one(id, "max")?, Ctx::Type2, false)?;
                wrap(format!("{min} {op} {max}"), Ctx::Type1)
            }
            CONTROL => {
                let op = self
                    .constraint(id, "operator")
                    .ok_or_else(|| CddlWriteError::Malformed(id.to_owned()))?;
                let target = self.ty(&self.one(id, "target")?, Ctx::Type2, false)?;
                let controller = self.ty(&self.one(id, "controller")?, Ctx::Type2, false)?;
                wrap(format!("{target} {op} {controller}"), Ctx::Type1)
            }
            VALUE => self
                .constraint(id, "value")
                .ok_or_else(|| CddlWriteError::Malformed(id.to_owned()))?,
            MAP => format!("{{{}}}", self.group(id)?),
            ARRAY => format!("[{}]", self.group(id)?),
            GROUP => format!("({})", self.group(id)?),
            UNWRAP => format!(
                "~{}",
                self.ty(&self.one(id, "content")?, Ctx::Type2, false)?
            ),
            CHOICE_FROM => {
                let target = self.one(id, "group")?;
                if self.named(&target).is_none() && self.kind(&target)? == GROUP {
                    format!("&({})", self.group(&target)?)
                } else {
                    format!("&{}", self.ty(&target, Ctx::Type2, false)?)
                }
            }
            GENERIC => {
                let rule = self.one(id, "generic")?;
                let args: Vec<String> = self
                    .edges(id, "argument")
                    .iter()
                    .map(|e| self.ty(&e.tgt, Ctx::Type1, false))
                    .collect::<Result<_, _>>()?;
                format!("{rule}<{}>", args.join(", "))
            }
            TAGGED | MAJOR => {
                let mut text = String::from("#");
                if kind == TAGGED {
                    text.push('6');
                } else if let Some(major) = self.constraint(id, "major") {
                    text.push_str(&major);
                }
                if let Some(number) = self.constraint(id, "argument") {
                    text.push('.');
                    text.push_str(&number);
                }
                if let [head] = self.edges(id, "number").as_slice() {
                    text.push_str(".<");
                    text.push_str(&self.ty(&head.tgt, Ctx::Type, false)?);
                    text.push('>');
                }
                if kind == TAGGED {
                    text.push('(');
                    text.push_str(&self.ty(&self.one(id, "content")?, Ctx::Type, false)?);
                    text.push(')');
                }
                text
            }
            PARAMETER => return Err(CddlWriteError::Malformed(id.to_owned())),
            prelude if PRELUDE.contains(&prelude) => prelude.to_owned(),
            _ => return Err(CddlWriteError::Malformed(id.to_owned())),
        })
    }

    /// The text of the group held by the container `id`.
    fn group(&self, id: &str) -> Result<String, CddlWriteError> {
        let alternatives = self.edges(id, "alternative");
        if !alternatives.is_empty() {
            return Ok(alternatives
                .iter()
                .map(|e| self.entries(&e.tgt))
                .collect::<Result<Vec<_>, _>>()?
                .join(" // "));
        }
        self.entries(id)
    }

    fn entries(&self, id: &str) -> Result<String, CddlWriteError> {
        Ok(self
            .edges(id, "entry")
            .iter()
            .map(|e| self.entry(&e.tgt))
            .collect::<Result<Vec<_>, _>>()?
            .join(", "))
    }

    fn entry(&self, id: &str) -> Result<String, CddlWriteError> {
        if self.kind(id)? != ENTRY {
            return Err(CddlWriteError::Malformed(id.to_owned()));
        }
        let mut text = String::new();
        if let Some(occurrence) = self.constraint(id, "occurrence") {
            text.push_str(&occurrence);
            text.push(' ');
        }
        let keyed = if let Some(key) = self.constraint(id, "key") {
            text.push_str(&key);
            text.push_str(": ");
            true
        } else if let [key] = self.edges(id, "key").as_slice() {
            text.push_str(&self.ty(&key.tgt, Ctx::Type1, false)?);
            if self.constraint(id, "cut").is_some() {
                text.push_str(" ^");
            }
            text.push_str(" => ");
            true
        } else {
            false
        };
        let value = self.one(id, "value")?;
        if !keyed && self.named(&value).is_none() && self.kind(&value)? == GROUP {
            text.push('(');
            text.push_str(&self.group(&value)?);
            text.push(')');
        } else {
            text.push_str(&self.ty(&value, Ctx::Type, false)?);
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(source: &str) -> CddlError {
        match read_cddl(source.as_bytes()) {
            Ok(reading) => panic!("{source} reads as {:?}", reading.schema.entries),
            Err(error) => error,
        }
    }

    #[test]
    fn a_document_reads_and_writes_its_canonical_text() {
        let source =
            "; people\nperson = {\n  name: tstr  ; the name\n  ? age: 0..120\n}\nid = person\n";
        let reading = read_cddl(source.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(reading.schema.protocol, "cddl");
        let entries: Vec<&str> = reading.schema.entries.iter().map(AsRef::as_ref).collect();
        assert_eq!(entries, ["person", "id"]);
        let text = write_cddl(&reading.schema).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            text,
            "person = {name: tstr, ? age: 0 .. 120}\nid = person\n"
        );
        let again = read_cddl(text.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            panproto_schema::canonical_bytes(&again.schema),
            panproto_schema::canonical_bytes(&reading.schema)
        );
    }

    #[test]
    fn refusals_name_the_rule_and_the_offset() {
        assert_eq!(
            read_cddl(b"a = \xff\n").err().map(|e| e.kind),
            Some(CddlErrorKind::Encoding)
        );
        let lexical = refusal("a = int\nb = [int,\tint]\n");
        assert_eq!(
            (lexical.rule.as_str(), lexical.offset, &lexical.kind),
            ("b", 17, &CddlErrorKind::Lexical(Lexical::Space))
        );
        let undefined = refusal("a = {x: b}\n");
        assert_eq!(
            (undefined.rule.as_str(), &undefined.kind),
            ("a", &CddlErrorKind::Undefined("b".into()))
        );
        let arity = refusal("a = p<int>\np<k, v> = [k, v]\n");
        assert_eq!(
            arity.kind,
            CddlErrorKind::Arity {
                name: "p".into(),
                expected: 2,
                found: 1
            }
        );
        assert_eq!(
            refusal("a = [int // // tstr]\n").kind,
            CddlErrorKind::NotRead(NotRead::EmptyGroupChoice)
        );
        let deep = format!("a = {}int{}\n", "[".repeat(300), "]".repeat(300));
        assert_eq!(refusal(&deep).kind, CddlErrorKind::Nesting);
    }

    #[test]
    fn the_writer_refuses_a_schema_no_document_reads_as() {
        let reading = read_cddl(b"a = [int]\n").unwrap_or_else(|e| panic!("{e}"));
        let mut schema = reading.schema;
        schema.entries.push("missing".into());
        assert_eq!(
            write_cddl(&schema),
            Err(CddlWriteError::Missing("missing".into()))
        );
    }
}
