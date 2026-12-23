# Temporals: proofs

These are the proofs for [Dates and times](https://panproto.dev/book/correctness/values/temporals.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

<a id="P-values-12"></a>

## Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields

Used at [Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields](https://panproto.dev/book/correctness/values/temporals.html#L-values-12).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`. For every $a, b \in \mathcal T$:

1. if `comparable(a, b)` is false, then `cmp_chronological(a, b) = None`;
2. if `comparable(a, b)` is true, then `cmp_chronological(a, b)` is never `None`, and it equals `Some` of the lexicographic comparison of the chronological keys $\kappa(a)$ and $\kappa(b)$ defined below;
3. for any two strings $x, y$ of ASCII digits, `cmp_fraction(x, y)` is the comparison of the rationals $\mathrm{val}(x)$ and $\mathrm{val}(y)$;
4. (leap seconds) let $a$ be finite and not truncated, with second $60$; this covers every finite value with second $60$ that has a year, and every time-only value with an hour and second $60$, with any offset. If $b$ is comparable with $a$, finite, not truncated, and $U(b) = U(a) + 1$ with $U$ as below (the whole-second instant of $b$ is the first second of the minute after the minute of $a$), then `cmp_chronological(a, b) = Some(Less)` whatever the two fractions; and if $c$ agrees with $a$ in every field and in its offset except that its second is $59$, then `cmp_chronological(c, a) = Some(Less)` whatever the two fractions. A leap second is thus never identified with the next minute's second $0$ nor with second $59$. A truncated value with second $60$ (the time-only shapes written `-mm:60` and `--60`, and the day-only date-time shape written `---DDThh:mm:60`, each with any fraction and offset) is ordered by its field tuple, in which its second follows every second up to $59$: a value comparable with it whose other fields are equal and whose second is at most $59$ compares `Less`.

The order of clause 2 is chronological for the values that are not truncated: $I(v)$ is determined by the instant that $v$ denotes and by whether its second is $60$. A truncated value has no year, or no date and no hour, and is ordered by its written fields alone. Two truncated values are comparable when their offsets agree in whole minutes, so two of them can compare `Equal` and denote different instants: `--50+00:00:30` and `--50Z` do.

### Outside the domain

- A pair with `comparable(a, b)` false is refused with `None` by clause 1; this is the comparator's only refusal, and production `Temporal::cmp_chronological` returns `None` for the same pairs.
- A value with `well_formed()` false is outside the temporal carrier. Such a value can be built only by assigning public fields directly; `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it with the error "a noncanonical temporal representation". The law makes no claim about it.
- Arithmetic overflow cannot arise in the domain: step 4 bounds every intermediate quantity of `order_key`.

### Definitions used

- `Offset::seconds` and `Offset::minutes`: $\sigma(v)$ is `v.offset.seconds()` and $\mu(v)$ is `v.offset.minutes()`, both `None` for `Local`; `is_zoned` is true for every offset except `Local`.
- `Temporal::shape`, `Temporal::form`, `Temporal::is_truncated` as defined in the reference module `temporal`. A finite value is truncated when it has a date without a year, or no date and a time without an hour.
- `comparable(a, b)`: false when exactly one of the two is local; otherwise, when either is an infinity, `a.form() == b.form()`; otherwise `a.shape() == b.shape()` and, when `a` is truncated, $\mu(a) = \mu(b)$.
- $\mathrm{val}(x)$ for a digit string $x = d_1 \cdots d_n$: the rational $\sum_{i=1}^{n} d_i 10^{-i}$, and $0$ for the empty string.
- The formatting directive `{x:0<n$}` writes `x` followed by copies of the fill character `0` until the result has $n$ characters (fill `0`, alignment `<`, width $n$), and writes `x` unchanged when it already has at least $n$ characters. For an ASCII string, characters are bytes.
- The order `Ord` of `String` and of `Vec<i128>` is lexicographic: at the first index where the two sequences differ, the elements decide (bytes, respectively integers, by size); if there is no such index, the shorter sequence is less, and sequences of equal length are equal. `p.then_with(f)` is `p` when `p` is not `Equal`, and `f()` otherwise.
- The field tuple $F(v)$ of a truncated finite value: the present fields among month, day, hour, minute, second, in that order.
- For a finite value that is not truncated, with year $y$ (if a date is present), month $M$, day $D$, hour $h$, minute $m$ and second $s$, an absent month or day read as $1$ and an absent hour, minute or second read as $0$: $N(v)$ is `day_number(y, M, D)` when a date is present and $0$ otherwise; $\sigma_0(v)$ is $\sigma(v)$, or $0$ for a local value;
  ```math
  U(v) = 86400\,N(v) + 3600\,h + 60\,m + \min(s, 59) - \sigma_0(v),\qquad I(v) = 2\,U(v) + [s = 60].
  ```
  Here $[P]$ is $1$ when $P$ holds and $0$ otherwise.
- The chronological key: $\kappa(v) = (0)$ for a negative infinity, $(2)$ for a positive infinity, $(1, F(v), \mathrm{val}(f_v))$ for a truncated finite value and $(1, (I(v)), \mathrm{val}(f_v))$ for any other finite value, where $f_v$ is the fraction of the time part (empty when there is none). Keys compare lexicographically: integers by size, tuples of integers lexicographically, rationals by size; two keys whose first components are $0$, or both $2$, are equal.

### Proof

1. Clause 3. Let $n = \max(|x|, |y|)$. By the definition of `{x:0<n$}`, `cmp_fraction` compares $X = x0^{n-|x|}$ with $Y = y0^{n-|y|}$ by the `String` order. Appending zeros does not change the value, so $\mathrm{val}(X) = \mathrm{val}(x)$ and $\mathrm{val}(Y) = \mathrm{val}(y)$. $X$ and $Y$ are digit strings of the same length $n$, so by the definition of the `String` order they are equal when no byte differs, and otherwise the first differing digit decides. The integers $10^n \mathrm{val}(X)$ and $10^n \mathrm{val}(Y)$ have these digit strings as their $n$-digit decimal expansions, and two such expansions compare as the integers do by the same rule: equal expansions give equal integers, and at the first differing position the larger digit gives the larger integer, because the remaining positions contribute less than one unit of that position. Hence `cmp_fraction(x, y)` is the order of $\mathrm{val}(x)$ and $\mathrm{val}(y)$.
2. Clause 1 is the first line of `cmp_chronological`, which returns `None` when `comparable(a, b)` is false.
3. Assume `comparable(a, b)`. The `match` on `(a.infinity, b.infinity)` has four arms, two of which have two alternatives. (i) `(Some, Some)`, both infinite: the result is `Some(left.cmp(&right))` with the derived order `Negative < Positive`, which is the order of first key components $0 \lt 2$, and equal signs give equal keys. (ii) `(Some(Negative), None) | (None, Some(Positive))`: `Some(Less)`, and the first components satisfy $0 \lt 1$, respectively $1 \lt 2$. (iii) `(Some(Positive), None) | (None, Some(Negative))`: `Some(Greater)`, with $2 \gt 1$, respectively $1 \gt 0$. (iv) `(None, None)`, both finite: evaluation continues to step 4. The four arms cover every pair of `Option` values: two `Some` values are arm (i), one `Some` and one `None` is arm (ii) or (iii) according to the sign and position, and two `None` values are arm (iv).
4. `order_key(v)` is `Some` for every $v \in \mathcal T$. The truncated branch returns `Some` unconditionally. In the other branch the year is an `i64`, so $|y| \le 2^{63}$. `days_before_year(y)` is $365y + \lceil y/4 \rceil - \lceil y/100 \rceil + \lceil y/400 \rceil$, and each ceiling has absolute value at most $|y|/4 + 1 \le 2^{63}$, so its absolute value is at most $365 \cdot 2^{63} + 3 \cdot 2^{63} = 368 \cdot 2^{63}$; adding the month lengths and the day, at most $366$, gives $|N(v)| \le 368 \cdot 2^{63} + 366 \lt 369 \cdot 2^{63} \lt 2^{72}$, and this computation uses `i128` without overflow. Then the minute index is below $2^{72} \cdot 1440 + 1440 \lt 2^{83}$ in absolute value, its product by $120$ is below $2^{90}$, and the remaining terms are below $2^{18}$ because hours, minutes and seconds are `u8` and $|\sigma(v)| \lt 86400$ by `well_formed`. Every checked operation thus stays inside `i128`, whose bound is $2^{127}$, and returns `Some`. Hence the `?` operators in `cmp_chronological` never return `None` on comparable finite pairs, which with steps 2 and 3 proves the first half of clause 2.
5. Truncated branch. By definition of `order_key`, the key vector is the month and day of a present date (a truncated date has no year), followed by the hour, minute and second of a present time, each only when present: this is $F(v)$. The returned fraction is $f_v$.
6. Non-truncated branch. `days` is $N(v)$ when a date is present; a finite non-truncated value with a date has a year by the definition of `is_truncated`, and a value without a date gives `unwrap_or(0)`, which is $N(v) = 0$. With the defaults of `map_or(0, ...)` for hour, minute and second and `unwrap_or(0)` for the shift of a local value, the vector is the single integer $120(1440N + 60h + m) + 2\min(s, 59) + [s = 60] - 2\sigma_0 = 2U(v) + [s = 60] = I(v)$.
7. Both finite and comparable. Since `comparable(a, b)` holds and neither is an infinity, its last branch gives `a.shape() == b.shape()`. Whether a finite value is truncated is determined by its shape (the presence of the date, of its year and of the hour), so `a` and `b` take the same branch of `order_key`. The result is `ka.cmp(&kb).then_with(|| cmp_fraction(&fa, &fb))`. By the definitions of the `Vec<i128>` order and of `then_with`, this is the comparison of the key vectors when they differ and the comparison of the fractions otherwise, which by step 1 is the order of $\mathrm{val}(f_a)$ and $\mathrm{val}(f_b)$. With the equal first components $1$, this is the lexicographic comparison of $\kappa(a)$ and $\kappa(b)$, which completes clause 2.
8. Clause 4, non-truncated $a$. By the definition of `is_truncated`, a finite value with a year is not truncated, and a time-only value with an hour is not truncated, so the cases named in clause 4 are exactly the non-truncated finite values with second $60$. By step 6 the keys of $a$, $b$ and $c$ are single integers ($c$ has the shape of $a$, so it is not truncated, and it is comparable with $a$: same zoning, same shape, and its offset is that of $a$). Since $s_a = 60$, $I(a) = 2U(a) + 1$, and by hypothesis $U(b) = U(a) + 1$, so $I(b) \ge 2U(b) = 2U(a) + 2 \gt I(a)$; the key vectors differ, so by step 7 the fractions are never consulted and the result is `Some(Less)`. For $c$, the fields and offset agree with $a$ except the second $59$, so $U(c) = U(a)$ (both use $\min(s, 59) = 59$) and $I(c) = 2U(a) \lt 2U(a) + 1 = I(a)$, giving `Some(Less)` whatever the fractions.
9. Clause 4, truncated $a$. By `well_formed`, the truncated shapes with a second are the time-only shapes with minute and second or with the second alone, and the day-only date-time shape with hour, minute and second; a truncated date without a time has no second. By step 5 the key is the field tuple, whose last entry is the second in each of these shapes; with the other fields equal, the first differing entry is the second, and $60$ exceeds every second up to $59$, so by step 7 a value comparable with $a$ (hence of the same shape and offset minutes) that agrees with $a$ in its other fields and has second at most $59$ compares `Less` than $a$ whatever the fractions.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-15"></a>

## Exact temporal parsing preserves the accepted lexeme

Used at [Exact temporal parsing preserves the accepted lexeme](https://panproto.dev/book/correctness/values/temporals.html#L-values-15).

### Statement

For every descriptor `F: TemporalLexicalForm` and every string `text`:

1. every value `c` in `parse_candidates(k, text)`, for any form `k`, satisfies `c.to_string() == text`, and so does the value obtained from `c` by replacing a `Local` offset with `Zulu(Unwritten)` or with `Fixed(m, Unwritten)` for any `m`;
2. if `parse_as(F, text) = Some(v)`, then `v.to_string() == text` and `v.lexical_form() == Some(F)`.

Hence `parse_display(F, text)` is true exactly when `parse_as(F, text)` is `Some`.

### Outside the domain

- When no standard parse of `text` has the descriptor `F`, or more than one does, `parse_as(F, text)` is `None` and `parse_display(F, text)` is false; production `Temporal::parse_as` returns `None` in the same cases.
- An offset text whose four-byte body has a multi-byte character across byte $2$, such as `+aé1`, is refused: `body.get(..2)` returns `None` there, so `parse_offset` (production `parse_written_offset`) returns `None`, the cut contributes no candidate, and the text is refused like any other unaccepted text. Every input thus ends in a value or in `None`; neither reader panics.

### Definitions used

- `parse_offset`, `parse_year`, `parse_date_body`, `parse_seconds`, `parse_time_body`, `splits` and `parse_candidates` as defined in the reference module `temporal`.
- `Display` for `Offset`, `write_date`, `write_time` and `Display` for `Temporal`, as defined there. For an integer $n \lt 100$, `{n:02}` is the unique two-character decimal string with value $n$.
- `digits_n(s, 2) = Some(n)` holds exactly when `s` is two ASCII digits spelling $n$, so `{n:02}` is `s` in that case.
- `parse_as(F, text)`: the infinity branch when `F.infinity` is `Some`; otherwise the candidates of `parse_candidates(F.kind, text)`, each with a `Local` offset replaced by `F.offset` when `F.offset` is an unwritten offset, filtered by `lexical_form() == Some(F)`, returned only when exactly one survives.

### Proof

1. Offset lemma: `parse_offset(s) = Some(o)` implies `o.to_string() == s`. The cases of `parse_offset` are these. (i) `""`, `"Z"`, `"z"` give `Local`, `Zulu(Upper)`, `Zulu(Lower)`, displayed as `""`, `"Z"`, `"z"`. (ii) Otherwise `s` is a sign then `body`. With three `:`-pieces $h, m, q$ of two digits each, $h \le 23$ and $m, q \le 59$, the following subcases apply. When $q = 0$ and $60h + m = 0$ with sign `-`, the value is `NegZero(ExtendedSeconds)`, displayed `-00:00:00`, which is `s` because two digits spelling $0$ are `00`. When $q = 0$ otherwise, the value is `Fixed(±(60h+m), ExtendedSeconds)`, whose display writes the sign `-` exactly when the minutes are negative (that is, sign `-` and $60h + m \gt 0$), then $h$ and $m$ recovered as the quotient and remainder of $60h + m$ by $60$ (valid as $m \le 59$), then `:00`. When $q \ne 0$, the value is `FixedSeconds(±(3600h + 60m + q))`, nonzero, whose display writes the same sign and recovers $h, m, q$ as $|x|/3600$, $|x| \bmod 3600 / 60$ and $|x| \bmod 60$. With two pieces, the result is `Extended`, displayed `{sign}{h:02}:{m:02}` (or `-00:00` for `NegZero(Extended)`). Otherwise, a body of four bytes whose halves `body.get(..2)` and `body.get(2..)` are both `Some` and two digits each, that is a body of four digits, gives `Basic`, displayed `{sign}{h:02}{m:02}`. Otherwise, two digits give `HourOnly` with $m = 0$, displayed `{sign}{h:02}`, the minutes being $60h$. In every numeric case the written sign `+` with zero minutes gives `Fixed(0, form)`, displayed with `+` because $0$ is not negative.
2. Year lemma: `parse_year(s) = Some(Y)` implies that `write_date` writes `s` for the year `Y`. `s` is an optional `-` and a digit string `body` of length $4$, or of length above $4$ with a nonzero first digit; $|Y.\text{value}|$ is the number `body` spells and `Y.width` is its length. With length $4$, `{:04}` reproduces `body`; with a nonzero first digit the number has exactly `body.len()` digits and `{:0w$}` reproduces `body`. `write_date` writes `-` when the value is negative or `negative_zero` is set: with the sign written, the value is negative when the magnitude is positive and `negative_zero` is set when it is zero; without it, the value is nonnegative and `negative_zero` is false.
3. Date lemma: `parse_date_body(s) = Some(d)` implies `write_date(d) == s`. The cases: `---` then two digits gives `(None, None, Some(day))`, written `---{day:02}`; `--` then `rest` with a `-` gives month and day from the two sides of the first `-`, written `--{m:02}-{day:02}`; `--` then `rest` without `-` gives `(None, Some(m), None)`, written `--{m:02}`; otherwise `s` is an optional `-` and `body`, and `body.splitn(3, '-')` yields the year part, then possibly the month part, then possibly the day part, so a day is present only with a month, and `write_date` writes the year (step 2), then `-{m:02}` and `-{day:02}` for the parts present, which is `s`. The final `valid_date` check does not change `d`.
4. Seconds lemma: `parse_seconds(r) = Some((q, f))` implies that `{q:02}` followed by `.f` when `f` is nonempty equals `r`. Without a `.`, `f` is empty and `r` is two digits; with a `.`, the part after it is nonempty, all digits, and equal to `f`.
5. Time lemma: `parse_time_body(s) = Some(t)` implies `write_time(t) == s`. The cases: `--` then seconds gives `(None, None, Some(q))`, written `--` and step 4; `-` then `m:rest` gives `(None, Some(m), Some(q))`, written `-{m:02}:` and step 4; `-` then two digits gives `(None, Some(m), None)`, written `-{m:02}`; otherwise `s.splitn(3, ':')` gives an hour, possibly a minute, and possibly seconds, a later part existing only after an earlier one, and `write_time` writes `{h:02}`, `{h:02}:{m:02}` or `{h:02}:{m:02}:` with step 4 respectively. The range filter does not change `t`.
6. Clause 1 for the candidates. If `text` is `infinity` or `-infinity`, the only candidate for `Date` or `DateTime` is an infinity, whose display is that spelling. There is no candidate for `Time`, so the clause holds vacuously in that case. Otherwise each candidate comes from one cut of `splits`, with body `text[..cut]` and offset `text[cut..]`. For the date form the display is `write_date(d)` then the offset display, which by steps 3 and 1 is `text[..cut]` then `text[cut..]`. The time form is the same with step 5. For the date-time form, `at` is the first byte of `T`, `t` or space in the body; these are one-byte characters, so the body is `body[..at]`, the separator byte and `body[at+1..]`, and the display writes the date (step 3), the separator character recorded from that byte, the time (step 5) and the offset (step 1).
7. Clause 1 for the substitution. The displays of `Local`, `Zulu(Unwritten)` and `Fixed(m, Unwritten)` are all empty (the first two by the first arm of `Display for Offset`, the third because `numeric` writes nothing for `OffsetForm::Unwritten`), and the offset is the last thing `Display for Temporal` writes, so replacing `Local` by either unwritten offset leaves the display unchanged.
8. Clause 2, infinity branch. `parse_as` returns a value only when `text` equals the spelling of `F.infinity`, and that value is an infinity of the same sign, whose display is that spelling; the closing filter requires `lexical_form() == Some(F)`.
9. Clause 2, finite branch. The returned value is a candidate of `parse_candidates(F.kind, text)`, possibly with its offset replaced as in step 7, that passed the filter `lexical_form() == Some(F)`. By steps 6 and 7 its display is `text`. The equivalence for `parse_display` follows from its definition `parse_as(F, text).is_some_and(|v| v.to_string() == text)` and clause 2.

### Tests

- Differential test: `sql_temporal_forms` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-16"></a>

## Temporal display parses to the same value

Used at [Temporal display parses to the same value](https://panproto.dev/book/correctness/values/temporals.html#L-values-16).

### Statement

For every value `v: Temporal` with `v.well_formed()`, `v.lexical_form()` is `Some(F)` for a descriptor `F`, and `parse_as(F, &v.to_string()) == Some(v)`. Hence `display_parse(v)` is true for every well-formed `v`, including reduced, front-truncated and infinite values and values with an unwritten offset.

### Outside the domain

- A value with `well_formed()` false has `lexical_form() = None`, so `display_parse` is false for it; production `Temporal::lexical_form` likewise returns `None`, and production deserialization refuses such a value with the error "a noncanonical temporal representation".
- No well-formed value is refused: the statement covers every value of the carrier.

### Definitions used

- `well_formed`, `form`, `lexical_form`, `parse_offset`, `parse_year`, `parse_date_body`, `parse_seconds`, `parse_time_body`, `splits`, `parse_candidates`, `parse_as`, `Display` for `Offset`, `write_date`, `write_time` and `Display` for `Temporal`, as defined in the reference module `temporal`.
- An unwritten offset: `Zulu(Unwritten)` or `Fixed(m, Unwritten)`; every other offset is written. By `well_formed`, `NegZero(Unwritten)` is not admitted.
- The written offset text of `v`: `v.offset.to_string()` when the offset is written, and the empty string otherwise.
- Clause 1 of [Exact temporal parsing preserves the accepted lexeme](#P-values-15): every candidate of `parse_candidates(k, text)`, with or without a `Local` offset replaced by an unwritten one, displays as `text`.

### Proof

1. `lexical_form` is `Some`. For a well-formed `v`, `form()` is `Some`: an infinity returns its form, and a finite well-formed value has a date or a time, since `well_formed` returns false when `form()` is `None`. `lexical_form` thus returns `Some(F)` with `F.kind = v.form()`, the date and time shapes and separator of `v`, `F.offset = v.offset` and `F.infinity` the sign of `v`'s infinity, if any. Let `text = v.to_string()`.
2. Infinite `v`. Then `text` is `infinity` or `-infinity`, the spelling of `F.infinity`, so `parse_as` takes its infinity branch and builds `Temporal::infinite(sign, F.kind, F.offset)`. `F.kind` is not `Time` because `well_formed` excludes a time infinity, so the result has no date, time or separator, the offset of `v` and the infinity `(sign, F.kind)`; by `well_formed` this is `v`. Its descriptor is `F`, so the filter keeps it and the result is `Some(v)`.
3. Finite `v`: `text` is not an infinity spelling, because every admitted finite shape writes at least one two-digit field, so `parse_candidates(F.kind, text)` takes the branch of the form `F.kind`.
4. Offset inverse: for every written offset `o` admitted by `well_formed`, `parse_offset(o.to_string()) = Some(o)`. Cases: `Local` gives `""` and back. `Zulu(Upper)` and `Zulu(Lower)` give `Z` and `z` and back. `Fixed(m, Extended)` gives the sign (`-` exactly when $m \lt 0$), then $|m|/60$ and $|m| \bmod 60$ as two digits each, which are at most $23$ and $59$ because $|m| \lt 1440$; `parse_offset` reads two pieces and returns `Fixed(m, Extended)`, the sign `+` with $m = 0$ giving `Fixed(0, Extended)`. `Fixed(m, Basic)` is the same without `:`, read through the four-digit branch. `Fixed(m, HourOnly)` writes only the hour, and `well_formed` requires $m \bmod 60 = 0$, so the hour-only branch returns minutes $60 \cdot |m|/60 = |m|$ with the sign. `Fixed(m, ExtendedSeconds)` writes `:00` as a third piece, read back with $q = 0$ as `Fixed(m, ExtendedSeconds)`. `FixedSeconds(x)` with $|x| \lt 86400$ and $x \bmod 60 \ne 0$ writes three pieces whose last is nonzero, read back as `FixedSeconds(x)`. `NegZero(f)` for each admitted form writes `-00:00`, `-0000`, `-00` or `-00:00:00`, read back as `NegZero` of the same form.
5. Date inverse: for the date part `d` of a well-formed value, `parse_date_body(write_date(d)) = Some(d)`. `well_formed` admits six shapes. `(false, false, true)` is written `---DD` and read by the first branch; `(false, true, false)` as `--MM`, read by the second branch without a `-` in the rest; `(false, true, true)` as `--MM-DD`, read by the second branch with the split at the first `-`. A shape with a year writes an optional `-` and then digits, so it never starts with `--` and reaches the third branch; the year digits have length `width`, which `well_formed` fixes at the maximum of $4$ and the number of digits of $|y|$, so the length is $4$ or the first digit is nonzero, and `parse_year` returns the same value, `negative_zero` (the `-` is written exactly when the value is negative or `negative_zero` is set, and `well_formed` sets `negative_zero` only on year $0$) and width. The month and day, in $1..12$ and $1..31$, are written as two digits and read back, and `valid_date` holds by `well_formed`.
6. Time inverse: for the time part `t` of a well-formed value, `parse_time_body(write_time(t)) = Some(t)`. The six admitted shapes are written `HH`, `HH:MM`, `HH:MM:SS`, `-MM:SS`, `-MM` and `--SS`, the shapes with a second followed by `.` and the fraction when it is nonempty (`well_formed` forbids a fraction without a second and requires its bytes to be digits). Each is read back by the corresponding branch of `parse_time_body`, the seconds through `parse_seconds`, and the range check holds because `well_formed` bounds the hour by $23$, the minute by $59$ and the second by $60$.
7. Existence. Let `cut` be `text.len()` minus the length of the written offset text of `v`. Then `text[cut..]` is that text, which `parse_offset` reads as `v.offset` by step 4 when the offset is written, and as `Local` when it is unwritten (the empty string). The body `text[..cut]` is the display of the date, separator and time of `v`. For the date and time forms, steps 5 and 6 read the fields back. For the date-time form, neither the date nor the time display contains `T`, `t` or a space, so the first such byte is the separator, and steps 5 and 6 read both sides; the time has an hour and the date is full or day-only by `well_formed`, so the closure returns them. The candidate at `cut` thus equals `v`, except that an unwritten offset of `v` appears as `Local`, which `parse_as` replaces by `F.offset = v.offset`. Its descriptor is `F`, so it survives the filter.
8. Uniqueness of the survivor. Let `c` survive. Then `lexical_form(c) = Some(F)`, so `c` is well formed with the shapes, separator, offset and infinity of `v`, and by clause 1 of [L-values-15](#P-values-15) `c.to_string() == text`. The offset of `c` equals that of `v`, so both displays end with the same offset text, and the remaining prefixes are equal. For the date-time form the separator character is the first occurrence of that character in the prefix, as in step 7, so the date displays agree and the time displays agree. Given the shape, a well-formed date display determines its fields: without a year it is `---DD`, `--MM` or `--MM-DD`, two-digit fields at fixed positions; with a year, each present month or day takes three final characters `-NN`, and the rest is the year, whose sign is the first character and whose digits give the magnitude and the width. A well-formed time display likewise determines its fields: each present field is two digits at a position fixed by the shape, and the fraction is what follows the `.`, empty when there is none. Hence `c = v`.
9. One survivor. `parse_offset` never returns an unwritten offset, and `parse_as` substitutes only a `Local` offset, so a survivor's cut is `text.len()` when `F.offset` is unwritten, and `text.len()` minus the length of `F.offset.to_string()` otherwise. In both cases the cut is the one of step 7, and `splits` produces at most one candidate per cut. Thus exactly one value survives, `matches.next().is_none()` holds after it, and `parse_as(F, text) = Some(v)`.

### Tests

- Differential test: `sql_temporal_forms` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-17"></a>

## Temporal comparison reverses with its arguments

Used at [Temporal comparison reverses with its arguments](https://panproto.dev/book/correctness/values/temporals.html#L-values-17).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`. For all $a, b \in \mathcal T$:

1. `comparable(a, b) == comparable(b, a)`;
2. `cmp_chronological(b, a) == cmp_chronological(a, b).map(Ordering::reverse)`.

Thus `cmp_chronological(a, b)` is `None` exactly when `cmp_chronological(b, a)` is `None`, and when the two values are comparable their comparison reverses with the arguments.

### Outside the domain

- An incomparable pair is refused with `None` in both orders, by clause 1; production `Temporal::cmp_chronological` refuses the same pairs.
- A value with `well_formed()` false is outside the carrier; it can be built only by assigning public fields, `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it with the error "a noncanonical temporal representation".

### Definitions used

- `comparable(a, b)`: false when `a.offset.is_zoned() != b.offset.is_zoned()`; otherwise, when either value is an infinity, `a.form() == b.form()`; otherwise `a.shape() == b.shape()` and, when `a` is truncated, `a.offset.minutes() == b.offset.minutes()`.
- `cmp_chronological`, `order_key`, `cmp_fraction`, `shape`, `form` and `is_truncated` as defined in the reference module `temporal`. A finite value is truncated when it has a date without a year, or no date and a time without an hour.
- `Ordering::reverse` maps `Less` to `Greater`, `Greater` to `Less` and `Equal` to itself; it is an involution and sends `Equal` and only `Equal` to `Equal`.
- `p.then_with(f)` is `p` when `p` is not `Equal`, and `f()` otherwise.
- The order of `TemporalInfinity` is the derived one, `Negative < Positive`. The order of `String` and of `Vec<i128>` is lexicographic: at the first index where the two sequences differ, the elements decide (bytes, respectively integers, by size); if there is no such index, the shorter is less, and sequences of equal length are equal.
- Clause 2 of [Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields](#P-values-12): on comparable pairs the result is never `None`.

### Proof

1. Clause 1, case analysis on the three branches of `comparable`. (i) The zoning test compares `a.offset.is_zoned()` with `b.offset.is_zoned()` by equality, which is symmetric. (ii) When the zonings agree and either value is an infinity, the condition "either is an infinity" and the result `a.form() == b.form()` are both symmetric. (iii) When both are finite, the shape test is symmetric. If the shapes agree, then `a.is_truncated() == b.is_truncated()`, because for a finite value `is_truncated` reads only whether a date is present, whether it has a year and whether the hour is present, all of which are recorded in the shape; so the last conjunct is `!t || μ(a) == μ(b)` for a common truth value `t`, with $\mu$ for `offset.minutes()`, which is symmetric. If the shapes differ, both orders give false.
2. Two identities. (a) For each of the three orders above, `y.cmp(x) == x.cmp(y).reverse()`: for `TemporalInfinity` and for integers this is the definition of a total order read in both directions; for sequences, the first differing index is the same in both orders and the element comparison there reverses, and when there is none, the shorter sequence is the same one in both orders, so `Less` and `Greater` exchange and `Equal` stays. (b) `(p.then_with(f)).reverse() == p.reverse().then_with(|| f().reverse())`: if `p` is not `Equal`, the left side is `p.reverse()`, and `p.reverse()` is not `Equal`, so the right side is `p.reverse()` too; if `p` is `Equal`, the left side is `f().reverse()`, and `p.reverse()` is `Equal`, so the right side is `f().reverse()`.
3. Incomparable pairs. By step 1, if `comparable(a, b)` is false then so is `comparable(b, a)`, and `cmp_chronological` returns `None` in both orders; `None.map(reverse)` is `None`, so clause 2 holds.
4. Comparable pairs, both infinities. Both results are `Some`, by clause 2 of [L-values-12](#P-values-12), namely `Some(l.cmp(&r))` and `Some(r.cmp(&l))`, which are reverses by step 2(a).
5. Comparable pairs, exactly one infinity. The arm `(Some((Negative, _)), None) | (None, Some((Positive, _)))` gives `Less` and the arm `(Some((Positive, _)), None) | (None, Some((Negative, _)))` gives `Greater`. Exchanging the arguments sends each alternative of the first arm to an alternative of the second and back: a negative infinity on the left becomes a negative infinity on the right, and a positive infinity on the right becomes a positive infinity on the left. Thus the two results are `Less` and `Greater` in some order, which are reverses.
6. Comparable pairs, both finite. The two results are `ka.cmp(&kb).then_with(|| cmp_fraction(&fa, &fb))` and the same with `a` and `b` exchanged, and `order_key` of a value does not depend on the other argument. By step 2(a), `kb.cmp(&ka) == ka.cmp(&kb).reverse()`. `cmp_fraction(fb, fa)` pads both strings to the same length $\max(|fa|, |fb|)$ as `cmp_fraction(fa, fb)` does and compares the same two padded strings in the other order, so by step 2(a) it is `cmp_fraction(fa, fb).reverse()`. By step 2(b), the whole result is the reverse.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-18"></a>

## Each temporal comparability class is a total preorder

Used at [Each temporal comparability class is a total preorder](https://panproto.dev/book/correctness/values/temporals.html#L-values-18).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`. Comparability is not transitive: two truncated dates of one shape whose offsets differ in minutes are incomparable, yet each is comparable with every date infinity of their zoning. The order is thus stated on comparability classes (defined below), each a finite comparability class together with every infinity that applies to it. For each comparability class $K$:

1. every pair $a, b \in K$ satisfies `comparable(a, b)`, so `cmp_chronological(a, b)` is `Some`;
2. the relation $a \preceq b$, defined as `cmp_chronological(a, b)` $`\in \{`$`Some(Less)`, `Some(Equal)`$`\}`$, is a total preorder on $K$: reflexive, transitive and total;
3. `cmp_chronological(a, b) == Some(Equal)` exactly when $a \preceq b$ and $b \preceq a$, and `cmp_chronological(a, b) == Some(Less)` exactly when $a \preceq b$ and not $b \preceq a$.

In addition: (4) every comparable pair $a, b \in \mathcal T$ lies in a common class; and (5) the order is coherent across classes: if two classes share elements $a, b$, they compare $a$ and $b$ the same way, since the comparison is `cmp_chronological(a, b)` in both. Because a truncated class is fixed by offset minutes, `--50+00:00:30` and `--50Z` (offset seconds $30$ and $0$, minutes $0$ and $0$) lie in one class and compare `Equal`.

### Outside the domain

- Two values in no common class are incomparable by clause 4, and `cmp_chronological` refuses them with `None` in both orders ([Temporal comparison reverses with its arguments](#P-values-17)).
- A value with `well_formed()` false is outside the carrier; it can be built only by assigning public fields, `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it with the error "a noncanonical temporal representation".

### Definitions used

- `comparable(a, b)`: false when the zonings differ; otherwise, when either value is an infinity, `a.form() == b.form()`; otherwise `a.shape() == b.shape()` and, when `a` is truncated, `a.offset.minutes() == b.offset.minutes()`. `cmp_chronological`, `shape`, `form`, `is_truncated`, `Offset::is_zoned` and `Offset::minutes` as defined in the reference module `temporal`; `minutes` is `None` for `Local`, and for `FixedSeconds(x)` it is `x / 60` rounded toward zero. A finite shape is truncated when it has a date without a year, or no date and a time without an hour.
- Finite comparability class. For the shape `sh` of a well-formed finite value, a zoning $`z \in \{\text{local}, \text{zoned}\}`$ and a minute value $m$, which is `None` when $z$ is local and an integer when $z$ is zoned, $C(sh, z, m)$ is the set of finite $v \in \mathcal T$ with `v.shape() == sh`, `v.offset.is_zoned()` equal to $z$ and, when `sh` is truncated, `v.offset.minutes() == m`. When `sh` is not truncated, the condition on $m$ is dropped, so $C(sh, z, m)$ is the same set for every admissible $m$.
- Comparability class: $K(sh, z, m) = C(sh, z, m) \cup J(\text{form of } sh, z)$, where $J(k, z)$ is the set of infinities $u \in \mathcal T$ with `u.form() == k` and zoning $z$ (empty when $k$ is `Time`, since `well_formed` excludes a time infinity). The infinities of $J(k, z)$ apply to every finite class of form $k$ and zoning $z$.
- The chronological key $\kappa$ and its lexicographic order, from clause 2 of [Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields](#P-values-12): `cmp_chronological(a, b) = Some(ord(κ(a), κ(b)))` whenever `comparable(a, b)` holds.
- A total preorder on a set: a reflexive, transitive relation under which every two elements are related in at least one direction.

### Proof

1. Clause 1. Let $a, b \in K = K(sh, z, m)$. Both have zoning $z$, so the zoning test passes. If either is an infinity, `comparable` compares forms, and every member of $K$ has the form of `sh` (a finite member through its shape, an infinity by the definition of $J$), so it holds. If both are finite, both have shape `sh`; if `sh` is truncated, both have offset minutes $m$, so the last conjunct holds; otherwise it holds outright. By clause 2 of [L-values-12](#P-values-12) the result is `Some`.
2. By clause 1 and clause 2 of [L-values-12](#P-values-12), on $K$ the comparator is $a, b \mapsto$ `Some(ord(κ(a), κ(b)))`.
3. The key order is a total order on keys. Its first components are the integers $0$, $1$, $2$; keys with first component $0$ (or $2$) are all equal; keys with first component $1$ are triples whose second component is a tuple of integers ordered lexicographically, which is a total order, and whose third component is a rational number ordered by size. A lexicographic combination of total orders is a total order: two keys are equal exactly when all compared components are equal, and the first differing component decides, so reflexivity, antisymmetry, totality and transitivity follow componentwise.
4. Clause 2. By step 2, $a \preceq b$ holds exactly when $\kappa(a) \le \kappa(b)$. Reflexivity: $\kappa(a) \le \kappa(a)$. Totality: one of $\kappa(a) \le \kappa(b)$, $\kappa(b) \le \kappa(a)$ holds by step 3. Transitivity: $\kappa(a) \le \kappa(b) \le \kappa(c)$ gives $\kappa(a) \le \kappa(c)$.
5. Clause 3. By step 2, the result is `Some(Equal)` exactly when $\kappa(a) = \kappa(b)$, which in a total order is $\kappa(a) \le \kappa(b)$ and $\kappa(b) \le \kappa(a)$; it is `Some(Less)` exactly when $\kappa(a) \lt \kappa(b)$, which is $\kappa(a) \le \kappa(b)$ and not $\kappa(b) \le \kappa(a)$.
6. Clause 4, every case of a comparable pair with common zoning $z$; let $m_z$ be `None` when $z$ is local and $0$ when $z$ is zoned. Both finite: they share the shape `sh`, and when `sh` is truncated they share the offset minutes $m$, which is `None` exactly when $z$ is local; both lie in $C(sh, z, m)$, taking $m = m_z$ when `sh` is not truncated. One infinity $u$ and one finite $w$: the forms agree, so $u \in J(\text{form of } w, z)$ and both lie in $K(\text{shape of } w, z, \mu(w))$, where $\mu(w)$ is `None` exactly when $z$ is local. Both infinities: they share a form $k$, which is `Date` or `DateTime` by `well_formed`; take for `sh` the shape of a full date, respectively of a full date with a time with an hour, which is not truncated, and both lie in $J(k, z) \subseteq K(sh, z, m_z)$.
7. Clause 5 holds because membership in a class does not enter the definition of `cmp_chronological`. For the examples, `--50+00:00:30` has offset `FixedSeconds(30)`, whose minutes are $30 / 60 = 0$ rounded toward zero, and `--50Z` has minutes $0$; both are zoned time-only values of the shape with only a second, so both lie in $C(sh, \text{zoned}, 0)$, and their keys are $(1, (50), 0)$, so the comparison is `Equal` by step 2. The truncated dates `--04-12+02:00` and `--04-12Z` have minutes $120$ and $0$, so they are incomparable and lie in the distinct classes $K(sh, \text{zoned}, 120)$ and $K(sh, \text{zoned}, 0)$, both of which contain every zoned date infinity, comparable with each of them by step 1.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
- Differential test: `sql_temporal_forms` in `panproto-expr::reduced_temporals`

<a id="P-values-19"></a>

## Chronological equality ignores written temporal form

Used at [Chronological equality ignores written temporal form](https://panproto.dev/book/correctness/values/temporals.html#L-values-19).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`, and call $a, b \in \mathcal T$ written-form variants, $a \approx b$, when they agree on everything but how they are written (definition below). For all $a, b, c \in \mathcal T$ with $a \approx b$:

1. `cmp_chronological(a, c) == cmp_chronological(b, c)` and `cmp_chronological(c, a) == cmp_chronological(c, b)`;
2. `cmp_chronological(a, b) == Some(Equal)`.

Further, $a \approx b$ does not imply $a = b$: two written-form variants differ under `==` whenever they differ in the separator, the case of `Z`, the written form of an offset of equal seconds, the sign written on year zero, or trailing zeros of the fraction (explicit pairs in step 6). Conversely, chronological equality is wider than written-form variance: values with different fields that denote one instant also compare `Equal` (step 7).

### Outside the domain

- A value with `well_formed()` false is outside the carrier; it can be built only by assigning public fields, `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it.
- Values that are not written-form variants are outside the hypothesis; their comparison is described by [Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields](#P-values-12), and an incomparable pair is refused with `None`.

### Definitions used

- `comparable(a, b)`: false when exactly one of the two is local; otherwise, when either is an infinity, `a.form() == b.form()`; otherwise `a.shape() == b.shape()` and, when `a` is truncated, `a.offset.minutes() == b.offset.minutes()`. `cmp_chronological`, `order_key`, `shape`, `form`, `is_truncated`, `Offset::is_zoned`, `Offset::seconds` and `Offset::minutes` as defined in the reference module `temporal`.
- $\mathrm{val}(x)$ for a digit string $x = d_1 \cdots d_n$: $\sum_i d_i 10^{-i}$, and $0$ for the empty string.
- Written-form variants: $a \approx b$ when (i) `a.infinity == b.infinity`; (ii) `a.shape() == b.shape()`; (iii) `a.offset.is_zoned() == b.offset.is_zoned()` and `a.offset.seconds() == b.offset.seconds()`; (iv) the present year values, months, days, hours, minutes and seconds are equal; (v) the fractions $f_a$, $f_b$ (empty without a time) satisfy $\mathrm{val}(f_a) = \mathrm{val}(f_b)$. The separator, the case of `Z`, the `OffsetForm`, the choice among `Zulu`, `Fixed(0, _)` and `NegZero(_)` for a zero offset, the `negative_zero` flag and trailing zeros of the fraction are left free.
- The chronological key $\kappa$ and clause 2 of [Finite temporals with a year or an hour follow chronological order, and truncated ones follow their written fields](#P-values-12): `cmp_chronological(x, y) = Some(ord(κ(x), κ(y)))` when `comparable(x, y)`, and `None` otherwise by its clause 1.

### Proof

1. For a zoned offset, `minutes()` is the quotient of `seconds()` by $60$ rounded toward zero: `Zulu(_)` and `NegZero(_)` give $0$ and $0$; `Fixed(m, _)` gives $60m$ and $m$; `FixedSeconds(x)` gives $x$ and `x / 60` in `i64`, which rounds toward zero. A local offset gives `None` for both. Hence condition (iii) gives `a.offset.is_zoned() == b.offset.is_zoned()` and `a.offset.minutes() == b.offset.minutes()`, the only offset quantities `comparable` reads.
2. Condition (ii), together with (i), gives `a.form() == b.form()` and `a.is_truncated() == b.is_truncated()`: `form` depends only on the infinity and on the presence of the date and time, and `is_truncated` only on the infinity and the presence of the date, its year and the hour.
3. `comparable(a, c) == comparable(b, c)`: its branches read from the first argument only the zoning and the offset minutes (step 1), whether it is an infinity (i), its form or shape ((ii) and step 2) and its truncation (step 2), which agree. `comparable(c, a) == comparable(c, b)` for the same reasons, since from the second argument it reads the zoning, whether it is an infinity, the form or shape and the offset minutes.
4. $\kappa(a) = \kappa(b)$. If both are infinities, (i) gives the same sign and so the same key. If both are finite, step 2 puts them in the same branch of `order_key`. In the truncated branch the key is the tuple of present fields, equal by (ii) and (iv). In the other branch the key is $I = 2(86400N + 3600h + 60m + \min(s, 59) - \sigma_0) + [s = 60]$, where $N$ depends on the year value, month and day, and $\sigma_0$ is `seconds()` or $0$ for a local value; all are equal by (iii) and (iv), and `negative_zero` and the year width do not enter. The third key component is $\mathrm{val}$ of the fraction, equal by (v).
5. Clauses 1 and 2. By step 3, `cmp_chronological(a, c)` and `cmp_chronological(b, c)` are both `None`, or both are `Some` of a comparison of keys, which agree by step 4; the same holds with the arguments exchanged. For clause 2, `comparable(a, b)` holds: the zonings agree, the forms (when an infinity is involved) or shapes agree, and the offset minutes agree by step 1. Then the result is `Some(ord(κ(a), κ(b))) = Some(Equal)` by step 4.
6. Distinct variants. Each of the following pairs consists of well-formed values satisfying (i) to (v) and differing in one field, hence unequal under the derived `==`: the date-times `2024-01-02T03:04:05Z` and `2024-01-02t03:04:05Z` (separator); `…Z` and `…z` (case of `Z`); `…Z`, `…+00:00`, `…-00:00`, `…+0000`, `…+00`, `…+00:00:00` and the same date-time with offset `Zulu(Unwritten)` (zero offsets of seconds $0$, all zoned); `…+05:30` and `…+0530` (`Fixed(330, Extended)` and `Fixed(330, Basic)`); the dates `-0000` and `0000` (`negative_zero` on year $0$, both of value $0$ and width $4$); the times `12:00:00.1` and `12:00:00.10` ($\mathrm{val} = 1/10$ for both). By clause 2 each pair compares `Equal`.
7. Equality wider than variance. The values $p$ = `2024-01-02T08:34:05+05:30` and $q$ = `2024-01-02T03:04:05Z` differ in hour, minute and offset seconds, so they are not variants. Both are finite, non-truncated, zoned, of one shape, so `comparable(p, q)` holds, and with $N$ the day number of 2024-01-02, $I(p) = 2(86400N + 28800 + 2040 + 5 - 19800) = 2(86400N + 11045)$ and $I(q) = 2(86400N + 10800 + 240 + 5) = 2(86400N + 11045)$, with empty fractions; by [L-values-12](#P-values-12) the result is `Some(Equal)`.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-20"></a>

## Complete temporals are ordered by instant and then by fraction

Used at [Complete temporals are ordered by instant and then by fraction](https://panproto.dev/book/correctness/values/temporals.html#L-values-20).

### Statement

A value is complete when `is_complete()` holds: it is finite, a date that is present has a year, a month and a day, and a time that is present has an hour, a minute and a second. Let $a$ and $b$ be well-formed and complete.

1. `cmp_chronological(a, b)` is `None` exactly when the forms of $a$ and $b$ differ or exactly one of them is local, and otherwise it is `Some` of the lexicographic comparison of $(I(a), \mathrm{val}(f_a))$ with $(I(b), \mathrm{val}(f_b))$.
2. (leap seconds) Let $a$ have second $60$. If $b$ agrees with $a$ in every field and in its offset except that its second is $59$, then `cmp_chronological(b, a) = Some(Less)`. If $b$ is comparable with $a$ and its whole-second instant is the first second of the minute after the minute of $a$, that is $U(b) = U(a) + 1$, then `cmp_chronological(a, b) = Some(Less)`. Both hold whatever the two fractions.

### Outside the domain

- Values that are not complete (reduced, truncated or infinite) are ordered by [L-values-12](#P-values-12).
- A value with `well_formed()` false is outside the temporal carrier: `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it.
- The refusal is `None`, returned in both orders exactly when the forms differ or exactly one value is local.

### Definitions used

- `well_formed`, `is_complete`, `form`, `shape`, `is_truncated` and `comparable` as in the reference module `temporal`.
- $I(v)$, $U(v)$, $\mathrm{val}$ and $f_v$ as in the definitions of [L-values-12](#P-values-12).
- Clauses 1 to 4 of [L-values-12](#P-values-12).

### Proof

1. Clause 1. No complete value is an infinity or truncated: `is_complete` requires `infinity.is_none()`, a date that is present has a year, and a value without a date has a time with an hour. On complete values the shape is determined by the form, because each of the three forms has every field of its parts present. So `comparable(a, b)` reduces to two conditions: both values are local or both are zoned, and their forms are equal; the condition on offset minutes applies only to truncated values. When the values are not comparable, clause 1 of [L-values-12](#P-values-12) gives `None`. When they are, clause 2 of [L-values-12](#P-values-12) gives the comparison of the keys $(1, (I(a)), \mathrm{val}(f_a))$ and $(1, (I(b)), \mathrm{val}(f_b))$, whose first components are equal, and this is the stated comparison.
2. Clause 2. By step 1, $a$ is finite and not truncated, and so is $b$. In the first case $b$ is the value $c$ of clause 4 of [L-values-12](#P-values-12), and in the second case it is the value $b$ of that clause, which gives both results.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-28"></a>

## Epoch counts round-trip through temporals

Used at [Epoch counts round-trip through temporals](https://panproto.dev/book/correctness/values/temporals.html#L-values-28).

### Statement

For every count $c$ (`i128`), unit $u$ (`TimeUnit`) and flag `instant`, let $`d_u \in \{0, 3, 6, 9\}`$ be the number of fraction digits of $u$ and $\tau_u = 10^{d_u}$. Write $S = \lfloor c / \tau_u \rfloor$, $\Delta = \lfloor S / 86400 \rfloor$ (floors toward $-\infty$), $E =$  `day_number(1970, 1, 1)` $= 719528$, and let $Y$ be the unique integer with $B(Y) \le E + \Delta \lt B(Y + 1)$. Then:

1. `from_epoch_count(c, u, instant)` is `Some` exactly when $Y$ lies in the range of `i64` (the count is in range);
2. for every in-range count, `from_epoch_count(c, u, instant) = Some(t)` with `t.well_formed()`, and `to_epoch_count(&t, u, instant) == Some(c)`.

### Outside the domain

- A count whose year $Y$ leaves `i64` is refused with `None` by the reference, and production `Temporal::from_epoch_count` refuses it with `ExactParseError` of reason `FidelityReason::Overflow`.
- Every `i128`, every unit and both flags are otherwise in the domain; there is no other refusal.

### Definitions used

- $B(y)$ for an integer $y$: `days_before_year_wide(y)`, that is $365y + \lceil y/4 \rceil - \lceil y/100 \rceil + \lceil y/400 \rceil$, computed by `div_ceil`; for `i64` years `days_before_year` is the same formula.
- `is_leap`, `month_length`, `day_number`, `date_from_day`, `TimeUnit::digits`, `TimeUnit::ticks`, `from_epoch_count` and `to_epoch_count` as defined in the reference module `temporal`.
- $[P]$ is $1$ when $P$ holds and $0$ otherwise.

### Proof

1. Calendar facts. (a) For integers $y$ and $k \gt 0$, $\lceil (y+1)/k \rceil - \lceil y/k \rceil = [k \mid y]$: with $y = qk + r$, $0 \le r \lt k$, the left ceiling is $q + 1$ because $1 \le r + 1 \le k$, and the right one is $q + [r \gt 0]$. (b) Hence $B(y + 1) - B(y) = 365 + [4 \mid y] - [100 \mid y] + [400 \mid y]$, and the bracket sum is `is_leap(y)` as $0$ or $1$ in each of the four cases: $4 \nmid y$ gives $0$; $4 \mid y$, $100 \nmid y$ gives $1$; $100 \mid y$, $400 \nmid y$ gives $0$; $400 \mid y$ gives $1$. Thus $B$ is strictly increasing and $Y$ in the statement is unique. (c) $B(400k) = 146000k + 100k - 4k + k = 146097k$. (d) The twelve values `month_length(y, 1..=12)` sum to $`365 + [\text{is\_leap}(y)]`$.
2. `date_from_day(x)` for an integer $x$. `cycle` is $\lfloor x / 146097 \rfloor$, so by (c) $`B(400\,\text{cycle}) \le x \lt B(400\,\text{cycle} + 400)`$. The first loop starts at $`400\,\text{cycle}`$ and increments `year` while $B(\text{year} + 1) \le x$, so it stops at the unique $Y$ of fact (b), after at most $399$ steps, keeping $B(\text{year}) \le x$; the second loop's condition is then false. The checked operations do not overflow for the counts considered, since $|x| \lt 2^{111}$ gives $|Y| \lt 2^{103}$. The function returns `None` at `i64::try_from(year)` exactly when $Y$ leaves `i64`. Otherwise `within` $`= x - B(Y) \in [0, 365 + [\text{is\_leap}(Y)])`$, and by (d) the month loop finds the unique $M \in 1..12$ with $`\sum_{k\lt M} \text{month\_length}(Y, k) \le \text{within} \lt \sum_{k \le M} \text{month\_length}(Y, k)`$ and returns $`D = \text{within} - \sum_{k\lt M} \text{month\_length}(Y, k) + 1 \in [1, \text{month\_length}(Y, M)]`$, so the final `None` is unreachable. Then `day_number(Y, M, D)` $`= B(Y) + \sum_{k\lt M}\text{month\_length}(Y, k) + D - 1 = x`$.
3. Clause 1. In `from_epoch_count`, `seconds` is $S$ and `fraction` is $f = c - \tau_u S \in [0, \tau_u)$; `days` is $\Delta$ and `in_day` is $r = S - 86400\Delta \in [0, 86400)$; `epoch` is $E = B(1970) = 365 \cdot 1970 + 493 - 20 + 5 = 719528$, and $|\Delta| \le 2^{127}/86400 \lt 2^{111}$, so `epoch.checked_add(days)` succeeds. By step 2, `date_from_day(E + Δ)` is `None` exactly when $Y$ leaves `i64`. The remaining conversions succeed: the hour $\lfloor r/3600 \rfloor \le 23$, the minute $\lfloor (r \bmod 3600)/60 \rfloor \le 59$ and the second $r \bmod 60 \le 59$ fit `u8`, and the width $d_u$ fits `usize`.
4. The value. For an in-range count, `t` has the date $(Y, M, D)$ of step 2 with `negative_zero` false and width the maximum of $4$ and the number of digits of $|Y|$, the time with those hour, minute and second, the fraction `{f:0d_u$}` (empty when $d_u = 0$), which has exactly $d_u$ ASCII digits because $f \lt 10^{d_u}$, the separator `Upper`, and the offset `Zulu(Upper)` when `instant` and `Local` otherwise, with no infinity. Every condition of `well_formed` holds: the offset is admitted, the date shape is full and `valid_date` holds by step 2, the width is canonical, the time shape is full with fields in range, the fraction is digits after a second, and a date-time has a full date and an hour.
5. The checks of `to_epoch_count(&t, u, instant)` all pass: date, time and year are present; `negative_zero` is false; the separator is `Upper`; the offset is the one `instant` selects; month, day, hour, minute and second are present; the width is canonical; $1 \le M \le 12$ and $1 \le D \le$ `month_length(Y, M)` by step 2; hour, minute and second are at most $23$, $59$, $59$; the fraction has $d_u$ digits.
6. The count. The fraction parses to $f$ (for $d_u = 0$ the code takes $0$, and then $\tau_u = 1$ gives $f = 0$). By step 2, `day_number(Y, M, D)` $- E = \Delta$. The seconds are $86400\Delta + 3600\lfloor r/3600 \rfloor + 60\lfloor (r \bmod 3600)/60 \rfloor + r \bmod 60 = 86400\Delta + r = S$, and the result is $\tau_u S + f = c$ by Euclidean division. No checked operation overflows: $|E + \Delta| \lt 366 \cdot 2^{63} + 366 \lt 2^{72}$ because $Y$ is an `i64` year, so $|86400\Delta| \lt 2^{89}$, the seconds are below $2^{90}$ in absolute value, and their product by $\tau_u \le 10^9 \lt 2^{30}$ plus $f \lt 2^{30}$ stays below $2^{121}$. Hence `to_epoch_count(&t, u, instant) == Some(c)`.

### Tests

- Differential test: `an_epoch_count_round_trips` in `panproto-expr::epoch_counts`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`

<a id="P-values-29"></a>

## Canonical epoch temporals round-trip through counts

Used at [Canonical epoch temporals round-trip through counts](https://panproto.dev/book/correctness/values/temporals.html#L-values-29).

### Statement

For every value `t: Temporal` with `t.well_formed()`, every unit $u$ (`TimeUnit`) and flag `instant`: if `to_epoch_count(&t, u, instant) = Some(c)`, then `from_epoch_count(c, u, instant) == Some(t)`.

With [Epoch counts round-trip through temporals](#P-values-28), the image of `from_epoch_count(·, u, instant)` is exactly the set of well-formed `t` with `to_epoch_count(&t, u, instant) ≠ None`, and the two functions are inverse bijections between the in-range counts and that set. In particular every temporal in the image returns to itself through its count.

### Outside the domain

- A well-formed value outside the image (not a date-time with a full date and a full time, another separator than `T`, another offset than `Z` for an instant column or than none for a wall-clock column, a `-0000` year, second $60$, or another number of fraction digits than the unit fixes) is refused by `to_epoch_count` with `None`; production `Temporal::to_epoch_count` returns `None` for the same values.
- A value with `well_formed()` false is outside the carrier. The hypothesis of well-formedness is used: a value built by assigning public fields with a full date-time, separator `T`, offset `Z` and also `infinity = Some((Positive, DateTime))` passes every check of `to_epoch_count`, which does not read `infinity`, yet `from_epoch_count` returns a finite value. Production cannot hold such a value, since its `to_epoch_count` accepts only the `DateTime` variant, and its deserialization refuses ill-formed values.

### Definitions used

- $B(y) = 365y + \lceil y/4 \rceil - \lceil y/100 \rceil + \lceil y/400 \rceil$, computed by `days_before_year` and `days_before_year_wide`; $E =$  `day_number(1970, 1, 1)` $= B(1970) = 719528$.
- `is_leap`, `month_length`, `day_number`, `date_from_day`, `TimeUnit::digits`, `TimeUnit::ticks`, `from_epoch_count`, `to_epoch_count` and `well_formed` as defined in the reference module `temporal`; $d_u$ is the digit count of $u$ and $\tau_u = 10^{d_u}$.
- $[P]$ is $1$ when $P$ holds and $0$ otherwise.

### Proof

1. What the checks give. Since `to_epoch_count` returned `Some`, `t` has a date with year $Y$, month $M$, day $D$, `negative_zero` false and the canonical width, $1 \le M \le 12$ and $1 \le D \le$ `month_length(Y, M)`; a time with hour $h \le 23$, minute $m \le 59$, second $s \le 59$ and a fraction of exactly $d_u$ ASCII digits with value $f \in [0, \tau_u)$; the separator `Upper`; and the offset `Zulu(Upper)` when `instant`, `Local` otherwise. Because `t` is well formed and has a date, it has no infinity (the infinity branch of `well_formed` requires `date.is_none()`). These are all the fields of a `Temporal`.
2. The count. With $\Delta =$  `day_number(Y, M, D)` $- E$ and $r = 3600h + 60m + s \in [0, 86399]$, the function returns $c = \tau_u (86400\Delta + r) + f$.
3. Calendar facts. For integers $y$ and $k \gt 0$, $\lceil (y+1)/k \rceil - \lceil y/k \rceil = [k \mid y]$ (write $y = qk + r'$ with $0 \le r' \lt k$: the left ceiling is $q + 1$ and the right one $q + [r' \gt 0]$). Hence $`B(y+1) - B(y) = 365 + [\text{is\_leap}(y)]`$, checked over the four cases of divisibility by $4$, $100$, $400$, so $B$ is strictly increasing; $B(400k) = 146097k$; and the twelve month lengths of year $y$ sum to $`365 + [\text{is\_leap}(y)]`$.
4. `date_from_day(E + Δ) = Some((Y, M, D))`. Let $x = E + \Delta =$  `day_number(Y, M, D)` $= B(Y) + w$ with $`w = \sum_{k\lt M}\text{month\_length}(Y, k) + D - 1`$; by step 1 and step 3, $`0 \le w \lt 365 + [\text{is\_leap}(Y)]`$, so $B(Y) \le x \lt B(Y + 1)$, and $Y$ is the unique year with this property. `date_from_day` starts at $400\lfloor x/146097 \rfloor$, where $B$ is at most $x$, and its first loop stops at the unique year with $B(\text{year}) \le x \lt B(\text{year} + 1)$, which is $Y$; the second loop does not run, and $Y$ fits `i64` because it is the year of `t`. Its month loop finds the unique month whose cumulative range contains $w$, which is $M$ because $D - 1 \lt$  `month_length(Y, M)`, and returns the day $D$.
5. `from_epoch_count(c, u, instant)`. Since $0 \le f \lt \tau_u$, `seconds` is $86400\Delta + r$ and `fraction` is $f$; since $0 \le r \lt 86400$, `days` is $\Delta$ and `in_day` is $r$. `epoch.checked_add(days)` is $x$, and step 4 gives the date $(Y, M, D)$, written with `negative_zero` false and the width the maximum of $4$ and the digit count of $|Y|$, which is the canonical width of `t` by step 1. The hour is $\lfloor r/3600 \rfloor = h$, the minute $\lfloor (r \bmod 3600)/60 \rfloor = m$ and the second $r \bmod 60 = s$, because $m, s \le 59$. The fraction is `{f:0d_u$}`, the unique string of $d_u$ decimal digits with value $f$, which is the fraction of `t` (empty when $d_u = 0$). The separator is `Upper` and the offset is the one `instant` selects, as in `t`, and there is no infinity. Every field agrees with `t` by step 1, so the result is `Some(t)`.
6. The bijection remark. By [L-values-28](#P-values-28), every `t = from_epoch_count(c, u, instant)` is well formed with `to_epoch_count(&t, u, instant) = Some(c)`; by steps 1 to 5, every well-formed `t` with `to_epoch_count(&t, u, instant) = Some(c)` is `from_epoch_count(c, u, instant)`. The two functions are thus inverse bijections between the in-range counts and that set.

### Tests

- Differential test: `temporal_lexemes_agree_with_the_reference` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_temporal_to_epoch_count_round_trip` in `panproto-expr::reference_values`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
- Differential test: `an_epoch_count_round_trips` in `panproto-expr::epoch_counts`

<a id="P-values-39"></a>

## Unwritten YAML UTC remains a distinct representation

Used at [Unwritten YAML UTC remains a distinct representation](https://panproto.dev/book/correctness/values/temporals.html#L-values-39).

### Statement

Let $\mathcal T$ be the set of values `v: Temporal` with `v.well_formed()`, and let $v \in \mathcal T$ have the offset `Zulu(Unwritten)`, the representation a YAML timestamp without a zone receives. For an offset $o$ write $v[o]$ for $v$ with its offset replaced by $o$. Let $Z_w$ be the set of written zero offsets `Zulu(Upper)`, `Zulu(Lower)`, `Fixed(0, f)` for $`f \in \{`$`Extended`, `Basic`, `HourOnly`, `ExtendedSeconds`$`\}`$ and `NegZero(f)` for the same four forms, and let $`Z_u = \{`$`Fixed(0, Unwritten)`$`\}`$. Every $v[o]$ with $`o \in Z_w \cup Z_u \cup \{`$`Local`$`\}`$ lies in $\mathcal T$, and:

1. (zero offset) for every $o \in Z_w \cup Z_u$ and every $c \in \mathcal T$, `cmp_chronological(v, c) == cmp_chronological(v[o], c)`, `cmp_chronological(c, v) == cmp_chronological(c, v[o])` and `cmp_chronological(v, v[o]) == Some(Equal)`; and $v$ is zoned, so `cmp_chronological(v, v[Local])` and `cmp_chronological(v[Local], v)` are `None`;
2. (the marker) `unwritten_zulu(w)` is true exactly when `w.offset == Zulu(Unwritten)`, so it holds for $v$ and fails for every $v[o]$ above;
3. (equality, descriptor and bytes) for every $w \in \mathcal T$ with $w \ne v$, `canonical_bytes(w) != canonical_bytes(v)`; in particular $v$ differs from every $v[o]$ above under `==`, under `lexical_form` (whose offset component is `v.offset`) and under `canonical_bytes`, and the offset of $v$ is encoded as the bytes `1, 2` of the new layout, never the historical layout;
4. (display) when $v$ is finite, `v.to_string()` differs from the displays of $v[\text{Zulu(Upper)}]$ and $v[\text{Zulu(Lower)}]$, which are `v.to_string()` followed by `Z`, respectively `z`, and likewise from `v[o].to_string()` for every other $o \in Z_w$; and `v.to_string()` equals `v[Local].to_string()` and `v[Fixed(0, Unwritten)].to_string()`. When $v$ is an infinity, $v$ and every $v[o]$ display as the same infinity spelling;
5. (round trip) `parse_as(v.lexical_form().unwrap(), &v.to_string()) == Some(v)`, so the marker survives display followed by parsing under the value's own descriptor, while the same text under the descriptor of $v[\text{Local}]$ reads $v[\text{Local}]$;
6. (no standard reading yields it) no value returned by `parse_candidates`, and so none returned by `parse`, `parse_union` or `parse_any`, has the offset `Zulu(Unwritten)`; `parse_as` returns it only under a descriptor whose offset is `Zulu(Unwritten)`;
7. (dates may carry it) for every well-formed date $d$ (finite or infinite, any date shape), $d[\text{Zulu(Unwritten)}]$ is well formed.

The derived `Hash` of `Temporal` reads the same fields as `==`, so it is consistent with clause 3; distinct values may still share a hash value.

### Outside the domain

- `unwritten_zulu` is total and has no refusal.
- A value with `well_formed()` false is outside the carrier; it can be built only by assigning public fields, `lexical_form` and `canonical_bytes` return `None` for it, and production deserialization refuses it.

### Definitions used

- `unwritten_zulu(v)`: `matches!(v.offset, Offset::Zulu(ZuluCase::Unwritten))`.
- `well_formed`, `cmp_chronological`, `lexical_form`, `parse_offset`, `parse_candidates`, `parse`, `parse_union`, `parse_any`, `parse_as` and `Display` as defined in the reference module `temporal`; `canonical_bytes`, `complete_layout` and `write_offset_form` as defined there and in the module `canonical`.
- Written-form variants $\approx$ and clauses 1 and 2 of [Chronological equality ignores written temporal form](#P-values-19).
- Clause 2 of [Extended temporal forms have distinct canonical bytes](values.md#P-values-21) and the statement of [Temporal display parses to the same value](#P-values-16).

### Proof

1. Admission of the replacements. In `well_formed` the offset enters only through `offset_ok`, which admits `Local` and every `Zulu(_)`, admits `Fixed(0, f)` for every form (the hour-only condition $0 \bmod 60 = 0$ holds), and admits `NegZero(f)` for every form except `Unwritten`. The other conditions do not read the offset, so every listed $v[o]$ is in $\mathcal T$.
2. Clause 1. For $o \in Z_w \cup Z_u$, $v$ and $v[o]$ have the same infinity, shape, fields and fraction, both offsets are zoned, and `seconds()` is $0$ for `Zulu(_)`, `NegZero(_)` and `Fixed(0, _)`. Hence $v \approx v[o]$, and clauses 1 and 2 of [L-values-19](#P-values-19) give the three equalities. `Zulu(Unwritten)` is zoned and `Local` is not, so the zoning test of `comparable` fails in both orders and both results are `None`.
3. Clause 2 is the definition of `unwritten_zulu`; every $v[o]$ listed has an offset other than `Zulu(Unwritten)`.
4. Clause 3. $v \ne v[o]$ because the offsets differ. By clause 2 of [L-values-21](values.md#P-values-21), distinct well-formed values have distinct canonical bytes. `lexical_form` copies the offset into its `offset` field, so the descriptors differ. `complete_layout` returns false for the offset `Zulu(Unwritten)`, so `write_temporal` uses the infinity layout or the new finite layout, both of which end with `write_offset_form`, which writes `Zulu(Unwritten)` as the tag `1` followed by the case byte `2`.
5. Clause 4. `Display for Temporal` writes the offset last. `Display for Offset` writes nothing for `Local` and `Zulu(Unwritten)` (one arm), and nothing for `Fixed(0, Unwritten)` because `numeric` writes nothing for `OffsetForm::Unwritten`; so the three displays are equal. For $o \in Z_w$ it writes, respectively, `Z`, `z`, `+00:00`, `+0000`, `+00`, `+00:00:00`, `-00:00`, `-0000`, `-00` or `-00:00:00`, each nonempty, so for a finite $v$ the display of $v[o]$ is the display of $v$ followed by that text and is longer. For an infinite $v$ every display is the infinity spelling, so the displays of $v$ and $v[o]$ agree, as clause 4 states.
6. Clause 5 is [L-values-16](#P-values-16) applied to $v$ and to $v[\text{Local}]$, both in $\mathcal T$ by step 1, which have the same display by step 5.
7. Clause 6. `parse_offset` returns only `Local`, `Zulu(Upper)`, `Zulu(Lower)`, `Fixed(_, f)` and `NegZero(f)` with written forms $f$, and `FixedSeconds(_)`; the infinity candidates of `parse_candidates` carry `Local`. Thus no candidate has the offset `Zulu(Unwritten)`; `parse` returns the first candidate, and `parse_union` and `parse_any` return a candidate or a refusal. `parse_as` changes a candidate's offset only by replacing `Local` with the descriptor's offset when that offset is unwritten, and its infinity branch uses the descriptor's offset, so a result with offset `Zulu(Unwritten)` requires a descriptor with that offset.
8. Clause 7. By step 1, replacing the offset of a well-formed value by `Zulu(Unwritten)` keeps it well formed; `well_formed` imposes no condition tying a date's offset to its form.

### Tests

- Differential test: `unwritten_offsets_and_infinities_remain_distinct` in `panproto-expr::reduced_temporals`
- Differential test: `randomized_values_differential` in `panproto-expr::reference_values`
