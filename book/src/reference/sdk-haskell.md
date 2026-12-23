# Haskell SDK

This page lists the modules, classes, and flags of the [`panproto` package](https://github.com/panproto/panproto/tree/main/bindings/haskell) 0.79, tested with GHC 9.12.2. [Install the Haskell SDK](../how-to/install/haskell.md) covers setup, and [Language bindings](./bindings.md) covers what all libraries share.

`import Panproto` brings in the value modules, the capability classes, and the effect adapter.

## Backends

Operations are class methods over representation types such as `SchemaRep back` and `LensRep back`, where `back` is `Rust` or `Native`.

| Backend | Instances | Representation |
|---|---|---|
| `Rust` | All capabilities, including parse, project, and git when enabled | Handles into `libpanproto_c` |
| `Native` | `ProtocolBackend` and `SchemaBackend` only | Pure Haskell values |

Values such as `Schema`, `Migration`, `Theory`, and `Instance` are ordinary Haskell data in either case. `Instance` mirrors the tree-shaped instance of the C interface, not the three-variant Rust `Instance`.

## Modules

| Module | Contents |
|---|---|
| `Panproto.Class` | `ProtocolBackend`, `SchemaBackend`, `SchemaValidate`, `Rust`, `Native` |
| `Panproto.Schema` | Schema values and `SchemaBuilderM` |
| `Panproto.Instance` | Instances, complements, `InstanceBackend` |
| `Panproto.Migration` | `MigrationBuilderM`, `MigrationBackend` |
| `Panproto.Lens` | Protolens values, `LensBackend` |
| `Panproto.Hom` | Search options and results, `HomBackend` |
| `Panproto.Gat`, `Panproto.Expr` | Theories and expressions |
| `Panproto.Check`, `Panproto.Io` | Diffs, validation, parsing, emission |
| `Panproto.Vcs`, `Panproto.Data`, `Panproto.Graph` | Repositories, data sets, graphs |
| `Panproto.Effect` | `MonadPanproto` and the `effectful` adapter |

## Signatures

```text
liftRecord :: CompiledRep back -> InstanceRep back -> IO (InstanceRep back)

findMorphisms      :: SchemaRep back -> SchemaRep back -> SearchOptions -> IO [FoundMorphism]
findBestMorphism   :: SchemaRep back -> SchemaRep back -> SearchOptions -> IO (Maybe FoundMorphism)
findSpan           :: SchemaRep back -> SchemaRep back -> ProtocolRep back
                   -> SearchOptions -> DomainConstraints -> IO FoundSpan
```

`defaultFindOpts` has `monic`, `epic`, and `iso` false, `maxResults` 0, and no pins. `defaultDomainConstraints` restricts nothing.

## Handles

Release a handle once, with its `release*` method (`releaseProtocol`, `releaseSchema`, `releaseLens`, `releaseRepo`, and so on) or with a bracket helper such as `withRustSchema`, `withCompiled`, `withRustTheory`, `withRepo`, or `withDataSet`. The engine reuses freed slots, so releasing a stale handle a second time can free an unrelated resource. Release methods for pure values, and for the Rust `InstanceRep`, do nothing.

## Errors

Failures are `IO` exceptions under `SomePanprotoError`: `PanprotoError`, `MigrationError`, `LensError`, `SchemaValidationError`, `CheckError`, `ExistenceCheckError`, `ExprError`, `GatError`, `IoError`, `VcsError`, `ParseError`, `ProjectError`, and `GitBridgeError`.

## Cabal flags

| Flag | Default | Effect |
|---|---|---|
| `rust` | on | Build the engine backend and link `libpanproto_c` |
| `native-only` | off | Leave out the engine backend even if `rust` is on |
| `parse` | off | `Panproto.Parse`; needs a library with `full-parse` |
| `project` | off | `Panproto.Project`; needs a library with `project` |
| `git` | off | `Panproto.Git`; needs a library with `git` |
| `optics-adaptors` | off | `optics-core` adapters |
| `lens-adaptors` | off | `lens` adapters, when `optics-adaptors` is off |
| `effectful` | off | The `Panproto` effect and `runPanproto` |
