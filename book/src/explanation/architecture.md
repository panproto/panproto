# Architecture

panproto is a Rust workspace of small crates. The data structures sit at the bottom, the operations on them in the middle, and the command line tool and language bindings at the top. This page shows how the crates depend on each other and what crosses the boundary into other languages. The [crate map](../reference/crate-map.md) describes each crate.

## Layers

An arrow points from a crate to one that it uses. Some direct dependencies are left out where a path in the graph already implies them. The dependencies of `panproto-core` on the project, parser and git crates, and of `panproto-io` on the parser, are optional.

```mermaid
graph TD
    subgraph "Surfaces"
        CLI[panproto-cli<br/>schema binary]
        WASM[panproto-wasm]
        PY[panproto-py]
        C[panproto-c]
    end

    subgraph "Facade"
        CORE[panproto-core]
    end

    subgraph "Higher operations"
        VCS[panproto-vcs]
        GIT[panproto-git]
        XRPC[panproto-xrpc]
        GITREMOTE[panproto-git-remote]
        PROJ[panproto-project]
        CHECK[panproto-check]
    end

    subgraph "Pipeline"
        MIG[panproto-mig]
        LENS[panproto-lens]
        LENSDSL[panproto-lens-dsl]
        IO[panproto-io]
        PARSE[panproto-parse]
        GRAMMARS["panproto-grammars<br/>+ grammars-{all,web,data,jvm,<br/>scripting,systems,functional,<br/>devops,mobile,music}"]
    end

    subgraph "DSLs and protocol definitions"
        PROTOS[panproto-protocols]
        THEORYDSL[panproto-theory-dsl]
        EXPRPARSER[panproto-expr-parser]
        DSLEVAL[panproto-dsl-eval]
    end

    subgraph "Theory and data model"
        GAT[panproto-gat]
        GATMACROS[panproto-gat-macros]
        SCHEMA[panproto-schema]
        INST[panproto-inst]
    end

    subgraph "Expression foundation"
        EXPR[panproto-expr]
    end

    CLI --> CORE
    CLI --> XRPC
    WASM --> CORE
    PY --> CORE
    C --> CORE

    CORE --> VCS
    CORE --> GIT
    CORE --> PROJ
    CORE --> CHECK
    CORE --> MIG
    CORE --> LENS
    CORE --> IO
    CORE --> PARSE
    CORE --> PROTOS
    CORE --> LENSDSL
    CORE --> THEORYDSL

    VCS --> MIG
    VCS --> LENS
    VCS --> PROTOS
    VCS --> CHECK
    GIT --> VCS
    GIT --> PROJ
    XRPC --> VCS
    XRPC --> SCHEMA
    GITREMOTE --> VCS
    GITREMOTE --> GIT
    GITREMOTE --> XRPC
    PROJ --> SCHEMA
    PROJ --> PARSE
    PROJ --> VCS
    CHECK --> SCHEMA
    CHECK --> GAT
    LENS --> MIG
    LENS --> INST
    MIG --> SCHEMA
    MIG --> INST
    LENS --> SCHEMA
    LENSDSL --> LENS
    LENSDSL --> DSLEVAL
    LENSDSL --> EXPRPARSER
    IO --> INST
    IO --> LENS
    IO --> PARSE
    PARSE --> LENS
    PARSE --> PROTOS
    PARSE --> GRAMMARS

    LENS --> EXPR
    MIG --> EXPR
    EXPRPARSER --> EXPR
    PROTOS --> SCHEMA
    PROTOS --> INST
    THEORYDSL --> GAT
    THEORYDSL --> SCHEMA
    THEORYDSL --> PROTOS
    THEORYDSL --> EXPR
    THEORYDSL --> EXPRPARSER
    THEORYDSL --> LENS
    THEORYDSL --> DSLEVAL

    SCHEMA --> GAT
    SCHEMA --> EXPR
    INST --> GAT
    INST --> SCHEMA
    INST --> EXPR
    GAT --> EXPR
```

We note four consequences of this arrangement:

- The expression language, `panproto-expr`, is at the bottom because theories, schemas and migrations can all contain expressions.
- `panproto-core` defines almost nothing itself. It gathers the operations that applications need under one name, with [feature flags](../reference/sdk-rust.md#feature-flags) for the larger parts. Start there if you write Rust.
- `panproto-check`, which classifies changes as breaking or compatible, compares schemas directly and does not use the migration engine.
- The lens crate does not depend on the parser. A lens step that needs the [layout of source code](./emit-pretty.md#layout) looks it up in a registry defined in `panproto-lens`, and `panproto-parse` fills that registry. You can thus use lenses without compiling any grammar.

## Language bindings

All bindings call the same Rust code. They differ in how data and errors cross the boundary.

### WASM boundary

JavaScript and TypeScript use `panproto-wasm`. Structured data crosses as [MessagePack](https://msgpack.org/). Schemas, compiled migrations and other large values stay in Rust, and JavaScript holds an integer handle for each. The package [`@panproto/core`](https://www.npmjs.com/package/@panproto/core) wraps the handles in typed objects.

### Python boundary

Python uses a native extension, `panproto-py`, built with [PyO3](https://pyo3.rs/). Python objects own the Rust values directly. The published wheel includes eleven source-code grammars, and further grammars come in separate `panproto-grammars` packages.

### C boundary

`panproto-c` offers a C interface in which structured data crosses as [CBOR](https://cbor.io/). The Haskell and Swift bindings are built on it.

The [bindings reference](../reference/bindings.md#ownership-and-errors) covers ownership and error handling in each language.
