# panproto-expr-parser

[![crates.io](https://img.shields.io/crates/v/panproto-expr-parser.svg)](https://crates.io/crates/panproto-expr-parser)
[![docs.rs](https://docs.rs/panproto-expr-parser/badge.svg)](https://docs.rs/panproto-expr-parser)
[![MSRV](https://img.shields.io/crates/msrv/panproto-expr-parser)](https://crates.io/crates/panproto-expr-parser)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Lexer, parser and pretty-printer for [`panproto-expr`](https://docs.rs/panproto-expr).

## Overview

`tokenize` produces tokens with layout information, `parse` turns them into an `Expr`, and `pretty_print` renders an expression back to the surface syntax. The lexer uses [logos](https://docs.rs/logos) and the parser uses [chumsky](https://docs.rs/chumsky).

## Installation

```sh
cargo add panproto-expr-parser
```

## Example

`parse` returns a `Vec` of errors, which you convert before using `?`:

```rust
use panproto_expr_parser::{parse, pretty_print, tokenize};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tokens = tokenize(r"\x -> x * 2 + 1")?;
    let expr = parse(&tokens).map_err(|errors| format!("{errors:?}"))?;
    println!("{}", pretty_print(&expr));
    Ok(())
}
```

## Related crates

- [`panproto-expr`](https://docs.rs/panproto-expr): the AST and evaluator
- [`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl): embeds expressions in lens documents

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
