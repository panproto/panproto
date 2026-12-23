# Explanation

These pages explain what panproto computes and why. They assume that you know a programming language and have written a schema of some kind, such as a database table or a JSON Schema document. They do not assume category theory.

The pages are written to be read in order, and most of them follow one example, a `user` record whose field `name` becomes `display_name`. The first six give an overview and then cover schemas, migrations, lenses, search and merge. [Parsing and emitting source code](./emit-pretty.md) and [Architecture](./architecture.md) can be read alone, and [Related work](./related-work.md) gives the sources.

For instructions, see the [how-to guides](../how-to/index.md). For what has been checked about each operation, see [What panproto verifies](./what-is-verified.md).
