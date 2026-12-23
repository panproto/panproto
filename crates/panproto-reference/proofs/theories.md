# Theories: proofs

These are the proofs for [Checking and composing theories](https://panproto.dev/book/correctness/theories.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

[Theory morphisms: proofs](theory-morphisms.md) uses the definitions below too. The proofs concern signature checking, the naming and identification of classes, replay and content. No proof here shows that `compose` has the universal property of a colimit in general; [L-theories-4](#P-theories-4) says what is shown.

A *theory* has sorts, operations, equations, directed equations and conflict policies. A sort has a name, a telescope of parameters $(p_1 : P_1, \ldots, p_n : P_n)$, a kind, and either no constructor list (an open sort) or a list of constructor names (a closed sort). An operation has a name, a telescope of inputs $(x_1 : S_1, \ldots, x_n : S_n)$, each marked explicit or implicit, and an output sort $S$. A *sort expression* is a sort name $s$, or a sort applied to argument terms $s(t_1, \ldots, t_k)$; its *head* is $s$. In name-free comparisons (the class checks of a composition and the checks of a morphism) $s()$ and $s$ are one sort expression; signature checking reads $s()$ as an application with no arguments, so $s()$ of a sort with parameters is a `SortArity` defect. A *term* is a variable, an application $o(t_1, \ldots, t_k)$ of an operation name, a hole, a local binding $\mathsf{let}\ x = t\ \mathsf{in}\ u$, or a case analysis whose branches bind one name per input of their constructor. A *telescope*'s binders are the names $p_i$ (or $x_i$); the binders before position $i$ are the *context* of position $i$.

Several blocks compare sort expressions through their *name-free forms*. Given a list of binder names $\beta$, the name-free form $`\mathrm{nf}_\beta(t)`$ of a term $`t`$ replaces each variable $`x`$ by the position of the last occurrence of $`x`$ in $`\beta`$, or by the marker $`\mathrm{free}(x)`$ when $`\beta`$ does not contain $`x`$; it erases the names a local binding or a case branch binds, extending $`\beta`$ by them inside their scope; and it keeps operation names, holes and the shape of the term. The name-free form of a sort expression applies $`\mathrm{nf}_\beta`$ to each argument and keeps the head. Two sort expressions read under $\beta$ and $\beta'$ are *equal up to binder names* when their name-free forms under $\beta$ and $\beta'$ are equal. Inside a composition the same forms are taken with every sort and operation name replaced by its class (L-theories-4); a variable's position is read as above.

Equations are compared through the *joint name-free form* of their two sides: the free variables of $l$ and then of $r$ are listed in order of first occurrence, a binder's own occurrences in its scope left out, and both sides are put in name-free form under that one list. Two equations $l = r$ and $l' = r'$ are *alpha-equivalent* when their joint name-free forms are equal, that is when one bijective renaming of free variables, applied to both sides at once, carries one to the other up to the names of local binders; thus `x = x` and `y = y` are alpha-equivalent, while `x = y` and `x = x` are not. Two terms $l$ and $r$ *agree in one context* when the two sides of their joint name-free form are equal: local binders are read by position, and a free variable is held fixed by name, so the free variables `x` and `y` never agree.

The *depth* of a term is one for a variable, a hole and an application with no arguments, and one more than the deepest argument (or bound term, body, scrutinee or branch body) otherwise. The tests below use the *two-sort alphabet* of the enumerator `panproto_reference::enumerate::theories`: sorts `A` (open or closed over the operations whose output is `A`, of kind structural or, when it is the only sort, of kind value) and `B` (simple, or `B(p : A)`); at most two operations `f` and `g` of arity at most two, with inputs `x` and `y`, each input and output of sort `A`, a simple `B`, or the dependent `B` applied to an earlier input of sort `A`; and at most one equation `e` between terms of depth at most one, that is between the variables `x`, `y` and the constants.

<a id="P-theories-1"></a>

## A signature passes checking exactly when it is well formed

Used at [A signature passes checking exactly when it is well formed](https://panproto.dev/book/correctness/theories.html#L-theories-1).

### Statement

For every theory $T$, `typecheck_signature`$(T)$ returns `Ok(())` exactly when $T$ is *well formed*, that is when all of the following hold.

1. No two sorts, no two operations, no two equations, no two directed equations and no two policies of $T$ share a name.
2. No telescope of $T$ (the parameters of a sort, the inputs of an operation) binds one name twice.
3. Every sort parameter's sort $P_i$ has a head that $T$ declares, and that head belongs to the dependency order $D(T)$.
4. Every sort expression of $T$ (each parameter sort whose head lies in $D(T)$, each input sort and each output sort) is well formed at its site in the context of the binders before it.

Here $D(T)$ is the least set of sort names such that a declared sort $s$ belongs to it whenever every parameter sort of $s$ has a head $h \neq s$ that either no sort of $T$ declares or that already belongs to the set. A sort expression $E$ is *well formed at a site* in a context $\Gamma$ when its head names a declared sort $s$ (the last declaration of that name) and, if $E$ is an application $s(t_1, \ldots, t_k)$, then $k$ is the number of parameters of $s$, every variable of each $t_i$ is bound in $\Gamma$, and each $t_i$ has, in $\Gamma$, a sort equal (up to the names of local binders) to the parameter sort $P_i$ with $p_1, \ldots, p_{i-1}$ replaced by $t_1, \ldots, t_{i-1}$. A sort name $s$ written without arguments is well formed whenever $s$ is declared, whatever the number of its parameters: it is the unapplied, implicitly indexed form.

### Outside the domain

There is none: the statement holds for every theory. A theory that is not well formed is refused with the non-empty list of its defects, whose exact content and order are the subject of [L-theories-2](#P-theories-2).

### Definitions used

The theory, telescope, context, sort expression and head are defined at the top of this page. The sort of a term in a context is the one the typing judgement of the theory assigns: a variable has the sort its last binding in the context gives it; an application $o(u_1, \ldots, u_m)$ of an operation whose explicit arity is $m$ has the operation's output sort with its inputs replaced by the arguments (implicit inputs inferred by first-order unification); a hole has a sort of its own; a local binding has the sort of its body; a case analysis over a closed sort has the common sort of its branches. A term has no sort when this judgement fails, and then $t_i$ is not of the parameter sort.

### Proof

1. `typecheck_signature` builds one list of defects and returns `Ok(())` exactly when the list is empty (definition of `typecheck_signature`).
2. The list receives a `DuplicateSymbol` defect for each name that occurs twice or more among the sorts, the operations, the equations, the directed equations or the policies, and no other defect from this pass. So this pass adds nothing exactly when condition 1 holds.
3. For every parameter of every sort, and every input of every operation, the list receives a `DuplicateBinder` defect exactly when the binder's name occurs earlier in the same telescope. So these defects are absent exactly when condition 2 holds.
4. For a sort parameter whose sort's head $h$ is declared but does not belong to $D(T)$, the list receives `UndeclaredSort` for $h$. The procedure computes $D(T)$ by adding, round by round, every declared sort whose parameter heads are all different from it and either undeclared or already added, and stops when a round adds nothing; this is the least fixed point of the definition in the Statement, because each added sort satisfies the defining condition with respect to the sorts added before it, and a sort satisfying the condition with respect to the final set would have been added in the last round.
5. Every other sort expression is checked at its site with the context of the binders before it. The check adds `UndeclaredSort` when no sort of that name is declared and stops; otherwise, for an application whose argument count differs from the number of parameters, it adds `SortArity` and stops; otherwise, for each argument in order, it adds one `UnboundParamVar` per variable that the context does not bind, and, when there is none, adds `ParamIllTyped` when the argument has no sort or a sort different from the instantiated parameter sort. A sort name without arguments adds nothing once its head is declared. So the check adds nothing exactly when the expression is well formed at its site.
6. A parameter sort whose head is undeclared falls under step 5, which adds `UndeclaredSort` for it; one whose head is declared and outside $D(T)$ falls under step 4. Together, steps 4 and 5 add nothing exactly when conditions 3 and 4 hold.
7. By steps 2, 3 and 6, the list is empty exactly when conditions 1 to 4 hold, and by step 1 this is when the result is `Ok(())`.

### Tests

- Differential test: `signature_checking_agrees_with_the_reference_on_every_signature` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`
- Differential test: `composition_agrees_with_the_reference_outside_the_enumerated_scopes` in `panproto-gat::reference_theories`

<a id="P-theories-2"></a>

## Signature checking reports every defect once, in a fixed order

Used at [Signature checking reports every defect once, in a fixed order](https://panproto.dev/book/correctness/theories.html#L-theories-2).

### Statement

For every theory $T$ that is not well formed ([L-theories-1](#P-theories-1)), `typecheck_signature`$(T)$ returns `Err` with the following list, and only it, in this order.

1. For each kind in the order sort, operation, equation, directed equation, policy, one `DuplicateSymbol(kind, name)` for each name that two or more symbols of that kind share, the names in ascending byte order.
2. For each sort in declaration order and each of its parameters $p_i : P_i$ in order, at the site `SortParam(sort, i)`: first `DuplicateBinder(site, p_i)` when $p_i$ is among $p_1, \ldots, p_{i-1}$; then `UndeclaredSort(site, h)` when the head $h$ of $P_i$ is declared and outside $D(T)$, and otherwise the expression defects of $P_i$ in the context $p_1 : P_1, \ldots, p_{i-1} : P_{i-1}$.
3. For each operation in declaration order and each of its inputs $x_i : S_i$ in order, at the site `OpInput(op, i)`: first `DuplicateBinder(site, x_i)` when $x_i$ is among $x_1, \ldots, x_{i-1}$; then the expression defects of $S_i$ in the context of $x_1, \ldots, x_{i-1}$. Then, at `OpOutput(op)`, the expression defects of the output sort in the context of all the inputs.

The *expression defects* of a sort expression $E$ at a site in a context $\Gamma$ are: `UndeclaredSort(site, h)` alone when no sort of $E$'s head $h$ is declared; nothing more when $E$ is a sort name; `SortArity(site, s, n, k)` alone when $E = s(t_1, \ldots, t_k)$ and the last declaration of $s$ has $n \neq k$ parameters; and otherwise, for each argument $t_i$ in order, one `UnboundParamVar(site, v)` for each free variable $v$ of $t_i$ that $\Gamma$ does not bind, in ascending byte order of $v$, or, when there is none, `ParamIllTyped(site, s, i, expected, found)` when $t_i$ has no sort in $\Gamma$ (with `found` reporting the failure) or a sort that differs, up to the names of local binders, from the parameter sort $P_i$ with $p_1, \ldots, p_{i-1}$ replaced by $t_1, \ldots, t_{i-1}$ (`expected` and `found` being those two sorts as written).

### Outside the domain

For a well-formed theory the result is `Ok(())` ([L-theories-1](#P-theories-1)); there is no list. No other input is outside the domain.

### Definitions used

$D(T)$, well-formedness at a site, the sort of a term and the context are those of [L-theories-1](#P-theories-1). The sites `SortParam(sort, i)`, `OpInput(op, i)` and `OpOutput(op)` name the parameter, input and output of the named declaration. The byte order of names is the lexicographic order of their UTF-8 bytes.

### Proof

1. `typecheck_signature` first computes the duplicate-name defects, then walks the sorts in declaration order, then the operations in declaration order, appending to one list, and returns the list when it is not empty (definition). So the list is the concatenation of the three parts of the Statement in that order, provided each part is as stated.
2. Part 1. For each kind in the stated order, the procedure scans the names of that kind and collects, into a set ordered by bytes, every name seen before; it then appends one `DuplicateSymbol` per collected name in that order. A name shared by $m \geq 2$ symbols is collected (at its second occurrence) and, being in a set, appears once.
3. Part 2. For the parameter $i$ of a sort the procedure first tests whether $p_i$ is among the earlier parameter names and appends `DuplicateBinder` if so; it then appends `UndeclaredSort` when the head is declared and outside $D(T)$, and otherwise runs the expression check with the earlier parameters as context. These are the stated defects in the stated order.
4. Part 3. For the input $i$ of an operation the procedure appends `DuplicateBinder` when $x_i$ is among the earlier input names, then runs the expression check with the earlier inputs as context; after the inputs it runs the expression check on the output with all inputs as context.
5. The expression check, at a site with a context, looks up the last declaration of the head. Without one it appends `UndeclaredSort` and returns. A sort name returns with nothing more. An application with an argument count different from the declared parameter count appends `SortArity` with the declared and given counts and returns. Otherwise, for each argument in order it collects the argument's variables that the context does not bind, as a set ordered by bytes; when the set is not empty it appends one `UnboundParamVar` per member and goes to the next argument; when it is empty it computes the instantiated parameter sort and the argument's sort and appends `ParamIllTyped` when inference fails or the two sorts differ. These are the expression defects as defined.
6. By steps 2 to 5 each part is as stated, and by step 1 the list is their concatenation. Each defect is appended at most once at its site, so each is reported once.

### Tests

- Differential test: `signature_checking_agrees_with_the_reference_on_every_signature` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`

<a id="P-theories-3"></a>

## Classes are named by their majority name, and freshened names never collide

Used at [Classes are named by their majority name, and freshened names never collide](https://panproto.dev/book/correctness/theories.html#L-theories-3).

### Statement

This law concerns the default naming of `compose`. The wrappers `colimit`, `pushout_by_name` and `colimit_by_name` use another rule, stated under *Outside the domain*.

Let $D$ be a diagram and $O$ composition options such that `compose`$(D, O)$ returns a composition $C$, and fix one symbol kind. For a class $K$ of that kind (a sort or operation class, or an equation, directed-equation or policy class), write $\mathrm{cand}(K)$ for its *candidate*: the name that occurs most often among the names of $K$'s members, ties going to the least such name by bytes. Write $N(K)$ for the name $C$ gives $K$. Then:

1. $\mathrm{cand}(K)$ depends only on the multiset of $K$'s member names.
2. Under `Amalgamate`, $N(K) = \mathrm{cand}(K)$ for every sort and operation class $K$.
3. Under `ExplicitIdentity` with `Reject`, $N(K) = \mathrm{cand}(K)$ for every class $K$, and no two classes of one kind share a candidate.
4. Under `ExplicitIdentity` with `Freshen`, the names $N(K)$ of the classes of one kind are pairwise distinct and differ from every reserved name; a class whose candidate no other class of its kind shares and that is not reserved keeps $N(K) = \mathrm{cand}(K)$ unless a later pass finds $\mathrm{cand}(K)$ shared, in which case $N(K)$ is $\mathrm{cand}(K)$ followed by suffixes $`\#k`$; every class whose candidate is shared or reserved gets $\ell.\mathrm{cand}(K)$, with $\ell$ the least node label among its members, possibly followed by suffixes $`\#k`$.
5. `report.freshened` lists, for exactly the classes $K$ with $N(K) \neq \mathrm{cand}(K)$, the members of $K$, $\mathrm{cand}(K)$ and $N(K)$.

The reserved names are those of the generated equations of [L-theories-4](#P-theories-4), and only equation classes have them.

### Outside the domain

When `compose` refuses, there is no composition to name. The refusals that belong to naming report the least clashing name in byte order: under `ExplicitIdentity` with `Reject`, `NameClash(kind, name, classes)` when two or more classes of one kind share the candidate `name`, or one class's candidate is a reserved name, `classes` being every such class (and the reserved name's holder as a one-member class), ascending; and under `Amalgamate`, `NameConflict(kind, name, first, second)` when an equation class's candidate is a reserved name, `first` being the class's least member and `second` the holder. The remaining refusals are those of [L-theories-4](#P-theories-4).

`colimit`, `pushout_by_name` and `colimit_by_name` run the same construction under `Amalgamate` and `Reject` with a preference for nodes: a class with a member in the first theory takes the most frequent name among those members, otherwise the most frequent name among its members in the second theory, and otherwise the candidate above. Ties go to the least name by bytes. Parts 2 and 5 do not describe these functions, and neither do the tests listed here.

### Definitions used

The classes, the node labels and the generated equations are those of [L-theories-4](#P-theories-4). The suffixing rule is: while some name is shared by two or more classes of one kind, or equals a reserved name, every class holding such a name $n$ is renamed $`n\#k`$, where $k$ is the class's position, counted from one, among the classes holding $n$ in ascending order of their sorted member lists. A *pass* is one application of this rule to all such names at once.

### Proof

1. The candidate is computed from the count of each member name and the byte order of names, both functions of the multiset of names; this gives part 1.
2. Under `Amalgamate`, the composition joins every two same-kind symbols of different nodes that share a name, so the members of distinct sort or operation classes have disjoint name sets. The candidate of a class is one of its members' names, so two distinct classes cannot share a candidate, no clash arises, and $N(K) = \mathrm{cand}(K)$; this gives part 2.
3. Under `ExplicitIdentity` with `Reject`, naming refuses with `NameClash` as soon as a candidate is shared or reserved. Since $C$ was returned, no candidate is shared or reserved, no class is renamed, and $N(K) = \mathrm{cand}(K)$; this gives part 3.
4. Under `ExplicitIdentity` with `Freshen`, naming first renames every class whose candidate is shared or reserved to $\ell.\mathrm{cand}(K)$ and leaves the others with their candidates, then applies the suffixing rule until no name is shared or reserved. When it stops, the names of one kind are pairwise distinct and none is reserved, by its stopping condition. It remains to show that it stops.
5. Each pass renames a class $K$ holding $n$ to $`n\#k`$, which extends $K$'s name, so every class's name only grows by appended components $`\#k`$ (with $k$ a decimal numeral, which contains no `#`).
6. Two classes that hold one name $n$ in some pass both take part in that pass and are renamed to $`n\#a`$ and $`n\#b`$ with $a \neq b$. From then on their names are $`n\#a\alpha`$ and $`n\#b\beta`$, with $\alpha$ and $\beta$ sequences of components. Both start with $n$, and the rest of each splits uniquely at its `#` characters into components, the first being $a$ and $b$ respectively; so the two names differ in every later pass, and the two classes share a name in at most one pass.
7. A class holding a reserved name $r$ in some pass is renamed to a longer name, and by step 5 never again holds $r$. So each class holds each reserved name in at most one pass.
8. A pass happens only when some name is shared by two classes or equals a reserved name. By steps 6 and 7, the number of passes is at most the number of pairs of classes of the kind plus the number of classes times the number of reserved names, a finite number. So naming stops, and part 4 follows from step 4.
9. Every renaming in steps 3 and 4 records one freshening with the class's members, its candidate and its final name exactly when the final name differs from the candidate, and no other entry is recorded; this gives part 5.

### Tests

- Differential test: `composition_agrees_with_the_reference_on_every_span` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`

<a id="P-theories-4"></a>

## Composition identifies exactly what the diagram relates, with total provenance and a commuting cocone

Used at [Composition identifies exactly what the diagram relates](https://panproto.dev/book/correctness/theories.html#L-theories-4).

### Statement

Let $D$ be a diagram with nodes $n_1, \ldots, n_m$ (labels and theories $T_{n_i}$) and edges $e_1, \ldots, e_q$ (each a morphism from the theory of its source node to that of its target node), and let $O$ be composition options. Suppose `compose`$(D, O)$ returns a composition $C$ with result theory $R$. Then:

1. The sort classes and the operation classes of $C$ are exactly the equivalence classes of the relation $\sim$ defined below, and each class $K$ has the name $N(K)$ of [L-theories-3](#P-theories-3).
2. $R$ declares one sort for each sort class with a declared member, namely the declaration of the class's least declared member with every sort and operation name replaced by its class's name, and one operation for each operation class, built in the same way from its least member. The sort classes with no declared member are the *free names* of $C$; $R$ does not declare them.
3. $R$'s equations are one representative per equation class (the least member's translated equation, named by [L-theories-3](#P-theories-3)) together with every generated equation; its directed equations and policies are one representative per class. Two translated equations have equal content when they are alpha-equivalent in either orientation; two translated directed equations when they are alpha-equivalent in the stated orientation and have the same implementation, inverse, value kinds and classification; two policies when they have the same value kind and strategy. In both modes an element joins the class of equal content, whatever its name.
4. The provenance is total and exact: every sort symbol (declared or used without declaration), operation, equation, directed equation and policy of every node has exactly one image, the name of its class; `added_eqs` maps each generated equation's name to its edge's position $k$ in the canonical edge order and the operation it identifies.
5. For each node $n_i$, `inclusions`$[i]$ sends every sort symbol and every operation of $n_i$ to its class's name.
6. The cocone commutes: for every edge $e : s \to t$, every sort assignment $a \mapsto b$ of $e$ between symbols of $s$ and $t$ gives $s.a$ and $t.b$ one image, and every operation assignment $o \mapsto o'$ by name gives $s.o$ and $t.o'$ one image; for every assignment of $o$ to a term, $R$ holds the generated equation that equates $N([s.o])$ applied to $o$'s explicit inputs with that term in result names.
7. Every inclusion is a theory morphism: `check_morphism`$(T_{n_i}, R, \mathrm{inclusions}[i])$ returns `Ok(())`.
8. The report lists, sorted by check and subject, `NodeWellFormed`, `InclusionIsMorphism` and `EquationImage` for each node, `LegIsMorphism` and `CoconeCommutes` for each edge, and `ClassSignaturesAgree`, `UniversalIdentity`, `ResultWellTyped` and `NameClashFree` for the diagram. `CoconeCommutes` for an edge is `PassedByEquation` with the least name of the equations that edge generated, and `Passed` when it generated none. `InclusionIsMorphism` for a node, and `UniversalIdentity`, are `Inapplicable` with reason `OpenTheory` listing the free names involved (ascending) when there are any, and `Passed` otherwise. Every other record is `Passed`. The status is `Failed` when a record failed, else `Incomplete` when one is inapplicable or incomplete, else `Passed`; `name_clash_free` holds exactly when every two same-kind, same-name symbols of different nodes are related by $\sim_E$ and every two same-name equations (directed equations, policies) of different nodes have one image.

This law does not say that $C$ is a colimit in the sense of the universal property, that is, that every cocone $(Q, (k_i)_i)$ over $D$ factors through $R$ by exactly one morphism. That property is not proved here. `Composition::verify_universal` constructs the mediating morphism for one supplied cocone and checks it, and the `UniversalIdentity` record of part 8 concerns only the cocone of the inclusions themselves.

The relation $\sim_E$ on symbols of one kind is the least equivalence relation containing: $s.a \sim_E t.b$ for every edge $e : s \to t$ and sort assignment $a \mapsto b$ of $e$ such that $a$ is a sort symbol of $s$ and $b$ one of $t$; $s.o \sim_E t.o'$ for every operation assignment $o \mapsto o'$ by name such that $o$ and $o'$ are operations of $s$ and $t$; and, for every sort name $u$ some node uses without declaring, $n.u \sim_E d$ for every such use $n.u$ and every declared sort $d$ named $u$, or, when no node declares $u$, $n.u \sim_E n'.u$ for every two such uses. The relation $\sim$ is $\sim_E$ under `ExplicitIdentity`, and under `Amalgamate` the least equivalence relation containing $\sim_E$ and every pair of same-kind, same-name symbols of different nodes.

### Outside the domain

`compose` refuses, with the first of these in this order.

1. `InvalidNodeLabel(label)` for the first node, in diagram order, whose label is empty or contains `.` or `#`; `DuplicateNodeLabel(label)` for the first label met twice (checked node by node, the label test first).
2. `UnknownNodeLabel(label)` for the first edge, in order, whose source or (then) target label names no node.
3. `InvalidNode(label, defects)` for the first node whose signature defects ([L-theories-2](#P-theories-2)) include any other than `UndeclaredSort` of a name the node does not declare; `defects` are those.
4. `InvalidLeg { edge, detail }` for the first edge that is not a theory morphism ([L-theories-7](theory-morphisms.md#P-theories-7)), with that check's refusal in its stated order (so a leg sending an operation to one its target lacks reports `OpNotFound` before any unmapped head of the operation's signature, and a leg sending an operation to an ill-formed term reports the first defect the typing of that term meets), or whose morphism sends a sort name its source uses without declaring to a name its target neither declares nor uses (a `detail` naming the unknown image; the reference names this refusal `ImplicitSortImageUnknown`).
5. Under `ExplicitIdentity`, `NameClash(Sort, u, classes)` for the first sort name $u$ (ascending) used without declaration whose declarations lie in two or more classes of $\sim_E$ without the uses, `classes` being those classes.
6. For the first sort class, then the first operation class, in ascending order of member lists, whose members disagree: with `first` its least declared member and `second` the least declared member that disagrees with it, or, when none does and `first` has parameters, the least member used without declaration, `NameConflict(kind, name of first, first, second)` under `Amalgamate` when the class is formed by the name rule alone (no two of its members are related by $\sim_E$), and otherwise `SortSignatureMismatch(first, second, detail)` (the first difference in the order arity, parameter sort by position, kind, closure, a used but undeclared member counting as arity zero) for sorts, and for operations `QuotientNotRepresentable { first, second, NeedsSortEquation }` when the two signatures have the same number of inputs, the same implicit flags, and inputs and outputs with the same head classes and the same numbers of sort arguments (so that only their term arguments differ), and `OpSignatureMismatch(first, second)` otherwise.
7. The naming refusals of [L-theories-3](#P-theories-3) for sort and operation classes.
8. `IllTypedTransport { source, .. }` for the first translated equation, in the order: node equations (nodes in diagram order), generated equations (in canonical edge order, operations ascending, `source` being the operation), directed equations (nodes in diagram order), that does not typecheck against $R$'s sorts and operations.
9. Under `Amalgamate`, for equations, then directed equations, then policies, `NameConflict(kind, name, first, second)` when one name is carried by members of two classes: reading the classes in ascending order of member lists and each class's members in ascending order, the first member whose name a member of an earlier class carries, `first` and `second` being that member and the first member read with its name, in ascending order; then the naming refusals of [L-theories-3](#P-theories-3) for these classes.
10. The refusals of [L-theories-5](#P-theories-5).

### Definitions used

A diagram, its labels and composition options are as in `TheoryDiagram` and `ComposeOptions`. A *symbol* is a pair of a node label and a name; the *sort symbols* of a node are its declared sorts and the sort names its signatures use without declaring. Two members of a sort class *disagree* when their signatures differ once every sort and operation name is replaced by its class: arity, the name-free form of each parameter sort, kind, and the set of constructor classes; two members of an operation class disagree when their name-free signatures with implicit flags differ in the same sense. The *canonical edge order* sorts the edges by source label, target label and the canonical bytes of the morphism. A *generated equation* is the equation $N([s.o])(x_1, \ldots, x_r) = t'$ named `{s}.{o}~{k}`, for each edge $e : s \to t$ at position $k$ of the canonical edge order and each operation $o$ that $e$ assigns to a term $t$, the $x_i$ being $o$'s explicit inputs and $t'$ being $t$ with each operation renamed to its class's name in $t$'s node. The *least* member of a class is the least in the order of (label, name). Theory morphisms and `check_morphism` are those of [L-theories-7](theory-morphisms.md#P-theories-7); the union-find closure is that of [L-theories-6](#P-theories-6).

### Proof

1. The composition creates one element per sort symbol (declared or used without declaration) and per operation of every node, then joins, for each edge in order, every sort assignment and every operation assignment by name whose two symbols exist, then joins the uses of each undeclared name as the definition of $\sim_E$ says. Each join merges the two current classes, so after these joins the classes are those of the least equivalence relation containing the joined pairs ([L-theories-6](#P-theories-6), whose argument holds for any finite list of joins). These are the classes of $\sim_E$.
2. Under `Amalgamate` it then joins every two same-kind, same-name symbols of different nodes, and by the same argument the classes become those of $\sim$; under `ExplicitIdentity` it joins nothing more and $\sim = \sim_E$. Naming gives each class $N(K)$ ([L-theories-3](#P-theories-3)). This proves part 1.
3. The result's sorts are built class by class from the least declared member's declaration, every sort and operation name replaced by the class name of its node's symbol, and a class with no declared member contributes no sort and is recorded as free; its operations are built in the same way from each class's least member. This proves part 2.
4. Every node equation, translated into result names, is classified as the Statement says, and each class contributes its least member's translation under its name; every generated equation is added under its own name and is not classified with the node equations. Directed equations and policies are classified in the same way. This proves part 3.
5. Each sort symbol and operation lies in exactly one class (step 1), and the composition records each symbol's class name; each node equation, directed equation and policy lies in exactly one class of step 4 and is recorded with that class's name; each generated equation is recorded in `added_eqs` with its position and operation. Nothing else is recorded. This proves part 4.
6. `inclusions`$[i]$ is built from the provenance entries of $n_i$'s sort symbols and operations, which by step 5 are their class names. This proves part 5.
7. For an edge $e : s \to t$ and a sort assignment $a \mapsto b$ between existing symbols, step 1 joined $s.a$ and $t.b$, so they lie in one class and have one image; the same holds for operation assignments by name. For an assignment of $o$ to a term, step 4 added the generated equation. This proves part 6.
8. Part 7. Fix $n_i$ and write $\iota$ for its inclusion. Every declared sort $a$ of $n_i$ goes to the sort $R$ declares for its class (part 2), which exists since $a$ is a declared member. The composition passed the class checks of refusal 6, so $a$ and the least declared member of its class agree in arity, kind, constructor classes and the name-free form of every parameter sort after class translation; $\iota$'s action on $a$'s parameter sorts is exactly that translation, and $R$'s declaration is the least member's, translated. So arity, kind, parameter sorts up to binder names and the constructor image set all match, and the sort checks of [L-theories-7](theory-morphisms.md#P-theories-7) pass. Every operation $o$ goes by name to its class's operation, whose declaration is the least member's translated, and the class checks make $o$'s translated signature equal to it up to binder names; every sort head of $o$'s signature is a sort symbol of $n_i$, so $\iota$ maps it. So the operation checks pass. Every equation of $n_i$ translates under $\iota$ to its translated sides, which form an equation alpha-equivalent, in one of the two orientations, to its class's representative in $R$ (step 4); the syntactic preservation test of [L-theories-7](theory-morphisms.md#P-theories-7) accepts a codomain equation in either orientation, so it succeeds. Every directed equation translates to one alpha-equivalent, in the stated orientation, to its class's representative, which the directed test accepts. Hence `check_morphism` returns `Ok(())`.
9. Part 8. The composition records the listed checks with the stated outcomes, sorts them, aggregates the status by the stated rule, and computes `name_clash_free` from $\sim_E$ (the classes before the `Amalgamate` joins) and from the provenance of equations, directed equations and policies, as the Statement says.

### Tests

- Differential test: `composition_agrees_with_the_reference_on_every_span` in `panproto-gat::reference_theories`
- Differential test: `composition_agrees_on_every_class_signature_pair` in `panproto-gat::reference_theories`
- Differential test: `composition_reports_every_sort_mismatch_detail_like_the_reference` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`
- Differential test: `composition_agrees_with_the_reference_outside_the_enumerated_scopes` in `panproto-gat::reference_theories`

<a id="P-theories-5"></a>

## A composition's result is a well-formed, well-typed theory

Used at [A composition's result is a well-formed, well-typed theory](https://panproto.dev/book/correctness/theories.html#L-theories-5).

### Statement

Let $D$ be a diagram and $O$ composition options such that `compose`$(D, O)$ returns a composition $C$ with result theory $R$ and free names $F$ ([L-theories-4](#P-theories-4)). Then:

1. every defect `typecheck_signature`$(R)$ reports is `UndeclaredSort(site, u)` with $u \in F$; in particular, when $F$ is empty, $R$ is well formed ([L-theories-1](#P-theories-1));
2. every equation and every directed equation of $R$ is well typed in $R$: its two sides have one sort under the sorts its variables receive from their positions as operation arguments;
3. $R$ passes the remaining checks of the theory body: every implicit input of every operation occurs in the sort of an explicit input or in the output sort, and every closed sort's constructors are operations of that sort, every other operation of that sort being defined by an equation whose left side applies it to distinct variables;
4. $R$'s name is `O.result_name`, its `extends` is empty, and its sorts, operations, equations, directed equations and policies are each in ascending name order.

### Outside the domain

`compose` refuses with `IllTypedResult(defects)` when $R$'s signature has a defect other than `UndeclaredSort` of a free name, `defects` being those; and with `IllTypedResult([])` when the signature passes but a check of part 3 fails. These come after every refusal of [L-theories-4](#P-theories-4). A translated equation that is not well typed is refused earlier, with `IllTypedTransport` ([L-theories-4](#P-theories-4), refusal 8).

### Definitions used

Well-formedness and the defects are those of [L-theories-1](#P-theories-1) and [L-theories-2](#P-theories-2); free names, the classes and the generated equations are those of [L-theories-4](#P-theories-4). An equation is *well typed* in a theory when, after each free variable receives the sort required at the operation-argument positions where it occurs (equal sorts at all of them, with implicit inputs solved by first-order unification), both sides have a sort and the two sorts are equal.

### Proof

1. After the result is assembled, the composition runs `typecheck_signature` on $R$, discards the `UndeclaredSort` defects whose sort is a free name, and refuses with `IllTypedResult` if any defect remains. Since $C$ was returned, none remained; this gives part 1, and when $F$ is empty there is no defect at all, so $R$ is well formed by [L-theories-1](#P-theories-1).
2. Before classifying equations, the composition checks every translated node equation, every generated equation and every translated directed equation (as the equation between its two sides) for well-typedness against $R$'s sorts and operations, and refuses with `IllTypedTransport` at the first that fails. Since $C$ was returned, all of them are well typed. Each equation of $R$ is either a class representative, which is one of the translated node equations, or a generated equation; each directed equation of $R$ is a class representative, one of the translated directed equations. Well-typedness depends only on the sorts and operations of $R$, which do not change after this check. This gives part 2.
3. Last, the composition runs the remaining theory-body checks on $R$ and refuses with `IllTypedResult([])` if one fails. Since $C$ was returned, all passed; this gives part 3.
4. The composition names $R$ by `O.result_name`, leaves `extends` empty, sorts the sorts and operations by name, and the classification yields equations, directed equations and policies in ascending name order, the generated equations being added and the whole list sorted again. This gives part 4.

### Tests

- Differential test: `composition_agrees_with_the_reference_on_every_discrete_pair` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`

<a id="P-theories-6"></a>

## The union-find closure labels each element by the least member of its class

Used at [The union-find closure labels each element by the least member of its class](https://panproto.dev/book/correctness/theories.html#L-theories-6).

### Statement

1. *Union-find.* Let $K$ be a totally ordered set of keys and $u$ a production `UnionFind` over $K$ that has received a finite sequence of `insert`, `find` and `union` calls. Write $\equiv_u$ for the least equivalence relation on the keys $u$ holds that contains every pair passed to `union`. Then `find`$(k)$ returns the least key of $k$'s $\equiv_u$ class (inserting $k$ as a singleton first when $u$ does not hold it); `union`$(a, b)$ returns `true` exactly when $a$ and $b$ were in distinct classes before the call; `classes`() maps the least key of each class to the class's keys in ascending order; and `rename_map`() maps every key that is not the least of its class to that least key.
2. *Indexed quotient.* For every size $n$ and every finite list $I = ((l_1, r_1), \ldots, (l_m, r_m))$ of pairs of naturals, write $\equiv_I$ for the least equivalence relation on $`\{0, \ldots, n-1\}`$ containing every pair of $I$ and $`\lambda(i) = \min\{\, j \lt n : j \equiv_I i \,\}`$. The reference `quotient`$(n, I)$ returns `None` when some $l_j$ or $r_j$ is at least $n$ and `Some`$(\lambda)$ otherwise. For $n \leq 10$, the production `quotient` of the *indexed theory* $T_n$ by the pairs $(s_{l_j}, s_{r_j})$ refuses with `QuotientIncompatible` (the names are not both sorts of the theory) in the first case, and otherwise returns a theory in which each constant $c_i$ has the output sort $s_{\lambda(i)}$.

### Outside the domain

There is none: the statement covers every sequence of calls, every size and every list, the out-of-range case included.

### Definitions used

An equivalence relation is reflexive, symmetric and transitive; the least one containing a set of pairs is the intersection of all that contain it, and its classes partition the keys. A `UnionFind` holds a *parent* map on its keys; a *root* is a key that is its own parent, and the *tree* of a root is the set of keys whose chain of parents reaches it. The indexed theory $T_n$ declares the simple sorts $s_0, \ldots, s_{n-1}$ and the constants $c_i : s_i$; for $n \leq 10$ the byte order of the names $s_i$ is the order of the indices.

### Proof

1. *Invariant of the union-find.* We show that after every call: (a) every key's parent is a key of its own $\equiv_u$ class and no greater than the key; (b) two keys lie in one tree exactly when they are $\equiv_u$-related. Initially $u$ is empty and both hold vacuously.
2. `insert`$(k)$ adds $k$ as its own parent when it is new, a new singleton class and a new singleton tree; (a) and (b) are kept.
3. `find`$(k)$ inserts $k$, follows parents from $k$ to the root $\rho$ of its tree, then sets the parent of every key on that path to $\rho$. By (a), each step of the chain moves to a key of the same class that is no greater, and the chain stops at a key that is its own parent, so $\rho$ is in $k$'s class and $\rho \leq$ every key on the path. Redirecting a parent to $\rho$ keeps (a), and it moves no key out of its tree, keeping (b).
4. `union`$(a, b)$ computes the roots $\rho_a =$  `find`$(a)$ and $\rho_b =$  `find`$(b)$. When they are equal, $a \equiv_u b$ already by (b), the relation does not change, nothing is written and the call returns `false`. Otherwise $a$ and $b$ lie in distinct classes by (b); the call sets the parent of the greater root to the lesser and returns `true`. The new relation merges exactly the classes of $a$ and $b$, and the write merges exactly their trees, keeping (b); the new parent is in the merged class and less than the key it is written for, keeping (a).
5. *Roots are least.* Every key of a tree reaches its root by a chain that, by (a), never increases, so the root is no greater than any key of its tree; by (b) the tree is the key's class. So `find`$(k)$ returns the least key of $k$'s class, which proves the claim on `find`; step 4 proves the claim on `union`; and `classes` and `rename_map`, which call `find` on every key and group or compare the results, report the stated maps.
6. *Reference quotient.* If some pair of $I$ has a member at least $n$, the reference returns `None` when it reaches the first such pair. Otherwise it starts from the labels $\lambda_0(i) = i$ and, for each pair $(l, r)$ in turn, with $a$ and $b$ the current labels of $l$ and $r$, sets to $\min(a, b)$ every label equal to $a$ or $b$. By induction on the pairs, as in steps 4 and 5, equal labels are exactly related indices and each label is the least index of its class; after the last pair this is $\lambda$.
7. *Production quotient.* The production `quotient` refuses with `QuotientIncompatible` when a pair names something that is not a sort of $T_n$, which happens exactly when an index is at least $n$. Otherwise it unions the named sorts in a `UnionFind`, renames every sort to its class's least name by `rename_map` (step 5), and rebuilds $T_n$, so $c_i$'s output sort is the least $s_j$ with $j \equiv_I i$, that is $s_{\lambda(i)}$, since the byte order of the names is the order of the indices for $n \leq 10$.

### Tests

- Differential test: `quotient_closure_agrees_with_the_reference_on_every_identification_list` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`

<a id="P-theories-8"></a>

## Replaying a recipe composes each step from its recorded data

Used at [Replaying a recipe composes each step from its recorded data](https://panproto.dev/book/correctness/theories.html#L-theories-8).

### Statement

Let $\Sigma$ be a recipe with result name $\rho$ and steps $\sigma_0, \ldots, \sigma_{k-1}$, and $M_0$ a registry of named theories. Define the registries $M_{j+1}$ and the names $\nu_{j+1}$ by replaying $\sigma_j$ against $M_j$:

1. `Base(n)`: $n$ is a key of $M_j$; $M_{j+1} = M_j$ and $\nu_{j+1} = n$.
2. `Colimit { left, right, shared_sorts, shared_ops, mode }`: `left` and `right` are keys of $M_j$; the interface $I$ holds, in order, the declaration in $M_j(\mathit{left})$ of each shared sort and then of each shared operation, each of which both $M_j(\mathit{left})$ and $M_j(\mathit{right})$ declare; the composition of the by-name span $\mathit{left} \leftarrow I \rightarrow \mathit{right}$, with the interface labeled `step_j_interface` and the two sides labeled by their names, under `mode`, `Reject`, result name `step_j` and rewrite budget 512, returns a composition; $M_{j+1}$ adds its theory under `step_j`, and $\nu_{j+1}$ = `step_j`.
3. `Diagram { nodes, edges, mode, clash, rewrite_budget, inline }`: no two theories of `inline` have the same name; each node name resolves to the inline theory of that name or, failing that, to $M_j$'s; the diagram of those nodes, labeled by their names, and of one edge per recorded edge (its maps as recorded) composes under the recorded options with result name `step_j`; $M_{j+1}$ adds its theory under `step_j`, and $\nu_{j+1}$ = `step_j`.

Then `recompose`$(\Sigma, M_0)$ returns $M_k(\nu_k)$ renamed $\rho$ when $k \geq 1$ and every step replays.

### Outside the domain

`recompose` refuses at the first step that does not replay, in step order: `DuplicateInlineTheory { step, name }` for a diagram step two of whose inline theories have the same name, `name` being that of the first inline theory, in order, whose name an earlier one carries, before any node name of the step is resolved; `TheoryNotFound(n)` for a base step whose name, a colimit step whose `left` (then `right`), or, in a diagram step, the first node in order, is neither inline nor registered; `FactorizationError` naming `n` (the reference's `MissingShared(n)`) for the first shared sort, then the first shared operation, that one side does not declare; and `Composition(e)` when the step's composition refuses with `e` ([L-theories-4](#P-theories-4)). An empty recipe refuses with `TheoryNotFound`, since it has no last step.

### Definitions used

The by-name span, its legs (the identity on the interface's sort and operation names, and on the sort names the interface uses without declaring), compositions, modes and clash policies are those of [L-theories-4](#P-theories-4) and [L-theories-3](#P-theories-3).

### Proof

1. `recompose` keeps a registry, initially $M_0$, and for each step in order replays it with the name `step_j`: a base step checks that its name is registered and records it as the last name; a colimit or diagram step computes a theory, adds it under `step_j` and records `step_j` as the last name (definition). By induction on $j$, the registry and last name after step $j$ are $M_{j+1}$ and $\nu_{j+1}$, provided each step replays, and the first step that does not replay ends the replay with its refusal.
2. A colimit step looks up `left`, then `right`, refusing with `TheoryNotFound` for the first missing; builds the interface from each shared sort, then each shared operation, as `left` declares it, refusing with `FactorizationError` (`MissingShared` in the reference) for the first one either side lacks; builds the by-name span with the stated labels; and composes it with the stated options, refusing with `Composition` when the composition refuses. This is clause 2 and its refusals.
3. A diagram step first refuses with `DuplicateInlineTheory` (`DuplicateInline` in the reference) when an inline theory repeats the name of an earlier one, naming the first such; otherwise each inline name is unique, so the inline theory of a name is well defined. It resolves each node name against the inline theories first and the registry second, refusing with `TheoryNotFound` for the first unresolved name; builds each edge's morphism from its recorded maps; and composes with the recorded mode, clash policy and budget, refusing with `Composition` when the composition refuses. This is clause 3 and its refusals.
4. After the last step, `recompose` looks up the last recorded name, which exists by step 1 when $k \geq 1$, and returns that theory with its name replaced by $\rho$; with no step there is no last name and it refuses with `TheoryNotFound`.

### Tests

- Differential test: `recipe_replay_agrees_with_the_reference_on_every_recipe` in `panproto-gat::reference_theories`
- Differential test: `randomized_theory_differential` in `panproto-gat::reference_theories`

<a id="P-theories-10"></a>

## Two theories have one content hash exactly when they have the same content

Used at [Two theories have one content hash exactly when they have the same content](https://panproto.dev/book/correctness/theories.html#L-theories-10).

### Statement

Let $A$ and $B$ be theories that serialize and in which every sort without arguments is written as `SortExpr::Name`, the form that `SortExpr::app` produces. Suppose further that BLAKE3 does not collide on the canonical bytes of their content representatives. Then `hash_theory_content`$(A)$ = `hash_theory_content`$(B)$ exactly when $A$ and $B$ have the same content: their sorts, operations, equations, directed equations, policies and parent names agree as sets, where two sorts agree up to the names of their parameters and the order of their constructors, two operations up to the names of their inputs, two equations up to one bijective renaming of their variables applied to both sides and up to orientation, two directed equations up to such a renaming in their stated orientation and with equal implementation, inverse, value kinds and classification, and every term up to the names of its `let` and `case` binders and the order of its case branches (branches of one constructor, in a redundant case analysis, in their written order). Theory names, equation and directed-equation names, and hole names are not compared. `hash_theory` addresses a theory's serialized bytes, so two presentations of one content have different object addresses whenever their bytes differ.

### Outside the domain

`hash_theory_content` returns a `Result`, and it returns an error when serializing the two sides of an equation fails.

The hypothesis on sort expressions is needed. `SortExpr::Name(s)` and `SortExpr::App { name: s, args: [] }` are equal as values of `SortExpr`, and the reference reads both as $s$ without arguments. The content representative keeps whichever form it is given, and `canonical_theory_bytes` writes different tags for the two. Thus two theories that differ only in this respect are equal and have different hashes. `SortExpr::app` and `SortExpr::normalize` return the `Name` form. The `App` variant is public, so a caller can build the other form directly.

### Definitions used

The *content representative* of a theory clears its labels (its name, equation and directed-equation names, hole names) and renames every variable by position: a telescope entry (a sort's parameter, an operation's input) by its index, a `let` or `case` binder by its nesting level, and a free variable by its order of first occurrence, both sides of an equation read together; each kind gets its own prefix, so no renaming captures. It orders each case analysis's branches by constructor (stably) before reading them, each closed sort's constructors, and the parent names, reads an undirected equation in the orientation whose renamed sides serialize to the lesser bytes, and drops repeated declarations. `theory_digest` is the order-invariant canonical digest of `panproto_schema::canonical_theory`, which writes each kind of declaration sorted by name and encoding.

### Proof

1. Two declarations of one kind have equal representatives exactly when they agree up to the renamings above: replacing each bound name by its position is invariant under a consistent renaming, and two equal representatives give, position by position, a bijective correspondence of the names, which is such a renaming. Ordering branches by constructor before numbering the free variables makes the numbering, and so the representative, independent of the branches' written order.
2. The representative of an undirected equation is the lesser of its two orientations' renamings, so two equations have equal representatives exactly when one agrees with the other in some orientation.
3. Repeated declarations are dropped, and `theory_digest` writes every kind sorted. When no sort expression is an application to no arguments, equal declarations have equal encodings, so equal sets of representatives give equal bytes whatever the declaration order or repetition. Equal bytes give equal sets, since the encoding is tagged and length-prefixed. Labels do not enter a representative. The digest is a function of the bytes, and it separates different bytes under the hypothesis on BLAKE3.

### Tests

- Differential test: `content_hashes_agree_exactly_when_the_reference_says_the_content_is_the_same` in `panproto-vcs::theory_content_hash`

<a id="P-keys-and-registration-5"></a>

## Each shape theory is closed and composes with its schema theories

Used at [Each shape theory is closed and composes with its schema theories](https://panproto.dev/book/correctness/theories.html#L-keys-and-registration-5).

### Statement

The instance theories for tree, graph, table, and flat shapes typecheck without undeclared symbols. Composing each instance theory with every schema theory in its registration group over the declared interface reports every `InclusionIsMorphism` and `UniversalIdentity` check as passed, with no failed, incomplete, or inapplicable record.

### Outside the domain

Caller-supplied open theories remain outside this claim. Composition may report `Inapplicable { OpenTheory }` for such a theory. This law concerns the closed in-tree theories used by protocol registration.

### Definitions used

A theory is *closed* when every sort and operation used by its declarations and equations is declared in that theory. The tree and graph interfaces contain `Vertex`, `Edge`, `src`, and `tgt`; the table and flat interfaces contain `Vertex`. A *total composition report* contains applicable passed records for both inclusion-morphism and universal-identity checks.

### Proof

The law concerns a fixed list of built-in theories. It is established by running the typechecker and the composer on them (steps 3 and 4). Steps 1 and 2 explain why the checks succeed and do not replace them.

1. The W-type, graph-instance, functor, and flat theories each declare the interface symbols they use. Their coherence equations thus typecheck in the theory that contains them.
2. Each registration group builds one explicit-identity diagram over its stated interface. Symbols outside the interface are rejected on a name clash.
3. The composition checker verifies every inclusion and the identity mediator. The per-shape tests require passed records for both checks, a passed report status, and a passed record (`Passed` or `PassedByEquation`) for every check kind, so no record is failed, incomplete, or inapplicable.
4. The registered-theory reference test converts every theory each protocol registers into the reference model field by field, checks that the reference's canonical bytes of the converted theory equal production's, and runs the reference signature check on it. For each protocol's schema and instance recipe it replays the recipe in the reference and composes the recipe's one diagram step in the reference, requiring a passed report with every record passed and the registered theory's canonical bytes. The generic production/reference differential separately establishes agreement of composition over its bounded span carrier.

### Tests

- Production test: `theories::tests::standalone_total_theories_pass_inclusion_and_universal_checks` in `panproto-protocols`
- Differential test: `composition_agrees_with_the_reference_on_every_span` in `panproto-gat::reference_theories`
- Differential test: `signature_checking_agrees_with_the_reference_on_every_signature` in `panproto-gat::reference_theories`
- Differential test: `registered_theories_agree_with_the_reference_typecheck_compose_and_recompose` in `panproto-protocols::reference_registration`
- Differential test: `randomized_registered_recipe_differential` in `panproto-protocols::reference_registration`

<a id="P-keys-and-registration-6"></a>

## Registration records replayable recipes

Used at [Registration records replayable recipes](https://panproto.dev/book/correctness/theories.html#L-keys-and-registration-6).

### Statement

Each built-in protocol carries one composition recipe for its schema theory and one for its instance theory. Each recipe has a single `Diagram` step, with explicit identity and the `Reject` clash policy. Replaying either recipe against the registry that the protocol's registration fills, starting from an empty registry, returns a theory whose canonical bytes equal those of the registered theory.

### Outside the domain

A protocol that is not built in keeps the recipes it was given, and the law says nothing about them. Replaying a recipe against a registry in which a building block has been replaced by another theory of the same name composes that other theory.

### Definitions used

A *recipe* is the versioned `CompositionSpec` stored on the protocol. A `Diagram` step records its nodes, edges, composition mode, clash policy, rewrite budget, and inline theories. The shared theories of the diagram are inline, and the building blocks are looked up in the registry.

### Proof

1. A registration helper builds one `RegistrationDiagram`, composes `diagram()` under `options(name)`, and records `recipe(name)`. The recipe lists the labels, edges and options of that same diagram, and carries its shared theories inline.
2. `recompose` finds each inline node in the recipe and each building block in the registry, rebuilds the edges with the same maps and names, composes them under the recorded options, and names the result by the recipe ([L-theories-8](#P-theories-8)). The diagram and options are therefore those of step 1, and the results agree up to the name of the step, which `recompose` replaces.
3. The argument of steps 1 and 2 is about production code. The tests check its conclusion for every built-in protocol, and [L-theories-8](#P-theories-8) gives the replay law for the reference.
4. Two of the tests below serve another purpose. `registration_equivalence` compares each registered theory with a chain of pushouts by name over the same building blocks, except where the protocol declares a different instance shape. `registration_reproduces_the_frozen_0_74_4_theories` compares registered theories with stored theories by their canonical bytes and lists the instance theories that differ.

### Tests

- Production test: `recompose_of_every_registration_spec_reproduces_its_theory` in `panproto-protocols::registration_equivalence`
- Differential test: `recipe_replay_agrees_with_the_reference_on_every_recipe` in `panproto-gat::reference_theories`
- Production test: `registration_equivalence` in `panproto-protocols::registration_equivalence`
- Production test: `every_registered_protocol_records_a_diagram_step` in `panproto-protocols::registration_equivalence`
- Production test: `registration_reproduces_the_frozen_0_74_4_theories` in `panproto-protocols::registration_equivalence`
- Differential test: `randomized_registered_recipe_differential` in `panproto-protocols::reference_registration`

<a id="P-keys-and-registration-7"></a>

## Canonical theory and composition identities are deterministic

Used at [Canonical theory and composition identities are deterministic](https://panproto.dev/book/correctness/theories.html#L-keys-and-registration-7).

### Statement

Canonical theory bytes encode the complete theory in declared field order with name-keyed collections sorted. Canonical composition bytes additionally encode inclusions in node order, sorted provenance maps, and the complete report. Their domain-separated digests are functions of those bytes. The frozen corpus agrees across its named MessagePack, CBOR, and JSON forms, and composing every registration diagram yields identical canonical bytes in independent processes.

### Outside the domain

The law concerns canonical identities, not the incidental bytes of Rust's ordinary `Serialize` implementation. It does not claim that different valid theories have different cryptographic digests; it requires equal canonical content to produce equal bytes and digests. Canonical content includes the form in which a sort without arguments is written: `SortExpr::Name(s)` and `SortExpr::App` with an empty argument list are equal as values and are encoded with different tags, so theories that differ in this respect have different bytes ([L-theories-10](#P-theories-10)).

### Definitions used

`THEORY_CONTEXT` and `COMPOSITION_CONTEXT` are distinct digest domains. A *frozen fixture* records a diagram, its options, the expected composition in three boundary encodings, and the expected composition digest. The cross-process carrier contains every registration diagram and uses independent hash-map seeds.

### Proof

Steps 1 and 2 are the argument for determinism. Steps 3 to 5 describe the tests, which cover the listed fixtures and the registration diagrams only.

1. Both canonical writers use exhaustive variant tags, length prefixes, declared field order, and sorted traversal for map-like collections. Thus allocation and hash-map iteration order do not enter either byte string.
2. Each digest hashes the corresponding canonical bytes under its fixed context. Equal byte strings thus produce equal identities without conflating theory and composition domains.
3. A bounded same-input differential independently encodes empty and unary theories plus one carrier-complete theory. The third fixture visits every sort kind, value kind, coercion class, expression, literal, pattern, conflict strategy, optional directed-equation field, and duplicate-name tie order. Its composition carrier adds a nonempty inclusion with both operation-assignment forms, an entry in every provenance map, an added equation, one freshening, every report-check tag, every subject form, and every outcome family. Wrapping all three theories in both composition modes also checks the inline theory and consecutive provenance-map layout.
4. The fixture test recomposes each recorded diagram, compares its canonical composition bytes with the decoded fixture, and compares the resulting digest with `golden.json`.
5. The cross-process test repeats every registration composition in 32 child processes and compares the complete byte maps. This directly checks the process-dependent source of nondeterminism that a single-process test cannot observe.

### Tests

- Differential test: `canonical_theory_and_composition_bytes_match_reference_on_bounded_fixtures` in `panproto-schema::reference_theory_canonical`
- Production test: `cross_process::compose_bytes_are_identical_across_processes` in `panproto-protocols::registration_equivalence`
- Differential test: `randomized_theory_and_composition_canonical_bytes` in `panproto-schema::reference_theory_canonical`
- Production test: `theory_composition_fixtures_recompose_to_their_bytes_and_digests` in `panproto-protocols::registration_equivalence`
