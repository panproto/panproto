# panproto-schema

[![crates.io](https://img.shields.io/crates/v/panproto-schema.svg)](https://crates.io/crates/panproto-schema)
[![docs.rs](https://docs.rs/panproto-schema/badge.svg)](https://docs.rs/panproto-schema)
[![MSRV](https://img.shields.io/crates/msrv/panproto-schema)](https://crates.io/crates/panproto-schema)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Schema graphs indexed by a protocol.

## Overview

A `Schema` holds vertices, edges, hyperedges, constraints, variants and related structure. A `Protocol` states which vertex kinds, edge rules and constraints a format allows. Built-in protocols live in [`panproto-protocols`](https://docs.rs/panproto-protocols).

## Installation

```sh
cargo add panproto-schema
```

## Example

```rust
use panproto_schema::{Protocol, SchemaBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = Protocol::default();
    let schema = SchemaBuilder::new(&protocol)
        .vertex("user", "object", None)?
        .vertex("name", "string", None)?
        .edge("user", "name", "prop", Some("name"))?
        .entry("user")
        .build()?;
    println!("{} vertices", schema.vertices.len());
    Ok(())
}
```

## Caveats

`Protocol::default()` is open: it has no vertex kinds or edge rules, so it accepts any graph. `SchemaBuilder` does not check constraints; call `validate` on the built schema.

## Related crates

- [`panproto-protocols`](https://docs.rs/panproto-protocols): format definitions and schema parsers
- [`panproto-inst`](https://docs.rs/panproto-inst): data under a schema
- [`panproto-check`](https://docs.rs/panproto-check): schema diffing

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
