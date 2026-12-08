//! CDDL (RFC 8610) protocol definition, and a reader and writer of the part
//! of CDDL a `cddl` schema carries exactly.
//!
//! Uses Group A theory: constrained multigraph + W-type.
//!
//! [`parse_cddl`](crate::data_schema::cddl::parse_cddl) reads rules
//! `name = type` whose types are the prelude types `any`, `uint`, `int`,
//! `float`, `tstr` (`text`), `bstr` (`bytes`), `bool` and `null` (`nil`),
//! names of other rules, maps and arrays of entries, and choices of these
//! with `/`. A map entry has a text key (`name:` or `"name":`) and an array
//! entry may have a bareword name; an entry is required unless it is marked
//! `?`. Every other construct of RFC 8610 is refused with a
//! [`CddlError`](crate::data_schema::cddl::CddlError) that names it, so a
//! reading never drops part of the document.

use std::collections::HashMap;
use std::hash::BuildHasher;

use panproto_gat::{Name, Theory};
use panproto_schema::{Edge, EdgeRule, Protocol, Schema, SchemaBuilder};

use crate::error::ProtocolError;
use crate::theories;

/// Returns the CDDL protocol definition.
#[must_use]
pub fn protocol() -> Protocol {
    let mut protocol = Protocol {
        name: "cddl".into(),
        schema_theory: "ThCddlSchema".into(),
        instance_theory: "ThCddlInstance".into(),
        edge_rules: edge_rules(),
        obj_kinds: vec![
            "rule".into(),
            "group".into(),
            "map".into(),
            "array".into(),
            "choice".into(),
            "uint".into(),
            "int".into(),
            "float".into(),
            "tstr".into(),
            "bstr".into(),
            "bool".into(),
            "null".into(),
            "any".into(),
            "bytes".into(),
            "text".into(),
            "tagged".into(),
        ],
        constraint_sorts: vec!["size".into(), "range".into(), "default".into()],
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

/// The CDDL construct a refusal names.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CddlErrorKind {
    /// The text is not CDDL: the token found cannot stand here.
    #[error("expected {expected}, found {found}")]
    Syntax {
        /// What the grammar expects here.
        expected: &'static str,
        /// The token found, as written, or `end of input`.
        found: String,
    },
    /// A control operator (`.size`, `.bits`, `.regexp`, `.default` and the
    /// rest of RFC 8610 and RFC 9165), named with its point.
    #[error("the control operator {0} is not read")]
    ControlOperator(String),
    /// A range (`0..10`, `0...10`).
    #[error("the range operator {0} is not read")]
    Range(String),
    /// A literal value (a number, a text or byte string) used as a type.
    #[error("the literal value {0} as a type is not read")]
    Literal(String),
    /// An occurrence indicator other than `?` (`*`, `+`, `n*m`).
    #[error("the occurrence indicator {0} is not read")]
    Occurrence(String),
    /// A group construct: a group choice (`//`), a parenthesised group or
    /// type, a group rule, or an entry of a map with no key, which includes
    /// a group.
    #[error("the group construct {0} is not read")]
    Group(&'static str),
    /// A socket (`$name`, `$$name`) or an extending assignment (`/=`,
    /// `//=`).
    #[error("the socket or extending assignment {0} is not read")]
    Socket(String),
    /// A generic rule or generic arguments (`<...>`).
    #[error("generic parameters or arguments are not read")]
    Generic,
    /// A type operator: an unwrap (`~`), a choice from a group (`&`) or a
    /// tag (`#6.32(tstr)`, `#7.25`).
    #[error("the type operator {0} is not read")]
    Operator(&'static str),
    /// A member key that is not a bareword or a text string without
    /// escapes, or a key given with `=>`.
    #[error("the member key {0} is not read")]
    Key(String),
    /// A prelude type with no vertex kind (`nint`, `float16`, `tdate`,
    /// `true` and the rest).
    #[error("the prelude type {0} is not read")]
    PreludeType(String),
    /// A name that no rule of the document and no prelude type defines.
    #[error("no rule defines {0}")]
    Undefined(String),
    /// A rule defined twice, or a prelude type defined by a rule.
    #[error("the rule {0} is defined twice")]
    Duplicate(String),
    /// A map with two entries of one key.
    #[error("the key {0} is given twice in one map")]
    DuplicateKey(String),
}

/// Why [`parse_cddl`] refused a document: the construct, and the byte
/// offset of the token that introduces it. The reader stops at the first
/// refusal in source order.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("CDDL refused at byte {offset}: {kind}")]
pub struct CddlError {
    /// The byte offset of the token at fault.
    pub offset: usize,
    /// What is refused.
    pub kind: CddlErrorKind,
}

impl From<CddlError> for ProtocolError {
    fn from(error: CddlError) -> Self {
        Self::Cddl(Box::new(error))
    }
}

/// The prelude types the reader reads, with the vertex kind of each.
const PRELUDE_KINDS: &[(&str, &str)] = &[
    ("any", "any"),
    ("uint", "uint"),
    ("int", "int"),
    ("float", "float"),
    ("tstr", "tstr"),
    ("text", "tstr"),
    ("bstr", "bstr"),
    ("bytes", "bstr"),
    ("bool", "bool"),
    ("null", "null"),
    ("nil", "null"),
];

/// The other prelude types of RFC 8610 Appendix D, which the reader
/// refuses.
const PRELUDE_REFUSED: &[&str] = &[
    "nint",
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
    "false",
    "true",
    "undefined",
];

/// A token of CDDL text.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    /// A name (`id` of RFC 8610).
    Id(String),
    /// A text string, with its content when it has no escape.
    Text(Option<String>),
    /// A number or byte string, as written.
    Value(String),
    /// Punctuation, as written.
    Punct(&'static str),
    /// A control operator, as written with its point.
    Control(String),
}

/// The punctuation of CDDL, longest first.
const PUNCT: &[&str] = &[
    "//=", "...", "/=", "//", "=>", "..", "=", "/", "{", "}", "[", "]", "(", ")", "<", ">", ",",
    ":", "?", "*", "+", "~", "&", "#", "^",
];

/// Whether `c` may start a CDDL name (`EALPHA`).
const fn ealpha(c: u8) -> bool {
    c.is_ascii_alphabetic() || matches!(c, b'@' | b'_' | b'$')
}

/// Split `input` into tokens with their byte offsets, skipping blanks and
/// `;` comments.
fn tokenize(input: &str) -> Result<Vec<(usize, Tok)>, CddlError> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b';' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if ealpha(c) {
            let start = i;
            i += 1;
            loop {
                let run = bytes[i..]
                    .iter()
                    .take_while(|b| matches!(b, b'-' | b'.'))
                    .count();
                match bytes.get(i + run) {
                    Some(&n) if ealpha(n) || n.is_ascii_digit() => i += run + 1,
                    _ => break,
                }
            }
            let word = &input[start..i];
            // A byte string prefix: `h'..'` or `b64'..'`.
            if matches!(word, "h" | "b64") && bytes.get(i) == Some(&b'\'') {
                let end = quoted_end(bytes, i, b'\'').ok_or_else(|| unterminated(i))?;
                out.push((start, Tok::Value(input[start..end].to_owned())));
                i = end;
            } else {
                out.push((start, Tok::Id(word.to_owned())));
            }
        } else if c == b'"' {
            let end = quoted_end(bytes, i, b'"').ok_or_else(|| unterminated(i))?;
            let content = &input[i + 1..end - 1];
            out.push((
                i,
                Tok::Text((!content.contains('\\')).then(|| content.to_owned())),
            ));
            i = end;
        } else if c == b'\'' {
            let end = quoted_end(bytes, i, b'\'').ok_or_else(|| unterminated(i))?;
            out.push((i, Tok::Value(input[i..end].to_owned())));
            i = end;
        } else if c.is_ascii_digit()
            || (c == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || (bytes[i] == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
                    || (matches!(bytes[i], b'+' | b'-')
                        && matches!(bytes[i - 1], b'e' | b'E' | b'p' | b'P')))
            {
                i += 1;
            }
            out.push((start, Tok::Value(input[start..i].to_owned())));
        } else if c == b'.' && bytes.get(i + 1).copied().is_some_and(ealpha) {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_' | b'@'))
            {
                i += 1;
            }
            out.push((start, Tok::Control(input[start..i].to_owned())));
        } else if let Some(p) = PUNCT.iter().find(|p| input[i..].starts_with(**p)) {
            out.push((i, Tok::Punct(p)));
            i += p.len();
        } else {
            let found = input[i..]
                .chars()
                .next()
                .map(String::from)
                .unwrap_or_default();
            return Err(CddlError {
                offset: i,
                kind: CddlErrorKind::Syntax {
                    expected: "a CDDL token",
                    found,
                },
            });
        }
    }
    Ok(out)
}

/// The offset just past the closing `quote` of the string opening at
/// `start`, honouring backslash escapes.
const fn quoted_end(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// The refusal of a string with no closing quote.
const fn unterminated(offset: usize) -> CddlError {
    CddlError {
        offset,
        kind: CddlErrorKind::Syntax {
            expected: "a closing quote",
            found: String::new(),
        },
    }
}

/// A type the reader reads.
#[derive(Clone, Debug)]
enum Ty {
    /// A prelude type, by its vertex kind.
    Prim(&'static str),
    /// A rule, by name, with the offset of the name.
    Ref(String, usize),
    /// A map of entries.
    Map(Vec<Entry>),
    /// An array of entries.
    Array(Vec<Entry>),
    /// A choice of two or more types.
    Choice(Vec<Self>),
}

/// An entry of a map or an array.
#[derive(Clone, Debug)]
struct Entry {
    /// Whether the entry is marked `?`.
    optional: bool,
    /// The byte offset of the entry's key, or of its type when it has none.
    offset: usize,
    /// The key of a map entry or the name of an array entry.
    key: Option<String>,
    /// The type of the entry's value.
    ty: Ty,
}

/// A recursive-descent reader over the tokens.
struct Reader {
    toks: Vec<(usize, Tok)>,
    at: usize,
    end: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at).map(|(_, t)| t)
    }

    fn peek2(&self) -> Option<&Tok> {
        self.toks.get(self.at + 1).map(|(_, t)| t)
    }

    fn offset(&self) -> usize {
        self.toks.get(self.at).map_or(self.end, |(o, _)| *o)
    }

    fn found(&self) -> String {
        match self.peek() {
            None => "end of input".to_owned(),
            Some(Tok::Id(s) | Tok::Value(s) | Tok::Control(s)) => s.clone(),
            Some(Tok::Text(_)) => "a text string".to_owned(),
            Some(Tok::Punct(p)) => (*p).to_owned(),
        }
    }

    fn fail<T>(&self, kind: CddlErrorKind) -> Result<T, CddlError> {
        Err(CddlError {
            offset: self.offset(),
            kind,
        })
    }

    fn syntax<T>(&self, expected: &'static str) -> Result<T, CddlError> {
        self.fail(CddlErrorKind::Syntax {
            expected,
            found: self.found(),
        })
    }

    fn eat(&mut self, p: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Punct(q)) if *q == p) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// `rule = id "=" type`, refusing generic and extending rules.
    fn rule(&mut self) -> Result<(String, usize, Ty), CddlError> {
        let offset = self.offset();
        let Some(Tok::Id(name)) = self.peek().cloned() else {
            return self.syntax("a rule name");
        };
        if name.starts_with('$') {
            return self.fail(CddlErrorKind::Socket(name));
        }
        self.at += 1;
        match self.peek() {
            Some(Tok::Punct("<")) => return self.fail(CddlErrorKind::Generic),
            Some(Tok::Punct(p @ ("/=" | "//="))) => {
                return self.fail(CddlErrorKind::Socket((*p).to_owned()));
            }
            Some(Tok::Punct("=")) => self.at += 1,
            _ => return self.syntax("="),
        }
        let ty = self.ty()?;
        if matches!(self.peek(), Some(Tok::Punct(":" | "=>" | ","))) {
            return self.fail(CddlErrorKind::Group("a group rule"));
        }
        Ok((name, offset, ty))
    }

    /// `type = type1 *("/" type1)`.
    fn ty(&mut self) -> Result<Ty, CddlError> {
        let first = self.ty1()?;
        let mut choices = vec![first];
        while self.eat("/") {
            choices.push(self.ty1()?);
        }
        Ok(if choices.len() == 1 {
            choices.remove(0)
        } else {
            Ty::Choice(choices)
        })
    }

    /// `type1 = type2`, refusing ranges and control operators.
    fn ty1(&mut self) -> Result<Ty, CddlError> {
        let ty = self.ty2()?;
        match self.peek().cloned() {
            Some(Tok::Punct(p @ (".." | "..."))) => self.fail(CddlErrorKind::Range(p.to_owned())),
            Some(Tok::Control(op)) => self.fail(CddlErrorKind::ControlOperator(op)),
            _ => Ok(ty),
        }
    }

    /// `type2`: a name, a map or an array; every other form is refused.
    fn ty2(&mut self) -> Result<Ty, CddlError> {
        let offset = self.offset();
        match self.peek().cloned() {
            Some(Tok::Id(name)) => {
                if name.starts_with('$') {
                    return self.fail(CddlErrorKind::Socket(name));
                }
                self.at += 1;
                if matches!(self.peek(), Some(Tok::Punct("<"))) {
                    return self.fail(CddlErrorKind::Generic);
                }
                Ok(Ty::Ref(name, offset))
            }
            Some(Tok::Punct("{")) => {
                self.at += 1;
                let entries = self.group("}", true)?;
                Ok(Ty::Map(entries))
            }
            Some(Tok::Punct("[")) => {
                self.at += 1;
                let entries = self.group("]", false)?;
                Ok(Ty::Array(entries))
            }
            Some(Tok::Value(v)) => match self.peek2() {
                Some(Tok::Punct(p @ (".." | "..."))) => {
                    let range = (*p).to_owned();
                    self.at += 1;
                    self.fail(CddlErrorKind::Range(range))
                }
                _ => self.fail(CddlErrorKind::Literal(v)),
            },
            Some(Tok::Text(_)) => self.fail(CddlErrorKind::Literal(self.found())),
            Some(Tok::Punct("(")) => self.fail(CddlErrorKind::Group("a parenthesised type")),
            Some(Tok::Punct("~")) => self.fail(CddlErrorKind::Operator("~ (unwrap)")),
            Some(Tok::Punct("&")) => self.fail(CddlErrorKind::Operator("& (choice from a group)")),
            Some(Tok::Punct("#")) => self.fail(CddlErrorKind::Operator("# (tag)")),
            _ => self.syntax("a type"),
        }
    }

    /// The entries of a map (`map`) or an array up to `close`, each
    /// followed by an optional comma.
    fn group(&mut self, close: &'static str, map: bool) -> Result<Vec<Entry>, CddlError> {
        let mut entries = Vec::new();
        loop {
            if self.eat(close) {
                return Ok(entries);
            }
            if matches!(self.peek(), Some(Tok::Punct("//"))) {
                return self.fail(CddlErrorKind::Group("a group choice //"));
            }
            if self.peek().is_none() {
                return self.syntax(close);
            }
            entries.push(self.entry(map)?);
            self.eat(",");
        }
    }

    /// `grpent = [occur] [memberkey] type`, with `?` the only occurrence
    /// and a key required in a map.
    fn entry(&mut self, map: bool) -> Result<Entry, CddlError> {
        let optional = match self.peek().cloned() {
            Some(Tok::Punct("?")) => {
                self.at += 1;
                true
            }
            Some(Tok::Punct(p @ ("*" | "+"))) => {
                return self.fail(CddlErrorKind::Occurrence(p.to_owned()));
            }
            Some(Tok::Value(v)) if matches!(self.peek2(), Some(Tok::Punct("*"))) => {
                return self.fail(CddlErrorKind::Occurrence(format!("{v}*")));
            }
            _ => false,
        };
        if matches!(self.peek(), Some(Tok::Punct("("))) {
            return self.fail(CddlErrorKind::Group("a parenthesised group"));
        }
        let offset = self.offset();
        let key = match (self.peek().cloned(), self.peek2()) {
            (Some(Tok::Id(name)), Some(Tok::Punct(":"))) => {
                if name.starts_with('$') {
                    return self.fail(CddlErrorKind::Socket(name));
                }
                self.at += 2;
                Some(name)
            }
            (Some(Tok::Text(text)), Some(Tok::Punct(":"))) if map => {
                let Some(text) = text else {
                    return self.fail(CddlErrorKind::Key("a text string with escapes".into()));
                };
                self.at += 2;
                Some(text)
            }
            (Some(_), Some(Tok::Punct(":"))) => {
                return self.fail(CddlErrorKind::Key(self.found()));
            }
            _ => None,
        };
        let key_offset = self.offset();
        let ty = self.ty()?;
        if matches!(self.peek(), Some(Tok::Punct("=>"))) {
            return Err(CddlError {
                offset: key_offset,
                kind: CddlErrorKind::Key("given with =>".into()),
            });
        }
        if map && key.is_none() {
            return Err(CddlError {
                offset: key_offset,
                kind: CddlErrorKind::Group("a map entry with no key"),
            });
        }
        Ok(Entry {
            optional,
            offset,
            key,
            ty,
        })
    }
}

/// Parse CDDL rules into a [`Schema`].
///
/// Each rule `name = type` becomes a vertex `name` and an entry of the
/// schema: of a prelude type's kind, `map`, `array`, or `choice` for a
/// choice and for a rule that names another rule. A map entry is a `prop`
/// edge named by its key to the vertex of its value, an array entry an
/// `items` edge named by its name (or by `#i` for the `i`th entry with no
/// name), and a choice's alternatives `variant` edges named by their
/// index. A value that names a rule is an edge to that rule's vertex; any
/// other value is a vertex of its own, with the id of its parent followed
/// by `.key`, `[i]` or `:i`. An entry not marked `?` is a required edge.
///
/// ```text
/// person = {
///   name: tstr,
///   ? age: uint,
/// }
/// ```
///
/// # Errors
///
/// Returns [`ProtocolError::Cddl`] naming the first construct the reader
/// does not read (see [`CddlErrorKind`]), and [`ProtocolError::SchemaBuild`]
/// when two vertices would share an id.
pub fn parse_cddl(input: &str) -> Result<Schema, ProtocolError> {
    let mut reader = Reader {
        toks: tokenize(input)?,
        at: 0,
        end: input.len(),
    };
    let mut rules: Vec<(String, usize, Ty)> = Vec::new();
    while reader.peek().is_some() {
        rules.push(reader.rule()?);
    }
    if rules.is_empty() {
        return Err(CddlError {
            offset: input.len(),
            kind: CddlErrorKind::Syntax {
                expected: "a rule",
                found: "end of input".to_owned(),
            },
        }
        .into());
    }
    let mut declared: HashMap<&str, usize> = HashMap::new();
    for (name, offset, _) in &rules {
        let prelude = PRELUDE_KINDS.iter().any(|(p, _)| p == name)
            || PRELUDE_REFUSED.contains(&name.as_str());
        if prelude || declared.insert(name, *offset).is_some() {
            return Err(CddlError {
                offset: *offset,
                kind: CddlErrorKind::Duplicate(name.clone()),
            }
            .into());
        }
    }
    let rules = rules
        .iter()
        .map(|(name, offset, ty)| Ok((name.clone(), *offset, resolve(ty, &declared)?)))
        .collect::<Result<Vec<_>, CddlError>>()?;
    let proto = protocol();
    let mut builder = SchemaBuilder::new(&proto);
    for (name, _, ty) in &rules {
        builder = builder.vertex(name, kind_of(ty), None)?.entry(name);
    }
    for (name, _, ty) in &rules {
        builder = match ty {
            Ty::Ref(target, _) => builder.edge(name, target, "variant", Some("0"))?,
            _ => fill(builder, ty, name)?,
        };
    }
    Ok(builder.build()?)
}

/// `ty` with each name of a read prelude type replaced by its kind,
/// refusing a name that is another prelude type or that no rule defines.
fn resolve(ty: &Ty, declared: &HashMap<&str, usize>) -> Result<Ty, CddlError> {
    Ok(match ty {
        Ty::Ref(name, offset) => {
            if let Some((_, kind)) = PRELUDE_KINDS.iter().find(|(p, _)| p == name) {
                Ty::Prim(kind)
            } else if PRELUDE_REFUSED.contains(&name.as_str()) {
                return Err(CddlError {
                    offset: *offset,
                    kind: CddlErrorKind::PreludeType(name.clone()),
                });
            } else if declared.contains_key(name.as_str()) {
                ty.clone()
            } else {
                return Err(CddlError {
                    offset: *offset,
                    kind: CddlErrorKind::Undefined(name.clone()),
                });
            }
        }
        Ty::Prim(_) => ty.clone(),
        Ty::Map(entries) => Ty::Map(resolve_entries(entries, declared)?),
        Ty::Array(entries) => Ty::Array(resolve_entries(entries, declared)?),
        Ty::Choice(choices) => Ty::Choice(
            choices
                .iter()
                .map(|c| resolve(c, declared))
                .collect::<Result<_, _>>()?,
        ),
    })
}

/// `entries` with their types resolved as [`resolve`] does.
fn resolve_entries(
    entries: &[Entry],
    declared: &HashMap<&str, usize>,
) -> Result<Vec<Entry>, CddlError> {
    entries
        .iter()
        .map(|e| {
            Ok(Entry {
                ty: resolve(&e.ty, declared)?,
                ..e.clone()
            })
        })
        .collect()
}

/// The vertex kind of a resolved type's own vertex.
const fn kind_of(ty: &Ty) -> &'static str {
    match ty {
        Ty::Prim(kind) => kind,
        Ty::Map(_) => "map",
        Ty::Array(_) => "array",
        Ty::Choice(_) | Ty::Ref(..) => "choice",
    }
}

/// Point at a value of the resolved type `ty` placed at `id`: the rule a
/// name refers to, or a new vertex `id` holding the value. Returns the
/// builder and the target vertex.
fn place(
    builder: SchemaBuilder,
    ty: &Ty,
    id: &str,
) -> Result<(SchemaBuilder, String), ProtocolError> {
    if let Ty::Ref(name, _) = ty {
        return Ok((builder, name.clone()));
    }
    let builder = fill(builder.vertex(id, kind_of(ty), None)?, ty, id)?;
    Ok((builder, id.to_owned()))
}

/// Add the entries or alternatives of the resolved type `ty` to the
/// vertex `id`.
fn fill(mut builder: SchemaBuilder, ty: &Ty, id: &str) -> Result<SchemaBuilder, ProtocolError> {
    match ty {
        Ty::Map(entries) | Ty::Array(entries) => {
            let map = matches!(ty, Ty::Map(_));
            let edge_kind = if map { "prop" } else { "items" };
            let mut labels: Vec<String> = Vec::new();
            let mut required = Vec::new();
            for (i, entry) in entries.iter().enumerate() {
                let label = entry.key.clone().unwrap_or_else(|| format!("#{i}"));
                if map && labels.contains(&label) {
                    return Err(CddlError {
                        offset: entry.offset,
                        kind: CddlErrorKind::DuplicateKey(label),
                    }
                    .into());
                }
                let child = match &entry.key {
                    Some(key) if map => format!("{id}.{key}"),
                    _ => format!("{id}[{i}]"),
                };
                let (next, target) = place(builder, &entry.ty, &child)?;
                builder = next.edge(id, &target, edge_kind, Some(&label))?;
                if !entry.optional {
                    required.push(Edge {
                        src: Name::from(id),
                        tgt: Name::from(target.as_str()),
                        kind: Name::from(edge_kind),
                        name: Some(Name::from(label.as_str())),
                    });
                }
                labels.push(label);
            }
            Ok(if required.is_empty() {
                builder
            } else {
                builder.required(id, required)
            })
        }
        Ty::Choice(choices) => {
            for (i, choice) in choices.iter().enumerate() {
                let (next, target) = place(builder, choice, &format!("{id}:{i}"))?;
                builder = next.edge(id, &target, "variant", Some(&i.to_string()))?;
            }
            Ok(builder)
        }
        Ty::Prim(_) | Ty::Ref(..) => Ok(builder),
    }
}

/// The CDDL name of a vertex kind the reader writes, or `None`.
fn kind_name(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "any" => "any",
        "uint" => "uint",
        "int" => "int",
        "float" => "float",
        "tstr" => "tstr",
        "bstr" => "bstr",
        "bool" => "bool",
        "null" => "null",
        _ => return None,
    })
}

/// Whether `key` is a CDDL bareword (`id` without a leading `$`).
fn bareword(key: &str) -> bool {
    tokenize(key).is_ok_and(|toks| matches!(toks.as_slice(), [(0, Tok::Id(id))] if id == key))
        && !key.starts_with('$')
}

/// Emit a [`Schema`] as CDDL text, the inverse of [`parse_cddl`]: each
/// entry vertex as a rule, in entry order, maps and arrays one entry to a
/// line.
///
/// # Errors
///
/// Returns [`ProtocolError::Emit`] for a schema [`parse_cddl`] does not
/// produce: an entry that is missing, a vertex kind with no CDDL type, a
/// rule of kind `choice` with no alternatives, or a key that is neither a
/// bareword nor a text string without `"` and `\`.
pub fn emit_cddl(schema: &Schema) -> Result<String, ProtocolError> {
    let mut out = String::new();
    for rule in &schema.entries {
        let text = render(schema, rule, 0, true)?;
        out.push_str(rule);
        out.push_str(" = ");
        out.push_str(&text);
        out.push('\n');
    }
    Ok(out)
}

/// The CDDL text of the type held by vertex `id`, indented by `depth`
/// levels; `definition` when `id` is the rule being defined rather than a
/// reference to it.
fn render(
    schema: &Schema,
    id: &str,
    depth: usize,
    definition: bool,
) -> Result<String, ProtocolError> {
    let vertex = schema
        .vertices
        .get(id)
        .ok_or_else(|| ProtocolError::Emit(format!("no vertex {id}")))?;
    if !definition && schema.entries.iter().any(|e| e == id) {
        return Ok(id.to_owned());
    }
    let edges = schema.outgoing_edges(id);
    let required = schema.required.get(id).map_or(&[][..], Vec::as_slice);
    match vertex.kind.as_str() {
        "map" | "array" => {
            let (open, close, edge_kind) = if vertex.kind == "map" {
                ("{", "}", "prop")
            } else {
                ("[", "]", "items")
            };
            let pad = "  ".repeat(depth + 1);
            let mut text = format!("{open}\n");
            for edge in edges.iter().filter(|e| e.kind == edge_kind) {
                let label = edge.name.as_deref().unwrap_or_default();
                text.push_str(&pad);
                if !required.contains(edge) {
                    text.push_str("? ");
                }
                if vertex.kind == "map" {
                    if bareword(label) {
                        text.push_str(label);
                    } else if label.contains(['"', '\\']) {
                        return Err(ProtocolError::Emit(format!(
                            "the key {label:?} has no CDDL text"
                        )));
                    } else {
                        text.push('"');
                        text.push_str(label);
                        text.push('"');
                    }
                    text.push_str(": ");
                } else if !label.starts_with('#') {
                    if !bareword(label) {
                        return Err(ProtocolError::Emit(format!(
                            "the name {label:?} is not a bareword"
                        )));
                    }
                    text.push_str(label);
                    text.push_str(": ");
                }
                text.push_str(&render(schema, &edge.tgt, depth + 1, false)?);
                text.push_str(",\n");
            }
            text.push_str(&"  ".repeat(depth));
            text.push_str(close);
            Ok(text)
        }
        "choice" => {
            let alternatives = edges
                .iter()
                .filter(|e| e.kind == "variant")
                .map(|e| render(schema, &e.tgt, depth, false))
                .collect::<Result<Vec<_>, _>>()?;
            if alternatives.is_empty() {
                return Err(ProtocolError::Emit(format!(
                    "the choice {id} has no alternatives"
                )));
            }
            Ok(alternatives.join(" / "))
        }
        kind => kind_name(kind)
            .map(str::to_owned)
            .ok_or_else(|| ProtocolError::Emit(format!("the vertex kind {kind} has no CDDL type"))),
    }
}

fn edge_rules() -> Vec<EdgeRule> {
    vec![
        EdgeRule {
            edge_kind: "prop".into(),
            src_kinds: vec!["map".into(), "group".into(), "rule".into()],
            tgt_kinds: vec![],
        },
        EdgeRule {
            edge_kind: "items".into(),
            src_kinds: vec!["array".into()],
            tgt_kinds: vec![],
        },
        EdgeRule {
            edge_kind: "variant".into(),
            src_kinds: vec!["choice".into()],
            tgt_kinds: vec![],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_def() {
        let p = protocol();
        assert_eq!(p.name, "cddl");
    }

    #[test]
    fn register_theories_works() {
        let mut registry = HashMap::new();
        register_theories(&mut registry);
        assert!(registry.contains_key("ThCddlSchema"));
        assert!(registry.contains_key("ThCddlInstance"));
    }

    fn refusal(input: &str) -> CddlError {
        match parse_cddl(input) {
            Err(ProtocolError::Cddl(error)) => *error,
            other => panic!("{input:?} read as {other:?}"),
        }
    }

    /// The label of each edge in `edges`.
    fn labels(edges: &[Edge]) -> Vec<String> {
        edges
            .iter()
            .map(|e| e.name.as_deref().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn a_map_reads_its_keys_kinds_and_optional_entries() -> Result<(), ProtocolError> {
        let input = "person = {\n  name: tstr,\n  ? age: uint,\n  \"e-mail\": text ; a comment / with a slash\n}\n";
        let schema = parse_cddl(input)?;
        assert_eq!(schema.entries, vec![Name::from("person")]);
        assert_eq!(schema.vertices["person"].kind, "map");
        assert_eq!(schema.vertices["person.name"].kind, "tstr");
        assert_eq!(schema.vertices["person.age"].kind, "uint");
        assert_eq!(schema.vertices["person.e-mail"].kind, "tstr");
        assert_eq!(
            labels(schema.outgoing_edges("person")),
            ["name", "age", "e-mail"]
        );
        assert_eq!(labels(&schema.required["person"]), ["name", "e-mail"]);
        Ok(())
    }

    #[test]
    fn names_resolve_to_their_rules_in_any_order() -> Result<(), ProtocolError> {
        let input = "people = [person, person]\nperson = { name: tstr, ? pet: pet }\npet = cat / dog / null\ncat = tstr\ndog = { bark: bool }\n";
        let schema = parse_cddl(input)?;
        let targets = |id: &str| -> Vec<String> {
            schema
                .outgoing_edges(id)
                .iter()
                .map(|e| e.tgt.to_string())
                .collect()
        };
        assert_eq!(targets("people"), ["person", "person"]);
        assert_eq!(targets("person"), ["person.name", "pet"]);
        assert_eq!(targets("pet"), ["cat", "dog", "pet:2"]);
        assert_eq!(schema.vertices["pet:2"].kind, "null");
        Ok(())
    }

    #[test]
    fn emission_reads_back_as_the_same_schema() -> Result<(), ProtocolError> {
        let input = "a = { x: int, ? \"y z\": [ first: float, bstr ], w: tstr / { v: any } }\nb = a\nc = bool\n";
        let s1 = parse_cddl(input)?;
        let emitted = emit_cddl(&s1)?;
        let s2 = parse_cddl(&emitted)?;
        assert_eq!(s1.entries, s2.entries);
        assert_eq!(s1.vertices, s2.vertices);
        assert_eq!(s1.edges, s2.edges);
        for (vertex, edges) in &s1.required {
            assert_eq!(Some(edges), s2.required.get(vertex), "{vertex}");
            assert_eq!(s1.outgoing_edges(vertex), s2.outgoing_edges(vertex));
        }
        assert_eq!(emit_cddl(&s2)?, emitted);
        Ok(())
    }

    /// The constructs the reader does not carry, among them every one the
    /// line-based reader it replaces dropped on the RFC 8610 examples.
    #[test]
    fn every_construct_outside_the_subset_is_refused_by_name() {
        let cases: &[(&str, CddlErrorKind)] = &[
            (
                "a = tstr .size 3",
                CddlErrorKind::ControlOperator(".size".into()),
            ),
            (
                "a = uint .bits flags",
                CddlErrorKind::ControlOperator(".bits".into()),
            ),
            (
                "a = tstr .regexp \"x\"",
                CddlErrorKind::ControlOperator(".regexp".into()),
            ),
            (
                "a = uint .ge 3",
                CddlErrorKind::ControlOperator(".ge".into()),
            ),
            (
                "a = uint .default 3",
                CddlErrorKind::ControlOperator(".default".into()),
            ),
            (
                "a = b .within c\nb = int\nc = int",
                CddlErrorKind::ControlOperator(".within".into()),
            ),
            ("a = 0..10", CddlErrorKind::Range("..".into())),
            ("a = 1", CddlErrorKind::Literal("1".into())),
            ("a = h'00'", CddlErrorKind::Literal("h'00'".into())),
            (
                "a = { * tstr => any }",
                CddlErrorKind::Occurrence("*".into()),
            ),
            ("a = [ + int ]", CddlErrorKind::Occurrence("+".into())),
            ("a = [ 2*3 int ]", CddlErrorKind::Occurrence("2*".into())),
            (
                "a = { b: int // c: int }",
                CddlErrorKind::Group("a group choice //"),
            ),
            (
                "a = { b }\nb = int",
                CddlErrorKind::Group("a map entry with no key"),
            ),
            ("a = (b: int)", CddlErrorKind::Group("a parenthesised type")),
            ("a = b: int", CddlErrorKind::Group("a group rule")),
            (
                "$message /= [int]",
                CddlErrorKind::Socket("$message".into()),
            ),
            ("a = int\na /= tstr", CddlErrorKind::Socket("/=".into())),
            ("a<t> = [t]", CddlErrorKind::Generic),
            ("a = ~b\nb = {}", CddlErrorKind::Operator("~ (unwrap)")),
            ("a = #6.0(tstr)", CddlErrorKind::Operator("# (tag)")),
            (
                "a = { \"k\\\"\": int }",
                CddlErrorKind::Key("a text string with escapes".into()),
            ),
            (
                "a = { tstr => int }",
                CddlErrorKind::Key("given with =>".into()),
            ),
            ("a = { 1: int }", CddlErrorKind::Key("1".into())),
            ("a = float16", CddlErrorKind::PreludeType("float16".into())),
            ("a = { b: nint }", CddlErrorKind::PreludeType("nint".into())),
            ("a = true", CddlErrorKind::PreludeType("true".into())),
            ("a = reputon", CddlErrorKind::Undefined("reputon".into())),
            ("a = int\na = tstr", CddlErrorKind::Duplicate("a".into())),
            ("tstr = int", CddlErrorKind::Duplicate("tstr".into())),
            (
                "a = { b: int, b: tstr }",
                CddlErrorKind::DuplicateKey("b".into()),
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(input, kind)| {
                let found = refusal(input).kind;
                (&found != kind).then(|| format!("{input:?}: {found:?}, not {kind:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(refusal("a = tstr .size 3").offset, 9);
        assert!(matches!(refusal("").kind, CddlErrorKind::Syntax { .. }));
        assert!(matches!(
            refusal("a = { b: int").kind,
            CddlErrorKind::Syntax { .. }
        ));
    }
}
