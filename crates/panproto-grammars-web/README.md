# panproto-grammars-web

The Rust extension module behind the [`panproto-grammars-web`](https://pypi.org/project/panproto-grammars-web/) Python package, which provides HTML, CSS, JavaScript, TypeScript, TSX, JSON, Vue, Svelte, Astro and GraphQL.

This crate is not published to crates.io (`publish = false`). It enables the `group-web` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-web`](../../bindings/python-grammars-web). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
