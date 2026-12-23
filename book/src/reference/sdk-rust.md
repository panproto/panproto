# Rust SDK

This page lists the modules and main signatures of [`panproto-core`](https://docs.rs/panproto-core/latest/panproto_core/) 0.79, which needs Rust 1.97 or later. [Install panproto](../how-to/install/index.md#rust) covers setup, and [Language bindings](./bindings.md) covers what all libraries share.

`panproto-core` re-exports the component crates as modules, so `panproto_core::schema::Schema` is the `Schema` of `panproto-schema`.

## Modules

| Module | Crate | Contents |
|---|---|---|
| `check` | `panproto-check` | Diffs and compatibility classification |
| `gat` | `panproto-gat` | Theories, models, morphisms, and colimits |
| `schema` | `panproto-schema` | Protocols, schemas, builders, and validation |
| `inst` | `panproto-inst` | Instances and instance queries |
| `mig` | `panproto-mig` | Migrations, lifting, and search |
| `lens` | `panproto-lens` | Lenses, protolenses, and law checks |
| `protocols` | `panproto-protocols` | Protocol definitions and schema parsers |
| `io` | `panproto-io` | Data parsing and emission |
| `vcs` | `panproto-vcs` | Version control |
| `expr`, `expr_parser` | `panproto-expr`, `panproto-expr-parser` | Expressions |
| `lens_dsl`, `theory_dsl` | `panproto-lens-dsl`, `panproto-theory-dsl` | Lens and theory documents |

## Feature flags

There are no default features.

| Feature | Adds | Implies |
|---|---|---|
| `full-parse` | `parse`, source-code parsing with tree-sitter | |
| `project` | `project`, multi-file projects | `full-parse` |
| `git` | `git`, the git bridge | `project` |
| `tree-sitter` | Format-preserving codecs in `io` | |

The crates published on crates.io contain no tree-sitter grammars. Depend on the Git repository when `full-parse` or `tree-sitter` needs the bundled grammars.

## Lifting

For a compiled migration from $S$ to $T$:

| Function | Data moves | Result |
|---|---|---|
| [`lift_wtype`](https://docs.rs/panproto-mig/latest/panproto_mig/lift/fn.lift_wtype.html), `lift_functor` | $S$ to $T$ | Surviving data, renamed into $T$ |
| [`lift_wtype_sigma`](https://docs.rs/panproto-mig/latest/panproto_mig/lift/fn.lift_wtype_sigma.html), `lift_functor_sigma` | $S$ to $T$ | Total extension ($\Sigma$ for trees; table rows padded with nulls) |
| [`lift_wtype_pi`](https://docs.rs/panproto-mig/latest/panproto_mig/lift/fn.lift_wtype_pi.html) | $S$ to $T$ | Relabeled tree; vertex-injective maps only, and `max_product_nodes` is unused |
| [`lift_functor_pi`](https://docs.rs/panproto-mig/latest/panproto_mig/lift/fn.lift_functor_pi.html) | $S$ to $T$ | Tables joined over each fiber ($\Pi$); refuses a map not surjective on columns |
| [`w_delta`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.w_delta.html), [`f_delta`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.f_delta.html) | $T$ to $S$ | Precomposition ($\Delta$); the tree form needs injective maps |

[`f_sigma`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.f_sigma.html) is the table $\Sigma$ that fills new columns with labeled nulls. [Lift directions](../explanation/migrations-as-morphisms.md#lift-directions) defines the three operations.

## Search signatures

The functions are in [`mig::hom_search`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/):

```text
find_span(src: &Schema, tgt: &Schema, protocol: &Protocol, opts: &SearchOptions)
    -> Result<SchemaSpan, SpanError>
find_morphisms(src: &Schema, tgt: &Schema, opts: &SearchOptions)
    -> Result<MorphismList, SpanError>
find_best_morphism(src: &Schema, tgt: &Schema, opts: &SearchOptions)
    -> Result<Option<FoundMorphism>, SpanError>
```

`SearchOptions::default()` sets no shape requirement or pins, and `max_results` 0 means every optimum up to the engine's cap. To set a budget, use `find_morphisms_budgeted` or [`SpanSearch`](https://docs.rs/panproto-mig/latest/panproto_mig/span/struct.SpanSearch.html).

## Query errors

`inst::execute_query` returns `QueryError` when a predicate cannot be evaluated faithfully at a node:

| Variant | Cause |
|---|---|
| `AmbiguousChildField` | Two or more children carry the child name that the predicate reads |
| `StructuralChildNotATree` | A structural child's subgraph is not a tree |
| `ValueNotExpressible` | A value has no expression literal |

Any other predicate that fails or is not `true` excludes the node. Queries use the default evaluation limits, which the caller cannot change.
