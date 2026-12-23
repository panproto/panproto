# Add a protocol

Add a protocol when your schema language is not in the [catalog](../reference/protocols.md). A [protocol](../glossary.md#protocol) lists the theories that schemas and records must satisfy and the vertex and edge kinds that are allowed. You can define one at run time, without changing panproto.

## Define a protocol at run time

In Python, pass a dictionary to `define_protocol`:

```python
import panproto

proto = panproto.define_protocol({
    "name": "my-proto",
    "schema_theory": "ThMyProtoSchema",
    "instance_theory": "ThMyProtoInstance",
    "edge_rules": [{"edge_kind": "prop", "src_kinds": ["object"], "tgt_kinds": []}],
    "obj_kinds": ["object", "string"],
    "constraint_sorts": [],
})

builder = proto.schema()
builder.vertex("user", "object")
builder.vertex("user.name", "string")
builder.edge("user", "user.name", "prop", "name")
schema = builder.build()
```

`obj_kinds` lists the vertex kinds you may use, and an empty `tgt_kinds` allows any target. A kind or edge outside these rules is rejected, for instance with `unknown vertex kind: string` when `string` is missing from `obj_kinds`. TypeScript has the same facility as `p.defineProtocol`, with camel-case keys (`schemaTheory`, `edgeRules`, `objKinds` and so on).

## Declare a theory

A theory lists the sorts (kinds of thing) and operations of a schema language. The [theory DSL](../reference/theory-dsl.md) writes one in Nickel, JSON or YAML:

```nickel
let T = import "panproto/theory.ncl" in
{
  id = "dev.example.my-proto-schema",
  description = "A directed graph whose edges carry permissions",
  theory = "ThMyProtoSchema",
  sorts = [
    T.simple "Vertex",
    T.simple "Edge",
    T.val_sort "Permission" "string",
  ],
  ops = [
    T.unary "src" "Edge" "Vertex",
    T.unary "tgt" "Edge" "Vertex",
    T.unary "perm_of" "Edge" "Permission",
  ],
  equations = [],
} | T.Theory
```

Save it as `proto.ncl` and check it:

```sh
schema theory validate proto.ncl
```

```text
valid: 1 theories, 0 morphisms, 0 protocols
```

From Python, `panproto.Theory.from_path("proto.ncl")` loads the same file. Use a `compose` document to build the theory as a [colimit of existing theories](../explanation/schemas-as-theories.md#composing-theories). In Rust you can also write theories with the macros in [`panproto-gat-macros`](https://docs.rs/panproto-gat-macros/latest/panproto_gat_macros/).

Compiling a theory document does not add a protocol to the `schema` command.

## Add parsing and emission

Parsers and emitters are separate from the protocol. A parser is a plain function that returns a `Schema`: one for a JSON document takes a `serde_json::Value`, and one for a text language takes a `&str`. Write an emitter only if the protocol has an external format that you need to produce. Validation and migration work on `Schema` values and need neither.

## Register a built-in protocol

To have the protocol available by name in the CLI and the SDKs, add it to the panproto repository as described under [Adding a protocol to this repository](../reference/protocols.md#adding-a-protocol-to-this-repository). Test each thing you implement: schema validation, parsing, a parse and emit round trip where there is an emitter, and migration if you claim it. A test filter that matches nothing still passes under `cargo test`, so check that the tests ran.
