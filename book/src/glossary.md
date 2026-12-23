# Glossary

Terms as panproto uses them, each with a link to the Rust type where there is one.

## Protocol

A description of a schema language, such as JSON Schema, Protobuf, or SQL: which theories it uses for schemas and data, and which kinds of vertex and edge are allowed. The type is [`Protocol`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.Protocol.html).

## Schema

One schema document, such as a `.proto` file or a Lexicon, read into a graph with constraints. Mathematically it is meant as a model of its protocol's schema theory. The type is [`Schema`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.Schema.html), which is not the model type of `panproto-gat`.

## Vertex and edge

A vertex is a named element of a schema, such as a record or a string field. An edge connects two vertices and has a kind, such as `prop`, and often a name.

## Instance

Data that follows a schema, such as a JSON record or a set of table rows. An [`Instance`](https://docs.rs/panproto-inst/latest/panproto_inst/instance/enum.Instance.html) is a tree, a set of tables, or a graph.

## Structural diff

The additions, removals, and changes between two schemas, recorded in a [`SchemaDiff`](https://docs.rs/panproto-check/latest/panproto_check/diff/struct.SchemaDiff.html). Deciding whether a change is breaking is a separate step that reads the diff under a protocol.

## Migration

A map from the vertices and edges of a source schema to those of a target schema, possibly with rules for combining values. The type is [`Migration`](https://docs.rs/panproto-mig/latest/panproto_mig/migration/struct.Migration.html). [`compile`](https://docs.rs/panproto-mig/latest/panproto_mig/compile/fn.compile.html) turns it into a `CompiledMigration`, which moves data.

## Morphism

A map that preserves structure. A schema morphism sends vertices to vertices and edges to edges so that the ends of each edge agree. A theory morphism sends sorts and operations to sorts and terms, and must preserve equations. A monic morphism never sends two source vertices to one target, an epic one covers the whole target, and an isomorphism does both.

## Existence check

A check, before any data moves, that a proposed migration satisfies the conditions for data to be carried along it.

## Lift

Applying a compiled migration to data.

## Restrict

In function names such as `wtype_restrict` and in `schema lift --direction restrict`, to carry forward only the source data that the target keeps. It does not mean the categorical operation $\Delta_f$.

## Delta, Sigma and Pi

Three ways to move data along a schema map $f : S \to T$. $\Delta_f$ takes data under $T$ back to $S$ by looking it up through $f$. $\Sigma_f$ pushes data from $S$ to $T$, merging what $f$ identifies and leaving unknowns where $T$ has more. $\Pi_f$ also goes from $S$ to $T$, and keeps the combinations that agree on what $f$ identifies. [Lift directions](./explanation/migrations-as-morphisms.md#lift-directions) gives the account.

## Span

A partial correspondence between schemas $S$ and $T$: a third schema $A$, the apex, with maps $A \to S$ and $A \to T$. In a search result, $A$ is the matched part of $S$.

## Lens

A conversion with a way back. `get` turns a source instance into a view and a complement, and `put` turns a view and a complement into a source instance, or refuses. The type is [`Lens`](https://docs.rs/panproto-lens/latest/panproto_lens/struct.Lens.html). Its tree functions have table and graph counterparts in `table_lens` and `graph_lens`.

## Complement

What `get` leaves out of the view, kept so that `put` can restore it. The type is [`Complement`](https://docs.rs/panproto-inst/latest/panproto_inst/complement/struct.Complement.html).

## Round-trip laws

Conditions on `get` and `put`. GetPut: putting back an unchanged view returns the original source. PutGet: getting after a put returns the view that was put. PutPut: a second put overrides the first. The law checkers test them on instances you supply.

## Protolens

A lens that is not yet tied to a schema. It describes a change to a theory, and instantiating it at a schema that meets its conditions yields a concrete lens. Creating one does not check the lens laws.

## Dependent optic

A protolens step whose behavior depends on the kind of structure it is applied to: a property, a list, or a variant.

## Colimit

A way to combine theories or schemas along a shared part, keeping one copy of what is shared. If the maps from the shared part identify distinct elements, the result identifies them too. A conflict between two maps or declarations is reported as `GatError::Composition`.

## Pushout and pullback

A pushout is the colimit of two maps that start at the same object. A version-control merge is a pushout when both branches keep every element of the common ancestor. A pullback is the dual limit of two maps into the same object.

## Theory

A generalized algebraic theory (GAT): sorts, which may depend on values, operations on them, and equations between terms. The type is [`Theory`](https://docs.rs/panproto-gat/latest/panproto_gat/struct.Theory.html).

## Schema theory

The theory that fixes what a schema of a protocol may contain.

## Instance theory

The theory that fixes how data may inhabit a schema of a protocol.

## Parser and emitter

A schema parser reads a schema language into a `Schema`, and an emitter writes a `Schema` back out. Full source-code parsers are kept in a [`ParserRegistry`](https://docs.rs/panproto-parse/latest/panproto_parse/registry/struct.ParserRegistry.html). Data parsing and emission belong to `panproto-io`.

## Layout

The details of a source file that its structure does not need, such as byte positions, comments, and blank lines. They are stored as constraints whose sorts [`is_layout_sort`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.is_layout_sort.html) recognizes. [`forget_layout`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.Schema.html#method.forget_layout) removes them. A schema without them is an [`AbstractSchema`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.AbstractSchema.html), and one with them a [`DecoratedSchema`](https://docs.rs/panproto-schema/latest/panproto_schema/struct.DecoratedSchema.html).

## Decorate

To give an abstract schema a layout, by writing it out as source under a [`LayoutPolicy`](https://docs.rs/panproto-parse/latest/panproto_parse/layout_policy/type.LayoutPolicy.html) (indentation, separators, line breaks) and parsing the result. Parsing may assign new vertex identifiers. See [Parsing and emitting source code](./explanation/emit-pretty.md#layout).
