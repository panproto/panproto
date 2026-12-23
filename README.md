<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/brand/mark-light.svg">
  <source media="(prefers-color-scheme: light)" srcset=".github/brand/mark-dark.svg">
  <img alt="panproto" src=".github/brand/mark-512.png" width="80">
</picture>

# panproto

[![CI](https://github.com/panproto/panproto/actions/workflows/ci.yml/badge.svg)](https://github.com/panproto/panproto/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/panproto-core.svg)](https://crates.io/crates/panproto-core)
[![docs.rs](https://docs.rs/panproto-core/badge.svg)](https://docs.rs/panproto-core)
[![npm](https://img.shields.io/npm/v/@panproto/core)](https://www.npmjs.com/package/@panproto/core)
[![PyPI](https://img.shields.io/pypi/v/panproto)](https://pypi.org/project/panproto/)
[![MSRV](https://img.shields.io/crates/msrv/panproto-core)](https://crates.io/crates/panproto-core)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

</div>

panproto is a schematic version control system: it parses schemas and source code, classifies changes between them, migrates data across those changes, and records the history.

## Overview

A schema, whether it is an [AT Protocol](https://atproto.com/) Lexicon, a SQL table definition or a source file, is represented as a typed graph governed by a protocol. On that representation panproto provides:

- parsers for schema formats, and [tree-sitter](https://tree-sitter.github.io/) parsing for source code;
- diffing, with each change classified as compatible or breaking;
- migrations that move data from one schema to another;
- bidirectional lenses that keep what a transformation discards, so it can be restored;
- a content-addressed repository for schemas and data, with a bridge to Git.

It is written in Rust, ships the `schema` command line, and has bindings for TypeScript, Python, Haskell and Swift.

## Example

With the command line:

```sh
schema validate --protocol atproto lexicon.json
schema compat old.json new.json --protocol atproto

schema init
schema add schema.json
schema commit -m "initial schema"
schema log

schema parse file src/main.ts
```

`validate` and `compat` read schema documents of the protocol named by `--protocol`. `add` takes a serialized panproto schema.

As a library, classifying a change that removes a field:

```sh
cargo add panproto-core
```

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

## Installation

### Command line

```sh
# Homebrew
brew install panproto/tap/panproto-cli

# Linux or macOS
curl --proto '=https' -LsSf \
  https://github.com/panproto/panproto/releases/latest/download/panproto-cli-installer.sh | sh

# Windows PowerShell
powershell -ExecutionPolicy ByPass -c \
  "irm https://github.com/panproto/panproto/releases/latest/download/panproto-cli-installer.ps1 | iex"

# Cargo, from the Git repository
cargo install --git https://github.com/panproto/panproto panproto-cli
```

The release installers, the Homebrew formula and a Git install include the `group-core` grammars (Python, JavaScript, TypeScript, Java, C#, C++, PHP, Bash, C, Go and Rust). `cargo install panproto-cli` from crates.io also builds, but the result has no grammars, so `schema parse` recognizes no source language.

### Libraries

| Language | Install | Guide |
|---|---|---|
| Rust | `cargo add panproto-core` | [docs.rs](https://docs.rs/panproto-core) |
| TypeScript | `npm install @panproto/core` | [`bindings/typescript`](bindings/typescript) |
| Python 3.13+ | `pip install panproto` | [`bindings/python`](bindings/python) |
| Haskell | from source | [`bindings/haskell`](bindings/haskell) |
| Swift | Swift Package Manager | [`bindings/swift`](bindings/swift) |

Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. Rust applications that need the bundled grammars depend on this Git repository:

```sh
cargo add --git https://github.com/panproto/panproto panproto-core --features full-parse
```

## Crates

| Crate | Purpose |
|---|---|
| [`panproto-core`](crates/panproto-core) | re-exports the libraries |
| [`panproto-gat`](crates/panproto-gat), [`panproto-gat-macros`](crates/panproto-gat-macros) | generalized algebraic theories |
| [`panproto-schema`](crates/panproto-schema), [`panproto-inst`](crates/panproto-inst) | schemas and instances |
| [`panproto-mig`](crates/panproto-mig), [`panproto-lens`](crates/panproto-lens), [`panproto-check`](crates/panproto-check) | migrations, lenses, compatibility |
| [`panproto-expr`](crates/panproto-expr), [`panproto-expr-parser`](crates/panproto-expr-parser) | expression language |
| [`panproto-lens-dsl`](crates/panproto-lens-dsl), [`panproto-theory-dsl`](crates/panproto-theory-dsl), [`panproto-dsl-eval`](crates/panproto-dsl-eval) | declarative documents |
| [`panproto-protocols`](crates/panproto-protocols), [`panproto-io`](crates/panproto-io) | schema formats and data codecs |
| [`panproto-parse`](crates/panproto-parse), [`panproto-grammars`](crates/panproto-grammars), [`panproto-project`](crates/panproto-project) | source code parsing |
| [`panproto-vcs`](crates/panproto-vcs), [`panproto-git`](crates/panproto-git), [`panproto-git-remote`](crates/panproto-git-remote), [`panproto-xrpc`](crates/panproto-xrpc) | version control and remotes |
| [`panproto-cli`](crates/panproto-cli) | the `schema` command |
| [`panproto-wasm`](crates/panproto-wasm), [`panproto-c`](crates/panproto-c), [`panproto-py`](crates/panproto-py) | foreign interfaces |

## Feature flags

`panproto-core` enables no feature by default. `full-parse` adds source parsing, `project` adds multi-file projects, `git` adds the Git bridge and `tree-sitter` adds layout-preserving codecs. [`panproto-parse`](crates/panproto-parse) documents the grammar groups.

## Minimum supported Rust version

The minimum is the `rust-version` declared in [`Cargo.toml`](Cargo.toml), shown in the MSRV badge above.

## Documentation

- [The panproto book](https://panproto.dev/book/)
- [API documentation](https://docs.rs/panproto-core)
- [Changelog](CHANGELOG.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for building and testing, the [code of conduct](CODE_OF_CONDUCT.md), and [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

## License

[MIT](LICENSE)
