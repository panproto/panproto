# panproto-xrpc

[![crates.io](https://img.shields.io/crates/v/panproto-xrpc.svg)](https://crates.io/crates/panproto-xrpc)
[![docs.rs](https://docs.rs/panproto-xrpc/badge.svg)](https://docs.rs/panproto-xrpc)
[![MSRV](https://img.shields.io/crates/msrv/panproto-xrpc)](https://crates.io/crates/panproto-xrpc)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

HTTP client for the `dev.panproto.node.*` [XRPC](https://atproto.com/specs/xrpc) endpoints.

## Overview

`NodeClient` reads objects and refs from a panproto node, pushes and pulls between a node and a local store, and writes with a bearer token.

## Installation

```sh
cargo add panproto-xrpc panproto-vcs
cargo add tokio --features macros,rt-multi-thread
```

## Example

The client is asynchronous; this example uses [Tokio](https://tokio.rs/):

```rust
use panproto_vcs::FsStore;
use panproto_xrpc::NodeClient;
use std::path::Path;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let token = std::env::var("PANPROTO_TOKEN")?;
    let client = NodeClient::new("https://node.example.com", "did:plc:abc123", "schemas")
        .with_token(&token);
    let mut store = FsStore::open(Path::new("."))?;

    let pushed = client.push(&store).await?;
    println!("pushed {} objects", pushed.objects_pushed);

    let pulled = client.pull(&mut store).await?;
    println!("fetched {} objects", pulled.objects_fetched);

    let listing = client.list_commits(Some("main"), Some(10)).await?;
    for commit in listing.commits {
        println!("{} {}", commit.oid, commit.summary);
    }
    Ok(())
}
```

## Configuration

`NodeClient::from_url` accepts `panproto://did/repo` URLs and takes the HTTP base from `PANPROTO_NODE_URL`, defaulting to `https://node.panproto.dev`.

## Related crates

- [`panproto-vcs`](https://docs.rs/panproto-vcs): the local store
- [`panproto-git-remote`](https://docs.rs/panproto-git-remote): the Git remote helper built on this client

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
