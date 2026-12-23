# panproto-project

[![crates.io](https://img.shields.io/crates/v/panproto-project.svg)](https://crates.io/crates/panproto-project)
[![docs.rs](https://docs.rs/panproto-project/badge.svg)](https://docs.rs/panproto-project)
[![MSRV](https://img.shields.io/crates/msrv/panproto-project)](https://crates.io/crates/panproto-project)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Builds one schema from a directory of source and data files.

## Overview

`ProjectBuilder` parses each file with a [`panproto-parse`](https://docs.rs/panproto-parse) registry, prefixes vertex IDs with the file path, and adds `imports` edges where its resolver finds a match. An optional `panproto.toml` sets exclusion globs and per-package protocol overrides.

## Installation

```sh
cargo add panproto-project
```

## Example

```rust
use panproto_project::ProjectBuilder;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("demo")?;
    std::fs::write("demo/main.py", "x = 1\n")?;

    let mut builder = ProjectBuilder::new();
    builder.add_directory(Path::new("demo"))?;
    let project = builder.build()?;
    assert_eq!(project.file_map.len(), 1);
    Ok(())
}
```

## Caveats

A file with no matching parser, or one whose parser fails, is stored as raw text or bytes. Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. With the crates.io release every file takes this raw path; depend on the [Git repository](https://github.com/panproto/panproto) for parsed schemas. Import edges come from heuristics and may be incomplete.

## Related crates

- [`panproto-parse`](https://docs.rs/panproto-parse): the parsers
- [`panproto-vcs`](https://docs.rs/panproto-vcs): storage for per-file schemas
- [`panproto-git`](https://docs.rs/panproto-git): importing Git history

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
