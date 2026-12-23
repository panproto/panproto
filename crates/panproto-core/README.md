# panproto-core

[![crates.io](https://img.shields.io/crates/v/panproto-core.svg)](https://crates.io/crates/panproto-core)
[![docs.rs](https://docs.rs/panproto-core/badge.svg)](https://docs.rs/panproto-core)
[![MSRV](https://img.shields.io/crates/msrv/panproto-core)](https://crates.io/crates/panproto-core)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The panproto libraries behind one dependency.

## Overview

panproto parses and compares schemas, builds migrations and lenses, transforms data, and keeps schema history. `panproto-core` re-exports the library crates as modules: `check`, `expr`, `expr_parser`, `gat`, `inst`, `io`, `lens`, `lens_dsl`, `mig`, `protocols`, `schema`, `theory_dsl` and `vcs`. Depend on it when you use several of them; depend on a single crate when you need only one.

## Installation

```sh
cargo add panproto-core
```

## Example

Build two versions of a schema and classify the change between them:

```rust
use panproto_core::{check, protocols, schema};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = protocols::atproto::protocol();
    let old = schema::SchemaBuilder::new(&protocol)
        .vertex("post", "record", None)?
        .vertex("post:body", "object", None)?
        .vertex("post:body.text", "string", None)?
        .edge("post", "post:body", "record-schema", None)?
        .edge("post:body", "post:body.text", "prop", Some("text"))?
        .entry("post")
        .build()?;
    let new = schema::SchemaBuilder::new(&protocol)
        .vertex("post", "record", None)?
        .vertex("post:body", "object", None)?
        .edge("post", "post:body", "record-schema", None)?
        .entry("post")
        .build()?;

    let report = check::classify(&check::diff(&old, &new), &protocol);
    println!("{}", check::report_text(&report));
    Ok(())
}
```

## Feature flags

No feature is enabled by default.

| Feature | Effect |
|---|---|
| `full-parse` | adds the `parse` module ([`panproto-parse`](https://docs.rs/panproto-parse)) |
| `project` | adds the `project` module ([`panproto-project`](https://docs.rs/panproto-project)); enables `full-parse` |
| `git` | adds the `git` module ([`panproto-git`](https://docs.rs/panproto-git)); enables `project` |
| `tree-sitter` | enables the `tree-sitter` feature of [`panproto-io`](https://docs.rs/panproto-io) |

## Caveats

Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. To use the grammar-backed features with the bundled grammars, depend on the [Git repository](https://github.com/panproto/panproto):

```sh
cargo add --git https://github.com/panproto/panproto panproto-core --features full-parse
```

## Related crates

- [`panproto-schema`](https://docs.rs/panproto-schema): schema graphs
- [`panproto-check`](https://docs.rs/panproto-check): diffing and compatibility classification
- [`panproto-lens`](https://docs.rs/panproto-lens): bidirectional lenses
- [`panproto-cli`](https://docs.rs/panproto-cli): the `schema` command line

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
