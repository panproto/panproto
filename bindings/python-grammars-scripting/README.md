# panproto-grammars-scripting

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-scripting)](https://pypi.org/project/panproto-grammars-scripting/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-scripting)](https://pypi.org/project/panproto-grammars-scripting/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for Python, Ruby, Lua, Bash, Perl, R, Julia, Nushell and Fish, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-scripting
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("ruby", b"x = 1", "main.rb")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
