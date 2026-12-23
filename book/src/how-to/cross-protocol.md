# Translate across protocols

Use this guide when the source and target schemas belong to different [protocols](../glossary.md#protocol) and you can say how their parts correspond. panproto can convert records along such a mapping. It does not write target-language documents such as a complete OpenAPI file, and it has no automatic translation between the constraint systems of two protocols.

## Map two schemas in TypeScript

This program maps a [JSON Schema](https://json-schema.org/) document to a hand-built [OpenAPI](https://www.openapis.org/) schema graph. It runs in the project from [Your first schema](../tutorials/your-first-schema.md).

```ts
import assert from 'node:assert/strict';
import { Panproto } from '@panproto/core';

const p = await Panproto.init();

// Register the source protocol before running its existence check.
p.protocol('json-schema');
const openapi = p.protocol('openapi');

const source = p.parseSchemaDocument('json-schema', {
  title: 'User',
  type: 'object',
  properties: {
    name: { type: 'string' },
    age: { type: 'integer' },
  },
  required: ['name'],
});

const target = openapi.schema()
  .vertex('user', 'object')
  .vertex('user.displayName', 'string')
  .vertex('user.years', 'integer')
  .edge('user', 'user.displayName', 'prop', { name: 'displayName' })
  .edge('user', 'user.years', 'prop', { name: 'years' })
  .build();

const mapping = p.migration(source, target)
  .map('root', 'user')
  .map('root.name', 'user.displayName')
  .map('root.age', 'user.years')
  .mapEdge(
    { src: 'root', tgt: 'root.name', kind: 'prop', name: 'name' },
    {
      src: 'user',
      tgt: 'user.displayName',
      kind: 'prop',
      name: 'displayName',
    },
  )
  .mapEdge(
    { src: 'root', tgt: 'root.age', kind: 'prop', name: 'age' },
    { src: 'user', tgt: 'user.years', kind: 'prop', name: 'years' },
  );

const existence = p.checkExistence(source, target, mapping);
if (!existence.valid) {
  throw new Error(JSON.stringify(existence.errors));
}

const migration = mapping.compile();
const converted = migration.liftJson({ name: 'Alice', age: 30 }, 'root');

assert.deepEqual(converted, { displayName: 'Alice', years: 30 });
console.log('existence valid?', existence.valid);
console.log('converted:', converted);

migration[Symbol.dispose]();
source[Symbol.dispose]();
target[Symbol.dispose]();
p[Symbol.dispose]();
```

```text
existence valid? true
converted: { displayName: 'Alice', years: 30 }
```

`parseSchemaDocument` reads the JSON Schema and roots it at `root`. The mapping lists every vertex and edge. `checkExistence` validates the mapping against the rules of the source schema's protocol only, so it is not evidence that the result is valid under both. Test the forward result against your own expectations, as the assertion does; the example does not show a reverse conversion.

## Map two schemas on the command line

`auto-migrate`, `check` and `lift` read the protocol from each schema file, so they also accept schemas from two protocols:

```sh
schema auto-migrate source.json target.json --json > mapping.json
schema check --src source.json --tgt target.json --mapping mapping.json
schema lift --migration mapping.json \
  --src-schema source.json --tgt-schema target.json user.json
```

For the two schemas above, written as [schema JSON](./define-schema/index.md#write-schema-json), `lift` turns `{"name":"Alice","age":30}` into `{"displayName":"Alice","years":30}`. The same source-protocol limit on `check` applies.

The commands that take `--protocol`, such as `schema data convert` and `schema lens generate`, load both schemas under that one protocol. Do not use them across protocols.

## Build a bridge for a larger pair

For many schemas, translate both formats into one shared protocol and write the conversion there:

1. [Add a protocol](./build-protocol.md) whose theory covers what both formats share.
2. Parse each source format with its own parser and translate the resulting schema into the shared protocol.
3. [Build a migration](./build-migration.md) or [a lens](./use-lenses.md) between the translated schemas.
4. Parse source records, convert them, and write them out with the target format's emitter.

The translations in steps 2 and 4 are code you write for each format; panproto does not infer them from sort names that two theories happen to share. A [theory composition](../explanation/schemas-as-theories.md#composing-theories) compiled with the theory DSL gives you the shared theory, though compiling it neither registers a protocol nor translates any existing schema.

Test each stage on its own: parsing into the shared protocol, the round-trip laws of the conversion, and whether the target format's parser accepts your output. List the constraints that the shared protocol cannot express and handle them yourself, because no command reports all such losses.
