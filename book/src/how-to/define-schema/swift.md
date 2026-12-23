# Define a schema from Swift

Use this page to build a schema as a Swift value, validate it, or parse one from a Lexicon. You need the [Swift package](../install/swift.md).

## Build the value

`Schema` in `PanprotoStructural` is a plain value, and building one does not start the engine.

```swift
import PanprotoStructural

var post = Schema(protocol: "atproto")
post.addVertex(Vertex(id: "post", kind: "record"))
post.addVertex(Vertex(id: "post:body", kind: "object"))
post.addVertex(Vertex(id: "post:body.text", kind: "string"))
post.addEdge(Edge(src: "post", tgt: "post:body", kind: "record-schema"))
post.addEdge(Edge(src: "post:body", tgt: "post:body.text", kind: "prop", name: "text"))
post.addConstraint(Constraint(sort: "maxLength", value: "300"), to: "post:body.text")
post.addEntry("post")
```

A `Vertex` has an `id`, a `kind` that the protocol recognizes, and an optional `nsid`. A `Constraint` attaches a sort and a value to a vertex, and `addEntry` marks a vertex at which a record may start.

## Validate

Validation runs in the engine, on handles, so the calls need `await`:

```swift
import Panproto
import PanprotoStructural

let atproto = try await ProtocolHandle.builtin("atproto")
let handle = try await SchemaHandle.define(post)
let messages = try await handle.violations(against: atproto)
print(messages.isEmpty ? "valid" : messages.joined(separator: "\n"))

let copy = try await handle.schema()
precondition(copy.vertexCount == post.vertexCount)
```

A handle frees its engine resource when it goes out of scope. Call `release()` to free it sooner, for instance inside a loop over many schemas.

## Build through the engine

`SchemaBuilder` records the same operations and replays them in the engine, which applies the protocol's rules as it builds:

```swift
import Panproto

var builder = atproto.schemaBuilder()
builder.vertex("post", kind: "record")
builder.vertex("post:body", kind: "object")
builder.edge(from: "post", to: "post:body", kind: "record-schema")
builder.entry("post")

let built = try await builder.build()
```

## Parse a Lexicon

```swift
import Foundation
import Panproto

let data = try Data(contentsOf: URL(fileURLWithPath: "post.json"))
let parsed = try await SchemaHandle.parseAtprotoLexicon(data)
print(try await parsed.schema().vertexCount, "vertices")
```

Here `post.json` is any ATProto Lexicon document on disk. The [Swift SDK reference](../../reference/sdk-swift.md) covers handles and errors.
