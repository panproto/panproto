# Swift SDK

This page lists the products, types, and signatures of the [Swift package](https://github.com/panproto/panproto/tree/main/bindings/swift), which uses Swift 6 language mode and supports macOS 14 and iOS 17. [Install the Swift SDK](../how-to/install/swift.md) covers setup, and [Language bindings](./bindings.md) covers what all libraries share.

## Products

| Product | Contents | Package trait | Library feature |
|---|---|---|---|
| `PanprotoStructural` | Codable values and the CBOR codec; no engine | | |
| `Panproto` | Protocols, schemas, instances, migrations, lenses, checks, theories, expressions, graphs, I/O, data sets | | |
| `PanprotoVcs` | In-memory version control | | |
| `PanprotoParse` | Source-code parsing | `PANPROTO_PARSE` | `full-parse` |
| `PanprotoProject` | Multi-file projects | `PANPROTO_PROJECT` | `project` |
| `PanprotoGit` | Git import | `PANPROTO_GIT` | `git` |

A trait and the linked library must agree, or the build fails at link time.

## Values and handles

`Schema`, `Instance`, `Migration`, `Complement`, `SchemaSpan`, and `FoundMorphism` are Swift values. Engine resources are subclasses of `PanprotoHandle`:

| Handle | Resource |
|---|---|
| `ProtocolHandle`, `SchemaHandle` | A protocol; a schema |
| `MigrationHandle` | A compiled migration without its schema handles |
| `CompiledMigrationHandle` | A migration compiled against two schemas |
| `ProtolensChainHandle`, `SymmetricLensHandle` | Lenses |
| `IoRegistryHandle` | Data parsers and emitters |
| `TheoryHandle`, `ModelHandle` | Theories and models |
| `DataSetHandle`, `RepositoryHandle` | Versioned data; a repository |
| `AstRegistryHandle` | A source parser registry |
| `ProjectBuilderHandle`, `ProjectSchemaHandle` | Project assembly |

`SchemaBuilder` and `MigrationBuilder` are structs with mutating methods.

## The engine actor

Every operation on a handle is isolated to the `PanprotoEngine` global actor, so callers outside it use `await`. The actor runs on one thread, which keeps each call together with the reading of the engine's single error slot.

```swift
let atproto = try await ProtocolHandle.builtin("atproto")
let schema = try await SchemaHandle.parseAtprotoLexicon(lexicon)
```

To group several calls in one actor hop, use `PanprotoEngine.run`:

```swift
let messages = try await PanprotoEngine.run {
    try schema.violations(against: atproto)
}
```

Cancelling a task does not interrupt a call already running.

## Migrations and lenses

`CompiledMigrationHandle` has:

```text
func lift(_ record: Instance) throws(PanprotoError) -> Instance
func get(_ record: Instance) throws(PanprotoError) -> LensProjection
func put(view: Instance, complement: Complement) throws(PanprotoError) -> Instance
func checkLaws(_ instance: Instance) throws(PanprotoError) -> LawCheckResult
```

`LensProjection` carries the view and complement. `checkLaws` tests the round-trip laws at the instance you supply and returns a result instead of throwing when a law fails.

## Search

`SchemaHandle` has:

```text
func findMorphisms(to target: SchemaHandle,
                   options: MorphismSearchOptions = .init()) throws(PanprotoError) -> [FoundMorphism]
func findBestMorphism(to target: SchemaHandle,
                      options: MorphismSearchOptions = .init()) throws(PanprotoError) -> FoundMorphism?
func findSpan(to target: SchemaHandle, in protocolHandle: ProtocolHandle,
              options: MorphismSearchOptions = .init(),
              constraints: MorphismDomainConstraints = .init()) throws(PanprotoError) -> SchemaSpan
```

`SchemaSpan.overlap()` returns the matched pairs for use in a pushout.

## Ownership and errors

A handle is released when it is deinitialized; `release()` does it early and is idempotent. Do not use a handle after releasing it, because the engine may have reused its slot. Operations throw `PanprotoError`, whose cases name the area (`parse`, `migration`, `lens`, `schemaValidation`, `check`, `existenceCheck`, `expr`, `gat`, `io`, `vcs`, `gitBridge`, `project`) and carry the status, operation name, and any error details.

Only operations that `panproto-c` exports are available from Swift.
