# Preserve formatting

Use a format-preserving codec when you parse a JSON, YAML, TOML, XML, CSV or TSV file and need to write it back with its whitespace, comments and ordering intact. The `schema` command does not offer this, so you call it from Rust.

## Enable the feature

Turn on the `tree-sitter` feature of [`panproto-core`](https://docs.rs/panproto-core/latest/panproto_core/) or [`panproto-io`](https://docs.rs/panproto-io/latest/panproto_io/):

```toml
[dependencies]
panproto-core = { git = "https://github.com/panproto/panproto", tag = "v0.79.0", features = ["tree-sitter"] }
```

The dependency has to come from the Git repository, because the crates on crates.io contain no grammars.

## Parse and emit

[`UnifiedCodec`](https://github.com/panproto/panproto/blob/main/crates/panproto-io/src/unified_codec.rs) has a constructor for each format (`UnifiedCodec::tsv` also takes the table vertex's name). `parse_wtype_preserving` returns the instance and a complement that records the layout, and `emit_wtype_preserving` takes both back:

```rust,no_run
use panproto_core::io::unified_codec::UnifiedCodec;
# use panproto_core::schema::{Schema, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let proto = panproto_core::protocols::atproto::protocol();
# let schema: Schema = SchemaBuilder::new(&proto).vertex("root", "object", None)?.entry("root").build()?;
# let bytes: &[u8] = b"{}\n";
let codec = UnifiedCodec::yaml("atproto")?;
let (instance, complement) = codec.parse_wtype_preserving(&schema, bytes)?;
let out = codec.emit_wtype_preserving(&schema, &instance, &complement)?;
assert_eq!(out, bytes);
# Ok(()) }
```

For an unmodified instance the output equals the input byte for byte. If you edit the instance, pass the same complement: the new values are written into the old layout. Do not mix preserving and canonical calls on one file.

## Build with or without the feature

The `_preserving` methods above exist only with the feature. `ProtocolRegistry` also has `parse_wtype_preserving_or_canonical` and `emit_wtype_preserving_or_canonical`, which exist in every build. Without the feature they produce canonical output and print a notice to stderr, so formatting is lost. For source code in a programming language, see [Parse source code](./parse-full-ast.md).
