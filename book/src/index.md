# panproto

panproto compares versions of a [schema](./glossary.md#schema), builds [migrations](./glossary.md#migration) between them, and applies those migrations to data. A schema here can be an ATProto Lexicon, a JSON Schema, a SQL or Protobuf definition, or a source file, since panproto reads each into the same graph representation. The command-line tool is called `schema`, and there are libraries for Rust, TypeScript, Python, Haskell, and Swift.

Where to start:

- [Your first diff](./tutorials/your-first-diff.md) compares two ATProto Lexicons with the `schema` tool.
- [Install](./how-to/install/index.md) adds panproto to a project.
- [What panproto does](./explanation/what-panproto-solves.md) introduces the ideas.
- [Glossary](./glossary.md) defines the terms.
