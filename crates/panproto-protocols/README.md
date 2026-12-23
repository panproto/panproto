# panproto-protocols

[![crates.io](https://img.shields.io/crates/v/panproto-protocols.svg)](https://crates.io/crates/panproto-protocols)
[![docs.rs](https://docs.rs/panproto-protocols/badge.svg)](https://docs.rs/panproto-protocols)
[![MSRV](https://img.shields.io/crates/msrv/panproto-protocols)](https://crates.io/crates/panproto-protocols)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Protocol definitions and schema parsers for data formats, APIs, databases and serialization languages.

## Overview

`parse_schema_document` dispatches a JSON document by protocol name, and `parse_schema_source` does the same for text formats such as SQL DDL, GraphQL SDL and Protobuf. Each format module also exposes its own `protocol()`, parser and emitter. Programming-language source is handled by [`panproto-parse`](https://docs.rs/panproto-parse).

## Installation

```sh
cargo add panproto-protocols serde_json
```

## Example

Parse an [AT Protocol Lexicon](https://atproto.com/specs/lexicon):

```rust
use panproto_protocols::atproto;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let document = serde_json::json!({
        "lexicon": 1,
        "id": "com.example.post",
        "defs": {
            "main": {
                "type": "record",
                "record": {
                    "type": "object",
                    "properties": { "text": { "type": "string" } }
                }
            }
        }
    });
    let schema = atproto::parse_lexicon(&document)?;
    println!("{} vertices", schema.vertices.len());
    Ok(())
}
```

## Feature flags

`fixtures` builds the corpus generators used by this repository.

## Caveats

`parse_schema_bundle` resolves references across several documents for the bundle protocols reported by `bundle_parser_protocols()`; other protocols are parsed one document at a time.

## Related crates

- [`panproto-schema`](https://docs.rs/panproto-schema): the parsed representation
- [`panproto-gat`](https://docs.rs/panproto-gat): the theories behind each protocol
- [`panproto-io`](https://docs.rs/panproto-io): instance data codecs

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
