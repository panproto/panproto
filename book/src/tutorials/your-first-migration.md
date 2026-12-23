# Your first migration

A diff reports that `age` disappeared and `years` appeared. A [migration](../glossary.md#migration) says that the two correspond: it maps each vertex and edge of the old schema to one in the new schema. You will write that mapping, check it, and convert Alice forward and back. Work in the `my-first-schema` project from [Your first schema](./your-first-schema.md).

## Map the old schema to the new one

Save this program as `src/migration.ts`. It maps the edges as well as the vertices, because a field whose renamed edge is left unmapped is dropped from the output, and the existence check does not report that.

```ts
import assert from 'node:assert/strict';
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const atproto = p.protocol('atproto');

function userSchema(numericField: 'age' | 'years') {
  return atproto.schema()
    .vertex('user', 'object')
    .vertex('user.name', 'string')
    .vertex(`user.${numericField}`, 'integer')
    .edge('user', 'user.name', 'prop', { name: 'name' })
    .edge('user', `user.${numericField}`, 'prop', { name: numericField })
    .required('user', [
      { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
    ])
    .build();
}

const v1 = userSchema('age');
const v2 = userSchema('years');

const mapping = p.migration(v1, v2)
  .map('user', 'user')
  .map('user.name', 'user.name')
  .map('user.age', 'user.years')
  .mapEdge(
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
  )
  .mapEdge(
    { src: 'user', tgt: 'user.age', kind: 'prop', name: 'age' },
    { src: 'user', tgt: 'user.years', kind: 'prop', name: 'years' },
  );

const existence = p.checkExistence(v1, v2, mapping);
if (!existence.valid) {
  throw new Error(JSON.stringify(existence.errors));
}

const compatibility = p.diffFull(v1, v2).classify(atproto);
const migration = mapping.compile();
const original = { name: 'Alice', age: 30 };
const converted = migration.liftJson(original, 'user');
const { view, complement } = migration.getJson(original, 'user');
const restored = migration.putJson(view, complement, 'user');

assert.deepEqual(restored, original);
console.log('existence valid?', existence.valid);
console.log('compatible?', compatibility.isCompatible);
console.log('converted:', converted);
console.log('round trip:', restored);

migration[Symbol.dispose]();
v1[Symbol.dispose]();
v2[Symbol.dispose]();
p[Symbol.dispose]();
```

## Run the program

```sh
npx tsx src/migration.ts
```

```text
existence valid? true
compatible? false
converted: { name: 'Alice', years: 30 }
round trip: { age: 30, name: 'Alice' }
```

## Read the result

The existence check passes, so the mapping can be compiled into a function on records. The compatibility classifier still reports a breaking change, because it compares the two schemas alone and sees a field removed; it does not read your mapping.

`getJson` returns the converted record, called the view, together with a [complement](../glossary.md#complement). The complement holds what `putJson` needs to rebuild the old record from the view. The assertion confirms that the rebuilt record equals the original. Key order differs, which `deepEqual` ignores.

## Next

[Schema version control](./schema-vcs-basics.md) records two versions of a schema as commits.
