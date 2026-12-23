# Dates and times

The texts `2024-01-02T08:34:05+05:30` and `2024-01-02T03:04:05Z` describe one instant in two ways. A migration should keep each text as it was written, and a sort by time should treat the two as equal. This page states how panproto does both, and how a timestamp stored as a count of seconds becomes a date and time and back.

The answer has two parts. A temporal value keeps every detail of its text, so equality of values is equality of the written forms. A separate comparison, `cmp_chronological`, orders values by the instants they denote, and it refuses a pair for which that question has no answer.

## Two texts for one instant

The type [`Temporal`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/enum.Temporal.html) holds a date, a time, or a date with a time. It can also hold part of a date or time, such as a year and a month, and the infinities that SQL databases use.

```rust
use panproto_core::expr::exact::{Temporal, TimeUnit};
use std::cmp::Ordering;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let delhi = Temporal::parse("2024-01-02T08:34:05+05:30")?;
let utc = Temporal::parse("2024-01-02T03:04:05Z")?;

assert_eq!(delhi.cmp_chronological(&utc), Some(Ordering::Equal));
assert_ne!(delhi, utc);
assert_eq!(delhi.to_string(), "2024-01-02T08:34:05+05:30");

let local = Temporal::parse("2024-01-02T03:04:05")?;
assert_eq!(local.cmp_chronological(&utc), None);

let before = Temporal::from_epoch_count(-1, TimeUnit::Millis, true)?;
assert_eq!(before.to_string(), "1969-12-31T23:59:59.999Z");
# let cmp = |a: &str, b: &str| -> Result<_, Box<dyn std::error::Error>> {
#     Ok(Temporal::parse_time(a)?.cmp_chronological(&Temporal::parse_time(b)?))
# };
# assert_eq!(cmp("23:00-05:00", "01:00Z")?, Some(Ordering::Greater));
# assert_eq!(cmp("--50+00:00:30", "--50Z")?, Some(Ordering::Equal));
# assert_eq!(cmp("23:59:59.9Z", "23:59:60.1Z")?, Some(Ordering::Less));
# let (a, b) = (Temporal::parse_date("--04-12+02:00")?, Temporal::parse_date("--04-12Z")?);
# assert_eq!(a.cmp_chronological(&b), None);
# assert_eq!(Temporal::parse("2024-01-02T03:04:05.5Z")?.cmp_chronological(&Temporal::parse("2024-01-02 03:04:05.50z")?), Some(Ordering::Equal));
# Ok(())
# }
```

A value is *zoned* if it has an offset from UTC, such as `Z` or `+05:30`, and *local* otherwise. The third comparison returns `None` because a local time denotes no particular instant.

## The written form

The *descriptor* of a value records how it was written: which fields are present, which separator stands between the date and the time, and which form the offset has. The function `parse_as` reads a text under one given descriptor. The function `lexical_form` returns the descriptor of a value.

The laws concern *well-formed* values. These are the values that parsing can return, and the method `well_formed` tests the property.

<a id="L-values-15"></a>
<a id="L-values-16"></a>
**The text survives parsing and display.**

1. If `parse_as` reads the text $t$ under the descriptor $F$ and returns $v$, then $v$ displays as $t$ and has the descriptor $F$.
2. If $v$ is well formed, then its text, read under its own descriptor, gives $v$.

A value stores each field with the details that a number would lose, for instance the separator, the case of `Z`, the width of the offset and every digit of the fraction. Display writes these details in the order in which parsing reads them. Proofs: [parsing](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-15), [display](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-16).

The descriptor matters because some texts have more than one reading. `Temporal::parse` chooses a date when a date is possible. `Temporal::parse_union` refuses such a text with the error `AmbiguousTemporal`.

One detail has no text of its own. A YAML timestamp without an offset means UTC, though no `Z` is written. Its offset is represented by `ZuluCase::Unwritten`.

<a id="L-values-39"></a>
**An unwritten UTC offset stays distinct.** Let $v$ be a well-formed value whose offset is the unwritten UTC offset.

1. $v$ compares with every well-formed value as the same value with `Z` does, and it is chronologically equal to that value. It is zoned, so it is not comparable with its local counterpart.
2. $v$ differs from the value with `Z` and from the local value under equality, in its descriptor and in its canonical bytes.
3. If $v$ is finite, it displays without an offset, as the local value does. An infinity displays as `infinity` or `-infinity` under every offset.
4. Reading the text of $v$ under the descriptor of $v$ gives $v$. `parse` and `parse_union` never return the unwritten offset, and `parse_as` returns it only for a descriptor that contains it.

The offset is a separate case of the data type, so equality and encoding see it, while the comparison reads only its zero displacement from UTC. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-39).

Thus the text of such a value does not identify it. Code that stores one must store its descriptor or its canonical bytes too.

## Which values can be compared

Two well-formed values are *comparable* when all of the following hold.

- Both are zoned or both are local.
- If one of them is an infinity, both have the same form, which is date or date-time.
- If both are finite, the same fields are present in both.
- If both are finite and truncated, their offsets are equal in whole minutes.

A finite value is *truncated* when its first field is missing: it has a date without a year, or a time without a date and without an hour. An example is `--04-12`, the twelfth of April in no particular year. A truncated value denotes no single instant.

For pairs that are not comparable, `cmp_chronological` returns `None`. For the others it compares sort keys. A *sort key* is a tuple computed from one value, and tuples are compared from left to right. The key of a finite value that is not truncated has two parts, an integer and the fraction of the second. To define the integer, let $d$ be the day number of the date, let $h$, $m$ and $s$ be the hour, minute and second, and let $\sigma$ be the offset in seconds, which is $0$ for a local value. The integer is

$$2\,\bigl(86400\,d + 3600\,h + 60\,m + \min(s, 59) - \sigma\bigr) + [s = 60],$$

where $[s = 60]$ is $1$ for a leap second and $0$ otherwise.

A missing month or day counts as $1$, and a missing minute or second as $0$. A time without a date is placed on a fixed day, so $d = 0$. The factor $2$ leaves room for a leap second between second $59$ and the next minute.

The key of a truncated value is the tuple of its written fields, from the largest unit to the smallest, followed by the fraction. The infinities come before and after every finite value.

## The order

<a id="L-values-12"></a>
<a id="L-values-20"></a>
**Chronological comparison.** Let $a$ and $b$ be well-formed values.

1. `cmp_chronological` returns `None` exactly when $a$ and $b$ are not comparable.
2. If they are comparable, the result is the comparison of their keys. For finite values that are not truncated, this is the order of the instants they denote, with leap seconds placed as in item 4. For truncated values it is the order of the written fields.
3. If both are complete, that is, every field of the date, the time or both is present, then they are comparable exactly when they have the same form and are both zoned or both local.
4. Suppose that $a$ is not truncated and has second $60$. Then $a$ comes after the value that differs from it only in having second $59$, and before every comparable value in the first second of the next minute, whatever the fractions are.

The first part of the key is twice the number of whole seconds since a fixed moment, plus one for a leap second. It is thus equal for two values exactly when they lie in the same second, and then the fractions decide. Appending zeros to a fraction does not change it, so `.5` and `.50` are equal. Item 4 follows because the key of a leap second is odd and lies between two consecutive even numbers. Proofs: [order](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-12), [complete values](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-20).

The offset of a time without a date can move it before or after its day, and the result is not wrapped around midnight. For instance, `23:00-05:00` has the key of 28 hours, so it comes after `01:00Z`.

<a id="L-values-17"></a>
<a id="L-values-18"></a>
**The comparison is an order wherever it is defined.** For well-formed values:

1. exchanging the arguments of `cmp_chronological` reverses the result, and `None` remains `None`;
2. on every comparability class, the relation "less or equal" is reflexive and transitive, and it holds in at least one direction for every pair;
3. every comparable pair lies in some comparability class.

A *comparability class* consists of all finite values with the same present fields, the same choice between zoned and local and, if they are truncated, the same offset minutes, together with the infinities that are comparable with them. Within a class all pairs are comparable, and comparison of keys is reflexive and transitive. Proofs: [reversal](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-17), [classes](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-18).

The classes are needed because comparability is not transitive. The truncated dates `--04-12+02:00` and `--04-12Z` are not comparable with each other, and yet both are comparable with a zoned date infinity. A program that sorts should thus sort one class at a time.

<a id="L-values-19"></a>
**The comparison ignores the written form.** Let $a$ and $b$ be well-formed values that differ at most in the separator, the case of `Z`, the written form of an offset with the same number of seconds, the sign written on the year zero, and zeros at the end of the fraction. Then $a$ and $b$ are chronologically equal, and they compare in the same way with every well-formed value.

None of these details enters the key or the test for comparability. The converse does not hold, since the two texts at the start of this page have different fields and are chronologically equal. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-19).

## Counts since 1970

Many columns store a timestamp as an integer count of seconds, milliseconds, microseconds or nanoseconds since 1970-01-01T00:00:00. An *instant* column counts from that moment in UTC, and a *wall-clock* column counts local time. The function [`from_epoch_count`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/enum.Temporal.html#method.from_epoch_count) turns a count into a value with 0, 3, 6 or 9 fraction digits, depending on the unit. Its offset is `Z` for an instant column, and it is local for a wall-clock column. The function `to_epoch_count` goes back.

<a id="L-values-28"></a>
<a id="L-values-29"></a>
**Counts and date-times correspond one to one.** Fix a unit and one of the two kinds of column.

1. `from_epoch_count` succeeds on a 128-bit count exactly when the year of the result fits a 64-bit integer. Otherwise it refuses the count with the reason `Overflow`.
2. If it succeeds, the result is well formed, and `to_epoch_count` returns the original count.
3. If `to_epoch_count` returns a count for a well-formed value, then `from_epoch_count` returns that value for the count.

The count is divided by the number of units in a second and by the number of seconds in a day, each time rounding down, so a negative count gives a day before 1970 and a nonnegative time of day. Every day number belongs to exactly one date. Each step can thus be undone. Proofs: [from a count](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-28), [from a value](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/temporals.md#P-values-29).

The function `to_epoch_count` returns `None` for a value that `from_epoch_count` could not have produced. Such a value has a missing field, a separator other than `T`, a different offset, second $60$, the year `-0000`, or a different number of fraction digits.

## How this is checked

The laws are proved for the [reference model](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), and tests compare the production functions with it.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Parsing and display | reference model | 658 written forms: complete, partial and truncated dates and times under 11 offsets, and the infinities | Texts drawn from the values of the third row | every change |
| Unwritten UTC offset | reference model | 62 dates, times and date-times with the unwritten offset against 11 other offsets | Values of the third row | every change |
| Order, reversal and written form | reference model | Every ordered pair of 24,890 values, built from boundary years, months, days, times and fractions under 11 offsets and from the 658 written forms | Triples of these values | every change |
| Epoch counts | reference model | Counts from $-10^4$ to $10^4$ and within $10^4$ of each bound, for four units and both kinds of column | Counts of 64 bits, and values that have a count | every change |

## Limits

Two truncated values can be chronologically equal and stand for different moments. Only the whole minutes of their offsets have to agree, so `--50+00:00:30` and `--50Z`, two times that consist of a second alone, compare as equal.

A program can assign the public fields of a temporal value directly and build one that is not well formed. The laws do not cover such a value. `lexical_form` returns `None` for it, `canonical_bytes` returns bytes that no law describes, and deserialization refuses it.

Leap seconds are accepted in any minute, since the library has no table of the leap seconds that were announced. An epoch count never denotes one.

The offset is a number. Time zone names such as `Europe/Paris` and the rules for daylight saving time are not part of the type.
