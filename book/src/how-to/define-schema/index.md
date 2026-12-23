# Define a schema

Use this page to write a schema in code or to check one with the command-line tool. A schema is a graph: each vertex has an identifier and a kind, each edge connects two vertices, and the [protocol](../../glossary.md#protocol) says which kinds and edges are allowed. The libraries for [Haskell](./haskell.md) and [Swift](./swift.md) have their own pages.

## Write schema JSON

Several `schema` commands read a schema in panproto's own JSON format. To get that format from an ATProto Lexicon, parse it in Python and write the result. Save this as `to_schema.py`:

```python
import sys
from pathlib import Path

import panproto

source, target = sys.argv[1:]
schema = panproto.parse_atproto_lexicon(Path(source).read_text())
Path(target).write_text(schema.to_json())
```

```sh
python to_schema.py post.json schema.json
```

For another protocol, pass the protocol name and the parsed document to `panproto.parse_schema_document`, or the name and source text to `panproto.parse_schema_source`.

## CLI

Check a schema JSON file against a protocol:

```sh
schema validate --protocol atproto schema.json
```

```text
Schema is valid. Theory type-check: OK.
```

`validate` checks vertex kinds, edges, constraint sorts, required edges, and recursion points, and type-checks the protocol's theories. It exits nonzero on an error. It takes one file and reads only schema JSON, so a Lexicon passed directly fails with `missing field \`protocol\``.

To test the equations of the protocol's theories on the schema, run:

```sh
schema verify --protocol atproto schema.json
```

`verify` ends with `Verification passed.` if every checked assignment satisfies every equation. It tries at most `--max-assignments` assignments per equation. If that leaves a theory unchecked, it reports `Verification INCOMPLETE` and exits nonzero unless you pass `--allow-incomplete`.

`schema scaffold --protocol atproto schema.json` prints sample terms of each theory, up to the `--depth` and `--max-terms` bounds.

## TypeScript

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
const protocol = p.protocol('atproto');

const schema = protocol.schema()
  .vertex('post', 'record', { nsid: 'app.example.post' })
  .vertex('post:body', 'object')
  .vertex('post:body.text', 'string')
  .edge('post', 'post:body', 'record-schema')
  .edge('post:body', 'post:body.text', 'prop', { name: 'text' })
  .build();

const result = schema.validate(protocol);
console.log(result.isValid, result.issues);
```

```text
true []
```

The builder is immutable: `vertex` and `edge` return a new builder, so chain the calls or keep the returned value. `build` checks vertex and edge rules. `validate` checks the finished schema, including constraint sorts.

## Python

```python
import panproto

protocol = panproto.get_builtin_protocol("atproto")

builder = protocol.schema()
builder.vertex("user", "object", "app.example.user")
builder.vertex("user:name", "string")
builder.edge("user", "user:name", "prop", "name")
schema = builder.build()

assert schema.validate(protocol) == []
```

Unlike the TypeScript builder, this one changes in place and its methods return `None`, so call them one at a time. `panproto.list_builtin_protocols()` lists the protocol names.

## Rust

```rust
use panproto_core::protocols::atproto;
use panproto_core::schema::{SchemaBuilder, validate};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = atproto::protocol();

    let schema = SchemaBuilder::new(&protocol)
        .vertex("user", "object", Some("app.example.user"))?
        .vertex("user:name", "string", None)?
        .edge("user", "user:name", "prop", Some("name"))?
        .entry("user")
        .build()?;

    let errors = validate(&schema, &protocol);
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}
```

`entry` marks a vertex at which a record may start. `vertex` and `edge` check the protocol's rules as you go, but constraint sorts are checked only by `validate`. None of these calls evaluates theory equations.
