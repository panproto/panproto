# panproto-grammars-web

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-web)](https://pypi.org/project/panproto-grammars-web/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-web)](https://pypi.org/project/panproto-grammars-web/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for HTML, CSS, JavaScript, TypeScript, TSX, JSON, Vue, Svelte, Astro and GraphQL, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-web
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("html", b"<p>x</p>", "index.html")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
