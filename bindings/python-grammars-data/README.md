# panproto-grammars-data

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-data)](https://pypi.org/project/panproto-grammars-data/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-data)](https://pypi.org/project/panproto-grammars-data/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for JSON, TOML, XML, YAML, SQL, CSV, GraphQL and Protobuf, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-data
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("json", b'{"x": 1}', "data.json")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
