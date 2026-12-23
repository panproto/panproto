# panproto-git

[![crates.io](https://img.shields.io/crates/v/panproto-git.svg)](https://crates.io/crates/panproto-git)
[![docs.rs](https://docs.rs/panproto-git/badge.svg)](https://docs.rs/panproto-git)
[![MSRV](https://img.shields.io/crates/msrv/panproto-git)](https://crates.io/crates/panproto-git)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Translates between a [Git](https://git-scm.com/) repository and a [`panproto-vcs`](https://docs.rs/panproto-vcs) store.

## Overview

`import_git_repo` parses the tree of each ancestor of a revision and writes panproto commits. `export_to_git` writes one panproto commit back to Git. Incremental and persistent-cache import functions are also provided.

## Installation

```sh
cargo add panproto-git panproto-vcs git2@0.21
```

## Example

Run inside a Git repository:

```rust
use panproto_git::{export_to_git, import_git_repo};
use panproto_vcs::MemStore;
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let git_repo = git2::Repository::open(".")?;
    let mut store = MemStore::new();
    let imported = import_git_repo(&git_repo, &mut store, "HEAD")?;

    let out = git2::Repository::init("exported")?;
    let parents = HashMap::new();
    let exported = export_to_git(&store, &out, imported.head_id, &parents, None)?;
    println!("{} files", exported.file_count);
    Ok(())
}
```

## Caveats

Author email addresses are not retained, and export writes `<author>@panproto`. Export reconstructs source files only when the schema still has its layout constraints, so it is not a byte-for-byte inverse of import. Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. With the crates.io release, imported files are stored raw; depend on the [Git repository](https://github.com/panproto/panproto) for parsed schemas.

## Related crates

- [`panproto-project`](https://docs.rs/panproto-project): parses each Git tree
- [`panproto-vcs`](https://docs.rs/panproto-vcs): the destination store
- [`panproto-git-remote`](https://docs.rs/panproto-git-remote): the `panproto://` remote helper

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
