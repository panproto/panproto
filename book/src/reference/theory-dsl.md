# Theory DSL and REPL

This page lists the document forms, the term syntax and the checks of the [`panproto-theory-dsl`](https://docs.rs/panproto-theory-dsl/latest/panproto_theory_dsl/) crate, and the commands of `schema theory repl`.

A **theory** declares sorts, operations and equations. panproto uses generalized algebraic theories, in which a sort can depend on terms [@cartmell1986generalised]. [Schemas as theories](../explanation/schemas-as-theories.md) introduces them, and [Build a protocol](../how-to/build-protocol.md) shows a complete use.

A theory document is a [Nickel](https://nickel-lang.org/), JSON or YAML file. This Nickel document declares directed graphs in which every vertex has an identity edge:

```nickel
{
  id = "dev.example.identity-graph",
  description = "Directed graph with identity edges",
  theory = "IdentityGraph",
  sorts = [ { name = "Vertex" }, { name = "Edge" } ],
  ops = [
    { name = "src", input = "Edge", output = "Vertex" },
    { name = "tgt", input = "Edge", output = "Vertex" },
    { name = "id", input = "Vertex", output = "Edge" },
  ],
  equations = [
    { name = "src-id", lhs = "src(id(v))", rhs = "v" },
    { name = "tgt-id", lhs = "tgt(id(v))", rhs = "v" },
  ],
}
```

`schema theory validate FILE` compiles a document and reports the first error. The [CLI reference](./cli.md) lists the other `schema theory` commands.

## Document forms

Every document has an `id`, a `description` and the fields of one form. The first field in each row identifies the form.

| Fields | Result |
|---|---|
| `theory`, `sorts`, `ops`, `equations`, `directed_equations`, `policies`, `imports`, `extends` | A theory |
| `morphism`, `domain`, `codomain`, `sort_map`, `op_map` | A theory morphism |
| `compose`, with `result`, `bases`, `steps` | A theory built from other theories |
| `protocol`, `schema_theory`, `instance_theory`, `edge_rules` | A protocol |
| `bundle`, `theories`, `compositions`, `morphisms`, `protocols` | All definitions in the lists |
| `class`, `params`, `signatures`, `axioms` | A theory with one sort for each parameter |
| `instance`, `class`, `target`, `bindings` | A morphism from the class theory to the target theory |
| `inductive`, `params`, `constructors` | A theory with one closed sort and one operation for each constructor |

If a document has the fields of two forms, the compiler uses the form that comes first in this table and ignores the other fields. Names of other theories refer to earlier definitions in the same bundle or to the built-in theories, such as `ThGraph` and `ThWType`.

A bundle is compiled in the order theories, compositions, morphisms, protocols, and each list is compiled from first to last. A theory can thus import only theories above it.

### Theories

| Entry | Fields |
|---|---|
| Sort | `name`, optional `params`, `kind` and `closed` (a list of its constructors) |
| Operation | `name`, `output`, and either `input` (one sort) or `inputs` (a list of `name`, `sort`, `implicit`). Without either, the operation is a constant. |
| Equation | `name`, `lhs`, `rhs` |
| Directed equation | `name`, `lhs`, `rhs`, `impl_expr`, optional `inverse`, `source_kind`, `target_kind`, `coercion_class` |
| Policy | `name`, `value_kind`, and `strategy` with the `type` `keep_left`, `keep_right`, `fail` or `custom` |
| Import | `from`, optional `alias` and `expose` |

An import copies the sorts, operations and equations of another theory. With the alias `G`, the imported sort `Edge` is written `G.Edge`, or `Edge` if `expose` lists it. Without an alias, `Edge` is enough. `extends` only records names: the compiler neither looks them up nor copies their declarations.

### Compositions

Each step gives a `left` and a `right` theory and lists `shared_sorts` and `shared_ops`, the names that become one symbol in the result. `identify` lists pairs of symbols with different names that also become one. The `mode` decides about other names that both theories declare: `amalgamate`, the default, makes them one symbol, and `explicit_identity` refuses them. The result of step $i$, counted from zero, is available to later steps under the name `step_i`.

The composite is a [pushout](../explanation/schemas-as-theories.md#composing-theories) of the two theories. Each step checks the following on the theories that it receives:

- the maps from the shared symbols into the two theories are theory morphisms, and so are the maps from the two theories into the result;
- the two routes from each shared symbol into the result agree;
- the result is well typed.

The checks on the maps into the result do not apply to a theory that uses a sort which none of the composed theories declares. The universal property of a pushout concerns every other theory with maps from the two given theories. [`ColimitResult::verify_universal`](https://docs.rs/panproto-gat/latest/panproto_gat/struct.ColimitResult.html#method.verify_universal) tests it against one such theory that you choose.

## Terms

| Form | Example |
|---|---|
| Variable | `v` |
| Operation | `src(id(v))`, and `zero()` for a constant |
| Local definition | `let x = zero() in succ(x)` |
| Case | `case n of zero() => zero() \| succ(m) => m end` |
| Hole | `?` or `?name` |

A constant needs its parentheses, because `zero` alone is a variable. A sort that depends on terms uses the same syntax, for instance `Vec(succ(n))`. [Resource limits](./resource-limits.md) gives the maximum nesting of a term.

## Checks

Compilation tests each theory and morphism in this order:

1. Every sort in a signature is declared, and the two sides of an equation have the same sort.
2. The directed equations terminate under a lexicographic path order, and their critical pairs rejoin. A critical pair is a term that two rules rewrite in different ways.
3. A morphism preserves signatures, and the target theory entails the image of each equation.
4. A directed equation has the coercion class that it declares, `iso` by default. This is tested on sample values, which are bound to the variable `x` in `impl_expr` and `inverse`.

[`compile_with_registry`](https://docs.rs/panproto-theory-dsl/latest/panproto_theory_dsl/compile/fn.compile_with_registry.html) uses your own samples for the last check, and [`compile_unchecked`](https://docs.rs/panproto-theory-dsl/latest/panproto_theory_dsl/compile/fn.compile_unchecked.html) omits it. The samples can refute a declared class but cannot prove it.

## REPL {#repl}

`schema theory repl` starts an interactive session. Each line is a command or a term. One of the loaded theories is active, and terms refer to its operations.

| Command | Behaviour |
|---|---|
| `:load PATH` | Compiles a document and adds its theories and morphisms. If no theory is active, one of the new theories becomes active. Protocols are not kept. |
| `:theories` | Lists the loaded theories and marks the active one. |
| `:use NAME` | Makes a loaded theory active. |
| `:sorts`, `:ops` | List the declarations of the active theory. |
| `:type TERM`, or `TERM` alone | Prints the sort of a term without free variables. |
| `:normalize TERM` | Rewrites the term with the directed equations. The term is not type checked. |
| `:model [DEPTH]` | Lists up to five terms of each sort, built with at most `DEPTH` nested operations. |
| `:instance CLASS in TARGET { a = b; ... }` | Checks a morphism between two loaded theories and stores it as `CLASS_to_TARGET`. Each binding maps a name to a name. |
| `:quit`, `:q` | Ends the session. |

For instance, after you load a document with the inductive sort `Nat`, the line `succ(zero())` prints `succ(zero()) : Nat`, and the line `zero` prints `typecheck: unbound variable: zero`.

`:normalize` stops after a fixed number of steps and prints the term that it reached, without a warning. `:model` warns when deeper terms exist and refuses a depth above its maximum. The numbers are in [Resource limits](./resource-limits.md). The REPL has no comments and no input over several lines. A document that refers to a theory loaded earlier in the session does not compile with `:load`, because `:load` looks only in the document and the built-in theories.

## Errors

[`TheoryDslError`](https://docs.rs/panproto-theory-dsl/latest/panproto_theory_dsl/error/enum.TheoryDslError.html) has these main variants.

| Variant | Cause |
|---|---|
| `Json`, `Yaml`, `NickelEval`, `UnsupportedExtension` | The file cannot be read as a document. |
| `TermParse`, `ExprParse` | A term or an expression does not parse. |
| `TheoryNotFound`, `Duplicate` | A name refers to no theory, or is defined twice in a bundle. |
| `TypeCheck` | A signature or an equation is ill typed. |
| `UnsoundRewriteSystem`, `RewriteSystemCheck` | The directed equations fail check 2, or the check could not finish. |
| `MorphismCheck`, `InstanceBinding` | A morphism is not valid, or an instance binds an unknown name. |
| `ColimitFailed` | A composition step failed. |
| `CoercionLawViolation` | A sample contradicts a declared coercion class. |
