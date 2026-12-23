# panproto-grammars-devops

[![PyPI](https://img.shields.io/pypi/v/panproto-grammars-devops)](https://pypi.org/project/panproto-grammars-devops/)
[![Python](https://img.shields.io/pypi/pyversions/panproto-grammars-devops)](https://pypi.org/project/panproto-grammars-devops/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

[Tree-sitter](https://tree-sitter.github.io/) grammars for Dockerfile, Terraform, HCL, Nix, Bash, YAML, TOML, Make and CMake, packaged for the [`panproto`](https://pypi.org/project/panproto/) Python package.

## Installation

```sh
pip install panproto-grammars-devops
```

## Usage

```python
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_with_protocol("hcl", b"x = 1", "main.hcl")
```

You do not import this package. `panproto.AstParserRegistry()` discovers installed grammar packs through the `panproto.grammars` entry-point group. A pack that cannot be loaded produces a `RuntimeWarning`.

## Requirements

Python 3.13 or newer, and the same minor release of `panproto` as this package.

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
