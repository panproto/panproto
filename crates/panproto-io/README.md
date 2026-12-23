# panproto-io

[![crates.io](https://img.shields.io/crates/v/panproto-io.svg)](https://crates.io/crates/panproto-io)
[![docs.rs](https://docs.rs/panproto-io/badge.svg)](https://docs.rs/panproto-io)
[![MSRV](https://img.shields.io/crates/msrv/panproto-io)](https://crates.io/crates/panproto-io)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Parses and emits instance data by protocol name.

## Overview

`default_registry()` returns a `ProtocolRegistry` of codecs. Tree-shaped formats use `parse_wtype` and `emit_wtype`; table-shaped formats use the functor methods.

## Installation

```sh
cargo add panproto-io panproto-schema
```

## Example

```rust
use panproto_io::default_registry;
use panproto_schema::{Protocol, SchemaBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = SchemaBuilder::new(&Protocol::default())
        .vertex("user", "object", None)?
        .vertex("name", "string", None)?
        .edge("user", "name", "prop", Some("name"))?
        .entry("user")
        .build()?;

    let registry = default_registry();
    let instance = registry.parse_wtype("openapi", &schema, br#"{"name":"Ada"}"#)?;
    let output = registry.emit_wtype("openapi", &schema, &instance)?;
    println!("{}", String::from_utf8(output)?);
    Ok(())
}
```

## Feature flags

`tree-sitter` adds `UnifiedCodec`, which records concrete-syntax layout for JSON, XML, YAML, TOML, CSV and TSV, and registers the generic `yaml`, `toml` and `csv` codecs.

## Caveats

Exact replay of the original bytes needs the CST complement produced during parsing to be kept through emission. Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. With `tree-sitter` from crates.io, codecs that need a missing grammar are not registered; depend on the [Git repository](https://github.com/panproto/panproto) to get them.

## Related crates

- [`panproto-inst`](https://docs.rs/panproto-inst): the instance types
- [`panproto-protocols`](https://docs.rs/panproto-protocols): the protocols the codecs serve
- [`panproto-schema`](https://docs.rs/panproto-schema): the schema that guides parsing

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
