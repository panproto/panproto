# panproto-dsl-eval

[![crates.io](https://img.shields.io/crates/v/panproto-dsl-eval.svg)](https://crates.io/crates/panproto-dsl-eval)
[![docs.rs](https://docs.rs/panproto-dsl-eval/badge.svg)](https://docs.rs/panproto-dsl-eval)
[![MSRV](https://img.shields.io/crates/msrv/panproto-dsl-eval)](https://crates.io/crates/panproto-dsl-eval)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Nickel, JSON and YAML evaluation shared by the panproto document formats.

## Overview

[`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl) and [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl) use this crate so that the [Nickel](https://nickel-lang.org) evaluator is integrated once. `eval_nickel`, `eval_json` and `eval_yaml` deserialize into any type that implements `serde::Deserialize`. A `BundledContract` is a Nickel contract library that documents import as `panproto/<file_name>`.

## Installation

```sh
cargo add panproto-dsl-eval
cargo add serde --features derive
```

## Example

```rust
use panproto_dsl_eval::eval_yaml;
use serde::Deserialize;

#[derive(Deserialize)]
struct Document {
    id: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let document: Document = eval_yaml("id: example")?;
    assert_eq!(document.id, "example");
    Ok(())
}
```

With a Nickel contract:

```rust
use panproto_dsl_eval::{BundledContract, eval_nickel};
use serde::Deserialize;

#[derive(Deserialize)]
struct Document {
    id: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let contract = BundledContract {
        file_name: "doc.ncl",
        source: "{ Doc = { id | String } }",
    };
    let source = r#"
let C = import "panproto/doc.ncl" in
{ id = "example" } | C.Doc
"#;
    let document: Document = eval_nickel(source, &[], &contract)?;
    assert_eq!(document.id, "example");
    Ok(())
}
```

## Related crates

- [`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl): lens documents
- [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl): theory documents

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
