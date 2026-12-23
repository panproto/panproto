# Install panproto

Install the command-line tool or the library for your language. Each is a separate package. The [Haskell](./haskell.md) and [Swift](./swift.md) libraries have their own pages, and [Verify a release](./verify-artifacts.md) shows how to check a downloaded archive.

## CLI

The command-line tool is a single binary called `schema`. On macOS or Linux, install it with Homebrew or with the shell installer:

```sh
brew install panproto/tap/panproto-cli
```

```sh
curl --proto '=https' -LsSf https://github.com/panproto/panproto/releases/latest/download/panproto-cli-installer.sh | sh
```

On Windows, use the PowerShell installer:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/panproto/panproto/releases/latest/download/panproto-cli-installer.ps1 | iex"
```

You can also build from source, which needs Rust 1.97 or later. Use `cargo install --git https://github.com/panproto/panproto panproto-cli`. A plain `cargo install panproto-cli` builds from crates.io without any [tree-sitter](https://tree-sitter.github.io/tree-sitter/) grammars, so `schema parse` then recognizes no source language. Check the result:

```sh
schema --version
```

```text
schema 0.79.0
```

If the version is not the one you installed, another `schema` comes earlier on your `PATH`.

## Rust

`panproto-core` needs Rust 1.97 or later. It re-exports the other panproto crates.

```toml
[dependencies]
panproto-core = "0.79"
```

It has no default features. [Feature flags](../../reference/sdk-rust.md#feature-flags) lists what `full-parse`, `project`, `git`, and `tree-sitter` add. Crates from crates.io contain no tree-sitter grammars, so to parse source code or to use the format-preserving codecs, depend on the Git repository instead. To check the build, run:

```rust
use panproto_core::protocols::atproto;
use panproto_core::schema::SchemaBuilder;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = atproto::protocol();
    let schema = SchemaBuilder::new(&protocol)
        .vertex("root", "record", Some("app.example.root"))?
        .entry("root")
        .build()?;
    assert_eq!(schema.vertex_count(), 1);
    Ok(())
}
```

## TypeScript

`@panproto/core` needs Node 20 or later. In a browser, your bundler must be able to serve the package's `.wasm` file.

```sh
npm install @panproto/core
```

```ts
import { Panproto } from '@panproto/core';

const p = await Panproto.init();
console.log(p.listProtocols().slice(0, 3));
```

```text
[ 'amr', 'ansible', 'arrow' ]
```

`init` loads the WebAssembly module and must be awaited. Top-level `await` needs an ES module, so set `"type": "module"` in `package.json`.

## Python

The `panproto` package needs Python 3.13 or later.

```sh
pip install panproto
```

```python
import panproto

print(panproto.list_builtin_protocols()[:3])
```

```text
['amr', 'ansible', 'arrow']
```

The package includes a core set of [tree-sitter](https://tree-sitter.github.io/tree-sitter/) grammars for parsing source code. More come in [grammar packs](../../reference/sdk-python.md), such as `panproto-grammars-functional` or `panproto-grammars-all`.
