# Roadmap

This file lists the themes of the next planned panproto releases. Each release has a GitHub milestone with its
issues; the milestone is the authoritative list. Work not listed here has no release commitment.

## 0.79.0: Composable Migrations

[Milestone](https://github.com/panproto/panproto/milestone/6)

- A migration can sever an edge, so that what is below it is dropped instead of reattached, and removing a field
  severs the edges into it.
- Composing two migrations agrees with running them in sequence, or is refused when no single migration does.

## 0.80.0: Semantic Formats

[Milestone](https://github.com/panproto/panproto/milestone/1)

- Every advertised format reads into a documented tree, table, or graph instance and writes back out, with exact
  values, resolved references, validation, and canonical output.
- Format families: text (YAML, TOML, CSV, TSV, node-link JSON), SQL schemas and data, other databases, RDF, XML
  and other annotation formats, source code, API descriptions, configuration, data schemas, data-science formats,
  domain standards, serialization formats, and document packages.
- Grouped case analysis in lens documents.
- Stated and checked laws for the lens and theory DSLs, migration search, parsing and emission, and the existing
  version-control merge.
- A published table of supported formats and their limits, and a table of unsupported formats with reasons.

## 0.81.0: Operational Graph Parity

[Milestone](https://github.com/panproto/panproto/milestone/2)

- Edit lenses for graphs and tables.
- Schema version control for tree, table, and graph data.
- Git's full revision syntax, extended to schemas, protocols, and data.
- Segmented execution and segmented edits for instances too large to process whole.
- The full feature set in C, Swift, Haskell, WASM and TypeScript, Python, and the CLI, checked by one shared
  conformance corpus.
- Final documentation, fuzzing, and published benchmarks.

## 0.82.0: Git and AT Protocol Interoperability

[Milestone](https://github.com/panproto/panproto/milestone/7)

- Git history survives import, export, and remote round trips exactly, and the CLI persists imports and exports
  complete mapped history.
- Lexicon Space declarations and Space-aware references, gated by the version of the proposal they follow.

## 0.83.0: Module Boundaries

[Milestone](https://github.com/panproto/panproto/milestone/8)

- The largest modules are split along their invariants, with behavior, public interfaces, and serialized forms
  unchanged.
