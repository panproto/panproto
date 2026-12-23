# panproto-expr

[![crates.io](https://img.shields.io/crates/v/panproto-expr.svg)](https://crates.io/crates/panproto-expr)
[![docs.rs](https://docs.rs/panproto-expr/badge.svg)](https://docs.rs/panproto-expr)
[![MSRV](https://img.shields.io/crates/msrv/panproto-expr)](https://crates.io/crates/panproto-expr)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The expression language of panproto: an AST and a bounded evaluator.

## Overview

Expressions have lambdas, `let`, pattern matching, records, lists and built-in operations. Migrations use them to compute values, and schemas use them in enrichments. The base evaluator performs no I/O.

## Installation

```sh
cargo add panproto-expr
```

## Example

```rust
use panproto_expr::{Env, EvalConfig, Expr, Literal, eval};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let expr = Expr::app(
        Expr::lam("x", Expr::var("x")),
        Expr::Lit(Literal::Int(3)),
    );
    let value = eval(&expr, &Env::new(), &EvalConfig::default())?;
    assert_eq!(value, Literal::Int(3));
    Ok(())
}
```

## Caveats

`EvalConfig` bounds steps, depth and list length, and evaluation returns an error when a bound is reached. Graph-query built-ins need an `InstanceResolver`; use `eval_with_resolver` for them.

## Related crates

- [`panproto-expr-parser`](https://docs.rs/panproto-expr-parser): a surface syntax for these expressions
- [`panproto-inst`](https://docs.rs/panproto-inst): evaluation of graph queries against instances

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
