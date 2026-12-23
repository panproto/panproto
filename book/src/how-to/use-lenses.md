# Use lenses

Use a lens when you need to edit the converted record and carry the edit back to the original. A [lens](../glossary.md#lens) has two directions: `get` turns a source record into a view plus a [complement](../glossary.md#complement), and `put` turns an edited view and that complement back into a source record. You need the [TypeScript SDK](./install/index.md#typescript).

## Get, edit and put

A compiled [migration](./build-migration.md) is one source of a lens:

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const atproto = p.protocol('atproto');

const user = (field: string) => atproto.schema()
  .vertex('user', 'object')
  .vertex('user.name', 'string')
  .vertex('user.age', 'integer')
  .edge('user', 'user.name', 'prop', { name: field })
  .edge('user', 'user.age', 'prop', { name: 'age' })
  .build();

const oldSchema = user('name');
const newSchema = user('display_name');
const age = { src: 'user', tgt: 'user.age', kind: 'prop', name: 'age' };

using migration = p.migration(oldSchema, newSchema)
  .map('user', 'user')
  .map('user.name', 'user.name')
  .map('user.age', 'user.age')
  .mapEdge(
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'name' },
    { src: 'user', tgt: 'user.name', kind: 'prop', name: 'display_name' },
  )
  .mapEdge(age, age)
  .compile();

const { view, complement } = migration.getJson({ name: 'Alice', age: 30 }, 'user');
console.log(view);

const edited = { ...(view as object), display_name: 'Alicia' };
console.log(migration.putJson(edited, complement, 'user'));
```

```text
{ age: 30, display_name: 'Alice' }
{ age: 30, name: 'Alicia' }
```

`put` is defined only for some views. It refuses, for instance, an edit to a field that was [computed from other fields](./lens-dsl.md#transform-field-values). Use each complement with the `get` that produced it: if the source record changes, call `get` again. A complement made with a different source schema is refused with `ComplementMismatch`. Complements taken before 0.78.1 are not supported; see [Upgrade](./upgrade.md).

Lenses also come from [lens documents](./lens-dsl.md) and from `p.lens(oldSchema, newSchema)`, which generates one (with the limits listed in [Convert data](./convert-data.md)). Both give a handle with the same `getJson` and `putJson`.

## Apply one lens after another

To go through an intermediate version, apply `get` twice and keep both complements. Put them back in the reverse order. With `first` renaming `name` to `display_name` and `second` renaming it on to `full_name`:

```ts
const one = first.getJson({ name: 'Alice' }, 'user');
const two = second.getJson(one.view, 'user');

const middle = second.putJson({ full_name: 'Alicia' }, two.complement, 'user');
const source = first.putJson(middle, one.complement, 'user');
```

`source` is `{ name: 'Alicia' }`.

The SDK also has composing calls, with limits in 0.79.0. `p.composeLenses(l1, l2)` requires the target schema of `l1` to equal the source schema of `l2`. A migration returned by `p.compose` keeps the source schema of the first migration and the target schema of the second, so `liftJson` and `getJson` check records against those two schemas. The schema between them, the target of the first migration and the source of the second, is not checked. `chainA.compose(chainB)` composes [protolens chains](./protolenses.md), but instantiating the result fails when it needs more than one stage.

## Check the round-trip laws

```ts
using lens = p.lens(oldSchema, newSchema);
const instance = p.parseJson(oldSchema, '{"name":"Alice","age":30}');
console.log(lens.checkLaws(instance._bytes));
```

```text
{ holds: true, violation: null }
```

`checkLaws` checks, on that one record, that putting an unchanged view returns the source (GetPut), that getting after a put returns the edited view (PutGet), and three related conditions over single edits of the view. `checkGetPut` and `checkPutGet` run one law each. The `_bytes` field is internal to the SDK and may change. [Lenses and complements](../explanation/lenses-roundtrip.md#round-trip-laws) states the laws.
