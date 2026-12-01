# Upgrade from 0.78 to 0.79

Release 0.79 makes the theory engine reachable from Python and fixes three places where a theory operation silently lost information. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change; the four below need a change in calling code.

## `migrate_model` refuses derived terms

`migrate_model(morphism, model)` returned a model with no interpretation for any operation the morphism sends to a derived term. It now returns `GatError::DerivedTermNeedsDomain` naming the operation, because evaluating the term needs the operation's parameter order, which only the domain theory declares. Call `reduct_model`, which takes the domain theory and evaluates the term:

```text
// 0.78: silently drops the operations sent to terms
let reduct = migrate_model(&morphism, &model)?;

// 0.79
let reduct = reduct_model(&morphism, &domain, &model)?;
```

A morphism that only renames operations migrates as before. In Python, `migrate_model(morphism, model, domain=theory)` is `reduct_model`.

## Theory-DSL morphism and instance images are `ImageSpec`

`MorphismSpec::op_map` and `InstanceSpec::bindings` map names to `ImageSpec`, a name or a derived term, where they mapped names to `String`. Documents read from JSON, YAML or Nickel compile unchanged; Rust code that builds a spec wraps each name with `.into()`:

```text
// 0.78
op_map.insert("mul".to_owned(), "add".to_owned());

// 0.79
op_map.insert("mul".to_owned(), "add".into());
op_map.insert("twice".to_owned(), ImageSpec::Term { term: "add(x, x)".to_owned() });
```

## `ProjectSchema` records its resolved imports

`ProjectSchema` has a `resolved_imports` field, the imports the build resolved, so a `ProjectSchema` written as a struct literal adds `resolved_imports: Vec::new()`. `ProjectBuilder::set_resolve_rules` replaces the built-in import-resolution rules.

## Python `TheoryMorphism.op_map` lists renames only

`op_map` listed every operation's image, rendering a derived term as text beside the renamed operations, so a term and an operation name could not be told apart. It now lists the renamed operations, and `term_map` the operations sent to derived terms.
