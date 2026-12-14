# panproto-grammars-data

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Python companion extension for the `group-data` grammars: JSON, TOML, XML, YAML, SQL, PostgreSQL, CSV, GraphQL, Protobuf, and CDDL.

## Installation

Python users should install the matching companion package:

```sh
pip install panproto-grammars-data
```

This Rust crate is an internal extension target and is not published separately.

## How it works

This crate is an unpublished pyo3 cdylib. Its dependency on `panproto-grammars` disables default features and enables only `group-data`. The build includes only enabled grammars whose vendored sources are present and compile successfully.

The Python module is named `panproto_grammars_data._impl`. It exports `grammars_metadata()`, which returns the grammar name, extensions, tree-sitter language pointer, `node-types.json`, and optional tags-query and `grammar.json` data for each compiled grammar.

The wheel metadata is in `bindings/python-grammars-data/pyproject.toml`. It registers the module under the `panproto.grammars` entry-point group. `panproto.AstParserRegistry()` loads that entry point when it constructs a registry. Duplicate names already supplied by the core wheel or another pack are ignored.

Rust applications should depend on `panproto-grammars` with the required feature flags. This crate has `publish = false` and exists only to build the Python wheel.

## License

[MIT](../../LICENSE)
