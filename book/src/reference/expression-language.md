# Expression language

This page lists the syntax, values, builtins, evaluation rules and errors of the panproto expression language, as implemented in [`panproto-expr`](https://docs.rs/panproto-expr/latest/panproto_expr/) and [`panproto-expr-parser`](https://docs.rs/panproto-expr-parser/latest/panproto_expr_parser/). Lens documents use the language for value transforms, and [instance queries](../how-to/query-instances.md) use it for predicates.

`schema expr eval 'EXPRESSION'` evaluates one expression, and `schema expr parse` prints its syntax tree.

## Syntax

The syntax follows Haskell. The parser produces an [`Expr`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.Expr.html).

| Form | Syntax |
|---|---|
| Literal | `42`, `0x1F`, `3.5`, `"text"`, `True`, `False`, `Nothing` |
| Function and application | `\x -> body`, `f x` |
| Binding | `let x = value in body`, `body where x = value` |
| Conditional | `if p then a else b` |
| Match | `case value of { pattern -> body, _ -> other }` |
| Record | `{ name = value, count }`, where `count` abbreviates `count = count` |
| List | `[a, b]`, `[a..b]`, `[f x \| x <- xs, p x]` |
| Access | `record.field`, `node -> edge_kind` |
| Sequence over lists | `do { x <- xs, [f x] }` |
| Comment | `-- to the end of the line` |

Blocks separate their items with commas inside braces, or with line breaks and indentation. A semicolon is a lexical error. The following points differ from Haskell:

- `[a..b]` includes both bounds, and an open range such as `[a..]` is a parse error.
- A string keeps its backslashes, so `"a\nb"` has four characters.
- Exponent notation such as `1e3` is not a number.
- A `let` or `where` binding is visible only in later bindings and in the body, so a function cannot call itself.
- `if` tests for the value `True`. Any other value, including a number, selects the `else` branch.
- `xs[0]` applies `xs` to a list, because the syntax has no list index.

### Operators

Operators in a higher row bind more loosely.

| Operators | Associativity |
|---|---|
| `&`, where `x & f` means `f x` | left |
| `\|\|` | left |
| `&&` | left |
| `==` `/=` `<` `<=` `>` `>=` | right |
| `++` | right |
| `+` `-` | left |
| `*` `/` `%` `div` `mod` | left |
| prefix `-` and `not` | prefix |
| function application | left |
| `.` and `->` | left |

Thus `not 1 == 2` parses as `(not 1) == 2`, which is a type error.

## Values

A [`Literal`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.Literal.html) is the result of an evaluation. `type_of` returns one of the names below. A function is also a value, but `type_of` refuses it.

| `type_of` | Value |
|---|---|
| `bool`, `null` | `True` or `False`, and `Nothing` |
| `int`, `float` | 64-bit signed integer and 64-bit float |
| `string`, `bytes` | UTF-8 text and a byte sequence |
| `list`, `record` | Items of any kinds, and fields with string names |
| `decimal` | Exact decimal that keeps its written scale |
| `bigint` | Integer outside the 64-bit range |
| `temporal` | Date, time or timestamp |

[`infer_type`](https://docs.rs/panproto-expr/latest/panproto_expr/typecheck/fn.infer_type.html) estimates a type before evaluation. It returns `Int`, `Float`, `Str`, `Bool`, `List`, `Record` or `Any`. It gives `Any` for functions, applications, field accesses, null, bytes and the last three rows of the table. It does not check the arguments of builtins.

## Evaluation {#evaluation}

Evaluation is call by value [@plotkin1975call]: an argument is evaluated before the function body. Let $\rho$ be the environment, which maps names to values, and let $\rho \vdash e \Downarrow v$ mean that the expression $e$ evaluates to the value $v$ in $\rho$. A function evaluates to a closure, which keeps its environment. The rules for application and `let` are

$$
\frac{\rho \vdash e_1 \Downarrow \langle x, b, \rho' \rangle \quad \rho \vdash e_2 \Downarrow v \quad \rho'[x \mapsto v] \vdash b \Downarrow w}{\rho \vdash e_1\,e_2 \Downarrow w}
\qquad
\frac{\rho \vdash e_1 \Downarrow v \quad \rho[x \mapsto v] \vdash e_2 \Downarrow w}{\rho \vdash \mathtt{let}\;x = e_1\;\mathtt{in}\;e_2 \Downarrow w}
$$

where $\langle x, b, \rho' \rangle$ is the closure of a function with parameter $x$ and body $b$.

A variable refers to its binding, or to the builtin of that name if there is no binding. The parser, however, resolves a builtin name that is directly applied, so `let len = \x -> 0 in len "abc"` returns 3. A builtin with too few arguments evaluates to a function. All arguments are evaluated, so `False && (1 / 0 == 1)` fails with a division error.

The arms of a match are tried in order. A record pattern accepts extra fields, a list pattern requires the exact length, and a repeated variable matches only equal values. A function used as a list item, a record field, a matched value or an operand of a comparison returns `NotAFunction`.

[`EvalConfig`](https://docs.rs/panproto-expr/latest/panproto_expr/struct.EvalConfig.html) limits the number of steps, the depth of recursion and the length of lists. The length limit applies to list literals, `map`, `flat_map` and ranges. [Resource limits](./resource-limits.md) gives the default values.

## Builtins {#builtins}

[`BuiltinOp`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.BuiltinOp.html) has 64 variants. Twelve variants have an operator and no function name. A two-word name also has a camel-case spelling, such as `flatMap`.

| Variant | Syntax | Result |
|---|---|---|
| `Add` | `x + y`, `add x y` | Sum |
| `Sub` | `x - y`, `sub x y` | Difference |
| `Mul` | `x * y`, `mul x y` | Product |
| `Div` | `x / y`, `x div y` | Integers: quotient truncated toward zero |
| `Mod` | `x % y`, `x mod y` | Integers only, with the sign of `x` |
| `Neg` | `-x` | Negation |
| `Abs` | `abs x` | Absolute value |
| `Floor` | `floor x` | Float to integer, downward |
| `Ceil` | `ceil x` | Float to integer, upward |
| `Round` | `round x` | Float to nearest integer, ties to even |
| `Eq` | `x == y` | Equality |
| `Neq` | `x /= y` | Inequality |
| `Lt` | `x < y` | Ordering |
| `Lte` | `x <= y` | Ordering |
| `Gt` | `x > y` | Ordering |
| `Gte` | `x >= y` | Ordering |
| `And` | `p && q` | Conjunction |
| `Or` | `p \|\| q` | Disjunction |
| `Not` | `not p` | Negation |
| `Concat` | `s ++ t`, `concat s t` | Joined strings |
| `Len` | `len s` | Length in UTF-8 bytes |
| `Slice` | `slice s i j` | Characters `i` to `j - 1` |
| `Upper` | `upper s` | Upper case |
| `Lower` | `lower s` | Lower case |
| `Trim` | `trim s` | Without outer white space |
| `Split` | `split s sep` | List of parts |
| `Join` | `join xs sep` | Joined list of strings |
| `Replace` | `replace s old new` | All occurrences replaced |
| `Contains` | `contains s t` | Substring test, or list membership |
| `Map` | `map f xs` | `f` of each item |
| `Filter` | `filter p xs` | Items for which `p` is true |
| `Fold` | `fold f z xs` | Left fold, where `f` takes the accumulator first |
| `FlatMap` | `flat_map f xs` | Joined lists `f x` |
| `Append` | `append xs x` | `x` added at the end |
| `Head` | `head xs` | First item |
| `Tail` | `tail xs` | All items but the first |
| `Reverse` | `reverse xs` | Reversed list |
| `Length` | `length xs` | Number of items |
| `Range` | `[a..b]`, `range a b` | Integers from `a` to `b`, empty if `b < a` |
| `MergeRecords` | `merge r s`, `merge_records r s` | All fields, with values from `s` for shared names |
| `Keys` | `keys r` | Field names in sorted order |
| `Values` | `values r` | Field values in the order of `keys` |
| `HasField` | `has_field r name` | Field test |
| `DefaultVal` | `default x d`, `default_val x d` | `d` if `x` is null, else `x` |
| `Clamp` | `clamp x lo hi` | `x` limited to the interval |
| `TruncateStr` | `truncate_str s n` | At most `n` bytes, cut between characters |
| `IntToFloat` | `int_to_float x` | Nearest float |
| `FloatToInt` | `float_to_int x` | Truncated toward zero |
| `IntToStr` | `int_to_str x` | Decimal digits |
| `FloatToStr` | `float_to_str x` | Text of the float |
| `StrToInt` | `str_to_int s` | Parsed integer |
| `StrToFloat` | `str_to_float s` | Parsed float |
| `TypeOf` | `type_of x` | Name from the table of values |
| `IsNull` | `is_null x` | Null test |
| `IsList` | `is_list x` | List test |
| `Edge` | `n -> e`, `edge n "e"` | First child along `e`, or null |
| `Edges` | `edges n "e"` | All children along `e`, in order |
| `Children` | `children n` | All children |
| `HasEdge` | `has_edge n "e"` | Edge test |
| `EdgeCount` | `edge_count n` | Number of outgoing edges |
| `Anchor` | `anchor n` | Schema vertex of the node |
| `ToString` | `to_string x` | Text of a scalar value |
| `ParseDecimal` | `parse_decimal x` | Decimal from a string or integer |
| `DecimalToFloat` | `decimal_to_float x` | Nearest float |

Integer arithmetic returns `Overflow` when the result leaves the 64-bit range. An integer combined with a float gives a float. Arithmetic and rounding on a `decimal`, `bigint` or `temporal` value return `ExactArithmetic`.

`Eq` compares representations: `1 == 1.0` is false, and the order of record fields is ignored. The ordering operators accept two numbers, two strings or two [comparable temporal values](../correctness/values/temporals.md#the-order). A float cannot be compared with a `decimal` or `bigint`, and a `decimal` must be finite. An integer compared with a float is first rounded to the nearest 64-bit float, so `9007199254740993 <= 9007199254740992.0` is true.

The six graph builtins read a node of an instance. The argument `n` is an integer node identifier or the string `"self"`, and `e` is an edge kind, such as `prop`. A child is returned as a record with its identifier in the field `_id`. `eval` returns `NoInstanceContext` for them. [`eval_with_instance`](https://docs.rs/panproto-inst/latest/panproto_inst/instance_env/fn.eval_with_instance.html) evaluates them in a tree, and [`eval_with_resolver`](https://docs.rs/panproto-expr/latest/panproto_expr/fn.eval_with_resolver.html) accepts any other implementation.

The syntax tree stores the list first: `map f xs` becomes `Map` with arguments `[xs, f]`, and `fold f z xs` becomes `Fold` with arguments `[xs, z, f]`. Serialized expressions use this order.

## Errors {#errors}

[`ExprError`](https://docs.rs/panproto-expr/latest/panproto_expr/enum.ExprError.html) can gain variants in later versions.

| Variant | Cause |
|---|---|
| `StepLimitExceeded`, `DepthExceeded`, `ListLengthExceeded` | The evaluation reached a limit. |
| `UnboundVariable` | A name has no binding and is not a builtin. |
| `TypeError`, `ArityMismatch` | An operand has the wrong kind, or a call has the wrong number of arguments. |
| `NotAFunction` | A non-function was applied, or a function was used as data. |
| `IndexOutOfBounds` | An index is outside the list, or `head` or `tail` received an empty list. |
| `FieldNotFound`, `NonExhaustiveMatch` | A field is missing, or no arm matched. |
| `DivisionByZero`, `Overflow` | Integer or float division by zero, or a result outside the integer range. |
| `FloatNotRepresentable` | A float has no 64-bit integer value. |
| `ExactArithmetic` | Arithmetic was applied to an exact value. |
| `ParseError` | A string has no value of the requested kind. |
| `NoInstanceContext` | A graph builtin was evaluated without an instance. |
| `InternalDispatch` | A defect in panproto. |
