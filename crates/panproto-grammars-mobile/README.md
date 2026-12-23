# panproto-grammars-mobile

The Rust extension module behind the [`panproto-grammars-mobile`](https://pypi.org/project/panproto-grammars-mobile/) Python package, which provides Swift, Kotlin, Dart, Java and Objective-C.

This crate is not published to crates.io (`publish = false`). It enables the `group-mobile` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-mobile`](../../bindings/python-grammars-mobile). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
