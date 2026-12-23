# TypeScript SDK

This page lists the main exports of [`@panproto/core`](https://www.npmjs.com/package/@panproto/core) 0.79, for Node.js 20 or later and for browsers. [Install panproto](../how-to/install/index.md#typescript) covers setup, and [Language bindings](./bindings.md) covers what all libraries share. The package's type declarations give every signature.

## Initialization

```ts
static init(input?: string | URL | WasmGlueModule): Promise<Panproto>
```

With no argument, `Panproto.init()` loads the bundled WebAssembly. A URL points to the wasm-bindgen JavaScript glue module, not to the `.wasm` file. A bundler can pass an imported glue module.

## Exports

| Export | Purpose |
|---|---|
| `Panproto` | Protocols, schema parsing, diffs, migrations, lenses, I/O, version control |
| `Protocol`, `SchemaBuilder`, `BuiltSchema` | Schema construction and validation |
| `MigrationBuilder`, `CompiledMigration` | `lift`, `get`, `put` |
| `ProtolensChainHandle`, `LensHandle`, `SymmetricLensHandle` | Lenses and law checks |
| `Instance`, `IoRegistry` | Data parsing and emission |
| `TheoryHandle`, `TheoryBuilder` | Theories |
| `Repository`, `DataSetHandle` | In-memory version control and data sets |
| `parseExpr`, `evalExpr`, `formatExpr`, `ExprBuilder` | Expressions |
| `executeQuery`, `fiberAt`, `fiberDecomposition`, `polyHom` | Queries and graph operations |

Import from `@panproto/core`; the source files are not separate entry points.

## Signatures

```text
class SchemaBuilder {
  vertex(id: string, kind: string, options?: VertexOptions): SchemaBuilder;
  edge(src: string, tgt: string, kind: string, options?: EdgeOptions): SchemaBuilder;
  constraint(vertexId: string, sort: string, value: string): SchemaBuilder;
  build(): BuiltSchema;
}

class MigrationBuilder {
  map(srcVertex: string, tgtVertex: string): MigrationBuilder;
  mapEdge(srcEdge: Edge, tgtEdge: Edge): MigrationBuilder;
  resolve(srcKind: string, tgtKind: string, resolvedEdge: Edge): MigrationBuilder;
  compile(): CompiledMigration;
}

class CompiledMigration {
  lift(record: unknown): LiftResult;
  get(record: unknown): GetResult;
  put(view: unknown, complement: Uint8Array): LiftResult;
}

Panproto.span(from: BuiltSchema, to: BuiltSchema,
              hints?: Readonly<Record<string, string>>): SpanResponse
```

`map` does not map edges, and a field whose edge is unmapped is dropped, so call `mapEdge` for every field you keep. `LiftResult` has `data`; `GetResult` has `view` and `complement`. `hints` fixes source-to-target vertex pairs. `SpanResponse` has `apex_vertices`, `apex_edges`, `vertex_map`, `quality`, `quality_bounds`, `apex_coverage`, `proven_optimal`, `is_total`, and `apex_digest`.

## Queries

```text
executeQuery(query: InstanceQuery, instance: Instance, wasm: WasmModule): QueryMatch[]
```

`InstanceQuery` has `anchor`, `predicate`, `groupBy`, `projection`, `limit`, and `path`. The `wasm` argument is available only as `panproto._wasm`, and `checkLaws` on a lens takes `instance._bytes`. The underscore marks both as outside the stable API.

## Disposal

`Protocol`, `BuiltSchema`, `CompiledMigration`, the lens handles, `IoRegistry`, `TheoryHandle`, `Repository`, and `DataSetHandle` hold engine resources and implement `Disposable`:

```ts
using schema = protocol.schema().vertex('root', 'object').build();
```

Disposal is idempotent, and using a disposed object throws `WasmError`. Disposing `Panproto` releases its cached protocols but none of the other objects. `Instance` and result objects are plain data.

The package has no source-code parser, project builder, or git bridge.
