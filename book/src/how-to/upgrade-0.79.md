# Upgrade from 0.78 to 0.79

Release 0.79 lets a migration sever an edge, so that a field whose subtree reaches a vertex another field also uses can be dropped, and makes the composite of two migrations a migration whose get is theirs in sequence, or a refusal. [Restriction and contraction](../correctness/restrict-and-contraction.md#L-restrict-and-contraction-17) states and proves both. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change.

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
compose(&m1, &m2)                  // 0.78
compose(&m1, &m2, &s, &t, &u)      // 0.79
```

A composite names every vertex and edge that stays and severs every other edge between vertices the first migration keeps. Where no one migration has the get of the two in sequence, composition returns [`ComposeError::Inexpressible`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeError.html) with a [`ComposeRefusal`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeRefusal.html) that says why; run the two in sequence instead. `ComposeError::EdgeNotInDomain` is removed: nothing returned it.

| Surface | 0.78 | 0.79 |
|---|---|---|
| Python | `compose_migrations(m1, m2)` | `compose_migrations(m1, m2, src_schema, mid_schema, tgt_schema)` |
| C | `pp_mig_compose` chained the maps of any two handles | both handles carry their schemas, which must meet; the result carries the outer two |
| TypeScript | `composeMigrations` chained the maps | refuses schemas that do not meet, and pairs with no composite |
| Swift | `Migration.composed(with:)`, `+`, `pipeline(_:)`, `isComposable(with:)` | compile both and compose the handles |
| Haskell | `composeMigrationsPure`, `(<>)`, `pipeline` | `composeMigrations` on two compiled migrations |

Composing compiled migrations in C and WASM kept neither coercions nor the edges that a migration drops between vertices it keeps. It keeps both now, and refuses field transforms, predicates and expansions.

Composing a path of commits composes between the schemas of its commits, and fails where two steps have no composite.

A hyper-edge map names which hyper-edges correspond and retargets no fan; a fan resolver does. The composite's fan resolver is computed from the two fan resolvers alone, where it was keyed through the hyper-edge maps.

## Inverting

`invert` refuses a migration that severs an edge.
