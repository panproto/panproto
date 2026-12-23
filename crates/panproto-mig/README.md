# panproto-mig

[![crates.io](https://img.shields.io/crates/v/panproto-mig.svg)](https://crates.io/crates/panproto-mig)
[![docs.rs](https://docs.rs/panproto-mig/badge.svg)](https://docs.rs/panproto-mig)
[![MSRV](https://img.shields.io/crates/msrv/panproto-mig)](https://crates.io/crates/panproto-mig)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Schema migrations: existence checks, compilation, composition, inversion and search.

## Overview

A `Migration` maps the vertices and edges of a source schema to a target schema. `compile` checks that the mapped fragment is a schema morphism and produces the tables that move data. The crate also searches for total morphisms and partial spans between schemas, and runs the chase over dependencies.

## Installation

```sh
cargo add panproto-mig panproto-schema
```

## Example

Compile the identity migration of a schema:

```rust
use panproto_mig::{Migration, compile};
use panproto_schema::{Protocol, SchemaBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = SchemaBuilder::new(&Protocol::default())
        .vertex("user", "object", None)?
        .vertex("name", "string", None)?
        .edge("user", "name", "prop", Some("name"))?
        .entry("user")
        .build()?;

    let vertices = schema.vertices.keys().cloned().collect::<Vec<_>>();
    let edges = schema.edges.keys().cloned().collect::<Vec<_>>();
    let migration = Migration::identity(&vertices, &edges);
    let compiled = compile(&schema, &schema, &migration)?;
    assert_eq!(compiled.surviving_verts.len(), 2);
    Ok(())
}
```

## Feature flags

`oracle` compiles an exhaustive search used to measure the search against the true optimum. Release builds do not need it.

## Caveats

`lift_wtype`, `lift_functor` and `lift_graph` project the surviving fragment from source to target; they are not the categorical `Delta`. A search that runs out of budget can return a feasible result with no optimality claim, so read the `SpanCertificate` or solver outcome before you call a result optimal.

## Related crates

- [`panproto-schema`](https://docs.rs/panproto-schema): the schemas being mapped
- [`panproto-inst`](https://docs.rs/panproto-inst): the instances being moved
- [`panproto-lens`](https://docs.rs/panproto-lens): lenses built on compiled migrations
- [`panproto-check`](https://docs.rs/panproto-check): compatibility reports

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
