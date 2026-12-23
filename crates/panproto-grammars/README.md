# panproto-grammars

[![crates.io](https://img.shields.io/crates/v/panproto-grammars.svg)](https://crates.io/crates/panproto-grammars)
[![docs.rs](https://docs.rs/panproto-grammars/badge.svg)](https://docs.rs/panproto-grammars)
[![MSRV](https://img.shields.io/crates/msrv/panproto-grammars)](https://crates.io/crates/panproto-grammars)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)

The [tree-sitter](https://tree-sitter.github.io/) grammars bundled with panproto, selected by Cargo features.

## Overview

`build.rs` compiles the vendored grammar sources that the enabled features name. `grammars()` returns the ones that compiled; a grammar that is missing or fails to compile is left out without an error. [`panproto-parse`](https://docs.rs/panproto-parse) builds its registry from this list.

## Installation

Crates published to crates.io contain no [tree-sitter](https://tree-sitter.github.io/) grammars, because the vendored grammar sources are too large to publish. The registry of the crates.io release is empty. Depend on the Git repository:

```sh
cargo add --git https://github.com/panproto/panproto panproto-grammars
```

## Example

```rust
fn main() {
    for grammar in panproto_grammars::grammars() {
        println!("{}: {:?}", grammar.name, grammar.extensions);
    }
    assert_eq!(panproto_grammars::extension_to_language("rs"), Some("rust"));
    assert!(panproto_grammars::has_grammar("python"));
}
```

## Feature flags

The default is `group-core`.

| Feature | Languages |
|---|---|
| `group-core` | Python, JavaScript, TypeScript, Java, C#, C++, PHP, Bash, C, Go, Rust |
| `group-web` | HTML, CSS, JavaScript, TypeScript, TSX, JSON, Vue, Svelte, Astro, GraphQL |
| `group-systems` | C, C++, Rust, Go, Zig, D, Nim, Odin, V, Hare |
| `group-jvm` | Java, Kotlin, Scala, Groovy, Clojure |
| `group-scripting` | Python, Ruby, Lua, Bash, Perl, R, Julia, Nushell, Fish |
| `group-data` | JSON, TOML, XML, YAML, SQL, CSV, GraphQL, Protobuf |
| `group-functional` | Haskell, OCaml, Elm, Gleam, Erlang, Elixir, PureScript, F#, Clojure, Scheme, Racket |
| `group-devops` | Dockerfile, Terraform, HCL, Nix, Bash, YAML, TOML, Make, CMake |
| `group-mobile` | Swift, Kotlin, Dart, Java, Objective-C |
| `group-music` | SuperCollider, LilyPond, ABC, Csound, ChucK, Glicol, Tidal mini-notation, Strudel mini-notation |
| `group-all` | every vendored grammar |
| `lang-<name>` | one language |

## Related crates

- [`panproto-parse`](https://docs.rs/panproto-parse): parsing and emission
- [`panproto-project`](https://docs.rs/panproto-project): whole directories

## Minimum supported Rust version

The minimum is the `rust-version` declared in the workspace [`Cargo.toml`](../../Cargo.toml), shown in the MSRV badge above.

## License

[MIT](../../LICENSE)
