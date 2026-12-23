# Lenses and complements

A conversion that drops a field cannot be undone from its output alone. A *lens* solves this by saving what was dropped next to the converted record, so that you can edit the converted record and carry the edit back. This page explains what is saved, what the return trip promises, and when it refuses.

## An example

Take the migration from the `user` record with `name` and `age` to the one with only `display_name`. The function `get` converts a record and returns a view and a complement:

```text
get({"name": "Alice", "age": 30})
  view:        {"display_name": "Alice"}
  complement:  1 dropped node, 1 dropped arc
```

The **view** is the converted record. The **complement** holds what the view left out, here the node for `age` and the arc that attached it to the record. We now change the name in the view and call `put` with the edited view and the same complement:

```text
put({"display_name": "Alice B."}, complement)
  {"name": "Alice B.", "age": 30}
```

The result is a record of the old schema that has the new name, and `put` has restored the age from the complement.

## Get and put

A **lens** from a source schema $S$ to a view schema $V$ consists of two functions:

$$
\begin{aligned}
\mathsf{get} &: S \to V \times C \\
\mathsf{put} &: V \times C \rightharpoonup S
\end{aligned}
$$

Here $S$ and $V$ also stand for the sets of records of the two schemas, and $C$ is the set of complements. The half arrow says that `put` is partial: for some pairs it returns an error. Lenses come from work on updating a data source through a view of it [@foster2007combinators], and the idea of holding the rest of the source fixed during an update is older [@bancilhonspyratos1981update].

A compiled migration gives a lens. `get` runs the migration and records what it drops, and `put` runs it backward and fills in the gaps from the complement. A lens can also change values. If `get` applies an expression to a field, the lens may include a second expression that `put` applies on the way back.

Lenses work on all three forms of data, that is, on trees, tables and graphs.

## Round-trip laws

Two laws say what "carry the edit back" means. The first says that if you do not edit the view, you get the original record back:

$$
\mathsf{put}(\mathsf{get}(s)) = s.
$$

It is called GetPut. The second says that if `put` accepts a view, then reading the result gives that view again. If $\mathsf{put}(v, c) = s'$, then

$$
\mathsf{get}(s') = (v, c') \quad \text{for some complement } c'.
$$

It is called PutGet, and it says that no part of an accepted edit is lost.

Both laws have conditions. GetPut, for instance, fails for one of two different records that have the same view and complement, and PutGet is tested but not proved for tables. The [Correctness](../correctness/lenses.md#the-laws) section gives the conditions.

The library function [`check_laws`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_laws.html) tests these laws on a record that you supply and on small edits of its view. A pass thus concerns that record and those edits only. The [Correctness](../correctness/lenses.md) section states what is known for all records.

### When `put` refuses

On trees and graphs, `put` returns an error if it cannot find a source record that satisfies PutGet. On every form of data, it returns an error if the view breaks one of its conditions or if the complement belongs to another lens. There are three common cases.

First, the complement may come from another lens. Each complement records the schemas and the migration that produced it. `put` compares them with its own and refuses a complement that does not match.

Second, the edited value may have no source. Suppose that the view shows `name` in upper case and that the lens lowers it on the way back. The view value `BOB` goes back to `bob`, which reads as `BOB` again. The view value `Bob` would also go back to `bob`, and PutGet would then fail, because reading `bob` gives `BOB`. `put` refuses it:

```text
the view is outside the domain of put: field __value__ of view element Node(1)
was edited but its transform has no inverse
```

Third, the edited structure may be ambiguous. If a node was added to the view at a place where two parts of the source could have produced it, `put` cannot choose between them.

`check_put_domain` lists the conditions that a view fails without running `put`. On a tree or a graph, a view that passes can still be refused, because `put` also reads its result back. Neither function checks that an edited value has the type its field declares, so validate a view that comes from outside your program against the view schema first.

## Lenses for many schemas

The rename from `name` to `display_name` makes sense for any record that has a field `name`. A **protolens** is a transformation written once in this general form. Given a schema, it checks its precondition and produces a lens for that schema. Applied to the `user` schema with `name` and `age`, the rename gives the lens above without the dropped field. Applied to a schema with `name` and `nickname`, it gives a lens that leaves `nickname` alone.

The precondition depends on the operation. Removing a field requires the field to exist, and for a schema that lacks it, the library returns an error that names the missing field. Renaming has no precondition, and leaves a schema without that field unchanged.

The idea behind the design is that a protolens should treat all schemas uniformly. If two schemas are related by a map, then the lenses that a protolens gives for them should be related in the same way. Category theory calls a family with this property *natural*. panproto does not check naturality when you apply a protolens, so use the law checks on the lenses you obtain.

Protolenses can be chained, and a chain is applied to a schema as one transformation. Most lenses are written this way, through the [lens documents](../how-to/lens-dsl.md) that list the steps in JSON, YAML or Nickel. The [combinator reference](../reference/lens-combinators.md) lists the available steps.

## Storing complements and keeping views in step

Store the complement if you need to convert back. The complement is a separate value that the view does not contain, and a dropped field cannot be restored without it.

A complement goes with one version of the migration. Since `put` refuses a complement from a different lens, a complement saved under one migration is of no use after the migration is edited.

Two views of one source can be kept in step. Two lenses whose source is the same schema form a *symmetric lens* [@hofmann2011symmetric]. An edit to one view goes back through the first lens to the shared source, and forward through the second to the other view. The two source schemas must be equal in every respect, including their annotations, or the library refuses to build the pair.

Edits can also be sent on their own. For long records, an *edit lens* translates a single change, such as setting a field or deleting a subtree, and updates the complement with it [@hofmann2012edit].

[Use lenses](../how-to/use-lenses.md) shows these operations in code.
