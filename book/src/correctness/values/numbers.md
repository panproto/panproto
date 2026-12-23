# Floats and decimals

A number in a document is a piece of text, and a program holds it as a float or as a decimal. This page states three things about that step: (i) which float a numeral gives, and which numeral a float gives back; (ii) what bits a NaN has after a computation; and (iii) how two decimals compare when they are written differently.

The answers are as follows. A numeral gives the nearest float, and the shortest numeral of a float always gives that float back. Every NaN that a computation produces has the same bits, while a NaN that is only stored or moved keeps its own. Decimals have two orders: one compares numbers, and the other also tells `1.50` from `1.5`.

## A reading and a price

Consider a record with a sensor reading and a price.

```json
{ "reading": 52401.3125, "price": 1.50 }
```

Suppose that the reading is stored in a 32-bit float and the price in a decimal. The number $52401.3125$ is a 32-bit float, so the storage is exact. The shortest numeral that identifies this float is `52401.312`, which has fewer digits and is a different number. Reading `52401.312` as a 32-bit float still gives $52401.3125$, because no other 32-bit float is nearer.

The price keeps both of its fraction digits. It is equal to `1.5` when the two are compared as numbers, and different from it when they are compared as written values.

In the library, exact decimals are values of [`DecimalValue`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/struct.DecimalValue.html).

```rust
use panproto_core::expr::exact::DecimalValue;
use std::cmp::Ordering;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let reading: f32 = 52401.3125;
let printed = DecimalValue::from_f32_shortest(reading).ok_or("not finite")?;
assert_eq!(printed.to_string(), "52401.312");
assert_eq!(printed.to_f32().to_bits(), reading.to_bits());

let price = DecimalValue::parse("1.50")?;
let short = DecimalValue::parse("1.5")?;
assert_eq!(price.cmp_numeric(&short), Ordering::Equal);
assert_eq!(price.compare_total(&short), Ordering::Less);
# use panproto_core::expr::exact::{binary16_nearest, binary32_bits};
# let d = |t: &str| DecimalValue::parse(t);
# assert_eq!(DecimalValue::from_f64_shortest(f64::from_bits(0x4310_0000_0000_0001)), Some(d("1125899906842624.2")?));
# assert_eq!(DecimalValue::from_f16_shortest(65504.0), Some(d("655e2")?));
# assert_eq!(DecimalValue::from_f16_shortest(0.0999755859375), Some(d("0.1")?));
# assert_eq!(binary16_nearest(&d("2049")?), 2048.0);
# assert_eq!(binary16_nearest(&d("65519")?), 65504.0);
# assert_eq!(binary16_nearest(&d("65520")?), f64::INFINITY);
# assert_eq!(binary32_bits(f64::from_bits(0x7ff8_0000_2000_0000)), Some(0x7fc0_0001));
# assert_eq!(binary32_bits(f64::from_bits(0x7ff8_0000_2000_0001)), None);
# assert_eq!(d("-1")?.compare_total(&d("-1.00")?), Ordering::Less);
# assert_eq!(d("-0")?.compare_total(&d("0")?), Ordering::Less);
# assert_eq!(d("1e-1")?.cmp_numeric(&d("0.30")?), Ordering::Less);
# Ok(())
# }
```

## Rounding and shortest printing

A *format* is one of the three IEEE 754 binary formats used here: binary16, binary32 and binary64. A format has a precision $p$, the number of significant bits, and a greatest exponent $e_{\max}$.

| Format | $p$ | $e_{\max}$ | Greatest finite value | Overflow from |
|---|---|---|---|---|
| binary16 | 11 | 15 | 65504 | 65520 |
| binary32 | 24 | 127 | $2^{128} - 2^{104}$ | $2^{128} - 2^{103}$ |
| binary64 | 53 | 1023 | $2^{1024} - 2^{971}$ | $2^{1024} - 2^{970}$ |

The *pattern* of a float is its bits read as an integer. A pattern is *even* when its last bit is $0$. The two zeros $0$ and $-0$ have different patterns, so a law about patterns also says what happens to the sign of zero.

The last column of the table is the *overflow bound* $M = 2^{e_{\max}+1} - 2^{e_{\max}-p}$. It lies halfway between the greatest finite value and the value that would follow it if the exponent had no limit.

A decimal $d$ is a *shortest numeral* of a nonzero float $x$ when three conditions hold.

1. The float nearest to $d$ is $x$.
2. No decimal with fewer significant digits satisfies condition 1.
3. Among the decimals that satisfy condition 1 with the same number of digits, $d$ is nearest to $x$. If two are equally near, $d$ is the one whose last digit is even.

The shortest numeral of a zero is the zero of the same sign. The following theorem collects four laws.

<a id="L-values-43"></a>
<a id="L-values-9"></a>
<a id="L-values-30"></a>
<a id="L-values-33"></a>
**Rounding and shortest numerals.** Let $F$ be one of the three formats. Let $q$ be a rational number whose numerator and denominator have bit lengths and digit counts below $2^{63}$, and let a sign be given for $q$ when it is zero.

1. Rounding $q$ to $F$ gives a zero with the given sign if $q = 0$.
2. It gives an overflow with the sign of $q$ if $|q| \ge M$.
3. In every other case it gives the value of $F$ nearest to $q$, with the sign of $q$. If two values are equally near, it gives the one with the even pattern. If $q$ is itself a value of $F$, the result is $q$.
4. Rounding $-q$ gives the result for $q$ with the opposite sign.
5. Every finite float of $F$ has one shortest numeral, and rounding that numeral to $F$ gives back the pattern of the float, including the sign of a zero.
6. For binary16 the overflow bound is $M = 65520$, so items 1 to 5 hold with that number. Every finite binary16 value rounds to itself.

Item 3 follows from the way the values of a format are spaced. Between two consecutive powers of two they form an evenly spaced grid. The implementation scales $q$ so that the grid becomes the integers, divides, and compares twice the remainder with the divisor. That comparison decides which neighbour is nearer or finds that $q$ is halfway between them. Consecutive values have patterns of opposite parity, so exactly one of the two neighbours is even.

For item 5, consider the numbers that round to $x$. They form an interval around $x$, bounded by the points halfway to the neighbours of $x$. The printer looks for a decimal in the interval with one digit, then with two, and so on, so the first one it finds has the fewest digits. The interval always contains a decimal with at most 17 digits. Proofs: [rounding](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-43), [shortest printing](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-9), [binary16](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-30), [reading back](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-33).

The following cases show each part of the rule.

| Float | Format | Shortest numeral | Reason |
|---|---|---|---|
| the float nearest $0.1$ | binary64 | `0.1` | One digit is enough. |
| $0.0999755859375$ | binary16 | `0.1` | This is the binary16 value nearest $0.1$. |
| $2^{50} + 0.25$ | binary64 | `1125899906842624.2` | `1125899906842624.3` is equally near, and 2 is even. |
| $65504$ | binary16 | `655e2` | $65500$ is nearer to $65504$ than to any other binary16 value. |

The third row also shows that a shortest numeral has no more digits than it needs and can thus differ from the exact value of the float. Rounding has a halfway case of its own: $2049$ lies between the binary16 values $2048$ and $2050$, and it gives $2048$.

The printers are `DecimalValue::from_f16_shortest`, `from_f32_shortest` and `from_f64_shortest`. The rounding functions are [`binary16_nearest`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/fn.binary16_nearest.html), `DecimalValue::to_f32` and `DecimalValue::to_f64`, which return the infinity of the right sign on overflow.

Item 5 concerns a column that reads a numeral as the nearest float. [Reading values under a kind](./coercion.md) says when a column does so and when it refuses a numeral that is not exact.

## The bits of a NaN

A NaN is a float whose exponent bits are all $1$ and whose fraction bits are not all $0$. It thus has many patterns. The first fraction bit is the *quiet flag*, and the remaining ones are the *payload*. IEEE 754 leaves the pattern of a computed NaN partly open, so two processors can give different bits for the same operation.

panproto fixes the pattern of a computed NaN. The *canonical NaN* of a format is positive and has the quiet flag set and an empty payload. It is `0x7e00` in binary16, `0x7fc00000` in binary32 and `0x7ff8000000000000` in binary64.

<a id="L-values-7"></a>
**A computed NaN is the canonical NaN.** Suppose that one of the operations `add`, `sub`, `mul`, `div`, negation, `abs`, `clamp`, `int_to_float` and `decimal_to_float` of the [expression language](../../reference/expression-language.md#builtins) returns a float. If the result is a NaN, then its pattern is `0x7ff8000000000000`, whatever the operands were. In addition:

- a NaN that is written in an expression, bound to a variable or returned without a computation keeps its bits;
- if `str_to_float` reads a text as a NaN, the result is `0xfff8000000000000` when the text begins with `-`, and `0x7ff8000000000000` otherwise.

Each of the nine operations passes its result through one function, which replaces a NaN by the canonical pattern and leaves every other float unchanged. Evaluating a literal or a variable does not call that function. The law assumes that Rust's `f64::is_nan` returns true for the NaN patterns and for no others. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-7).

Thus $\infty - \infty$ gives the canonical NaN on every platform, and so does the sum of $1$ and a NaN with a payload.

Moving a NaN between formats is different, because no computation takes place. A binary16 or binary32 value is held in binary64, where the fraction has $k = 53 - p$ more bits. *Widening* a NaN shifts its fraction to the left by $k$ bits, so $k$ is $42$ for binary16 and $29$ for binary32. *Narrowing* shifts it back.

<a id="L-values-8"></a>
**Changing the width of a NaN loses no bits.** Let $F$ be one of the three formats, with $k = 53 - p$.

1. If a NaN of $F$ is widened to binary64 and narrowed to $F$ again, the result has the original pattern, with the same sign, quiet flag and payload.
2. A binary64 NaN can be narrowed to $F$ exactly when its last $k$ fraction bits are $0$. If it is narrowed and widened again, the result has the original pattern.
3. An infinity of $F$ widens to the binary64 infinity of the same sign, which narrows back to it.

A shift to the left by $k$ bits can be undone, and its results are the fractions whose last $k$ bits are $0$. The sign bit is copied, and the quiet flag is the first fraction bit before and after the shift. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/floats.md#P-values-8).

For instance, the binary32 NaN `0x7fc00001` widens to `0x7ff8000020000000`. If the last bit of that pattern is set as well, the NaN has no binary32 form, and narrowing refuses it. The functions are [`binary16_widen`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/fn.binary16_widen.html), [`binary16_bits`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/fn.binary16_bits.html) and [`binary32_bits`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/fn.binary32_bits.html).

## The two orders on decimals

A `DecimalValue` has one of the following forms:

- a finite decimal, which has a sign, digits and an exponent, so that `1.50` has the digits $150$ and the exponent $-2$, and denotes $150 \cdot 10^{-2}$;
- an infinity, which has a sign;
- a NaN, which has a sign, a flag that says whether it is quiet or signalling, and a payload.

Several finite decimals can denote one number. The *numeric order*, [`cmp_numeric`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/struct.DecimalValue.html#method.cmp_numeric), compares the numbers. The *total order*, [`compare_total`](https://docs.rs/panproto-expr/latest/panproto_expr/exact/struct.DecimalValue.html#method.compare_total), compares the numbers first and then the way they are written. The next table shows both.

| Pair | Numeric order | Total order |
|---|---|---|
| `1.5` and `1.50` | equal | `1.50` is less |
| `-1` and `-1.00` | equal | `-1` is less |
| `0` and `-0` | equal | `-0` is less |
| `0.30` and `1e-1` | `1e-1` is less | `1e-1` is less |
| NaN with payload 1 and NaN with payload 2, both positive and quiet | equal | the payload 1 is less |

Both orders are defined by a *sort key*: a tuple computed from one decimal, such that comparing two decimals means comparing their tuples from left to right. Let the *rank* of a decimal be its position in the following list.

| Rank | Decimals |
|---|---|
| 0 | negative quiet NaN |
| 1 | negative signalling NaN |
| 2 | $-\infty$ |
| 3 | finite |
| 4 | $+\infty$ |
| 5 | positive signalling NaN |
| 6 | positive quiet NaN |

The numeric key of a decimal is its rank, followed by its number if it is finite. The total key has four parts. The first is the sign, with negative before positive. The second is the rank. The third is the number of a finite decimal or the payload of a NaN, and for a negative NaN the payload counts in reverse. The fourth is the exponent of a finite decimal, which also counts in reverse if the decimal is negative.

<a id="L-values-10"></a>
<a id="L-values-35"></a>
<a id="L-values-36"></a>
**The numeric order.** Assume that pointers have at most 64 bits and that the digits of every decimal stay below the size bound given under [Limits](#limits). Then `cmp_numeric` compares numeric keys. In particular:

1. two finite decimals compare as the rational numbers they denote, so zeros are equal whatever their signs and exponents;
2. the order is reflexive and transitive, any two decimals are comparable, and exchanging the arguments reverses the result;
3. infinities and NaNs have the places given by the table of ranks, and two NaNs are equal exactly when their signs and flags are equal.

The implementation does not build the powers of ten that the exponents describe, since `1e1000000000` would need a billion digits. It compares the signs, then the positions of the leading digits, and then the digits from left to right, with zeros added to the shorter text. For numbers with one leading position, that is the numeric order. The order laws in item 2 then hold because comparison of keys has them. Proofs: [finite decimals](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/decimals.md#P-values-10), [order laws](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/decimals.md#P-values-35), [special values](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/decimals.md#P-values-36).

<a id="L-values-11"></a>
<a id="L-values-37"></a>
**The total order.** Under the same assumptions, `compare_total` compares total keys. In particular:

1. it is reflexive, transitive and total, and exchanging the arguments reverses the result;
2. it finds two decimals equal exactly when they have the same representation, that is, the same sign, digits and exponent, or the same infinity, or the same sign, flag and payload;
3. it refines the numeric order: if $a$ is numerically less than $b$, then $a$ is less than $b$ in the total order.

Two different finite decimals with the same sign and the same number must have different exponents, so the fourth part of the key separates them. This gives item 2. For item 3, a decimal with a negative sign is never numerically greater than one with a positive sign, so putting the sign first does not contradict the numeric order. Within one sign, both keys continue with the rank and the number. Proofs: [total order](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/decimals.md#P-values-11), [refinement](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/decimals.md#P-values-37).

At a given number, the larger exponent comes later among positive decimals. Thus `1.50` is less than `1.5`, whose exponent $-1$ is larger than $-2$. Sorting by the numeric order alone would leave the order of these two open.

## How this is checked

The laws are proved for the [reference model](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), a second implementation written directly from the definitions. Tests compare the production functions with it.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Rounding | reference model | For binary16, every value, every halfway point and the decimal on either side of it. For binary32 and binary64, the same at the exponents and fractions of the next row | Decimals with 64-bit digits and exponents from $-400$ to $400$ | every change |
| Shortest numerals and reading back | reference model | Every binary16 pattern. For binary32, every exponent with 8 fractions. For binary64, 287 exponents with 14 fractions. Both signs | Random patterns of each format | every change |
| Binary16 rounding of floats | follows from the first row | Every binary16 pattern | Random finite binary64 values | every change |
| Computed NaNs | reference model | Every binary16 NaN, widened, and four binary64 NaNs in arithmetic, negation, `abs` and `clamp`; the invalid operations | Random operands | every change |
| NaN widths | reference model | Every binary16 NaN; every binary16 NaN moved to binary32, and boundary fractions of binary32 | Random values | every change |
| Numeric and total order | reference model | Every pair of 1,010 decimals: up to two digits, exponents from $-2$ to $2$, both signs, infinities and NaNs with payloads 0 and 1 | Decimals with 64-bit digits and exponents | every change |

## Limits

Arithmetic on floats rounds. The laws fix the bits of a NaN result, and every other result is that of the platform's `f64` operation, which this page takes as given.

Values of all three formats are held in binary64. There is thus no production function that widens or narrows a binary64 value to its own format, and at binary64 the NaN width law concerns the reference model only.

`to_f32` and `to_f64` call Rust's own parser to find the nearest float, and this page does not prove anything about that parser. Its results are compared with the reference model at the boundary cases of the table. Only binary16 is small enough for every value to be tested.

The printers return `None` for an infinity or a NaN, because shortest numerals exist for finite floats only.

Decimals must be in normal form: the digits have no leading zeros, and infinities and NaNs have no digits or exponent of their own. `DecimalValue::new` and deserialization refuse digits that break this rule with the reason `NotANumber`. A program that assigns the public fields directly can break it, and the order laws do not cover the resulting value.

The decimal laws assume that a digit string has fewer than `usize::MAX / 9` groups of nine digits, and the rounding law assumes the size bound in its statement. Neither bound can be reached on a 64-bit machine with present memory sizes.

The expression language compares an integer with a float after it rounds the integer, as [Bytes and expressions](./bytes-and-expressions.md#comparisons) explains. The decimal orders on this page do not round.
