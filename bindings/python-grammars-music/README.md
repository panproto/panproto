# panproto-grammars-music

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-music)](https://pypi.org/project/panproto-grammars-music/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-music)](https://pypi.org/project/panproto-grammars-music/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for SuperCollider, LilyPond, ABC, Csound, ChucK, Glicol, Tidal mini-notation and Strudel mini-notation, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-music
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("tidal_mini", b"bd sd", "pattern.tidal")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
