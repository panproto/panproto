# panproto-grammars-devops

The Rust extension module behind the [`panproto-grammars-devops`](https://pypi.org/project/panproto-grammars-devops/) Python package, which provides Dockerfile, Terraform, HCL, Nix, Bash, YAML, TOML, Make and CMake.

This crate is not published to crates.io (`publish = false`). It enables the `group-devops` feature of [`panproto-grammars`](https://docs.rs/panproto-grammars) and is built with [maturin](https://www.maturin.rs/) from [`bindings/python-grammars-devops`](../../bindings/python-grammars-devops). Rust applications should depend on `panproto-grammars` directly.

## License

[MIT](../../LICENSE)
