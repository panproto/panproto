# panproto-lens

[![crates.io](https://img.shields.io/crates/v/panproto-lens.svg)](https://crates.io/crates/panproto-lens)
[![docs.rs](https://docs.rs/panproto-lens/badge.svg)](https://docs.rs/panproto-lens)
[![MSRV](https://img.shields.io/crates/msrv/panproto-lens)](https://crates.io/crates/panproto-lens)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Bidirectional lenses between schemas, with a complement that records what the forward direction discards.

## Overview

`get` turns a source instance into a view and a `Complement`; `put` rebuilds a source from a view and that complement. `Protolens` and `ProtolensChain` describe transformations that can be instantiated at many schemas, and `auto_generate` searches for a lens between two schemas. Symmetric and edit lenses are also provided. The design follows the lens account of [Foster et al.](https://doi.org/10.1145/1232420.1232424).

## Installation

```sh
cargo add panproto-lens panproto-inst panproto-schema serde_json
```

## Example

```rust
use panproto_inst::parse_json;
use panproto_lens::{AutoLensConfig, auto_generate, check_laws, get, put};
use panproto_schema::{Protocol, SchemaBuilder};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = Protocol::default();
    let old = SchemaBuilder::new(&protocol)
        .vertex("user", "object", None)?
        .vertex("name", "string", None)?
        .edge("user", "name", "prop", Some("name"))?
        .entry("user")
        .build()?;
    let new = old.clone();

    let generated = auto_generate(&old, &new, &protocol, &AutoLensConfig::default())?;
    let source = parse_json(&old, &protocol, "user", &json!({ "name": "Ada" }))?;
    let (view, complement) = get(&generated.lens, &source)?;
    let restored = put(&generated.lens, &view, &complement)?;
    assert_eq!(restored.node_count(), source.node_count());
    check_laws(&generated.lens, &source)?;
    Ok(())
}
```

## Feature flags

`fault-injection` exists for the crate's own tests.

## Caveats

`check_laws` runs five checks on one source instance and a finite set of single-step view mutations: GetPut, PutGet, totality, PutTwice and congruence. Success means that no counterexample was found in that set. It is not a proof over all sources or views. An `OpticKind` is assigned from the structure of a transformation and does not certify the laws.

## Related crates

- [`panproto-mig`](https://docs.rs/panproto-mig): the compiled migration inside a lens
- [`panproto-inst`](https://docs.rs/panproto-inst): instances and complements
- [`panproto-lens-dsl`](https://docs.rs/panproto-lens-dsl): declarative lens documents

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
