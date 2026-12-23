# Canonical bytes: proofs

These are the proofs for [What a value keeps](https://panproto.dev/book/correctness/values.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

The value layer preserves both mathematical content and source representation. A decimal retains its scale and special-value payload, a temporal retains its written form, and a binary value distinguishes exact from nearest reading. We call this boundary the **representation-fidelity boundary** (RFB). The RFB separates chronological or numeric comparison from representation equality and makes each loss of source information explicit.

This page proves the four value laws on canonical bytes. The other value laws are proved on [Coercion](coercion.md), [Tags, dialects and float readings](numerals.md), [Floats](floats.md), [Decimals](decimals.md), [Temporals](temporals.md) and [Bytes and expressions](bytes-and-expressions.md). The finite scopes that the value tests share contain 600 signed numerals with at most two significand digits and exponents from -1 through 1, all 65,536 binary16 patterns, 19,098 temporal lexemes, the 65,793 byte strings of length at most two for Latin-1 text, and the 16,843,009 byte strings of length at most three for base64 text. Focused tests add separate products for special decimals, epoch boundaries, and written temporal forms, and the temporal order laws extend the 19,098 lexemes by the offsets `-04:56:02` and `+05:30:00` and by the unwritten offsets of 0 and +05:30.

One term is a definition rather than a law. Under a column's nearest-keeping-lexeme reading, `coerce` returns the nearest value of the column's width and keeps no lexeme itself; the source text the value was read from is kept by the reading route, in its complement, and the route writes it back byte for byte while the cell is unedited. We call that kept text the **nearest-reading complement** of the cell. Its round trip is a law of the route that keeps it, stated with that route; on this page the value layer's part is [the nearest-reading acceptance law](numerals.md#P-values-31), which gives the value the kept text denotes.

Every operational claim below uses the **resource-success premise** (Premise A): each requested collection length is representable on the target, and each allocation succeeds. A capacity overflow, stack exhaustion or allocator termination is a process failure, not a `Result` or `Option` outcome of the value operation. Thus a claim that an operation returns is a claim about executions satisfying Premise A; the finite executable counterparts establish this premise through their explicit bounds.

<a id="P-values-1"></a>

## Representation equality is canonical-byte equality

Used at [Representation equality is canonical-byte equality](https://panproto.dev/book/correctness/values.html#L-values-1).

### Statement

Let $D$ be the encoder domain: the set of reference values $v$ (type `Value`) for which `value_bytes(v)` is `Some`. For all values $l, r$:

1. `representation(l, r)` is `None` exactly when $l \notin D$ or $r \notin D$, and for $l, r \in D$ it is `Some(b)` with $b$ true exactly when `value_bytes(l)` and `value_bytes(r)` are the same byte string. Representation equality, written $l \approx r$, is the relation `representation(l, r) = Some(true)`.
2. $v \in D$ exactly when `write_temporal` returns `Some` for every temporal occurring in $v$: $v$ itself when it is a `Temporal`, and every temporal reachable from $v$ through the fields of an `Opaque`, the fields of an `Unknown` and the items of a `List`, at any depth. In particular every value containing no temporal is in $D$.
3. On $D$, $\approx$ is reflexive, symmetric and transitive, and $l = r$ under the derived structural equality of `Value` implies $l \approx r$.
4. On $D$, two values whose outermost variants differ are never representation equal; `Float(a)` $\approx$ `Float(b)` exactly when the 64-bit patterns $a$ and $b$ are equal (so `0.0` and `-0.0` differ, and two NaNs are equal exactly when their patterns are); `Int(a)` $\approx$ `Int(b)` exactly when $a = b$; `Bool(a)` $\approx$ `Bool(b)` exactly when $a = b$; and `LabeledNull(a)` $\approx$ `LabeledNull(b)` exactly when $a = b$.

The production relation, equality of `Value::canonical_bytes` (equivalently `Value::canonical_cmp` returning `Equal`), is required to agree with $\approx$ on the images of values in $D$, as the named differential tests check.

### Outside the domain

A pair in which some value lies outside $D$ has no reference result: `representation` returns `None`, and there is no typed refusal, since the operation is a predicate. By clause 2, this happens exactly when the value contains a temporal that `write_temporal` refuses, namely one that is not `well_formed`, one whose `form()` is `None` outside the complete layout, or a time-form infinity. The production `canonical_bytes` is total, so the differential comparison is made only on pairs for which the reference returns `Some`.

### Definitions used

- `Value` is the reference instance value of `panproto_reference::value`, with sixteen variants; its derived equality compares variants and payloads structurally, and a `Float` payload is its binary64 bit pattern, so two floats are structurally equal exactly when their patterns are.
- `Writer` is a growable byte string with primitive writers: `tag(t)` appends the one byte $t$; `u64(x)` and `i64(x)` append the eight little-endian bytes of $x$ (`to_le_bytes`); `raw(b)` appends the length of $b$ as `u64` and then $b$; `str(s)` is `raw` of the UTF-8 bytes of $s$. None of them can fail.
- `write_value(w, v)` appends a variant tag byte (0 `Bool`, 1 `Int`, 2 `Float`, 3 `Str`, 4 `Bytes`, 5 `CidLink`, 6 `Blob`, 7 `Token`, 8 `Null`, 9 `Opaque`, 10 `Unknown`, 11 `List`, 12 `LabeledNull`, 13 `Decimal`, 14 `BigInt`, 15 `Temporal`) and then the payload; it returns `Option<()>` and propagates `None` from `write_map`, from a recursive `write_value` on a `List` item, and from `write_temporal`.
- `write_map(w, m)` writes the entry count and then, in ascending key order, each key by `str` and each value by `write_value`, propagating `None`.
- `value_bytes(v)` runs `write_value` on a fresh `Writer` and returns `Some` of the bytes, or `None` when `write_value` returns `None`.
- `representation(l, r)` is defined as `Some(value_bytes(l)? == value_bytes(r)?)`, where `?` returns `None` from the function when its operand is `None`.

### Proof

1. By the definition of `representation`, the first `?` returns `None` when `value_bytes(l)` is `None`, the second returns `None` when `value_bytes(r)` is `None`, and otherwise the result is `Some` of the byte-string equality of the two encodings. With $D$ defined as the set on which `value_bytes` is `Some`, this is clause 1.
2. Clause 2 holds by structural induction on $v$, over the sixteen arms of `write_value`. The arms `Bool`, `Int`, `Float`, `Str`, `Bytes`, `CidLink`, `Blob`, `Token`, `Null` and `LabeledNull` call only the primitive writers, which cannot fail; the arms `Decimal` and `BigInt` call `write_decimal` and `write_bigint`, which return `()` and call only primitive writers. Each of these twelve arms returns `Some`, and the value contains no temporal. The arm `Temporal` returns `Some` exactly when `write_temporal` does. The arms `Opaque` and `Unknown` return `Some` exactly when `write_map` does, which by its definition holds exactly when `write_value` returns `Some` on every field value; the arm `List` returns `Some` exactly when `write_value` returns `Some` on every item. Field values and items are proper subterms of $v$, so by the induction hypothesis each returns `Some` exactly when every temporal it contains is accepted by `write_temporal`, and the temporals of $v$ are exactly the temporals of those subterms. Since `value_bytes(v)` is `Some` exactly when `write_value` returns `Some`, clause 2 follows.
3. For clause 3, `value_bytes` is a function of its argument: it starts from an empty `Writer` and its output depends only on $v$. Hence $l = r$ gives `value_bytes(l) = value_bytes(r)`, and by step 1 $l \approx r$ for $l, r \in D$; with $r = l$ this is reflexivity. Symmetry and transitivity of $\approx$ on $D$ follow from step 1, because $\approx$ is there the equality of byte strings, which is symmetric and transitive.
4. For the first part of clause 4, the first byte that `write_value` appends is the variant tag, and the sixteen tags listed above are pairwise distinct. Two values with different outermost variants thus have encodings that differ at their first byte, and by step 1 they are not representation equal.
5. For the remaining parts of clause 4, the encodings are: `Float(a)` gives the byte 2 followed by the eight bytes of `a.to_le_bytes()`; `Int(a)` gives 1 followed by `a.to_le_bytes()`; `LabeledNull(a)` gives 12 followed by `a.to_le_bytes()`; `Bool(a)` gives 0 followed by `u8::from(a)`. Each of `to_le_bytes` on `u64` and on `i64`, and `u8::from` on `bool`, is injective (the first two are bijections onto `[u8; 8]`, the third sends `false` to 0 and `true` to 1). Two encodings of one of these variants are equal exactly when their payload bytes are, hence exactly when the payloads are equal, and step 1 turns this into the stated equivalences. In particular `0.0` and `-0.0` have patterns `0x0000000000000000` and `0x8000000000000000`, which differ, and two NaNs are representation equal exactly when their patterns are.

### Tests

- Differential test: `representation_is_canonical_byte_equality_on_every_pair` in `panproto-inst::reference_coercion`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
- Differential test: `randomized_coercion_differential` in `panproto-inst::reference_coercion`

<a id="P-values-13"></a>

## Canonical value bytes are injective

Used at [Canonical value bytes are injective](https://panproto.dev/book/correctness/values.html#L-values-13).

### Statement

Under Assumption W of [L-values-10](decimals.md#P-values-10), let $\mathcal{D}$ be the encoder's domain, the set of values `v: Value` with `value_bytes(&v)` not `None`. Then:

1. (domain) $v \in \mathcal{D}$ exactly when every temporal component of $v$ satisfies `Temporal::well_formed`;
2. (injectivity) for all $v, w \in \mathcal{D}$, `value_bytes(&v) == value_bytes(&w)` implies $v = w$ under the derived `==` of `Value`;
3. (left inverse) for every $v \in \mathcal{D}$ whose big-integer components are canonical, `decode_value(&value_bytes(&v).unwrap())` is `Some(v)`;
4. (consequence) for all $v, w \in \mathcal{D}$, `representation(&v, &w)` is `Some(v == w)`.

Property 2 covers every value of $\mathcal{D}$, including a `Value::BigInt` whose fields are not canonical. The production canonical encoder `Value::canonical_bytes`, in `crates/panproto-expr/src/value.rs`, is required to equal `value_bytes` exactly.

### Outside the domain

A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. A value with an ill-formed temporal component is outside $\mathcal{D}$: `write_temporal` returns `None`, so `value_bytes` returns `None` and no bytes exist to compare; `representation` then returns `None`, which expression evaluation reports as `EvalError::UndefinedRepresentation`. A value of $\mathcal{D}$ with a noncanonical big-integer component (for instance `BigIntValue { negative: false, significand: 5, zeros: 0 }`, which lies within `i64`, or a significand ending in `0`) has bytes and satisfies property 2, but `read_bigint` refuses those bytes, so `decode_value` returns `None` on them; property 3 is stated for canonical big integers only.

### Definitions used

- Byte strings are finite sequences of bytes, $\cdot$ is concatenation and $\epsilon$ the empty string. $E(v)$ abbreviates the bytes `write_value` appends for $v$, so `value_bytes(&v)` is `Some(E(v))` for $v \in \mathcal{D}$.
- An encoder $E$ is *prefix-determining* on a set $S$ when for all $x, x' \in S$ and byte strings $s, s'$, $E(x) \cdot s = E(x') \cdot s'$ implies $x = x'$ and $s = s'$. Taking $s = s' = \epsilon$ shows that a prefix-determining encoder is injective.
- Writer primitives: `tag(t)` is the one byte $t$; `u32`, `u64` and `i64` append `to_le_bytes`, the 4 or 8 little-endian bytes of the value, a bijection between the integer type and byte arrays of that length; `len(n)` is `u64(n)`, where `u64::try_from(n)` succeeds under Assumption W, so the fallback is never taken; `raw(b)` is `len(|b|)` followed by $b$; `str(s)` is `raw` of the UTF-8 bytes of $s$; `write_digits(n)` is `str(n.to_string())`.
- Assumption W of [L-values-10](decimals.md#P-values-10): the target's pointer width is at most 64 bits, so `u64::try_from` of a `usize` succeeds and is injective, and `usize::try_from` of a `u64` that came from a `usize` succeeds with that `usize`.
- Facts N1 to N3 on `Nat` and `Int` are those of [L-values-10](decimals.md#P-values-10): `Nat` and `Int` hold canonical representations, `n.to_string()` is the decimal numeral of $n$ with no leading zero (`"0"` for zero), and an `Int` is the pair of its sign flag and magnitude, the flag set only on a nonzero magnitude.
- `write_value` writes a variant tag ($0$ `Bool`, $1$ `Int`, $2$ `Float`, $3$ `Str`, $4$ `Bytes`, $5$ `CidLink`, $6$ `Blob`, $7$ `Token`, $8$ `Null`, $9$ `Opaque`, $10$ `Unknown`, $11$ `List`, $12$ `LabeledNull`, $13$ `Decimal`, $14$ `BigInt`, $15$ `Temporal`) followed by the payload written in its arm; a map is `len` of its entry count and then, in the map's ascending key order, `str(key)` and the value's encoding.
- The components of a value are the value itself and, recursively, the items of a `List` and the field values of an `Opaque` or `Unknown` map. A temporal component is a component of variant `Temporal`, and a big-integer component one of variant `BigInt`.
- A `BigIntValue` is canonical when its significand is nonzero, its last digit (`digit(0)`) is nonzero, and `ExactInteger::from_parts` of its fields returns `Big`; these are exactly the checks of `read_bigint`.
- For a temporal $t$: `form()`, `well_formed()`, `is_complete()` and `Temporal::infinite` as defined in the reference temporal module; `complete_layout(t)` holds when $t$ is finite, complete, has a year written without a negative zero and with the canonical width $\max(4, \text{digits of } |y|)$, has offset `Local`, `Zulu(Upper)`, `Zulu(Lower)`, `Fixed(_, Extended)` or `NegZero(Extended)`, and is `Local` when it is a date without a time.

### Proof

1. Primitive codes are prefix-determining. A code of fixed length $k$ that is injective (`tag` on bytes, `u8::from` on booleans, `u32`, `u64`, `i64`) is prefix-determining: the first $k$ bytes of $E(x) \cdot s = E(x') \cdot s'$ give $E(x) = E(x')$, hence $x = x'$, and the remaining bytes give $s = s'$. `raw` is prefix-determining on byte strings: the first 8 bytes give $|b| = |b'| = n$, the next $n$ bytes give $b = b'$, and the rest gives $s = s'$. `str` is then prefix-determining because a `String` is determined by its bytes, and `write_digits` because, by N1 and N2, two `Nat`s with the same numeral denote the same number and are equal.
2. Sequencing. If $E_1$ is prefix-determining on $S_1$ and, for each $x \in S_1$, $E_2^{x}$ is prefix-determining on $S_2(x)$, then $(x, y) \mapsto E_1(x) \cdot E_2^{x}(y)$ is prefix-determining: from $E_1(x) \cdot (E_2^{x}(y) \cdot s) = E_1(x') \cdot (E_2^{x'}(y') \cdot s')$ we get $x = x'$ and $E_2^{x}(y) \cdot s = E_2^{x}(y') \cdot s'$, hence $y = y'$ and $s = s'$. By induction on the number of fields, a writer that emits a finite sequence of prefix-determining fields, where which fields follow may depend on fields already written, is prefix-determining on any set on which the written fields determine the value. A leading tag byte whose value selects the remaining fields is the special case of a first field.
3. Property 1. Every arm of `write_value` returns `Some` except through `?` on `write_map`, on a list item, or on `write_temporal`. `write_temporal(t)` returns `None` when $t$ is not well formed. When $t$ is well formed it returns `Some`: the complete-layout branch fails only at the `FixedSeconds` arm, which `complete_layout` excludes; the infinity branch fails only for the form `Time`, which `well_formed` excludes for an infinity; and `t.form()` is not `None` for a well-formed finite $t$, since `well_formed` returns `false` in that case. Induction over components gives property 1, and every component of a value of $\mathcal{D}$ lies in $\mathcal{D}$.
4. Decimal payloads. `write_decimal` is prefix-determining on all of `Decimal`. Its first byte is `u8::from(negative)` $`\in \{0, 1\}`$ for a finite value, $2$ for an infinity and $3$ for a NaN, so equal first bytes give the same variant and, for a finite value, the same sign flag. A finite value then writes `write_digits(digits)`, the exponent's sign byte and `write_digits` of its magnitude; by N3 an `Int` is the pair of those two fields, and a `DecimalValue` is the triple of flag, digits and exponent. An infinity writes its sign byte; a NaN writes its sign and signalling bytes and `write_digits(payload)`. Steps 1 and 2 conclude.
5. Big-integer payloads. `write_bigint` writes the sign byte, `write_digits(significand)` and `write_digits(zeros)`, and a `BigIntValue` is the triple of those fields, so it is prefix-determining on every `BigIntValue`, canonical or not, by steps 1 and 2.
6. Temporals in the complete layout. Let $t$ be well formed with `complete_layout(t)`. Its first byte is $0$, $1$ or $2$ as $t$ has a date only, a time only, or both (`is_complete` excludes neither), and its `infinity` is `None`. If a date is present, it writes the year value as `i64` and month and day bytes; `complete_layout` makes year, month and day present, the year's `negative_zero` false and its width the canonical width of its value, so the three written numbers determine the date. A separator byte (`T`, `t` or space, three distinct bytes) is written exactly when the separator is present, which by `well_formed` is exactly when both parts are, a fact fixed by the first byte. If a time is present, it writes hour, minute and second bytes, which `is_complete` makes present, and `str(fraction)`. With a time present, the offset is written as $0$ for `Local`, $1$ then `Z` or `z` for `Zulu(Upper)` or `Zulu(Lower)`, $2$ then `i64::from(m)` for `Fixed(m, _)`, and $3$ for `NegZero(_)`; `complete_layout` admits no other offset and fixes the form of `Fixed` and `NegZero` as `Extended`, and `i64::from` is injective on `i16`. Without a time (first byte $0$), `complete_layout` makes the offset `Local`. Thus the written fields determine $t$, and by steps 1 and 2 the writer is prefix-determining on this layout.
7. Temporals in the extended layout. Let $t$ be well formed with `complete_layout(t)` false. If $t$ is infinite, it writes $6$ for the form `Date` or $7$ for `DateTime` (`well_formed` excludes `Time`), a sign byte ($0$ negative, $1$ positive), and `write_offset_form`: a variant byte $0$ to $4$, then the Zulu case byte $0$, $1$ or $2$, or `i64::from(minutes)` and the injective `offset_form_tag` of the five forms, or that tag alone for `NegZero`, or `i64::from(seconds)` from `i32`. `well_formed` makes date, time and separator `None`, so form, sign and offset determine $t$. If $t$ is finite, its first byte $3$, $4$ or $5$ is `t.form()`, which for a finite value fixes which of date and time are present; then `write_date_form` writes a presence byte for the year and, if present, its value as `i64`, its `negative_zero` byte and its width as `u64` (injective on `usize` under Assumption W), followed by presence bytes and values for month and day; the separator byte follows exactly when the form is `DateTime` (`well_formed`); `write_time_form` writes presence bytes and values for hour, minute and second and `str(fraction)`; and `write_offset_form` the offset. Every field of $t$ is written or fixed by an earlier field, so by steps 1 and 2 the writer is prefix-determining on this layout.
8. The first bytes of the two layouts lie in $`\{0, 1, 2\}`$ and $`\{3, \ldots, 7\}`$ respectively, so by step 2 (a leading byte selecting the layout), `write_temporal` is prefix-determining on all well-formed temporals.
9. We prove by structural induction on $v \in \mathcal{D}$ that for every $w \in \mathcal{D}$ and byte strings $s, s'$, $E(v) \cdot s = E(w) \cdot s'$ implies $v = w$ and $s = s'$. The first byte is the variant tag, one per variant, so $w$ has the variant of $v$. The cases: `Bool` (one byte, `u8::from`), `Int` (`i64`), `Float` (`u64` of the bits), `LabeledNull` (`u64`), `Str`, `CidLink` and `Token` (`str`), `Bytes` (`raw`), `Blob` (`str`, `str`, `u64`), `Null` (no payload), `Decimal` (step 4), `BigInt` (step 5) and `Temporal` (step 8, both temporals well formed by property 1); each is prefix-determining by steps 1 and 2. `List`: equal counts give one length $n$, and applying the induction hypothesis to the $n$ items in order (each a component of $v$, hence in $\mathcal{D}$) gives equal items and equal suffixes. `Unknown`, and `Opaque` after its `str(type_)`: equal counts, then for each entry in order `str(key)` by step 1 and the value by the induction hypothesis, so the two maps have the same ascending sequence of entries; a `BTreeMap` is determined by that sequence, so the maps are equal.
10. Property 2 is step 9 with $s = s' = \epsilon$.
11. Readers invert the primitive writers. On input $E(x) \cdot s$, each reader returns $x$ and leaves the cursor at $s$: `tag` returns the byte; `u32`, `u64`, `i64` apply `from_le_bytes`, the inverse of `to_le_bytes`; `count` returns the `u64` as `usize`, which succeeds for a length that came from a `usize` (Assumption W); `raw` reads the count and takes that many bytes; `str` applies `String::from_utf8` to the bytes of a `String`, which succeeds with that string; `read_bool` maps $0$ and $1$ back. `read_digits` on `write_digits(n)` reads `n.to_string()`, which has no leading zero unless it is `"0"` (N2), so its check passes, and `Nat::parse` splits the numeral into nine-digit chunks from the right, exactly the limbs `Display` wrote (the top one unpadded), and normalizes, so it returns $n$ (N1).
12. Readers invert the compound payloads. `read_decimal` reads the first byte and, for $0$ or $1$, the digits, the exponent's sign and magnitude; the check `en && mag.is_zero()` fails because by N3 a set sign flag has a nonzero magnitude, and `Int::new(en, mag)` returns the exponent unchanged; bytes $2$ and $3$ read back an infinity and a NaN field by field. For a canonical big integer, `read_bigint` reads its three fields and its checks pass by the definition of canonical. For a temporal in the complete layout, `read_temporal` reads the date as `Year { value, negative_zero: false, width }` with the canonical width and present month and day, which equals $t$'s date by step 6; `read_time` returns present hour, minute and second and the fraction, whose digit check passes because `well_formed` makes a nonempty fraction all digits; `read_offset` returns `Local`, `Zulu(Upper)`, `Zulu(Lower)`, `Fixed(m, Extended)` (in both branches of `m == 0`, with `i16::try_from` succeeding on a value that came from `i16`) or `NegZero(Extended)`, which is $t$'s offset by step 6; tag $0$ sets offset `Local` and tags $0$ and $1$ separator `None`, as step 6 requires. For the extended layout, tags $3$ to $5$ read each field with the inverse of its writer (presence bytes, `i64`, `u64` and the narrowing conversions, which succeed on values that came from `i16`, `i32` and `usize`), and tags $6$ and $7$ read the sign and offset and build `Temporal::infinite`, which for a form other than `Time` returns no date, time or separator, as $t$ has by step 7. In every case the rebuilt value equals $t$, so the final `well_formed` check passes.
13. Property 3 by structural induction: `read_value` on $E(v) \cdot s$ returns $v$ and leaves the cursor at $s$. The tag selects the arm of $v$'s variant; scalar payloads by step 11; `Decimal`, `BigInt` (canonical by hypothesis) and `Temporal` by step 12; `List` by the count and the induction hypothesis on items. For a map, `write_map` wrote the keys in strictly ascending order (a `BTreeMap` iterates its distinct keys in ascending `String` order), so the check `last >= k` in `read_map`, which uses the same order, never fires, and inserting the entries rebuilds the map. With $s = \epsilon$ the reader ends at the last byte, so `done()` holds and `decode_value` returns `Some(v)`.
14. Property 4. For $v, w \in \mathcal{D}$, `representation(&v, &w)` is `Some(E(v) == E(w))` by its definition, and $E(v) = E(w)$ exactly when $v = w$: one direction is property 2, the other holds because `value_bytes` is a function.

### Tests

- Differential test: `canonical_bytes_agree_with_the_reference` in `panproto-inst::reference_coercion`
- Differential test: `randomized_coercion_differential` in `panproto-inst::reference_coercion`

<a id="P-values-21"></a>

## Extended temporal forms have distinct canonical bytes

Used at [Extended temporal forms have distinct canonical bytes](https://panproto.dev/book/correctness/values.html#L-values-21).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`. Then:

1. `canonical_bytes(v)` is `Some` exactly when $v \in \mathcal T$;
2. for all $a, b \in \mathcal T$, `canonical_bytes(a) == canonical_bytes(b)` implies `a == b`.

Thus canonical bytes are injective on the whole carrier: on reduced, truncated, infinite and unwritten-offset values, on the complete values encoded under the historical layout, and across the two layouts. The witness is `read_temporal`, which returns `v` from the bytes `write_temporal` writes for `v`.

### Outside the domain

- A value with `well_formed()` false gets `canonical_bytes(v) = None` by clause 1; this is the reference refusal. Production `Temporal::canonical_bytes` returns bytes for every value of its type, and production deserialization refuses an ill-formed value with the error "a noncanonical temporal representation", so no ill-formed value reaches it through the parsers or deserialization.
- No well-formed value is refused.

### Definitions used

- `canonical_bytes(v)`: `value_bytes(&Value::Temporal(v))`, which is the tag byte $15$ followed by the bytes $W(v)$ that `write_temporal` writes, or `None` when `write_temporal` returns `None`.
- `write_temporal`, `complete_layout`, `write_separator`, `write_option_u8`, `write_date_form`, `write_time_form`, `offset_form_tag`, `write_offset_form`, and their readers `read_temporal`, `read_date`, `read_time`, `read_offset`, `read_option_u8`, `read_date_form`, `read_time_form`, `read_offset_form_tag`, `read_offset_form`, `read_separator`, `read_bool`, as defined in the reference module `canonical`.
- The primitives of `Writer` and `Reader`: a tag is one byte; `i64` and `u64` are eight little-endian bytes; a string is its byte length as a `u64` followed by its bytes. `Reader` reads the same layouts from the front of its input.

### Proof

1. Clause 1. `write_temporal` first returns `None` when `!well_formed()`. For a well-formed value the remaining `None` exits are unreachable: in the complete layout branch, `complete_layout` excludes `FixedSeconds`, so the arm `Offset::FixedSeconds(_) => return None` is not taken; in the infinity branch, `well_formed` excludes a time infinity, so `TemporalForm::Time => return None` is not taken; and `t.form()?` is `Some` for a finite well-formed value, because `well_formed` returns false when `form()` is `None`. `write_value` adds the tag $15$ and returns `Some`.
2. Primitive inverses. A tag byte is read back unchanged; `i64::from_le_bytes` inverts `to_le_bytes`, and likewise for `u64`. A string written by `Writer::str` is read by `Reader::str`: the length is written by `u64::try_from(len)`, which succeeds because a `usize` has at most $64$ bits, and `Reader::count` converts it back to the same `usize`; the bytes are those of a `String`, so the UTF-8 check succeeds. `read_bool` inverts `u8::from(bool)`, and `read_option_u8` inverts `write_option_u8` (`0` for `None`, `1` then the byte for `Some`).
3. Offsets in the new layout. `read_offset_form` inverts `write_offset_form` on every variant: `0` is `Local`; `1` then `0`, `1`, `2` are `Zulu(Upper)`, `Zulu(Lower)`, `Zulu(Unwritten)`; `2` then the minutes as `i64` and the form tag is `Fixed(m, f)`, with `i16::try_from(i64::from(m)) = m` and `read_offset_form_tag` inverting `offset_form_tag` on all five forms; `3` then the form tag is `NegZero(f)`; `4` then the seconds as `i64` is `FixedSeconds(x)`, with `i32::try_from(i64::from(x)) = x`.
4. Complete layout ($v$ with `complete_layout(v)`, tags $0$, $1$, $2$). `is_complete` and the absence of an infinity hold, so the date (if any) is full and the time (if any) is full. Tag $0$ (date only): the writer emits the year as `i64`, then month and day; `complete_layout` requires the offset of a date only to be `Local` and the year to have `negative_zero` false and the canonical width; `read_date` returns exactly these fields with `negative_zero` false and the canonical width, and `read_temporal` sets the offset `Local`. Tag $1$ (time only): hour, minute, second and the fraction string, then the offset; `read_time` reads them, and its digit check passes because `well_formed` requires the fraction to be digits. Tag $2$: date, separator byte (read by the inline match on `T`, `t`, space), time, offset. The historical offset bytes are inverted by `read_offset` on every offset `complete_layout` admits: `Local` is `0`; `Zulu(Upper)` and `Zulu(Lower)` are `1` with `Z` or `z` (`Zulu(Unwritten)` is excluded); `Fixed(m, Extended)` is `2` with $m$, read back as `Fixed(m, Extended)` (both arms of the `m == 0` test give that value); `NegZero(Extended)` is `3`. `complete_layout` admits only the form `Extended` for `Fixed` and `NegZero`. The rebuilt value equals $v$ and is well formed, so `read_temporal` returns `Some(v)`.
5. Infinity layout (tags $6$, $7$). The writer emits $6$ for a date infinity and $7$ for a date-time infinity, the sign byte, and the offset in the new layout. The reader maps the tag back to the form and the byte to the sign, reads the offset by step 3, and builds `Temporal::infinite(sign, form, offset)`, which has no date, time or separator. A well-formed infinity has none either, so the rebuilt value is $v$.
6. New finite layout (tags $3$, $4$, $5$). The tag is that of `v.form()`. By the definition of `form`, a date is present exactly for `Date` and `DateTime`, a time exactly for `Time` and `DateTime`, and `well_formed` makes the separator present exactly for `DateTime`; the reader reads a date form, a separator and a time form under exactly these conditions. `read_date_form` inverts `write_date_form`: the year presence tag, then the value, the `negative_zero` byte and the width as `u64`, which is exact because a well-formed width is at most $19$, the number of digits of $2^{63}$; then month and day by step 2. `read_time_form` inverts `write_time_form` by step 2. `read_separator` inverts `write_separator`. The offset is inverted by step 3. The value is well formed, so `read_temporal` returns `Some(v)`.
7. Every $v \in \mathcal T$ takes exactly one of the branches of steps 4 to 6, so `read_temporal` applied to a reader over $W(v)$ returns `Some(v)`. Clause 2: if `canonical_bytes(a) == canonical_bytes(b)` with $a, b \in \mathcal T$, both are `Some` by clause 1, and removing the common first byte $15$ gives $W(a) = W(b)$. Since `read_temporal` is a function of its input bytes, `Some(a)` is its result on $W(a)$ and `Some(b)` is its result on the same bytes, so $a = b$.

### Tests

- Differential test: `sql_temporal_forms` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-38"></a>

## Special decimals have injective canonical bytes

Used at [Special decimals have injective canonical bytes](https://panproto.dev/book/correctness/values.html#L-values-38).

### Statement

Under Assumption W of [L-values-10](decimals.md#P-values-10), for every decimal $d$ of type `Decimal`, finite or special:

1. `decimal_bytes(&d)` is `Some` of the byte $13$ followed by the `write_decimal` layout of $d$; it is never `None`;
2. for all $a, b$, `decimal_bytes(&a) == decimal_bytes(&b)` implies $a = b$ under the derived `==`, so the canonical bytes separate any two representations that differ in variant or in any field: the sign of a zero or of any finite value, the digits, the exponent (hence the scale, as for `1.50` and `1.5`), the sign of an infinity, and the sign, signalling flag or payload of a NaN (`NaN`, `-NaN`, `sNaN` and `NaN1` have four different byte strings, while `NaN` and `NaN0` are one value and have one byte string);
3. `decode_value(&decimal_bytes(&d).unwrap())` is `Some(Value::Decimal(d))`.

The production canonical bytes of a decimal are required to equal this definition exactly.

### Outside the domain

A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. Subject to that assumption, every value of the reference type `Decimal` has canonical bytes, by property 1, and the reference type cannot hold a noncanonical digit string, exponent or payload (facts N1 and N3 of [L-values-10](decimals.md#P-values-10)). In production, a `DecimalValue` that violates its field invariants is outside the domain; deserialization refuses it with `ExactParseError` of reason `FidelityReason::NotANumber`.

### Definitions used

- `decimal_bytes(d)` is `value_bytes(&Value::Decimal(d.clone()))`.
- The writer primitives `tag`, `str` and `write_digits`, as in [L-values-13](#P-values-13), and facts N1 to N3 on `Nat` and `Int`, as in [L-values-10](decimals.md#P-values-10).
- `write_decimal(d)`: for `Finite(v)`, the byte `u8::from(v.negative)`, `write_digits(v.digits)`, the byte `u8::from(v.exponent.is_negative())` and `write_digits` of the exponent's magnitude; for `Infinite { negative }`, the bytes $2$ and `u8::from(negative)`; for `NaN { negative, signalling, payload }`, the bytes $3$, `u8::from(negative)`, `u8::from(signalling)` and `write_digits(payload)`.
- `read_decimal` is the reader of that layout, as defined in the reference canonical module.

### Proof

1. Property 1. `write_value` on `Value::Decimal(d)` writes the tag $13$ and calls `write_decimal`, which has no failing branch, and the arm returns `Some(())`; so `value_bytes` returns `Some` of those bytes.
2. Property 2, the first byte. After the common byte $13$, the first byte of `write_decimal` is $0$ or $1$ for a finite value (its sign flag), $2$ for an infinity and $3$ for a NaN. Equal bytes thus give the same variant and, for finite values, the same sign flag.
3. Finite values. Write $c(n)$ for the bytes of `write_digits(n)`: the 8-byte little-endian length of the numeral `n.to_string()` followed by the numeral. If $c(n) \cdot s = c(n') \cdot s'$, the first 8 bytes give equal lengths (`to_le_bytes` is injective, and the length's conversion from `usize` to `u64` is injective under Assumption W of [L-values-10](decimals.md#P-values-10)), the next bytes give one numeral, so $n = n'$ by N1 and N2, and the remaining bytes give $s = s'$. After the sign byte, a finite value writes $c(\text{digits})$, the exponent's sign byte and $c$ of the exponent's magnitude; applying the previous sentence twice, equal bytes give equal digits, equal exponent sign flags and equal magnitudes, hence equal exponents, because an `Int` is the pair of its sign flag and magnitude (N3). A `DecimalValue` is the triple of flag, digits and exponent, so equal bytes give equal values.
4. Infinities and NaNs. An infinity's bytes are $2$ and its sign byte, so equal bytes give equal signs. A NaN's bytes are $3$, its sign byte, its signalling byte and $c(\text{payload})$, which determines the payload by step 3. Steps 2 to 4 cover every pair of variants and prove property 2. The listed examples differ in the field named, and `NaN` and `NaN0` are both `NaN { payload: 0 }` by `parse_decimal`, which reads an empty payload and the payload `0` as zero.
5. Property 2 is also the instance of [L-values-13](#P-values-13), property 2, at the values `Value::Decimal(a)` and `Value::Decimal(b)`, which lie in that law's domain because they have no temporal component; the variant `Value::Decimal` is injective, so $a = b$.
6. Property 3. `Value::Decimal(d)` has no temporal and no big-integer component, so it satisfies the hypothesis of [L-values-13](#P-values-13), property 3, which gives `decode_value(&decimal_bytes(&d).unwrap()) == Some(Value::Decimal(d))`.

### Tests

- Differential test: `decimal_value_canonical_bytes_agree_with_the_full_reference_encoding` in `panproto-inst::reference_coercion`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
