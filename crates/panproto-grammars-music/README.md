# panproto-grammars-music

The Rust extension module behind the [`panproto-grammars-music`](https://pypi.org/project/panproto-grammars-music/) Python package, which provides SuperCollider, LilyPond, ABC, Csound, ChucK, Glicol, Tidal mini-notation and Strudel mini-notation.

This crate is not published to crates.io (`publish = false`). It enables the `group-music` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-music`](../../bindings/python-grammars-music). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
