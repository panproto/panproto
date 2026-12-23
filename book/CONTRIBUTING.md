# Contributing to the panproto book

## Rust code blocks in the book are compile-tested

Every `` ```rust `` code block under `book/src/**/*.md` is compiled via
`rustdoc --test` on every CI run. There is no opt-out: the driver rejects
`` ```rust,ignore `` outright, so a Rust fence either compiles or is
relabelled `` ```text `` as the schematic listing it is. The driver lives at
`xtask/src/bin/test-book.rs` and the dep set it can reference is the
list in `crates/book-doctest-stub/Cargo.toml`.

Run locally:

```sh
cargo run -p xtask --bin test-book
```

To compile only the files whose path below `book/src/` contains a fragment,
pass it as an argument, as in
`cargo run -p xtask --bin test-book -- correctness/lenses`.

The job is also wired into `.github/workflows/ci.yml` as the
`book-doctest` job and into `publish-book.yml` ahead of the `mdbook
build` step.

### Fence conventions

| Fence | Effect |
|---|---|
| `` ```rust `` | Compiled and executed by rustdoc. Use for simple snippets that have no runtime dependencies. |
| `` ```rust,no_run `` | Compiled but not executed. Use for snippets that touch the filesystem, depend on external state, or are illustrative `main()` programs. Most book examples want this. |
| `` ```rust,ignore `` | **Rejected.** The gate fails on it rather than skipping it. A listing that cannot compile, such as internal type definitions copied from the source (`pub enum Foo { ... }`) or a contributor-only pattern (`use crate::theories;` inside a panproto-protocols submodule), belongs in a `` ```text `` fence. |
| `` ```text `` | Plain text. Not seen by rustdoc; use for pseudocode or output samples. |
| `` ```sh `` / `` ```ts `` / `` ```python `` / etc. | Other languages. Not tested by the book-doctest job. |

### Hidden setup lines

A block can carry hidden `# ` lines that are stripped from rendered
output but included in compilation. Use them to import dependencies,
set up shared state, or wrap a snippet in `fn main()` so it compiles
as a standalone program:

````markdown
```rust,no_run
use panproto_core::schema::SchemaBuilder;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let proto = panproto_core::protocols::atproto::protocol();
let schema = SchemaBuilder::new(&proto)
    .vertex("user", "record", Some("app.example.user"))?
    .entry("user")
    .build()?;
# Ok(()) }
```
````

The reader sees only the un-prefixed lines; rustdoc compiles all of
them. Each Rust block in the book is its own translation unit, so
state from an earlier block does not carry into the next — repeat
the setup with hidden lines whenever a block references something
defined elsewhere.

### Adding a new dependency

If a new book example needs a crate not yet in scope:

1. Add it as a dependency of `crates/book-doctest-stub/Cargo.toml`.
2. Re-export the crate in `crates/book-doctest-stub/src/lib.rs`
   with `pub use crate_name;`. The driver imports the stub's re-exports
   into each example.
3. Run `cargo run -p xtask --bin test-book` to confirm rustdoc finds
   it.

### Common failure modes

- `cannot find module or crate` — check that the stub lists the
  dependency in its manifest and re-exports it under the name used
  in the example.
- `the ? operator can only be used in a function that returns Result`
  — wrap the body in a hidden `# fn main() -> Result<(), Box<dyn std::error::Error>> { ... # Ok(()) }`.
