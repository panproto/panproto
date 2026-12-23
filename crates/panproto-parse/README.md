# panproto-parse

[![crates.io](https://img.shields.io/crates/v/panproto-parse.svg)](https://crates.io/crates/panproto-parse)
[![docs.rs](https://docs.rs/panproto-parse/badge.svg)](https://docs.rs/panproto-parse)
[![MSRV](https://img.shields.io/crates/msrv/panproto-parse)](https://crates.io/crates/panproto-parse)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

Parses source code into panproto schemas with [tree-sitter](https://tree-sitter.github.io/), and emits source from them.

## Overview

A `ParserRegistry` holds a parser for each language compiled into the build. Named syntax nodes become vertices and fields become edges. The parser records byte positions and the text between tokens, so an unmodified schema emits the original source. `emit_pretty_with_protocol` renders a schema that has no layout from the grammar.

## Installation

Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. For the bundled grammars, depend on the Git repository:

```sh
cargo add --git https://github.com/panproto/panproto panproto-parse
```

If you also depend on other panproto crates, take them from the same Git source so that their types agree.

With the crates.io release you register grammar crates yourself, as shown under [Using your own grammars](#using-your-own-grammars).

## Example

With the bundled grammars (Git dependency):

```rust
use panproto_parse::ParserRegistry;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let registry = ParserRegistry::new();
    let source = b"def double(x):\n    return x * 2\n";
    let schema = registry.parse_file(Path::new("double.py"), source)?;
    let replayed = registry.emit_with_protocol("python", &schema)?;
    assert_eq!(replayed, source);
    Ok(())
}
```

## Using your own grammars

`register_external_grammar` accepts any tree-sitter language. This works with the crates.io release:

```sh
cargo add panproto-parse tree-sitter-python
```

```rust
use panproto_parse::ParserRegistry;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = ParserRegistry::new();
    registry.register_external_grammar(
        "python",
        vec!["py"],
        tree_sitter_python::LANGUAGE.into(),
        tree_sitter_python::NODE_TYPES.as_bytes(),
        None,
        None,
    )?;
    let schema = registry.parse_file(Path::new("double.py"), b"x = 1\n")?;
    assert!(!schema.vertices.is_empty());
    Ok(())
}
```

Pass the grammar's `grammar.json` as the last argument if you need `emit_pretty_with_protocol`.

## Feature flags

The default is `group-core`: Python, JavaScript, TypeScript, Java, C#, C++, PHP, Bash, C, Go and Rust. Other groups are `group-web`, `group-systems`, `group-jvm`, `group-scripting`, `group-data`, `group-functional`, `group-devops`, `group-mobile`, `group-music` and `group-all`. A `lang-<name>` feature selects one language.

## Caveats

Exact emission depends on keeping the layout constraints of the parsed schema. `emit_verification_status` reports whether a language has dedicated round-trip tests (`Verified`), uses only the generic path (`Generic`) or cannot emit (`Unsupported`). `Verified` describes test coverage, not a proof for every program.

## Related crates

- [`panproto-grammars`](https://docs.rs/panproto-grammars): the bundled grammars
- [`panproto-schema`](https://docs.rs/panproto-schema): the parsed representation
- [`panproto-project`](https://docs.rs/panproto-project): whole directories

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
