# Parse source code

Use a full-AST parser to turn a source file into a panproto [schema](../glossary.md#schema) that mirrors its [tree-sitter](https://tree-sitter.github.io/tree-sitter/) syntax tree. The languages available are the grammars built into your binary or package. Crates from crates.io carry none. The release installers, Homebrew, the Python package and a Cargo dependency on the Git repository include them.

## Parse from the command line

```sh
schema parse file src/main.rs
schema parse project .
```

```text
Parsed src/main.rs (rust): 11 vertices, 10 edges
Project schema: 3 files, 21 vertices, 18 edges
  ./src/app.py: python
  ./src/main.rs: rust
  ./src/notes.zzz: raw_file
```

Both commands print summaries and do not write the schema out. Use Rust or Python when you need the schema itself. A file with no grammar is kept as `raw_file`.

## Check that a file replays

```sh
schema parse emit src/main.rs > replayed.rs
cmp src/main.rs replayed.rs
```

`parse emit` parses the file and writes it back from the schema, including its original layout. `cmp` prints nothing when the bytes agree.

## Parse from Rust or Python

```rust,no_run
use std::path::Path;
use panproto_core::parse::ParserRegistry;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read("src/main.rs")?;
    let registry = ParserRegistry::new();

    let schema = registry.parse_file(Path::new("src/main.rs"), &source)?;
    println!("{} vertices", schema.vertex_count());

    let explicit = registry.parse_with_protocol(
        "rust",
        &source,
        "src/main.rs",
    )?;
    assert_eq!(schema.vertex_count(), explicit.vertex_count());
    Ok(())
}
```

`parse_file` picks the grammar from the file extension and returns `ParseError::UnknownLanguage` for an unknown one. In Python:

```python
from pathlib import Path
import panproto

registry = panproto.AstParserRegistry()
schema = registry.parse_file("src/app.py", Path("src/app.py").read_bytes())
print(registry.protocol_names())
```

The core wheel includes eleven languages: Bash, C, C++, C#, Go, Java, JavaScript, PHP, Python, Rust and TypeScript. Companion packages such as `panproto-grammars-functional` add more when installed before you create the registry, and `panproto-grammars-all` brings the total to 261. In Rust, choose grammars with [feature flags](../reference/sdk-rust.md#feature-flags).

A tree-sitter field that holds a punctuation or keyword token, such as the operator in `a + b`, is stored on the parent vertex and read with `field_text`:

```python
schema = registry.parse_with_protocol("python", b"total = a + b\n", "demo.py")
node = next(v.id for v in schema.vertices if v.kind == "binary_operator")
print(schema.field_text(node, "operator"))  # +
```

Parsing does not resolve names or check types. Malformed input can yield `ERROR` vertices or fail, so handle both.

## Render an abstract schema

An [`AbstractSchema`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.AbstractSchema.html) has no layout: no byte positions or original whitespace. `SchemaBuilder::build_abstract` builds one by hand. Its `protocol` must be the name of the grammar that renders it, so a schema built for `atproto` cannot be rendered as JSON or Rust.

`decorate` renders the schema and parses the bytes again, which gives a schema that carries layout. This example gets an abstract schema by dropping the layout from a parsed one:

```rust,no_run
use panproto_core::parse::{LayoutPolicy, ParserRegistry};
use panproto_core::schema::DecoratedSchema;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let registry = ParserRegistry::new();
    let parsed = registry.parse_with_protocol(
        "json",
        br#"{"k": 1}"#,
        "input.json",
    )?;
    let abstract_schema = DecoratedSchema::wrap_unchecked(parsed).forget_layout();

    let decorated = registry.decorate(
        "json",
        &abstract_schema,
        &LayoutPolicy::default(),
    )?;
    let bytes = registry.emit_pretty_with_protocol(
        "json",
        decorated.as_schema(),
    )?;

    println!("{}", String::from_utf8(bytes)?);
    Ok(())
}
```

The result has new vertex ids. To get only the bytes, with your own [`LayoutPolicy`](https://docs.rs/panproto-parse/latest/panproto_parse/layout_policy/type.LayoutPolicy.html), use `pretty_with_protocol`:

```rust,no_run
use panproto_core::parse::{LayoutPolicy, ParserRegistry};
use panproto_core::schema::AbstractSchema;

fn render(
    registry: &ParserRegistry,
    schema: &AbstractSchema,
) -> Result<Vec<u8>, panproto_core::parse::ParseError> {
    let policy = LayoutPolicy {
        indent_width: 4,
        newline: "\r\n".into(),
        ..LayoutPolicy::default()
    };
    registry.pretty_with_protocol(schema.protocol(), schema, &policy)
}
```

The test of a rendering is that dropping the layout again gives the same multisets of vertex kinds and edge shapes:

```rust,no_run
use panproto_core::schema::{edge_multiset, kind_multiset};
# use panproto_core::schema::{AbstractSchema, DecoratedSchema};
# fn check(input: &AbstractSchema, output: &DecoratedSchema) {
let round_trip = output.forget_layout();
assert_eq!(
    kind_multiset(input.as_schema()),
    kind_multiset(round_trip.as_schema()),
);
assert_eq!(
    edge_multiset(input.as_schema()),
    edge_multiset(round_trip.as_schema()),
);
# }
```

## Check how far emission is tested

Rendering without stored layout depends on each grammar. Ask before relying on it:

```rust,no_run
use panproto_core::parse::{EmitVerificationStatus, ParserRegistry};

let registry = ParserRegistry::new();
match registry.emit_verification_status("rust") {
    EmitVerificationStatus::Verified => {}
    EmitVerificationStatus::Generic => {
        eprintln!("pretty emission has no protocol-specific verification claim");
    }
    EmitVerificationStatus::Unsupported => {
        eprintln!("pretty emission is unavailable for this protocol");
    }
}
```

`Verified` means that panproto's tests check the protocol on sample or corpus input, which does not cover every input. `Generic` means that the renderer applies but no test is specific to the language. Run your own files through the round trip in either case. [Parsing and emitting source code](../explanation/emit-pretty.md) explains the two emission paths.
