//! The plain scalars that a YAML 1.1 loader reads otherwise than the shared
//! YAML route.
//!
//! The shared YAML route reads YAML 1.2 under the core schema. A format whose
//! documents are loaded by a YAML 1.1 implementation gives some plain
//! scalars another value: `yes` is a boolean, `0755` an octal integer,
//! `1_000` an integer, and to some loaders `1e3` is a string. A reader of
//! such a format checks each plain scalar with [`divergence`] and maps or
//! refuses one its loader reads otherwise, so that a document never silently
//! means one thing to panproto and another to the tool it configures.
//! Quoting the scalar makes it a string under both.

use std::fmt;

use panproto_inst::{FInstance, Value, WInstance};
use panproto_schema::Schema;

use super::tree::{Content, Node, read_yaml};
use crate::cst_extract::CstComplement;
use crate::error::{EmitInstanceError, ParseInstanceError, UnifiedCodecError};
use crate::registry::ProtocolCodec;
use crate::traits::{InstanceEmitter, InstanceParser, NativeRepr};
use crate::unified_codec::UnifiedCodec;

/// The YAML 1.1 implementation a format's documents are loaded by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    /// The YAML 1.1 type repository (`null`, `bool`, `int`, `float`), as
    /// AWS `CloudFormation` states it reads templates, without the optional
    /// `timestamp` type, which `CloudFormation` does not support.
    Spec11,
    /// `PyYAML`'s resolver, which ansible-core loads files with: the YAML 1.1
    /// types with `timestamp`, without the one-letter booleans (`y`, `n`),
    /// and with no sign before a float's leading point.
    PyYaml,
    /// go-yaml v2 as `sigs.k8s.io/yaml` uses it, which Kubernetes clients
    /// load manifests with: the YAML 1.1 booleans, Go's integer and float
    /// literals with every `_` removed, and timestamps kept as their text.
    GoYamlV2,
}

impl Loader {
    /// The loader's name, as a refusal states it.
    const fn name(self) -> &'static str {
        match self {
            Self::Spec11 => "YAML 1.1",
            Self::PyYaml => "PyYAML (YAML 1.1)",
            Self::GoYamlV2 => "go-yaml v2",
        }
    }
}

/// The value class a loader reads a plain scalar as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// A null.
    Null,
    /// A boolean with this value.
    Bool(bool),
    /// An integer with this value, `None` when it is too large to compute
    /// here.
    Int(Option<i128>),
    /// A floating-point number.
    Float,
    /// A timestamp.
    Timestamp,
    /// A string.
    Str,
}

/// A plain scalar that a loader reads as another value than the shared
/// YAML route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// The scalar's text.
    pub text: String,
    /// What the loader reads it as.
    pub reading: Reading,
}

/// The YAML 1.1 word booleans, with the value each spells.
const WORDS: &[(&str, bool)] = &[
    ("yes", true),
    ("Yes", true),
    ("YES", true),
    ("true", true),
    ("True", true),
    ("TRUE", true),
    ("on", true),
    ("On", true),
    ("ON", true),
    ("no", false),
    ("No", false),
    ("NO", false),
    ("false", false),
    ("False", false),
    ("FALSE", false),
    ("off", false),
    ("Off", false),
    ("OFF", false),
];

/// The one-letter booleans of the YAML 1.1 type repository.
const LETTERS: &[(&str, bool)] = &[("y", true), ("Y", true), ("n", false), ("N", false)];

/// How `loader` reads the plain scalar `node` of `source`, when it reads it
/// as another value than the shared YAML route; `None` when both read it
/// alike.
///
/// A scalar that is quoted, a block scalar, tagged, or an alias is not
/// plain and is read alike by both; an anchor before a plain scalar is
/// skipped. A mapping key is not a node and is not checked.
pub fn divergence(node: &Node, source: &[u8], loader: Loader) -> Option<Divergence> {
    let Content::Scalar(value) = &node.content else {
        return None;
    };
    let mut at = source.get(node.offset..)?;
    if at.first() == Some(&b'&') {
        let name = at.iter().position(u8::is_ascii_whitespace)?;
        at = &at[name..];
        let gap = at.iter().position(|b| !b.is_ascii_whitespace())?;
        at = &at[gap..];
    }
    if matches!(at.first()?, b'"' | b'\'' | b'|' | b'>' | b'!' | b'&' | b'*') {
        return None;
    }
    let route = match value {
        Value::Null => Reading::Null,
        Value::Bool(flag) => Reading::Bool(*flag),
        Value::Int(int) => Reading::Int(Some(i128::from(*int))),
        Value::BigInt(_) => Reading::Int(None),
        Value::Float(_) | Value::Decimal(_) => Reading::Float,
        Value::Str(_) => Reading::Str,
        _ => return None,
    };
    let text = match value {
        Value::Str(text) => text.clone(),
        _ => plain_token(at),
    };
    let reading = match loader {
        Loader::Spec11 => yaml11(&text, true, false),
        Loader::PyYaml => yaml11(&text, false, true),
        Loader::GoYamlV2 => go_yaml_v2(&text),
    };
    // Where both read an integer they read the same one: the route's
    // integers are decimal, `0x` hexadecimal or `0o` octal, and a loader
    // that reads such a text as an integer gives it the same value.
    let alike = reading == route || matches!((reading, route), (Reading::Int(_), Reading::Int(_)));
    (!alike).then_some(Divergence { text, reading })
}

/// The text of the plain scalar at the start of `token`, which ends at
/// whitespace, a flow indicator or a comment.
fn plain_token(token: &[u8]) -> String {
    let end = token
        .iter()
        .position(|b| b.is_ascii_whitespace() || matches!(b, b',' | b']' | b'}' | b'#'))
        .unwrap_or(token.len());
    String::from_utf8_lossy(&token[..end]).into_owned()
}

/// Whether `text` is a `digit` followed by `digit`s and `_`s.
fn digits_with_underscores(text: &str, digit: fn(char) -> bool) -> bool {
    text.starts_with(digit) && text.chars().all(|c| digit(c) || c == '_')
}

/// Whether `text` holds a `digit`, and only `digit`s and `_`s.
fn prefixed_digits(text: &str, digit: fn(char) -> bool) -> bool {
    text.chars().any(digit) && text.chars().all(|c| digit(c) || c == '_')
}

/// The integer `text` spells in base `radix`, `_` ignored.
fn value_of(text: &str, radix: u32, negative: bool) -> Option<i128> {
    let magnitude = i128::from_str_radix(&text.replace('_', ""), radix).ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// How a YAML 1.1 resolver reads a plain scalar: the type repository's
/// when `spec` (the one-letter booleans, a sign before a leading point)
/// and `PyYAML`'s otherwise, with timestamps when `timestamps`.
fn yaml11(text: &str, spec: bool, timestamps: bool) -> Reading {
    if matches!(text, "" | "~" | "null" | "Null" | "NULL") {
        return Reading::Null;
    }
    let letters: &[(&str, bool)] = if spec { LETTERS } else { &[] };
    if let Some((_, flag)) = WORDS.iter().chain(letters).find(|(word, _)| *word == text) {
        return Reading::Bool(*flag);
    }
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if let Some(reading) = int11(unsigned, negative) {
        return reading;
    }
    let signed_leading_point = unsigned.starts_with('.') && unsigned.len() < text.len();
    let decimal = (spec || !signed_leading_point) && decimal_float(unsigned);
    if decimal
        || matches!(unsigned, ".inf" | ".Inf" | ".INF")
        || matches!(text, ".nan" | ".NaN" | ".NAN")
        || sexagesimal(unsigned, true)
    {
        return Reading::Float;
    }
    if timestamps && timestamp(text) {
        return Reading::Timestamp;
    }
    Reading::Str
}

/// The reading of an unsigned `text` when YAML 1.1 reads it as an
/// integer: binary (`0b`), hexadecimal (`0x`), octal (a leading `0`),
/// decimal, or sexagesimal, with `_` allowed after the first digit.
fn int11(unsigned: &str, negative: bool) -> Option<Reading> {
    if let Some(binary) = unsigned.strip_prefix("0b") {
        return prefixed_digits(binary, |c| matches!(c, '0' | '1'))
            .then(|| Reading::Int(value_of(binary, 2, negative)));
    }
    if let Some(hex) = unsigned.strip_prefix("0x") {
        return prefixed_digits(hex, |c| c.is_ascii_hexdigit())
            .then(|| Reading::Int(value_of(hex, 16, negative)));
    }
    if unsigned == "0" {
        return Some(Reading::Int(Some(0)));
    }
    if let Some(octal) = unsigned.strip_prefix('0') {
        return prefixed_digits(octal, |c| matches!(c, '0'..='7'))
            .then(|| Reading::Int(value_of(octal, 8, negative)));
    }
    if digits_with_underscores(unsigned, |c| c.is_ascii_digit()) {
        return Some(Reading::Int(value_of(unsigned, 10, negative)));
    }
    sexagesimal(unsigned, false).then(|| Reading::Int(sexagesimal_value(unsigned, negative)))
}

/// `text` split at its first `e` or `E` into a mantissa and an exponent.
fn split_exponent(text: &str) -> (&str, Option<&str>) {
    text.find(['e', 'E'])
        .map_or((text, None), |at| (&text[..at], Some(&text[at + 1..])))
}

/// Whether an unsigned `text` is a YAML 1.1 decimal float: a mantissa with
/// a point (`[0-9][0-9_]*` before it and `[0-9_]*` after it, or a digit
/// then `[0-9_]*` after a leading point) and an optional exponent with a
/// sign.
fn decimal_float(text: &str) -> bool {
    let (mantissa, exponent) = split_exponent(text);
    let exponent_ok = exponent.is_none_or(|e| {
        e.strip_prefix(['-', '+'])
            .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
    });
    let mantissa_ok = mantissa.split_once('.').is_some_and(|(whole, fraction)| {
        let fraction_ok = fraction.chars().all(|c| c.is_ascii_digit() || c == '_');
        if whole.is_empty() {
            fraction.starts_with(|c: char| c.is_ascii_digit()) && fraction_ok
        } else {
            digits_with_underscores(whole, |c| c.is_ascii_digit()) && fraction_ok
        }
    });
    mantissa_ok && exponent_ok
}

/// Whether an unsigned `text` is a YAML 1.1 sexagesimal number:
/// `[1-9][0-9_]*(:[0-5]?[0-9])+` for an integer, and
/// `[0-9][0-9_]*(:[0-5]?[0-9])+\.[0-9_]*` for a float when `float`.
fn sexagesimal(text: &str, float: bool) -> bool {
    let whole = match (text.split_once('.'), float) {
        (Some((whole, fraction)), true) => {
            if !fraction.chars().all(|c| c.is_ascii_digit() || c == '_') {
                return false;
            }
            whole
        }
        (None, false) => text,
        _ => return false,
    };
    let mut parts = whole.split(':');
    let head = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let head_start = |c: char| {
        if float {
            c.is_ascii_digit()
        } else {
            matches!(c, '1'..='9')
        }
    };
    !rest.is_empty()
        && head.starts_with(head_start)
        && digits_with_underscores(head, |c| c.is_ascii_digit())
        && rest.iter().all(|part| match part.as_bytes() {
            [d] => d.is_ascii_digit(),
            [a, b] => matches!(a, b'0'..=b'5') && b.is_ascii_digit(),
            _ => false,
        })
}

/// The value of a sexagesimal integer.
fn sexagesimal_value(text: &str, negative: bool) -> Option<i128> {
    let mut value: i128 = 0;
    for part in text.split(':') {
        value = value
            .checked_mul(60)?
            .checked_add(part.replace('_', "").parse::<i128>().ok()?)?;
    }
    Some(if negative { -value } else { value })
}

/// Whether `text` is a YAML 1.1 timestamp: `YYYY-MM-DD`, or `YYYY-M-D`
/// followed by `T`, `t` or blanks, `H:MM:SS`, an optional fraction, and an
/// optional `Z` or `±H[:MM]` zone after optional blanks.
fn timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digit_run = |at: usize, min: usize, max: usize| -> Option<usize> {
        let n = bytes
            .get(at..)?
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        (min..=max).contains(&n).then_some(at + n)
    };
    let blanks = |at: usize| {
        bytes
            .get(at..)
            .unwrap_or_default()
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count()
    };
    let expect = |at: usize, byte: u8| (bytes.get(at) == Some(&byte)).then_some(at + 1);
    let date = || -> Option<usize> {
        let at = expect(digit_run(0, 4, 4)?, b'-')?;
        let at = expect(digit_run(at, 1, 2)?, b'-')?;
        digit_run(at, 1, 2)
    };
    let Some(end) = date() else {
        return false;
    };
    if end == bytes.len() {
        // The date-only form has a two-digit month and day.
        return bytes.len() == 10;
    }
    let time = || -> Option<usize> {
        let at = if matches!(bytes.get(end), Some(b'T' | b't')) {
            end + 1
        } else {
            let gap = blanks(end);
            if gap == 0 {
                return None;
            }
            end + gap
        };
        let at = expect(digit_run(at, 1, 2)?, b':')?;
        let at = expect(digit_run(at, 2, 2)?, b':')?;
        let mut at = digit_run(at, 2, 2)?;
        if bytes.get(at) == Some(&b'.') {
            at = digit_run(at + 1, 0, usize::MAX)?;
        }
        let zone = at + blanks(at);
        match bytes.get(zone) {
            None => (zone == at).then_some(at),
            Some(b'Z') => Some(zone + 1),
            Some(b'+' | b'-') => {
                let at = digit_run(zone + 1, 1, 2)?;
                if bytes.get(at) == Some(&b':') {
                    digit_run(at + 1, 2, 2)
                } else {
                    Some(at)
                }
            }
            Some(_) => None,
        }
    };
    time() == Some(bytes.len())
}

/// How go-yaml v2.4 reads a plain scalar.
///
/// Its first character picks the candidates. A text in its table of words
/// is that boolean, null or float; after any other leading letter it is a
/// string. After a leading point it is a float when Go's `ParseFloat`
/// accepts it. After a digit or a sign it is, with every `_` removed, an
/// integer when Go's `ParseInt` or `ParseUint` with base 0 accepts it (a
/// leading `0` is octal; `0b`, `0o` and `0x` prefix other bases), and
/// otherwise a float when it matches
/// `[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?` and is in range.
/// A timestamp it keeps as its text, as the route does.
fn go_yaml_v2(text: &str) -> Reading {
    let words = WORDS.iter().chain(LETTERS).find(|(word, _)| *word == text);
    if let Some((_, flag)) = words {
        return Reading::Bool(*flag);
    }
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Reading::Null,
        ".nan" | ".NaN" | ".NAN" | ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF"
        | "-.inf" | "-.Inf" | "-.INF" => return Reading::Float,
        _ => {}
    }
    match text.as_bytes().first() {
        Some(b'.') => {
            if go_float(text) {
                Reading::Float
            } else {
                Reading::Str
            }
        }
        Some(b'0'..=b'9' | b'+' | b'-') => {
            let plain = text.replace('_', "");
            go_int(&plain).map_or_else(
                || {
                    if go_float(&plain) {
                        Reading::Float
                    } else {
                        Reading::Str
                    }
                },
                |value| Reading::Int(Some(value)),
            )
        }
        _ => Reading::Str,
    }
}

/// Whether `text` matches `[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?`
/// and is a finite `f64`, as Go's `ParseFloat` reads it.
fn go_float(text: &str) -> bool {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (mantissa, exponent) = split_exponent(unsigned);
    let all_digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let exponent_ok = exponent.is_none_or(|e| all_digits(e.strip_prefix(['-', '+']).unwrap_or(e)));
    let mantissa_ok = match mantissa.split_once('.') {
        Some(("", fraction)) => all_digits(fraction),
        Some((whole, fraction)) => {
            all_digits(whole) && fraction.bytes().all(|b| b.is_ascii_digit())
        }
        None => all_digits(mantissa),
    };
    mantissa_ok && exponent_ok && text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// The value Go's `strconv.ParseInt(text, 0, 64)` or, failing it,
/// `strconv.ParseUint(text, 0, 64)` reads from a `text` without `_`, or
/// `None`.
fn go_int(text: &str) -> Option<i128> {
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let lower = unsigned.to_ascii_lowercase();
    let (radix, digits) = [("0x", 16), ("0b", 2), ("0o", 8)]
        .iter()
        .find_map(|(prefix, radix)| lower.strip_prefix(prefix).map(|rest| (*radix, rest)))
        .unwrap_or_else(|| {
            if lower.len() > 1 && lower.starts_with('0') {
                (8, &lower[1..])
            } else {
                (10, lower.as_str())
            }
        });
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = value_of(digits, radix, negative)?;
    let unsigned_max = i128::from(u64::MAX);
    let range = if negative || text.starts_with('+') {
        i128::from(i64::MIN)..=i128::from(i64::MAX)
    } else {
        i128::from(i64::MIN)..=unsigned_max
    };
    range.contains(&value).then_some(value)
}

/// The first plain scalar of `node`, in document order, that `loader`
/// reads as another value than the shared YAML route, with its offset.
fn first_divergence(node: &Node, source: &[u8], loader: Loader) -> Option<(usize, Divergence)> {
    match &node.content {
        Content::Scalar(_) => divergence(node, source, loader).map(|d| (node.offset, d)),
        Content::Sequence(items) => items
            .iter()
            .find_map(|item| first_divergence(item, source, loader)),
        Content::Mapping(entries) => entries
            .iter()
            .find_map(|(_, value)| first_divergence(value, source, loader)),
    }
}

/// The instance codec of a protocol whose YAML documents a YAML 1.1 loader
/// reads: the shared YAML route's codec, which refuses a document with a
/// plain scalar the loader reads as another value
/// ([`ParseInstanceError::UnsupportedFeature`] naming the scalar and its
/// offset), so that an instance never holds a value the protocol's own
/// tools would not read. Emission is the route codec's.
pub struct Yaml11Codec {
    protocol: &'static str,
    loader: Loader,
    inner: UnifiedCodec,
}

impl Yaml11Codec {
    /// The codec of `protocol` over the bundled YAML grammar, refusing
    /// what `loader` reads otherwise.
    ///
    /// # Errors
    ///
    /// A [`UnifiedCodecError`] when the YAML grammar is not compiled in or
    /// does not initialize.
    pub fn new(protocol: &'static str, loader: Loader) -> Result<Self, UnifiedCodecError> {
        Ok(Self {
            protocol,
            loader,
            inner: UnifiedCodec::yaml(protocol)?,
        })
    }

    /// Refuse `source` when it holds a plain scalar the loader reads
    /// otherwise. A document the route refuses is left to the route codec,
    /// which reports the refusal under the protocol's name.
    fn check(&self, source: &[u8]) -> Result<(), ParseInstanceError> {
        let Ok(document) = read_yaml(source) else {
            return Ok(());
        };
        match first_divergence(&document, source, self.loader) {
            None => Ok(()),
            Some((offset, divergence)) => Err(ParseInstanceError::UnsupportedFeature {
                protocol: self.protocol.to_owned(),
                feature: format!(
                    "the plain scalar {:?}, which {} reads as another value than YAML 1.2; quote it",
                    divergence.text,
                    self.loader.name()
                ),
                byte_offset: u64::try_from(offset).ok(),
            }),
        }
    }
}

impl fmt::Debug for Yaml11Codec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Yaml11Codec")
            .field("protocol", &self.protocol)
            .field("loader", &self.loader)
            .finish_non_exhaustive()
    }
}

impl InstanceParser for Yaml11Codec {
    fn protocol_name(&self) -> &str {
        self.protocol
    }

    fn native_repr(&self) -> NativeRepr {
        InstanceParser::native_repr(&self.inner)
    }

    fn parse_wtype(&self, schema: &Schema, input: &[u8]) -> Result<WInstance, ParseInstanceError> {
        self.check(input)?;
        self.inner.parse_wtype(schema, input)
    }

    fn parse_functor(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<FInstance, ParseInstanceError> {
        self.check(input)?;
        self.inner.parse_functor(schema, input)
    }
}

impl InstanceEmitter for Yaml11Codec {
    fn protocol_name(&self) -> &str {
        self.protocol
    }

    fn emit_wtype(
        &self,
        schema: &Schema,
        instance: &WInstance,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        self.inner.emit_wtype(schema, instance)
    }

    fn emit_functor(
        &self,
        schema: &Schema,
        instance: &FInstance,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        self.inner.emit_functor(schema, instance)
    }
}

impl ProtocolCodec for Yaml11Codec {
    fn parse_wtype_preserving(
        &self,
        schema: &Schema,
        input: &[u8],
    ) -> Result<(WInstance, Option<CstComplement>), ParseInstanceError> {
        self.check(input)?;
        ProtocolCodec::parse_wtype_preserving(&self.inner, schema, input)
    }

    fn emit_wtype_preserving(
        &self,
        schema: &Schema,
        instance: &WInstance,
        complement: Option<&CstComplement>,
    ) -> Result<Vec<u8>, EmitInstanceError> {
        ProtocolCodec::emit_wtype_preserving(&self.inner, schema, instance, complement)
    }
}
