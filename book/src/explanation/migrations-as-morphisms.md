# Migrations and moving data

A migration says which parts of one schema correspond to which parts of another. Once that correspondence is written down, panproto can check it against both schemas and derive the conversion of records from it. This page describes the correspondence, the case where it covers only part of a schema, and the three ways in which data can move along it.

## An example

Take the `user` schema with the fields `name` and `age`, and a target schema whose `user` record has only `display_name`. The command `schema auto-migrate` proposes a correspondence:

```text
Vertex map:
  user -> user
  user.name -> user.display_name
```

It also maps the edge `name` to the edge `display_name`. Nothing corresponds to `user.age`. We save the result with `--json`, and `schema lift` applies it to a record:

```sh
schema lift --migration migration.json \
  --src-schema user-v1.json --tgt-schema user-v2.json record.json
```

With `{"name": "Alice", "age": 30}` in `record.json`, the output is

```json
{
  "display_name": "Alice"
}
```

## Maps of schemas

A **map of schemas** $f : S \to T$ sends each vertex of $S$ to a vertex of $T$ and each edge of $S$ to an edge of $T$. It must respect endpoints: if $f$ sends an edge $e$ to $e'$, then it sends the source of $e$ to the source of $e'$, and likewise for targets. In the example, the edge `name` runs from `user` to `user.name`, so its image must run from `user` to `user.display_name`, which it does.

panproto's [`compile`](https://docs.rs/panproto-mig/latest/panproto_mig/compile/fn.compile.html) function checks this condition on the part of the source that is mapped, and refuses a migration that breaks it. It then builds the tables that conversion uses. Each source edge goes to one target edge. A map of schemas thus cannot express a change that moves a field into a nested record, since one edge would have to become a path of two. Such a change needs a [lens document](../how-to/lens-dsl.md).

A migration can also carry expressions that change field values, for instance to convert an integer to a string. These apply to values after the structure has been matched.

### Partial correspondence as a span

The map in the example is not defined on `user.age`. We describe such a partial map with a third schema $A$, which contains the elements that have a counterpart and no others:

$$
\begin{CD}
S @<{\ell}<< A @>{r}>> T
\end{CD}
$$

This is a **span**. $A$ is its *apex*, and $\ell$ and $r$ are its *legs* [@johnsonrosebrugh2014spans]. Here $A$ has the vertices `user` and `user.name` and the edge between them. The left leg $\ell$ includes $A$ in the source schema, and the right leg $r$ sends `user.name` to `user.display_name`. Both legs are ordinary maps of schemas, defined on all of $A$.

A migration that covers the whole source schema is the special case $A = S$. We call it *total*. What lies in $S$ but outside $A$ is what the conversion drops, and [Lenses and complements](./lenses-roundtrip.md) shows how to keep it.

## Lift directions

Applying a migration to data is called **lifting**. The command `schema lift` has three directions. All of them take data of the source schema and return data of the target schema:

| Direction | What it does | What it requires |
|---|---|---|
| `restrict` (default) | Drops the data outside the apex and relabels the rest | A result that is valid in the target schema |
| `sigma` | Keeps all the data and relabels it | A counterpart for every element that the data uses |
| `pi` | For tables, joins the tables that are mapped to the same target table; for trees, relabels as `sigma` does | For tables, a source column for every target column; for trees, a one-to-one map |

On the example, `restrict` gives the output above, and `sigma` refuses the record:

```text
restrict failed: node 2 has anchor `user.age` that is neither remapped nor surviving
```

If the target schema also has the field `age`, then the map is total and one-to-one, and all three directions return `{"age": 30, "display_name": "Alice"}`. They differ in the other cases, which are clearest with tables. Suppose that a source schema has the tables `customers` and `vendors`, each with a column `email`, and that a map $f$ sends both tables to one table `contacts` and both columns to its column `email`. Then `sigma` returns the rows of the two tables together, and `pi` returns one row for each pair of a customer and a vendor with the same email address.

These operations come from the functorial account of data migration [@spivak2012functorial; @spivakwisnesky2015relational], where they are named with Greek letters. For a total map $f : S \to T$ there is one operation that moves data backward and two that move it forward:

$$
\Delta_f : T\text{-Inst} \to S\text{-Inst},
\qquad
\Sigma_f, \Pi_f : S\text{-Inst} \to T\text{-Inst}.
$$

$\Delta_f$ reads target data as source data: the contents of a source table $s$ are the contents of $f(s)$. In the example of the two tables, it gives `customers` and `vendors` each a copy of `contacts`. The two forward operations are determined by $\Delta_f$. For every instance $I$ of $S$ and $J$ of $T$, the maps of data from $\Sigma_f I$ to $J$ correspond one-to-one to the maps from $I$ to $\Delta_f J$, and the maps from $J$ to $\Pi_f I$ correspond one-to-one to the maps from $\Delta_f J$ to $I$. In the language of category theory, $\Sigma_f$ is the left adjoint of $\Delta_f$, and $\Pi_f$ is the right adjoint. Informally, $\Sigma_f$ adds only what the target schema forces, and $\Pi_f$ keeps every combination that is consistent.

panproto implements all three operations for table data, including maps that merge tables, under two conditions. $\Sigma_f$ is refused if it would have to make two different constants equal, and $\Pi_f$ requires $f$ to reach every target column. If $f$ does not reach some target column, $\Sigma_f$ fills it with *labelled nulls*, which are placeholders for unknown values.

For tree data, such as JSON records, the three operations as a matched set are available only when $f$ is total and one-to-one on vertices. Then $\Sigma_f$ and $\Pi_f$ are the same relabeling and $\Delta_f$ undoes it. The reason is that $\Delta_f$ along a map that merges two fields would have to put one node in two places, which a tree does not allow. The default direction, `restrict`, applies to trees with partial maps as well.

The [bindings reference](../reference/bindings.md#migration-direction) says which directions each language exposes.

## Compatibility

A map that respects endpoints can still lead to data that the target schema rejects. Suppose that the new version also requires a field `joined`, and that the old version has no such field. The map from `name` to `display_name` and from `age` to `age` is a valid map of schemas, but no record converted along it has a value for `joined`. `schema check` reports this without looking at any data:

```text
Migration check found 1 error(s):
  1. required field missing: vertex user, field joined
```

The check also covers constraints, for instance a maximum length that is shorter in the target than in the source. Since `compile` does not run this check, run `schema check` before you convert data.

Migrations compose. If $f$ goes from version 1 to version 2 and $g$ from version 2 to version 3, then the composite applies $f$ and then $g$, and drops every element whose image under $f$ is not mapped by $g$. A migration can be inverted if it maps vertices and edges one-to-one, covers both schemas, and changes values only by expressions that have an inverse. For any other migration, going back requires the data that was dropped.
