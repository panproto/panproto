# Reading values under a kind

A parser finds a piece of text in a document, and the schema says what kind of value belongs there. This page states which texts each kind accepts, what the resulting value keeps, and when the text is refused. It also covers the conversion of an existing value to another kind, as when a migration changes the type of a column. In both cases panproto returns a value or a typed reason for refusing. It does not truncate or substitute a default, and it rounds only where the rules for floats below say so.

## A number that a 32-bit float cannot hold

The integer 16,777,217 is $2^{24} + 1$. A 32-bit float has 24 significant bits, so it cannot hold this number, and the nearest float is 16,777,216. The number 0.1 cannot be held exactly either, but `0.1` is the shortest decimal text of the nearest 32-bit float, so the text can be recovered from the float.

```rust
use panproto_inst::Value;
use panproto_inst::value::coerce::{LexClass, Lexeme, coerce, coerce_value};
use panproto_inst::value::{DecimalValue, FidelityReason, ValueSite};
use panproto_schema::{ScalarKind, ValueSpec};

let float32 = ValueSpec::new(ScalarKind::Float { bits: 32 });
let read = |text| coerce(&Lexeme::new(text, LexClass::Number), &float32).map_err(|e| e.reason);
let convert = |value| {
    coerce_value(&value, &float32, ValueSite::unknown()).map_err(|e| e.reason)
};
let refused = Err(FidelityReason::PrecisionExceeded { max: 9 });

// Reading text: 0.1 is accepted as the nearest float, 16777217 is refused.
assert_eq!(read("0.1"), Ok(Value::Float(f64::from(0.1_f32))));
assert_eq!(read("16777217"), refused);

// Converting a typed value: the float must equal the number.
assert_eq!(convert(Value::Int(16_777_216)), Ok(Value::Float(16_777_216.0)));
assert_eq!(convert(Value::Int(16_777_217)), refused);
assert_eq!(convert(Value::Decimal(DecimalValue::parse("0.1").unwrap())), refused);
```

[`coerce`](https://docs.rs/panproto-inst/latest/panproto_inst/value/coerce/fn.coerce.html) reads text and [`coerce_value`](https://docs.rs/panproto-inst/latest/panproto_inst/value/coerce/fn.coerce_value.html) converts a value. The next three sections are about the first function, and the two after them are about the second.

## The kind decides the reading

`coerce` works from three inputs. The *lexeme* is the text of the scalar without quotation marks or escapes. Its *lexical class* is what the format said about the text: a number, a string, a boolean, a null, a date or time, bytes, or a scalar with a type tag. The *value specification* ([`ValueSpec`](https://docs.rs/panproto-schema/latest/panproto_schema/value_kinds/struct.ValueSpec.html)) is the declared kind together with parameters such as the scale of a decimal. In `{"n": "12"}` the lexeme is `12` and its class is string, whereas in `{"n": 12}` the class is number.

<a id="L-values-2"></a>
**The kind and its own parameters determine the result.** Suppose that an integer kind has a width from 1 to 128, and that a float kind has a width of 16, 32 or 64. Then the table gives the reading of a lexeme that is not null and has no tag. The result depends on the lexeme, its class, the kind, the parameters listed for the kind, and the [numeral dialect](#numeral-dialects) where one applies. Other parameters, such as a maximum length, have no effect.

| Kind | Accepts | Parameters | Reasons for refusal |
|---|---|---|---|
| `Bool` | `true` and `false` in any letter case | none | `InvalidEncoding` |
| `Int` | a numeral whose value is an integer in the range of the width, such as `5`, `5.0` or `1e3` | width, signedness | `ScaleExceeded` for a fraction, `Overflow` outside the range, `NonFinite` for a NaN or an infinity |
| `BigInt` | a numeral whose value is an integer of any size | none | `ScaleExceeded`, `NonFinite` |
| `Float` | a numeral, a NaN or an infinity, as described [below](#numerals-read-as-floats) | float reading | `Overflow`, `PrecisionExceeded` |
| `Decimal` | a numeral, a NaN with an optional payload, or an infinity | precision, scale | `ScaleExceeded`, `PrecisionExceeded` |
| `Str`, `Token` | any text | none | none |
| `Bytes` | text in the declared encoding | none | `InvalidEncoding` |
| `Date`, `Time`, `DateTime` | a date or time in a [written form](temporals.md) of that kind | whether an offset is required or forbidden | `InvalidTemporal`, `OffsetRequired`, `OffsetForbidden` |

The four numeric kinds accept the classes number and string, so the JSON string `"12"` can be read into an integer field. They refuse text that is not a numeral, and lexemes of the other classes, with `NotANumber`. The remaining kinds in the table refuse a lexeme of class number with `NotANumberForKind`: the number `12` is not accepted into a string field. Strings, tokens, bytes and temporals also refuse booleans. A null lexeme becomes `Value::Null` under every kind, because validation decides whether a field may be null.

Under `Any` the class decides. A numeral without a point or an exponent becomes `Int`, or `BigInt` outside the 64-bit range. Another numeral becomes `Float` if the shortest text of the nearest 64-bit float denotes the same number, and `Decimal` if not. Thus `0.10` becomes `Float(0.1)`, and `1e400`, which no 64-bit float can hold, becomes a decimal. A string becomes `Str`, a date or time `Temporal`, a boolean `Bool`, and bytes are read as base64.

The law holds because `coerce` tests first for a null, then for a tag, then for a dialect, and then branches on the kind, and each branch reads only the parameters in its row. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/coercion.md#P-values-2).

## What each kind keeps

<a id="L-values-4"></a>
**An accepted value determines the listed parts of its text.** Suppose `coerce` accepts a lexeme that is not null, under a specification as in the previous law, and a float kind uses the exact reading defined in the next section. Then the parts in the second column can be recovered from the value. If a numeral dialect applies, the statement is about the text that the dialect produces.

| Kind | Kept | Lost |
|---|---|---|
| `Str`, `Token` | the whole text | nothing |
| `Date`, `Time`, `DateTime` | the whole text | nothing |
| `Decimal` | the sign, also of a zero, the digits, and the exponent; for a NaN the sign, the signalling flag and the payload | a written `+`, leading zeros, and the position of the point: `1.50` and `150e-2` give one value |
| `Int`, `BigInt` | the number | everything else: `5`, `+5` and `5.0` give one value, and `-0` gives 0 |
| `Float` | the nearest float, with the sign of a zero, an infinity or a NaN | the spelling: `1.50` gives 1.5 |
| `Bool` | the truth value | letter case |
| `Bytes`, as raw text, Latin-1, or base64 with required padding | the whole text | nothing |
| `Bytes`, in hexadecimal | the bytes | letter case |
| `Bytes`, in base64 with optional padding | the bytes | whether padding was written |
| `Any` | as for the kind that the lexeme's class or tag selects | the same |

For the kinds that keep the whole text, the reason is that each reader records every character that can vary. A temporal, for instance, records its separator, the letter case of `Z` and the form of its offset, and printing it returns the text. For base64 the length of the byte string determines the length of the text, and panproto refuses text whose unused final bits are not zero, so two texts with the same padding cannot decode to the same bytes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/coercion.md#P-values-4).

## Numerals read as floats

A float specification has one of two readings. The *exact* reading is the default. The *nearest* reading, `FloatReading::NearestKeepingLexeme`, is for columns whose source stored binary floats and wrote them as decimal text that need not be the shortest. In both, $L(t)$ is the float of the declared width that is nearest to the numeral $t$; if two are equally near, it is the one whose last significand bit is zero. The *shortest text* of a float is the decimal with the fewest digits that rounds back to it, as defined on [Floats and decimals](numbers.md).

<a id="L-values-34"></a>
**The exact reading accepts a numeral only if the float stands for it.** For the widths 16, 32 and 64, a numeral $t$ gives $L(t)$ if $L(t)$ equals $t$, or if the shortest text of $L(t)$ denotes the same number as $t$. If $t$ lies beyond the largest finite float, so that it rounds to an infinity, it is refused with `Overflow`. Every other numeral is refused with `PrecisionExceeded`, which reports 5, 9 or 17 digits according to the width.

Thus `0.1` is accepted at 64 bits though no binary float equals one tenth, and `16777216` is accepted at 32 bits because the float equals it. The numeral `9007199254740993`, which is $2^{53} + 1$, is refused at 64 bits. When two decimals are both shortest and equally near the float, only the one with an even last digit is its shortest text: `1125899906842624.2` is accepted and `1125899906842624.3` is refused, though both round to the same float. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/numerals.md#P-values-34).

<a id="L-values-31"></a>
**The nearest reading accepts every numeral.** For the widths 16, 32 and 64, and a lexeme of class number or string without a dialect, a numeral $t$ gives $L(t)$ with the sign of $t$, and a numeral that rounds beyond the largest finite float gives the infinity of its sign. Text that is neither a numeral nor a spelling of a NaN or infinity is refused with `NotANumber`.

This reading loses information: `16777217` at 32 bits gives the same value as `16777216`. A parser that uses it must keep the source text itself. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/numerals.md#P-values-31).

## Converting a value to another kind

`coerce_value` takes a value that already exists. Its conversion of a number to a float must be exact, whereas `coerce` accepts the text `0.1`.

<a id="L-values-3"></a>
**Conversion does not change a number.** Suppose that an integer kind has a width from 1 to 128, and that a float kind has a width of 16, 32 or 64 and the exact reading. An `Int`, a `BigInt` or a finite `Decimal` that is converted to a numeric kind gives a value equal to it, or a refusal. The table lists the other cases.

| Value | Target | Result |
|---|---|---|
| any | `Any` | the value unchanged |
| `Int`, `BigInt`, finite `Decimal` | `Float` | the float equal to the number; without one, `Overflow` or `PrecisionExceeded` |
| `Int`, `BigInt`, finite `Decimal` | `Int`, `BigInt`, `Decimal` | the same number, or the reason that the target gives in the first table |
| `Float` | `Float` | the value unchanged if the width holds it; a NaN is refused with `NonFinite` if its payload does not fit |
| finite `Float` | any other kind | the reading of its shortest text, so `Float(0.1)` becomes the decimal 0.1 |
| infinite or NaN `Float` | any other kind | `NonFinite` |
| infinite or NaN `Decimal` | `Decimal` | the value unchanged |
| infinite or NaN `Decimal` | `Float`, `BigInt` | `NonFinite` |
| infinite or NaN `Decimal` | `Int` | refused, with `NonFinite` or `NotANumber` |
| `Int`, `BigInt`, any `Decimal` | a kind that is not numeric | `NotANumberForKind` |
| `Str`, `Token` | any | the reading of its text, as a lexeme of class string |
| `Bool`, `Temporal`, `Null` | any | the reading of its text, in its own class |
| bytes, links, blobs, records, lists, labelled nulls | any | the value unchanged |

The last row means that `coerce_value` does not check the type of a value that has no scalar text. Validation does that. Note also that `Int(5)` is not accepted into a string field, whereas `Str("5")` is accepted into an integer field.

For an exact number the function writes the number out in full, with an exponent, and reads it back in the target kind. The proof shows that this text denotes the same number and that each target compares it with its range, precision and scale without rounding. For a finite float the shortest text need not equal the float, so the law makes no claim that `Float(0.1)` and the decimal 0.1 are the same number. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/coercion.md#P-values-3).

## Converting twice

<a id="L-values-5"></a>
<a id="L-values-6"></a>
**A second conversion changes nothing.** Take a specification as in the previous law. If `coerce_value` turns a value $v$ into $w$, then it turns $w$ into $w$. In addition, it leaves unchanged every value that `coerce` returns for that specification.

For a kind other than `Any` and the floats, the values that conversion leaves unchanged are exactly those that `coerce` can return for the specification without its dialect, together with the values that have no scalar text, such as lists. Under `Any` every value is left unchanged. Under a float kind the unchanged values are the finite floats that the width holds, the infinities, the NaNs whose payload fits, null, and the values without scalar text.

As an instance, the string `0.1` becomes the 32-bit float nearest to 0.1, and a second conversion finds a float that 32 bits hold. The general reason is that $w$ is already in the form that the kind produces, and its text is read back as $w$. A dialect does not interfere, since `coerce_value` applies it only to strings and tokens, which are source text. If it also applied to numbers, the decimal `1e3` would be refused by the YAML 1.1 dialect, which requires a point in a number with an exponent. [Proof of the first statement](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/coercion.md#P-values-5) and [of the characterization](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/coercion.md#P-values-6).

## Type tags

Some formats write the type of a scalar beside it. YAML has tags such as `!!int`, and jCal gives the type in a separate element. A specification may contain a *discriminator table*, which maps tag names to kinds, for instance `integer` to `Int` and `text` to `Str`. The function [`coerce_discriminated`](https://docs.rs/panproto-inst/latest/panproto_inst/value/coerce/fn.coerce_discriminated.html) takes the tag as a separate argument and uses the table. A YAML tag can also reach `coerce` as the lexical class of the scalar.

<a id="L-values-22"></a>
**A tag selects a kind or is kept.** For integer widths from 1 to 128:

- A lexeme without a tag is read by `coerce` under the specification.
- If the table contains the tag, the lexeme is read by `coerce` under the kind in the table, with its own class and all other parameters unchanged. A number tagged `text` is thus refused, as an untagged number is under `Str`.
- If there is a table and it does not contain the tag, the result is an opaque value that holds the tag and the text. The lexeme is not refused.
- If there is no table, the separate tag is ignored. A tag given as the lexical class has no effect under a declared kind, where the text is read as a string. Under `Any` it selects a kind from the names below, and an unknown tag gives an opaque value.

| Tag name, after removing `!!` or `tag:yaml.org,2002:` | Kind |
|---|---|
| `null` | the value `Null` |
| `bool`, `boolean` | `Bool` |
| `int`, `integer`, `numberLong`, `numberInt` | `BigInt` |
| `float`, `double`, `numberDouble` | `Float`, 64 bits |
| `decimal`, `numberDecimal` | `Decimal` |
| `str`, `string` | `Str` |
| `binary`, `base64` | `Bytes`, base64 with optional padding |
| `hex` | `Bytes`, hexadecimal |
| `timestamp`, `datetime`, `date-time` | `DateTime` |
| `date`, `time` | `Date`, `Time` |

The law follows by cases on whether there is a tag, a table and an entry. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/numerals.md#P-values-22).

## Numeral dialects

The text `017` is 15 in YAML 1.1, 17 in YAML 1.2, and no number at all in JSON. A *numeral dialect* in the specification says which syntax applies. The XML reader sets the dialect `Xsd`, and the CSV and TSV readers set `Json`. A dialect applies to lexemes of class number, and to strings under a numeric kind. Without a dialect, `coerce` accepts a decimal numeral with an optional sign and exponent, in which leading zeros are allowed and the digits on one side of the point may be missing. It also recognizes `NaN`, `inf` and `infinity` in any letter case and with an optional sign, and under a float kind `.nan` and `.inf` as well.

<a id="L-values-23"></a>
**A dialect decides which texts are numerals and which numbers they denote.** Let the integer width be from 1 to 128. If a dialect applies and its grammar does not contain the text, `coerce` refuses the text with `NotANumber`. If the grammar contains the text, the dialect rewrites it as an ordinary decimal numeral, or as one of `NaN`, `-NaN`, `Infinity` and `-Infinity`, that denotes the same number, and the result is that of `coerce` on the rewritten text without a dialect. If no dialect applies to the lexeme, the dialect has no effect.

| Dialect | Finite numerals beyond JSON's | NaN and infinity | Refused, for instance |
|---|---|---|---|
| `Json` | none | none | `+1`, `01`, `.5` |
| `ProtoJson` | none | `NaN`, `Infinity`, `-Infinity`, as strings under a float kind | `+1`, `01` |
| `Java` | a leading `+`, leading zeros, `.5`, `5.` | `NaN`, `Infinity`, `-Infinity`, under a float kind | `0x1F`, `1_000` |
| `Sql` | as `Java` | `NaN`, `Infinity`, `inf` and the two negative infinities in any letter case, under `Float` and `Decimal` | `+inf`, `-NaN` |
| `Xsd` | as `Java`; exponents only under a float kind | `INF`, `+INF`, `-INF`, `NaN` and `-NaN`, under a float kind | `1e3` under `Decimal` |
| `Toml` | a leading `+`; `_` between digits; unsigned `0x`, `0o` and `0b` integers | `inf` and `nan` with an optional sign | `01`, `.5`, `1__0` |
| `Yaml12` | as `Java`; unsigned `0x` and `0o` integers | `.inf` with an optional sign, `.nan`, `-.nan`, and two capitalized forms of each | `1_000`, `0b101` |
| `Yaml11` | a leading `+`, `.5`, `5.`; `_` after the first digit; `0x` and `0b` integers; octal with a leading `0`; base 60, such as `190:20:30` | as `Yaml12` | `0o17`, and `1e3`, since a float needs a point and a signed exponent |

`Yaml11` also refuses the JSON numeral `1.0e3`, and accepts `1.0e+3`. `Xsd` accepts the spelling `-NaN`, which the XML Schema grammar does not contain. The proof page gives each grammar in full with its source, and shows for each rewriting that it preserves the number. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/numerals.md#P-values-23).

## How this is checked

The columns are those of [What a value keeps](../values.md#how-this-is-checked). The tests compare the value, or the reason for a refusal with its digit count or scale, and they do not compare the wording of an error. The specifications in the third column have integer widths of 8, 16, 32 and 64.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [The kind determines the result](#L-values-2), [What each kind keeps](#L-values-4) | reference model | 20,986 texts in 22 classes under 81 specifications | yes | every change |
| [Conversion does not change a number](#L-values-3), [Converting twice](#L-values-5) | reference model | 337,876 values under 78 specifications | yes | random cases on every change; every case daily and before a release |
| [Exact reading](#L-values-34), [nearest reading](#L-values-31), 16 bits | reference model | the shortest text of every finite 16-bit float and its two neighbours in the last digit | yes | every change |
| The same two laws, 32 and 64 bits | reference model | the same texts for boundary floats: each sign and exponent with 8 fractions at 32 bits and 14 at 64 bits | yes | random cases on every change; every case daily and before a release |
| [Tags](#L-values-22) | reference model | 8 texts in 75 classes under one table with three entries, and without a table | yes, with random tables | every change |
| [Dialects](#L-values-23) | reference model | 92 texts chosen at the edges of the grammars, for each dialect, under 8 kinds | yes | every change |

## Limits

- A specification may give an integer width up to 255, but production reads every width above 128 as 128. For instance, `1e40` is refused with `Overflow` under a signed width of 200, though it is in range. The laws above thus stop at 128.
- An integer width of 0 is read as 1, and a float width other than 16, 32 or 64 is read as 64. The laws do not cover these specifications.
- `coerce_value` accepts a specification with the nearest reading, but no law describes it. It converts numbers exactly, as under the exact reading, and reads strings with the nearest reading.
- `coerce` does not check a maximum length, a vocabulary of tokens, or whether null is allowed. [Validation](../validation.md) checks these.
- The proofs assume that a number's digits fit in memory and that their count fits in a machine word. [About the proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/README.md) lists these assumptions.
