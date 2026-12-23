# Convert data

Use `schema data convert` to move JSON records from one schema to another without writing a mapping. You need two [panproto schema JSON](./define-schema/index.md#write-schema-json) files under one protocol.

panproto generates a [lens](../glossary.md#lens) between the schemas and applies its forward direction to each record. It covers added fields with defaults. In 0.79.0 it does not apply field renames: the generated lens has no steps for them, and the output keeps the old name with exit code 0. Compare the output's field names with the target schema, and use [a migration](./build-migration.md) or [a lens document](./lens-dsl.md) for renames.

## Convert one file

Here `user-v2.json` adds a `status` field to the `name` and `age` of `user-v1.json`:

```sh
schema data convert --protocol atproto \
  --from schemas/user-v1.json \
  --to schemas/user-v2.json \
  --defaults status=active \
  data/user.json -o data/user-v2.json
```

```text
{
  "age": 30,
  "name": "Alice",
  "status": "active"
}
```

Without `-o` the result goes to stdout. `--defaults` takes comma-separated `key=value` pairs, and every value is read as a string. A key is matched against an added target vertex, then an added field name, then a vertex kind. A default that matches nothing, or more than one thing, is an error.

## Convert a directory

```sh
schema data convert --protocol atproto \
  --from schemas/user-v1.json \
  --to schemas/user-v2.json \
  data/users -o data/users-v2
```

```text
  [3/3] c.json... skipped (failed to parse JSON from data/users/c.json)
Done: 2 converted, 1 skipped
```

The command reads the `*.json` files directly inside the directory. It exits 0 even when it skips files, so read the counts in scripts. It does not check every value against the schema: a string in an integer field is converted unchanged.

## Remove a field

Automatic generation requires every source field to have a counterpart, so removing one fails with `no morphism found between schemas`. Generate a chain at the `lenient` stringency, which allows drops, read its steps, and pass it to `convert`:

```sh
schema lens generate --protocol atproto \
  schemas/user-v1.json schemas/user-v3.json \
  --stringency lenient --chain --save drop-age.json

schema data convert --protocol atproto \
  --from schemas/user-v1.json \
  --to schemas/user-v3.json \
  --chain drop-age.json \
  data/user.json
```

A saved chain does not contain the schemas, so `--from` and `--to` are still required, and `--defaults` cannot change it. `--chain` does not accept the artifact written by `schema lens compile`; apply that with [`schema lens apply`](./lens-dsl.md).

## Convert backward

`--direction backward` has only the converted record to work from. It succeeds for a lens that loses nothing and fails otherwise, for instance on a field that the forward conversion added. To restore dropped data, keep the [complement](../glossary.md#complement) from an SDK conversion, as below.

## Convert from TypeScript

```ts
using lens = p.lens(oldSchema, newSchema);
const { view, complement } = lens.getJson(record, 'user');
const restored = lens.putJson(view, complement, 'user');
```

Here `'user'` is the vertex at which the record is rooted. `p.lens` generates the same kind of lens as the command, with the same limit on renames.

## Check the round-trip laws

`checkLaws` runs the lens's laws on one record. It takes an encoded instance, which you get from the `_bytes` field (an internal field, so it may change):

```ts
const instance = p.parseJson(oldSchema, JSON.stringify(record));
const result = lens.checkLaws(instance._bytes);
if (!result.holds) throw new Error(result.violation ?? 'lens law failed');
```

A pass applies to that record. It also does not show that the output has the field names you wanted. `schema lens verify DATA SCHEMA --protocol P` is a different check: it builds a lens from the schema to itself (the report says `0 step(s)`), so it says nothing about a conversion.
