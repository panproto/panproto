# Write lenses in the lens DSL

The lens DSL describes schema-level steps and value-level field transforms in Nickel, JSON, or YAML. Exactly one body variant, such as `steps`, `rules`, `compose`, `auto`, `from_diff`, or `symmetric`, may be present.

## Write a document

This JSON document renames one property key:

```json
{
  "id": "dev.example.user-v1-to-v2",
  "description": "Rename the user name property",
  "source": "dev.example.user.v1",
  "target": "dev.example.user.v2",
  "steps": [
    {
      "rename_field": {
        "old": "name",
        "new": "display_name"
      }
    }
  ]
}
```

Each step is a single-key object. `--body-vertex` supplies the parent vertex for field-level steps; its default is `record:body`.

## Compile and apply in TypeScript

The TypeScript handle retains both the structural chain and any value transforms:

```ts
using chain = p.compileLensDocument(
  document,
  'record:body',
  'json',
);
using lens = chain.instantiate(sourceSchema);

const { view, complement } = lens.getJson(
  inputRecord,
  'record:body',
);
const restored = lens.putJson(view, complement, 'record:body');
```

`compileLensDocument` accepts a JavaScript object, text, or UTF-8 bytes. JSON is the default format; pass `'yaml'` for YAML. This directional entry point rejects a `symmetric` body, which instead uses the symmetric-lens construction and synchronization APIs. Nickel is not accepted by this WASM entry point because its imports require filesystem resolution.

Use `chain.fieldTransforms()` to confirm that `apply_expr` or `compute_field` steps survived compilation. Those transforms are stored beside the chain and do not appear in `chain.toJson()`.

## Compile Nickel or files in Rust

[`panproto-lens-dsl`](https://github.com/panproto/panproto/tree/main/crates/panproto-lens-dsl) resolves the bundled Nickel contract and filesystem imports:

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

`load_and_compile` supports `.ncl`, `.json`, `.yaml`, and `.yml`. Named references in a `compose` body resolve against sibling documents in the same directory. `auto` and `from_diff` require the schema-aware `compile_with_schemas` entry point.

## Compile and apply with the CLI

```sh
schema lens compile lenses/user-v1-to-v2.json \
  --body-vertex record:body \
  --out compiled.json

schema lens apply compiled.json user-v1.json \
  --protocol atproto \
  --schema user-v1.schema.json
```

`schema lens compile` writes a `panproto-compiled-lens-v1` artifact. The file contains the structural chain, the value transforms, and an ordered `stages` array. The stages determine whether a value expression runs before or after a structural rename. `schema lens apply` reads this artifact directly and instantiates each stage against the schema produced by the preceding stage. Its current execution boundary accepts the artifact only when normalization yields one group; it refuses a path that must retain two or more ordered groups. The TypeScript, C, and Swift single-lens boundaries have the same restriction.

Raw `ProtolensChain` JSON remains accepted by `schema lens apply`, as does a target schema used for automatic lens generation. A file written by `schema lens generate --save` is a raw structural chain rather than a compiled-lens artifact. It can be applied, but it does not store value transforms derived during automatic generation.

## Branch on the data with a case step

A `case` step runs different value-level steps on different records. Each branch is a predicate `when` and the steps `then` runs; at each record, the first branch whose predicate is `true` runs, and a record no branch selects passes through unchanged. This document adds 1 to the rating of a review and 10 to the rating of a note:

```json
{
  "id": "ratings",
  "source": "s",
  "target": "t",
  "steps": [
    {
      "case": {
        "branches": [
          {
            "when": "kind == \"review\"",
            "then": [
              { "apply_expr": { "field": "rating", "expr": "rating + 1", "inverse": "rating - 1", "coercion": "iso" } }
            ]
          },
          {
            "when": "kind == \"note\"",
            "then": [
              { "apply_expr": { "field": "rating", "expr": "rating + 10", "inverse": "rating - 10", "coercion": "iso" } }
            ]
          }
        ]
      }
    }
  ]
}
```

The Nickel contract provides `when` and `case_of`; the second argument of `case_of` is the `otherwise` list:

```nickel
let L = import "panproto/lens.ncl" in
{
  id = "ratings",
  source = "s",
  target = "t",
  steps = [
    L.case_of
      [
        L.when "kind == \"review\"" [L.apply_invertible "rating" "rating + 1" "rating - 1"],
        L.when "kind == \"note\"" [L.apply_invertible "rating" "rating + 10" "rating - 10"],
      ]
      [],
  ],
} | L.Lens
```

A predicate reads the record's own fields and the values of its schema children. It selects a branch only when it evaluates to `true`; `false`, or a value that is not a boolean, passes to the next branch, and a predicate whose evaluation fails (for instance, one reading a field the record lacks) refuses `get` at that record. A non-empty `otherwise` list runs where no branch holds. A branch holds `apply_expr`, `compute_field` and nested `case` steps only. The compiler refuses a schema-level step there with `StructuralStepInCase` at that step's path, for instance `/steps/0/case/branches/1/then/0`, because a change to the schema cannot depend on one record's data.

`put` takes a view back through the inverses of one branch. When the predicates read only fields that no other step at that vertex rewrites, renames or drops, `put` reads the branch off the view. Thus, in the document above, a view that changes a review's `kind` to `note` and its `rating` to 15 puts back a note rated 5. Otherwise `put` keeps the branch `get` selected, and refuses with `CaseBranchSwitched` a view whose restored record would select another branch and show something else. [L-lenses-29](../correctness/lenses.md#L-lenses-29) states these laws.

### `case … of` in an expression, or a `case` step

The expression language has its own `case … of`, which chooses a value inside one expression:

```json
{ "apply_expr": { "field": "rating", "expr": "case rating > 5 of\n  True -> rating + 1\n  False -> rating" } }
```

The two differ in what they read, what they write and how `put` inverts them.

- An `apply_expr` expression sees only the value of the field it rewrites, so a `case … of` there branches on that value alone; `case kind == "review" of …` in the step above refuses `get` with an unbound `kind`. A `compute_field` expression reads other fields, but writes a derived field that `put` cannot take an arbitrary edit of.
- An expression-level `case` writes one field, and `put` inverts it through its step's single `inverse`, which must undo every alternative at once. Without such an inverse, the step is a projection, and `put` refuses an edit of the field.
- A `case` step's predicates read the whole record, and it chooses a list of steps, so one branch may rewrite several fields or compute new ones. Each branch keeps its own inverses, and `put` uses those of the branch it selects, so every branch can be an isomorphism even when no single inverse expression covers them all. The step's coercion class follows from its branches: the composite of their classes when `put` can read the branch off the view, and `opaque` when it cannot.

Use an expression-level `case` for a choice of value that depends on the field's own value. Use a `case` step when the choice depends on another field, decides which fields change, or has an inverse per alternative.

## Verification

In Rust, `CompiledLens::instantiate` returns a `LensPath` rather than one `Lens`, preserving ordered stages that cannot be fused soundly. Run the path's shape-specific `get` and `put` operations on representative instances and retain the returned `PathComplement`. Use `path.src_schema()` and `path.tgt_schema()` for the endpoints. Code that requires the single-lens API, including `panproto_lens::laws::check_laws`, can call `path.into_single()?`; the conversion refuses paths with more than one tree-normal-form group. TypeScript's `LensHandle.checkLaws` remains the binding-level checker. Compilation validates document shape and expression syntax; it does not show that a value transform is total on production data.

## See also

- [Apply field transforms](./field-transforms.md) for `apply_expr` and `compute_field`.
- [Use lenses](./use-lenses.md) for runtime operations.
- [Lens DSL: denotational semantics](../explanation/semantics/lens-dsl.md) for the document model.
