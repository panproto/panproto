# panproto-grammars-scripting

The Rust extension module behind the [`panproto-grammars-scripting`](https://pypi.org/project/panproto-grammars-scripting/) Python package, which provides Python, Ruby, Lua, Bash, Perl, R, Julia, Nushell and Fish.

This crate is not published to crates.io (`publish = false`). It enables the `group-scripting` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-scripting`](../../bindings/python-grammars-scripting). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
