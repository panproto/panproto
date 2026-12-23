# panproto

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Haskell](https://img.shields.io/badge/GHC-9.12-blue.svg)](https://www.haskell.org/ghc/)

Haskell bindings for [panproto](https://github.com/panproto/panproto), a schematic version control system.

## Overview

The default `Rust` backend calls [`panproto-c`](../../crates/panproto-c) through the FFI. The `Native` backend implements protocol and schema round trips and the pure value algebra. The package targets GHC 9.12.2 and Cabal 3.8 or newer. It is pre-1.0, and its version follows the Rust workspace version.

## Installation

Build and stage `libpanproto_c` from the same checkout:

```sh
cd bindings/haskell
./bootstrap/dev-link.sh
cabal build
cabal test
```

To use a release archive, run `fetch-bindist.sh` without a version. It reads
the version declared by `panproto.cabal`, so the downloaded archive and the
Haskell package stay in lockstep. Pass a release tag only to test a different
published version deliberately.

```sh
cd bindings/haskell
./bootstrap/fetch-bindist.sh
cabal build
cabal test
```

For the Haskell-only subset:

```sh
cabal build -f-rust -fnative-only
```

## Quick start

Build a schema and round-trip it through the Rust backend:

```haskell
{-# LANGUAGE DuplicateRecordFields #-}
{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE TypeApplications #-}

import Data.Proxy (Proxy (..))
import Panproto.Class (Rust, SchemaBackend (..))
import Panproto.Rust ()
import Panproto.Schema (Schema)
import qualified Panproto.Schema as S

postSchema :: Schema
postSchema = S.buildSchema "example" $ do
    S.vertex S.Vertex {S.id = "post", S.kind = "record", S.nsid = Nothing}
    S.vertex S.Vertex {S.id = "text", S.kind = "string", S.nsid = Nothing}
    S.edge S.Edge
        { S.src = "post"
        , S.tgt = "text"
        , S.kind = "prop"
        , S.name = Just "text"
        }

roundTrip :: IO Schema
roundTrip = do
    rep <- fromSchema (Proxy @Rust) postSchema
    result <- toSchema rep
    releaseSchema rep
    pure result
```

`buildSchema` records a protocol name; it does not load that protocol's rules. For exception-safe code, use the bracket helpers such as `withRustSchema`.

## Backends and effects

Backend tags select the implementation. `ProtocolRep Rust`, `SchemaRep Rust`,
and the other Rust representations own opaque C ABI handles. Native protocol
and schema representations contain their canonical Haskell values.
`toCanonical()` and `fromCanonical()` move protocols between representations.
`toSchema()` and `fromSchema()` do the same for structured schemas.

Capability methods return `IO`. `Panproto.Effect` defines `MonadPanproto` and
instances for `IO`, `ReaderT`, strict and lazy `StateT`, and `ExceptT`. The
optional `effectful` flag adds an `effectful` carrier.

The Rust backend implements the capabilities below. The three final rows
require their matching Cabal flags.

| Capability | Module | Optional flag |
|---|---|---|
| `ProtocolBackend`, `SchemaBackend`, `SchemaValidate` | `Panproto.Class` | |
| `SchemaEngine` | `Panproto.Enriched` | |
| `InstanceBackend` | `Panproto.Instance` | |
| `IoBackend` | `Panproto.Io` | |
| `MigrationBackend` | `Panproto.Migration` | |
| `CheckBackend` | `Panproto.Check` | |
| `HomBackend` | `Panproto.Hom` | |
| `LensBackend` | `Panproto.Lens` | |
| `GatBackend` | `Panproto.Gat` | |
| `ExprBackend` | `Panproto.Expr` | |
| `VcsBackend` | `Panproto.Vcs` | |
| `DataBackend` | `Panproto.Data` | |
| `GraphBackend` | `Panproto.Graph` | |
| `ParseBackend` | `Panproto.Parse` | `parse` |
| `ProjectBackend` | `Panproto.Project` | `project` |
| `GitBackend` | `Panproto.Git` | `git` |

`Native` implements `ProtocolBackend` and `SchemaBackend`. It also provides
the structured values and their pure composition operations. Validation,
migration execution, lens execution, theory checking, I/O, and repository
operations require `Rust`.

## Migrations and lenses

`liftRecord` and `liftJson` move the mapped part of a source instance to the target schema. They are not the categorical `Delta` or `Sigma` transport. `lensGet` returns a view and a complement, and `lensPut` rebuilds a source from them. Use `checkGetPut`, `checkPutGet` or `checkLaws` to test the round-trip laws on an instance.

`Panproto.Lens.Optics` provides optics only for structural record fields. It does not present a complement-carrying lens as a van Laarhoven `Lens'`.

## FFI ownership and concurrency

Rust-backed representations contain `u32` handles into the C ABI's
process-global resource table. Handles may be used across operating-system
threads. Freeing a handle releases its slot, and a later allocation may reuse
the number.

The C ABI's last-error slot is also process-global and stores one envelope.
The Haskell wrapper drains it immediately after a failed call, but it does not
hold a process-wide lock across the call and drain. Concurrent calls that may
fail can overwrite one another's error details. Applications that need
reliable envelopes across multiple Haskell threads should serialize FFI calls
through an application lock.

Returned C buffers are copied into Haskell-managed `ByteString` values and
freed by bracketed helpers.

## Cabal flags

| Flag | Default | Effect |
|---|---:|---|
| `rust` | on | Builds the C ABI backend. |
| `native-only` | off | Excludes the C ABI backend even when `rust` is enabled. |
| `parse` | off | Adds the full tree-sitter parse surface. |
| `project` | off | Adds multi-file project assembly. |
| `git` | off | Adds the Git import and export surface. |
| `optics-adaptors` | off | Adds `optics-core` adaptors for structural values. |
| `lens-adaptors` | off | Adds `lens` adaptors for structural values. |
| `effectful` | off | Adds the `effectful` carrier. |

## API reference

| Module | Contents |
|---|---|
| `Panproto` | Top-level re-exports. |
| `Panproto.Schema`, `Panproto.Protocol` | Structured values and builder DSLs. |
| `Panproto.Migration`, `Panproto.Lens` | Migration specifications, compiled migrations, and complement-carrying lenses. |
| `Panproto.Instance`, `Panproto.Io` | Instances, complements, parse, and emit operations. |
| `Panproto.Check`, `Panproto.Hom` | Schema diff, compatibility classification, and morphism search. |
| `Panproto.Gat`, `Panproto.Expr`, `Panproto.Graph` | Theories, expressions, and graph operations. |
| `Panproto.Vcs`, `Panproto.Data` | Schema repositories and versioned data. |
| `Panproto.Canonical` | Protocol and schema CBOR exchange types. |
| `Panproto.Errors` | Status values, decoded error envelopes, and domain exceptions. |
| `Panproto.Rust` | Rust instances and bracket helpers. |
| `Panproto.Rust.FFI` | Raw foreign imports. Higher-level code should use the capability methods. |

## Documentation

- [The panproto book](https://panproto.dev/book/)
- [C ABI contract](../../crates/panproto-c/CONTRACT.md)

## License

[MIT](../../LICENSE)
