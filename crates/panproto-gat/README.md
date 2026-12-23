# panproto-gat

[![crates.io](https://img.shields.io/crates/v/panproto-gat.svg)](https://crates.io/crates/panproto-gat)
[![docs.rs](https://docs.rs/panproto-gat/badge.svg)](https://docs.rs/panproto-gat)
[![MSRV](https://img.shields.io/crates/msrv/panproto-gat)](https://crates.io/crates/panproto-gat)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Generalized algebraic theories (GATs): sorts, operations, equations, and maps between theories.

## Overview

This crate represents finite theory presentations in the sense of [Cartmell's generalized algebraic theories](https://doi.org/10.1016/0168-0072(86)90053-9), type-checks them, and computes morphisms, colimits, pullbacks and model transport. It is the foundation for the schema and protocol layers of panproto.

## Installation

```sh
cargo add panproto-gat
```

## Example

```rust
use panproto_gat::{Operation, Sort, Theory, typecheck_theory};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let graph = Theory::new(
        "SimpleGraph",
        vec![Sort::simple("V"), Sort::simple("E")],
        vec![
            Operation::unary("src", "e", "E", "V"),
            Operation::unary("tgt", "e", "E", "V"),
        ],
        vec![],
    );
    typecheck_theory(&graph)?;
    Ok(())
}
```

## Caveats

`colimit` checks that its cocone commutes. It does not check the universal property unless you call `ColimitResult::verify_universal` with an alternative cocone. It also identifies compatible declarations that share a name outside the shared image. `pullback` has no universal-property check.

## Related crates

- [`panproto-gat-macros`](https://docs.rs/panproto-gat-macros): declare theories with macros
- [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl): declare theories in Nickel, JSON or YAML
- [`panproto-expr`](https://docs.rs/panproto-expr): the expression language used in equations
- [`panproto-schema`](https://docs.rs/panproto-schema): schema graphs

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
