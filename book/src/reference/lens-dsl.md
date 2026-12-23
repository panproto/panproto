# Lens DSL

This page lists the fields, bodies and steps of a lens document, and the behaviour of the compiled lens, for the [`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl/latest/panproto_lens_dsl/) crate. [Write a lens document](../how-to/lens-dsl.md) shows the procedure.

A lens document is a [Nickel](https://nickel-lang.org/), JSON or YAML file. The extension `.ncl`, `.json`, `.yaml` or `.yml` selects the format. This document renames one field:

```json
{
  "id": "dev.example.user.v1-to-v2",
  "source": "dev.example.user.v1",
  "target": "dev.example.user.v2",
  "steps": [
    { "rename_field": { "old": "name", "new": "displayName" } }
  ]
}
```

`schema lens compile FILE` compiles a document and prints the result.

## Document fields

| Field | Content |
|---|---|
| `id`, `source`, `target` | Names of the document and of its two schemas. Required. |
| `description` | Text. Optional. |
| `directed_equations` | Rewrite rules that are added after the body. Their `coercion` is `iso` unless stated, and it is not tested. |
| `passthrough` | `keep` or `drop`, for fields that no rule names. Used with `rules`. |
| `invertible` | `true` refuses a document that has a lossy step or a value transform of a class other than `iso`. |
| `extensions` | Data for other tools. The compiler ignores it. |

An unknown top-level field is ignored, and an unknown step is an error.

## Bodies

A document has exactly one body.

| Body | Content |
|---|---|
| `steps` | A list of steps, performed in order. |
| `rules` | A list of `{ "pattern": { "name": ... }, "replace": ... }`. A `replace` of `null` drops the sort. Otherwise it renames the sort and changes attributes. A `type_id` in the pattern has no effect. |
| `compose` | A `mode` and a list `lenses`, whose items are `{ "ref": ID }` or `{ "inline": { "steps": [...] } }`. `vertical` performs the lenses in order. `horizontal` joins them with [horizontal composition](./lens-combinators.md#protolens-composition). |
| `auto` | Options for [automatic alignment](./alignment.md): `quality_threshold`, `enable_overlap`, `max_results`, `hints`. |
| `from_diff` | An object. The steps come from the difference between the two schemas. Its option `rename_edges` has no effect. |
| `symmetric` | Two lists of steps, `left` and `right`, that start from one shared schema, and an optional `focus`. |

`auto` and `from_diff` need both schemas, so `compile` and the CLI refuse them with `AutoRequiresSchemas`. Use [`compile_with_schemas`](https://docs.rs/panproto-lens-dsl/latest/panproto_lens_dsl/compile/fn.compile_with_schemas.html). That function also compares `target` with the namespaced identifier of the resulting schema and returns `TargetMismatch` if they differ. It skips the comparison when either identifier is absent.

When you compile a file, a `ref` is looked up among the documents in the same directory. A referenced document cannot itself contain a `ref`.

## Steps

A step is an object with one key. Field steps act on the fields of one parent vertex, the **body vertex**, which you give as an argument to the compiler (`--body-vertex` in the CLI). The field `name` of the body vertex `b` is the vertex `b.name`.

| Step | Fields |
|---|---|
| `remove_field` | The field name |
| `rename_field` | `old`, `new` |
| `add_field` | `name`, `kind`, `default`, optional `expr` |
| `apply_expr` | `field`, `expr`, optional `inverse`, `coercion` |
| `compute_field` | `target`, `expr`, optional `inverse`, `coercion` |
| `hoist_field` | `parent`, `intermediate`, `child` |
| `nest_field` | `parent`, `child`, `intermediate`, `intermediate_kind`, `edge_kind`, optional edge names |
| `scoped` | `focus`, `inner` (a list of steps) |
| `pullback` | `name`, `domain`, `codomain`, `sort_map`, `op_map` |
| `coerce_sort` | `sort`, `target_kind`, `expr`, `coercion`, optional `source_kind`, `inverse` |
| `merge_sorts` | `sort_a`, `sort_b`, `merged`, `expr` |
| `add_sort` | `name`, `kind`, `default` |
| `drop_sort`, `drop_op`, `drop_equation` | The name |
| `rename_sort`, `rename_op` | `old`, `new` |
| `add_op` | `name`, `src`, `tgt`, `kind` |
| `add_equation` | `name`, `lhs`, `rhs` |

The value steps are `apply_expr`, `compute_field` and `add_field` with an `expr`. Their expressions use the [expression language](./expression-language.md). In `apply_expr`, the variable with the name of the field holds its value, and no other field is visible. In `compute_field` and `add_field`, each field of the body vertex is a variable. The `target` of `compute_field` must already be a field of the schema. In `coerce_sort` the variable is `v`.

The `coercion` classifies an expression $f$ and its inverse $g$. `iso` declares $g(f(v)) = v$ and $f(g(w)) = w$. `retraction` declares only the first equation. `projection`, the default for `apply_expr` and `compute_field`, declares a value that can be computed again from the source. `opaque` declares nothing. The compiler tests the class of `coerce_sort` on sample values and returns `CoercionNotHonest` if one contradicts it. It does not test the class of the value steps.

## Compiled lens

Compilation returns a [`CompiledLens`](https://docs.rs/panproto-lens-dsl/latest/panproto_lens_dsl/compile/struct.CompiledLens.html). Its field `stages` holds the ordered steps, each with its value transforms. The fields `chain` and `field_transforms` collect the same data without the order.

`CompiledLens::instantiate` applies the stages to a source schema and returns a [`LensPath`](./lens-combinators.md), with one stage per step. The other interfaces return a single lens and refuse a path that does not reduce to one group, with the message `lens path has 2 normal-form groups; one is required`.

| Interface | Documents it can run |
|---|---|
| Rust, `LensPath` | All |
| Python | One value step alone, or any number of steps without value steps |
| CLI, TypeScript and the C interface | In general, one step |

Split a longer document into several documents for these interfaces, or run it from Rust.

In TypeScript, `toJson` returns a summary without the value transforms, and `fromJson` does not accept it. Keep the lens document and compile it again. The file written by `schema lens compile --out` and the output of `to_json` in Python contain the stages.

## Field values under `put` {#field-values-under-put}

[`put`](./lens-combinators.md) rebuilds each source field from the view and the complement. The table gives the source value of a declared field after `put`.

| Field in the view | Source value after `put` |
|---|---|
| Not edited | The original value, including null, with or without an inverse |
| Edited, no value transform | The edited value |
| Edited, `apply_expr` | The first candidate below that `get` maps to the edited value. If none does, `put` refuses the view with `TransformNotInvertible`. |
| Computed by `add_field` or `compute_field` | The computed value must match the other fields of the view. If it does not, `put` refuses the view with `DerivedCellEdited`. |
| Deleted from the view | The field is absent |
| Removed by the lens | The original value, from the complement |

The candidates for an edited field are, in order:

1. the edited value passed through all inverses, last transform first;
2. the edited value itself;
3. the edited value passed through the inverse of one transform, last transform first.

For instance, let the step be `apply_expr` with the field `count`, the expression `add count 1` and the inverse `sub count 1`. The source `{"count": 4}` has the view `{"count": 5}`. If you edit the view to 10, `put` returns 9. With the expression `abs count` and no inverse, the source -4 has the view 4. An edit to 7 returns 7, because `get` maps 7 to itself, and an edit to -7 is refused.

An edit to a source of a computed field must include the new computed value. With `dbl` computed as `mul count 2`, changing `count` from 4 to 5 requires changing `dbl` from 8 to 10.

## Errors

[`LensDslError`](https://docs.rs/panproto-lens-dsl/latest/panproto_lens_dsl/error/enum.LensDslError.html) covers loading and compilation.

| Variant | Cause |
|---|---|
| `NoBody`, `MultipleBodies` | The document has no body or more than one. |
| `Json`, `Yaml`, `NickelEval`, `UnsupportedExtension` | The file cannot be read as a document. An unknown step is reported here. |
| `ExprParse`, `TermParse` | An expression or an equation term does not parse. |
| `DefaultValue` | A `default` does not have the declared `kind`. |
| `CoercionNotHonest` | A sample contradicts the declared coercion of `coerce_sort`. |
| `NotInvertible` | The document declares `invertible` but is lossy. |
| `UnresolvedRef`, `SymmetricRefInDirectionalCompose` | A `ref` matches no document, or refers to a symmetric one. |
| `AutoRequiresSchemas`, `TargetMismatch` | See [Bodies](#bodies). |

Errors that depend on the source schema, such as a step for an absent field, appear when you instantiate the document.
