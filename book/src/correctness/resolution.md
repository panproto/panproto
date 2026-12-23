# Reference resolution

An order says `"customer": "C2"`, and a customer elsewhere in the document has the id `C2`. *Resolution* turns the text into an edge from the order to the customer, and it writes an edited edge back as text. This page says when the round trip is exact, which text refers to which element, and which kinds of reference are not resolved.

## An order and its customer

The schema declares that `cid` is a *key* of `customer`, and that the field `customer` of `order` is a *reference* to that key. The declaration also gives the edge that resolution should add.

| Step | Order | Edge |
|---|---|---|
| source | `{"customer": "C1"}` | |
| after resolution (*get*) | `{"customer": "C1"}` | order $\to$ customer `C1` |
| after an edit to the edge and the field | `{"customer": "C2"}` | order $\to$ customer `C2` |
| written back (*put*) | `{"customer": "C2"}` | |

The field stays visible beside the edge here, so an edit has to change both. An edit that moves the edge alone is refused, because the text would still say `C1`. A reference can instead be declared to *redirect*. Resolution then removes the element that held the text and points its parent at the target, and an edit moves only the edge.

[`Resolution`](https://docs.rs/panproto-io/latest/panproto_io/resolution/struct.Resolution.html) has the two operations. Like any [lens](./lenses.md), get returns a view and a *complement*. The complement holds what the view does not show, such as the text of references that matched nothing, removed elements, and the place in the source from which each edge came. A *provider* supplies the parts that depend on a format, such as how a path is read.

## Occurrences and matching

An *occurrence* is one use of a reference by one element. A field that lists three ids has three occurrences. Each occurrence is looked up among the elements of its target type and *resolves* when exactly one of them matches. An occurrence with no match, or with several, is an error or is kept in the complement, as the declaration says.

<a id="L-resolution-9"></a>
**Guards.** A reference may have a guard, which is a field and a value: for instance, `target` refers to a person when `kind` is `"person"` and to a place when `kind` is `"place"`. Each guarded occurrence is resolved by the first declaration whose guard matches. If the field has a value that no guard matches, the occurrence is recorded as unselected. If the field is absent, there is no occurrence.

Production refuses a schema in which two guards for one source and field have the same value, so at most one matches. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-9).

<a id="L-resolution-14"></a>
**Equality.** Two key values match when they are equal under the [equality declared for the target key](./keys-and-registration.md), part by part. Without a declaration, they must have the same representation, so the integer `1` does not match the number `1.0`. If the declared equality cannot be computed, the lookup is an error and does not fall back to another equality. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-14).

<a id="L-resolution-12"></a>
**Positions are not identities.** A reference cannot resolve through a key declared as a list index or as a sort key. The schema is refused, even if the text happens to equal an element's index. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-12).

## The round trip

These laws hold for the reference forms that resolution supports, which the last section lists. Write $\operatorname{get}(s) = (v,c)$ for the view and complement of a source $s$.

<a id="L-resolution-1"></a>
**Get, then put.** If get succeeds on $s$, then $\operatorname{put}(v,c) = s$, including ids, order, the spelling of each reference, and references that did not resolve. If $s$ uses external text, the text must be unchanged. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-1).

<a id="L-resolution-2"></a>
**Put, then get.** If put succeeds on an edited view $v'$ and gives $s'$, then the view of $s'$ is $v'$, up to the ids of the edges and text spans that resolution added.

Put guarantees this by construction. Its last step resolves the source that it built and compares the result with $v'$, and it refuses if they differ. The informative question is thus which edits succeed. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-2).

<a id="L-resolution-3"></a>
**Which edits succeed.** Take an element that lists its references in a visible field, and edit one reference by adding, deleting or moving its edge. On the model proved, put succeeds exactly when the field, read again, lists the targets of the edges in order.

The claim covers sources with three possible targets: all 8 sources and all 48 single edits. Where each reference has an element of its own, 24 of the 48 edits are accepted, namely the additions and the deletions of a whole element. Moving an edge while the field keeps its old value is refused. In general, [`check_put_domain`](https://docs.rs/panproto-io/latest/panproto_io/resolution/struct.Resolution.html#method.check_put_domain) lists the reasons why a view cannot be written back. An empty list does not promise success, because a provider can still fail. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-3).

<a id="L-resolution-5"></a>
**Putting twice.** Let put give $s'$ from $(v',c)$, and let $c'$ be the complement of $s'$. Rename the ids in $c'$ to those of $v'$. If the assumption on providers below holds and the second put succeeds, then it gives $s'$ again.

The renaming is needed, because resolving $s'$ may give the added edges new ids. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-5).

<a id="L-resolution-4"></a>
**Independence of added ids.** Rename the edges and spans that resolution added, in the view and in the complement alike, without colliding with another id. Assume that the provider's functions succeed, depend only on their arguments, and give corresponding results for renamed arguments. Then put succeeds after the renaming exactly when it succeeded before, and it gives the same source.

The type system does not enforce the assumption on the provider, so the author of a provider must ensure it. Ids that come from the source are not covered. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-4).

## URIs

A reference may be written as a URI relative to a *base*. Write $\operatorname{join}(b,r)$ for resolving the text $r$ against the base $b$.

<a id="L-resolution-7"></a>
**Joining.** For a base with a scheme, $\operatorname{join}$ is the algorithm of RFC 3986, section 5.2, in its strict form. A reference with its own scheme or authority keeps its own query. A reference with an empty path takes the base's path, and it takes the base's query when it has none.

For instance, `../g` against `http://a/b/c/d` is `http://a/b/g`. If the base has no scheme, there is no result. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-7).

A base can itself be relative to an earlier one. For a list of base texts $r_1, \dots, r_n$, define

$$b_0 = \text{none}, \qquad b_k = \operatorname{join}(b_{k-1}, r_k).$$

An absolute $r_k$ needs no earlier base. A relative one with no earlier base gives none.

<a id="L-resolution-6"></a>
<a id="L-resolution-13"></a>
**Which base applies.** The base of an occurrence is $b_n$ for one of two lists, as the declaration says.

- *By position*, as in Turtle: the base directives that come before the occurrence in the document. Prefixes are bound in the same pass, each resolved against the base at that point.
- *By nesting*, as with `xml:base`: the values on the elements from the root down to the occurrence's own element.

A later directive, or a base on a sibling, thus has no effect. Under `http://a/b/` and then `c/`, the reference `x` is `http://a/b/c/x`. Proofs: [by position](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-6), [by nesting](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-13).

## Offsets into text

A *standoff* reference points into a text by two numbers. In the text `née Ada`, the characters 4 to 7 are `Ada`, which are the bytes 5 to 8, because `é` takes two bytes. The declaration gives the unit (bytes, characters, UTF-16 units or tokens), the number of the first position, and whether the second number is an end or a length.

<a id="L-resolution-10"></a>
<a id="L-resolution-11"></a>
**Offsets and bytes.** Fix a text and a declaration in bytes, characters or UTF-16 units. Every written pair that lies in the text and on unit boundaries, and whose end is not before its start, names one byte range, and different pairs name different ranges. Converting a pair to bytes and back returns the pair, and converting a byte range to a pair and back returns the range whenever the first step succeeds. Any other pair is refused. Proofs: [distinct ranges](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-10), [conversion back](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-11).

<a id="L-resolution-8"></a>
**Which text.** A text is identified by the element and field that hold it, and by whether it is stored there or outside the document. Equal texts in two fields are thus different texts. Changing an external text does not change its identity, and put then refuses because the recorded digest differs. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-8).

## Variables

Suppose that `x` occurs at positions 1, 4 and 6 of a scope, and `y` at position 5. The occurrence at 1 defines `x`, and the one at 4 refers to 1. The one at 6 refers to 1 if the declaration says that the first occurrence defines the name, or to 4 if it says that the nearest one does.

<a id="L-resolution-15"></a>
**Binding.** Suppose that a variable's occurrences also serve as its definitions. Let $D$ be the positions in the scope at which a name equal to $x$ occurs, under the key's declared equality. An occurrence of $x$ at position $p$ refers to

$$\min\{q \in D : q < p\} \quad\text{(first)} \qquad\text{or}\qquad \max\{q \in D : q < p\} \quad\text{(nearest)}.$$

If there is no such $q$, the occurrence is a definition. If a variable is declared by a separate kind of element, the name is looked up as an ordinary key, and two declarations of it are ambiguous. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/resolution.md#P-resolution-15).

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). The random cases are drawn from the same finite lists as the complete ones, except for offsets.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| The five round-trip laws | reference model; which edits succeed, only for sources with three targets | all 8 sources and 48 edits, once as a table and once as a tree | the same cases | every change |
| Independence of added ids | reference model | the 48 edits of the tree, with every renaming of its five nodes | | every change |
| Guards | reference model | two guards, with a match for each and for neither | the same cases | every change |
| Equality | reference model | six equalities on seven values | the same cases | every change |
| Positions are not identities | reference model | one schema, under both settings for unresolved references | the same cases | every change |
| Joining | reference model | the examples of RFC 3986, section 5.4 | the same cases | every change |
| Which base applies | reference model | lists of up to three bases or prefixes | the same cases | every change |
| Offsets and bytes | reference model | texts of up to four characters, in three units | offsets up to a million, without a text | every change |
| Which text | reference model | fixed examples | two fields, local or external | every change |
| Binding | reference model | up to five occurrences of three names, under two equalities | the same cases | every change |

## Limits

| Form | What happens |
|---|---|
| A reference written inside the text of an element (inline) | refused when the schema is compiled |
| A target that may have one of several types (a target set) | refused when the schema is compiled |
| A declared null element | refused when the schema is compiled |
| A scope reached through other references | refused when the schema is compiled |
| A text span made of ordered fragments | refused when the schema is compiled |
| Offsets into text that is itself a span, is reached through another reference, or is named by a URI | refused when the schema is compiled |
| Text keys compared under a named SQL collation | the schema is accepted, and looking up text is an error |
| Offsets counted in tokens | supported when the caller supplies token boundaries; the offset law does not cover them |
| <a id="L-resolution-16"></a>Several ways to resolve a format | choosing among preserving routes for a whole registry is not implemented |
