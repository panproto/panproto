# panproto-check

[![crates.io](https://img.shields.io/crates/v/panproto-check.svg)](https://crates.io/crates/panproto-check)
[![docs.rs](https://docs.rs/panproto-check/badge.svg)](https://docs.rs/panproto-check)
[![MSRV](https://img.shields.io/crates/msrv/panproto-check)](https://crates.io/crates/panproto-check)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Diffs two schemas and classifies the change as compatible or breaking.

## Overview

`diff` compares two `Schema` values. `classify` reads the result against a `Protocol` and returns a `CompatReport` with a `Classification` of fully compatible, backward compatible or breaking. Reports render as text or JSON and can be grouped by scope.

## Installation

```sh
cargo add panproto-check panproto-protocols panproto-schema
```

## Example

```rust
use panproto_check::{Classification, classify, diff, report_text};
use panproto_protocols::atproto;
use panproto_schema::SchemaBuilder;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = atproto::protocol();
    let old = SchemaBuilder::new(&protocol)
        .vertex("post", "record", None)?
        .vertex("post:body", "object", None)?
        .vertex("post:body.text", "string", None)?
        .edge("post", "post:body", "record-schema", None)?
        .edge("post:body", "post:body.text", "prop", Some("text"))?
        .entry("post")
        .build()?;
    let new = SchemaBuilder::new(&protocol)
        .vertex("post", "record", None)?
        .vertex("post:body", "object", None)?
        .edge("post", "post:body", "record-schema", None)?
        .entry("post")
        .build()?;

    let report = classify(&diff(&old, &new), &protocol);
    if report.classification == Classification::Breaking {
        eprintln!("{}", report_text(&report));
    }
    assert_eq!(report.classification, Classification::Breaking);
    Ok(())
}
```

## Caveats

The classifier is conservative: a constraint change whose direction it cannot order is treated as breaking. Use `classify_with_schemas` to also detect a downgrade in a stored coercion class.

## Related crates

- [`panproto-schema`](https://docs.rs/panproto-schema): the schemas being compared
- [`panproto-protocols`](https://docs.rs/panproto-protocols): protocol definitions
- [`panproto-vcs`](https://docs.rs/panproto-vcs): uses the diff to stage and merge schemas

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
