# panproto-vcs

[![crates.io](https://img.shields.io/crates/v/panproto-vcs.svg)](https://crates.io/crates/panproto-vcs)
[![docs.rs](https://docs.rs/panproto-vcs/badge.svg)](https://docs.rs/panproto-vcs)
[![MSRV](https://img.shields.io/crates/msrv/panproto-vcs)](https://crates.io/crates/panproto-vcs)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Content-addressed version control for schemas and the data under them.

## Overview

A `Repository` stores schemas, migrations, data sets, protocols and commits under `.panproto`, identified by [BLAKE3](https://docs.rs/blake3) digests. It supports staging, commits, branches, tags, merge, rebase and garbage collection. `MemStore` provides the same storage interface in memory.

## Installation

```sh
cargo add panproto-vcs panproto-schema
```

## Example

```rust
use panproto_schema::{Protocol, SchemaBuilder};
use panproto_vcs::Repository;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = SchemaBuilder::new(&Protocol::default())
        .vertex("user", "object", None)?
        .entry("user")
        .build()?;

    std::fs::create_dir_all("workspace")?;
    let mut repo = Repository::init(Path::new("workspace"))?;
    repo.add(&schema)?;
    let commit_id = repo.commit("initial schema", "alice")?;
    println!("{commit_id}");
    Ok(())
}
```

## Caveats

A schema commit does not capture the field values a migration drops. Data moves only when you call `migrate_forward`, and `migrate_backward` needs the complement that call stored. Merge identifies additions that have the same name and definition, so it computes an amalgamated quotient and not a free pushout. Protocol equations are checked only for theories registered with `set_protocol_theory`.

## Related crates

- [`panproto-check`](https://docs.rs/panproto-check): diffs used at staging
- [`panproto-mig`](https://docs.rs/panproto-mig): migrations recorded between commits
- [`panproto-git`](https://docs.rs/panproto-git): the Git bridge
- [`panproto-xrpc`](https://docs.rs/panproto-xrpc): remote synchronisation

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
