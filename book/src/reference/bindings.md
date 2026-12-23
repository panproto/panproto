# Language bindings

This page states what the Rust, TypeScript, Python, Haskell, and Swift libraries have in common. Each library's page lists its own names and signatures.

| Library | Package | Reaches the engine through |
|---|---|---|
| [Rust](./sdk-rust.md) | `panproto-core` | Direct calls |
| [TypeScript](./sdk-typescript.md) | `@panproto/core` | WebAssembly |
| [Python](./sdk-python.md) | `panproto` | A native extension |
| [Haskell](./sdk-haskell.md) | `panproto` | The C library `libpanproto_c` |
| [Swift](./sdk-swift.md) | Swift package | The C library `libpanproto_c` |

## Migration direction

A compiled migration has a direction, from a source schema $S$ to a target schema $T$. Calling `lift` takes a record under $S$ and returns a record under $T$ that keeps the parts the mapping covers, so it may drop data. `get` does the same and also returns a [complement](../glossary.md#complement), which holds what was dropped. `put` takes a view under $T$ and the complement and returns a record under $S$, or refuses.

`lift` is a filter and relabeling. It is not one of the categorical operations $\Delta$, $\Sigma$, or $\Pi$, which [Lift directions](../explanation/migrations-as-morphisms.md#lift-directions) explains.

## Search

A search looks for a mapping between two schemas.

A span search returns the part of the source schema that it could match, called the apex, with its map into the target. It never fails for lack of a match, since the apex may be empty. It takes a protocol, because the apex is validated as a schema. It refuses the `epic` option, which asks for a map onto the whole target.

A total search returns mappings that cover every source vertex. It returns only those with the best score, and an empty result means that none exists.

| Library | Span search | Total search | Reports a capped list |
|---|---|---|---|
| Rust | `find_span` | `find_morphisms`, `find_best_morphism` | Yes, `truncated` |
| TypeScript | `span` | No; check `is_total` on the span | |
| Python | `find_span` | `find_morphisms`, `find_best_morphism` | No |
| Haskell | `findSpan` | `findMorphisms`, `findBestMorphism` | No |
| Swift | `findSpan` | `findMorphisms`, `findBestMorphism` | No |

The engine lists at most a fixed number of tied results, given in [Resource limits](./resource-limits.md). [Finding correspondences](../explanation/morphism-search.md) explains how the score and the apex are chosen.

## Ownership and errors

| Library | Releasing engine resources | Errors |
|---|---|---|
| Rust | Values are dropped as usual | Each crate has its own error type |
| TypeScript | `using` or `[Symbol.dispose]` on wrappers; a `FinalizationRegistry` is a fallback | `PanprotoError` subclasses, such as `WasmError` |
| Python | Reference counting; there is no `close` method | `PanprotoError` subclasses |
| Haskell | `release*` methods, once per handle, or a bracket helper | Exceptions under `SomePanprotoError` |
| Swift | On deinitialization, or `release()` | Typed throws of `PanprotoError` |
