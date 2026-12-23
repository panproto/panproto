# panproto-git-remote

[![crates.io](https://img.shields.io/crates/v/panproto-git-remote.svg)](https://crates.io/crates/panproto-git-remote)
[![MSRV](https://img.shields.io/crates/msrv/panproto-git-remote)](https://crates.io/crates/panproto-git-remote)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

A [Git remote helper](https://git-scm.com/docs/gitremote-helpers) for `panproto://` URLs.

## Overview

The crate builds the `git-remote-panproto` binary, which Git invokes for `panproto://` remotes. On push it imports Git commits with [`panproto-git`](https://docs.rs/panproto-git) and sends them with [`panproto-xrpc`](https://docs.rs/panproto-xrpc); on fetch it translates in the other direction.

## Installation

```sh
# Homebrew
brew install panproto/tap/panproto-git-remote

# Linux or macOS
curl --proto '=https' -LsSf \
  https://github.com/panproto/panproto/releases/latest/download/panproto-git-remote-installer.sh | sh

# Windows PowerShell
powershell -ExecutionPolicy ByPass -c \
  "irm https://github.com/panproto/panproto/releases/latest/download/panproto-git-remote-installer.ps1 | iex"

# Cargo, from the Git repository
cargo install --git https://github.com/panproto/panproto panproto-git-remote
```

The release installers, the Homebrew formula and a Git install include the `group-core` grammars (Python, JavaScript, TypeScript, Java, C#, C++, PHP, Bash, C, Go and Rust). `cargo install panproto-git-remote` from crates.io also builds, but the result has no grammars, so it stores every file as raw text or bytes.

## Usage

```sh
git remote add node panproto://<did>/<repo>
git push node main

# Import commits into the cache ahead of a push (default revision: HEAD).
git-remote-panproto warm [<revspec>]

# Install a post-commit hook that keeps the cache warm.
git-remote-panproto install-hooks
```

## Environment variables

A push reads its token from the first of `PANPROTO_PUSH_TOKEN` and `PANPROTO_TOKEN` that is set. `PANPROTO_NODE_URL` sets the node's HTTP base. The `cospan://` prefix and the `COSPAN_*` variables are accepted as fallbacks.

## Caveats

Commits keep author names, timestamps, messages and parent links, but not author email addresses. Export writes `<author>@panproto`. Per-remote state is kept under `$GIT_DIR/panproto-cache/<remote>/`.

## Related crates

- [`panproto-git`](https://docs.rs/panproto-git): the translation
- [`panproto-xrpc`](https://docs.rs/panproto-xrpc): the node client
- [`panproto-vcs`](https://docs.rs/panproto-vcs): the object store

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
