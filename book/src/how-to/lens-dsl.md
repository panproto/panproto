# Write a lens document

A lens document lists the changes between two versions as steps, in JSON, YAML or [Nickel](https://nickel-lang.org/). Use one to rename fields or change values. You need the `schema` command or the [TypeScript SDK](./install/index.md#typescript). The [lens DSL reference](../reference/lens-dsl.md) lists every step and body form.

## Write the document

This document renames a property. Save it as `rename.json`:

```json
{
  "id": "dev.example.user-v1-to-v2",
  "description": "Rename the user name property",
  "source": "dev.example.user.v1",
  "target": "dev.example.user.v2",
  "steps": [
    { "rename_field": { "old": "name", "new": "display_name" } }
  ]
}
```

Field steps apply to the children of one vertex, `record:body` unless you say otherwise (`--body-vertex` on the command line, the second argument in the SDKs).

## Compile and apply on the command line

`user-v1.json` is a [schema JSON](./define-schema/index.md#write-schema-json) with `record:body` and two properties, `name` and `age`.

```sh
schema lens compile rename.json --body-vertex record:body --out compiled.json

echo '{"name":"Alice","age":30}' > user.json
schema lens apply compiled.json user.json \
  --protocol atproto \
  --schema user-v1.json
```

```text
{
  "age": 30,
  "display_name": "Alice"
}
```

Add `--direction backward` to turn the view back; without `--complement` this works only for a lens that loses nothing, such as this rename. The compiled file records the steps in execution order.

In 0.79.0, `schema lens apply` and the TypeScript SDK run a single stage, so in general a document with two or more steps compiles but fails to apply there, with `lens path has 2 normal-form groups; one is required`. Python also accepts several steps, provided that none of them transforms a value. Split a longer change into several documents and apply them in turn, or run all stages from Rust, as shown below.

## Compile and apply in TypeScript

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const schema = p.protocol('atproto').schema()
  .vertex('record:body', 'object')
  .vertex('record:body.name', 'string')
  .edge('record:body', 'record:body.name', 'prop', { name: 'name' })
  .build();

const document = {
  id: 'dev.example.rename',
  source: 'v1',
  target: 'v2',
  steps: [{ rename_field: { old: 'name', new: 'display_name' } }],
};

using chain = p.compileLensDocument(document, 'record:body');
using lens = chain.instantiate(schema);

const { view, complement } = lens.getJson({ name: 'Alice' }, 'record:body');
console.log(view);
console.log(lens.putJson({ display_name: 'Bo' }, complement, 'record:body'));
```

```text
{ display_name: 'Alice' }
{ name: 'Bo' }
```

`compileLensDocument` takes an object, text or UTF-8 bytes; pass `'yaml'` as a third argument for YAML. It does not take Nickel or a `symmetric` body.

`chain.toJson()` is a summary that drops value changes, and `fromJson` does not accept it. Keep the document and compile it again.

## Transform field values

`apply_expr` rewrites one field with an [expression](../reference/expression-language.md). Give an `inverse` if edits to the new value must be carried back, and declare `coercion: 'iso'` only if the two expressions undo each other on every value.

```ts
const counter = p.protocol('atproto').schema()
  .vertex('record:body', 'object')
  .vertex('record:body.count', 'integer')
  .edge('record:body', 'record:body.count', 'prop', { name: 'count' })
  .build();

using inc = p.compileLensDocument({
  id: 'dev.example.increment',
  source: 'v1',
  target: 'v2',
  steps: [{ apply_expr: {
    field: 'count',
    expr: 'add count 1',
    inverse: 'sub count 1',
    coercion: 'iso',
  } }],
}, 'record:body');
using incLens = inc.instantiate(counter);

const got = incLens.getJson({ count: 4 }, 'record:body');
console.log(got.view);
console.log(incLens.putJson({ count: 10 }, got.complement, 'record:body'));
```

```text
{ count: 5 }
{ count: 9 }
```

`compute_field` writes a new value computed from sibling fields. The schema you instantiate against must already declare the target field:

```ts
const totals = p.protocol('atproto').schema()
  .vertex('record:body', 'object')
  .vertex('record:body.count', 'integer')
  .vertex('record:body.double_count', 'integer')
  .edge('record:body', 'record:body.count', 'prop', { name: 'count' })
  .edge('record:body', 'record:body.double_count', 'prop', { name: 'double_count' })
  .build();

using dbl = p.compileLensDocument({
  id: 'dev.example.double',
  source: 'v1',
  target: 'v2',
  steps: [{ compute_field: {
    target: 'double_count',
    expr: 'mul count 2',
    coercion: 'projection',
  } }],
}, 'record:body');
using dblLens = dbl.instantiate(totals);

console.log(dblLens.getJson({ count: 4 }, 'record:body').view);
```

```text
{ count: 4, double_count: 8 }
```

An edit to `double_count` is refused, because there is no way to derive a new `count` from it. The rules for what `put` returns are in [Field values under put](../reference/lens-dsl.md#field-values-under-put).

A transform reads the fields of the vertex it is attached to, so attach it to the parent of the fields it needs. An expression that fails or exceeds the [resource limits](../reference/resource-limits.md) fails the conversion of that record, so test boundary values of division, parsing and indexing. `chain.fieldTransforms()` lists the transforms that compilation kept.

## Compile files from Rust

[`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl/latest/panproto_lens_dsl/) also loads Nickel and resolves imports and named `compose` references in the same directory:

```rust,no_run
use std::path::Path;

let compiled = panproto_core::lens_dsl::load_and_compile(
    Path::new("lenses/user-v1-to-v2.ncl"),
    "record:body",
)?;

println!("{} structural steps", compiled.chain.steps.len());
println!("{} transform anchors", compiled.field_transforms.len());
# Ok::<(), panproto_core::lens_dsl::LensDslError>(())
```

`CompiledLens::instantiate` returns a `LensPath` with one lens per stage. Call `into_single` when you need one `Lens`; it fails for a path with more than one stage. The `auto` and `from_diff` bodies need `compile_with_schemas`. Compilation checks the document and the expression syntax, not whether an expression succeeds on your data.
