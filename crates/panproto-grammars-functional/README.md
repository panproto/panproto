# panproto-grammars-functional

The Rust extension module behind the [`panproto-grammars-functional`](https://pypi.org/project/panproto-grammars-functional/) Python package, which provides Haskell, OCaml, Elm, Gleam, Erlang, Elixir, PureScript, F#, Clojure, Scheme and Racket.

This crate is not published to crates.io (`publish = false`). It enables the `group-functional` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-functional`](../../bindings/python-grammars-functional). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
