# Generalized Algebraic Theories

A GAT $\mathbb{T} = (\mathcal{S}, \mathcal{O}, \mathcal{E})$ generalizes multi-sorted equational logic with dependent sorts. Each sort $S \in \mathcal{S}$ may depend on terms of other sorts; operations $o \in \mathcal{O}$ are term constructors with typed parameters; equations $e \in \mathcal{E}$ assert judgemental equalities between terms.

panproto uses GATs as the foundation for protocol definitions. A protocol's schema theory is a GAT; a schema is a model of that theory.

## Creating a theory

```python
import panproto

theory = panproto.create_theory({
    "name": "Monoid",
    "extends": [],
    "sorts": [
        {"name": "Carrier", "params": [], "kind": "Structural"},
    ],
    "ops": [
        {"name": "mul", "params": [
            {"name": "a", "sort": "Carrier"},
            {"name": "b", "sort": "Carrier"},
        ], "output_sort": "Carrier"},
        {"name": "unit", "params": [], "output_sort": "Carrier"},
    ],
    "eqs": [],
    "directed_eqs": [],
    "policies": [],
})
print(theory)   # Theory("Monoid", sorts=1, ops=2, eqs=0)
```

## Colimits

The colimit (pushout) of theories $\mathbb{T}_1$ and $\mathbb{T}_2$ over a shared sub-theory $\mathbb{T}_0$ is:

$$\mathbb{T}_1 +_{\mathbb{T}_0} \mathbb{T}_2$$

This combines the sorts, operations, and equations of both theories, identifying the shared structure. `colimit_theories` computes it by name:

```python
result = panproto.colimit_theories(t1, t2, shared)
```

## Composing a diagram

`compose` computes the colimit of any diagram of theories: labeled nodes related by theory morphisms. Sharing is decided by what the morphisms relate, not by spelling, unless `mode="amalgamate"` asks for same-name symbols to be identified as well.

```python
diagram = panproto.TheoryDiagram.span(
    ("base", base),
    ("left", left),
    ("right", right),
    i1,  # TheoryMorphism base -> left
    i2,  # TheoryMorphism base -> right
)
composition = panproto.compose(diagram, result_name="Both")

composition.theory                      # the colimit
composition.inclusion("left")           # left -> Both
composition.provenance.image("op", "left", "mul")
composition.provenance.members("sort", "M")   # [("base", "M"), ("left", "M"), ...]
composition.report.status               # "passed", "failed", or "incomplete"
```

`TheoryDiagram(nodes, edges)` builds any diagram from a mapping of labels to theories and `(source, target, morphism)` edges; `TheoryDiagram.by_name`, `discrete`, and `parallel` build spans whose legs are the identity on names, coproducts, and coequalizers.

In explicit-identity mode two same-name symbols the morphisms do not relate are a clash: `clash="reject"` refuses the composition and `clash="freshen"` renames them apart, recording each renaming in `report.freshened`. A refused composition raises `CompositionError`, whose `kind` names the obstruction and whose `detail` carries its fields, so a name clash reports every clashing class with the node each member comes from:

```python
try:
    panproto.compose(panproto.TheoryDiagram.discrete({"a": a, "b": b}), result_name="R")
except panproto.CompositionError as e:
    e.kind     # "name_clash"
    e.detail   # {"kind": "sort", "name": "M", "classes": [[{"node": "a", "name": "M"}], ...]}
```

`Composition.verify_universal(diagram, target, legs)` checks that another cocone factors through the composition and returns the mediating morphism with its report.

## Loading from a DSL document

`Theory` accepts theory-DSL documents in Nickel, JSON, or YAML and compiles them to a `Theory`:

```python
import panproto

# From source text:
theory = panproto.Theory.from_nickel(open("monoid.ncl").read())
theory = panproto.Theory.from_yaml(yaml_source)
theory = panproto.Theory.from_json(json_source)

# Or from a file path (dispatches on extension):
theory = panproto.Theory.from_path("theories/monoid.ncl")
```

`from_nickel`, `from_yaml`, `from_json`, and `from_path` accept the `theory`, `class`, and `inductive` body variants, the three that collapse to a single `Theory`. Multi-body documents (`morphism`, `composition`, `protocol`, `bundle`) raise; use the `panproto-theory-dsl` Rust crate for those.

For incremental authoring, use `TheoryBuilder` (chainable `.sort()` / `.op()` / `.eq()` mirrors the Rust `class!` macro).

## Round-trip through the flat shape

Independent of the DSL loaders, `Theory` exposes a flat `panproto_gat::Theory` round-trip through JSON and YAML:

```python
emitted = theory.to_json()
recovered = panproto.Theory.from_dict_json(emitted)
assert recovered.to_dict() == theory.to_dict()

# YAML pair, same shape:
recovered = panproto.Theory.from_dict_yaml(theory.to_yaml())
```

The flat shape is the supported round-trip surface; the DSL surfaces above are one-way compile paths.

## Morphism checking

A theory morphism $f: \mathbb{T}_1 \to \mathbb{T}_2$ maps sorts to sorts and each operation to an operation or to a derived term, preserving all equations. A derived term's free variables are the operation's parameter names:

```python
swap = panproto.TheoryMorphism(
    "swap", "Monoid", "Monoid",
    sort_map={"M": "M"},
    op_map={"unit": "unit"},
    term_map={"mul": "mul(b, a)"},
)
panproto.check_morphism(swap, monoid, monoid)
witnesses = panproto.check_morphism_with_witnesses(swap, monoid, monoid)
```

`check_morphism` raises `MorphismError` when a condition fails; `kind` names the failure and `detail` its fields. An equation image the codomain does not entail is `"equation_not_preserved"`, and one whose entailment the bounded search of the codomain's laws leaves open is `"equation_preservation_unknown"`, so the call returns only when every equation is shown preserved. The search of each image may add `budget` distinct terms to those of the image (by default `EQUATION_DECISION_BUDGET`, 512), which bounds its memory and time whatever the codomain's laws.

`decide_equation(theory, lhs, rhs, budget=EQUATION_DECISION_BUDGET)` is the same decision for one equation, with three answers: `"derivable"` when the laws derive it, `"not_derivable"` when the search shows the theory does not entail it or finds a finite model of the theory in which it fails, and `"unknown"` when it cannot tell within the budget, which says nothing about whether the equation holds. With `monoid` carrying associativity and the two unit laws:

```python
panproto.decide_equation(monoid, "mul(unit(), mul(a, unit()))", "a")  # "derivable"
panproto.decide_equation(monoid, "mul(a, b)", "mul(b, a)")  # "not_derivable"
```

 `check_morphism_with_witnesses` returns one `EqWitness` per domain equation: an axiom of the codomain, a chain of rewrites, or a step the checker trusts (`kind == "runtime_checked"`); `is_certified` is true when no step is trusted.

`TheoryMorphism.identity`, `compose`, and `apply_to_term` give the identity, composition, and action on terms.

## Rewriting

A theory's directed equations are rewrite rules. `TheoryBuilder.directed_eq(name, lhs, rhs, impl_expr)` declares one; `normalize_term` and `normalize_with_witness` rewrite a term to normal form, and `validate_rewrite_system` reports local confluence (critical pairs) and termination (a lexicographic path order with the declaration order as precedence):

```python
normal_form, exhausted = panproto.normalize_term(theory, "add(succ(zero()), zero())")
report = panproto.validate_rewrite_system(theory)
report.is_sound, report.critical_pairs, report.termination_violations
```

## Models

A model $M$ of a theory $\mathbb{T}$ interprets each sort as a carrier set and each operation as a function on those sets. A `Model` is given by its carriers and its operations, each a callable or a finite table keyed by argument tuples; values are `bool`, `int`, `str`, `None`, lists, dicts with string keys, and `Constructor(tag, args)`:

```python
z3 = panproto.Model(
    "Monoid",
    carriers={"M": [0, 1, 2]},
    ops={"mul": lambda a, b: (a + b) % 3, "unit": {(): 0}},
)
result = panproto.verify_model(z3, monoid)
result.status        # "passed", "failed", or "incomplete"
result.violations    # each with the equation, the assignment, and both sides' values
```

`verify_model` first checks that the model is an algebra: every sort has a carrier, and every operation is interpreted, defined on every tuple of its input carriers, and returns a value of its output carrier. Each failure is an `InterpretationDefect` in `result.interpretation` (`kind` is `"missing_carrier"`, `"missing_operation"`, `"undefined"` or `"outside_carrier"`), the result is `"failed"`, and the equations are not checked. An operation or equation whose arguments range over more tuples than `max_assignments` makes the result `"incomplete"`, never `"passed"`. `check_model` returns violation descriptions and raises when the check does not complete.

The free (initial) model is the universal model generated by all closed terms up to the equations:

```python
model = panproto.free_model(theory, max_depth=3)
violations = panproto.check_model(model, theory)
```

## Model migration

Given a morphism $f: \mathbb{T}_1 \to \mathbb{T}_2$, the reduct $\Delta_f: \mathbf{Mod}(\mathbb{T}_2) \to \mathbf{Mod}(\mathbb{T}_1)$ reindexes a model's carrier sets and operations, evaluating the derived term an operation is sent to with the operation's parameters (declared by the domain theory) bound to its arguments:

```python
reduct = panproto.reduct_model(morphism, domain_theory, model)
migrated = panproto.migrate_model(morphism, model, domain=domain_theory)  # the same
```

Without `domain`, `migrate_model` raises `ModelError` with `kind == "derived_term_needs_domain"` for a morphism that sends an operation to a term.

The reduct has a left adjoint $\Sigma_f$, the free extension, and, when every operation of both theories is unary, a right adjoint $\Pi_f$:

```python
free = panproto.sigma_model(morphism, domain_theory, codomain_theory, model)
free.model                # a model of the codomain, elements as Constructor values
free.unit                 # per domain sort, each element paired with its image
right = panproto.pi_model(morphism, domain_theory, codomain_theory, model)
```

Both saturate to a fixed point and raise `ModelError` (`"model_budget_exhausted"`) rather than return a truncated model, for instance for the free extension of a set along the theory of a successor; `"model_construction_unsupported"` names the sort with parameters, equation, or operation they do not apply to.

## Identity and change classification

`hash_theory_content` identifies a theory by its content, ignoring declaration order, the names of bound variables, the orientation of equations, and labels such as the theory's and its equations' names; `hash_theory` is the address of its bytes.

```python
panproto.hash_theory_content(theory)   # hex
report = panproto.classify_theory_change(old, new)
report.classification   # "fully-compatible", "backward-compatible", or "breaking"
report.clients          # does old include into new (clients keep working)?
report.models           # does new include into old (models stay models)?
report.changes          # per declaration, with breaks_clients and breaks_models
```
