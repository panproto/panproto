# panproto-wasm

[![crates.io](https://img.shields.io/crates/v/panproto-wasm.svg)](https://crates.io/crates/panproto-wasm)
[![docs.rs](https://docs.rs/panproto-wasm/badge.svg)](https://docs.rs/panproto-wasm)
[![MSRV](https://img.shields.io/crates/msrv/panproto-wasm)](https://crates.io/crates/panproto-wasm)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The [wasm-bindgen](https://rustwasm.github.io/docs/wasm-bindgen/) interface to panproto.

## Overview

This crate is the WebAssembly module inside [`@panproto/core`](https://github.com/panproto/panproto/tree/main/bindings/typescript). JavaScript and TypeScript applications should use that package:

```sh
npm install @panproto/core
```

Depend on this crate only to work with the wasm-bindgen boundary directly (`cargo add panproto-wasm`).

## Boundary model

Protocols, schemas, migrations, registries, theories, repositories, lenses and data sets stay in a thread-local table, and JavaScript holds a `u32` handle to each. Instances and most requests and responses cross as [MessagePack](https://msgpack.org/) bytes. The generated `panproto_wasm.d.ts` lists every export and its signature.

## Building

From the workspace root, with [wasm-pack](https://rustwasm.github.io/wasm-pack/):

```sh
wasm-pack build crates/panproto-wasm --target web --release \
  --out-dir pkg --out-name panproto_wasm
```

## Feature flags

`format-preserving` adds the tree-sitter codecs for YAML, TOML and CSV. No feature is enabled by default.

## Caveats

- Release each handle with `free_handle()`. A later allocation may reuse its number.
- The repository exports use an in-memory store and do not touch a Git repository on disk.
- Callers of `execute_query` and `execute_query_with_schema_handle` must use the Rust field names and the externally tagged expression encoding.

## Related crates

- [`panproto-core`](https://docs.rs/panproto-core): the library behind the exports
- [`panproto-c`](https://docs.rs/panproto-c): the C interface

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
