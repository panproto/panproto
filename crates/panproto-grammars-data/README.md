# panproto-grammars-data

The Rust extension module behind the [`panproto-grammars-data`](https://pypi.org/project/panproto-grammars-data/) Python package, which provides JSON, TOML, XML, YAML, SQL, CSV, GraphQL and Protobuf.

This crate is not published to crates.io (`publish = false`). It enables the `group-data` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-data`](../../bindings/python-grammars-data). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
