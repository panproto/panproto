# Decimals: proofs

These are the proofs for [Floats and decimals](https://panproto.dev/book/correctness/values/numbers.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

<a id="P-values-10"></a>

## Finite decimals compare by exact numeric value

Used at [Finite decimals compare by exact numeric value](https://panproto.dev/book/correctness/values/numbers.html#L-values-10).

### Statement

Under Assumption W, for every pair of finite decimals $a, b$ (values of `DecimalValue`), `a.cmp_numeric(&b)` is the order of the rational numbers they denote:

```math
\texttt{a.cmp\_numeric(\&b)} = \mathrm{cmp}(\nu(a), \nu(b)).
```

Consequently `cmp_numeric` ignores scale and the sign of zero: two finite decimals that denote one number compare `Equal` whatever their exponents and sign flags (`1.50` and `1.5`; `-0`, `0` and `0E+3`), and two that denote different numbers compare in their mathematical order. The same holds for `Decimal::cmp_numeric` on two `Decimal::Finite` values, which is defined as `DecimalValue::cmp_numeric` of their payloads. The production `DecimalValue::cmp_numeric` on two values of class `DecimalClass::Finite` is required to equal this definition exactly.

### Outside the domain

Subject to Assumption W, every value of the reference type `DecimalValue` is in the domain: its digits are a `Nat` and its exponent an `Int`, and both types hold only canonical representations (facts N1 and N3 below), so no ill-formed finite decimal can be written. A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. In production, a finite `DecimalValue` whose `digits` are empty, contain a byte other than an ASCII digit, or have a leading zero is outside the domain: `DecimalValue::new` and deserialization refuse it with `ExactParseError` of reason `FidelityReason::NotANumber`, and a value built from the public fields in violation of that invariant is not a decimal the law speaks about. The law concerns finite decimals only; a `Decimal` infinity or NaN is not a `DecimalValue` and so is not an input of `DecimalValue::cmp_numeric`.

### Definitions used

- N1. A `Nat` holds base-$`10^9`$ limbs, least significant first, each limb below $10^9$, with no most-significant zero limb (zero is the empty vector). Every constructor in `num.rs` keeps both invariants: `from_u128`, `add`, `checked_sub`, `mul_small`, `div_small` and `div_rem` store each limb as a remainder modulo $10^9$ (or a quotient digit below $10^9$) or as a nonnegative difference below $10^9$, `parse` stores nine-digit chunks, each at most $`999\,999\,999`$; `normalized` strips top zeros, `from_u128` stops at zero, and `shift_limbs` only prepends zero limbs below a nonzero top limb. We write $`[\![n]\!] = \sum_i \ell_i 10^{9i} \in \mathbb{N}`$ for the number denoted by the limbs $\ell_i$. Since a base-$`10^9`$ representation with every digit below $10^9$ and no leading zero digit is unique, two `Nat`s are equal under the derived `==` exactly when they denote the same number, and `Nat::cmp` (fewer limbs is smaller; equal counts compare limbs from the top) is the order of $\mathbb{N}$.
- N2. `Nat`'s `Display` writes the top limb in decimal and every lower limb as exactly nine digits, so `n.to_string()` is the decimal numeral of $`[\![n]\!]`$ with no leading zero (`"0"` for zero); `digit_count` is its length (under Assumption W below), $`\lfloor \log_{10} [\![n]\!] \rfloor + 1`$ for $`[\![n]\!] \gt 0`$ and $0$ for zero.
- N3. An `Int` is a sign flag and a `Nat` magnitude, the flag set only on a nonzero magnitude (`Int::new` clears it on zero, and every constructor goes through `Int::new` or builds zero unsigned). It denotes $`(-1)^{\text{negative}} [\![\text{magnitude}]\!] \in \mathbb{Z}`$; `Int::cmp` is the order of $\mathbb{Z}$ (a nonnegative is above a negative, two nonnegatives by magnitude, two negatives by reversed magnitude), and `Int::add` is integer addition.
- Assumption W (a property of the build, not proved here): the target's pointer width is at most 64 bits, so every `usize` is at most $2^{64} - 1$; hence `u64::try_from` of a `usize` succeeds and is injective, and `usize::try_from` of a `u64` that came from a `usize` succeeds with that `usize`. In addition, every `Nat` that is held has fewer than `usize::MAX / 9` limbs, so the computation `(limbs - 1) * 9 + top digits` in `digit_count` stays within `usize` and is the digit count of N2. On a 64-bit host the bound is about $2 \times 10^{18}$ limbs, beyond any installed memory; on `wasm32` it is about $4.8 \times 10^8$ limbs (about 1.9 GB), which is part of the assumption. The 64-bit hosts and the `wasm32` target panproto builds for satisfy the pointer-width part.
- A finite decimal $d$ = `DecimalValue { negative, digits, exponent }` denotes $\nu(d) = (-1)^{\text{negative}} \cdot D \cdot 10^{e} \in \mathbb{Q}$, with $`D = [\![\text{digits}]\!]`$ and $e$ the integer `exponent` denotes.
- The sign class $`s(d) \in \{-1, 0, 1\}`$ is the closure `sign` in `cmp_numeric`: $0$ when `digits` is zero, else $-1$ when `negative`, else $1$.
- The position $p(d) = L(d) + e$, with $L(d)$ = `digits.digit_count()`, is `position()`, which computes `Int::new(false, Nat::from_u64(u64::try_from(L(d)).unwrap_or(0))).add(&exponent)`; under Assumption W the conversion `u64::try_from(L(d))` succeeds, so the fallback `0` is never taken and the first summand is the integer $L(d)$.
- `cmp_magnitude(a, b)` compares $p(a)$ with $p(b)$ and, when they are equal, compares the strings `pad(a.digits.to_string())` and `pad(b.digits.to_string())`, where `pad` appends `'0'` characters on the right up to the width $w = \max(L(a), L(b))$ (the format specification `{text:0<width$}`). `String` comparison is lexicographic on bytes, and the bytes `'0'` through `'9'` are increasing.
- `cmp_numeric(a, b)` returns `s(a).cmp(&s(b))` when $s(a) \ne s(b)$ or $s(a) = 0$, else `cmp_magnitude(a, b)` when $s(a) = 1$ and its reverse when $s(a) = -1$.

### Proof

1. For every finite decimal $d$, the sign of $\nu(d)$ is $s(d)$. If `digits` is zero then $D = 0$ (N1) and $\nu(d) = 0$. Otherwise $D \gt 0$ and $10^e \gt 0$, so $\nu(d)$ is nonzero with sign $(-1)^{\text{negative}}$, which is $s(d)$ by its definition.
2. Case $s(a) = s(b) = 0$. By step 1, $\nu(a) = \nu(b) = 0$, so $\mathrm{cmp}(\nu(a), \nu(b))$ is `Equal`, and `cmp_numeric` returns `0.cmp(&0)`, which is `Equal`.
3. Case $s(a) \ne s(b)$. `cmp_numeric` returns $\mathrm{cmp}(s(a), s(b))$. The six cases are $`(s(a), s(b)) \in \{(-1,0), (-1,1), (0,1)\}`$, where the result is `Less`, and $`\{(0,-1), (1,-1), (1,0)\}`$, where it is `Greater`. By step 1, in each of the first three $\nu(a) \lt 0 = \nu(b)$, $\nu(a) \lt 0 \lt \nu(b)$ or $\nu(a) = 0 \lt \nu(b)$, so $\nu(a) \lt \nu(b)$; in each of the last three the same inequalities hold with $a$ and $b$ exchanged, so $\nu(a) \gt \nu(b)$. The result thus equals $\mathrm{cmp}(\nu(a), \nu(b))$.
4. Case $s(a) = s(b) \ne 0$: both digit strings are nonzero. For such $d$, N2 gives $10^{L(d)-1} \le D \lt 10^{L(d)}$, so $|\nu(d)| = D \cdot 10^{e} \in [10^{p(d)-1}, 10^{p(d)})$, using $p(d) = L(d) + e$, which `position()` computes because under Assumption W its conversion of $L(d)$ to `u64` succeeds (the fallback `0` is not taken) and by N3 `Int::add` is integer addition.
5. Within the case of step 4, if $p(a) \lt p(b)$ then $|\nu(a)| \lt 10^{p(a)} \le 10^{p(b)-1} \le |\nu(b)|$, and `cmp_magnitude` returns `p(a).cmp(&p(b))` $=$ `Less` (N3); if $p(a) \gt p(b)$, the same argument with $a$ and $b$ exchanged gives $|\nu(a)| \gt |\nu(b)|$ and the result `Greater`. Thus in both subcases `cmp_magnitude(a, b)` $= \mathrm{cmp}(|\nu(a)|, |\nu(b)|)$.
6. Within the case of step 4, if $p(a) = p(b) = p$, let $w = \max(L(a), L(b))$. By N2 and the definition of `pad`, the padded string of $a$ is the $w$-digit decimal numeral of $A = D_a \cdot 10^{w - L(a)}$, and likewise for $B = D_b \cdot 10^{w - L(b)}$. Since $e_a = p - L(a)$, $|\nu(a)| = D_a 10^{w - L(a)} 10^{p - w} = A \cdot 10^{p-w}$, and likewise $|\nu(b)| = B \cdot 10^{p-w}$, so $\mathrm{cmp}(|\nu(a)|, |\nu(b)|) = \mathrm{cmp}(A, B)$. Two decimal numerals of the same length $w$ compare as numbers exactly as they compare lexicographically, because the first differing digit has the largest place value among the differing places and the digit bytes are increasing; this is the `String` comparison `cmp_magnitude` returns. Thus `cmp_magnitude(a, b)` $= \mathrm{cmp}(|\nu(a)|, |\nu(b)|)$ here as well.
7. Still in the case of step 4, if $s(a) = s(b) = 1$ then $\nu(a) = |\nu(a)|$ and $\nu(b) = |\nu(b)|$, and `cmp_numeric` returns `cmp_magnitude(a, b)`, which is $\mathrm{cmp}(\nu(a), \nu(b))$ by steps 5 and 6. If $s(a) = s(b) = -1$ then $\nu = -|\nu|$ for both, negation reverses the order of $\mathbb{Q}$, and `cmp_numeric` returns the reverse of `cmp_magnitude(a, b)`, which is $\mathrm{cmp}(\nu(a), \nu(b))$.
8. Steps 2, 3 and 7 cover every pair of sign classes, so `a.cmp_numeric(&b)` $= \mathrm{cmp}(\nu(a), \nu(b))$ for all finite decimals. If $\nu(a) = \nu(b)$ the result is `Equal` whatever the exponents and sign flags; in particular every zero (either flag, any exponent) is `Equal` to every other, and `1.50` (digits $150$, exponent $-2$) is `Equal` to `1.5` (digits $15$, exponent $-1$), both denoting $3/2$.
9. `Decimal::cmp_numeric` on `(Decimal::Finite(a), Decimal::Finite(b))` takes its first match arm, which returns `a.cmp_numeric(b)`, so step 8 applies to it unchanged.

### Tests

- Differential test: `decimal_orders_agree_with_the_reference` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-11"></a>

## Decimal compare-total orders representations

Used at [Decimal compare-total orders representations](https://panproto.dev/book/correctness/values/numbers.html#L-values-11).

### Statement

Under Assumption W of [L-values-10](#P-values-10), `Decimal::compare_total` is a total order on decimal representations, finite and special, whose equality is equality of representations. For all $a, b, c$ of type `Decimal`:

1. `a.compare_total(&b)` is `Equal` exactly when $a = b$ under the derived `==`, that is, when the two values agree in variant and in every field: sign flag, digits and exponent for a finite value; sign for an infinity; sign, signalling flag and payload for a NaN;
2. `b.compare_total(&a)` is the reverse of `a.compare_total(&b)`;
3. if `a.compare_total(&b)` and `b.compare_total(&c)` are both `Less`, so is `a.compare_total(&c)`.

Thus compare-total separates every pair of distinct representations, including those that differ only in exponent (`1.50` and `1.5`), in the sign of zero (`-0` and `0`), or in a NaN's flag or payload (`NaN`, `sNaN`, `NaN1`). Its order is the one its definition states: every representation with the sign flag set lies below every one without it; for the clear flag, finite values by number and then, at equal number, by exponent (the larger exponent higher, so `1.2300 < 1.23`), then the infinity, then the signalling NaNs, then the quiet NaNs, two NaNs of one flag by payload; for the set flag, that whole order reversed, so finite values by number and, at equal number, the larger exponent lower (`-1 < -1.00`, `-0 < -0.000`), and below them the infinity, the signalling NaNs and the quiet NaNs, two NaNs of one flag by reversed payload. The production `DecimalValue::compare_total` is required to equal this definition exactly.

### Outside the domain

Subject to Assumption W, every value of the reference type `Decimal` is in the domain: a finite payload is a `DecimalValue`, whose `Nat` digits and `Int` exponent hold only canonical representations (facts N1 and N3 of [L-values-10](#P-values-10)), an infinity is a sign, and a NaN is a sign, a flag and a `Nat` payload, so no ill-formed decimal can be written. A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. In production, a `DecimalValue` that violates the field invariants (canonical finite digits; `"0"` digits, zero exponent and canonical payload digits for a special value) is outside the domain: deserialization refuses it with `ExactParseError` of reason `FidelityReason::NotANumber`, and `DecimalValue::new` refuses noncanonical finite digits with the same reason.

### Definitions used

- $\nu(x)$, the number a finite decimal denotes, and facts N1 and N3 on `Nat` and `Int`, as in [L-values-10](#P-values-10); $e(x)$ is the integer `x.exponent` denotes.
- `sign(d)` is the `negative` field of every variant.
- `cmp_total_positive(a, b)` uses `rank`: $0$ for finite, $1$ for an infinity, $2$ for a signalling NaN, $3$ for a quiet NaN. Its arms, in order: two finite values compare by `cmp_numeric` of their absolute values and then by exponent; two NaNs with equal flags compare by `p1.cmp(p2)` on payloads; every other pair compares by `rank`.
- `compare_total(a, b)`: if the sign flags differ, `Less` when $a$ has the flag set and `Greater` otherwise; else, if both are finite, `a.cmp_numeric(b)` when it is not `Equal` and, when it is, `a.exponent.cmp(&b.exponent)`, reversed when the common sign flag is set; else `cmp_total_positive(a, b)`, reversed when the common sign flag is set.
- For a decimal $d$ let $\sigma(d) = 0$ if its flag is set and $1$ otherwise, $\varepsilon(d) = -1$ if its flag is set and $+1$ otherwise. The total key $T(d) \in \mathbb{Z} \times \mathbb{Z} \times \mathbb{Q} \times \mathbb{Z}$, ordered lexicographically, is
  - $T(\texttt{Finite}(x)) = (\sigma, 0, \nu(x), \varepsilon \cdot e(x))$;
  - $T(\texttt{Infinite}) = (\sigma, \varepsilon, 0, 0)$;
  - $`T(\texttt{NaN} \{\ldots, \text{signalling}, \text{payload } p\}) = (\sigma, \varepsilon \cdot r, \varepsilon \cdot [\![p]\!], 0)`$, with $r = 2$ for a signalling NaN and $r = 3$ for a quiet one.

  In every case the second component is $\varepsilon \cdot \text{rank}(d)$.

### Proof

1. The lexicographic order on $\mathbb{Z} \times \mathbb{Z} \times \mathbb{Q} \times \mathbb{Z}$ is a total order, because each component order is total and the first differing component decides.
2. For all $a, b$: `a.compare_total(&b)` $= \mathrm{cmp}(T(a), T(b))$. Case the sign flags differ: `compare_total` returns `Less` when $a$ has the flag set, and then $\sigma(a) = 0 \lt 1 = \sigma(b)$; it returns `Greater` otherwise, and then $\sigma(a) = 1 \gt 0 = \sigma(b)$.
3. Case equal flags, both finite, $a$ = `Finite(x)`, $b$ = `Finite(y)`, with common $\varepsilon$: the first two components of $T$ agree, so $\mathrm{cmp}(T(a), T(b))$ compares $\nu(x)$ with $\nu(y)$ and, when they are equal, $\varepsilon e(x)$ with $\varepsilon e(y)$, which is $\mathrm{cmp}(e(x), e(y))$ for $\varepsilon = +1$ and its reverse for $\varepsilon = -1$. By [L-values-10](#P-values-10), `x.cmp_numeric(y)` $= \mathrm{cmp}(\nu(x), \nu(y))$, and by N3 `Int::cmp` is the order of $\mathbb{Z}$, so this is exactly the value `compare_total` returns: the numeric comparison when it is not `Equal`, and otherwise the exponent comparison, reversed for the set flag.
4. Case equal flags, not both finite, both NaNs with equal signalling flags and payloads $p_a, p_b$: `cmp_total_positive` takes its second arm and returns $`P = \mathrm{cmp}([\![p_a]\!], [\![p_b]\!])`$ (N1). In $T$ the first two components agree and the third are $`\varepsilon [\![p_a]\!]`$ and $`\varepsilon [\![p_b]\!]`$, which compare as $P$ when $\varepsilon = +1$ and as the reverse of $P$ when $\varepsilon = -1$; the fourth components are both $0$. `compare_total` returns $P$ for the clear flag and its reverse for the set flag, which agrees in both subcases.
5. Case equal flags, not both finite, and not two NaNs of one signalling flag: the first arm of `cmp_total_positive` needs two finite values and the second two NaNs of one flag, so the third arm returns $P = \mathrm{cmp}(\text{rank}(a), \text{rank}(b))$. If the ranks differ, the second components $`\varepsilon\,\text{rank}(a)`$ and $`\varepsilon\,\text{rank}(b)`$ differ and compare as $P$ for $\varepsilon = +1$ and as its reverse for $\varepsilon = -1$, matching `compare_total`. If the ranks are equal, the rank is not $0$ (both would be finite), not $2$ or $3$ (both would be NaNs of one flag), so it is $1$: both are infinities of the same sign, $T(a) = T(b) = (\sigma, \varepsilon, 0, 0)$, and both sides are `Equal`. Steps 2 to 5 cover every pair.
6. $T$ is injective. Suppose $T(a) = T(b)$. Equal first components give equal sign flags, hence equal $\varepsilon$, and then equal second components give equal ranks, hence the same variant and, for NaNs, the same signalling flag. For two finite values, $\nu(x) = \nu(y)$ and $\varepsilon e(x) = \varepsilon e(y)$, hence $e(x) = e(y)$, give $`[\![x.\text{digits}]\!] = |\nu(x)| \cdot 10^{-e(x)} = [\![y.\text{digits}]\!]`$, so the digits are equal `Nat`s (N1), the exponents are equal `Int`s (N3), and the flags are equal, so $x = y$. Two infinities of one sign are equal. For two NaNs, $`\varepsilon [\![p_a]\!] = \varepsilon [\![p_b]\!]`$ gives equal payloads (N1), so the NaNs are equal.
7. By steps 2 to 5, `compare_total` is $\mathrm{cmp} \circ (T \times T)$. Property 1: `Equal` holds exactly when $T(a) = T(b)$, which by step 6 holds exactly when $a = b$ (the converse direction because $T$ is a function). Property 2: comparison in a total order reverses when its arguments are exchanged. Property 3: $T(a) \lt T(b) \lt T(c)$ gives $T(a) \lt T(c)$ by step 1.
8. The described order is read off $T$: the first component places every set flag below every clear flag; for finite values the third component orders by number and the fourth, $\varepsilon e$, orders equal numbers by exponent upward for the clear flag and downward for the set flag (so `-1`, of exponent $0$, is below `-1.00`, of exponent $-2$, and `-0` below `-0.000`); the second component $`\varepsilon\,\text{rank}`$ orders finite, infinity, signalling NaN, quiet NaN upward for the clear flag and downward for the set flag; and the third component $`\varepsilon [\![p]\!]`$ orders NaN payloads upward for the clear flag and downward for the set flag. For the set flag every component after the first is thus the clear-flag key with its rank, payload and exponent negated, while the number $\nu$, already negative, carries its own reversal of magnitude: this is the clear-flag order reversed.

### Tests

- Differential test: `decimal_orders_agree_with_the_reference` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-35"></a>

## Decimal numeric comparison is a total preorder

Used at [Decimal numeric comparison is a total preorder](https://panproto.dev/book/correctness/values/numbers.html#L-values-35).

### Statement

Under Assumption W of [L-values-10](#P-values-10), `Decimal::cmp_numeric` is a total preorder on all decimal values, finite and special. That is, for all $a, b, c$ of type `Decimal`:

1. (totality) `a.cmp_numeric(&b)` is one of `Less`, `Equal`, `Greater`;
2. (reflexivity) `a.cmp_numeric(&a)` is `Equal`;
3. (reversal) `b.cmp_numeric(&a)` is the reverse of `a.cmp_numeric(&b)`;
4. (transitivity) if `a.cmp_numeric(&b)` and `b.cmp_numeric(&c)` are both `Less` or `Equal`, then `a.cmp_numeric(&c)` is `Less` or `Equal`, and it is `Less` when either of the two is `Less`.

Its equivalence classes (pairs comparing `Equal`) are exactly: the finite decimals denoting one rational number; the two infinities, each alone; and, for each sign and signalling flag, the NaNs of that sign and flag, whatever their payloads. The same four properties hold for `DecimalValue::cmp_numeric` on finite decimals. The production `DecimalValue::cmp_numeric` is required to equal this definition exactly.

### Outside the domain

Subject to Assumption W, every value of the reference type `Decimal` is in the domain: a finite payload is a `DecimalValue` built from canonical `Nat` and `Int` fields, an infinity is a sign, and a NaN is a sign, a flag and a `Nat` payload, so no ill-formed decimal can be written. A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. In production, a `DecimalValue` with noncanonical finite digits, or a special value whose `digits` are not `"0"`, whose exponent is not zero or whose payload is not canonical digits, is outside the domain: deserialization refuses each with `ExactParseError` of reason `FidelityReason::NotANumber`, `DecimalValue::new` refuses noncanonical finite digits with the same reason, and a value built from the public fields in violation of these invariants is not a decimal the law speaks about.

### Definitions used

- $\nu(d) \in \mathbb{Q}$ is the number a finite decimal denotes, as defined in [L-values-10](#P-values-10).
- `class_rank(d)` is $0$ for a negative quiet NaN, $1$ for a negative signalling NaN, $2$ for $-\infty$, $3$ for every finite decimal, $4$ for $+\infty$, $5$ for a positive signalling NaN and $6$ for a positive quiet NaN; these seven arms cover every `Decimal`.
- `Decimal::cmp_numeric(a, b)` returns `x.cmp_numeric(y)` when $a$ = `Finite(x)` and $b$ = `Finite(y)`, and `class_rank(a).cmp(&class_rank(b))` otherwise. This is the reference `panproto_reference::exact::Decimal::cmp_numeric`, whose rustdoc states it as its definition: two finite values by `DecimalValue::cmp_numeric` (every zero `Equal`), and otherwise by class rank, lowest first, negative quiet NaNs, negative signalling NaNs, the negative infinity, every finite value, the positive infinity, positive signalling NaNs and positive quiet NaNs, payloads ignored.
- The numeric key of $d$ is $`K(d) = (\text{class\_rank}(d), q(d)) \in \mathbb{N} \times \mathbb{Q}`$, with $q(d) = \nu(x)$ when $d$ = `Finite(x)` and $q(d) = 0$ otherwise. $\mathbb{N} \times \mathbb{Q}$ carries the lexicographic order: compare first components, and second components when the first are equal.

### Proof

Assume Assumption W throughout.

1. The lexicographic order on $\mathbb{N} \times \mathbb{Q}$ is a total order: each component order is total, so for two pairs either the first components differ and decide, or they are equal and the second components decide; it is reflexive, its comparison reverses when the pair is exchanged, and it is transitive, by the same three properties of each component taken in order.
2. For all $a, b$: `a.cmp_numeric(&b)` $= \mathrm{cmp}(K(a), K(b))$. Case both finite, $a$ = `Finite(x)`, $b$ = `Finite(y)`: the first components of $K$ are both $3$, so $\mathrm{cmp}(K(a), K(b)) = \mathrm{cmp}(\nu(x), \nu(y))$, which is `x.cmp_numeric(y)` by [L-values-10](#P-values-10), the value the first arm returns.
3. Case not both finite, with $`\text{class\_rank}(a) \ne \text{class\_rank}(b)`$: the second arm returns $`\mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b))`$, which is $\mathrm{cmp}(K(a), K(b))$ since the first components differ.
4. Case not both finite, with $`\text{class\_rank}(a) = \text{class\_rank}(b)`$: the rank is not $3$, because rank $3$ belongs to finite values only and equal ranks of $3$ would make both finite. Thus neither is finite, $q(a) = q(b) = 0$, $K(a) = K(b)$, and both the second arm and $\mathrm{cmp}(K(a), K(b))$ give `Equal`. Steps 2 to 4 cover every pair.
5. By step 2, `cmp_numeric` is the pullback of the total order of step 1 along $K$. Totality holds because the function returns a value of `Ordering` on every pair (step 2 has a value for every pair). Reflexivity: $K(a) = K(a)$. Reversal: $\mathrm{cmp}(K(b), K(a))$ is the reverse of $\mathrm{cmp}(K(a), K(b))$. Transitivity: $K(a) \le K(b) \le K(c)$ gives $K(a) \le K(c)$, strictly when either step is strict, by step 1.
6. The equivalence classes are the fibres of $K$. For finite $a, b$, $K(a) = K(b)$ exactly when $\nu$ agrees. For non-finite values, $K(a) = K(b)$ exactly when the class ranks agree, and the seven ranks separate $-\infty$, $+\infty$ and the four (sign, flag) classes of NaNs, while no rank reads the payload.
7. For `DecimalValue::cmp_numeric`, [L-values-10](#P-values-10) gives `a.cmp_numeric(&b)` $= \mathrm{cmp}(\nu(a), \nu(b))$, the pullback of the total order of $\mathbb{Q}$ along $\nu$, so the four properties follow as in step 5.

### Tests

- Differential test: `decimal_orders_agree_with_the_reference` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-36"></a>

## Decimal special values have fixed numeric placement

Used at [Decimal special values have fixed numeric placement](https://panproto.dev/book/correctness/values/numbers.html#L-values-36).

### Statement

Under `Decimal::cmp_numeric`, the infinities and NaNs occupy fixed classes around the finite decimals. For every finite decimal $f$ and all payloads $p, p'$, writing $a \prec b$ for `a.cmp_numeric(&b) == Less` and $a \sim b$ for `a.cmp_numeric(&b) == Equal`:

$$-\mathrm{NaN}_p \prec -\mathrm{sNaN}_{p'} \prec -\infty \prec f \prec +\infty \prec +\mathrm{sNaN}_p \prec +\mathrm{qNaN}_{p'},$$

where $\pm\mathrm{NaN}_p$ (also written $\pm\mathrm{qNaN}_p$) is `NaN { negative, signalling: false, payload: p }` and $\pm\mathrm{sNaN}_p$ is `NaN { negative, signalling: true, payload: p }`, with `negative` true for the sign $-$. Further, each infinity is $\sim$ only to itself, and two NaNs are $\sim$ exactly when they agree in sign and signalling flag, whatever their payloads. Precisely: whenever $a$ and $b$ are not both finite,

```math
\texttt{a.cmp\_numeric(\&b)} = \mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b)),
```

with the ranks listed under Definitions used. The production `DecimalValue::cmp_numeric` is required to equal this definition exactly.

### Outside the domain

Every value of the reference type `Decimal` is in the domain, as in [L-values-35](#P-values-35). In production, a special `DecimalValue` whose `digits` are not `"0"`, whose exponent is not zero or whose payload is not canonical digits is outside the domain; deserialization refuses it with `ExactParseError` of reason `FidelityReason::NotANumber`.

### Definitions used

- `class_rank(d)` is defined by seven match arms covering every `Decimal`: a NaN with `negative: true, signalling: false` has rank $0$; `negative: true, signalling: true`, rank $1$; `Infinite { negative: true }`, rank $2$; `Finite(_)`, rank $3$; `Infinite { negative: false }`, rank $4$; a NaN with `negative: false, signalling: true`, rank $5$; `negative: false, signalling: false`, rank $6$. No arm reads a payload.
- `Decimal::cmp_numeric(a, b)` returns `x.cmp_numeric(y)` when both are finite (`Finite(x)`, `Finite(y)`), and `class_rank(a).cmp(&class_rank(b))` in every other case. This is the reference `panproto_reference::exact::Decimal::cmp_numeric`, whose rustdoc states it as its definition: two finite values by `DecimalValue::cmp_numeric` (every zero `Equal`), and otherwise by class rank, lowest first, negative quiet NaNs, negative signalling NaNs, the negative infinity, every finite value, the positive infinity, positive signalling NaNs and positive quiet NaNs, payloads ignored.

### Proof

1. Let $a, b$ be decimals that are not both finite. The first arm of `Decimal::cmp_numeric` matches only the pair `(Finite(_), Finite(_))`, so the second arm applies and returns $`\mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b))`$. This is the displayed equation.
2. The chain has exactly one finite term, $f$, so every pair of distinct terms has a non-finite side and step 1 applies to it. By the definition of `class_rank` the seven terms have ranks $0, 1, 2, 3, 4, 5, 6$ in order, for every payload and every finite $f$ (the finite arm has rank $3$ whatever its fields). Thus every term compares `Less` against every later term, which is the chain.
3. An infinity $\pm\infty$ compared with any $b$: if $b$ is finite, step 1 gives rank $2$ or $4$ against $3$, not `Equal`; otherwise step 1 gives `Equal` exactly when $b$ has the same rank, and ranks $2$ and $4$ are each held by one value only (`Infinite { negative: true }` and `Infinite { negative: false }`). Thus each infinity is $\sim$ only to itself.
4. A NaN compared with any $b$: if $b$ is finite, step 1 gives a rank in $`\{0, 1, 5, 6\}`$ against $3$, not `Equal`. Otherwise step 1 gives `Equal` exactly when the ranks agree. The ranks $0, 1, 5, 6$ are held exactly by the NaNs of the four (sign, flag) pairs, and no arm of `class_rank` reads the payload, so two NaNs are $\sim$ exactly when sign and flag agree, whatever $p$ and $p'$ are.

### Tests

- Differential test: `decimal_orders_agree_with_the_reference` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-37"></a>

## Compare-total refines decimal numeric comparison

Used at [Compare-total refines decimal numeric comparison](https://panproto.dev/book/correctness/values/numbers.html#L-values-37).

### Statement

Under Assumption W of [L-values-10](#P-values-10), compare-total refines the numeric preorder on all decimals, finite and special. For all $a, b$ of type `Decimal`:

1. if `a.cmp_numeric(&b)` is not `Equal`, then `a.compare_total(&b)` equals `a.cmp_numeric(&b)`; in particular a strict numeric comparison `Less` (or `Greater`) is preserved as `Less` (or `Greater`);
2. if `a.compare_total(&b)` is `Equal`, then `a.cmp_numeric(&b)` is `Equal`.

Thus compare-total is a linear extension of `cmp_numeric`: it keeps every strict numeric comparison, and the only pairs it orders that `cmp_numeric` does not are pairs inside one numeric equivalence class, which it splits by representation. The production `DecimalValue::compare_total` and `DecimalValue::cmp_numeric` are required to equal these definitions exactly.

### Outside the domain

Subject to Assumption W, every value of the reference type `Decimal` is in the domain, as in [L-values-35](#P-values-35). A target that violates Assumption W's pointer-width condition, or a held value that violates its limb bound, is outside the proved domain. In production, a `DecimalValue` that violates the field invariants is outside the domain, with the refusal `ExactParseError` of reason `FidelityReason::NotANumber` named in [L-values-11](#P-values-11).

### Definitions used

- $\nu(x)$, the number a finite decimal denotes, as in [L-values-10](#P-values-10).
- `class_rank` and `Decimal::cmp_numeric`, as in [L-values-36](#P-values-36): two finite values compare by `DecimalValue::cmp_numeric`, every other pair by `class_rank`, whose values are $3$ for a finite decimal and, for the clear sign flag, $4, 5, 6$ for the infinity, signalling NaNs and quiet NaNs, and for the set flag $2, 1, 0$ for the same three classes.
- `compare_total`, `cmp_total_positive` and its `rank` ($0$ finite, $1$ infinity, $2$ signalling NaN, $3$ quiet NaN), as in [L-values-11](#P-values-11).
- From the two rank tables, for every decimal $d$ with the flag clear, $`\text{class\_rank}(d) = 3 + \text{rank}(d)`$, and with the flag set, $`\text{class\_rank}(d) = 3 - \text{rank}(d)`$. Both identities are checked on the four classes finite, infinity, signalling NaN and quiet NaN: $3, 4, 5, 6$ and $3, 2, 1, 0$.

### Proof

Assume Assumption W throughout.

1. Property 2 follows from two earlier laws: by [L-values-11](#P-values-11), `a.compare_total(&b)` is `Equal` only when $a = b$, and by [L-values-35](#P-values-35) (reflexivity), `a.cmp_numeric(&a)` is `Equal`.
2. For property 1 we split on the sign flags of $a$ and $b$ and on finiteness. Case the flags differ, $a$ with the flag set and $b$ with it clear. `compare_total` returns `Less`. We show `a.cmp_numeric(&b)` is `Less` or `Equal`, so property 1 holds whenever it is not `Equal`. If both are finite, $\nu(a) \le 0 \le \nu(b)$ (the set flag gives a nonpositive number and the clear flag a nonnegative one), so by [L-values-10](#P-values-10) the comparison is `Less` or `Equal`. Otherwise `cmp_numeric` compares class ranks; $a$ has rank in $`\{0, 1, 2, 3\}`$ and $b$ in $`\{3, 4, 5, 6\}`$, and the ranks are both $3$ only when both are finite, which is excluded, so the result is `Less`.
3. Case the flags differ, $a$ with the flag clear and $b$ with it set. Exchanging the arguments reverses both comparisons, by [L-values-35](#P-values-35) for `cmp_numeric` and by [L-values-11](#P-values-11) for `compare_total`. Step 2 applied to $(b, a)$ gives `b.compare_total(&a)` $=$ `b.cmp_numeric(&a)` whenever the latter is not `Equal`, and reversing both sides gives the same equality for $(a, b)$.
4. Case equal flags, both finite. `compare_total` returns `a.cmp_numeric(b)` whenever that is not `Equal`, and `Decimal::cmp_numeric` on two finite values is the same `DecimalValue::cmp_numeric`, so the two agree.
5. Case equal flags, not both finite. Here `Decimal::cmp_numeric` returns $`\mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b))`$, and property 1 concerns only the pairs with different class ranks. By the identities under Definitions used, different class ranks with equal flags mean different values of `rank`, so the pair is not two NaNs of one signalling flag (those share a `rank`), and not two finite values; hence `cmp_total_positive` takes its third arm and returns $P = \mathrm{cmp}(\text{rank}(a), \text{rank}(b))$.
6. Within step 5, if the common flag is clear, `compare_total` returns $`P = \mathrm{cmp}(3 + \text{rank}(a), 3 + \text{rank}(b)) = \mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b))`$. If the flag is set, `compare_total` returns the reverse of $P$, which is $`\mathrm{cmp}(3 - \text{rank}(a), 3 - \text{rank}(b)) = \mathrm{cmp}(\text{class\_rank}(a), \text{class\_rank}(b))`$. In both subcases it equals `a.cmp_numeric(&b)`.
7. Steps 2 to 6 cover every combination of flags and finiteness, which proves property 1. Together with property 2, `compare_total` agrees with `cmp_numeric` on every pair that `cmp_numeric` separates and orders strictly only pairs that either `cmp_numeric` separates or that lie in one of its equivalence classes and are distinct representations.

### Tests

- Differential test: `decimal_orders_agree_with_the_reference` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
