# Install the Haskell SDK

Use this page to build the `panproto` Haskell package from [`bindings/haskell/`](https://github.com/panproto/panproto/tree/main/bindings/haskell). You need [GHC](https://www.haskell.org/ghc/) 9.12.2 and [Cabal](https://www.haskell.org/cabal/).

The default `rust` flag links the package against `libpanproto_c`, the C library of the panproto engine. Stage that library in one of two ways before you build.

## Download a prebuilt library

```sh
git clone https://github.com/panproto/panproto.git
cd panproto/bindings/haskell
./bootstrap/fetch-bindist.sh
cabal build
cabal test
```

The script downloads the library for your platform (macOS or Linux, ARM64 or x86-64) from the GitHub release matching the version in `panproto.cabal`. It builds the C glue layer and writes `cabal.project.local` with the absolute library and include paths. To use a different release, pass its tag as the only argument. You do not need a Rust toolchain.

## Build the library from source

With a [Rust](https://www.rust-lang.org/) toolchain installed, run `./bootstrap/dev-link.sh` in place of the fetch script. It builds `panproto-c` from your checkout and writes the same `cabal.project.local`. Run it again after any change to `panproto-c`, the C glue, or the workspace `Cargo.toml`.

## Build without the engine

The pure Haskell values need no C library:

```sh
cabal build -f-rust
```

## Check the installation

Load this program in `cabal repl` or add it to an executable component. It works with or without the engine, and prints `1`.

```haskell
{-# LANGUAGE DuplicateRecordFields #-}
{-# LANGUAGE OverloadedStrings #-}

import qualified Panproto.Schema as S

main :: IO ()
main = do
    let s = S.buildSchema "atproto" $
                S.vertex S.Vertex {S.id = "post", S.kind = "record", S.nsid = Nothing}
    print (S.vertexCount s)
```

## Fix link errors

If the link fails because `libpanproto_c` is missing, neither script has been run. On macOS ARM64, an old `ld` on `PATH` (Anaconda ships one) fails with `ld: file not found: @<tmp>/ghc_tmp_*.rsp`. Put `/usr/bin` first on `PATH` and build again.

The [Haskell SDK reference](../../reference/sdk-haskell.md) lists the other Cabal flags.
