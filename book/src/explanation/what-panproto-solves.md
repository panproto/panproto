# What panproto does

When you change a schema, the records written under the old version have to be converted, and the programs that read them have to be updated. panproto represents the change itself as data that it can check and apply. That is, it can compare two schemas, find or check the correspondence between them, convert records in both directions, and store the versions in a history that supports branches and merges.

## An example

A `user` record has the fields `name`, a string, and `age`, an integer. A new version renames `name` to `display_name`. The command `schema diff --detect-renames` compares the two [ATProto](https://atproto.com/) Lexicon files and reports:

```text
4 change(s) detected:
  + vertex com.example.user:body.display_name (string)
  - vertex com.example.user:body.name (string)
  + edge com.example.user:body -> com.example.user:body.display_name (prop) display_name
  - edge com.example.user:body -> com.example.user:body.name (prop) name

Detected renames:
  vertex com.example.user:body.name -> com.example.user:body.display_name (confidence: 0.30)
```

A *vertex* is a type or field, and an *edge* connects a record to its field. The diff sees one field removed and one added, and the last line proposes that the two are the same field.

Once you accept that proposal, panproto has a *migration*, which records that `name` corresponds to `display_name`. The migration converts `{"name": "Alice", "age": 30}` to `{"display_name": "Alice", "age": 30}`.

## One representation for every schema language

A schema language such as ATProto Lexicon, SQL or Protobuf is described to panproto by a *protocol*, which states what kinds of types and fields its schemas may contain. Every parser produces the same graph structure, so each operation is written once and applies to every language in the [protocol catalog](../reference/protocols.md). [Schemas, protocols and theories](./schemas-as-theories.md) explains how one structure can describe them all.

Four groups of operations work on that structure:

- Comparing schemas. A structural diff lists what was added, removed and modified. A compatibility check then classifies the change as fully compatible, backward compatible or breaking, which a CI job can act on.
- Converting data. A migration is checked against both schemas and then applied to records. [Migrations and moving data](./migrations-as-morphisms.md) covers this step, and [Finding correspondences](./morphism-search.md) covers the search that proposes a migration.
- Converting data back. If the new schema has no `age` field, the converter can save the age separately and restore it later. [Lenses and complements](./lenses-roundtrip.md) explains how.
- Keeping a history. Schemas, migrations and data sets are stored in a repository with commits, branches and tags. [Version control and merge](./vcs-semantics.md) explains what a merge accepts and what it refuses.

## What panproto does not do

A diff cannot distinguish a rename from the removal of one field and the addition of an unrelated one. panproto thus proposes a correspondence with a score, and you confirm or correct it. A change of meaning that leaves the schema unchanged, such as a field that switches from metres to feet, is invisible to all of these operations.

panproto reads and writes schemas, records and repository objects. It does not deploy a migration to a running database or decide when readers should switch versions.
