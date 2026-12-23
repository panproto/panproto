# Checking and composing theories

panproto describes each schema language by theories, and it builds the larger theories out of small ones. This page says when a theory is accepted, which declarations are treated as the same when theories are composed, and when composition refuses. [Schemas, protocols and theories](../explanation/schemas-as-theories.md#composing-theories) introduces the idea.

## Two theories that share a sort

A *theory* lists sorts, which are names for sets, and operations, which are names for functions between them. It may also list equations and directed equations (rewrite rules). Below, `graph` has vertices, edges and the two ends of an edge. The theory `rules` has its own sort `Vertex` and, for each vertex `v`, a sort `Constraint(v)`. The third theory, `shared`, says that `Vertex` is meant to be one sort in both.

```rust
use panproto_gat::{
    CheckStatus, ClashPolicy, ComposeOptions, CompositionError, CompositionMode, Operation, Sort,
    SortParam, Theory, TheoryDiagram, compose,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let ends = ["src", "tgt"].map(|end| Operation::unary(end, "e", "Edge", "Vertex"));
let sorts = ["Vertex", "Edge"].map(Sort::simple);
let graph = Theory::new("Graph", sorts.into(), ends.into(), vec![]);
let constraint = Sort::dependent("Constraint", vec![SortParam::new("v", "Vertex")]);
let rules = Theory::new("Rules", vec![Sort::simple("Vertex"), constraint], vec![], vec![]);
let shared = Theory::new("Shared", vec![Sort::simple("Vertex")], vec![], vec![]);

let options = ComposeOptions {
    mode: CompositionMode::ExplicitIdentity,
    clash: ClashPolicy::Reject,
    result_name: "Schema".into(),
    rewrite_budget: 512,
};
let nodes = vec![("graph", graph.clone()), ("rules", rules.clone())];
let span = TheoryDiagram::by_name(("shared", shared), ("graph", graph), ("rules", rules))?;
let result = compose(&span, &options)?;
let sorts: Vec<&str> = result.theory.sorts.iter().map(|sort| &*sort.name).collect();
assert_eq!(sorts, ["Constraint", "Edge", "Vertex"]);
assert_eq!(result.report.status, CheckStatus::Passed);

let unrelated = compose(&TheoryDiagram::discrete(nodes), &options);
assert!(matches!(unrelated, Err(CompositionError::NameClash { .. })));
# Ok(()) }
```

The second call leaves out `shared`. Nothing then says that the two sorts called `Vertex` are one, and with these options `compose` returns an error.

## Well-formed theories

The *signature* of a theory is its sorts and operations. A sort may have *parameters*, such as `v : Vertex` in `Constraint(v : Vertex)`. Parameters and operation inputs are bound from left to right, so each may use the ones before it.

<a id="L-theories-1"></a>

**Signature checking accepts a theory exactly when it is well formed.** [`typecheck_signature`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.typecheck_signature.html) returns `Ok(())` if and only if every condition in this table holds.

| Condition | Defect reported |
|---|---|
| No two sorts share a name. The same holds among operations, equations, directed equations and conflict policies | `DuplicateSymbol` |
| No sort repeats a parameter name, and no operation repeats an input name | `DuplicateBinder` |
| Every sort that is used is declared, and no sort depends on itself through the sorts of its parameters | `UndeclaredSort` |
| A sort applied to arguments has one argument for each parameter | `SortArity` |
| Every variable in an argument is bound earlier | `UnboundParamVar` |
| Every argument has the sort that its parameter requires | `ParamIllTyped` |

A sort with parameters may also be written without any arguments, and the check accepts this form. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-1).

<a id="L-theories-2"></a>

**The check reports every defect once, in a fixed order.** Duplicate names come first, by kind and then by name. The defects of sorts and of operations follow, each in declaration order. An unknown sort or a wrong number of arguments ends the check of that one expression, since its arguments cannot be typed. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-2).

[`typecheck_theory`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.typecheck_theory.html) checks the signature and then the undirected equations. It also requires that the value of each implicit input can be inferred, and that every other operation into a sort with listed constructors is defined by an equation.

## What composition identifies

A *diagram* has theories as its nodes, each with a label. Its edges are [maps of theories](./theory-morphisms.md) between nodes. In the example there are two edges, from `shared` to each of the others. [`compose`](https://docs.rs/panproto-gat/latest/panproto_gat/compose/fn.compose.html) returns a theory $R$ and, for each node, a map into $R$ called its *inclusion*:

$$
\begin{CD}
\mathsf{Shared} @>>> \mathsf{Rules} \\
@VVV @VVV \\
\mathsf{Graph} @>>> R
\end{CD}
$$

We write $n.a$ for the sort or operation $a$ of node $n$. Let $\sim$ be the smallest equivalence relation that contains these pairs, which always relate a sort to a sort or an operation to an operation.

- $n.a \sim m.b$ if an edge from $n$ to $m$ sends $a$ to $b$.
- $n.a \sim m.a$ if $n$ uses the sort name $a$ without declaring it and $m$ declares it. If no node declares $a$, all uses of it are related, and $a$ is called a *free name* of the result.
- $n.a \sim m.a$ for any two nodes, in the mode `Amalgamate` only.

The mode `ExplicitIdentity` omits the last rule.

<a id="L-theories-4"></a>

**Composition identifies what the diagram relates and nothing else.** If `compose` returns a result, then the following hold.

1. Two sorts, or two operations, have the same image in $R$ exactly when $\sim$ relates them.
2. $R$ declares one sort for each class of $\sim$ that has a declared member, and one operation for each class of operations.
3. Each inclusion is a map of theories. For every edge from $n$ to $m$, the edge followed by the inclusion of $m$ equals the inclusion of $n$, so the square above commutes. An edge may send an operation to a term built from other operations. The two sides are then equal by an equation that `compose` adds to $R$.
4. The result records one image for every sort, operation, equation, directed equation and policy of every node. Equations that differ only in the names of their variables or in the order of their two sides become one equation. A directed equation keeps its direction.

The function forms the classes of $\sim$ and refuses if the members of a class have different signatures. All members can thus be replaced by one declaration, and the inclusions send each member to it. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-4).

<a id="L-theories-6"></a>

The classes are computed with a union-find structure, which gives the classes of the smallest equivalence relation whatever the order of the pairs, and represents each class by its least member. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-6).

This law does not say that $R$ is the most general theory that completes the square. That property, the *universal property* of a colimit, is not proved in general. [`Composition::verify_universal`](https://docs.rs/panproto-gat/latest/panproto_gat/compose/struct.Composition.html#method.verify_universal) checks it for one alternative theory and its maps, which you supply.

## Names in the result

<a id="L-theories-3"></a>

**Under the default policy of `compose`, a class takes the most frequent name among its members.** Ties go to the name that is least in byte order. In the mode `Amalgamate` two classes of sorts, or of operations, never want the same name. In the mode `ExplicitIdentity` they can, and the clash policy then decides:

- `Reject` returns `NameClash`. Every class in a returned result has its most frequent name.
- `Freshen` puts the least node label in front of the name, as in `graph.Vertex`. If names still collide, it appends `#1`, `#2` and so on. The final names differ from each other, and the report lists every class that was renamed.

Freshening ends because two classes that receive different suffixes never collide again. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-3).

The functions `colimit`, `pushout_by_name` and `colimit_by_name` use `Amalgamate` and prefer the name that the first theory gives to a class, and then the name that the second gives.

## What a result guarantees

<a id="L-theories-5"></a>

**A returned theory is well typed.** Suppose `compose` returns $R$. If the result has no free names, $R$ is well formed. Otherwise, its only defects are uses of the free names. Every equation and directed equation of $R$ is well typed, and $R$ passes the other checks of `typecheck_theory`. Its declarations are sorted by name. This holds because `compose` runs these checks on $R$ and refuses if one fails. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-5).

`compose` returns the first of these refusals that applies.

| Order | Refusal | Cause |
|---|---|---|
| 1 | `InvalidNodeLabel`, `DuplicateNodeLabel`, `UnknownNodeLabel` | A label is empty, contains `.` or `#`, is used twice, or belongs to no node |
| 2 | `InvalidNode` | A node is ill formed, apart from uses of undeclared sorts |
| 3 | `InvalidLeg` | An edge is not a map of theories |
| 4 | `NameClash` | In `ExplicitIdentity`, a sort name that one node uses without declaring is declared in several unrelated classes |
| 5 | `SortSignatureMismatch`, `OpSignatureMismatch`, `QuotientNotRepresentable`, `NameConflict` | Members of one class have different signatures |
| 6 | `NameClash` | Two classes of sorts or operations want one name, under `Reject` |
| 7 | `IllTypedTransport` | An equation is ill typed after translation into $R$ |
| 8 | `NameConflict`, `NameClash` | Equations, directed equations or policies with one name have different content |
| 9 | `IllTypedResult` | $R$ fails a remaining check |

## Replaying a recipe

A *recipe* ([`CompositionSpec`](https://docs.rs/panproto-gat/latest/panproto_gat/composition/struct.CompositionSpec.html)) stores how a theory was composed. Each step looks up a theory by name, composes two theories over listed shared names, or composes a stored diagram.

<a id="L-theories-8"></a>

**Replaying a recipe runs its steps in order.** `recompose` takes a recipe and a registry of theories. Each step reads theories from the registry, from the results of earlier steps or, in a diagram step, from theories stored in the step itself, which come first. A composing step uses its stored mode, clash policy and budget. A step that lists shared names always uses `Reject` and a budget of 512. The last step's theory is returned under the recipe's name. The first step that cannot be replayed ends the call with its error, and an empty recipe is refused. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-8).

## The built-in theories

Each built-in protocol registers a theory of its schemas and a theory of its instances. The instance theory describes data stored as trees, graphs, tables or flat records.

<a id="L-keys-and-registration-5"></a>
<a id="L-keys-and-registration-7"></a>

**The built-in theories compose, and their composition is deterministic.** Each instance theory uses only what it declares. For each registration group, composing its schema theory with its instance theory over their shared sorts and operations passes every check in the report. The canonical bytes of a theory do not depend on the order in which it lists its declarations, and those of a composition do not depend on the order of a hash map. Their digests are computed from these bytes. The first two claims concern a fixed list of theories and are established by [running the checks](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-keys-and-registration-5). The other two hold because the [canonical form](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-keys-and-registration-7) sorts whatever has no order of its own.

<a id="L-keys-and-registration-6"></a>

**Every built-in protocol carries recipes that rebuild its two theories.** Replaying a recipe against the registry that the protocol fills, starting from an empty one, gives a theory with the same canonical bytes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-keys-and-registration-6).

## Content hash

[`hash_theory_content`](https://docs.rs/panproto-vcs/latest/panproto_vcs/hash/fn.hash_theory_content.html) identifies a theory by what it says. Renaming the variable `e` in `src(e : Edge)` leaves the hash as it is, and renaming the operation `src` changes it.

<a id="L-theories-10"></a>

**Two theories have the same content hash exactly when they have the same content.** The law holds for theories that serialize and in which each sort without arguments is written as a plain name, as `SortExpr::app` writes it. It assumes that BLAKE3 does not collide on them. Two theories have the *same content* when they agree up to these changes:

- the order and repetition of declarations and of parent theories;
- the names of variables, and the name of the theory and of its equations and holes;
- the order of the two sides of an undirected equation;
- the order of the constructors of a sort, and of case branches for different constructors.

The function first rewrites a theory to a standard form that removes these differences, and then hashes its canonical bytes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theories.md#P-theories-10). The object store uses a different function, `hash_theory`, which hashes the serialized theory as it stands.

## How this is checked

The proofs concern the functions in [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). A *small signature* has at most two sorts and two operations with at most two inputs each, where one sort may depend on the other.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Well formed](#L-theories-1), [defects](#L-theories-2) | reference model | all small signatures with at most one equation, and ill-formed ones with one operation | the same signatures | every change |
| [Identification](#L-theories-4), [names](#L-theories-3) | reference model | two theories over a shared one, each a small signature with at most one operation, under every mode and policy; all pairs from a fixed list of member signatures | small signatures | random cases on every change; every case on changes to `panproto-gat` |
| [Typed result](#L-theories-5) | reference model | all unrelated pairs of small signatures with at most one equation | small signatures | random cases on every change; every case daily and before a release |
| [Classes](#L-theories-6) | reference model | up to three pairs on up to four elements | up to five pairs on up to six elements | every change |
| [Replay](#L-theories-8) | reference model | recipes of one step over pairs of small signatures with at most one operation | the same recipes over small signatures | every change |
| [Built-in theories compose](#L-keys-and-registration-5) | checked by running it | every registered theory and recipe | the same recipes | every change |
| [Canonical bytes](#L-keys-and-registration-7) | argued, not proved | three theories, one of which uses every kind of declaration; also production with itself in separate processes | the same theories, renamed and reordered | every change |
| [Recipes of protocols](#L-keys-and-registration-6) | follows from replay | both recipes of every built-in protocol | the same recipes | every change |
| [Content hash](#L-theories-10) | reference model | all pairs of 640 theories, which are 128 contents written in five ways | no | every change |

## Limits

- `compose` compares signatures as they are written. If two operations have signatures that agree only because of an equation, it refuses with `QuotientNotRepresentable`.
- `SortExpr::App` with an empty argument list equals the plain name in Rust but is hashed and encoded differently. Two equal theories can thus have different content hashes and different canonical bytes. Build sort expressions with `SortExpr::app`, or call `normalize`.
- The naming rule of `colimit` and its two variants is not among the compared cases.
- Replay looks up building blocks by name. If a registry already holds another theory under such a name, some registration functions keep it, and the recipe then builds a different theory.
