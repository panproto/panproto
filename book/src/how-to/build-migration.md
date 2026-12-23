# Build a migration

Use a migration when you can say which vertices and edges of an old schema correspond to which in a new one, and you want records converted accordingly. The commands read [panproto schema JSON](./define-schema/index.md#write-schema-json), and the TypeScript example needs the [SDK](./install/index.md#typescript).

The examples use `v1.json`, a `user` object with `name` and `age`, and `v2.json`, the same object with `name`, `years` and `email`.

## Find a mapping

`schema auto-migrate` proposes a mapping:

```sh
schema auto-migrate schemas/v1.json schemas/v2.json
```

```text
Found total morphism (quality: 0.594, bounds: [0.594, 0.594]):

Apex: 3 of 3 vertices (100.0% coverage), 2 edges

Vertex map:
  user -> user
  user.age -> user.years
  user.name -> user.name

Edge map:
  user->user.age (prop) age -> user->user.years (prop) years
  user->user.name (prop) name -> user->user.name (prop) name
```

The result is a [span](../glossary.md#span). Its apex is the part of the old schema that found a counterpart, and the two maps lead from the apex into the old and new schemas. When the apex covers the whole old schema the mapping is total; otherwise the report gives the coverage and the unmatched vertices are absent from the map. The names are proposals, so read them before you use them.

| Flag | Effect |
|---|---|
| none | Accepts a partial mapping; fails if nothing matches |
| `--total` | Fails unless every source vertex and edge is mapped |
| `--span` | Also accepts an empty mapping; cannot be combined with `--total` |
| `--monic` | Forbids two source vertices from sharing a target vertex (edges may still share one) |
| `--json` | Writes the mapping from the apex to the new schema to stdout |

Equal quality bounds mean that the search proved the score optimal. Compare scores only between answers for the same source schema. [Finding correspondences](../explanation/morphism-search.md) explains why an optimal partial answer can drop a vertex though a total one exists.

Save a mapping, keeping `--monic` so that `lift` never has to combine two source values:

```sh
schema auto-migrate schemas/v1.json schemas/v2.json --monic --json \
  > migrations/v1-to-v2.json
```

The JSON omits the coverage and the bounds, so read the report first.

From Rust, [`find_span`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/fn.find_span.html) runs the same search. `SchemaSpan::is_total` checks edges as well as vertices, which `apex_coverage` does not.

```rust,no_run
use panproto_mig::{SearchOptions, find_span};
use panproto_schema::{Protocol, Schema};

fn search(
    source: &Schema,
    target: &Schema,
    protocol: &Protocol,
) -> Result<(), panproto_mig::SpanError> {
    let options = SearchOptions {
        monic: true,
        ..SearchOptions::default()
    };
    let span = find_span(source, target, protocol, &options)?;

    println!("coverage: {:.1}%", span.apex_coverage * 100.0);
    println!("quality bounds: {:?}", span.quality_bounds);
    println!("total: {}", span.is_total());
    println!("vertex map: {:?}", span.right.vertex_map);
    Ok(())
}
```

`SearchOptions::hard_pins` fixes correspondences that the search may not change. A pin that cannot be honored can force its source vertex out of the apex.

## Check the mapping

```sh
schema check \
  --src schemas/v1.json \
  --tgt schemas/v2.json \
  --mapping migrations/v1-to-v2.json \
  --typecheck
```

```text
Migration is valid. All existence conditions satisfied.
Migration type-check: OK
```

The check validates the entries that the mapping contains against both schemas and the source schema's [protocol](../glossary.md#protocol). A mapping that covers only part of the source also passes, and so does one that maps two vertices but leaves the edge between them out.

## Apply the migration

```sh
echo '{"name":"Alice","age":30}' > data/user.json
schema lift \
  --migration migrations/v1-to-v2.json \
  --src-schema schemas/v1.json \
  --tgt-schema schemas/v2.json \
  data/user.json
```

```text
{
  "name": "Alice",
  "years": 30
}
```

Fields that the mapping does not cover are left out of the output. The default `--direction restrict` moves a record from the old schema to the new one, and so do `sigma` and `pi`; [Migrations and moving data](../explanation/migrations-as-morphisms.md#lift-directions) says how the three differ. `lift` does not run expressions written in the mapping's `expr_resolvers` field, so use a [lens document](./lens-dsl.md#transform-field-values) to change values.

## Build the mapping in TypeScript

Map every edge as well as every vertex:

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const atproto = p.protocol('atproto');

const user = (field: string) => atproto.schema()
  .vertex('user', 'object')
  .vertex('user.name', 'string')
  .edge('user', 'user.name', 'prop', { name: field })
  .build();

const oldSchema = user('name');
const newSchema = user('display_name');

const builder = p
  .migration(oldSchema, newSchema)
  .map('user', 'user')
  .map('user.name', 'user.name')
  .mapEdge(
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'display_name' },
  );

const report = p.checkExistence(oldSchema, newSchema, builder);
if (!report.valid) throw new Error(JSON.stringify(report.errors));

using migration = builder.compile();
console.log(migration.liftJson({ name: 'Alice' }, 'user'));
```

```text
{ display_name: 'Alice' }
```

## Classify compatibility

A valid mapping can still be a breaking change. To classify the change itself, run:

```sh
schema compat schemas/v1.json schemas/v2.json --protocol atproto
```

Exit code 0 means no breaking change, 1 means at least one, and 2 means a usage or load error. `--format json` gives machine-readable output, and [Gate breaking changes in CI](./ci/index.md) uses the codes.
