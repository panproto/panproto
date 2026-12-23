# panproto-c

[![crates.io](https://img.shields.io/crates/v/panproto-c.svg)](https://crates.io/crates/panproto-c)
[![docs.rs](https://docs.rs/panproto-c/badge.svg)](https://docs.rs/panproto-c)
[![MSRV](https://img.shields.io/crates/msrv/panproto-c)](https://crates.io/crates/panproto-c)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The C ABI of panproto, generated with [`safer-ffi`](https://docs.rs/safer-ffi).

## Overview

C programs and the [Haskell](https://github.com/panproto/panproto/tree/main/bindings/haskell) and [Swift](https://github.com/panproto/panproto/tree/main/bindings/swift) bindings use this library. State stays in Rust behind `uint32_t` handles, and structured values cross as [CBOR](https://cbor.io/) buffers.

## Installation

Each [GitHub release](https://github.com/panproto/panproto/releases) carries prebuilt `panproto-c` archives. To build from the workspace root:

```sh
cargo build -p panproto-c --release
```

This produces `cdylib`, `staticlib` and `rlib` outputs. The header is [`include/panproto.h`](include/panproto.h).

## Example

```c
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include "panproto.h"

int main(void) {
    Vec_uint8_t protocols = {0};
    if (pp_registry_list_builtin(&protocols) != 0) {
        return 1;
    }
    printf("%zu bytes of CBOR\n", protocols.len);
    pp_buf_free(protocols);
    return 0;
}
```

## Feature flags

No feature is enabled by default.

| Feature | Effect |
|---|---|
| `full-parse` | source-language parsers |
| `project` | multi-file project assembly |
| `git` | the Git bridge |
| `format-preserving` | tree-sitter parse and emit |
| `full` | the four features above |
| `headers` | the header-generation test |
| `panic-test` | a panic probe for boundary tests |

## Status codes

The numeric values are part of the ABI.

| Code | Variant | Meaning |
|---:|---|---|
| 0 | `Ok` | success |
| 1 | `Err` | unclassified failure |
| 2 | `Panic` | a Rust panic, caught at the boundary |
| 3 | `InvalidHandle` | the handle refers to no live resource |
| 4 | `TypeMismatch` | the handle names another resource type |
| 5 | `Serialization` | CBOR encoding or decoding failed |
| 6 | `Internal` | internal panproto error |
| 7 | `Operation` | a migration, lens, VCS, parse or other domain operation failed |
| 8 | `NotSingleStage` | a lens path has more than one normal-form group where one concrete lens is returned |

## Caveats

- Free each handle once with `pp_handle_free()` and discard it. Slots are reused, so a stale handle can refer to a newer resource, and freeing the stale handle frees that resource.
- Free each returned buffer once with `pp_buf_free()`. A second free is undefined behavior.
- The last-error slot is process-wide and holds one error. Concurrent callers must serialize each failing call with its `pp_last_error_take()`.

The full contract is in [`CONTRACT.md`](CONTRACT.md).

## Development

After changing an exported function, regenerate the header and run the Swift parity check:

```sh
PP_REGEN_HEADERS=1 cargo test -p panproto-c --features headers --test headers -- generate_headers
python3 bindings/swift/Scripts/parity-gate.py
```

## Related crates

- [`panproto-core`](https://docs.rs/panproto-core): the Rust library behind the ABI
- [`panproto-wasm`](https://docs.rs/panproto-wasm): the WebAssembly interface

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
