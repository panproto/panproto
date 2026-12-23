# panproto-grammars-systems

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-systems)](https://pypi.org/project/panproto-grammars-systems/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-systems)](https://pypi.org/project/panproto-grammars-systems/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for C, C++, Rust, Go, Zig, D, Nim, Odin, V and Hare, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-systems
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("zig", b"const x = 1;", "main.zig")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
