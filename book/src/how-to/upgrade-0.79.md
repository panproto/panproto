# Upgrade from 0.78 to 0.79

Release 0.79 makes the theory engine reachable from Python, fixes three places where a theory operation silently lost information, and decides equation preservation by a bounded search. The [changelog](https://github.com/panproto/panproto/blob/main/CHANGELOG.md) lists every change; the ones below need a change in calling code or change an outcome.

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

## Equation preservation is decided by saturation

`check_morphism` decides an equation image that no codomain equation states with `decide_equation`: it saturates an e-graph of the image's two sides under every law of the codomain, each law applied only at its variables' sorts and the directed equations first read as rewrite rules, adding at most `EQUATION_DECISION_BUDGET` (512) distinct terms to the image's own. A chain of directed rewrites a few hundred steps long is still joined; a theory whose derivations need more passes a larger budget to `check_morphism_within` (in Python, `check_morphism(..., budget=...)`). The search is bounded in memory where rewriting in both orientations was not, and it accepts more: an image joined through ground instances (`h(c()) = k(c())` from `h(c()) = c()` and `k(c()) = c()`), through a chain of laws, or through a commuted side (`mul(x, inv(x)) = e()` from `mul(inv(x), x) = e()` and commutativity). Two outcomes move:

- An image that does not typecheck in the codomain, the sorts of its variables read from the argument positions they fill (a side that is a variable taking the other side's sort), is refused with `EquationPreservationUnknown`, not `EquationNotPreserved`.
- `EquationNotPreserved` means the codomain does not entail the image: the saturation ended without joining the sides, or a finite model of the codomain in which they differ was found, by completing the saturation or by the counter-model search (carriers of at most 3 elements, at most 1048576 steps). Rewriting in both orientations reported it for images the codomain entails, so a morphism refused before may now be accepted. An image whose search grows past the budget is `EquationPreservationUnknown`, and so is one whose codomain has a law the search cannot use (with a `case`, a `let`, or a variable whose sort cannot be read).

`classify_theory_change` reports an undecided client inclusion as `incomplete`, and the verdict counts it as breaking. `ComposeOptions::rewrite_budget` and the budget of `Composition::verify_universal_within` are this budget rather than a count of rewrite steps.

## `VerificationReport` has `interpretation`

`VerificationReport` carries the `InterpretationDefect`s `verify_algebra` finds, empty from `verify_model`, so a report written as a struct literal adds `interpretation: Vec::new()`. `verify_model` keeps checking equations only; call `verify_algebra` to check that every operation is interpreted, total on its input carriers and closed in its output carrier first. Python's `verify_model` does both.

## `TheoryDslError` is non-exhaustive

`TheoryDslError` gains `InstanceSortBinding`, for an instance that binds a sort to a term, and is `#[non_exhaustive]`, so later kinds of error are not breaking. A `match` on it outside `panproto-theory-dsl` adds a wildcard arm:

```text
match error {
    TheoryDslError::MorphismCheck { morphism, message } => report(morphism, message),
    other => report_any(other),
}
```
