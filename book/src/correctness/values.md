# What a value keeps

When panproto reads a record, each number, string, date or byte string in it becomes a [`Value`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.Value.html). This page shows how the type declared for a field decides what is kept of the source text, and then says when panproto treats two values as the same one. Two values are the same exactly when panproto writes them as the same bytes, and those bytes contain everything that the value holds.

## One number under four kinds

Suppose a document gives a price as `1.50`. The schema assigns the price field a *kind*, which is the scalar type of the field: a decimal, a 64-bit float, a signed integer, a string and so on. The kind `Any` means that the schema declares no type. The function [`coerce`](https://docs.rs/panproto-inst/latest/panproto_inst/value/coerce/fn.coerce.html) reads the text under a kind and returns a value or a reason for refusing the text.

```rust
use panproto_inst::Value;
use panproto_inst::value::coerce::{LexClass, Lexeme, coerce};
use panproto_inst::value::{DecimalValue, FidelityReason};
use panproto_schema::{ScalarKind, ValueSpec};

let price = Lexeme::new("1.50", LexClass::Number);
let read = |kind| coerce(&price, &ValueSpec::new(kind)).map_err(|e| e.reason);
let decimal = |text| Value::Decimal(DecimalValue::parse(text).unwrap());

// A decimal keeps the digits 150 and the exponent -2.
assert_eq!(read(ScalarKind::Decimal), Ok(decimal("1.50")));
assert_ne!(read(ScalarKind::Decimal), Ok(decimal("1.5")));

// A float keeps the number and loses the final zero.
assert_eq!(read(ScalarKind::Float { bits: 64 }), Ok(Value::Float(1.5)));
assert_eq!(read(ScalarKind::Any), Ok(Value::Float(1.5)));

// An integer kind refuses a number with a fractional part.
let int = ScalarKind::Int { bits: 64, signed: true };
assert_eq!(read(int), Err(FidelityReason::ScaleExceeded { max: 0 }));
```

A field that must keep its final zeros thus needs the kind `Decimal`. A field with no declared kind does not keep them, because `Any` reads a number with a point as a float whenever the shortest decimal text of the float denotes the same number.

Other kinds keep and lose other things. The table gives one example for each group, and the linked pages state the rules.

| Source text | Kind | What the value keeps | What the value loses |
|---|---|---|---|
| `-nan` | `Float` | that it is a NaN, and its minus sign | the spelling, here the lower case ([Floats and decimals](values/numbers.md)) |
| `2024-03-01T10:00:00+00:00` | `DateTime` | the whole text, so that it differs from the same time written with `Z` | nothing ([Dates and times](values/temporals.md)) |
| `AQ` | `Bytes`, in base64 with optional padding | the byte 1 | whether the text was `AQ` or `AQ==` ([Bytes and expressions](values/bytes-and-expressions.md)) |
| `true` | `Bool` | the truth value | letter case ([Reading values under a kind](values/coercion.md)) |

A value does not hold its source text. A parser that must write an unedited document back byte for byte keeps the text beside the values, as [Reading and writing values](value-io.md) describes.

## When two values are the same

Rust's `==` is not suitable for deciding whether stored data changed, since it compares floats as IEEE 754 does. A NaN is unequal to itself under `==`, and `0.0` equals `-0.0`. For stored data panproto compares *canonical bytes*, which [`Value::canonical_bytes`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.Value.html#method.canonical_bytes) computes. The first byte says which variant of `Value` follows, for instance 1 for an integer and 13 for a decimal, and the remaining bytes give the content. The lens and migration code uses this comparison, and the canonical bytes of a whole record contain the canonical bytes of its values.

```rust
use panproto_inst::Value;
use panproto_inst::value::DecimalValue;

let same = |a: &Value, b: &Value| a.canonical_bytes() == b.canonical_bytes();
let decimal = |text| Value::Decimal(DecimalValue::parse(text).unwrap());

let nan = Value::Float(f64::NAN);
assert!(same(&nan, &nan) && nan != nan);
assert!(!same(&Value::Float(0.0), &Value::Float(-0.0)));

assert!(!same(&decimal("1.50"), &decimal("1.5")));
assert!(same(&decimal("1.50"), &decimal("150e-2")));
assert!(!same(&Value::Int(5), &decimal("5")));
```

The laws below need one definition. A value is *well formed* when its parts could have come from the parsers: each month, hour or offset is in range, a separator is present exactly when a temporal has both a date and a time, and the digits of a decimal have no leading zeros. Parsing and deserialization return only well-formed decimals and temporals.

<a id="L-values-13"></a>
**Equal bytes come only from equal values.** If two well-formed values have the same canonical bytes, then they have the same variant and the same content, including each item of a list and each field of a record. Further, if every integer beyond the 64-bit range is held in its normal form, that is, as nonzero digits without trailing zeros and a count of the zeros that follow, then the value can be read back from its bytes.

The encoding can be read from left to right with only one interpretation at each step. The first byte determines the variant. Numbers of fixed size take a fixed number of bytes, and each string, list and record begins with its length. The fields of a record are written in the order of their keys, so the order in which they are stored has no effect. An induction over the items of lists and the fields of records gives the general case. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/values.md#P-values-13).

<a id="L-values-1"></a>
**Sameness is an equivalence.** On well-formed values, having the same canonical bytes is reflexive, symmetric and transitive. Two values of different variants are never the same. Two floats are the same exactly when their 64-bit patterns are equal, so a NaN is the same as itself, and two NaNs with different payloads differ. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/values.md#P-values-1).

The next two laws apply the first one to the kinds for which several texts denote one number or one instant.

<a id="L-values-21"></a>
**Every written form of a date or time has its own bytes.** Two well-formed temporals have the same bytes only if they agree in every written field. Thus `2024-03-01T10:00:00Z`, `2024-03-01T10:00:00+00:00` and `2024-03-01 10:00:00Z` have three different encodings, though they denote one instant. The law covers complete values, values that omit fields (such as `2024-03`), infinite values, and values whose offset is known but not written. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/values.md#P-values-21).

<a id="L-values-38"></a>
**Every decimal has its own bytes.** Two well-formed decimals have the same bytes only if they agree in sign, digits and exponent, and, for a NaN, in sign, signalling flag and payload. Every decimal can be read back from its bytes. The texts `NaN`, `-NaN`, `sNaN` and `NaN1` give four different encodings, whereas `NaN` and `NaN0` are one value, since an absent payload is read as zero. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/values.md#P-values-38).

Sameness is stricter than numeric or chronological equality. The integer 5 and the decimal 5 differ in their first byte, though they are the same number. The pages on [numbers](values/numbers.md) and on [dates and times](values/temporals.md) define the comparisons that ignore the written form, and [Keys and registration](keys-and-registration.md) describes how a key chooses between them.

## The other pages on values

- [Reading values under a kind](values/coercion.md) covers `coerce`, the conversion of a value to another kind, type tags, and the number syntaxes of JSON, TOML, YAML and other formats.
- [Floats and decimals](values/numbers.md) covers NaN, rounding, the shortest text of a float, and the numeric order of decimals.
- [Dates and times](values/temporals.md) covers the written form, chronological order, and counts of seconds or smaller units since 1970.
- [Bytes and expressions](values/bytes-and-expressions.md) covers base64, hexadecimal and Latin-1 text, and the evaluation of expressions.

## How this is checked

The second column refers to the [reference model](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), a separate and simple implementation of each definition. The third and fourth columns describe tests that run `Value::canonical_bytes` and the reference encoder on the same values and compare the results.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Equal bytes come only from equal values](#L-values-13) | reference model | 1,997 values: the decimals and temporals of the last two rows, byte strings of length at most 1, 40 floats, and a few values of each other variant | yes, on values that come from reading generated texts and on binary16 floats | every change |
| [Sameness is an equivalence](#L-values-1) | reference model | every ordered pair of the same 1,997 values | yes | every change |
| [Written forms of dates and times](#L-values-21) | reference model | 658 written forms, which combine 12 date shapes, 14 time shapes and 32 date-time shapes with 11 offsets and add 20 infinite values | yes | every change |
| [Decimals](#L-values-38) | reference model | decimals of at most two digits with exponents from -2 to 2, both infinities, and NaNs with payload 0 or 1 | yes | every change |

## Limits

- The fields of [`DecimalValue`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/struct.DecimalValue.html) and of the extended temporal form are public, so a program can build a value that is not well formed. `canonical_bytes` returns bytes for it, and the laws above do not cover those bytes. Deserialization refuses such a value.
- [`Value::canonical_cmp`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.Value.html#method.canonical_cmp) orders values by their bytes. This is a total order, but it is not the numeric one: integers are written with the lowest byte first, so 256 comes before 1.
- The proofs assume that memory suffices and that lengths fit in 64 bits. [About the proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/README.md) lists these assumptions.
