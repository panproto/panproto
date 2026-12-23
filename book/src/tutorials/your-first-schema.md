# Your first schema

You will build a `User` schema with the [TypeScript](https://www.typescriptlang.org/) SDK and validate two records against it. You need [Node.js](https://nodejs.org/) 20 or later.

## Set up

Create a project that uses ES modules, then install the SDK and [tsx](https://tsx.is/), which runs TypeScript files directly. The program uses top-level `await`, which fails without the `type=module` setting.

```sh
mkdir -p my-first-schema/src
cd my-first-schema
npm init -y
npm pkg set type=module
npm install @panproto/core tsx
```

## Build the schema and check records

Save this program as `src/main.ts`:

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const atproto = p.protocol('atproto');

const schema = atproto.schema()
  .vertex('user', 'object')
  .vertex('user.name', 'string')
  .vertex('user.age', 'integer')
  .edge('user', 'user.name', 'prop', { name: 'name' })
  .edge('user', 'user.age', 'prop', { name: 'age' })
  .required('user', [
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
  ])
  .build();

const alice = p.parseJson(schema, JSON.stringify({ name: 'Alice', age: 30 }));
const missingName = p.parseJson(schema, JSON.stringify({ age: 30 }));

console.log('Alice:', alice.validate());
console.log('Missing name:', missingName.validate());
console.log('JSON:', new TextDecoder().decode(alice.toJson()));

schema[Symbol.dispose]();
p[Symbol.dispose]();
```

## Run the program

```sh
npx tsx src/main.ts
```

```text
Alice: { isValid: true, errors: [] }
Missing name: {
  isValid: false,
  errors: [
    'required_edge at node 0: missing required edge user -> user.name (prop name)'
  ]
}
JSON: {"age":30,"name":"Alice"}
```

The `atproto` [protocol](../glossary.md#protocol) says which vertex kinds and edges are allowed. Under those rules the program builds a [schema](../glossary.md#schema): one `object` vertex, two value vertices, and a `prop` edge to each. The `required` call makes `name` mandatory, so the second record fails at its root, node 0.

Each call to `vertex`, `edge` or `required` returns a new builder, and `build()` returns the finished schema. The SDK object and the schema hold [WebAssembly](https://webassembly.org/) memory, which the last two lines release. A parsed [instance](../glossary.md#instance), such as `alice`, needs no release.

## Next

[Your first migration](./your-first-migration.md) renames `age` to `years` and converts Alice.
