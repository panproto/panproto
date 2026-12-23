# panproto-lens-dsl

[![crates.io](https://img.shields.io/crates/v/panproto-lens-dsl.svg)](https://crates.io/crates/panproto-lens-dsl)
[![docs.rs](https://docs.rs/panproto-lens-dsl/badge.svg)](https://docs.rs/panproto-lens-dsl)
[![MSRV](https://img.shields.io/crates/msrv/panproto-lens-dsl)](https://crates.io/crates/panproto-lens-dsl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Lens specifications written in [Nickel](https://nickel-lang.org), JSON or YAML.

## Overview

A lens document lists steps, rewrite rules, a composition or a symmetric pair. `load_and_compile` compiles it to a `CompiledLens`, and `instantiate` applies it to a schema, returning a `LensPath` of ordered stages with shape-specific `get` and `put` methods.

## Installation

```sh
cargo add panproto-lens-dsl panproto-schema
```

## Example

Rename a field with a YAML document:

```rust
use panproto_lens_dsl::load_and_compile;
use panproto_schema::{Protocol, SchemaBuilder};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::write(
        "rename.yaml",
        "id: example.rename\nsource: v1\ntarget: v2\nsteps:\n  - rename_field:\n      old: name\n      new: title\n",
    )?;
    let protocol = Protocol::default();
    let schema = SchemaBuilder::new(&protocol)
        .vertex("record:body", "object", None)?
        .vertex("record:body.name", "string", None)?
        .edge("record:body", "record:body.name", "prop", Some("name"))?
        .entry("record:body")
        .build()?;

    let compiled = load_and_compile(Path::new("rename.yaml"), "record:body")?;
    let path = compiled.instantiate(&schema, &protocol)?;
    println!("{:?}", path.tgt_schema().edges.keys().collect::<Vec<_>>());
    Ok(())
}
```

## Caveats

Documents with an `auto` or `from_diff` body need both schemas, so use `compile_with_schemas` for them. `LensPath::into_single` fails when a path has more than one normal-form group.

## Related crates

- [`panproto-lens`](https://docs.rs/panproto-lens): the lenses produced
- [`panproto-dsl-eval`](https://docs.rs/panproto-dsl-eval): document evaluation
- [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl): the same approach for theories

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
