# panproto-grammars-systems

The Rust extension module behind the [`panproto-grammars-systems`](https://pypi.org/project/panproto-grammars-systems/) Python package, which provides C, C++, Rust, Go, Zig, D, Nim, Odin, V and Hare.

This crate is not published to crates.io (`publish = false`). It enables the `group-systems` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-systems`](../../bindings/python-grammars-systems). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
