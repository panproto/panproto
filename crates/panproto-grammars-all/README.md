# panproto-grammars-all

The Rust extension module behind the [`panproto-grammars-all`](https://pypi.org/project/panproto-grammars-all/) Python package, which provides every language vendored by panproto.

This crate is not published to crates.io (`publish = false`). It enables the `group-all` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-all`](../../bindings/python-grammars-all). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
