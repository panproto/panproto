# Morphisms, entailment and models

A *theory morphism* is a map from one theory to another that respects sorts, operations and equations. This page says when panproto accepts such a map, what it answers when it cannot decide, and how data that satisfies one theory is carried along a map to another. The definitions of theory, signature and equation are given in [Checking and composing theories](./theories.md).

## Two maps, one accepted

The theory `Text` has one operation, `trim`, and its equation says that trimming twice is the same as trimming once. The theory `List` has one operation, `reverse`, and its equation says that reversing twice changes nothing. A map from `Text` to `List` sends the sort to the sort, and `trim` to an operation of `List` or to a term built from its operations.

```rust
# use std::collections::HashMap;
use panproto_gat::{Equation, GatError, OpAssignment, Operation, Sort, Term, Theory, TheoryMorphism, check_morphism};

let x = || Term::var("x");
let trim = |t: Term| Term::app("trim", vec![t]);
let reverse = |t: Term| Term::app("reverse", vec![t]);
let theory = |sort: &str, op: &str, law: Equation| {
    Theory::new(sort, vec![Sort::simple(sort)], vec![Operation::unary(op, "x", sort, sort)], vec![law])
};
let text = theory("Text", "trim", Equation::new("once", trim(trim(x())), trim(x())));
let list = theory("List", "reverse", Equation::new("undo", reverse(reverse(x())), x()));
let send_trim_to = |image: Term| {
    let sorts = HashMap::from([("Text".into(), "List".into())]);
    let ops = HashMap::from([("trim".into(), OpAssignment::Term(image))]);
    TheoryMorphism::new("F", "Text", "List", sorts, ops)
};

let twice = send_trim_to(reverse(reverse(x())));
assert!(check_morphism(&twice, &text, &list).is_ok());

let once = send_trim_to(reverse(x()));
let refused = check_morphism(&once, &text, &list);
assert!(matches!(refused, Err(GatError::EquationNotPreserved { .. })));
```

The first map sends the equation `once` to $r(r(r(r(x)))) = r(r(x))$, where $r$ is `reverse`. This follows from the equation of `List`. The second sends it to $r(r(x)) = r(x)$, which does not follow.

## What a morphism must preserve

Let $S$ and $T$ be theories and let $F$ send each sort name of $S$ to a sort name, and each operation of $S$ to an operation name or a term. We write $F$ also for its effect on a whole sort expression or term, which replaces every name in it.

<a id="L-theories-7"></a>

**[`check_morphism`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.check_morphism.html) accepts $F$ exactly when these conditions hold, and otherwise reports the first one that fails.** They are checked in this order.

| Condition | Refusals |
|---|---|
| Every sort $s$ of $S$ has an image in $T$ with the same kind and number of parameters, and $F$ sends the sort of each parameter to the sort of the matching one. If $s$ lists its constructors, their images are exactly the constructors listed by $F(s)$ | `MissingSortMapping`, `SortNotFound`, `SortArityMismatch`, `SortKindMismatch`, `SortParamMismatch`, `MorphismClosureMismatch` |
| Every operation of $S$ that is sent to an operation has an image with the same number of inputs, whose input and output sorts are the images of the original ones | `MissingOpMapping`, `OpNotFound`, `OpTypeMismatch`, `MissingSortMapping` |
| Every operation of $S$ that is sent to a term has an image that is well typed in $T$, uses only the operation's own inputs as variables, and has the image of the output sort | `TermAssignmentUnboundVar`, `TermAssignmentIllTyped`, `TermAssignmentSortMismatch`, `MissingSortMapping` |
| For every equation $l = r$ of $S$, the image $F(l) = F(r)$ is shown to hold in $T$ by the test in the next section | `EquationNotPreserved`, `EquationPreservationUnknown` |
| For every directed equation $l \to r$ of $S$, $T$ has the directed equation $F(l) \to F(r)$, up to the names of variables | `DirectedEquationNotPreserved` |

Sorts are compared up to the names of parameters and inputs. Operations are visited in declaration order, so the second and third rows are one pass. The proof follows the function through its passes and shows that each returns an error exactly when its condition fails. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theory-morphisms.md#P-theories-7).

A directed equation must have a matching directed equation in $T$. It is not enough that the two sides are equal in $T$, since a rewrite rule also says which side to compute.

## Three answers for an equation

An equation follows from a theory $T$, or is *entailed* by it, when it holds in every model of $T$. Here each directed equation of $T$ is read as an equation. No procedure decides this for every theory, so `check_morphism` gives one of three answers.

- The equation is preserved. It is one of $T$'s equations up to the names of variables and the order of the sides, or its sides are identical, or a search shows that $T$'s equations make them equal.
- It is not preserved, reported as `EquationNotPreserved`. The search has shown that $T$ does not entail the equation.
- The search stopped without an answer, reported as `EquationPreservationUnknown`. The map is refused in this case too.

The search starts from the two sides of the equation and their subterms, and it joins any two terms that an equation of $T$ makes equal. It may create at most 512 further terms. If it stops without an answer, a second search looks for a *counter-model*. This is a model of $T$ with at most three elements in each sort in which the equation fails. The second search runs only when no sort of $T$ has parameters or a list of constructors, and all the equations involved consist of variables and operations. It takes at most $2^{20}$ steps.

The first two answers are correct for the following reasons. Each step of the search replaces equals by equals, so two joined terms are equal in every model of $T$. If the search ends because no equation applies any more, and none of its terms or equations had to be left out, then the terms it has joined to one side are all the terms that $T$ proves equal to that side, or they form a finite model in which the two sides differ. A counter-model refutes the equation directly.

The third answer does occur. Let $T$ have a constant $c$, unary operations $f$ and $s$, and the equation $f(x) = f(s(x))$. The equation $s^3(f(c)) = s^9(f(c))$ does not follow. The first search creates new terms without end, and the equation holds in every model with at most three elements, so the second search finds nothing.

If you get `EquationPreservationUnknown` and know that the equation follows, you can add it to $T$ as an equation of its own, and it is then found by comparison. You can also call [`check_morphism_within`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.check_morphism_within.html) with a larger budget for the first search. [`decide_equation`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.decide_equation.html) runs the same search for a single equation.

## Carrying models along a morphism

A *model* of a theory gives each sort a set, called its *carrier*, and each operation a function, so that the equations hold. Take the model $M$ of `Text` with the two strings `" a"` and `"a"`, where `trim` sends both to `"a"`. Let $F$ be the accepted map of the example, which sends `trim` to `reverse` applied twice.

A model $N$ of `List` gives a model of `Text`, written $\Delta_F N$ and called the *reduct* of $N$. It has the same set, and its `trim` reverses twice. [`reduct_model`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.reduct_model.html) computes it. Two constructions go the other way.

- [`sigma_model`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.sigma_model.html) builds $\Sigma_F M$, the *free extension*. It starts from the elements of $M$, applies the operations of $T$ to them, and identifies only what $M$ and the equations of $T$ require. In the example `" a"` and `"a"` become one element, because trimming `" a"` gives `"a"` and reversing twice changes nothing. The result has two elements, `"a"` and its reverse.
- [`pi_model`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.pi_model.html) builds $\Pi_F M$, the *right Kan extension*. Its elements are the consistent ways to choose an element of $M$ for each term that can be built from one variable $x$. In the example the terms are $x$ and $r(x)$, up to equality. Since `trim` acts on both as the identity, each must be sent to a string that `trim` leaves alone, and only `"a"` qualifies. The result has one element.

A *homomorphism* between two models of a theory is a function on each carrier that commutes with every operation. We write $\mathrm{Hom}_T(A, B)$ for the set of homomorphisms from $A$ to $B$.

<a id="L-theories-9"></a>

**The two constructions are the left and right adjoints of the reduct.** Let $F : S \to T$ be a theory morphism and $M$ a finite model of $S$. Suppose that neither theory has directed equations or sorts with parameters, and that the equations, and the terms to which $F$ sends operations, are built from variables and operations only.

1. If `sigma_model` returns $\Sigma_F M$, it is a model of $T$, and for every finite model $N$ of $T$ there is a bijection
   $$\mathrm{Hom}_T(\Sigma_F M, N) \cong \mathrm{Hom}_S(M, \Delta_F N).$$
   It sends $h$ to $\Delta_F(h) \circ \eta$, where the *unit* $\eta : M \to \Delta_F \Sigma_F M$ sends each element of $M$ to its copy.
2. Suppose further that every operation of $S$ and $T$ has one input, and that the two sides of each equation contain the same single variable. If `pi_model` returns $\Pi_F M$, it is a model of $T$, and for every finite model $N$ of $T$ there is a bijection
   $$\mathrm{Hom}_T(N, \Pi_F M) \cong \mathrm{Hom}_S(\Delta_F N, M).$$
   It sends $k$ to $\varepsilon \circ \Delta_F(k)$, where the *counit* $\varepsilon : \Delta_F \Pi_F M \to M$ reads off the element chosen for $x$.

These bijections determine both results up to isomorphism. For the first, a homomorphism out of $\Sigma_F M$ is fixed by its values on the copies of $M$'s elements, and any homomorphism from $M$ to $\Delta_F N$ gives such values, because the construction identifies only what holds in $N$ as well. For the second, a theory whose operations all have one input is a category, its models are functors to sets, and the elements of $\Pi_F M$ are those that the Yoneda lemma requires. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/theory-morphisms.md#P-theories-9).

Both functions check the two theories first and return `ModelConstructionUnsupported` for the excluded forms, except for directed equations (see the limits below). They return `ModelBudgetExhausted` when the result does not close within a budget, by default 10,000 elements and 1,000,000 assignments of values to the variables of one equation or the inputs of one operation. An infinite free extension is thus always refused. The same constructions on tables and graphs are described in [Moving data along a schema map](./kan-extensions.md).

## How this is checked

For morphisms, the proof concerns functions in [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). For models, that crate has only the definitions of model, homomorphism and reduct. The proof is about the construction described above, and the tests count the homomorphisms on both sides.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Morphism check](#L-theories-7), sorts and operations | reference model | every assignment between theories with at most two sorts and two operations of at most two inputs and no equations, where the terms are variables and constants; a second list with nested terms and constructors | the same theories, with at most one equation | every change |
| [Morphism check](#L-theories-7), equations | reference model | every assignment from such a theory to itself, where each side has at most one equation between variables and constants | a fixed set of random cases with one to three equations and up to two directed ones, on small terms | every change |
| [Free extension](#L-theories-9) | the construction | two examples: sets to semilattices, and a map to a term; all models with at most two elements in each carrier | a fixed set of random maps between small theories whose operations have at most two inputs, where the result has at most eight elements | every change |
| [Right Kan extension](#L-theories-9) | the construction | two examples: inclusions of a set into a function, and a map to a term; all models with at most two elements in each carrier | the same for operations with one input | every change |

## Limits

- `sigma_model` and `pi_model` ignore directed equations and do not refuse them. The result need not satisfy them. For instance, if $T$ has only the directed equation $f(x) \to x$, the free extension can have an $f$ that swaps two elements. State the rule as an undirected equation if the model must satisfy it.
- Neither function checks that $F$ is a morphism or that $M$ satisfies the equations of $S$. Run `check_morphism` and [`check_model`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.check_model.html) first.
- `check_model` returns `ModelCheckLimitExceeded` when an equation has more than 10,000 assignments of its variables. It also reads only the undirected equations.
- A larger budget for `check_morphism_within` extends the first search only. The bounds of the search for a counter-model are fixed.
