# panproto-grammars-mobile

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-mobile)](https://pypi.org/project/panproto-grammars-mobile/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-mobile)](https://pypi.org/project/panproto-grammars-mobile/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for Swift, Kotlin, Dart, Java and Objective-C, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-mobile
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("swift", b"let x = 1", "main.swift")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
