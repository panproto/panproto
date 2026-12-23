# Bytes and expressions

This page covers two topics. First, JSON has no type for bytes, so a document writes them as text. The page says which bytes a text such as `/w==` stands for, and whether another text can stand for the same bytes. Second, a migration may compute a value with an expression. The page says which values an expression can compare, and where it rounds.

Each text form of bytes fixes which texts are accepted, and encoding followed by decoding returns the original bytes. An expression refuses arithmetic on exact values and rounds only where floats take part. Its result depends only on the expression and on the variables that the expression uses.

## A signature and a threshold

Consider a record with a one-byte signature and an identifier that needs more than 53 bits.

```json
{ "signature": "/w==", "id": 9007199254740993 }
```

The text `/w==` is base64 for the single byte `ff`. The text `/w` stands for the same byte without padding, and only some columns accept it. The identifier is $2^{53} + 1$, which is not a 64-bit float. An expression that compares it with a float thus compares a rounded number.

```rust
use panproto_core::expr::{Env, EvalConfig, Literal, eval};
use panproto_core::expr_parser::{parse, tokenize};
use panproto_core::inst::Value;
use panproto_core::inst::value::coerce::{LexClass, Lexeme, coerce};
use panproto_core::schema::{BytesText, ScalarKind, ValueSpec};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let read = |text, form| {
    let spec = ValueSpec::new(ScalarKind::Bytes(form));
    coerce(&Lexeme::new(text, LexClass::Bytes), &spec)
};
assert_eq!(read("/w==", BytesText::Base64Padded)?, Value::Bytes(vec![0xff]));
assert_eq!(read("/w", BytesText::Base64)?, Value::Bytes(vec![0xff]));
assert!(read("/w", BytesText::Base64Padded).is_err());

let run = |source: &str| -> Result<Literal, Box<dyn std::error::Error>> {
    let expr = parse(&tokenize(source)?).map_err(|e| format!("{e:?}"))?;
    Ok(eval(&expr, &Env::new(), &EvalConfig::default())?)
};
assert_eq!(run("9007199254740993 <= 9007199254740992.0")?, Literal::Bool(true));
assert_eq!(run("9007199254740993 == 9007199254740992.0")?, Literal::Bool(false));
# assert_eq!(run("9007199254740993 > 9007199254740992.0")?, Literal::Bool(false));
# assert_eq!(run("9007199254740993 <= parse_decimal \"9007199254740992\"")?, Literal::Bool(false));
# assert_eq!(run("let x = 1 in let f = \\y -> x in let x = 2 in f 0")?, Literal::Int(1));
# assert_eq!(run("1 == 1.0")?, Literal::Bool(false));
# assert_eq!(run("parse_decimal \"1.50\" == parse_decimal \"1.5\"")?, Literal::Bool(false));
# assert_eq!(run("parse_decimal \"1.50\" <= parse_decimal \"1.5\"")?, Literal::Bool(true));
# assert!(format!("{:?}", run("\"a\" / 0")).contains("int|float"));
# assert_eq!(run("map (\\x -> 1 / 0) []")?, Literal::List(vec![]));
# assert!(read("/x==", BytesText::Base64).is_err());
# assert!(read("/w==", BytesText::Base64UrlPadded).is_err());
# Ok(())
# }
```

## Bytes written as text

The type [`BytesText`](https://docs.rs/panproto-schema/latest/panproto_schema/value_kinds/enum.BytesText.html) lists the text forms that a byte column can have. This page covers Latin-1 and base64. [Reading values under a kind](./coercion.md) covers hexadecimal and raw text.

In the Latin-1 form, each byte is the character whose code point is that number. The byte `e9`, for instance, is the character `é`.

<a id="L-values-24"></a>
<a id="L-values-41"></a>
**Latin-1 text and byte strings correspond one to one.** Every byte string has one Latin-1 text, and reading that text gives the byte string back. A text is accepted exactly when all of its characters have code points up to U+00FF. The bytes read from an accepted text, written as Latin-1, give the text back.

The code points from 0 to 255 are the values of one byte, and the text is read character by character. Proofs: [bytes first](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-24), [text first](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-41).

Base64 writes three bytes as four characters. A byte string whose length is not a multiple of three leaves a last group of two or three characters, which is filled with `=` to four. This filling is the *padding*. The last character of such a group also has two or four bits that carry no data. The *canonical encoding* of a byte string has the padding and has zeros in those bits.

| Form | Characters 62 and 63 | Padding when reading |
|---|---|---|
| `Base64` | `+` and `/` | complete or absent |
| `Base64Padded` | `+` and `/` | required |
| `Base64Url` | `-` and `_` | complete or absent |
| `Base64UrlPadded` | `-` and `_` | required |

<a id="L-values-25"></a>
<a id="L-values-26"></a>
<a id="L-values-27"></a>
<a id="L-values-42"></a>
**Base64 reading inverts canonical encoding.** Let the encoding of a byte string be its canonical encoding in the alphabet of the form.

1. All four forms read the encoding of $b$ as $b$.
2. A form with required padding accepts no other text for $b$. Thus two different accepted texts stand for different bytes.
3. The two other forms also read the encoding of $b$ without its padding as $b$.
4. Let $u$ be a text without `=`, whose length in bytes does not leave the remainder 1 when divided by 4. In the forms `Base64` and `Base64Url`, the text $u$ and the text $u$ with its padding completed give the same bytes, or both are refused.

Four characters carry 24 bits, which is three bytes, so complete groups can be decoded one at a time. A reader without required padding first completes the padding and then decodes, which gives items 3 and 4. It refuses a last group whose unused bits are not zero. The accepted text with its padding completed is thus always the canonical encoding, and this gives item 2 when the padding is required. A text whose length leaves the remainder 1 is refused by every form, because one character carries only six bits. Proofs: [item 1](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-42), [item 2](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-25), [item 3](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-26), [item 4](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-27).

For instance, `/x==` is refused, though a lenient decoder would read it as the byte `ff` as well: the last bits of `x` are not zero. The forms with the URL alphabet refuse `+` and `/`. Every refusal has the reason `InvalidEncoding`.

A column of the form `Base64` can receive `/w` and `/w==`, and both give one byte string. The column's value alone does not say which text was read.

## Evaluating an expression

The [expression language](../../reference/expression-language.md#evaluation) has variables, functions, `let`, pattern matching, records, lists and builtin functions. An *environment* $\rho$ is a finite map from names to values. We write $\mathrm{FV}(e)$ for the *free variables* of the expression $e$, that is, the names that $e$ uses and does not bind itself.

Three kinds of value are called *exact*: decimals, integers outside the 64-bit range (`bigint`) and temporal values.

<a id="L-values-14"></a>
**Evaluation is lexically scoped and converts no exact value implicitly.** For every expression $e$ and every environment $\rho$, in the reference model:

1. If every name in $\mathrm{FV}(e)$ has the same value in $\rho$ and $\rho'$ or is bound in neither, then $e$ has the same outcome in both. The body of a function never reads a binding from the place where the function is applied.
2. A name refers to its innermost binding, or to the builtin of that name if it has no binding.
3. A builtin can be applied to its arguments one at a time, with the same outcome as when it receives them together. This holds if evaluation of each argument succeeds.
4. `add`, `sub`, `mul`, `div`, `mod`, negation and `abs` refuse an exact operand with `ExactArithmetic`.
5. The same operations on two integers return the exact result, or `Overflow` if it does not fit 64 bits. Division truncates toward zero. On two floats they return the rounded result. If one operand is a float and the other an integer, the integer first becomes the nearest float. `mod` accepts integers only, and `div` and `mod` refuse a divisor that is zero with `DivisionByZero`.
6. The comparison operators follow the table [below](#comparisons), and `==` compares representations.
7. Parts are evaluated in a fixed order, and the outcome of a failing expression is the first error in that order.
8. `UnboundVariable` cannot occur if every free variable of $e$ is bound in $\rho$ or is the name of a builtin.

An evaluation that does not terminate has no outcome. In that case item 1 says that neither environment gives one.

The proof of item 1 uses induction on the tree of nested evaluations. A function is stored together with the environment in which it was written, and applying it extends that stored environment. Two environments that agree on the free variables of an expression still agree on the free variables of each part, after each binder has added its name. The other items are read from the definition of each operation. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/bytes-and-expressions.md#P-values-14).

For instance, `let x = 1 in let f = \y -> x in let x = 2 in f 0` gives 1. The variable `x` in the function refers to the binding that surrounds the function.

Exact values become floats only through [`decimal_to_float`](../../reference/expression-language.md#builtins), which a program has to call by name and which rounds.

### Comparisons

The operators `<`, `<=`, `>` and `>=` accept the pairs in the following table. The table applies to either order of the operands.

| Operands | Order |
|---|---|
| two integers | by value |
| two floats | IEEE 754 total order: $-0$ is less than $0$; negative NaNs come first and positive NaNs last |
| an integer and a float | the integer becomes the nearest float, and then the total order of floats applies |
| two strings | by their UTF-8 bytes, which is the order of code points |
| two values among integer, `bigint` and finite decimal, at least one of them exact | by the numbers they denote, without rounding |
| two comparable temporal values | [chronological](./temporals.md#the-order) |
| any other pair | refused with `TypeError` |

The third row is the only one that rounds. It explains the example at the start of this page: $9007199254740993$ becomes the float $9007199254740992$, so `<=` is true and `>` is false, though the integer is greater. An integer up to $2^{53}$ in absolute value is not changed by the conversion. A larger integer can be compared with a decimal instead, without rounding, as in `9007199254740993 <= parse_decimal "9007199254740992"`, which is false.

The last row includes a decimal with a float, a temporal value with a number, and an infinite or NaN decimal with anything. It also includes two booleans, two lists and two records.

`==` and `/=` accept any two values that are not functions. Values of different kinds are never equal, so `1 == 1.0` is false. Floats are equal when their bits are equal. Decimals are equal when their digits and exponents are too, so `1.50` and `1.5` are not equal, while `<=` holds between them in both directions. Records are equal when they have the same fields with equal values, in any order.

### Which error is returned

An expression can contain several errors. The next table gives the order in which the parts are evaluated and checked.

| Expression | Order |
|---|---|
| `f a` | `f`, then `a`, then the application |
| `let x = a in b` | `a`, then `b` |
| record or list | its items from left to right |
| `case a of …` | `a`, then the patterns in order, then the body of the first one that matches |
| `add`, `sub`, `mul`, `div` | exact operand, operand types, zero divisor (for `div`), result out of range |
| `mod` | exact operand, operand types, zero divisor |
| `map`, `filter`, `flat_map`, `fold` | number of arguments, the list, the initial value of `fold`, the function, then the items in order |
| other builtin | the arguments from left to right, their number, then the operation |

Two consequences follow. First, `"a" / 0` returns `TypeError`, since the types are checked before the divisor. Second, `map` on an empty list never evaluates its function, so an error in the function does not appear.

## How this is checked

The laws are proved for the [reference model](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), and tests compare the production functions with it. Errors are compared by their meaning, because the two implementations have different error types.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Latin-1 | reference model | Every byte string of up to 2 bytes; every text of up to 2 characters over the 256 accepted characters and 3 others | Byte strings of up to 16 bytes | every change |
| Base64, items 1 and 3 | reference model | Every byte string of up to 3 bytes, in the four forms | Byte strings of up to 16 bytes | every change |
| Base64, item 2 | reference model | Every text of up to 4 characters over the 64 characters of the standard alphabet, `=` and `@` | Texts of up to 12 characters | every change |
| Base64, item 4 | reference model | Every text of 0, 2 or 3 characters over the standard alphabet and `@` | Texts of up to 12 characters | every change |
| Evaluation | reference model | 584 closed expressions, among them the comparisons of every pair of eight operands (integer, float, string, list, null, boolean and two decimals) and integer arithmetic at boundary values; rounding builtins on every widened binary16 value | Closed expressions with integers, lists, `let`, functions, `match` and indexing | every change |

## Limits

The production evaluator limits the number of steps, the depth of recursion and the length of lists. An expression that reaches a limit fails with `StepLimitExceeded`, `DepthExceeded` or `ListLengthExceeded`, and the definition in the reference model has no such limits. The laws describe production only for evaluations that stay below them. [Resource limits](../../reference/resource-limits.md) gives the values.

The comparison with production uses expressions without free variables. For expressions with free variables, item 1 is proved for the reference model only. The enumerated comparisons contain no `bigint` and no temporal value.

If an expression evaluates to a function, the reference model refuses the result with `NotAFunction`, whereas the production `eval` returns the function as a value.

The builtins that read an instance, such as `edge` and `children`, are refused with `NoInstanceContext` by `eval`. Their meaning in an instance is outside this page.

`==` on floats compares bits. Thus $0$ and $-0$ are different, and a NaN is equal to a NaN with the same bits, which differs from the comparison of IEEE 754.
