# Protocol catalog

This page lists the protocols built into `panproto-protocols` and the source-code grammars in `panproto-grammars`. A [protocol](../glossary.md#protocol) defines a schema language: its schema and instance theories, which are generalized algebraic theories (GATs) [@cartmell1986generalised], and its structural rules.

## Protocols

There are 57 protocols. The table gives their canonical names. Underscore spellings such as `json_schema` are accepted too.

| Category module | Protocol names |
|---|---|
| `annotation` | `amr`, `bead`, `brat`, `concrete`, `conllu`, `decomp`, `elan`, `folia`, `fovea`, `iso-space`, `laf-graf`, `naf`, `nif`, `paula`, `tei`, `timeml`, `ucca`, `uima`, `web-annotation` |
| `api` | `asyncapi`, `graphql`, `jsonapi`, `openapi`, `raml` |
| `config` | `ansible`, `cloudformation`, `k8s-crd` |
| `data_schema` | `bson`, `cddl`, `json-schema` |
| `data_science` | `arrow`, `dataframe`, `parquet` |
| `database` | `cassandra`, `dynamodb`, `mongodb`, `neo4j`, `redis`, `sql` |
| `domain` | `edi-x12`, `fhir`, `geojson`, `rss-atom`, `swift-mt`, `vcard-ical` |
| `serialization` | `asn1`, `avro`, `bond`, `flatbuffers`, `msgpack-schema`, `protobuf` |
| `text` | `csv`, `toml`, `yaml` |
| `web_document` | `atproto`, `docx`, `odf` |

Of these, 54 read schema documents. `csv`, `toml`, and `yaml` carry data without a schema language of their own, so you build their schemas in code; their data codecs need the `tree-sitter` feature of `panproto-io`. The `raw_file` module, used for unrecognized files in a project, is not listed by the parser functions.

## Parsers

| Function | Input | Protocols |
|---|---|---|
| [`parse_schema_document`](https://docs.rs/panproto-protocols/latest/panproto_protocols/fn.parse_schema_document.html) | A JSON value | 43 |
| [`parse_schema_source`](https://docs.rs/panproto-protocols/latest/panproto_protocols/fn.parse_schema_source.html) | Source text (IDL, DDL, or annotations) | 11 |
| `parse_schema_bundle` | A set of JSON documents with references between them | `atproto`, `openapi`, `json-schema`, `avro` |
| `parse_schema_bundle_project` | Paths and JSON documents, keeping one schema per file | `atproto` |

`document_parser_protocols`, `source_parser_protocols`, `bundle_parser_protocols`, and `bundle_project_protocols` return these sets. All lookups go through one [registry](https://github.com/panproto/panproto/blob/main/crates/panproto-protocols/src/registry.rs), which the CLI and the C and WebAssembly interfaces also use.

## Theory registration

Each protocol module has `protocol()` and `register_theories()`. Most registrars build their theories with shared helpers, which panic if a pushout fails or the rewrite rules fail the confluence or termination check, since that is a defect in the built-in definition. The ATProto registrar instead returns `ProtocolError::TheoryRegistration` and leaves the registry unchanged. [What panproto verifies](../explanation/what-is-verified.md) says which checks run on your own schemas.

## Source-code grammars

`panproto-grammars` provides 261 tree-sitter grammars, one `lang-*` feature each. The default feature, `group-core`, selects a subset, and `group-all` selects every one. A selected grammar is registered in [`ParserRegistry`](https://docs.rs/panproto-parse/latest/panproto_parse/registry/struct.ParserRegistry.html).

[`emit_verification_status`](https://docs.rs/panproto-parse/latest/panproto_parse/registry/struct.ParserRegistry.html#method.emit_verification_status) reports how well emission for a parser is tested:

| Status | Meaning |
|---|---|
| `Verified` | One of 255 names: 248 grammars pass the check over their vendored test corpus, and seven are covered by dedicated tests |
| `Generic` | Registered, with the generic emitter, and outside that set |
| `Unsupported` | No parser is registered under the name |

The seven with dedicated tests are `bugs`, `jags`, `javascript`, `julia`, `python`, `scheme`, and `stan`. The six grammars outside the verified set are `comment`, `less`, `move`, `test`, `todotxt`, and `wolfram`. A `Verified` status reports test coverage and is not a proof for all inputs.

## Adding a protocol to this repository

[Add a protocol](../how-to/build-protocol.md) shows how to define one for your own use. To make it built in:

1. Add a module with `protocol()` and `register_theories()` to a category in `panproto-protocols`, as in [`domain/geojson.rs`](https://github.com/panproto/panproto/blob/main/crates/panproto-protocols/src/domain/geojson.rs).
2. Add a `ProtocolDescriptor` to `registry.rs` with its name, aliases, parser, constructor, registration function, and bundle support.

Without the descriptor, lookups by name will not find the protocol.
