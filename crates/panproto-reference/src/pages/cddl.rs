//! The CDDL page's reference: a CDDL document read as the page states, by
//! a tokenizer and a recursive-descent parser written from the ABNF of
//! RFC 8610 as RFC 9682 updates it, with its own merging of rules, its own
//! schema model and its own canonical text.
//!
//! [`read`] reads a document into a [`Reading`] or the first [`Refusal`],
//! and [`canonical_text`] is the canonical text of what it reads as.

use std::collections::BTreeMap;

/// The prelude of RFC 8610 Appendix D.
const PRELUDE: [&str; 40] = [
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

/// The control operators of RFC 8610 Section 3.8 and RFC 9165.
const CONTROLS: [&str; 20] = [
    ".size", ".bits", ".regexp", ".cbor", ".cborseq", ".within", ".and", ".lt", ".le", ".gt",
    ".ge", ".eq", ".ne", ".default", ".plus", ".cat", ".det", ".abnf", ".abnfb", ".feature",
];

/// The deepest nesting of `type2` the page reads.
const DEPTH: usize = 256;

/// The class of a refusal, as the page names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Class {
    /// The grammar cannot parse the text.
    Syntax,
    /// A construct of the ABNF the grammar does not parse: `upper-case`,
    /// `tag-number-base` or `empty-group-choice`.
    NotRead(&'static str),
    /// Text the grammar parses and the ABNF does not admit: `number`,
    /// `text`, `bytes`, `space`, `tag`, `generic` or `cut`.
    Lexical(&'static str),
    /// No rule.
    NoRule,
    /// A control operator outside RFC 8610 and RFC 9165.
    ControlOperator,
    /// An undefined name.
    Undefined,
    /// A rule defined twice by different expressions.
    Redefined,
    /// A rule defining a prelude type.
    Prelude,
    /// An extension the page does not read.
    Extension,
    /// A wrong number of generic arguments.
    Arity,
    /// A group where a type is required.
    GroupAsType,
    /// Nesting deeper than the page reads.
    Nesting,
}

/// A refusal: the rule at fault (empty outside every rule, or for text that
/// does not parse) and the class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The rule at fault.
    pub rule: String,
    /// The class.
    pub class: Class,
}

/// What a document reads as.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// Each vertex's kind.
    pub vertices: BTreeMap<String, String>,
    /// Each vertex's out-edges in order: kind, target, name.
    pub edges: BTreeMap<String, Vec<(String, String, Option<String>)>>,
    /// Each vertex's constraints in order: sort, value.
    pub constraints: BTreeMap<String, Vec<(String, String)>>,
    /// The rules, in the order they first appear.
    pub entries: Vec<String>,
}

type Res<T> = Result<T, Refusal>;

// ---------------------------------------------------------------------------
// Tokens.
// ---------------------------------------------------------------------------

/// What a token is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Tk {
    Id,
    Num,
    Text,
    Bytes,
    Occur,
    Tag,
    Ctl,
    Punct,
    Comment,
}

/// A token: what it is, its text and its offset.
#[derive(Clone, Debug)]
struct Token {
    tk: Tk,
    text: String,
    at: usize,
}

fn is_ealpha(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'@' || c == b'_' || c == b'$'
}

/// The end of the identifier starting at `i`: `EALPHA *(*("-" / ".")
/// (EALPHA / DIGIT))`.
fn ident_end(b: &[u8], i: usize) -> usize {
    let mut end = i + 1;
    loop {
        let mut j = end;
        while j < b.len() && (b[j] == b'-' || b[j] == b'.') {
            j += 1;
        }
        if j < b.len() && (is_ealpha(b[j]) || b[j].is_ascii_digit()) {
            end = j + 1;
        } else {
            return end;
        }
    }
}

/// The end of a quoted string opening at `i`, as the grammar lexes one:
/// a backslash and the character after it, which is not a line feed, or
/// any other character than the quote.
fn quote_end(b: &[u8], i: usize) -> Option<usize> {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'\\' {
            if b.get(j + 1) == Some(&b'\n') {
                return None;
            }
            j += 2;
        } else if b[j] == q {
            return Some(j + 1);
        } else {
            j += 1;
        }
    }
    None
}

/// The end of the run of bytes from `i` that satisfy `f`.
fn run(b: &[u8], i: usize, f: impl Fn(u8) -> bool) -> usize {
    let mut j = i;
    while j < b.len() && f(b[j]) {
        j += 1;
    }
    j
}

/// The end of a number starting at `i`, as the grammar lexes one.
fn number_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    if b[j] == b'-' {
        j += 1;
    }
    if b[j..].starts_with(b"0x") && b.get(j + 2).is_some_and(u8::is_ascii_hexdigit) {
        j = run(b, j + 2, |c| c.is_ascii_hexdigit());
        if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_hexdigit) {
            j = run(b, j + 1, |c| c.is_ascii_hexdigit());
        }
        if b.get(j) == Some(&b'p') {
            let k = if matches!(b.get(j + 1), Some(b'+' | b'-')) {
                j + 2
            } else {
                j + 1
            };
            if b.get(k).is_some_and(u8::is_ascii_digit) {
                j = run(b, k, |c| c.is_ascii_digit());
            }
        }
        return j;
    }
    if b[j..].starts_with(b"0b") && matches!(b.get(j + 2), Some(b'0' | b'1')) {
        return run(b, j + 2, |c| c == b'0' || c == b'1');
    }
    j = run(b, j, |c| c.is_ascii_digit());
    if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
        j = run(b, j + 1, |c| c.is_ascii_digit());
    }
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let k = if matches!(b.get(j + 1), Some(b'+' | b'-')) {
            j + 2
        } else {
            j + 1
        };
        if b.get(k).is_some_and(u8::is_ascii_digit) {
            j = run(b, k, |c| c.is_ascii_digit());
        }
    }
    j
}

/// The end of an occurrence bound (`uint` as the grammar lexes it).
fn bound_end(b: &[u8], i: usize) -> usize {
    if b[i..].starts_with(b"0x") && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit) {
        return run(b, i + 2, |c| c.is_ascii_hexdigit());
    }
    if b[i..].starts_with(b"0b") && matches!(b.get(i + 2), Some(b'0' | b'1')) {
        return run(b, i + 2, |c| c == b'0' || c == b'1');
    }
    run(b, i, |c| c.is_ascii_digit())
}

/// The tokens of `src` as the grammar lexes them, or `None` where it
/// cannot.
fn tokens(src: &str) -> Option<Vec<Token>> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let push = |out: &mut Vec<Token>, tk, from: usize, to: usize| {
        out.push(Token {
            tk,
            text: src[from..to].to_owned(),
            at: from,
        });
    };
    while i < b.len() {
        let c = b[i];
        if matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            i += 1;
        } else if c == b';' {
            let end = run(b, i, |x| x != b'\n');
            push(&mut out, Tk::Comment, i, end);
            i = end;
        } else if is_ealpha(c) {
            let end = ident_end(b, i);
            let word = &src[i..end];
            if (word == "h" || word == "b64") && b.get(end) == Some(&b'\'') {
                let close = quote_end(b, end)?;
                push(&mut out, Tk::Bytes, i, close);
                i = close;
            } else {
                push(&mut out, Tk::Id, i, end);
                i = end;
            }
        } else if c == b'"' {
            let close = quote_end(b, i)?;
            push(&mut out, Tk::Text, i, close);
            i = close;
        } else if c == b'\'' {
            let close = quote_end(b, i)?;
            push(&mut out, Tk::Bytes, i, close);
            i = close;
        } else if c.is_ascii_digit() {
            let bound = bound_end(b, i);
            if b.get(bound) == Some(&b'*') {
                let hi = if b.get(bound + 1).is_some_and(u8::is_ascii_digit) {
                    bound_end(b, bound + 1)
                } else {
                    bound + 1
                };
                push(&mut out, Tk::Occur, i, hi);
                i = hi;
            } else {
                let end = number_end(b, i);
                push(&mut out, Tk::Num, i, end);
                i = end;
            }
        } else if c == b'-' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            let end = number_end(b, i);
            push(&mut out, Tk::Num, i, end);
            i = end;
        } else if c == b'*' {
            let hi = if b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                bound_end(b, i + 1)
            } else {
                i + 1
            };
            push(&mut out, Tk::Occur, i, hi);
            i = hi;
        } else if c == b'?' || c == b'+' {
            push(&mut out, Tk::Occur, i, i + 1);
            i += 1;
        } else if c == b'#' {
            let mut end = i + 1;
            if b.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
                if b.get(end) == Some(&b'.') {
                    end = run(b, end + 1, |x| x.is_ascii_digit());
                }
            }
            push(&mut out, Tk::Tag, i, end);
            i = end;
        } else if c == b'.' && b.get(i + 1).copied().is_some_and(is_ealpha) {
            let end = run(b, i + 2, |x| {
                x.is_ascii_alphanumeric() || matches!(x, b'@' | b'_' | b'$' | b'.' | b'-')
            });
            push(&mut out, Tk::Ctl, i, end);
            i = end;
        } else {
            let rest = &src[i..];
            let p = [
                "//=", "...", "/=", "//", "=>", "..", "=", "/", "{", "}", "[", "]", "(", ")", "<",
                ">", ",", ":", "^", "~", "&",
            ]
            .into_iter()
            .find(|p| rest.starts_with(p))?;
            push(&mut out, Tk::Punct, i, i + p.len());
            i += p.len();
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// The syntax tree.
// ---------------------------------------------------------------------------

/// A name with its generic arguments.
#[derive(Clone, Debug)]
struct NameRef {
    name: String,
    args: Vec<T1>,
}

/// A `type2`.
#[derive(Clone, Debug)]
enum T2 {
    Lit(String),
    Name(NameRef),
    Paren(Grp),
    Map(Grp),
    Arr(Grp),
    Unwrap(NameRef),
    FromGroup(Grp),
    FromName(NameRef),
    Tag {
        major: Option<char>,
        number: Option<String>,
        head: Option<Vec<T1>>,
        content: Option<Vec<T1>>,
    },
}

/// A `type1`.
#[derive(Clone, Debug)]
struct T1 {
    left: T2,
    op: Option<(String, T2)>,
}

/// A member key.
#[derive(Clone, Debug)]
enum MKey {
    Text(String),
    Type(T1, bool),
}

/// A group entry.
#[derive(Clone, Debug)]
struct Ent {
    occur: Option<String>,
    key: Option<MKey>,
    ty: Vec<T1>,
}

/// A group: alternatives of entries.
type Grp = Vec<Vec<Ent>>;

/// A rule.
#[derive(Clone, Debug)]
struct Rl {
    name: String,
    params: Vec<String>,
    op: String,
    ent: Ent,
    words: Vec<String>,
    start: usize,
    end: usize,
}

/// The parser over the significant tokens.
struct P<'t> {
    toks: &'t [Token],
    i: usize,
    depth: usize,
    deep: bool,
}

impl P<'_> {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.i)
    }

    fn peek_at(&self, k: usize) -> Option<&Token> {
        self.toks.get(self.i + k)
    }

    fn is(&self, p: &str) -> bool {
        self.peek()
            .is_some_and(|t| t.tk == Tk::Punct && t.text == p)
    }

    fn take(&mut self, p: &str) -> Option<()> {
        if self.is(p) {
            self.i += 1;
            Some(())
        } else {
            None
        }
    }

    fn adjacent(&self) -> bool {
        self.i > 0
            && self.peek().is_some_and(|t| {
                let prev = &self.toks[self.i - 1];
                prev.at + prev.text.len() == t.at
            })
    }

    fn rule(&mut self) -> Option<Rl> {
        let start = self.peek()?.at;
        let name = self.peek().filter(|t| t.tk == Tk::Id)?.text.clone();
        self.i += 1;
        let mut params = Vec::new();
        if self.take("<").is_some() {
            loop {
                params.push(self.peek().filter(|t| t.tk == Tk::Id)?.text.clone());
                self.i += 1;
                if self.take(",").is_none() {
                    break;
                }
            }
            self.take(">")?;
        }
        let op = self
            .peek()
            .filter(|t| t.tk == Tk::Punct && matches!(t.text.as_str(), "=" | "/=" | "//="))?
            .text
            .clone();
        self.i += 1;
        let from = self.i;
        let ent = self.entry()?;
        let words = self.toks[from..self.i]
            .iter()
            .map(|t| t.text.clone())
            .collect();
        let last = &self.toks[self.i - 1];
        Some(Rl {
            name,
            params,
            op,
            ent,
            words,
            start,
            end: last.at + last.text.len(),
        })
    }

    fn entry(&mut self) -> Option<Ent> {
        let occur = match self.peek() {
            Some(t) if t.tk == Tk::Occur => {
                let o = t.text.clone();
                self.i += 1;
                Some(o)
            }
            _ => None,
        };
        let here = self.peek()?.clone();
        let next = self.peek_at(1).map(|t| t.text.clone());
        let next2 = self.peek_at(2).map(|t| t.text.clone());
        let textual = matches!(here.tk, Tk::Id | Tk::Num | Tk::Text | Tk::Bytes);
        if textual
            && (next.as_deref() == Some(":")
                || (next.as_deref() == Some("^") && next2.as_deref() == Some(":")))
        {
            self.i += if next.as_deref() == Some(":") { 2 } else { 3 };
            let ty = self.ty()?;
            return Some(Ent {
                occur,
                key: Some(MKey::Text(here.text)),
                ty,
            });
        }
        let first = self.t1()?;
        let cut = self.take("^").is_some();
        if self.take("=>").is_some() {
            let ty = self.ty()?;
            return Some(Ent {
                occur,
                key: Some(MKey::Type(first, cut)),
                ty,
            });
        }
        if cut {
            return None;
        }
        let mut ty = vec![first];
        while self.take("/").is_some() {
            ty.push(self.t1()?);
        }
        Some(Ent {
            occur,
            key: None,
            ty,
        })
    }

    fn ty(&mut self) -> Option<Vec<T1>> {
        let mut ty = vec![self.t1()?];
        while self.take("/").is_some() {
            ty.push(self.t1()?);
        }
        Some(ty)
    }

    fn t1(&mut self) -> Option<T1> {
        let left = self.t2()?;
        let op = match self.peek() {
            Some(t)
                if t.tk == Tk::Ctl
                    || (t.tk == Tk::Punct && (t.text == ".." || t.text == "...")) =>
            {
                let op = t.text.clone();
                self.i += 1;
                Some((op, self.t2()?))
            }
            _ => None,
        };
        Some(T1 { left, op })
    }

    fn name_ref(&mut self) -> Option<NameRef> {
        let name = self.peek().filter(|t| t.tk == Tk::Id)?.text.clone();
        self.i += 1;
        let mut args = Vec::new();
        if self.is("<") {
            self.i += 1;
            loop {
                args.push(self.t1()?);
                if self.take(",").is_none() {
                    break;
                }
            }
            self.take(">")?;
        }
        Some(NameRef { name, args })
    }

    /// A group up to `close`. An empty group is read, and an empty
    /// alternative of a group choice is not, as the grammar parses none.
    fn body(&mut self, close: &str) -> Option<Grp> {
        let mut grp: Grp = vec![Vec::new()];
        loop {
            if self.take(close).is_some() {
                let empty_alternative = grp.len() > 1 && grp.last().is_some_and(Vec::is_empty);
                return (!empty_alternative).then_some(grp);
            }
            if self.is("//") {
                if grp.last().is_some_and(Vec::is_empty) {
                    return None;
                }
                self.i += 1;
                grp.push(Vec::new());
                continue;
            }
            let e = self.entry()?;
            grp.last_mut()?.push(e);
            self.take(",");
        }
    }

    fn t2(&mut self) -> Option<T2> {
        self.depth += 1;
        if self.depth > DEPTH {
            self.deep = true;
            return None;
        }
        let out = self.t2_inner();
        self.depth -= 1;
        out
    }

    fn t2_inner(&mut self) -> Option<T2> {
        let t = self.peek()?.clone();
        Some(match t.tk {
            Tk::Num | Tk::Text | Tk::Bytes => {
                self.i += 1;
                T2::Lit(t.text)
            }
            Tk::Id => T2::Name(self.name_ref()?),
            Tk::Tag => {
                self.i += 1;
                let major = t.text[1..].chars().next();
                let number = t
                    .text
                    .get(2..)
                    .and_then(|r| r.strip_prefix('.'))
                    .filter(|n| !n.is_empty())
                    .map(str::to_owned);
                let mut head = None;
                let mut content = None;
                if self.is("<") && self.adjacent() {
                    self.i += 1;
                    head = Some(self.ty()?);
                    self.take(">")?;
                }
                if self.is("(") && self.adjacent() {
                    self.i += 1;
                    content = Some(self.ty()?);
                    self.take(")")?;
                }
                T2::Tag {
                    major,
                    number,
                    head,
                    content,
                }
            }
            Tk::Punct => match t.text.as_str() {
                "(" => {
                    self.i += 1;
                    T2::Paren(self.body(")")?)
                }
                "{" => {
                    self.i += 1;
                    T2::Map(self.body("}")?)
                }
                "[" => {
                    self.i += 1;
                    T2::Arr(self.body("]")?)
                }
                "~" => {
                    self.i += 1;
                    T2::Unwrap(self.name_ref()?)
                }
                "&" => {
                    self.i += 1;
                    if self.take("(").is_some() {
                        T2::FromGroup(self.body(")")?)
                    } else {
                        T2::FromName(self.name_ref()?)
                    }
                }
                _ => return None,
            },
            _ => return None,
        })
    }
}

// ---------------------------------------------------------------------------
// The lexical rules the page states.
// ---------------------------------------------------------------------------

fn is_uint(t: &str) -> bool {
    match t.as_bytes() {
        [b'0', b'x', rest @ ..] => !rest.is_empty() && rest.iter().all(u8::is_ascii_hexdigit),
        [b'0', b'b', rest @ ..] => {
            !rest.is_empty() && rest.iter().all(|c| *c == b'0' || *c == b'1')
        }
        [b'0'] => true,
        [first, rest @ ..] => (b'1'..=b'9').contains(first) && rest.iter().all(u8::is_ascii_digit),
        [] => false,
    }
}

fn number_admitted(t: &str) -> bool {
    let u = t.strip_prefix('-').unwrap_or(t);
    if let Some(h) = u.strip_prefix("0x") {
        return !(h.contains('.') && !h.contains('p'));
    }
    if u.starts_with("0b") {
        return true;
    }
    let digits: String = u.chars().take_while(char::is_ascii_digit).collect();
    is_uint(&digits)
}

fn plain_char(c: char) -> bool {
    ('\u{a0}'..='\u{d7ff}').contains(&c) || ('\u{e000}'..='\u{10fffd}').contains(&c)
}

/// Whether the escape after a backslash, at the head of `rest`, is a
/// `SESC` of RFC 9682 (or `\'` when `quote`); returns the characters it
/// spans.
fn sesc(rest: &[char], quote: bool) -> Option<usize> {
    let hex4 = |s: &[char]| -> Option<u32> {
        if s.len() < 4 {
            return None;
        }
        let t: String = s[..4].iter().collect();
        if t.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(&t, 16).ok()
        } else {
            None
        }
    };
    match rest.first()? {
        '"' | '/' | '\\' | 'b' | 'f' | 'n' | 'r' | 't' => Some(1),
        '\'' if quote => Some(1),
        'u' => {
            if rest.get(1) == Some(&'{') {
                let close = rest.iter().position(|c| *c == '}')?;
                let digits: String = rest[2..close].iter().collect();
                if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                let sig = digits.trim_start_matches('0');
                let ok = sig.is_empty()
                    || (sig.len() <= 6
                        && u32::from_str_radix(sig, 16)
                            .is_ok_and(|v| v <= 0x10ffff && !(0xd800..0xe000).contains(&v)));
                return ok.then_some(close + 1);
            }
            let v = hex4(&rest[1..])?;
            if (0xd800..0xdc00).contains(&v) {
                if rest.get(5) == Some(&'\\') && rest.get(6) == Some(&'u') {
                    let low = hex4(&rest[7..])?;
                    return (0xdc00..0xe000).contains(&low).then_some(11);
                }
                return None;
            }
            (!(0xdc00..0xe000).contains(&v)).then_some(5)
        }
        _ => None,
    }
}

fn text_admitted(body: &str) -> bool {
    let cs: Vec<char> = body.chars().collect();
    let mut k = 0;
    while k < cs.len() {
        let c = cs[k];
        if c == '\\' {
            match sesc(&cs[k + 1..], false) {
                Some(n) => k += 1 + n,
                None => return false,
            }
        } else if (' '..='!').contains(&c)
            || ('#'..='[').contains(&c)
            || (']'..='~').contains(&c)
            || plain_char(c)
        {
            k += 1;
        } else {
            return false;
        }
    }
    true
}

fn bytes_admitted(token: &str) -> bool {
    let q = token.find('\'').unwrap_or(0);
    let prefix = &token[..q];
    let body: Vec<char> = token[q + 1..token.len() - 1].chars().collect();
    let mut k = 0;
    while k < body.len() {
        let c = body[k];
        if c == '\\' {
            match sesc(&body[k + 1..], true) {
                Some(n) => k += 1 + n,
                None => return false,
            }
        } else if c == '\n' {
            k += 1;
        } else if c == '\r' {
            if body.get(k + 1) != Some(&'\n') {
                return false;
            }
            k += 2;
        } else if (' '..='&').contains(&c)
            || ('('..='[').contains(&c)
            || (']'..='~').contains(&c)
            || plain_char(c)
        {
            k += 1;
        } else {
            return false;
        }
    }
    let mut content = String::new();
    let mut comment = false;
    for c in body {
        if c == '\n' {
            comment = false;
        } else if comment {
        } else if c == ';' {
            comment = true;
        } else if c != ' ' && c != '\r' {
            content.push(c);
        }
    }
    match prefix {
        "h" => content.len() % 2 == 0 && content.chars().all(|c| c.is_ascii_hexdigit()),
        "b64" => {
            let data = content.trim_end_matches('=');
            let pad = content.len() - data.len();
            let std = data.contains(['+', '/']);
            let url = data.contains(['-', '_']);
            !(std && url)
                && data
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+/-_".contains(c))
                && data.len() % 4 != 1
                && (pad == 0 || (pad <= 2 && content.len() % 4 == 0))
        }
        _ => true,
    }
}

/// The first byte of `gap` that is not a space, LF or CR LF.
fn bad_space(gap: &[u8]) -> Option<usize> {
    let mut k = 0;
    while k < gap.len() {
        if gap[k] == b' ' || gap[k] == b'\n' {
            k += 1;
        } else if gap[k] == b'\r' && gap.get(k + 1) == Some(&b'\n') {
            k += 2;
        } else {
            return Some(k);
        }
    }
    None
}

/// Whether a tag token with or without a head and content has a form the
/// ABNF admits.
fn tag_admitted(tag: &str, head: bool, content: bool) -> bool {
    let rest = &tag[1..];
    if rest.is_empty() {
        return !head && !content;
    }
    let major = rest.as_bytes()[0];
    let after = &rest[1..];
    if after.is_empty() {
        return !head && (!content || major == b'6');
    }
    let number = &after[1..];
    if number.is_empty() {
        return head && ((major == b'6' && content) || (major == b'7' && !content));
    }
    !head && is_uint(number) && (!content || major == b'6')
}

// ---------------------------------------------------------------------------
// Reading.
// ---------------------------------------------------------------------------

/// The first construct the grammar does not parse, if the text has one.
fn gap(src: &str) -> Option<&'static str> {
    let b = src.as_bytes();
    let mut sig: Vec<String> = Vec::new();
    let mut i = 0;
    let word = |c: u8| c.is_ascii_alphanumeric() || b"@_$-.".contains(&c);
    while i < b.len() {
        let c = b[i];
        let fresh = i == 0 || !word(b[i - 1]);
        if c == b';' {
            i = run(b, i, |x| x != b'\n');
            continue;
        }
        if c == b'"' || c == b'\'' {
            sig.push("x".into());
            i = quote_end(b, i).unwrap_or(b.len());
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if fresh && is_ealpha(c) {
            let e = ident_end(b, i);
            let w = &src[i..e];
            if b.get(e) == Some(&b'\'')
                && (w == "H" || (w.eq_ignore_ascii_case("b64") && w != "b64"))
            {
                return Some("upper-case");
            }
        }
        if fresh {
            let d = if c == b'-' { i + 1 } else { i };
            if b.get(d) == Some(&b'0') {
                if matches!(b.get(d + 1), Some(b'X' | b'B')) {
                    return Some("upper-case");
                }
                if b.get(d + 1) == Some(&b'x') {
                    let e = run(b, d + 2, |x| x.is_ascii_hexdigit() || x == b'.');
                    if b.get(e) == Some(&b'P') {
                        return Some("upper-case");
                    }
                }
            }
        }
        if c == b'#'
            && b.get(i + 1).is_some_and(u8::is_ascii_digit)
            && b.get(i + 2) == Some(&b'.')
            && b.get(i + 3) == Some(&b'0')
            && b.get(i + 4).is_some_and(|x| b"xXbB".contains(x))
        {
            return Some("tag-number-base");
        }
        if b[i..].starts_with(b"//") && !b[i..].starts_with(b"//=") {
            sig.push("//".into());
            i += 2;
            continue;
        }
        sig.push(char::from(c).to_string());
        i += 1;
    }
    for k in 0..sig.len() {
        if sig[k] != "//" {
            continue;
        }
        let before = k.checked_sub(1).map(|p| sig[p].as_str());
        let after = sig.get(k + 1).map(String::as_str);
        if matches!(before, Some("(" | "{" | "[" | "//"))
            || matches!(after, Some(")" | "}" | "]" | "//"))
        {
            return Some("empty-group-choice");
        }
    }
    None
}

/// Read `src` as the page states.
///
/// # Errors
///
/// Returns the first [`Refusal`] in the page's order.
pub fn read(src: &str) -> Res<Reading> {
    Ok(document(src)?.0)
}

/// The canonical text of what `src` reads as, or `None` if it is refused.
#[must_use]
pub fn canonical_text(src: &str) -> Option<String> {
    document(src).ok().map(|(_, text)| text)
}

fn refuse<T>(rule: &str, class: Class) -> Res<T> {
    Err(Refusal {
        rule: rule.to_owned(),
        class,
    })
}

/// Parse `src`, run the lexical checks, merge the rules and read them,
/// returning the reading and its canonical text.
fn document(src: &str) -> Res<(Reading, String)> {
    let syntax = || match gap(src) {
        Some(g) => refuse("", Class::NotRead(g)),
        None => refuse("", Class::Syntax),
    };
    let Some(all) = tokens(src) else {
        return syntax();
    };
    let sig: Vec<Token> = all
        .iter()
        .filter(|t| t.tk != Tk::Comment)
        .cloned()
        .collect();
    let mut p = P {
        toks: &sig,
        i: 0,
        depth: 0,
        deep: false,
    };
    let mut rules = Vec::new();
    while let Some(first) = p.peek().map(|t| t.text.clone()) {
        match p.rule() {
            Some(r) => rules.push(r),
            None if p.deep => return refuse(&first, Class::Nesting),
            None => return syntax(),
        }
    }
    lexical_checks(src, &all, &sig, &rules)?;
    if rules.is_empty() {
        return refuse("", Class::NoRule);
    }
    let merged = merge(&rules)?;
    let mut b = Builder {
        r: Reading::default(),
        arity: merged
            .iter()
            .map(|m| (m.name.clone(), m.params.len()))
            .collect(),
        sockets: Vec::new(),
        rule: String::new(),
        params: Vec::new(),
    };
    let mut text = String::new();
    for m in &merged {
        b.rule(m)?;
        text.push_str(&canonical_rule(m));
    }
    for (name, kind) in std::mem::take(&mut b.sockets) {
        b.r.vertices.insert(name, kind.to_owned());
    }
    b.r.entries = merged.iter().map(|m| m.name.clone()).collect();
    Ok((b.r, text))
}

/// The rule whose text holds `at`, or empty.
fn rule_holding(rules: &[Rl], at: usize) -> String {
    rules
        .iter()
        .find(|r| r.start <= at && at < r.end)
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

/// The lexical checks: first, in document order, the whitespace, comments,
/// numbers, occurrences and strings; then, in document order, the tags,
/// the generic brackets and the cuts.
fn lexical_checks(src: &str, all: &[Token], sig: &[Token], rules: &[Rl]) -> Res<()> {
    let b = src.as_bytes();
    let lex =
        |at: usize, what: &'static str| refuse(&rule_holding(rules, at), Class::Lexical(what));
    let mut prev = 0;
    for t in all {
        if let Some(k) = bad_space(&b[prev..t.at]) {
            return lex(prev + k, "space");
        }
        prev = t.at + t.text.len();
        match t.tk {
            Tk::Comment => {
                let body = t.text.strip_suffix('\r').unwrap_or(&t.text);
                if let Some((k, _)) = body
                    .char_indices()
                    .skip(1)
                    .find(|(_, c)| !((' '..='~').contains(c) || plain_char(*c)))
                {
                    return lex(t.at + k, "space");
                }
                let end = t.at + body.len();
                if !(b[end..].starts_with(b"\n") || b[end..].starts_with(b"\r\n")) {
                    return lex(end, "space");
                }
                prev = end;
            }
            Tk::Num if !number_admitted(&t.text) => return lex(t.at, "number"),
            Tk::Occur => {
                if let Some((lo, hi)) = t.text.split_once('*')
                    && ((!lo.is_empty() && !is_uint(lo)) || (!hi.is_empty() && !is_uint(hi)))
                {
                    return lex(t.at, "number");
                }
            }
            Tk::Text if !text_admitted(&t.text[1..t.text.len() - 1]) => return lex(t.at, "text"),
            Tk::Bytes if !bytes_admitted(&t.text) => return lex(t.at, "bytes"),
            _ => {}
        }
    }
    if let Some(k) = bad_space(&b[prev..]) {
        return lex(prev + k, "space");
    }
    let mut late: Option<(usize, &'static str)> = None;
    let mut note = |at: usize, what| {
        if late.is_none_or(|(a, _)| at < a) {
            late = Some((at, what));
        }
    };
    for (k, t) in sig.iter().enumerate() {
        let next = sig.get(k + 1);
        let glued = |n: &Token| t.at + t.text.len() == n.at;
        match t.tk {
            Tk::Tag => {
                let head = next.is_some_and(|n| n.text == "<" && glued(n));
                let content = if head {
                    // The content follows the closing `>` of the head.
                    closing(sig, k + 1, "<", ">").is_some_and(|c| {
                        sig.get(c + 1)
                            .is_some_and(|n| n.text == "(" && sig[c].at + 1 == n.at)
                    })
                } else {
                    next.is_some_and(|n| n.text == "(" && glued(n))
                };
                if !tag_admitted(&t.text, head, content) {
                    note(t.at, "tag");
                }
            }
            Tk::Id => {
                if let Some(n) = next
                    && n.text == "<"
                    && !glued(n)
                {
                    note(n.at, "generic");
                }
            }
            Tk::Punct if t.text == "^" => {
                if next.is_some_and(|n| n.text == ":") {
                    note(t.at, "cut");
                }
            }
            _ => {}
        }
    }
    match late {
        Some((at, what)) => lex(at, what),
        None => Ok(()),
    }
}

/// The index of the token closing the bracket opened at `open`.
fn closing(sig: &[Token], open: usize, o: &str, c: &str) -> Option<usize> {
    let mut depth = 0;
    for (k, t) in sig.iter().enumerate().skip(open) {
        if t.tk == Tk::Punct && t.text == o {
            depth += 1;
        } else if t.tk == Tk::Punct && t.text == c {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Merging rules.
// ---------------------------------------------------------------------------

/// What a merged rule is.
#[derive(Clone, Debug)]
enum Def {
    Ty(Vec<T1>),
    Gr(Grp),
}

struct Merged {
    name: String,
    params: Vec<String>,
    def: Def,
}

/// The entry as a type alone: no occurrence and no key.
fn bare(e: &Ent) -> bool {
    e.occur.is_none() && e.key.is_none()
}

/// The group a bare entry of one parenthesised group stands for.
fn paren_group(e: &Ent) -> Option<&Grp> {
    if !bare(e) || e.ty.len() != 1 || e.ty[0].op.is_some() {
        return None;
    }
    match &e.ty[0].left {
        T2::Paren(g) => Some(g),
        _ => None,
    }
}

/// A group, its parentheses removed while it is one alternative of one
/// bare entry.
fn unparen(g: &Grp) -> Def {
    let mut g = g.clone();
    loop {
        if g.len() == 1 && g[0].len() == 1 && bare(&g[0][0]) {
            if let Some(inner) = paren_group(&g[0][0]) {
                g = inner.clone();
                continue;
            }
            return Def::Ty(g[0][0].ty.clone());
        }
        return Def::Gr(g);
    }
}

fn def_of(e: &Ent) -> Def {
    if !bare(e) {
        return Def::Gr(vec![vec![e.clone()]]);
    }
    match paren_group(e) {
        Some(g) => unparen(g),
        None => Def::Ty(e.ty.clone()),
    }
}

fn merge(rules: &[Rl]) -> Res<Vec<Merged>> {
    let mut names: Vec<String> = Vec::new();
    let mut kept: BTreeMap<String, Vec<&Rl>> = BTreeMap::new();
    for r in rules {
        if PRELUDE.contains(&r.name.as_str()) {
            return refuse(&r.name, Class::Prelude);
        }
        if r.op != "=" && !r.params.is_empty() {
            return refuse(&r.name, Class::Extension);
        }
        let before = kept.entry(r.name.clone()).or_default();
        if before.is_empty() {
            names.push(r.name.clone());
        }
        if r.op == "=" {
            if let Some(d) = before.iter().find(|x| x.op == "=") {
                if d.words != r.words || d.params != r.params {
                    return refuse(&r.name, Class::Redefined);
                }
                continue;
            }
        }
        let has = |op: &str| before.iter().any(|x| x.op == op);
        if (r.op == "/=" && has("//=")) || (r.op == "//=" && has("/=")) {
            return refuse(&r.name, Class::Extension);
        }
        let generic_before = before.iter().any(|x| !x.params.is_empty());
        let extended_before = before.iter().any(|x| x.op != "=");
        if (generic_before && r.op != "=") || (!r.params.is_empty() && extended_before) {
            return refuse(&r.name, Class::Extension);
        }
        before.push(r);
    }
    let mut out = Vec::new();
    for name in names {
        let rs = &kept[&name];
        let params = rs[0].params.clone();
        let def = if rs.iter().any(|r| r.op == "/=") {
            let mut alts = Vec::new();
            for r in rs {
                match def_of(&r.ent) {
                    Def::Ty(t) => alts.extend(t),
                    Def::Gr(_) => return refuse(&name, Class::Extension),
                }
            }
            Def::Ty(alts)
        } else if rs.iter().any(|r| r.op == "//=") {
            let mut alts: Grp = Vec::new();
            for r in rs {
                match paren_group(&r.ent) {
                    Some(g) => alts.extend(g.iter().cloned()),
                    None => alts.push(vec![r.ent.clone()]),
                }
            }
            unparen(&alts)
        } else {
            def_of(&rs[0].ent)
        };
        out.push(Merged { name, params, def });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The schema model.
// ---------------------------------------------------------------------------

/// What a name stands for.
enum Meaning {
    Rule,
    Param(String),
    Prelude(&'static str),
    Socket,
}

struct Builder {
    r: Reading,
    arity: BTreeMap<String, usize>,
    sockets: Vec<(String, &'static str)>,
    rule: String,
    params: Vec<String>,
}

impl Builder {
    fn vertex(&mut self, id: &str, kind: &str) {
        self.r.vertices.insert(id.to_owned(), kind.to_owned());
    }

    fn edge(&mut self, from: &str, to: &str, kind: &str, name: Option<String>) {
        self.r.edges.entry(from.to_owned()).or_default().push((
            kind.to_owned(),
            to.to_owned(),
            name,
        ));
    }

    fn note(&mut self, id: &str, sort: &str, value: &str) {
        self.r
            .constraints
            .entry(id.to_owned())
            .or_default()
            .push((sort.to_owned(), value.to_owned()));
    }

    fn meaning(&mut self, n: &NameRef) -> Res<Meaning> {
        let (m, want) = if self.params.contains(&n.name) {
            (Meaning::Param(format!("{}<{}>", self.rule, n.name)), 0)
        } else if let Some(k) = self.arity.get(&n.name) {
            (Meaning::Rule, *k)
        } else if let Some(p) = PRELUDE.iter().find(|p| **p == n.name) {
            (Meaning::Prelude(p), 0)
        } else if n.name.starts_with('$') {
            if !self.sockets.iter().any(|(s, _)| *s == n.name) {
                let kind = if n.name.starts_with("$$") {
                    "group"
                } else {
                    "choice"
                };
                self.sockets.push((n.name.clone(), kind));
            }
            (Meaning::Socket, 0)
        } else {
            return refuse(&self.rule, Class::Undefined);
        };
        if want != n.args.len() {
            return refuse(&self.rule, Class::Arity);
        }
        Ok(m)
    }

    /// The vertex a bare name stands for, or `None` when it makes one.
    fn named(&mut self, t: &T1) -> Res<Option<String>> {
        match t {
            T1 {
                left: T2::Name(n),
                op: None,
            } if n.args.is_empty() => Ok(match self.meaning(n)? {
                Meaning::Rule | Meaning::Socket => Some(n.name.clone()),
                Meaning::Param(id) => Some(id),
                Meaning::Prelude(_) => None,
            }),
            _ => Ok(None),
        }
    }

    fn rule(&mut self, m: &Merged) -> Res<()> {
        self.rule.clone_from(&m.name);
        self.params.clone_from(&m.params);
        let id = m.name.clone();
        let alias = match &m.def {
            Def::Ty(t) if t.len() == 1 => self.named(&t[0])?,
            _ => None,
        };
        match (&m.def, alias) {
            (_, Some(target)) => {
                self.vertex(&id, "choice");
                self.params_of(m);
                self.edge(&id, &target, "variant", Some("0".into()));
            }
            (Def::Gr(g), None) => {
                self.vertex(&id, "group");
                self.params_of(m);
                self.group(g, &id)?;
            }
            (Def::Ty(t), None) => {
                self.typed(t, &id, Some(m))?;
            }
        }
        Ok(())
    }

    fn params_of(&mut self, m: &Merged) {
        for p in &m.params {
            let pid = format!("{}<{p}>", m.name);
            self.vertex(&pid, "parameter");
            self.edge(&m.name, &pid, "parameter", Some(p.clone()));
        }
    }

    /// Make the vertex `id` for the type `t` and fill it; for a rule, its
    /// parameters come first.
    fn typed(&mut self, t: &[T1], id: &str, rule: Option<&Merged>) -> Res<()> {
        if t.len() > 1 {
            self.vertex(id, "choice");
            if let Some(m) = rule {
                self.params_of(m);
            }
            for (k, alt) in t.iter().enumerate() {
                let to = self.at1(alt, &format!("{id}/{k}"))?;
                self.edge(id, &to, "variant", Some(k.to_string()));
            }
            return Ok(());
        }
        let one = &t[0];
        if let Some((op, right)) = &one.op {
            let range = op == ".." || op == "...";
            self.vertex(id, if range { "range" } else { "control" });
            if let Some(m) = rule {
                self.params_of(m);
            }
            if range {
                self.note(id, "range", op);
                let lo = self.at2(&one.left, &format!("{id}/min"))?;
                self.edge(id, &lo, "min", None);
                let hi = self.at2(right, &format!("{id}/max"))?;
                self.edge(id, &hi, "max", None);
            } else {
                let target = self.at2(&one.left, &format!("{id}/target"))?;
                if !CONTROLS.contains(&op.as_str()) {
                    return refuse(&self.rule, Class::ControlOperator);
                }
                self.note(id, "operator", op);
                self.edge(id, &target, "target", None);
                let ctl = self.at2(right, &format!("{id}/controller"))?;
                self.edge(id, &ctl, "controller", None);
            }
            return Ok(());
        }
        match &one.left {
            T2::Paren(g) => match unparen(g) {
                Def::Ty(inner) => {
                    if inner.len() == 1
                        && let Some(target) = self.named(&inner[0])?
                    {
                        self.vertex(id, "choice");
                        if let Some(m) = rule {
                            self.params_of(m);
                        }
                        self.edge(id, &target, "variant", Some("0".into()));
                        return Ok(());
                    }
                    self.typed(&inner, id, rule)
                }
                Def::Gr(_) => refuse(&self.rule, Class::GroupAsType),
            },
            T2::Lit(v) => {
                self.vertex(id, "value");
                if let Some(m) = rule {
                    self.params_of(m);
                }
                self.note(id, "value", v);
                Ok(())
            }
            T2::Name(n) => {
                let meaning = self.meaning(n)?;
                if n.args.is_empty() {
                    let kind = match meaning {
                        Meaning::Prelude(p) => p,
                        _ => "choice",
                    };
                    self.vertex(id, kind);
                    if let Some(m) = rule {
                        self.params_of(m);
                    }
                    return Ok(());
                }
                self.vertex(id, "generic");
                if let Some(m) = rule {
                    self.params_of(m);
                }
                self.edge(id, &n.name, "generic", None);
                for (k, a) in n.args.iter().enumerate() {
                    let to = self.at1(a, &format!("{id}<{k}>"))?;
                    self.edge(id, &to, "argument", Some(k.to_string()));
                }
                Ok(())
            }
            T2::Map(g) | T2::Arr(g) => {
                self.vertex(
                    id,
                    if matches!(one.left, T2::Map(_)) {
                        "map"
                    } else {
                        "array"
                    },
                );
                if let Some(m) = rule {
                    self.params_of(m);
                }
                self.group(g, id)
            }
            T2::Unwrap(n) => {
                self.vertex(id, "unwrap");
                if let Some(m) = rule {
                    self.params_of(m);
                }
                let to = self.at2(&T2::Name(n.clone()), &format!("{id}/content"))?;
                self.edge(id, &to, "content", None);
                Ok(())
            }
            T2::FromName(n) => {
                self.vertex(id, "choice-from");
                if let Some(m) = rule {
                    self.params_of(m);
                }
                let to = self.at2(&T2::Name(n.clone()), &format!("{id}/group"))?;
                self.edge(id, &to, "group", None);
                Ok(())
            }
            T2::FromGroup(g) => {
                self.vertex(id, "choice-from");
                if let Some(m) = rule {
                    self.params_of(m);
                }
                let gid = format!("{id}/group");
                self.vertex(&gid, "group");
                self.group(g, &gid)?;
                self.edge(id, &gid, "group", None);
                Ok(())
            }
            T2::Tag {
                major,
                number,
                head,
                content,
            } => {
                self.vertex(id, if content.is_some() { "tagged" } else { "major" });
                if let Some(m) = rule {
                    self.params_of(m);
                }
                if content.is_none()
                    && let Some(d) = major
                {
                    self.note(id, "major", &d.to_string());
                }
                if let Some(n) = number {
                    self.note(id, "argument", n);
                }
                if let Some(h) = head {
                    let to = self.at(h, &format!("{id}/number"))?;
                    self.edge(id, &to, "number", None);
                }
                if let Some(c) = content {
                    let to = self.at(c, &format!("{id}/content"))?;
                    self.edge(id, &to, "content", None);
                }
                Ok(())
            }
        }
    }

    /// The vertex a type at `id` is: what a bare name stands for, or a new
    /// vertex.
    fn at(&mut self, t: &[T1], id: &str) -> Res<String> {
        if t.len() == 1 {
            if let Some(target) = self.named(&t[0])? {
                return Ok(target);
            }
            if t[0].op.is_none()
                && let T2::Paren(g) = &t[0].left
            {
                return match unparen(g) {
                    Def::Ty(inner) => self.at(&inner, id),
                    Def::Gr(_) => refuse(&self.rule, Class::GroupAsType),
                };
            }
        }
        self.typed(t, id, None)?;
        Ok(id.to_owned())
    }

    fn at1(&mut self, t: &T1, id: &str) -> Res<String> {
        self.at(std::slice::from_ref(t), id)
    }

    fn at2(&mut self, t: &T2, id: &str) -> Res<String> {
        self.at1(
            &T1 {
                left: t.clone(),
                op: None,
            },
            id,
        )
    }

    fn group(&mut self, g: &Grp, id: &str) -> Res<()> {
        if g.len() > 1 {
            for (j, alt) in g.iter().enumerate() {
                let aid = format!("{id}//{j}");
                self.vertex(&aid, "group");
                self.entries(alt, &aid)?;
                self.edge(id, &aid, "alternative", Some(j.to_string()));
            }
            return Ok(());
        }
        self.entries(&g[0], id)
    }

    fn entries(&mut self, es: &[Ent], id: &str) -> Res<()> {
        for (k, e) in es.iter().enumerate() {
            let eid = format!("{id}[{k}]");
            self.vertex(&eid, "entry");
            if let Some(o) = &e.occur {
                self.note(&eid, "occurrence", o);
            }
            match &e.key {
                Some(MKey::Text(t)) => self.note(&eid, "key", t),
                Some(MKey::Type(t, cut)) => {
                    if *cut {
                        self.note(&eid, "cut", "^");
                    }
                    let to = self.at1(t, &format!("{eid}/key"))?;
                    self.edge(&eid, &to, "key", None);
                }
                None => {}
            }
            let vid = format!("{eid}/value");
            let to = if e.key.is_none()
                && e.ty.len() == 1
                && e.ty[0].op.is_none()
                && let T2::Paren(g) = &e.ty[0].left
            {
                match unparen(g) {
                    Def::Ty(inner) => self.at(&inner, &vid)?,
                    Def::Gr(inner) => {
                        self.vertex(&vid, "group");
                        self.group(&inner, &vid)?;
                        vid
                    }
                }
            } else {
                self.at(&e.ty, &vid)?
            };
            self.edge(&eid, &to, "value", None);
            self.edge(id, &eid, "entry", Some(k.to_string()));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The canonical text.
// ---------------------------------------------------------------------------

/// The canonical line of a merged rule.
fn canonical_rule(m: &Merged) -> String {
    let mut line = m.name.clone();
    if !m.params.is_empty() {
        line.push('<');
        line.push_str(&m.params.join(", "));
        line.push('>');
    }
    line.push_str(" = ");
    match &m.def {
        Def::Gr(g) => {
            line.push('(');
            line.push_str(&group_text(g));
            line.push(')');
        }
        Def::Ty(t) => line.push_str(&type_text(t, 2)),
    }
    line.push('\n');
    line
}

/// The text of a type at a level: 2 for a whole type, 1 for a `type1`
/// place, 0 for a `type2` place. A choice below level 2 and an operator
/// below level 1 are parenthesised; parentheses the type was written with
/// are dropped and put back only where the level needs them.
fn type_text(t: &[T1], level: u8) -> String {
    if t.len() == 1 {
        return t1_text(&t[0], level);
    }
    let s = t
        .iter()
        .map(|a| t1_text(a, 1))
        .collect::<Vec<_>>()
        .join(" / ");
    if level < 2 { format!("({s})") } else { s }
}

fn t1_text(t: &T1, level: u8) -> String {
    match &t.op {
        Some((op, right)) => {
            let s = format!("{} {op} {}", t2_text(&t.left, 0), t2_text(right, 0));
            if level < 1 { format!("({s})") } else { s }
        }
        None => t2_text(&t.left, level),
    }
}

fn name_text(n: &NameRef) -> String {
    if n.args.is_empty() {
        n.name.clone()
    } else {
        let a: Vec<String> = n.args.iter().map(|x| t1_text(x, 1)).collect();
        format!("{}<{}>", n.name, a.join(", "))
    }
}

fn t2_text(t: &T2, level: u8) -> String {
    match t {
        T2::Lit(v) => v.clone(),
        T2::Name(n) => name_text(n),
        T2::Paren(g) => match unparen(g) {
            Def::Ty(inner) => type_text(&inner, level),
            Def::Gr(g) => format!("({})", group_text(&g)),
        },
        T2::Map(g) => format!("{{{}}}", group_text(g)),
        T2::Arr(g) => format!("[{}]", group_text(g)),
        T2::Unwrap(n) => format!("~{}", name_text(n)),
        T2::FromName(n) => format!("&{}", name_text(n)),
        T2::FromGroup(g) => format!("&({})", group_text(g)),
        T2::Tag {
            major,
            number,
            head,
            content,
        } => {
            let mut s = String::from("#");
            if let Some(d) = major {
                s.push(*d);
            }
            if let Some(n) = number {
                s.push('.');
                s.push_str(n);
            }
            if let Some(h) = head {
                s.push_str(".<");
                s.push_str(&type_text(h, 2));
                s.push('>');
            }
            if let Some(c) = content {
                s.push('(');
                s.push_str(&type_text(c, 2));
                s.push(')');
            }
            s
        }
    }
}

fn group_text(g: &Grp) -> String {
    g.iter()
        .map(|alt| alt.iter().map(entry_text).collect::<Vec<_>>().join(", "))
        .collect::<Vec<_>>()
        .join(" // ")
}

fn entry_text(e: &Ent) -> String {
    let mut s = String::new();
    if let Some(o) = &e.occur {
        s.push_str(o);
        s.push(' ');
    }
    match &e.key {
        Some(MKey::Text(k)) => {
            s.push_str(k);
            s.push_str(": ");
        }
        Some(MKey::Type(k, cut)) => {
            s.push_str(&t1_text(k, 1));
            if *cut {
                s.push_str(" ^");
            }
            s.push_str(" => ");
        }
        None => {}
    }
    if e.key.is_none()
        && e.ty.len() == 1
        && e.ty[0].op.is_none()
        && let T2::Paren(g) = &e.ty[0].left
    {
        match unparen(g) {
            Def::Ty(inner) => s.push_str(&type_text(&inner, 2)),
            Def::Gr(g) => {
                s.push('(');
                s.push_str(&group_text(&g));
                s.push(')');
            }
        }
        return s;
    }
    s.push_str(&type_text(&e.ty, 2));
    s
}
