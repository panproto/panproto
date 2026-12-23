# panproto

[![PyPI](https://img.shields.io/pypi/v/panproto)](https://pypi.org/project/panproto/)
[![Python](https://img.shields.io/pypi/pyversions/panproto)](https://pypi.org/project/panproto/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/panproto/panproto/blob/main/LICENSE)

Python bindings for [panproto](https://github.com/panproto/panproto), a schematic version control system.

## Overview

The package parses and compares schemas, compiles migrations, generates lenses, parses source code and manages schema repositories. It links the Rust libraries through [PyO3](https://pyo3.rs/).

## Installation

```sh
pip install panproto
```

Wheels are built for Linux (x86-64, AArch64), macOS (Apple Silicon, x86-64) and Windows (x86-64). A source build needs Rust and [maturin](https://www.maturin.rs/).

## Quick start

```python
import panproto

atproto = panproto.get_builtin_protocol("atproto")


def post_schema(field: str) -> panproto.Schema:
    builder = atproto.schema()
    builder.vertex("post", "record", "app.bsky.feed.post")
    builder.vertex("post:body", "object")
    builder.vertex(f"post:body.{field}", "string")
    builder.edge("post", "post:body", "record-schema")
    builder.edge("post:body", f"post:body.{field}", "prop", field)
    return builder.build()


old_schema = post_schema("text")
new_schema = post_schema("content")

report = panproto.diff_and_classify(old_schema, new_schema, atproto)
print(report.classification)
print(report.report_text())

lens, quality, proposals = panproto.auto_generate_lens(old_schema, new_schema, atproto)
source = panproto.Instance.from_json(old_schema, "post:body", '{"text": "hello"}')
view, complement = lens.get(source)
restored = lens.put(view, complement)
assert restored.to_dict() == source.to_dict()

builder = panproto.MigrationBuilder()
builder.map_vertex("post", "post")
builder.map_vertex("post:body", "post:body")
migration = builder.build()
compiled = panproto.compile_migration(migration, old_schema, new_schema)
print(compiled)
```

`CompatReport.classification` is `"fully-compatible"`, `"backward-compatible"` or `"breaking"`.

## Migrations and lenses

`CompiledMigration.lift(instance, src_protocol, tgt_protocol=None)` moves the mapped part of an instance from the source schema to the target schema and validates both. It is not the categorical `Delta` or `Sigma` transport. `get()` on a migration or a lens returns a view and a complement, and `put()` rebuilds a source instance from the two.

`find_best_morphism()` returns `None` when no total schema morphism exists. `find_span()` always returns a `SchemaSpan`, with an empty apex when the schemas share nothing.

The `ProtolensChain.from_dsl_*()` constructors keep the order of structural and value-level stages. In the JSON form, `stages` records that order; `steps` and `field_transforms` are summaries.

## Grammar packages

The package includes the Python, JavaScript, TypeScript, Java, C#, C++, PHP, Bash, C, Go and Rust grammars. Companion packages such as `panproto-grammars-functional` add more, and `panproto-grammars-all` adds all of them:

```sh
pip install panproto-grammars-all
```

`panproto.AstParserRegistry()` loads installed companions. `panproto._native.AstParserRegistry()` does not.

## Repositories

`Repository` is a filesystem-backed `.panproto` repository. `VcsRepository` is a separate in-memory type with only `add()` and `list_refs()`. Reads accept full commit IDs, `HEAD`, branches, tags and unique ID prefixes of at least four hexadecimal characters.

`Repository.add_data(path, key=None, *, schema_id=None, skip_verify=False)` validates against the staged schema, or against HEAD when none is staged. `schema_id` binds the data set to one stored schema. A data set keeps the protocol it was validated under, and branches that define a protocol name differently do not merge.

## Resource ownership

PyO3 classes own Rust values directly. Several classes share immutable schemas
through Rust reference counting, and Python releases those values when their
wrappers are collected. There is no numeric handle API and no manual free
function.

## Compatibility

The package requires Python 3.13 or newer and shares its version number with the Rust workspace. It is pre-1.0, so a minor release may change the API.

## Development

From `bindings/python` in the repository:

```sh
maturin develop
python -m pytest
```

## Documentation

- [Type stubs](https://github.com/panproto/panproto/blob/main/bindings/python/src/panproto/_native.pyi), the full signatures
- [The panproto book](https://panproto.dev/book/)

## License

[MIT](https://github.com/panproto/panproto/blob/main/LICENSE)
