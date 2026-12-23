# Lens laws

A lens shows part of a source and writes edits of that part back. This page says when an edit reaches the source with nothing else changed, and when the edit is refused. If you put back a view you have not edited, you get your source, under the conditions stated in [the laws](#the-laws). If you put back an edited view and [put](#how-put-works) accepts it, the new source shows your edit. For tables, tests check that second statement and we do not have a proof of it.

## A record and its view

Take a record with a name and an age, and a lens that removes the age.

```rust
use panproto_inst::{parse_json, to_json};
use panproto_lens::{gate::put_serialized, get, protolens::combinators, put};
use panproto_schema::SchemaBuilder;
use serde_json::json;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let protocol = panproto_protocols::atproto::protocol();
let schema = SchemaBuilder::new(&protocol)
    .vertex("person", "object", None)?
    .vertex("person.name", "string", None)?
    .vertex("person.age", "integer", None)?
    .edge("person", "person.name", "prop", Some("name"))?
    .edge("person", "person.age", "prop", Some("age"))?
    .entry("person")
    .build()?;
let lens = combinators::remove_field("person.age").instantiate(&schema, &protocol)?;

let record = json!({"name": "Ada", "age": 36});
let source = parse_json(&schema, &protocol, "person", &record)?;
let (view, complement) = get(&lens, &source)?;
assert_eq!(to_json(&lens.tgt_schema, &view)?, json!({"name": "Ada"}));

let unedited = put(&lens, &view, &complement)?;
assert_eq!(to_json(&schema, &unedited)?, record);

let edited = json!({"name": "Grace"});
let restored = put_serialized(&lens, &protocol, &protocol, &edited, &complement)?;
assert_eq!(restored, json!({"name": "Grace", "age": 36}));
# Ok(()) }
```

A [`Lens`](https://docs.rs/panproto-lens/latest/panproto_lens/struct.Lens.html) $\ell$ holds a source schema $S$, a target schema $T$ and a compiled migration between them. A **source** is data of $S$, and a **view** is data of $T$. The data can be a graph, a tree or a set of tables. We write $\operatorname{get}_\ell(s) = (v, c)$ for the operation that reads a source $s$ and returns a view $v$ together with a **complement** $c$, and $\operatorname{put}_\ell(v, c)$ for the operation that returns a source. In the example, $v$ holds the name and $c$ holds the age.

Get first compiles the schemas and the migration to a **plan**, which settles what happens to each vertex and edge. If the plan does not compile, get refuses every source. [Restriction and contraction](./restrict-and-contraction.md) describes the plan and how get applies it.

## The complement

The complement holds what the view does not show. In the example it holds the node for the age, the edge that leads to it, and enough about the original order to put both back.

<a id="L-lenses-2"></a>

**The complement of a graph holds what the view leaves out.** Suppose that the plan compiles, that the graph $s$ satisfies the declarations of $S$, and that $\operatorname{get}_\ell(s) = (v, c)$. Then $c$ holds the following.

| What get did | What the complement holds |
|---|---|
| Dropped a node or an edge | The node or edge |
| Renamed a vertex or an edge label in a way the view does not determine | The original name or label |
| Changed a node's fields or its own value | The original fields or value |
| Created a node or an edge | Its **synthesis key**, which identifies the source data it was made from |

It also holds an **id floor**, a number above every id of the source, and an **identity**, a digest of the lens and of the kind of data. No two sources that satisfy $S$ have the same view and complement.

The reason is that get puts each node and edge of $s$ either in the view or in the complement, and records each part that it changes. Put can thus rebuild $s$ from the pair. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-2).

<a id="L-lenses-11"></a>

**The complement of a set of tables holds what the view leaves out.** Suppose that the table plan compiles and get succeeds. The complement holds each dropped row, each dropped or changed cell, and each dropped pair of a foreign key. It holds the original table of a row, or the original key of a pair, only where the view does not determine it. It lists the pairs get created, and it records each column that was absent from a source row and is present under the same name in the view. It carries the id floor and the identity as well.

The argument is the one for graphs, applied to rows, cells and pairs. Get compares each row of the view with its source row, so a rename that moves a value onto another column's name is recorded too. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-11).

## How put works

Put takes a view and a complement through four steps. It checks that the complement belongs to this lens. It checks the view against a list of conditions, which you can also run yourself with [`check_put_domain`](https://docs.rs/panproto-lens/latest/panproto_lens/asymmetric/fn.check_put_domain.html). It rebuilds a source. For graphs and trees, it then runs get on that source and compares the result with the view it was given.

<a id="L-lenses-3"></a>

**Put returns a source only when every step succeeds.** For every lens, view and complement, graph get is restriction along the plan followed by stamping the complement with the lens's identity. Graph put accepts a view exactly when the identity is accepted, the conditions on the view hold, and get of the rebuilt source shows the view. It refuses the view otherwise.

- An empty complement with no identity is accepted by any lens. A complement that holds data and has no identity is refused, unless it carries an older fingerprint of the source schema that matches.
- Put without a complement succeeds only for a lens that loses nothing. Any other lens is refused with `NotAnIsomorphism`.
- A node that you add to a view needs a fresh id. That id is the id floor $f$ when no id in use is at or above $f$, and otherwise one more than the largest id in use. The allocator refuses when no id is left.

This describes the order of the steps in [`put`](https://docs.rs/panproto-lens/latest/panproto_lens/graph_lens/fn.put.html). The last step is needed, because the conditions accept some views that no source shows; [the next section](#when-put-refuses) gives one. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-3).

<a id="L-lenses-4"></a>

**Put restores what the view does not show and keeps the edits you make.** Let $c$ come from get. A view that put accepts is written back as follows.

- Dropped nodes and edges return from the complement. An edge whose endpoint you deleted from the view is deleted too.
- A field that no transform touches keeps your edit.
- A field that a transform wrote is carried back through the transform's inverse, the last transform first. If the value did not change, the original value returns.

There is a stronger statement for lenses that only leave things out, which means that they rename nothing, contract no path, create nothing, and have no predicates or transforms. Suppose that you delete some nodes and edges from the view of $s$, that no remaining edge loses an endpoint, and that the edited view $v'$ meets the conditions. Then put returns the largest part of $s$ whose view is $v'$. No smaller deletion would do, since every other part of $s$ with that view lies inside this one. We do not claim this for other lenses. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-4).

<a id="L-restrict-and-contraction-9"></a>

**Tree put checks predicates and transforms before it returns a source.** Let $c$ come from tree get. Tree put accepts a view only when every rebuilt node still meets its survival predicate, and running the transforms on the rebuilt source gives the values the view shows. A predicate that cannot be evaluated is a refusal, and it is reported as one.

Put rebuilds each node from the view and the complement, evaluates its predicate, and runs the transforms forward again. It compares every field that they write or remove with the edited view. A node that get had dropped need not start to survive. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-restrict-and-contraction-9).

<a id="L-lenses-12"></a>

**Table put writes a cell to the column it came from.** Table get places the source cells under their new column names first, and then lets each transform overwrite its own column. For a rename of `a` to `b` followed by `b := a + 1`, the view of `{a: 1}` is `{b: 2}`. For an edited view that meets the conditions, table put writes each changed cell through the last rename onto its column, or to the source column of the same name when there is no such rename. A cell with neither is computed, and an edit to it is refused.

A row that you insert has no value for a dropped column. Table put checks its result against the conditions, and it does not run get again. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-12).

## When put refuses

A refusal carries a [`PutDomainError`](https://docs.rs/panproto-inst/latest/panproto_inst/error_detail/enum.PutDomainError.html), which gives the element and the field at fault. `check_put_domain` returns every violation in a fixed order, and put returns the first.

| What you did | Error |
|---|---|
| Reused the id of a dropped element | `IdCollision` |
| Changed or removed something get created | `SynthesizedEdited` |
| Added an edge where the lens shortens a path | `ContractedEdgeInserted` |
| Added an edge that no source edge maps to | `UnrepresentableViewEdge` |
| Added a node whose vertex has several source vertices | `AmbiguousReverseAnchor` |
| Made a value that the survival predicate rejects, or cannot evaluate | `SurvivalPredicateFails`, `SurvivalPredicateRefused` |
| Edited a computed or default field that its inputs do not explain | `DerivedCellEdited` |
| Edited the output of a transform that cannot carry the edit back | `TransformNotInvertible` |
| Repeated a key, or used a value that cannot be a key | `DuplicateKey`, `KeyRefused` |
| Left out a required value | `MissingRequiredCell` |
| Broke the form of a hyper-edge | `MalformedFan` |

For graphs and trees, a lens whose plan does not compile is reported here as `PlanCompilation`. For tables, `check_put_domain` reports nothing in that case, and put returns the compile error.

A view that meets every condition can still be refused by the last step of put. The following case computes $f$ as $-f$, with $-f$ as the inverse. Get writes the result among the record's own fields. The edited view moves it onto the child that holds $f$ in the source.

```text
From the test serialized_inverse_outputs_are_checked_on_their_child

source          record                 child f = 3
view from get   record { f = -3 }      child f = 3
edited view     record                 child f = -3

check_put_domain   Ok
put                TransformNotInvertible at field f of the record
```

Get never leaves the result on the child alone, so no source shows the edited view. The conditions accept the value on the child because JSON writes a field and a child of the same name under one key. If you put the same view as JSON, with [`put_serialized`](https://docs.rs/panproto-lens/latest/panproto_lens/gate/fn.put_serialized.html), it is accepted.

## When two views are equal

<a id="L-lenses-7"></a>

**Two views are equal when they differ only in the ids that get invented.** Nodes and edges that get created are matched by their synthesis keys, and all others by their ids. An index that gives one id two keys, or one key two ids, makes the comparison false. Matched nodes must agree in vertex, tag, position, shape, value, fields and annotations, and matched edges in endpoints, label and position. In a tree, the order of each node's children counts. Rows and pairs of tables are compared through their graph form.

Values compare by content, with these conventions.

- $+0$ equals $-0$, and every NaN equals every NaN.
- `Int(1)` differs from `Float(1.0)`.
- In production, a value present as null equals a null value, and an edge that belongs to a hyper-edge is compared by its kind and name.

This is an equivalence relation on indices without such clashes, since the matching is a bijection and the comparison of values is an equivalence. Complements are compared in the same way, with the id floor compared too and the identity left out. If two complements that both belong to the lens are equal in this sense, and put accepts a view with each, the restored values are equal. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-7).

## The laws

<a id="L-lenses-8"></a>

**The five lens laws.** Let $s$ be a source with $\operatorname{get}_\ell(s) = (v, c)$, and let $w$ be an edited view.

| Law | Statement | Condition |
|---|---|---|
| GetPut | $\operatorname{put}_\ell(v, c) = s$ | $s$ satisfies the declarations of $S$, and no other source has its view and complement; for a tree, also the conditions on the lens and the schema in [Fields that children hold](#L-lenses-5) |
| PutGet | the view of $\operatorname{put}_\ell(w, c)$ equals $w$ | put accepts $w$ |
| Totality | put accepts $w$ | $w$ is one of the tested edits and `check_put_domain` accepts it |
| PutTwice | $\operatorname{put}_\ell(w, c') = s'$, where $s' = \operatorname{put}_\ell(w, c)$ and $c'$ is the complement of $s'$ | put accepts $w$, PutGet holds for $w$, and GetPut holds at $s'$ |
| Congruence | equal views and complements are accepted alike and give equal sources | they differ by a renaming of the ids get created |

GetPut holds for graphs because the pair $(v, c)$ determines $s$. PutGet holds for graphs and trees by construction in production: the last step of put runs get on the source it built, and put returns that source only if its view equals $w$. PutTwice follows from the two: PutGet says that the view of $s'$ is $w$, so GetPut at $s'$ gives $s'$ back. Where get creates nodes, the ids in $c'$ must first be renamed to those in $w$, and the step uses Congruence.

This leaves three gaps. The derivation assumes that production's comparison decides the [equality of views](#L-lenses-7) defined above, which is tested. Table put has no such last step, so PutGet for tables is only tested. The reference model's graph put has none either, and PutGet is false for it on the view shown in [When put refuses](#when-put-refuses).

Totality and Congruence are tested and have no proof here. Totality is false without its condition, as the same view shows. The function [`check_laws_report`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_laws_report.html) runs all five on a source of yours, over every single edit from a fixed list, and returns the first law that fails. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-8).

<a id="L-restrict-and-contraction-10"></a>

**Restriction of a tree is the get of a tree lens**, so these five laws are the laws of tree restriction, with the conditions above, which for GetPut include those of [the next section](#L-lenses-5). [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-restrict-and-contraction-10).

## Fields that children hold, and JSON

A record read from JSON keeps each field in a child node. A program that rewrites a field reads that child. Tree get then writes the result onto the child, and graph get leaves it among the record's own fields.

<a id="L-lenses-5"></a>

**Tree put returns the source of an unedited view, and agrees with graph put unless a program rewrites a field that a child holds.** Let the lens keep the root and drop no edge between two nodes that survive, let the schema have no hyper-edge, and let the children have no value transforms of their own. Let $s$ satisfy the declarations of $S$, and let $\operatorname{get}_\ell(s) = (v, c)$.

1. If no other source has the same view and complement, then $\operatorname{put}_\ell(v, c) = s$. The same holds through JSON when both $s$ and $v$ read back from JSON unchanged.
2. If put accepts an edited view, then get of the source it returns shows that view. This covers tree put, graph put and the JSON entry points. It does not cover table put or `EditLens::put_edit`.
3. Put accepts an edited view exactly when its search finds a source that shows it. The search tries a bounded number of sources and can miss one.

If the program rewrites no field that a child holds, tree get and put give the results of graph get and put on the tree's graph form.

Put proposes several readings of the view, in a fixed order, and rebuilds a source from each. It returns the first one whose get gives both the view and the complement back, and otherwise the first whose get shows the view. For an unedited view, $s$ is among the sources proposed, and this gives the first statement. The comparison in the last step gives the second. `check_put_domain` judges only one of these readings, the view as it stands. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-child-fields.md#P-lenses-5).

JSON carries no node ids. The JSON entry points find each node by its position: the key it sits under and its index among the children on that key. A node at a position that get recorded takes the recorded id, and any other node takes a fresh one. If you delete the first element of a list, the second takes its position and is read as an edit of the first.

## Merging complements

<a id="L-lenses-6"></a>

**Two complements of one lens can be merged when they agree.** Merging takes the union of the two. It is defined when both have the same identity, or one is empty; when every entry that both hold is equal; and when their recorded orders are equal or one is missing. Where it is defined, the order of the operands does not matter, three complements can be merged in either grouping, and the empty complement changes nothing. These equalities hold up to the comparison of values above. Each operand must match ids to synthesis keys one to one.

Each part of the merge is a union of maps or sets, or a maximum of two floors, and these operations have the three properties. If two complements disagree on an entry, merging refuses with `ComplementConflict`. The entries include the positions that the JSON entry points use, so two complements can agree on all the dropped data and still conflict there. A merge cannot be undone in general, since different complements can merge to the same one.

Merging complements is a different operation from composing lenses, which [Composing lenses](./lens-composition.md) describes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses.md#P-lenses-6).

## How this is checked

The proofs concern [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), a separate and simpler implementation. Tests run it beside production and compare the results. The *small lenses* in the table are lenses over 16 schemas with at most two vertices and two edges, one for each kind of change. Their data has at most three nodes, or two rows in each table.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Complement of a graph | reference model | small lenses | yes | changes to the crate |
| Complement of tables | reference model | small lenses | yes | every change |
| Steps of graph put | reference model, without the last step | small lenses, every single edit | yes | changes to the crate |
| What put restores | reference model | small lenses, every single edit; every deletion on two schemas | yes | changes to the crate |
| Predicates and transforms in tree put | reference model | small lenses, every single edit | yes | every change; changes to the crate |
| Table get and put | reference model | small lenses, every single edit | yes | changes to the crate |
| Equality of views | reference model, without the null and hyper-edge cases | small examples at each kind of data, with six floats | yes | every change |
| GetPut | reference model | small lenses | yes | every case daily and before a release; random cases on changes to the crate |
| PutGet, graphs and trees | holds by construction in production, from the last step of put, if its comparison of views is correct; not a law of the model | small lenses, every single edit | yes | every case daily and before a release; random cases on changes to the crate |
| PutGet, tables | argued, not proved | small lenses, every single edit | yes | every case daily and before a release; random cases on changes to the crate |
| PutTwice | follows from GetPut, PutGet and Congruence, of which Congruence and PutGet for tables are not proved | small lenses, every single edit | yes | every case daily and before a release; random cases on changes to the crate |
| Totality and Congruence | argued, not proved | small lenses, every single edit | yes | every case daily and before a release; random cases on changes to the crate |
| Laws of tree restriction | follows from the rows above | small lenses, every single edit | yes | every case daily and before a release; random cases on changes to the crate |
| Fields that children hold | reference model; the second statement by construction in production, as for PutGet | programs of up to two operations on small records | programs of three to five operations | every change; four and five operations on changes to the crate |
| Merging complements | reference model | every triple from three small sets of entries | yes | every change |

## Limits

- The reference model's graph put has no last step. It accepts the view shown under [When put refuses](#when-put-refuses), and get of the source it returns does not show that view. Agreement with production is claimed for the inputs that the tests compare.
- Put can refuse an unedited view if the source breaks a declaration of its schema, for instance when a required value is missing. Get does not check these declarations.
- The search for a source can miss one that exists. In particular, put does not look for an input of a transform that has no inverse, and it can fail to solve two transforms whose conditions read each other's results.
- JSON does not hold every tree. A tagged record under a key that the schema types as a scalar, for instance, reads back differently, and an unedited view of such a source can be refused or can return another source.
- Table put and `EditLens::put_edit` do not run get on the source they return.
