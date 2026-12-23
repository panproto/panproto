# panproto-grammars-jvm

The Rust extension module behind the [`panproto-grammars-jvm`](https://pypi.org/project/panproto-grammars-jvm/) Python package, which provides Java, Kotlin, Scala, Groovy and Clojure.

This crate is not published to crates.io (`publish = false`). It enables the `group-jvm` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-jvm`](../../bindings/python-grammars-jvm). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
