# Resource limits

This page lists the bounds that panproto puts on input, evaluation, and search.

## Schema document parsers

`parse_schema_document`, `parse_schema_source`, and `parse_schema_bundle` in `panproto-protocols` apply two default limits. Python and WebAssembly call these functions, and so does the CLI when it reads one protocol document.

| Limit | Default | What it counts |
|---|---|---|
| `input_bytes` | 64 MiB | Bytes of the document, source text, or all documents of a bundle |
| `bundle_entries` | 4,096 | Documents in one bundle |

Exceeding a limit returns a `LimitExceeded` error that gives the resource and the bound. `parse_schema_bundle_project`, which the CLI uses for project directories, applies no limit. The C API calls none of these parsers.

A Rust caller can change the bounds with the `_within` form of each parser. Calls that share one `Budget` draw on the same allowance. A field set to `0` is unlimited, and `ResourceLimits::unbounded()` sets every field to `0`.

```rust
use panproto_core::expr::limits::{Budget, ResourceLimits};
use panproto_core::protocols::parse_schema_bundle_within;

let mut limits = ResourceLimits::defaults();
limits.bundle_entries = 32_768;
let budget = Budget::new(limits);

let docs = vec![serde_json::json!({
    "lexicon": 1,
    "id": "com.example.record",
    "defs": { "main": { "type": "object", "properties": { "v": { "type": "string" } } } },
})];
let schema = parse_schema_bundle_within("atproto", &docs, &budget)?;
assert!(schema.vertex_count() > 0);
# Ok::<(), Box<dyn std::error::Error>>(())
```

`ResourceLimits` also has the fields `graph_elements`, `metadata_bytes`, `depth`, `steps`, and `output_bytes`. No operation charges them, so setting them has no effect.

## Other bounds

Each of these is a separate constant or option of the component named.

| Bound | Value |
|---|---|
| Expression evaluation: steps, recursion depth, list length | 100,000; 256; 10,000 |
| Source parsing: syntax tree nesting | 128 |
| Instance I/O: JSON nesting, extraction depth, emit depth | 128 |
| Instance I/O: emitted output | 64 MiB |
| XML: entity expansion, entity depth, namespace declarations | 1 MiB; 16; 4,096 |
| Theory DSL: term nesting | 128 |
| Morphism search: memory, operations, search nodes | 64 MiB; 10^9; 10^7 |
| Morphism search: tied optima listed | 1,024 |
| Composition: budget for deciding equations | 512 |
| `schema verify`: assignments per equation | 10,000 (`--max-assignments`) |
| `schema scaffold`: term depth, terms per sort | 3 (`--depth`); 1,000 (`--max-terms`) |
| REPL: `:model` depth; normalization steps | 3 by default, at most 10; 1,000 |
