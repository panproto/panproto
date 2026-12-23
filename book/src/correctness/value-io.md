# Reading and writing values

This page says how panproto spells a value in JSON, TOML, YAML, XML, CSV and TSV, what it refuses to write, and when it returns the bytes it read. A value that a format cannot express is refused with an error, and the source bytes of an unedited document are kept by the preserving readers for JSON and TOML. The other four preserving readers have the gaps listed under [Limits](#limits).

## One record, written two ways

Take a record with one decimal field whose document reads `{ "value" : 1.50 }`. A *canonical* writer builds output from the value alone, so it chooses the spacing and writes `{"value":1.50}`. A *preserving* reader keeps the source document beside the value, and its writer returns that document when nothing has been edited.

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use panproto_io::json_pathway::emit_json_bytes;
use panproto_io::unified_codec::UnifiedCodec;
use panproto_schema::SchemaBuilder;

let protocol = panproto_protocols::database::cassandra::protocol();
let schema = SchemaBuilder::new(&protocol)
    .vertex("root", "table", None)?
    .vertex("value", "decimal", None)?
    .edge("root", "value", "prop", Some("value"))?
    .build()?;

let codec = UnifiedCodec::json("cassandra")?;
let input: &[u8] = b"{ \"value\" : 1.50 }\n";
let (instance, source) = codec.parse_wtype_preserving(&schema, input)?;

// The preserving writer returns the source bytes.
assert_eq!(codec.emit_wtype_preserving(&schema, &instance, &source)?, input);

// The canonical writer chooses the spacing and keeps the scale of 1.50.
let canonical = emit_json_bytes(&schema, &instance, "cassandra")?;
assert_eq!(canonical, br#"{"value":1.50}"#);
# Ok(())
# }
```

[`UnifiedCodec`](https://github.com/panproto/panproto/blob/main/crates/panproto-io/src/unified_codec.rs) is the preserving codec, and it needs the `tree-sitter` feature.

## Which value is written how

The table gives the canonical spelling of one scalar in the value of a field or cell. A *declared kind* is the value kind that the schema gives the field. The XML, CSV and TSV writers hold every value as text, so they write a value other than a string only where a declared kind reads that text back as the same value. The YAML codec writes canonical output in JSON syntax, which is also YAML, and needs `tree-sitter`. Its canonical writer refuses an infinite or NaN float; the `.inf` and `.nan` spellings in the table are written by the preserving writer when it writes an edited value.

<a id="L-value-io-2"></a>
**A canonical writer writes the spelling of its format or refuses.** It never substitutes another value or format.

<a id="L-value-io-7"></a>
<a id="L-value-io-11"></a>

| Value | JSON | TOML | YAML | XML text | CSV and TSV cell |
|---|---|---|---|---|---|
| null | `null` | refused | `null` | element marked `xsi:nil="true"` | refused |
| boolean | `true`, `false` | `true`, `false` | `true`, `false` | `true`, `false` | `true`, `false` |
| integer | digits | digits | digits | digits | digits |
| finite decimal | scale kept, so `1.50` stays `1.50` | scale kept | scale kept | positional only | scale kept |
| infinity or NaN decimal | refused | refused | refused | refused | refused |
| finite float | shortest text that reads back as the same binary64 | same | same | same | same |
| infinity or NaN float | refused | `inf`, `nan` | `.inf`, `.nan` when preserving; refused when canonical | `INF`, `NaN` | refused |
| string | quoted and escaped | quoted, as a basic, literal or multi-line string | quoted and escaped | markup characters as entities | written as it is |

A negative infinity or NaN takes a leading minus sign. `-NaN` is a panproto spelling, which an XML Schema validator rejects. A NaN whose payload is not the canonical one is refused. An exact decimal with a positive exponent such as `1e2` is written that way on JSON, TOML, YAML, CSV and TSV, and is refused on XML, whose decimals have no exponent.

An integer too large for 64 bits is written in digits. If the digits would exceed the 64 MiB output allowance, JSON, TOML and YAML write `{significand}e{zeros}` where the declared kind is big integer, and XML, CSV and TSV refuse the value.

<a id="L-value-io-6"></a>
**Byte strings.** Bytes are written as text in the encoding that the field declares (Base64 and its URL and padded forms, hex, raw UTF-8 or Latin-1). Raw encoding of bytes that are not valid UTF-8 is refused. The JSON writer produces the same text as the generic byte encoder, at any depth below 128. [Bytes and expressions](values/bytes-and-expressions.md) covers the encodings.

<a id="L-value-io-5"></a>
**Temporal values.** A format writes a temporal value only if reading the text back under the declared kind gives the same value, and each format adds its own condition. The table describes production. The model differs from it on YAML and on values with an [unwritten UTC offset](values/temporals.md#L-values-39), as described under [Limits](#limits). No format writes such a value, because its text reads back as a value without an offset.

| Format | Temporal values it writes |
|---|---|
| XML, CSV, TSV | every one that reads back |
| JSON | complete values only |
| YAML, canonical writer | complete values only, as quoted JSON strings |
| YAML, preserving writer | every one that reads back, as `!!timestamp` and the quoted text |
| TOML | a date with a four digit year, month and day and no offset; a time with hour, minute and second and no offset; or both together, with no offset, `Z`, or a `±hh:mm` offset |

[Dates and times](values/temporals.md) defines complete values and offsets.

A refusal is an [`EmitValueError`](https://docs.rs/panproto-io/latest/panproto_io/error/struct.EmitValueError.html) with the reason `NotRepresentable`, `NonFinite`, `NullNotRepresentable`, `AbsentNotRepresentable` or `LimitExceeded`. [Proofs of 2, 5, 6, 7 and 11](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-2).

## Round trip

<a id="L-value-io-1"></a>
**What a canonical writer writes, the reader of the same format reads back.** Strings, booleans and nulls come back from the reader alone. Numbers and temporal values come back when they are read under their declared kind, because text such as `7` does not say which numeric type it had. Production reads TOML and YAML only through the preserving reader, so the round trip comparison below covers JSON, XML, CSV and TSV.

For the reference model the reason is that each writer's escapes are exactly those its reader undoes, and that numbers are written in full. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-1).

<a id="L-value-io-19"></a>
**The blob object.** JSON writes a blob reference as `{"$type":"blob","mimeType":…,"ref":{"$link":…},"size":…}`, and reads that object back as the same blob. The reader recognises a blob only if the object has exactly these four members, `$type` is `blob`, and `size` is an unsigned integer up to `u64::MAX`. Any other object stays an ordinary object. A blob must be the value of a member of an open object at depth 125 or less, and is refused elsewhere. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-19).

## Reading

<a id="L-value-io-4"></a>
**Each format reads one scalar by its own grammar.** Invalid input is refused, and no reader recovers a prefix of it. The following holds of the reference model.

- JSON, TOML and YAML first try `null` (not TOML), then `true` and `false`, then a quoted string, then a number. YAML also reads `Null`, `NULL`, `~` and an empty scalar as null, and keeps any other unquoted scalar that is not a number as text. TOML reads a temporal value where its grammar admits one.
- XML, CSV and TSV read text. The declared kind of the field then turns it into a number, boolean or temporal value.
- JSON, TOML and YAML trim surrounding white space. XML, CSV and TSV keep it, and XML reads a carriage return, alone or before a line feed, as a line feed.
- A number must be a complete numeral of the format. [Reading values under a kind](values/coercion.md) says which numeric type it becomes.

[Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-4).

## Null and absence

A field may hold an explicit null, or it may be absent. The two stay distinct.

<a id="L-value-io-3"></a>
**A canonical writer never turns a null into an absence.** It writes the null syntax of the format or refuses.

| Format | Explicit null | Absent |
|---|---|---|
| JSON, YAML | `null` | member omitted |
| XML | `xsi:nil="true"` | element omitted |
| TOML | refused | key omitted |
| CSV, TSV | refused | refused, since a row cannot skip a cell |

An empty string is neither of the two. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-3).

## Duplicate names and XML names

<a id="L-value-io-9"></a>
**A repeated member name is refused.** The canonical JSON and XML readers never keep the first or the last of two members. They report [`DuplicateMember`](https://docs.rs/panproto-io/latest/panproto_io/error/enum.ParseInstanceError.html) with the name and the byte offset of its second occurrence. JSON compares names after decoding escapes, so `"a"` and `"\u0061"` are one name. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-9).

<a id="L-value-io-18"></a>
<a id="L-value-io-31"></a>
**An XML name is its namespace URI and local name.** The canonical reader treats `p:x` and `q:x` as one name when `p` and `q` are bound to the same namespace, and two such attributes on one element are a duplicate. A schema edge named `{uri}local` selects that element under any prefix. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-18).

<a id="L-value-io-23"></a>
**The preserving readers refuse repeated keys too.** This applies to JSON object keys (compared after decoding), TOML keys, YAML mapping keys and XML attributes. The preserving XML reader compares attribute names as they are written, so it does not apply the namespace rule above. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-23).

## XML entities and encodings

<a id="L-value-io-12"></a>
<a id="L-value-io-26"></a>
**Entity expansion is bounded.** The reader expands the five predefined entities, character references and the entities that the document declares. Each expansion either completes or returns an error, with no partial text.

| Condition | Bound or refusal |
|---|---|
| Nesting of declared entities | at most 16 |
| Expanded text | at most 1,048,576 bytes |
| Undeclared or recursive entity, incomplete reference | refused |
| Character outside XML 1.0 `Char` | refused |

The canonical reader also admits at most 4,096 namespace declarations on one element. [Proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-12).

<a id="L-value-io-10"></a>
<a id="L-value-io-13"></a>
**Canonical output is UTF-8 without a byte order mark.** The canonical XML reader accepts UTF-8, UTF-16 with a byte order mark, ISO-8859-1 and US-ASCII. The writer never carries a declaration of another encoding into its output. The JSON, CSV and TSV readers skip a UTF-8 byte order mark, and error offsets still count it. [Proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-10).

## CSV and TSV

<a id="L-value-io-17"></a>
<a id="L-value-io-30"></a>
**A quote is ordinary text in TSV.** TSV has no quoting, so a cell holding a tab or a line break cannot be written and is refused. The CSV reader accepts quoted fields, but the canonical CSV writer never quotes, so it refuses a cell holding a comma, a quote or a line break. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-17).

<a id="L-value-io-14"></a>
**`#` does not start a comment.** A line that begins with `#` is data unless the caller configures a comment prefix. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-14).

<a id="L-value-io-15"></a>
<a id="L-value-io-28"></a>
**`_` is text.** Neither format has a default spelling for a missing value. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-15).

<a id="L-value-io-16"></a>
<a id="L-value-io-29"></a>
**In a one column table, an empty line is a row holding the empty string.** With two or more columns an empty line is skipped, and a line with the wrong number of fields is refused. Repeated header names are refused. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-16).

## Preserving source bytes

A preserving reader returns the value and a *complement*, which is the record of the source document that the value does not hold.

<a id="L-value-io-22"></a>
**The preserving reader keeps the source.** In the reference model it accepts exactly what the reader of the same format accepts, and pairs the value with the input bytes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-22).

<a id="L-value-io-20"></a>
<a id="L-value-io-21"></a>
<a id="L-value-io-24"></a>
<a id="L-value-io-27"></a>
**Writing an unedited document returns its bytes.** This covers spacing, comments, quote style, entity spellings, namespace prefixes, declarations and byte order marks. It is proved for the reference model, which stores the input and returns it. Production returned the input for every accepted byte string of length at most two, placed in a one field document, on JSON and TOML. On YAML, XML, CSV and TSV it does not hold for every accepted input. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-20).

<a id="L-value-io-8"></a>
<a id="L-value-io-25"></a>
**An unedited number keeps its spelling.** The text `1.00e+2` stays `1.00e+2`, though `100` is the same number. On TOML this holds for exact decimals and integers of any size. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/value-io.md#P-value-io-8).

**Edits.** After a change to a scalar value (or, in XML, to an attribute value), the writer rewrites that part of the source and keeps the rest. Changes of structure are refused with `UnsupportedStructuralEdit`. These include adding or removing a node or a child, renaming an XML attribute, and adding or removing a table row or column.

To move data between schemas, see [Restriction and contraction](restrict-and-contraction.md) and [Lens laws](lenses.md).

## How this is checked

The laws are proved for functions of [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), a model written without the production codecs. Production is compared with that model by tests. For laws whose reference function only compares two strings, the statements above about production rest on tests alone. *Small numerals* means those with at most two digits and an exponent from -1 to 1.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Round trip](#L-value-io-1) | reference model | every one character string, listed large integers and special numbers; small numerals; JSON, XML, CSV and TSV | yes | every change |
| [Spelling or refusal](#L-value-io-2) | reference model | the same scope, with TOML; TOML strings compared by their reading | yes | every change |
| [Null and absence](#L-value-io-3) | reference model | both states on the default writers | yes | every change |
| [Reading](#L-value-io-4) | reference model | byte strings of length at most two, JSON, XML, CSV and TSV | yes | every change |
| [Temporal values](#L-value-io-5) | reference model, which differs on YAML and the unwritten offset | a fixed set of temporal spellings, none with an unwritten offset; YAML not compared | yes | every change |
| [Byte strings](#L-value-io-6) | reference model | byte strings of length at most two, against the production encoder itself | yes | every change |
| [Decimal spelling](#L-value-io-7) | reference model | small numerals | yes | every change |
| [Blob object](#L-value-io-19) | reference model | every one character link and media type, and selected near misses | yes | every change |
| [Duplicate names](#L-value-io-9) | reference model | short name sequences | yes | every change |
| [XML names](#L-value-io-18) | reference model | all pairs over a small set of namespaces and names | yes | every change |
| [Entities](#L-value-io-12) | reference model | short inputs | yes | every change |
| [Output encoding](#L-value-io-10) | reference model | fixed documents in each accepted encoding | yes | every change |
| [CSV and TSV cells](#L-value-io-17) | reference model | short cells and lines | yes | every change |
| [Preserved bytes](#L-value-io-20) | reference model | none that runs in CI; fixed documents and a fixture corpus | no | every change |
| [Preserved TOML numbers](#L-value-io-25) | reference model | small numerals | no | every change |
| [Preserving duplicate keys](#L-value-io-23) | reference model | short key sequences on JSON | no | every change |

The bounded test of preserving reads against the reference model is excluded from CI because production disagrees with the model, and the test stops at its first mismatch. That mismatch is now on XML: for an empty element, production reads no value where the model reads the empty string. YAML also disagrees, as described under [Limits](#limits).

## Limits

- **The preserving YAML reader is not a YAML validator.** It recovers from some input that YAML 1.2 rejects. In a run over all byte strings of length at most two, it accepted 202 valid UTF-8 inputs whose bytes changed on output. For instance, `value: \0\n` (with a NUL byte) is written back as `value: `.
- **Invalid UTF-8 can be dropped.** The preserving XML, CSV and TSV readers accept some invalid UTF-8 and omit the byte on output. The CSV document `value\n\x80\n` is written back as `value\n\n`. Valid UTF-8 input of this size came back unchanged on XML and CSV, and on TSV when it held no NUL byte.
- **A NUL byte can abort the process on TSV.** The preserving TSV reader, given `value\n\0\n`, ran for more than a minute and then failed an assertion inside the parser. This was observed in an optimised build with assertions on.
- **Booleans in text formats are outside the model.** The production XML, CSV and TSV writers write `true` and `false` for a boolean under a boolean kind. The reference model refuses booleans in these formats, so no proof or comparison covers that case.
- **Temporal values on YAML differ from the model.** The model refuses a value without an offset on YAML and accepts every other one. Production's preserving writer accepts a value without an offset, and its canonical writer accepts one that is complete. No test compares the two.
- **The unwritten UTC offset differs from the model.** The model reads a text back under a descriptor that includes the unwritten offset, so it accepts the date-time `2024-01-02T03:04:05` with that offset on every format. Production reads under the declared kind and refuses it. The comparison contains no value of this kind.
- **Very large integers differ from the model in CSV and TSV.** The reference model writes the exponent form there, and production refuses a big integer whose digits exceed the output allowance.
- **Preserving edits change values only.** A change of structure needs the canonical writer, which does not keep the source layout.
- **Depth and size are bounded.** JSON nesting stops at 128 levels, and one canonical output is at most 64 MiB.
