# Keys and registration

A schema declares keys so that two rows can be recognized as the same element. A key declaration lists the values that identify an element, the equality that compares them and the scope in which they must not repeat. This page says how a key is read and compared, which declarations are accepted, and which changes to a declaration break existing data.

## Two rows with the keys `1` and `1.0`

```json
[{ "id": 1, "name": "Ada" }, { "id": 1.0, "name": "Grace" }]
```

Suppose that the first `id` is stored as the integer `1` and the second as the float `1.0`. Whether the rows collide depends on the equality that the key on `id` declares.

| Declared [`KeyEquality`](https://docs.rs/panproto-schema/latest/panproto_schema/keys/enum.KeyEquality.html) | Do `1` and `1.0` match? |
|---|---|
| `Representation` (the default) | no; they are stored differently |
| `NumericValue` | yes; the numbers are equal |
| `NumericValueWithinKind(Any)` | no; one is an integer and the other a float |
| `NumericValueWithinKind(Decimal)` | yes; both are compared as decimals |
| `Sql { .. }` | yes; SQL compares numbers by value |
| `XmlNonCdata` | no; for values that are not both text it is `Representation` |

## Declared equality

Write $x \sim_E y$ for "$x$ and $y$ match under the equality $E$", and $\operatorname{rep}$ for the canonical bytes of a value.

<a id="L-keys-and-registration-8"></a>
**Declared equality.** Let $x$ and $y$ be values that $E$ can compare. The first row that applies decides.

$$
\begin{array}{lll}
E & \text{pair} & x \sim_E y \text{ when} \\ \hline
\texttt{Representation} & \text{any} & \operatorname{rep}(x) = \operatorname{rep}(y) \\
\texttt{NumericValue} & \text{two numbers} & \text{the exact values are equal} \\
\texttt{NumericValueWithinKind}(p) & \text{two numbers} & \text{the exact values are equal and, if } p = \texttt{Any}, \\
 & & \text{both are decimal kinds or both are floats} \\
\texttt{Sql} & \text{two numbers} & \text{the exact values are equal} \\
\texttt{Sql} & \text{a number and a nonnumber} & \text{never} \\
\texttt{Sql} & \text{two strings} & \text{they are equal after padding and collation} \\
\texttt{XmlNonCdata} & \text{two strings} & \text{they are equal after normalizing spaces} \\
\text{all} & \text{any other pair} & \operatorname{rep}(x) = \operatorname{rep}(y)
\end{array}
$$

Integers and decimals are the decimal kinds. When $p$ names one primitive, that primitive is assigned to both numbers and the condition is always met, so the equality is `NumericValue`. All NaN values match one another, and each infinity matches itself. SQL padding `PadSpace` ignores spaces at the end of a string, and the collation `AsciiCaseInsensitive` ignores the case of the letters A to Z.

Some comparisons are refused with a [`KeyingError`](https://docs.rs/panproto-inst/latest/panproto_inst/key/enum.KeyingError.html). A named SQL collation belongs to a database, so any pair with a string in it is refused. A value without canonical bytes, such as a time zone offset of 1,440 minutes, cannot be compared by representation.

Each equality maps a value to a key and compares the keys, so on the values it accepts it is an equivalence relation. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-8).

<a id="L-keys-and-registration-9"></a>
**Equal representations always match.** If $E$ can compare $x$ and $y$ and they have equal canonical bytes, then $x \sim_E y$. A declared equality can thus only make more values match than the default does. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-9).

<a id="L-keys-and-registration-14"></a>
**XML spaces.** The normalization of `XmlNonCdata` turns each run of the space character U+0020 into one space and removes spaces at both ends. Two strings match when their normalized forms are equal. Normalizing twice gives the same result as normalizing once.

Tabs and line breaks are kept, because XML attribute processing has already turned them into spaces. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-14).

## Reading a key

<a id="L-keys-and-registration-1"></a>
**Key parts.** A key of an element has one value for each part, in the declared order. If a part has no value or is null, the element has no key.

1. A *path* part follows the named edges from the element. At the last edge it takes the value of the node that the edge reaches or, when there is no such edge, the field of that name. If several nodes are reached, the first value that is present and not null is used, in the order of the edge ids. An empty path is the element's own value.
2. A *position* part is the index of the element, from zero, among its siblings along an ordered edge. If several such edges enter the element, the one with the least id is used.

In the example, the key of the first row is the tuple $(1)$, read along the edge `id`. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-1).

<a id="L-keys-and-registration-2"></a>
**Duplicates.** Elements of the keyed vertex are grouped by scope and by the keys of their parts. Two elements are in one group when they have the same scope and every part matches under its declared equality. An element without a key is in no group. For a key scoped `Within` a vertex, the scope is the nearest ancestor at that vertex, or the one with the least id if several are equally near, and an element with no such ancestor is listed separately.

A group with more than one element is a duplicate. Under `NumericValue` the two rows above form one group, and under the default they form two. If a part cannot be compared, the grouping is refused with the error of the comparison. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-2).

## Order of sort keys

A key with the role `SortKey` says how elements are ordered. [`sort_order`](https://docs.rs/panproto-inst/latest/panproto_inst/key/fn.sort_order.html) compares two of its values.

<a id="L-keys-and-registration-11"></a>
**Sort order.** `sort_order` compares two numbers other than NaN by exact value, two strings by their UTF-8 bytes, and two booleans with `false` first. Within each of these three families the order is reflexive, transitive and total. Every other pair is incomparable.

The numbers `1` and `1.0` are equal in this order though they are different values, so the order is a preorder. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-11).

<a id="L-keys-and-registration-12"></a>
**Checking a sequence.** [`key_order`](https://docs.rs/panproto-inst/latest/panproto_inst/key/fn.key_order.html) looks at neighbors only. It answers yes when every neighboring pair is comparable and none descends, no when every neighboring pair is comparable and some pair descends, and "undecided" when some neighboring pair is incomparable. If the answer is yes, the whole sequence is in order, because the order is transitive. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-12).

## Which declarations are accepted

[`validate`](https://docs.rs/panproto-schema/latest/panproto_schema/fn.validate.html) checks the declarations of a schema and returns every defect that it finds, in the order of the declarations. Each defect is a variant of [`KeyRefError`](https://docs.rs/panproto-schema/latest/panproto_schema/keys/enum.KeyRefError.html), whose documentation lists all of them.

<a id="L-keys-and-registration-15"></a>
**Accepted declarations.** Declarations are accepted when they satisfy every row of the table, and otherwise each violation is reported.

| Part of the declaration | Requirements |
|---|---|
| Key | The ids of the keys of a vertex differ. A key declares no equality or one for each part. Its paths exist in the schema, its position parts use ordered edges, and a `Within` scope is an ancestor of the vertex. A sort key is carried by one ordered edge from its scope. |
| Reference | The target exists, and the reference has as many parts as the key it resolves through. That key does not have the role `SortKey` or `Index`. The declared edge runs from the holder to the target, and an edge is declared when the protocol requires one. A reference without an explicit key uses the first `Primary` key of the target. |
| Variable | It uses an `Identifier` key, and all variables of that key bind in the same way. |
| Inline value | It goes through a target set, and resolution redirects it. |
| Text span | A length is not also an inclusive end. A discontinuous span has many targets over an ordered edge. |
| Guards and chains | Guarded alternatives have different guard values. Chains of referenced texts and of scopes do not loop. |

Different accepted declarations have different canonical bytes, provided that every guard value has canonical bytes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-15).

<a id="L-keys-and-registration-13"></a>
**Target sets.** A target set lets one reference point at several vertices. It is accepted when its id is not the id of a vertex, it has at least one member, and each member is a declared key that

- appears once in the set and has the scope of the set,
- does not have the role `Index`,
- has no declared equality or one for each part, and
- has the same number of parts, with the same equalities, as the first valid member.

Leaving the equality out is the same as declaring `Representation` for every part. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-13).

<a id="L-keys-and-registration-16"></a>
Since a reference never resolves through an index key, [reference resolution](resolution.md#L-resolution-12) does not have to say which of several equal index values is meant ([proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-16)).

## Telling schemas apart and classifying changes

<a id="L-keys-and-registration-3"></a>
**Schema bytes.** [`canonical_bytes`](https://docs.rs/panproto-schema/latest/panproto_schema/canonical/fn.canonical_bytes.html) writes two schemas to the same bytes only when they agree in every field that the reference model of a schema has: vertices, edges, hyper-edges, constraints, required edges, orderings, entries, keys, references and target sets. The statement assumes that every guard value has canonical bytes.

<a id="L-keys-and-registration-10"></a>
The bytes of a key record its role and its list of equalities, so a key that declares no equality has different bytes from one that declares `Representation`, though the two compare values in the same way. The [proof page](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-10) gives the layout.

Lists are written with their length and alternatives with a tag, so the bytes can be read back in one way. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-3).

<a id="L-keys-and-registration-4"></a>
**Changes to declarations.** Take two schemas that differ only in keys, references, target sets and entries, in which the keys of each vertex have different ids. The change is [breaking](https://docs.rs/panproto-check/latest/panproto_check/classify/enum.Classification.html) when the right column of a row applies, and otherwise it is not.

| Declaration | Breaking changes |
|---|---|
| Key | adding a `Primary`, `Unique` or `Identifier` key to a vertex that already exists; removing a `Primary` key; changing the parts, the equality or the role; widening the scope, or changing it to another vertex |
| First primary key of a vertex | the first `Primary` key in the list becomes another key or disappears |
| Reference | adding one to an existing vertex, if it is not nullable or if unresolved values are errors; going from many targets to one, from nullable to not, or from tolerating unresolved values to refusing them; changing any other field |
| Target set | adding a set, adding a member, or changing the scope |
| Entries | any change to the list of entry vertices |

Changing the equality of the key on `id` from the default to `NumericValue` is thus breaking: the two rows were accepted before and collide after. The rule is cautious and also reports the opposite change. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/keys-and-registration.md#P-keys-and-registration-4).

## How this is checked

"The model" is the set of functions in [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference) that the proofs are about.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Declared equality](#L-keys-and-registration-8) and [equal representations](#L-keys-and-registration-9) | reference model | all pairs of 37 values under twelve equalities | yes | every change |
| [XML spaces](#L-keys-and-registration-14) | reference model | all pairs of strings of at most four characters over `a`, `b`, space and tab | yes | every change |
| [Key parts](#L-keys-and-registration-1) and [duplicates](#L-keys-and-registration-2) | reference model | no; fixed graphs with paths, positions, parallel edges and nested scopes | small generated graphs | every change |
| [Sort order](#L-keys-and-registration-11) and [sequences](#L-keys-and-registration-12) | reference model | all sequences of at most four of seven values | yes | every change |
| [Accepted declarations](#L-keys-and-registration-15) | reference model | no; a fixed list with at least one example of each defect that the model has | yes | every change |
| [Target sets](#L-keys-and-registration-13) | reference model | no; a fixed list of valid and faulty sets | sets of up to four members | every change |
| [Schema bytes](#L-keys-and-registration-3) | reference model | all 148 graphs of at most three vertices, without keys; every key and every single change to a key on one representative graph for each number of vertices | yes | every change |
| [Equality in the bytes](#L-keys-and-registration-10) | reference model | one key for each form of equality | lists of up to three equalities | every change |
| [Changes](#L-keys-and-registration-4) | reference model | every single change to a key on one representative graph for each number of vertices; one representative change on every graph; a fixed list of other changes | yes | every change |

The comparisons for bytes and changes run one representative of each class. That the result carries over to the rest of a class is part of the proof, which uses that the graph and an untouched key are written and compared separately from the key that changes.

## Limits

- The role of a key does not affect the check for duplicates. Validation reports duplicate values under a `SortKey` or an `Index` key as required failures, as it does for the other roles. Adding such a key to existing data can thus make the data fail, though the change is classified as not breaking.
- Validation does not check that data is in the order of its sort key. `key_order` is available for a caller that wants to check it.
- `validate` returns a list of defects, and it does not stop you from using the schema.
- Production schemas have more fields than the model. The production bytes cover those fields too, and the statement about schema bytes makes no claim about them.
- The model's code for comparing keys follows the same structure as the production code. Agreement between them would not reveal a rule that both read wrongly.
- A production number with an invalid internal form is refused with `InvalidNumericRepresentation`. The model has no such numbers.
