# panproto-gat-macros

[![crates.io](https://img.shields.io/crates/v/panproto-gat-macros.svg)](https://crates.io/crates/panproto-gat-macros)
[![docs.rs](https://docs.rs/panproto-gat-macros/badge.svg)](https://docs.rs/panproto-gat-macros)
[![MSRV](https://img.shields.io/crates/msrv/panproto-gat-macros)](https://crates.io/crates/panproto-gat-macros)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Procedural macros that build [`panproto-gat`](https://docs.rs/panproto-gat) values.

## Overview

`class!` defines a theory builder, `instance!` a checked theory morphism, `inductive!` a closed sort with its constructors, and `derive_theory!` a theory with `Eq` or `Hash` instances. The expansions name `panproto_gat`, so your crate must depend on it too.

## Installation

```sh
cargo add panproto-gat panproto-gat-macros
```

## Example

The macro below generates `theory_thunary()`:

```rust
use panproto_gat_macros::class;

class! {
    ThUnary<A> {
        id(x: A) -> A;
        axiom identity: id(x) = x;
    }
}

fn main() {
    let theory = theory_thunary();
    assert_eq!(&*theory.name, "ThUnary");
}
```

## Related crates

- [`panproto-gat`](https://docs.rs/panproto-gat): the types that the macros construct
- [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl): theory documents, which support more declaration forms than the macros

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
