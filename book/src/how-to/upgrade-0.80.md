# Upgrade from 0.79 to 0.80

Release 0.80 brings formats under the [format contract](../reference/formats.md): a format is read against a pinned version of its standard, every value it carries maps exactly, and what the model cannot carry is refused by name. Several schema readers that did not meet that bar were removed from `panproto-protocols`, and their replacements live in `panproto-io`. A few lens operations that left data untouched now change it as their names say, and some public types gained or lost fields. The release also lets a migration sever an edge, so that a field whose subtree reaches a vertex another field also uses can be dropped, and makes the composite of two migrations a migration whose get is theirs in sequence, or a refusal; [Restriction and contraction](../correctness/restrict-and-contraction.md#L-restrict-and-contraction-17) states and proves both. This page lists every change that can break code written against 0.79, what to write instead, and what changes for the bindings and the `schema` CLI.

Code that matches on an error enum keeps compiling when the enum gains a variant, since the error enums are `#[non_exhaustive]`; such additions are not listed here. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change.

## Schema readers that moved to `panproto-io`

In 0.79, `panproto-protocols` read OpenAPI, AsyncAPI, JSON Schema, Kubernetes CRDs, CloudFormation templates, Ansible files, BSON schemas, GraphQL type systems and CDDL documents with readers that dropped or coerced what they did not understand: an OpenAPI `type: ["string", "null"]` read as `object`, a JSON Schema `enum` was joined into one string, every real CRD, CloudFormation template and Ansible playbook was refused for want of a private wrapper shape, a GraphQL document was read line by line, so a type whose fields shared its line lost them, and a CDDL document was read only in a small subset. Those readers are removed. Each format is now read in `panproto-io`, under its `tree-sitter` feature, through the shared JSON and YAML routes or, for GraphQL and CDDL, the tree-sitter grammar of the language, and refuses what it cannot carry with a typed error. Both schema dispatches, [`parse_schema_document`](https://docs.rs/panproto-protocols/latest/panproto_protocols/fn.parse_schema_document.html) and [`parse_schema_source`](https://docs.rs/panproto-protocols/latest/panproto_protocols/fn.parse_schema_source.html), refuse these protocols with an error that names the new reader, and [`panproto_io::schema_documents`](https://docs.rs/panproto-io/latest/panproto_io/schema_documents/index.html) reads any protocol's schema documents by name, through whichever reader the protocol has.

| Protocol | Removed from `panproto-protocols` | Read and written in `panproto-io` with |
|---|---|---|
| `openapi` | `api::openapi::parse_openapi`, `parse_openapi_bundle`, `emit_openapi` | [`api::openapi::read_openapi`](https://docs.rs/panproto-io/latest/panproto_io/api/openapi/fn.read_openapi.html), [`read_openapi_bundle`](https://docs.rs/panproto-io/latest/panproto_io/api/openapi/fn.read_openapi_bundle.html), [`write_openapi`](https://docs.rs/panproto-io/latest/panproto_io/api/openapi/fn.write_openapi.html) |
| `asyncapi` | `api::asyncapi::parse_asyncapi`, `emit_asyncapi` | [`api::asyncapi::read_asyncapi`](https://docs.rs/panproto-io/latest/panproto_io/api/asyncapi/fn.read_asyncapi.html), [`read_asyncapi_bundle`](https://docs.rs/panproto-io/latest/panproto_io/api/asyncapi/fn.read_asyncapi_bundle.html), [`write_asyncapi`](https://docs.rs/panproto-io/latest/panproto_io/api/asyncapi/fn.write_asyncapi.html) |
| `json-schema` | `data_schema::json_schema::parse_json_schema`, `parse_json_schema_bundle`, `emit_json_schema` | [`data_schema::json_schema::read_schema`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/json_schema/fn.read_schema.html), [`read_bundle`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/json_schema/fn.read_bundle.html), [`write_document`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/json_schema/fn.write_document.html) |
| `k8s-crd` | `config::k8s_crd::parse_k8s_crd_schema`, `emit_k8s_crd_schema` | [`config::k8s_crd::read_crd`](https://docs.rs/panproto-io/latest/panproto_io/config/k8s_crd/fn.read_crd.html), [`write_crd`](https://docs.rs/panproto-io/latest/panproto_io/config/k8s_crd/fn.write_crd.html) |
| `cloudformation` | `config::cloudformation::parse_cfn_schema`, `emit_cfn_schema` | [`config::cloudformation::read_template`](https://docs.rs/panproto-io/latest/panproto_io/config/cloudformation/fn.read_template.html), [`write_template`](https://docs.rs/panproto-io/latest/panproto_io/config/cloudformation/fn.write_template.html) |
| `ansible` | `config::ansible::parse_ansible_schema`, `emit_ansible_schema` | [`config::ansible::read_ansible`](https://docs.rs/panproto-io/latest/panproto_io/config/ansible/fn.read_ansible.html), which takes the file's [`FileClass`](https://docs.rs/panproto-io/latest/panproto_io/config/ansible/enum.FileClass.html), and [`write_ansible`](https://docs.rs/panproto-io/latest/panproto_io/config/ansible/fn.write_ansible.html) |
| `graphql` | `api::graphql::parse_sdl`, `emit_sdl` | [`api::graphql::read_graphql`](https://docs.rs/panproto-io/latest/panproto_io/api/graphql/fn.read_graphql.html), [`read_graphql_bundle`](https://docs.rs/panproto-io/latest/panproto_io/api/graphql/fn.read_graphql_bundle.html), [`write_graphql`](https://docs.rs/panproto-io/latest/panproto_io/api/graphql/fn.write_graphql.html); the `graphql` protocol's kinds, edges and constraint sorts are new, so a schema built by hand against the old ones (`type`, `field-of`, `non_null`) is rebuilt against them |
| `cddl` | `data_schema::cddl::parse_cddl`, `emit_cddl`, and `ProtocolError::Cddl` | [`data_schema::cddl::read_cddl`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/fn.read_cddl.html), [`write_cddl`](https://docs.rs/panproto-io/latest/panproto_io/data_schema/cddl/fn.write_cddl.html); the `cddl` protocol's kinds, edges and constraint sorts are new, so a schema built by hand against the old ones is rebuilt against them |
| `bson` | `data_schema::bson::parse_bson_schema`, `emit_bson_schema` | The `bson` protocol is now the tree encoding of BSON documents; MongoDB `$jsonSchema` documents are read by the `mongodb` protocol |

Before, in 0.79:

```text
let schema = panproto_protocols::api::openapi::parse_openapi(&json_value)?;
```

After, the reader takes the document's bytes, JSON or YAML, and returns the schema with the vertices it is rooted at:

```rust
use panproto_core::io::api::openapi::read_openapi;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let description = br#"{"openapi": "3.1.0", "info": {"title": "Pets", "version": "1"}, "paths": {}}"#;
    let reading = read_openapi(description)?;
    assert_eq!(reading.schema.protocol, "openapi");
    Ok(())
}
```

A document of a version the reader does not read is refused rather than read as if it were 3.1, so code that fed Swagger 2.0 or OpenAPI 3.0 documents to `parse_openapi` now receives an [`OpenApiError`](https://docs.rs/panproto-io/latest/panproto_io/api/openapi/struct.OpenApiError.html) whose kind is `Swagger` or `Version`. The same holds for JSON Schema documents of drafts 04 to 2019-09 and for AsyncAPI 2 documents. The [supported formats](../reference/formats.md) page lists each refused variant with the refusal it draws.

The `bson` instance codec read JSON text in 0.79 and no BSON at all. It now decodes and encodes binary BSON 1.1, so bytes that were JSON must be read as [MongoDB Extended JSON](https://docs.rs/panproto-io/latest/panproto_io/data_schema/bson/fn.read_extended_json.html) instead. The `k8s-crd` and `ansible` instance codecs read through the YAML route instead of the JSON one under the `tree-sitter` feature.

## The `sql` protocol is the `postgresql` protocol

The protocol is renamed from `sql` to `postgresql`, with no alias, and its module from `database::sql` to [`database::postgresql`](https://docs.rs/panproto-protocols/latest/panproto_protocols/database/postgresql/index.html). Every lookup of `sql`, in Rust, in a binding or in a `panproto.toml`, now finds no protocol. The reader, [`postgresql::read_ddl`](https://docs.rs/panproto-io/latest/panproto_io/postgresql/fn.read_ddl.html) in `panproto-io`, reads PostgreSQL 17 through the PostgreSQL grammar and refuses what it does not read by name, where `parse_ddl` of 0.79 mapped an unknown column type to `string`, dropped `CHECK` constraints and referential actions, and skipped every statement it did not recognise. Unquoted names fold to lowercase as PostgreSQL folds them, an unresolved foreign key is refused, a foreign key between column types PostgreSQL cannot compare is refused with `IncomparableTypes`, whose `TypeMismatch` names both columns and types, and a key on a `json` column with `NoKeyEquality`, and the `PRIMARY KEY`, `UNIQUE` and `FOREIGN KEY` constraint sorts give way to the schema's key and reference declarations.

```rust
use panproto_core::io::postgresql::read_ddl;
use panproto_core::protocols::database::postgresql::OtherStatements;
use panproto_core::protocols::registry::descriptor;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    assert!(descriptor("sql").is_none());
    let ddl = "CREATE TABLE Pets (id integer PRIMARY KEY, name text NOT NULL);";
    let reading = read_ddl(ddl, OtherStatements::Refuse)?;
    assert_eq!(reading.schema.protocol, "postgresql");
    assert!(reading.not_read.is_empty());
    Ok(())
}
```

A script that also holds views, functions or grants is refused statement by statement with [`OtherStatements::Refuse`](https://docs.rs/panproto-protocols/latest/panproto_protocols/database/postgresql/enum.OtherStatements.html); with `OtherStatements::List` those statements are listed in `not_read` and the tables are read.

## Readers refuse input past their bounds

Every parse through a `ProtocolRegistry` is now held to [`ResourceLimits::defaults()`](../reference/resource-limits.md#readers): input over 64 MiB, an instance with more than a million elements, and a tree deeper than 128 levels are refused with `ParseInstanceError::LimitExceeded`. A caller that reads larger input it trusts raises the bound with `ProtocolRegistry::with_limits`. A tree reader that stops at its nesting bound used to return `ParseInstanceError::Parse` with a message naming the nesting; it now returns `ParseInstanceError::LimitExceeded` with `resource` `"depth"`, so a caller that matched the message matches the variant instead.

## A stopped morphism search is an error

[`find_morphisms`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/fn.find_morphisms.html) and [`find_best_morphism`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/fn.find_best_morphism.html) promise that every morphism they return is optimal. In 0.79 a search that a node or operation budget stopped after it had reached one total morphism returned that morphism as `Ok`, although nothing proved it optimal. Every stopped search now returns [`SpanError::Stopped`](https://docs.rs/panproto-mig/latest/panproto_mig/error/enum.SpanError.html#variant.Stopped), and the variant gained the field `incumbent`, the total morphism the search held when it stopped, if any. A pattern that named only `limit` no longer compiles; name `incumbent` or end the pattern with `..`. A caller that wants the best morphism found so far, proved or not, takes it from the refusal:

```rust
use panproto_core::mig::SpanError;
use panproto_core::mig::hom_search::{FoundMorphism, SearchOptions, find_morphisms};
use panproto_core::schema::Schema;

/// The first optimal morphism, or the one a stopped search held.
fn best_found(src: &Schema, tgt: &Schema) -> Result<Option<FoundMorphism>, SpanError> {
    match find_morphisms(src, tgt, &SearchOptions::default()) {
        Ok(list) => Ok(list.morphisms.into_iter().next()),
        Err(SpanError::Stopped { incumbent, .. }) => Ok(incumbent.map(|found| *found)),
        Err(other) => Err(other),
    }
}

fn main() {
    let _ = best_found;
}
```

Every binding reports the stop as an error of the search: Python raises `MigrationError`, the C entry points return `PpStatus::Operation`, and the TypeScript, Swift and Haskell searches throw or return their migration error.

## Lens operations that now change the data

Three elementary protolenses recorded a change in the schema and left the data as it was. They now do what the schema change says, so a lens built from one of them gives a different view than in 0.79.

- **`merge_sorts`** ([`elementary::merge_sorts`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/elementary/fn.merge_sorts.html), and the lens DSL step) removed every vertex of both sorts and added an empty vertex, so get moved all their data into the complement. It now renames both sorts to the merged one: vertex ids, edges and data are kept, and the complement is empty.
- **`coerce_sort`** ([`elementary::sort_coerce`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/elementary/fn.sort_coerce.html), and the lens DSL step) left every value of the coerced kind as it was. Get now applies the forward expression to each value of that kind, put takes an edited value back by the inverse, and an edit under a coercion with no inverse is refused with `TransformNotInvertible`.
- **Directed equations** ([`elementary::directed_eq`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/elementary/fn.directed_eq.html), which the lens DSL's `directed_equations` compile to) left the data as it was. An equation whose left side is an application `o(...)` now rewrites the field `o` by its implementation, with the field's value bound to `x`, and takes an edit back by its inverse.

Other lens changes that can surface as new refusals: renaming an operation onto a name that would send two distinct edges to one edge is refused with `LensError::ProtolensError`, and tree put refuses a view node at a target vertex that no surviving source vertex reaches with `AmbiguousReverseAnchor`, as graph put already did. [`Protolens::is_lossless`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/struct.Protolens.html#method.is_lossless) is no longer a `const fn`, so a `const` that called it must become a `let` or a `static` initialised at run time.

## Lens DSL and theory DSL documents

Each lens DSL member now has one spelling. A document written for 0.79 needs these renames:

| Where | 0.79 | 0.80 |
|---|---|---|
| `add_field`, `add_sort` | `fallback` | `default` (in Nickel, the quoted `"default"`) |
| a rule | `match` | `pattern`, which requires `name` |
| a directed equation | `impl_term` | `impl` |
| a rule pattern | `type_id` | removed; no compiler read it |
| `from_diff` | `rename_edges` | removed; it did nothing |

Before:

```text
{ "id": "post.v1-to-v2", "source": "post.v1", "target": "post.v2", "steps": [{ "add_field": { "name": "status", "kind": "string", "fallback": "draft" } }] }
```

After:

```text
{ "id": "post.v1-to-v2", "source": "post.v1", "target": "post.v2", "steps": [{ "add_field": { "name": "status", "kind": "string", "default": "draft" } }] }
```

Every document is checked against a closed grammar before it compiles, so a member the grammar does not name, such as a leftover `fallback`, is refused with `LensDslError::Shape` at its path rather than ignored. The lens DSL error variants `ExprParse`, `TermParse`, `DefaultValue`, `RuleCompile` and `CoercionNotHonest` lost their `step_desc` or `index` field, since a refusal is located by its path; `NoBody`, `MultipleBodies` and `UnknownStep` became `Shape`. `Step` gains the variant `Case` and `LensDslError` the variant `StructuralStepInCase`, so a `match` over either needs an arm for it. In the theory DSL, `TheoryDslError::TypeCheck` and `MorphismCheck` carry the [`GatError`](https://docs.rs/panproto-gat/latest/panproto_gat/enum.GatError.html) instead of its message, and `Spanned` replaces `TypeCheckSpanned`.

## Schema version control

- [`Repository::init`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.Repository.html#method.init) refuses a directory that already holds a repository with [`VcsError::AlreadyARepository`](https://docs.rs/panproto-vcs/latest/panproto_vcs/error/enum.VcsError.html#variant.AlreadyARepository); in 0.79 it reset `HEAD` to `main`. The Python binding's `Repository.init` raises accordingly, and `schema init` reports the error.
- A repository records its format in `.panproto/format`. A repository written by 0.79 has no marker; 0.80 reads it as format 1 and writes the marker on its first write, so no step is needed. A marker naming another format is refused with `VcsError::UnsupportedRepositoryFormat`, which is what an older release would need to say about a newer repository.

## Dropping a field whose contents are used elsewhere

A migration that leaves a vertex out joins what lies below it to the nearest vertex above it that stays, and refuses a record when the target schema has no edge for that. To drop what lies below instead, sever the edge into the vertex. The complement keeps the subtree, and `put` restores it.

```python
from panproto import MigrationBuilder

builder = MigrationBuilder()
for vertex in ("note:body", "note:body.text"):
    builder.map_vertex(vertex, vertex)
builder.sever("note:body", "note:body.tags", "prop", "tags")
migration = builder.build()
assert len(migration.to_dict()["severed"]) == 1
```

In a migration document the field is `severed`, a list of edges, and it is absent when there are none. [`Migration`](https://docs.rs/panproto-mig/latest/panproto_mig/migration/struct.Migration.html) and [`CompiledMigration`](https://docs.rs/panproto-inst/latest/panproto_inst/struct.CompiledMigration.html) have a `severed` field, so a Rust struct literal without `..` needs it. A severed edge is an edge of the source schema with no image of its own; compiling a migration refuses any other.

`remove_field` severs the edges into the field. A lens generated from a schema diff or from two schemas severs an edge into a removed vertex where no contraction through it resolves. Both give a view where they refused before; on every other record the view is unchanged, except that a removed field no longer reappears at the level above when the target schema happens to have an edge for it there. To hoist instead, use `hoist_field`, or `drop_sort`, which contracts as before. A complement taken through a lens that now severs an edge names the earlier lens, and is refused: take it again.

## Composing migrations

[`compose`](https://docs.rs/panproto-mig/latest/panproto_mig/fn.compose.html) and `compose_with_report` take the three schemas, since the composite depends on what each migration does with the edges it does not name.

```text
compose(&m1, &m2)                  // 0.79
compose(&m1, &m2, &s, &t, &u)      // 0.80
```

A composite names every vertex and edge that stays and severs every other edge between vertices the first migration keeps. Where no one migration has the get of the two in sequence, composition returns [`ComposeError::Inexpressible`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeError.html) with a [`ComposeRefusal`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeRefusal.html) that says why; run the two in sequence instead. `ComposeError::EdgeNotInDomain` is removed: nothing returned it.

| Surface | 0.79 | 0.80 |
|---|---|---|
| Python | `compose_migrations(m1, m2)` | `compose_migrations(m1, m2, src_schema, mid_schema, tgt_schema)` |
| C | `pp_mig_compose` chained the maps of any two handles | both handles carry their schemas, which must meet; the result carries the outer two |
| TypeScript | `composeMigrations` chained the maps | refuses schemas that do not meet, and pairs with no composite |
| Swift | `Migration.composed(with:)`, `+`, `pipeline(_:)`, `isComposable(with:)` | compile both and compose the handles |
| Haskell | `composeMigrationsPure`, `(<>)`, `pipeline` | `composeMigrations` on two compiled migrations |

Composing compiled migrations in C and WASM kept neither coercions nor the edges that a migration drops between vertices it keeps. It keeps both now, and refuses field transforms, predicates and expansions.

Composing a path of commits composes between the schemas of its commits, and fails where two steps have no composite.

A hyper-edge map names which hyper-edges correspond and retargets no fan; a fan resolver does. The composite's fan resolver is computed from the two fan resolvers alone, where it was keyed through the hyper-edge maps.

## Chains of lens steps

A chain has the get and the put of its steps in sequence. Its migration is read through the steps: a vertex that a step removes is not paired with one that another step adds, and the data of a dropped edge is nested under added vertices only where a step says so, as `nest_field` does. A chain of `add_sort`, `add_edge` and `drop_edge` steps that relied on nesting being inferred uses `nest_field` instead. A chain whose steps no one migration composes is refused by `ProtolensChain::instantiate` with `LensError::NotSingleStage`, and is a lens of several stages elsewhere.

In Python, `chain.instantiate` returns a `Lens` for every chain that has one, where it refused most chains of two or more steps. `Lens.stage_count` says of how many stages. The complement is one value, and `Complement.to_dict` gives `{"stages": [...]}` for a lens of several stages.

In C and TypeScript, instantiating and composing return such a lens where they refused it. The operations of a lens take it; those of a compiled migration refuse it, in C with `NotSingleStage`. The typed complements of the Swift and Haskell bindings hold the complement of a lens of one stage. The Haskell decoder reports a serialization error when it receives a staged complement.

The name of the step that `remove_field` gives is `remove_sort_<field>`, where it was `drop_sort_<field>`. A complement taken through a chain that removes vertices and adds others names the earlier migration, and is refused: take it again.

A default that a step adds is a field of the parent node. If a later step changes the default's edge or its leaf, or adds a competing edge for the same parent field, both fused and staged instantiation refuse the chain with `LensError::DefaultFieldChanged`. The error names the step that added the default and the step that changed its placement.

## Views that move a node

Put refuses a graph or tree view in which a node has another anchor and a dropped edge ended at the node under its old one. It also refuses a table view that moves a row at either endpoint of a dropped pair when both rows are present. The refusal is `PutDomainError::ResidueEndpointMoved`, the variant with index 14. It names the node or row, the edge, and the restored anchor or table. To replace the element, remove it and add another.

## Inverting

`invert` refuses a migration that severs an edge.

## The put domain

Clause (5) of the [graph put domain](../correctness/lenses.md#L-lenses-4) is one get of the restored source, and clause (6) replays the transforms of each restored node or row by itself, whatever that get does. In 0.79 a get of the restored source that refused, at a survival predicate, a transform, an edge, a contraction or a fan, hid every `DerivedCellEdited` and `TransformNotInvertible`, and `put` returned that refusal as its error. The report now holds each edited derived field beside the one refusal of the get, and since the refusal sorts last, `put` returns the first edited field instead. A tree put runs the next get also on a lens with no transforms and no predicates, so it refuses a view whose restored tree get refuses, for instance with no target edge for a contracted pair. A table put reports every structural violation of a view where it stopped at the first, and locates a refusal at its row or pair.

When get of every source put finds shows another view than the one put was given, put refuses with the new [`PutDomainError::ViewNotReproduced`](https://docs.rs/panproto-inst/latest/panproto_inst/enum.PutDomainError.html#variant.ViewNotReproduced), naming the node and the part that differ, where 0.79 reported `TransformNotInvertible` at them. Code that matched `TransformNotInvertible` to catch this refusal matches `ViewNotReproduced`; `TransformNotInvertible` is now only the refusal of an edit a transform cannot carry back. `PutDomainError` is not `#[non_exhaustive]`, so an exhaustive match on it needs the new arm.

`PutDomainError` gains `CaseBranchSwitched`, which put returns for a node it pulled back through one branch of a case whose restored source selects another without showing the view; a `match` over the error needs an arm for it. `NodeRun` gains `case_choices`. A case transform whose branches are not all the identity is now `Opaque` unless put can read its branch off the view, so `invertible: true` refuses a document whose case reads a field its program rewrites.

`panproto_inst::tree_survival_verdicts` is removed; [`TreeRuns`](https://docs.rs/panproto-inst/latest/panproto_inst/struct.TreeRuns.html) gives the run of each node of a tree, with the fields and value it shows and whether it refused.

## The bindings and the `schema` CLI

The bindings call the same Rust functions, so each change above reaches them. The ones a binding user meets are these.

- **Protocol names.** `sql` resolves to nothing in every binding (`get_builtin_protocol("sql")` in Python, `protocol('sql')` in TypeScript, `ProtocolHandle.builtin("sql")` in Swift); use `postgresql`. The TypeScript `PROTOCOL_CATEGORIES` map now lists canonical hyphenated names (`k8s-crd`, `iso-space`, `msgpack-schema`) and the `edgelist`, `rdf` and `text` categories, matching what `IoRegistry.protocols` reports.
- **Schema documents.** Each front end reads the seven grammar protocols, `openapi`, `asyncapi`, `json-schema`, `k8s-crd`, `cloudformation`, `ansible` and `postgresql`, through [`panproto_io::schema_documents`](https://docs.rs/panproto-io/latest/panproto_io/schema_documents/index.html), which calls the reader the protocol registry names and returns its refusal unchanged. The `bson` protocol reads no schema documents in any front end; a MongoDB `$jsonSchema` document is read by `mongodb`.

| Front end | Grammar protocols |
|---|---|
| `schema` CLI | Read. `compat`, `validate`, `scaffold`, `normalize` and `verify` read a document named by `--protocol` with its reader, in JSON or YAML, and a PostgreSQL script from any file. `--ansible-class` names an Ansible file's class. |
| Python | Read by `parse_schema_document`, `parse_schema_source` and, for `openapi`, `asyncapi` and `json-schema`, `parse_schema_bundle`, which takes `retrieval_uris`. The `ansible_class` keyword names an Ansible file's class. The wheel links the grammars itself through its default `format-preserving` feature; the companion grammar packages are not needed. |
| TypeScript and WASM | Refused in the published module, which leaves the grammars out, with an error that names the reader and the `format-preserving` feature of `panproto-wasm`. A build with that feature reads every grammar protocol but `ansible`, whose class these entry points do not take. |
| C ABI, Swift, Haskell | No schema-document entry point, as in 0.79. A schema written by a grammar reader can be passed as panproto schema JSON. |

- **Instance codecs of the CLI and the Python wheel.** Both now link the tree-sitter grammars, so their `IoRegistry` registers the format-preserving codecs of the `tree-sitter` feature of `panproto-io` where 0.79 registered the JSON, XML and tabular codecs: a document emitted after a parse keeps its layout, and the `k8s-crd` and `ansible` codecs read YAML.
- **Morphism search.** A search a budget stopped raises or returns an error, as described above, instead of returning an unproved morphism.
- **Lens DSL documents** loaded through a binding need the member renames above.
- **Repositories.** Python's `Repository.init` raises `VcsError` on an existing repository.

Apart from composition and lenses of several stages, described above, the C ABI, and so the Swift and Haskell packages, keeps every entry point of 0.79 with the same signature.
