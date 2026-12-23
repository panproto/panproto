# Upgrade

Use this page when you move a project to a newer panproto release. It covers the changes that need new code or change an outcome, newest first. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change.

## From 0.78 to 0.79

This section also applies to 0.78.1. If you come from 0.78.0, read [From 0.78.0 to 0.78.1](#from-0780-to-0781) as well.

### `migrate_model` refuses derived terms

`migrate_model(morphism, model)` used to return a model with no interpretation for an operation that the morphism sends to a derived term. It now returns `GatError::DerivedTermNeedsDomain`. Call `reduct_model`, which takes the domain theory and evaluates the term:

```text
// 0.78: silently drops the operations sent to terms
let reduct = migrate_model(&morphism, &model)?;

// 0.79
let reduct = reduct_model(&morphism, &domain, &model)?;
```

A morphism that only renames operations migrates as before. In Python, pass `migrate_model(morphism, model, domain=theory)`.

### Theory DSL images are `ImageSpec`

`MorphismSpec::op_map` and `InstanceSpec::bindings` now map names to `ImageSpec`, which is a name or a derived term. JSON, YAML, and Nickel documents compile unchanged. Rust code that builds a spec adds `.into()`:

```text
op_map.insert("mul".to_owned(), "add".into());
op_map.insert("twice".to_owned(), ImageSpec::Term { term: "add(x, x)".to_owned() });
```

### New fields and variants

- A `ProjectSchema` struct literal adds `resolved_imports: Vec::new()`.
- A `VerificationReport` struct literal adds `interpretation: Vec::new()`. `verify_model` still checks only equations, and `verify_algebra` first checks that every operation is interpreted, total, and closed in its output carrier. Python's `verify_model` does both.
- `TheoryDslError` gains `InstanceSortBinding` and is `#[non_exhaustive]`, so a `match` outside its crate needs a wildcard arm.
- In Python, `TheoryMorphism.op_map` lists only renames. Operations sent to derived terms are in `term_map`.

### Equation preservation

`check_morphism` now decides whether the codomain entails an equation by equality saturation, with a budget of `EQUATION_DECISION_BUDGET` (512) added terms. It accepts some morphisms that 0.78 refused, for instance when the image follows from a chain of laws or from commutativity. Use `check_morphism_within`, or the `budget` argument in Python, to raise the budget. Two outcomes differ:

- An image that does not type-check in the codomain is refused with `EquationPreservationUnknown`.
- `EquationNotPreserved` now means that the codomain does not entail the image: the search ended without joining the two sides, or found a finite model in which they differ.

`classify_theory_change` reports an undecided inclusion as `incomplete` and counts it as breaking. `ComposeOptions::rewrite_budget` and the budget of `Composition::verify_universal_within` are now this term budget.

## From 0.78.0 to 0.78.1

### Retake complements

Complements taken before 0.78.1 are not supported. Run `get` again under the new version and use the new complement. A `put` through an old complement still returns a source whose `get` shows your view (the PutGet law) on tree, graph, and JSON puts, but putting an unedited view back may not return the original record.

### `put` results

`put` now returns a source only after checking that `get` of it shows the view you supplied, so it can refuse a view that it used to accept. It reports an edit of a field that a default or computation supplies as `DerivedCellEdited`. An edited field held by a child may also be carried back to a different value when a key has several rewrites with inverses. Put a view that was read from JSON with `put_json`. The [0.78.1 changelog entry](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) gives every case.

## From 0.77 to 0.78

Release 0.78 records, with each committed data set, the protocol that its records follow. [Committed data](../explanation/vcs-semantics.md#committed-data) and [Protocol environments](../explanation/vcs-semantics.md#protocol-environments) explain the model.

### Repositories

Do not use a repository that 0.78 or later has written with an earlier release. Earlier releases cannot read its data sets or collect its garbage, and fail with a decoding error without changing anything. They can still read its commits and schemas.

0.78 reads repositories written by earlier releases without conversion, and object IDs do not change. Data in them records no protocol, so [`Repository::decoded_data_at`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.Repository.html#method.decoded_data_at) checks it against the schema alone. A staging index written by an earlier release loses its staged protocol, so stage it again.

### Stage protocols

`Repository::set_protocol`, `ProtocolSources`, `resolve_protocol`, `data_mig::protocol_for_schema`, and the `registered` parameters are gone. Stage a protocol that no registry defines with [`Repository::add_protocol`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.Repository.html#method.add_protocol), and the next commit records it.

Before:

```text
repo.set_protocol(protocol);
```

After:

```rust
use panproto_core::schema::{Protocol, SchemaBuilder};
use panproto_core::vcs::Repository;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("upgrade-078-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let protocol = Protocol {
        name: "notes".into(),
        obj_kinds: vec!["object".into()],
        ..Protocol::default()
    };
    let schema = SchemaBuilder::new(&protocol)
        .vertex("note", "object", None)?
        .build()?;

    let mut repo = Repository::init(&dir)?;
    repo.add_protocol(&protocol)?;
    repo.add(&schema)?;
    repo.commit("notes", "alice")?;
    assert_eq!(
        repo.environment()?.resolve(repo.store(), "notes")?,
        protocol
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
```

Staging data under an unknown protocol name now fails with `VcsError::UnknownProtocol`.

### Merge, replay, and amend

- Branches that give one protocol name two meanings do not merge. `merge`, `cherry_pick`, and `rebase` return `VcsError::ProtocolConflicts`. Stage one branch's protocol on the other and retry.
- They return `VcsError::DataMigrationFailed` if data carried to the merged schema is not valid for it.
- `amend` refuses the same stages that `commit` refuses, with `VcsError::ValidationPending` or `VcsError::ValidationFailed`.

### Reading JSON

[`parse_json`](https://docs.rs/panproto-inst/latest/panproto_inst/parse/fn.parse_json.html) now keeps everything it reads:

| Input | 0.77 | 0.78 |
|---|---|---|
| A nonempty array at a vertex with no item edge | Read as an empty list | Kept as the vertex's value |
| A `$type` member that is not a string | Dropped | Kept as an attribute |
| An empty object at a list vertex | Written back as an empty array | Refused with `ParseError::ExpectedArray` |

### Rust types

| 0.77 | 0.78 |
|---|---|
| `CommitObject::protocol_id` | `CommitObject::environment_id`, an `Object::ProtocolEnvironment` |
| `CommitObjectBuilder::protocol_id(id)` | `CommitObjectBuilder::environment_id(Some(id))` |
| `Index::staged_protocol` | `Index::staged_protocols`, a `ProtocolEnvironment` |
| `DataSetObject` with four fields | A fifth field, `protocol_id` |
| `migrate_forward(store, data, src, tgt, protocol)` | `migrate_forward(store, data, src, tgt)`, each end a `Fibre` |
| `migrate_backward(store, data, complement, src, tgt, protocol)` | `migrate_backward(store, data, complement, src, tgt)`, each end a `Fibre` |
| `lift_commit_data` returns a pair | Takes a `LiftTarget` and returns `LiftedData` |
| `verify_square` takes five arguments | Takes a `TransportedData` and two `Fibre`s |
| `cherry_pick`, `cherry_pick_with_options`, `rebase` take `registered` | They do not |

`Index::has_staged` is no longer `const`.

### Python

`Repository.add` stages the protocol a schema was built under. `index()` reports `staged_protocols`, a mapping from names to object IDs, and each mapping from `data_at` has a `protocol_id`. A schema read from JSON carries only its protocol's name, so stage the protocol with `Repository.add_protocol`. Staging refuses a record that has a constraint sort with no meaning; give `Protocol.from_theories` the meanings in `constraint_semantics`.
