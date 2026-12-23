# panproto-py

[![PyPI](https://img.shields.io/pypi/v/panproto)](https://pypi.org/project/panproto/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The native extension module `panproto._native` of the [`panproto`](https://github.com/panproto/panproto/tree/main/bindings/python) Python package.

## Overview

The crate uses [PyO3](https://pyo3.rs/) and links the Rust crates directly. It is not published to crates.io; Python users install the package:

```sh
pip install panproto
```

The Python signatures are in [`_native.pyi`](../../bindings/python/src/panproto/_native.pyi).

## Development

Python 3.13 or newer and [maturin](https://www.maturin.rs/) are required. From `bindings/python`:

```sh
maturin develop
python -m pytest
```

To check that the Rust code compiles, run `cargo check -p panproto-py` from the workspace root.

## Feature flags

The default is `group-core`. The `group-*` and `lang-*` features select grammars, as in [`panproto-grammars`](https://docs.rs/panproto-grammars).

## Related crates

- [`panproto-core`](https://docs.rs/panproto-core): the library
- [`panproto-parse`](https://docs.rs/panproto-parse): source parsing
- [`panproto-git`](https://docs.rs/panproto-git): the Git bridge

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
