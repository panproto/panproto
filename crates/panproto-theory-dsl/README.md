# panproto-theory-dsl

[![crates.io](https://img.shields.io/crates/v/panproto-theory-dsl.svg)](https://crates.io/crates/panproto-theory-dsl)
[![docs.rs](https://docs.rs/panproto-theory-dsl/badge.svg)](https://docs.rs/panproto-theory-dsl)
[![MSRV](https://img.shields.io/crates/msrv/panproto-theory-dsl)](https://crates.io/crates/panproto-theory-dsl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Theory, morphism, composition and protocol documents written in [Nickel](https://nickel-lang.org), JSON or YAML.

## Overview

`load` reads a document by file extension and `compile` turns it into a `CompiledTheorySet`. A resolver supplies referenced theories; `builtin_resolver` covers the built-in ones.

## Installation

```sh
cargo add panproto-theory-dsl
```

## Example

```rust
use panproto_theory_dsl::{builtin_resolver, compile, load};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::write(
        "graph.json",
        r#"{
  "id": "example.graph",
  "description": "Vertices and edges",
  "theory": "ThExampleGraph",
  "sorts": [{"name": "Vertex"}, {"name": "Edge"}]
}"#,
    )?;
    let document = load(Path::new("graph.json"))?;
    let resolver = builtin_resolver();
    let compiled = compile(&document, &resolver)?;
    assert!(compiled.theories.contains_key("ThExampleGraph"));
    Ok(())
}
```

## Caveats

`compile` tests declared coercion classes against built-in samples. Passing that test is not a proof over all values. `compile_unchecked` skips it.

## Related crates

- [`panproto-gat`](https://docs.rs/panproto-gat): the compiled theories
- [`panproto-dsl-eval`](https://docs.rs/panproto-dsl-eval): document evaluation
- [`panproto-protocols`](https://docs.rs/panproto-protocols): built-in theory constructors

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
