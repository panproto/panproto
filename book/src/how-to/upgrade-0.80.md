# Upgrade from 0.79 to 0.80

Release 0.80 lets a migration sever an edge, so that a field whose subtree reaches a vertex another field also uses can be dropped, and makes the composite of two migrations a migration whose get is theirs in sequence, or a refusal. [Restriction and contraction](../correctness/restrict-and-contraction.md#L-restrict-and-contraction-17) states and proves both. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change.

## Dropping a field whose contents are used elsewhere

A migration that leaves a vertex out joins what lies below it to the nearest vertex above it that stays, and refuses a record when the target schema has no edge for that. To drop what lies below instead, sever the edge into the vertex. The complement keeps the subtree, and `put` restores it.

```python
from panproto import MigrationBuilder

builder = MigrationBuilder()
for vertex in ("note:body", "note:body.text"):
    builder.map_vertex(vertex, vertex)
builder.sever("note:body", "note:body.tags", "prop", "tags")
migration = builder.build()
assert len(migration.to_dict()["severed"]) == 1
```

In a migration document the field is `severed`, a list of edges, and it is absent when there are none. [`Migration`](https://docs.rs/panproto-mig/latest/panproto_mig/migration/struct.Migration.html) and [`CompiledMigration`](https://docs.rs/panproto-inst/latest/panproto_inst/struct.CompiledMigration.html) have a `severed` field, so a Rust struct literal without `..` needs it. A severed edge is an edge of the source schema with no image of its own; compiling a migration refuses any other.

`remove_field` severs the edges into the field. A lens generated from a schema diff or from two schemas severs an edge into a removed vertex where no contraction through it resolves. Both give a view where they refused before; on every other record the view is unchanged, except that a removed field no longer reappears at the level above when the target schema happens to have an edge for it there. To hoist instead, use `hoist_field`, or `drop_sort`, which contracts as before. A complement taken through a lens that now severs an edge names the earlier lens, and is refused: take it again.

## Composing migrations

[`compose`](https://docs.rs/panproto-mig/latest/panproto_mig/fn.compose.html) and `compose_with_report` take the three schemas, since the composite depends on what each migration does with the edges it does not name.

```text
compose(&m1, &m2)                  // 0.79
compose(&m1, &m2, &s, &t, &u)      // 0.80
```

A composite names every vertex and edge that stays and severs every other edge between vertices the first migration keeps. Where no one migration has the get of the two in sequence, composition returns [`ComposeError::Inexpressible`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeError.html) with a [`ComposeRefusal`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeRefusal.html) that says why; run the two in sequence instead. `ComposeError::EdgeNotInDomain` is removed: nothing returned it.

| Surface | 0.79 | 0.80 |
|---|---|---|
| Python | `compose_migrations(m1, m2)` | `compose_migrations(m1, m2, src_schema, mid_schema, tgt_schema)` |
| C | `pp_mig_compose` chained the maps of any two handles | both handles carry their schemas, which must meet; the result carries the outer two |
| TypeScript | `composeMigrations` chained the maps | refuses schemas that do not meet, and pairs with no composite |
| Swift | `Migration.composed(with:)`, `+`, `pipeline(_:)`, `isComposable(with:)` | compile both and compose the handles |
| Haskell | `composeMigrationsPure`, `(<>)`, `pipeline` | `composeMigrations` on two compiled migrations |

Composing compiled migrations in C and WASM kept neither coercions nor the edges that a migration drops between vertices it keeps. It keeps both now, and refuses field transforms, predicates and expansions.

Composing a path of commits composes between the schemas of its commits, and fails where two steps have no composite.

A hyper-edge map names which hyper-edges correspond and retargets no fan; a fan resolver does. The composite's fan resolver is computed from the two fan resolvers alone, where it was keyed through the hyper-edge maps.

## Chains of lens steps

A chain has the get and the put of its steps in sequence. Its migration is read through the steps: a vertex that a step removes is not paired with one that another step adds, and the data of a dropped edge is nested under added vertices only where a step says so, as `nest_field` does. A chain of `add_sort`, `add_edge` and `drop_edge` steps that relied on nesting being inferred uses `nest_field` instead. A chain whose steps no one migration composes is refused by `ProtolensChain::instantiate` with `LensError::NotSingleStage`, and is a lens of several stages elsewhere.

In Python, `chain.instantiate` returns a `Lens` for every chain that has one, where it refused most chains of two or more steps. `Lens.stage_count` says of how many stages. The complement is one value, and `Complement.to_dict` gives `{"stages": [...]}` for a lens of several stages.

In C and TypeScript, instantiating and composing return such a lens where they refused it. The operations of a lens take it; those of a compiled migration refuse it, in C with `NotSingleStage`. The typed complements of the Swift and Haskell bindings hold the complement of a lens of one stage. The Haskell decoder reports a serialization error when it receives a staged complement.

The name of the step that `remove_field` gives is `remove_sort_<field>`, where it was `drop_sort_<field>`. A complement taken through a chain that removes vertices and adds others names the earlier migration, and is refused: take it again.

A default that a step adds is a field of the parent node. If a later step changes the default's edge or its leaf, or adds a competing edge for the same parent field, both fused and staged instantiation refuse the chain with `LensError::DefaultFieldChanged`. The error names the step that added the default and the step that changed its placement.

## Views that move a node

Put refuses a graph or tree view in which a node has another anchor and a dropped edge ended at the node under its old one. It also refuses a table view that moves a row at either endpoint of a dropped pair when both rows are present. The refusal is `PutDomainError::ResidueEndpointMoved`, the variant with index 14. It names the node or row, the edge, and the restored anchor or table. To replace the element, remove it and add another.

## Inverting

`invert` refuses a migration that severs an edge.
