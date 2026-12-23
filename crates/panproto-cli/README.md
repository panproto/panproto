# panproto-cli

[![crates.io](https://img.shields.io/crates/v/panproto-cli.svg)](https://crates.io/crates/panproto-cli)
[![MSRV](https://img.shields.io/crates/msrv/panproto-cli)](https://crates.io/crates/panproto-cli)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

`schema`, the command-line interface to panproto.

## Overview

`schema` validates and compares schemas, checks and applies migrations, generates lenses, versions schemas and data, parses source code, bridges to Git and talks to panproto nodes.

## Installation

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

## Usage

```sh
# Summarize the schema of a source tree.
schema parse project ./src

# Commit a serialized schema.
schema init
schema add schema-v1.json
schema commit -m "initial schema"

# Check a migration mapping.
schema check --src schema-v1.json --tgt schema-v2.json --mapping migration.json

# Generate a lens between two schemas.
schema lens generate --protocol atproto schema-v1.json schema-v2.json

# Import a Git history.
schema git import ./my-git-repo HEAD
```

| Area | Commands |
|---|---|
| Schema analysis | `validate`, `check`, `compat`, `scaffold`, `normalize`, `typecheck`, `verify` |
| Repository | `init`, `add`, `commit`, `status`, `log`, `diff`, `show`, `branch`, `tag`, `checkout` |
| History | `merge`, `rebase`, `cherry-pick`, `reset`, `stash`, `reflog`, `bisect`, `blame`, `gc` |
| Migration | `lift`, `integrate`, `auto-migrate` |
| Language tools | `expr`, `enrich`, `theory`, `lens`, `parse`, `git`, `data` |
| Remotes | `remote`, `push`, `pull`, `fetch`, `clone` |

`schema <command> --help` documents each command.

## Caveats

- `schema lift --direction restrict` projects data from the source schema to the target schema. It is not the categorical `Delta` functor.
- `pi` on tables computes the right Kan extension and refuses a migration that leaves a target column without a source column. `pi` on trees accepts only vertex-injective mappings.
- A registered grammar does not imply that canonical emission is tested for that language.
- The expression REPL has no instance attached, so graph-query built-ins fail there.

## Related crates

- [`panproto-core`](https://docs.rs/panproto-core): the library interface
- [`panproto-parse`](https://docs.rs/panproto-parse): the source parsers
- [`panproto-git-remote`](https://github.com/panproto/panproto/tree/main/crates/panproto-git-remote): the `panproto://` remote helper

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
