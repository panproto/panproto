# panproto-inst

[![crates.io](https://img.shields.io/crates/v/panproto-inst.svg)](https://crates.io/crates/panproto-inst)
[![docs.rs](https://docs.rs/panproto-inst/badge.svg)](https://docs.rs/panproto-inst)
[![MSRV](https://img.shields.io/crates/msrv/panproto-inst)](https://crates.io/crates/panproto-inst)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Data instances under a panproto schema, and the transformations that carry them between schemas.

## Overview

Instances come in three shapes: trees (`WInstance`), tables (`FInstance`) and graphs (`GInstance`). The crate parses and emits JSON, validates instances against schemas, restricts and extends them along compiled migrations, and computes the adjoint data-migration functors in its [`adjunction`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/) module, following [Spivak](https://doi.org/10.1016/j.ic.2012.05.001).

## Installation

```sh
cargo add panproto-inst panproto-schema serde_json
```

## Example

Parse JSON into a tree instance and write it back:

```rust
use panproto_inst::{parse_json, to_json};
use panproto_schema::{Protocol, SchemaBuilder};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = Protocol::default();
    let schema = SchemaBuilder::new(&protocol)
        .vertex("user", "object", None)?
        .vertex("name", "string", None)?
        .edge("user", "name", "prop", Some("name"))?
        .entry("user")
        .build()?;

    let input = json!({ "name": "Ada" });
    let instance = parse_json(&schema, &protocol, "user", &input)?;
    let output = to_json(&schema, &instance)?;
    assert_eq!(output, input);
    Ok(())
}
```

## Caveats

`wtype_restrict`, `functor_restrict` and `graph_restrict` run from the source to the target and keep the part that survives the migration. They are not the categorical restriction functor `Delta`; use `w_delta`, `f_delta` or `g_delta` for that. The tree (W-type) adjunction is defined only for injective total maps.

## Related crates

- [`panproto-mig`](https://docs.rs/panproto-mig): compiling migrations
- [`panproto-lens`](https://docs.rs/panproto-lens): reversible transformations
- [`panproto-io`](https://docs.rs/panproto-io): codecs for other data formats

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
