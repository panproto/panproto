# Python SDK

This page lists the main names of the [`panproto`](https://pypi.org/project/panproto/) package 0.79, for Python 3.13 or later. [Install panproto](../how-to/install/index.md#python) covers setup, and [Language bindings](./bindings.md) covers what all libraries share. Names are imported from `panproto`, and the shipped [`_native.pyi`](https://github.com/panproto/panproto/blob/main/bindings/python/src/panproto/_native.pyi) gives every signature.

## Names

| Area | Names |
|---|---|
| Protocols and schemas | `get_builtin_protocol`, `list_builtin_protocols`, `define_protocol`, `Protocol`, `SchemaBuilder`, `Schema` |
| Schema parsing | `parse_atproto_lexicon`, `parse_schema_document`, `parse_schema_bundle`, `parse_schema_bundle_project`, `parse_schema_source` |
| Migrations | `MigrationBuilder`, `compile_migration`, `compose_migrations`, `invert_migration`, `CompiledMigration` |
| Search | `find_span`, `find_morphisms`, `find_best_morphism`, `SchemaSpan`, `FoundMorphism` |
| Checking | `diff_schemas`, `diff_and_classify`, `check_existence`, `check_coverage` |
| Lenses | `Lens`, `ProtolensChain`, `auto_generate_lens`, `auto_generate_lens_candidates` |
| Data | `Instance`, `ValidationReport`, `IoRegistry` |
| Theories | `Theory`, `TheoryBuilder`, `TheoryMorphism`, `Model`, `colimit_theories`, `compose` |
| Expressions | `Expr`, `parse_expr`, `pretty_print_expr` |
| Version control | `Repository`, `VcsRepository`, `BisectState` |
| Source parsing | `AstParserRegistry`, `ParseEmitLens`, `parse_source_file`, `available_grammars` |
| Projects and git | `ProjectBuilder`, `ProjectSchema`, `parse_project`, `build_project`, `git_import` |

## Builders

`SchemaBuilder` changes in place, and `vertex`, `edge`, and `constraint` return `None`:

```text
vertex(id: str, kind: str, nsid: str | None = ..., /) -> None
edge(src: str, tgt: str, kind: str, name: str | None = ...) -> None
constraint(vertex_id: str, sort: str, value: str) -> None
build() -> Schema
```

`TheoryBuilder.sort`, `op`, and `eq` return the builder and can be chained.

## Migrations

```text
CompiledMigration.lift(instance, src_protocol, tgt_protocol=None) -> Instance
CompiledMigration.get(instance) -> tuple[Instance, Complement]
CompiledMigration.put(view, complement) -> Instance
CompiledMigration.put_json(view_json, complement) -> str
```

`lift` validates its input under `src_protocol` and its output under `tgt_protocol`, which defaults to `src_protocol`. A failure raises `MigrationError` with `side` set to `"input"` or `"output"` and `report` set to the `ValidationReport`. `check_laws`, `check_get_put`, and `check_put_get` test the lens on an instance you supply.

## Search

```text
find_span(src, tgt, protocol, anchors=None, monic=False, epic=False, iso=False)
find_morphisms(src, tgt, anchors=None, monic=False, epic=False, iso=False, max_results=0)
find_best_morphism(src, tgt, anchors=None, monic=False, epic=False, iso=False)
```

`anchors` fixes source-to-target vertex pairs. `find_span` raises `MigrationError` if `epic` is true.

## Grammar packs

`AstParserRegistry()` also loads any installed grammar pack, found through its `panproto.grammars` entry point, so you do not import packs yourself. The packs are `panproto-grammars-` followed by `functional`, `web`, `systems`, `jvm`, `scripting`, `data`, `devops`, `mobile`, `music`, or `all`.

## Errors and typing

`PanprotoError` is the base of `SchemaValidationError`, `MigrationError`, `LensError`, `CheckError`, `ExistenceCheckError`, `ExprError`, `GatError`, `IoError`, `VcsError`, `ParseError`, `ProjectError`, and `GitBridgeError`. The wheel includes `py.typed`, so type checkers read the stubs.
