# Lens laws: proofs

These are the proofs for [Lens laws](https://panproto.dev/book/correctness/lenses.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

This page proves laws of panproto's asymmetric lenses in their three instance shapes: graphs, tables and trees. [Fields that children hold](lenses-child-fields.md) proves the fifth law, [Lenses across shapes](lenses-across-shapes.md) the squares that relate the shapes, and [Lens composition](lens-composition.md) the laws of lens paths and of protolenses. All of them use the definitions below. Each block states a law with its domain, proves it from the definitions below, and identifies the executable reference semantics and the differential tests that compare the production code with it.

## Scope boundary

Call laws L1 through L20, restricted to the finite carriers stated below, the **finite lens scope**. The named tests fix which cases are executed. The scope covers graph lens operations, their table and tree representation checks, the named path and fusion laws, the two representation squares, and protolens instantiation and application. Each claim is limited by its stated domain and executable bound.

The finite lens scope excludes complement conversion and composition outside the two stated squares, law-report sublaws not named by L1 through L20, the remaining public `LensPath` put squares and stateful path behavior, broader optic laws, and binding-path collapsing.

A **lens** is a triple $\ell = (m, S, T)$ of a compiled migration $m$, a source schema $S$ and a target schema $T$. Its **plan** $P_\ell$ is the result of compiling $(S, T, m)$: the edge image (the fate of every source edge: kept as a target edge, dropped, contracted or expanded), the contraction plan, and the fan resolver. Compilation either succeeds or refuses with a typed plan error, and it reads no instance. A **source** is an instance of $S$ and a **view** an instance of $T$; the shapes are graphs (nodes and edges with ids), tables (rows with ids and foreign-key pairs) and trees (nodes, ordered arcs and fans).

Compilation checks every field that a transform may write at a surviving source anchor against the attributes of its mapped target anchor, as defined in [Restriction and contraction](./restrict-and-contraction.md). Inactive branches, temporary destinations and anchors absent from an instance still impose this obligation. The reference records all possible writes in ordered output metadata supplied before compilation; production derives the same information from transform syntax. An undeclared output produces a typed plan refusal even when the source instance is empty.

The **path boundary** of a schema is its protocol together with the key sets of its vertices, edges and hyper-edges. Two adjacent schema representations meet when their path boundaries are equal. Their validation declarations and other annotations may differ; the two adjacent stages retain and evaluate those representations separately.

The **get** of $\ell$ maps a source $s$ to a pair $(v, c)$ of a view and a **complement**: the part of $s$ outside the image of get, together with the coordinates get forgets (recorded anchors, fields, values and edge labels), the synthesized objects get created, an id floor and an identity envelope. The **identity envelope** $\iota(\ell, \sigma)$ of a lens at a shape $\sigma$ is a digest of the canonical bytes of $S$, $T$ and $m$ together with $\sigma$ and the complement format version; get stamps it on every complement it returns. The **put** of $\ell$ maps a view and a complement to a source. Its **domain** at a complement $c$ is the set $D_\ell(c)$ of views on which the put-domain predicate reports no violation. The predicate returns every violation in a canonical stable order: variant declaration order; then the declared shape-native `ViewRef` order (`Node`, `Edge`, `Arc`, `Row`, `Pair`, with payload order), using the least element for `DuplicateKey`, the fan node for `MalformedFan`, and no element for `KeyRefused` and `PlanCompilation`; then table and canonical key value for `DuplicateKey`, table and key id for `KeyRefused`, or field for `MissingRequiredCell`. Other comparator ties retain discovery order. After sorting, exact repeats are removed within each comparator-equivalent run. This removal includes repetitions that were separated in discovery order by a distinct violation with the same comparator keys. Duplicate-key identity uses canonical value identity, so equal NaN bit patterns deduplicate while signed zeroes remain distinct. Put returns the first violation when the view is outside the domain. A put first verifies the envelope of the complement it receives, so a complement produced by another lens or shape is refused before the domain is read. Membership in $D_\ell(c)$ is necessary for graph put and is not sufficient. After restoration, production's graph put and tree put run get on the restored source and refuse the view, usually with `TransformNotInvertible`, when the view that get shows is not equivalent to the one put was given. Tree put restores more than one candidate source and applies this step to each ([L-lenses-5](lenses-child-fields.md#P-lenses-5), step 16). Table put and `EditLens::put_edit` have no such step, and neither has graph put in `panproto-reference`. For a table lens whose plan does not compile, production's `check_put_domain` reports no violation, and table put then returns the compile error.

We write $s \subseteq s'$ for **subinstance**: every node and edge of $s$ is a node and edge of $s'$ with the same id and the same content. A subinstance is **endpoint closed** when every edge it holds has both endpoints in it. A lens is on the **Delta fragment** when every surviving vertex and edge keeps its own name, the target schema is a subschema of the source schema, and the migration states no resolver, expansion, fan resolver, survival predicate or transform.

The **Single-Step Basis** of a view is the finite set of one-step edits a law checker tries: one alternate payload for each editable coordinate, every finite structural single edit, and the negative edits (reusing a reserved id, editing or removing a synthesized object, inserting a contracted edge, making a fan malformed), in the order of the mutation families. A **law report** runs five gates in order (GetPut, PutGet, Totality, PutTwice, Congruence) over the basis and reports the first that fails.

Every finite claim below is checked by an exhaustive differential test over a stated scope and by a property-based test that perturbs its operational families. For small fixed boundary families, the property test traverses every case that the shared scope assigns to it. Such a test reports that no counterexample was found through its printed bound; it does not prove the law, which the proof does.

The twenty laws proceed in five groups: L1–L4 fix lens identity, graph complements, graph operations and the graph put domain; L5–L12 extend these results to trees, tables, complement merging and the five law gates; L13–L16 establish the lens path category and fusion; L17–L18 state the graph/tree and graph/table commuting squares; and L19–L20 cover protolens instantiation and application.

<a id="P-restrict-and-contraction-9"></a>

## Tree put checks predicates and transforms before restoration

Used at [Tree put checks predicates and transforms before restoration](https://panproto.dev/book/correctness/lenses.html#L-restrict-and-contraction-9).

### Statement

Given a complement produced by tree get, tree put admits a view only when every restored node satisfies its source survival predicate and forward replay reproduces the edited presence and value on every coordinate written or erased by either the baseline run or replay. Restoration follows the baseline-and-pullback rule of [L-lenses-4](#P-lenses-4): recorded residue supplies the baseline, independent coordinates retain the view's edits, and available inverse operations carry changed outputs back to source coordinates. Predicate evaluation failures remain typed as predicate refusals. A replay mismatch on a default or computed coordinate is `DerivedCellEdited`; other transform mismatches are `TransformNotInvertible`. Put returns the first violation in its documented domain order and returns a restored source only after the complete check succeeds. In production a further step follows: get of the restored source must show the edited view, and put refuses the view otherwise.

### Outside the domain

Views with an id collision, edited synthesized carrier, unrepresentable edge, ambiguous reverse anchor, predicate refusal, transform replay mismatch or typed transform refusal, invalid key, missing required cell, or malformed fan are outside the put domain. Identity-envelope mismatch is refused before these clauses.

### Definitions used

The *restored node* is the source candidate obtained from the view node plus recorded original anchor, fields, and value. A *derived coordinate* is a field introduced by the forward transform without source storage.

### Proof

1. Public tree put verifies the complement's identity envelope before evaluating its domain. The domain checker compiles the plan, records structural violations and constructs the restorable counterfactual of [L-lenses-5](lenses-child-fields.md#P-lenses-5). It retains the structural report while filtering unrestorable view nodes, subtrees, arcs and fans together with shadowed residue. The candidate source used by the remaining checks is constructed without changing the caller's view or complement.
2. Reassembly combines each view node with its recorded source anchor, fields and value. The baseline's executed transform trace identifies the coordinates owned by those operations. Unchanged outputs preserve their exact baseline source representatives; changed outputs pass backwards through applicable renames and declared inverses. Independent coordinates retain their edited presence and value. This is the baseline-and-pullback construction in [L-lenses-4](#P-lenses-4).
3. Predicate checking evaluates the resulting source candidates in the same source context used by get. It checks the nonsynthesized nodes represented in the view, which are the restored nodes defined above. A false result yields `SurvivalPredicateFails`; an evaluation or binding failure yields its typed `SurvivalPredicateRefused`. Hidden dropped residue has no view node and is restored without a new requirement that it survive. The reference applies the same visibility and synthesis filters.
4. Forward replay removes conditional-survival filtering while retaining the transforms, so a predicate failure cannot conceal a transform disagreement. For each restored view node, the checker compares presence and value on the union of coordinates written or erased by the baseline trace and the edited-source trace. It includes own values and supported scalar-child outputs. The last executed writer classifies a mismatch: a default or computation yields `DerivedCellEdited`, and another transform yields `TransformNotInvertible`. An edited derived output that replay reproduces through an independently edited input needs no additional inverse. Trace and replay failures remain typed refusals.
5. Required-value, key and fan checks contribute their violations to the same report. Canonical sorting and exact-repeat removal determine its order, and public put returns the first violation when there is one. Otherwise production runs get on the restored source and returns that source when its view is the edited view ([L-lenses-5](lenses-child-fields.md#P-lenses-5), step 16). The reference checks the corresponding candidates and projects its reports to native tree coordinates for the law comparison. The graph-square and tree-law certificates compare accepted sources and typed refusals on their stated carriers; the general case argument follows the domain stages above.

### Tests

- Differential test: `graph_square_agrees_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `tree_put_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_atomic_laws_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_wrappers_preserve_their_active_field_domain` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_conditional_defaults_track_actual_writes` in `panproto-lens::reference_lenses`
- Differential test: `randomized_graph_square_differential` in `panproto-lens::reference_lenses`

<a id="P-restrict-and-contraction-10"></a>

## Tree restriction participates in the complete lens-law gates

Used at [Tree restriction participates in the complete lens-law gates](https://panproto.dev/book/correctness/lenses.html#L-restrict-and-contraction-10).

### Statement

Tree restriction is the get of the tree lens. The five lens laws for trees are thus the laws of [L-lenses-8](#P-lenses-8) read at the tree shape: GetPut, PutGet under the equivalence of [L-lenses-7](#P-lenses-7), Totality on the admitted single-step edits, PutTwice, and Congruence under coherent renaming of ids.

### Outside the domain

Get refusals do not enter the law domain. Mutations rejected by the put-domain predicate are witnesses of partiality, not totality failures. A law gate may return the first operation error or law violation in gate order.

### Definitions used

The five gates and coherent renaming are defined in [L-lenses-8](#P-lenses-8). The tree single-step basis includes every tree mutation family admitted by the public law checker.

### Proof

Tree get is tree restriction followed by the stamping of the identity envelope, by definition. GetPut for trees, with its hypotheses, is step 16 of [L-lenses-5](lenses-child-fields.md#P-lenses-5), and PutGet for production's tree put is the last step of that put, stated there too. Totality and Congruence are not proved for trees. The tests below check them. `check_tree_laws` executes the five gates using the reference get, put, domain, and equivalence operations over `TreeShape::single_step_basis`. The production dispatcher runs the corresponding gates on the same labelled carrier. The exhaustive comparison contains 200,606 heterogeneous lens-law cases; the graph-square and tree-put certificates separately check the operations from which those laws are assembled.

### Tests

- Differential test: `lens_laws_agree_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `graph_square_agrees_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_atomic_laws_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `randomized_lens_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-2"></a>

## The graph complement records exactly what get forgets

Used at [The graph complement records exactly what get forgets](https://panproto.dev/book/correctness/lenses.html#L-lenses-2).

### Statement

Let $\ell$ be a lens whose plan compiles and $s$ a schema-valid source graph on which graph get succeeds, with $\mathrm{get}_\ell(s) = (v, c)$. Then $c$ holds the following information, field for field. The `dropped_nodes` field contains the nodes of $s$ absent from $v$, while `dropped_edges` contains the edges of $s$ absent from $v$ (expanded source edges included). The `original_edges` field contains exactly the surviving edges whose source label the preimage rule of [L-lenses-4](#P-lenses-4) would not return from their view label and endpoints. The `original_anchors` field contains exactly the surviving nodes whose source anchor the unique reverse vertex map would not return. The `original_extra_fields` field contains exactly the surviving nodes whose view fields differ from their source fields, with the source fields; `original_values` contains exactly the surviving nodes whose view value differs from its source value, with the source value. The `synthesized_nodes` and `synthesized_edges` fields contain the objects get created, each under its synthesis key. The remaining fields hold the id floor of $s$ and the identity envelope $\iota(\ell, \text{graph})$. The pair $(v, c)$ determines $s$: get paired with its complement is injective on the schema-valid sources where it succeeds. A source that violates its schema's declarations lies outside this injectivity claim: put may refuse even its unedited view, for instance with `DuplicateKey`, so the restoration argument of step 6 does not reach it.

### Outside the domain

A plan that does not compile, and an element on which restriction refuses, give no complement: get refuses with the plan error or with the evaluation error at the first element in error-key order, and no field of this statement applies.

### Definitions used

Lens, plan, get, complement and identity envelope are defined at the head of this page. The preimage rule and the reverse vertex map are those of [L-lenses-4](#P-lenses-4). A synthesis key names a synthesized object by the source data that produced it: a contracted pair with its label, or a hop of an expansion.

### Proof

1. Graph get first decides, node by node, whether a node survives (its anchor survives and its survival predicate holds); a node that does not survive is inserted into `dropped_nodes`, and nothing else is (definition of the restrict stage 0).
2. An edge whose endpoints do not both survive is inserted into `dropped_edges`; an edge between surviving nodes takes its fate from the edge image: kept (into the view, recorded in `original_edges` exactly when the preimage rule would not recover its label), dropped (into `dropped_edges`), contracted or expanded (into `dropped_edges`, with the synthesized replacements in the view and their keys in the synthesized maps) (definition of the restrict stage 1 and of the contraction stage).
3. For a surviving node, get records the source anchor when the reverse remap does not recover it, the source fields when they differ from the view fields as maps, and the source value when the presences differ (definition of stage 0). These are the iff conditions of the statement.
4. Steps 1 to 3 assign every node and edge of $s$ either to the view or to a dropped map, and every coordinate the view changes to an `original_*` map, so the fields hold exactly the listed contents.
5. The unedited view lies in the put domain. Its ids are disjoint from the dropped ids; every synthesized object and chain is present with the content get assigned; every surviving edge has either its recorded source label or the unique preimage get used; and every surviving node has either its recorded source anchor or the unique reverse anchor. Restoring its recorded fields and values yields the corresponding source node, so predicates and transforms receive exactly their original inputs. Finally, the restored source is $s$, which is schema-valid and so already satisfies its key, required-cell and fan declarations. Thus none of the put-domain clauses reports a violation.
6. Put now restores every dropped node and edge, every recorded label, anchor, field and value, and removes every synthesized object, so it returns $s$ by the restoration definition. In production the last step of put runs get on this result, which is $`\mathrm{get}_\ell(s) = (v, c)`$, so its view is the one put was given and the step refuses nothing. If $`s'`$ is another schema-valid source with $`\mathrm{get}_\ell(s) = \mathrm{get}_\ell(s')`$, applying this same deterministic restoration to their common pair gives both $s$ and $s'$. Hence $s=s'$.

### Tests

- Differential test: `lens_equivalence_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_lens_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-3"></a>

## Graph get is stamped restriction and graph put is checked restoration

Used at [Graph get is stamped restriction and graph put is checked restoration](https://panproto.dev/book/correctness/lenses.html#L-lenses-3).

### Statement

For every lens $\ell$ and source graph $s$: $`\mathrm{get}_\ell(s)`$ is the restriction of $`s`$ along the plan compiled from $`(S, T, m)`$, with its complement stamped with $`\iota(\ell, \text{graph})`$. For every view $`v`$ and complement $`c`$: put first verifies the envelope of $`c`$ (a matching envelope is accepted, an empty unstamped complement is accepted as unbound, anything else is refused), then evaluates the put-domain predicate and returns its first violation when there is one, and otherwise restores a source. Production then runs get on the restored source and returns that source exactly when its view is equivalent to $`v`$; otherwise it refuses. The reference returns the restored source without this last step, so the two are claimed to agree on the inputs the tests compare and not on every view. Plan compilation is a domain clause: a compilation failure yields `PlanCompilation`. Restoration is total on $`D_\ell(c)`$. Production's put is not, since a view in $D_\ell(c)$ can fail the last step (step 4). The complement-free put of an isomorphism stamps an empty complement and puts; for a lens that is not an isomorphism it refuses. For an allocation floor $f$, let $K$ contain the view ids, the ids reserved by dropped residue and the synthesized presentation ids of the relevant kind. The fresh view id is $f$ when no member of $K$ lies at or above $f$, and $\max(f, 1 + \max K)$ otherwise. The allocator refuses when this value would be the reserved top id, which it never returns.

### Outside the domain

A plan that does not compile: get refuses with the plan error, while the put-domain predicate reports `PlanCompilation` for every view and put returns that first domain violation. A complement whose envelope names another lens, shape or format: put refuses with `Identity` (`Mismatch`). A complement that records residue but carries no envelope: put refuses with `Identity` (`UnboundComplement`). A view outside $D_\ell(c)$: put refuses with `PutDomain` and the first violation in report order ([L-lenses-4](#P-lenses-4)). A view in $D_\ell(c)$ that get of the restored source does not show: production's put refuses with `PutDomain` at the first node and field that differ, or with the error of that get. Complement-free put of a lens with residue: `NotAnIsomorphism`.

### Definitions used

Lens, plan, get, put, put domain, report order and identity envelope are defined at the head of this page; the put-domain predicate and restoration are those of [L-lenses-4](#P-lenses-4).

### Proof

1. Graph get compiles the plan, including its output-field checks, before running the graph restriction engine. It then sets the complement's identity to $\iota(\ell, \text{graph})$ (definition of graph get); the reference get does the same with the reference restriction.
2. Checked put runs three steps in order: envelope verification, the domain predicate, restoration (definition of checked put). Production's checked put runs a fourth step, which compares the view of the restored source with $v$ under the equivalence of [L-lenses-7](#P-lenses-7). Envelope verification returns `Mismatch` for a present envelope different from $\iota(\ell, \text{graph})$, accepts an absent envelope exactly when every residue map of the complement is empty, and otherwise returns `UnboundComplement` (definition of verification).
3. When the domain predicate returns a non-empty sorted list, put returns its first element as `PutDomain`; otherwise put restores a source, which the reference returns and which production returns when it passes the fourth step (step 2).
4. Totality of restoration on the domain: the predicate first compiles the plan and reports `PlanCompilation` if it cannot. After successful compilation, restoration is a total function of the view and complement once the remaining clauses hold, because every condition that could fail during restoration (an unrepresentable edge, an ambiguous anchor, a refused survival predicate, an edited derived field, a duplicate key, a key the keying kernel refuses, a malformed fan) is one of those clauses, checked before restoration ([L-lenses-4](#P-lenses-4), steps 1 to 3). Thus a view in $D_\ell(c)$ never reaches a refusal during restoration. It can reach one in production's fourth step. Let a program compute $f := -f$ with the inverse $-f$, let the source hold the child $f = 3$, and let the edited view hold $-3$ on that child and no field $f$ on the parent. Clause (6) of [L-lenses-4](#P-lenses-4) accepts the value on the child, so the view is in $D_\ell(c)$. Get of the restored source writes $f = -3$ on the parent, which is another view, and production refuses with `TransformNotInvertible`. The reference returns the restored source, so PutGet fails for the reference's put on this view.
5. Complement-free put: when the isomorphism classifier reports an obstruction the operation refuses with `NotAnIsomorphism`; otherwise it stamps an empty complement with $\iota(\ell, \text{graph})$ and runs step 2, whose verification accepts it (definition).
6. Fresh ids: let $K$ contain the view, reserved and synthesized ids of the relevant kind. If $K$ has no id at or above the complement's floor $f$, the allocator returns $f$. Otherwise it returns $\max(f, 1 + \max K)$. It refuses with `NodeIdsExhausted` or `EdgeIdsExhausted` when the result would be the reserved top id (definition of the fresh-id rule).

### Tests

- Differential test: `graph_put_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_graph_put_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-4"></a>

## The graph put domain and restoration, and the cascade on the Delta fragment

Used at [The graph put domain and restoration, and the cascade on the Delta fragment](https://panproto.dev/book/correctness/lenses.html#L-lenses-4).

### Statement

For a lens $\ell$, a complement $c$ produced by $`\mathrm{get}_\ell`$ and a view $`v`$, the put-domain predicate returns every violation of the following clauses, sorted by report order, and $`v \in D_\ell(c)`$ exactly when it returns none:

1. `IdCollision`, a view node or edge whose id is a dropped id;
2. `SynthesizedEdited`, a synthesized object missing from the view or changed, unless an endpoint of its chain was removed;
3. the edge back-mapping: a non-synthesized view edge maps back to its recorded label when `original_edges` records it with the same endpoints, else to the unique source edge whose fate keeps its label between preimages of its endpoints' anchors, and otherwise refuses with `ContractedEdgeInserted` (when the endpoints form a planned pair resolving to its label) or `UnrepresentableViewEdge`; a fan edge maps back through its hyper-edge's labels;
4. `AmbiguousReverseAnchor`, a view-added or re-anchored node whose anchor has more than one preimage;
5. `SurvivalPredicateFails` and `SurvivalPredicateRefused`;
6. `TransformNotInvertible` and `DerivedCellEdited`, comparing presence exactly and present values under value equivalence, with one exception: a field that the edited view does not hold on the node is accepted when an operation with an inverse computes it from a single child's field and the child of that field's name shows the recomputed value;
7. `DuplicateKey` and `MissingRequiredCell`, read on the uniqueness keys (roles `Primary`, `Unique` and `Identifier`) of the source schema: a key buckets the non-fan elements of its vertex whose key tuple is complete (an absent or `Null` part is SQL NULL) and, under a `Within` scope, that have a scope element, by the shared keying kernel's bytes under the key's declared equality; a primary key also reports `MissingRequiredCell` for each absent part of a restored view element;
8. `MalformedFan`;
9. `KeyRefused`, a uniqueness key whose keying the kernel refuses at some bucketed element, for instance a value that is, or contains, a temporal without canonical bytes. The reason is the refusal at the least such element, at its first refused part, and the key then reports no `DuplicateKey`, since its equality is undefined. On a table lens a named SQL collation is not a `KeyRefused`: table restoration reports it as unresolved named-collation evidence.

The structural clauses read the original view and complement. We call the filtered state read by the later clauses the **restorable counterfactual**. It retains what put can still restore without erasing the structural violations already found. In particular, a colliding view object is treated as the source representative at its reused id; [L-lenses-5](lenses-child-fields.md#P-lenses-5) specifies the tree counterfactual needed to realize that rule without retaining shadowed source residue. On the domain, put restores the following, and in production returns it only when get of it shows $v$ ([L-lenses-3](#P-lenses-3), step 2): the non-synthesized view nodes with their recorded anchors (when the recorded anchor's image is the view anchor), fields and values, the dropped nodes, the view edges with their mapped-back labels, and the dropped edges minus the cascade, which removes the dropped edges incident to a surviving source node absent from the view. On the Delta fragment, for every source $s$ with $`\mathrm{get}_\ell(s) = (v, c)`$ and every endpoint-closed $`v' \subseteq v`$ that lies in $`D_\ell(c)`$, $r = \mathrm{put}_\ell(v', c)$ is the largest endpoint-closed subinstance of $s$ whose view is $v'$, and every endpoint-closed subinstance $t \subseteq s$ whose view is a subinstance of $v'$ is a subinstance of $r$.

Field restoration follows the **baseline-and-pullback rule (BPR)**. Put first reconstructs a baseline source from the view and complement, then evaluates the transforms at each restored source anchor. Only the selected branch of a `Case` contributes operations. A default that finds its field already present and a rename whose source field is absent make no write; edits to these coordinates remain independent unless another executed operation affects them. Put preserves the edited presence and value of independent coordinates and carries edits with registered inverses back through the executed operations. It then recomputes the forward result and checks every coordinate written or erased by either the baseline run or this replay, including fields removed by `DropField` or `KeepFields`. A branch change that prevents the replay from reproducing an edited coordinate is thus a typed refusal. A node's own value and an ordinary field named `__value__` remain separate coordinates throughout.

When an executed operation writes a node's own value, an edit with the same presence and, when present, the same canonical value identity as the baseline output retains the baseline source value exactly. A changed value is carried through the executed own-value inverses in reverse order when every such writer has an inverse and each inverse evaluation succeeds. Otherwise, the baseline remains authoritative and forward replay determines whether the edit is admitted.

### Outside the domain

A view with any violation of clauses (1) to (9) is outside $D_\ell(c)$; put refuses with `PutDomain` and the first violation, and the predicate returns the full sorted list. A view with no violation can still be refused by the last step of production's put. A complement from another lens is refused by envelope verification first ([L-lenses-3](#P-lenses-3)). The cascade statement is made only on the Delta fragment and only for deletion-only edits $v' \subseteq v$ that remain inside $D_\ell(c)$. The cascade still runs outside this fragment, but the largest-preimage reading is not claimed.

### Definitions used

Lens, put domain, report order, subinstance, endpoint closed and the Delta fragment are defined at the head of this page. The view of $t$ means the first component of $\mathrm{get}_\ell(t)$.

### Proof

1. The predicate evaluates the structural clauses over every view element, evaluates the remaining clauses on the restorable counterfactual, and collects all violations before checked put makes a decision. It then applies the report comparator from the head of this page with a stable sort and removes exact repeats within each comparator-equivalent run. This includes a repeat separated before sorting by another violation with the same comparator keys. Restoration by checked put runs only when the resulting report is empty (definition of the predicate and of checked put). An empty report does not imply that production's put returns the restored source, since its last step can still refuse ([L-lenses-3](#P-lenses-3), step 4). The clauses are exactly (1) to (9).
2. Graph restoration keeps a colliding view node in the restorable part, so the visible node occupies the dropped node's id when the later clauses inspect the counterfactual source. It removes only a node with no single source anchor, together with its incident edges, or an edge with no single source label. Restoration then builds the source from the remaining view nodes, the dropped nodes, the mapped-back view edges and the dropped edges, and removes the cascade (definition of restoration). Each mapped-back label exists because clause (3) admitted the edge. The native tree implementation realizes the same collision rule by the residue transformation proved in [L-lenses-5](lenses-child-fields.md#P-lenses-5). For payload coordinates, clause (6) compares presence and value on the union of the baseline and replayed writes and erasures. Coordinates outside that union retain the view's edited presence and value, and replay leaves them unchanged. Thus an admitted branch change discards no field or own-value edit unnoticed.
3. Now let $\ell$ be on the Delta fragment. Then get keeps a node exactly when its anchor is a surviving vertex, keeps an edge exactly when both endpoints are kept and its label is a surviving edge, changes no anchor, field, value or label, and synthesizes nothing (definition of get with no remap, resolver, expansion, fan resolver, predicate or transform). So $c$ records no `original_*` entry, `dropped_nodes` is the set of nodes with a non-surviving anchor, and `dropped_edges` is the set of edges not kept.
4. Let $v' \subseteq v$ be endpoint closed and suppose $v' \in D_\ell(c)$. This premise includes the key, required-cell and fan clauses, which a deletion can violate even when $s$ is valid. The structural clauses can also be read directly: $v'$ uses only ids of $v$, no synthesized object exists on the Delta fragment, and every edge maps back to its own uniquely surviving label. Thus, put defines $r = \mathrm{put}_\ell(v', c)$.
5. By step 2, $r$ consists of the nodes of $v'$, the dropped nodes, the edges of $v'$, and the dropped edges not incident to a node of $v$ absent from $v'$. Every element of $r$ is an element of $s$ with the same content (step 3), and $r$ is endpoint closed: a kept dropped edge has no endpoint among the removed surviving nodes, and its other endpoints are dropped nodes or nodes of $v'$.
6. The view of $r$ is $v'$: the kept nodes of $r$ are those with a surviving anchor, which are the nodes of $v'$ (dropped nodes have non-surviving anchors by step 3); the kept edges of $r$ are those with both endpoints kept and a surviving label, which are the edges of $v'$ together with any dropped edge between two nodes of $v'$ with a surviving label. Such a dropped edge would have been kept by get on $s$ (its endpoints are in $v \supseteq v'$ and its label survives), contradicting step 3, so there is none. Get of $r$ thus shows $v'$, and the last step of production's put accepts $r$.
7. Universal property: let $t \subseteq s$ be endpoint closed with view $w \subseteq v'$. A node $x$ of $t$ with a surviving anchor is in $w$, hence in $v'$, hence in $r$; a node with a non-surviving anchor is a dropped node, hence in $r$. An edge $e$ of $t$ kept by get on $t$ is in $w \subseteq v'$, hence in $r$. An edge $e$ of $t$ not kept is a dropped edge of $s$ (a non-surviving label or a non-surviving endpoint gives the same verdict in $s$); it is missing from $r$ only if it is incident to a node $y$ of $v$ absent from $v'$. But $y$ is an endpoint of $e$, so $y$ is in $t$ (endpoint closure) with a surviving anchor, so $y \in w \subseteq v'$, a contradiction. Hence $t \subseteq r$.
8. Largest: $r$ is itself an endpoint-closed subinstance of $s$ with view $v'$ (steps 5 and 6), and by step 7 every endpoint-closed subinstance with view $v'$ is contained in $r$. A largest element is unique, so $r$ is the largest exact preimage.

### Tests

- Differential test: `graph_put_domain_and_cascade_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_graph_put_domain_and_cascade_differential` in `panproto-lens::reference_lenses`
- Differential test: `graph_put_refuses_key_values_without_canonical_bytes_like_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `graph_put_key_clause_agrees_with_the_reference_on_declared_semantics` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_attribute_edges_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_wrappers_preserve_their_active_field_domain` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_conditional_defaults_track_actual_writes` in `panproto-lens::reference_lenses`

<a id="P-lenses-6"></a>

## Complements of one lens merge as a partial commutative monoid, and composition is a path

Used at [Complements of one lens merge as a partial commutative monoid, and composition is a path](https://panproto.dev/book/correctness/lenses.html#L-lenses-6).

### Statement

Let the carrier contain the internally coherent, identity-admissible tree complements. Modulo merge equivalence, `ComplementCompose` forms a partial commutative monoid: the empty complement is a two-sided unit, and merge is commutative and associative where defined. Internal coherence means that each synthesized id names one synthesis key and each synthesis key names one id within each operand. A complement is identity-admissible when it carries a verified identity envelope, carries a nonzero legacy fingerprint, or records nothing; the last case admits the unbound empty complement as the unit. Merge equivalence compares the source fingerprint, identity envelope, id floor, keyed maps, sequence fields and arc order, using value equivalence for stored values and set equality for the deduplicated sequences. The recorded positions of the view's nodes (`view_positions`) form one of the keyed maps. Merge is defined exactly when (i) the identity bindings combine, (ii) shared keyed entries agree, the recorded view positions among them, (iii) the two coherent operands remain jointly coherent, and (iv) two nonempty arc-order records are equal. It retains the left representative of an equivalent shared value, deduplicates the sequence fields, and takes the maximum id floor. Merge is not cancellative and is not lens composition. Composing two lenses yields the lens path of the two stages ([L-lenses-13](lens-composition.md#P-lenses-13)); its behaviour is the sequential fold, and fusion is applied only where it preserves that behaviour ([L-lenses-16](lens-composition.md#P-lenses-16)).

### Outside the domain

An operand whose synthesized metadata is incoherent, or that records data without either a verified envelope or a nonzero legacy fingerprint, lies outside the algebraic carrier. A production merge presented with the latter refuses with `Identity(UnboundComplement)`. Two carrier complements that disagree on a shared key, assign distinct synthesis keys to one id across operands, or assign one synthesis key to distinct ids across operands: merge refuses with `ComplementConflict`, which reports the map and the conflicting entry. Two bound complements whose identities do not combine: merge refuses with `Identity`. Two lenses whose shared boundary differs: composition refuses with `CompositionMismatch`.

### Definitions used

Complement is defined at the head of this page. Agreement on a shared key means equal values under that key in every keyed map; for synthesized maps the id and the synthesis key must both agree. Merge equivalence is the relation used by the property tests: it compares the binding fields and id floor exactly, keyed values under value equivalence (equality with NaN reflexive), sequence fields as deduplicated collections, and the arc-order record exactly. This relation is stricter than the observational law equivalence of [L-lenses-7](#P-lenses-7).

### Proof

1. Merge first combines the two identity bindings (refusing with `Identity` when they do not combine), then takes the keywise union of each keyed map, keeping the left operand's value on a shared key and refusing at the first shared key whose values are not equivalent. The view positions are merged in this way under exact equality, and two different positions for one view node refuse with `ComplementConflict`. Internal coherence supplies the one-to-one synthesized index within each operand; the cross-operand id and inverse-key checks preserve that property in the union. Merge then combines the sequence fields by deduplicated concatenation, requires equal arc-order records when both are nonempty, and sets the floor to the maximum of the two floors (definition of merge).
2. Unit: the empty complement has no keys or sequence entries, floor zero, no arc-order record and no envelope. Because it records nothing, its unbound identity combines with any identity-admissible carrier complement, so the union is structurally equivalent to the other complement and the maximum is its floor.
3. Commutativity: keywise union of maps whose shared values are equivalent is symmetric up to the representative kept on a shared key, which is equivalent to the other one. Deduplicated sequence union is symmetric under structural equivalence, the nonempty arc-order compatibility condition is symmetric, and maximum is commutative. Identity composition and the refusal conditions are likewise symmetric on compatible complements.
4. Associativity: where both bracketings are defined, each key of the union of three pairwise agreeing maps takes a value equivalent to every operand's value at that key (the equivalence is transitive), and deduplicated sequence union and maximum are associative under structural equivalence. The arc-order rule retains the unique nonempty record, if any, and identity composition is associative on compatible bindings. If one bracketing refuses at a shared key, arc order or identity binding, the other encounters the same incompatible data and refuses.
5. Not cancellative: merging a complement with floor 5 into floors 3 and 5 gives equal results from unequal arguments.
6. Composition builds the two-stage path; its get and put are the folds of [L-lenses-16](lens-composition.md#P-lenses-16), whose proof gives the behaviour.

### Tests

- Differential test: `complement_partial_monoid_law_certificate` in `panproto-lens::reference_complement_monoid`
- Differential test: `randomized_complement_partial_monoid_differential` in `panproto-lens::reference_complement_monoid`

<a id="P-lenses-7"></a>

## Law equivalence is equality modulo synthesized presentation ids

Used at [Law equivalence is equality modulo synthesized presentation ids](https://panproto.dev/book/correctness/lenses.html#L-lenses-7).

### Statement

Every law that compares views compares them with the shape's equivalence under the synthesized index of the complement that produced each view (a user-edited view takes the index of the complement it is put against, restricted to the synthesized objects the view still holds, so a removed object identifies nothing in the restricted index). An incoherent index is inequivalent to every instance, including itself. On coherent indices, graph equivalence holds exactly when the node and edge synthesis-key sets are equal and, after renaming each synthesized id to the id its key has on the other side, the two graphs agree on every node (anchor, discriminator, position and shape exactly; value, fields and annotations under value equivalence) and every edge (endpoints, label and position exactly). Tree equivalence performs the corresponding key normalization for expansion nodes and is exact elsewhere, child order included. Table equivalence embeds rows and foreign-key pairs in the canonical graph presentation and applies graph equivalence, so synthesized pair ids are presentation coordinates rather than literal table equality. Presentation ids are normalized to synthesis keys in every compared coordinate. After normalization, complements are compared on every restoration field and on the id floor. Exact floor equality is a uniform conservative contract across views, rather than the coarsest quotient for one fixed view. The source fingerprint and identity envelope are excluded from this observational relation. Claims about put use it only after both complements have independently verified against the same lens and source schema; it is not the merge equivalence of [L-lenses-6](#P-lenses-6).

### Outside the domain

The comparison function is total on pairs of instances with indices. An incoherent index, unequal key sets or unequal normalized contents gives `false`, never a refusal. The equivalence relation itself is the restriction of that function to coherent indices.

### Definitions used

Complement and synthesis key are defined at the head of this page and in [L-lenses-2](#P-lenses-2). **Value equivalence** is the value relation of this law. Two floats are value-equivalent when they are equal under IEEE 754 numeric comparison or are both NaN, so $+0$ and $-0$ are equivalent and every NaN is equivalent to every NaN, whatever its sign or payload. Lists are value-equivalent when they have equal lengths and value-equivalent entries in order; records when they have the same keys and value-equivalent entries under each key; opaque values when, in addition, their type tags are equal; every other pair of values when the two are equal, so `Int(1)` and `Float(1.0)` stay distinct. A node value compares its presence (absent, null or present) exactly and a present value under value equivalence. Production identifies two further pairs of views that the reference keeps apart: a node's own value that is present as the null value equals one that is null, and two fan edges are equal when their endpoints, position, edge kind and edge name are equal, whatever vertices the edge's schema label states. This relation is coarser than the canonical value identity of the page head, which keeps signed zeroes and NaN payloads distinct; the two agree on every value that holds no float.

### Proof

1. Equivalence first verifies that each synthesized id has one key, each key has one id, and every indexed node or edge id exists in the corresponding instance. It returns inequivalent when either index is incoherent or when the two coherent indices' node or edge key sets differ (definition).
2. With equal key sets, each key names exactly one id on each side by coherence from step 1, so the renaming is a bijection on synthesized ids and the identity elsewhere.
3. After renaming, the comparison checks the two graphs' node and edge maps coordinate by coordinate: exact equality on anchors, discriminators, positions, shapes, endpoints and labels, and value equivalence on values, fields and annotations (definition). Value equivalence is itself an equivalence relation: IEEE numeric equality restricted to non-NaN floats is reflexive, symmetric and transitive, the NaNs form one further class, and the list and keyed clauses preserve the three properties entrywise.
4. On coherent indices, equivalence is thus an equivalence relation: reflexive (equal key sets, identity renaming), symmetric (the inverse bijection), and transitive (composition of bijections preserves key sets). Table embedding is deterministic and tree normalization uses the same bijection, so the argument applies to all three shapes.
5. The complement comparison normalizes synthesized presentation ids to keys in the dropped and original maps, including the tree arc-order and arc-label coordinates, then compares every restoration field and the id floor (definition). The graph floor has separate node and edge components, and the corresponding writers read them as the lower bounds for fresh node and edge allocation. A tree complement inherits the graph node floor, which its fresh-node writer reads. The table floor is both the lower bound for fresh-row allocation and the threshold by which put distinguishes source rows from newly inserted view rows before applying inverse field transforms. The graph and table witnesses compare floors zero and one: the graph writers choose node and edge ids zero and one, and the table writer chooses row ids zero and one. The tree witness compares floors 0 and 12 with view node 10, which makes the fresh-node writer choose ids 11 and 12. The table put witness also restores the same row-zero view differently across that threshold. Exact floor equality thus supplies one conservative contract for every view. For a fixed occupied view, a coarser quotient may identify unequal floors that happen to choose the same next id. Suppose both complements have first verified against the same lens and source schema. Their excluded source fingerprint and identity envelope then have the same required meaning. Thus observationally equivalent complements give equal restored values on every view for which both puts pass their domain checks ([L-lenses-4](#P-lenses-4)) and make the same deterministic writer allocation. Without that common-binding premise, the relation makes no claim about put success.
6. The certificate's float family fixes six witnesses: $+0$, $-0$, the canonical quiet NaN, a quiet NaN with payload one, the negative quiet NaN and $1$. It places a witness in the first leaf's value and in its `measure` field (a cell for tables) and compares every ordered pair of witnesses at every shape, the two sides under disjoint presentations. An independent normalization, which calls no lens-shape code, sends $-0$ to $+0$ and every NaN to one class, so value equivalence has exactly the classes $`\{+0, -0\}`$, the three NaNs and $`\{1\}`$. The $3 \cdot 36 = 108$ float comparisons and the 151 presentation, incoherence and floor cases give the 259 cases of the bound.

### Tests

- Differential test: `lens_equivalence_normalization_certificate` in `panproto-lens::reference_lens_equivalence`
- Differential test: `randomized_lens_equivalence_normalization` in `panproto-lens::reference_lens_equivalence`

<a id="P-lenses-8"></a>

## The five law gates

Used at [The five law gates](https://panproto.dev/book/correctness/lenses.html#L-lenses-8).

### Statement

Let $\mathrm{get}_\ell(s) = (v, c)$, and let $B$ be the ordered Single-Step Basis of $v$. Partition $B$ into positive cases $B^+$ and deliberately refused cases $B^-$, and write $v_b$ for the view carried by case $b$. The admitted positive cases are

```math
A_c = \{b \in B^+ \mid v_b \in D_\ell(c)\}.
```

A case in $B^+ \setminus A_c$ remains in the generated-basis counts, but PutGet, Totality and PutTwice omit it. Each $b \in B^-$ carries a **negative certificate** $\nu_b$: a nonempty complete ordered put-domain report constructed without consulting either the domain predicate or $\mathrm{put}_\ell$. A tree certificate uses native `Arc { parent, child }` coordinates. The public graph/tree square instead applies the durable-embedding graph projection and reports `Edge(id)`, so the two APIs do not compare a literal arc value with a literal edge value.

The differential retains each implementation's native basis report and also forms a **common family basis**. For each mutation family, this basis is the exact-presentation union of the candidates generated independently by production and reference code, with duplicates removed only within that family. Both complete five-gate checkers then run on that same basis. The certificate fixes the resulting count for every family and compares the two exact domain partitions before comparing the gate outcomes. A candidate outside the common put domain is still presented to both checkers; the exact predicate excludes it from the three positive gates as the definition of $A_c$ requires.

The law report runs five gates in order and returns the first violation. GetPut is first and requires $`\mathrm{put}_\ell(\mathrm{get}_\ell(s)) = s`$. PutGet follows, strict on every coordinate in every contraction mode: for every $b \in A_c$ on which put succeeds, the view of $`\mathrm{put}_\ell(v_b, c)`$ is equivalent to $`v_b`$ under [L-lenses-7](#P-lenses-7). The Totality gate requires every view in $`A_c`$ to put without error. This is a condition the checker tests on the finite basis, and it does not hold for every view in the domain: [L-lenses-3](#P-lenses-3), step 4, gives a view that the predicate accepts and production's graph and tree put refuse. For each $`b \in B^-`$, the domain predicate evaluated at $`(v_b, c)`$ must return $`\nu_b`$, and $`\mathrm{put}_\ell(v_b, c)`$ must return the first violation in $\nu_b$. For each $b \in A_c$, PutTwice then requires $`\mathrm{put}_\ell(v_b, \rho(c')) = s'`$ for $`s' = \mathrm{put}_\ell(v_b, c)`$ and $(v', c') = \mathrm{get}_\ell(s')$, with $\rho$ the coherent rekeying from the index of $v'$ to that of $v_b$. Congruence is last: coherently renumbered view and complement pairs have equal domain verdicts and equivalent puts. Shapes skip what they cannot express. GetPut and WeakPutGet together do not imply PutTwice; GetPut at the once-put source together with exact PutGet does.

The gates are checks on one source. Beyond the finite basis, the following is claimed.

- GetPut holds at a source $s$ that satisfies the declarations of $S$ when no other source has the view and complement of $s$. For a tree, the lens and the schema must also meet the hypotheses of [L-lenses-5](lenses-child-fields.md#P-lenses-5): the lens keeps the tree shape and the root, the schema has no fan, and children have no value transforms of their own.
- PutGet holds for production's graph put and tree put on every view that put accepts. It is a property of production by construction, and it is false for the reference's graph put. It is not proved for table put.
- PutTwice holds on a view that put accepts when PutGet holds for that view, GetPut holds at the once-put source, and, where get synthesizes elements, Congruence holds for the renaming $\rho$.
- Totality and Congruence are not proved.

### Outside the domain

A get that refuses makes the report a refusal before any gate runs. The domain predicate may exclude a positive proposal before PutGet, Totality and PutTwice; this exclusion is a domain classification, not a law failure. A refusal during GetPut, during re-get in PutGet, or during either operation in PutTwice is reported at that gate. If $\mathrm{put}_\ell(v_b, c)$ refuses for some $b \in A_c$, PutGet skips the case and Totality reports the refusal. A negative basis view whose complete ordered put-domain report differs from its negative certificate, or for which put itself does not return the negative certificate's first violation, fails Totality.

### Definitions used

Single-Step Basis, law report and equivalence are defined at the head of this page and in [L-lenses-7](#P-lenses-7). A finite partial lens has two sources, two views and three complements, an injective total get and a partial put. **WeakPutGet** is the named, non-gating checker that puts the re-got view against the original complement: for every view $v$ and complement $c$ with $`s' = \mathrm{put}_\ell(v, c)`$ defined and $`(v'', c'') = \mathrm{get}_\ell(s')`$, it requires $\mathrm{put}_\ell(v'', c) = s'$. It is not a gate, because exact PutGet gives $v'' = v$ and so implies it.

### Proof

1. The report runs the gates in the stated order and returns at the first failure (definition of the checker).
2. The checker constructs $A_c$ by retaining exactly those positive cases whose views the domain predicate admits. PutGet skips $b \in A_c$ if $\mathrm{put}_\ell(v_b, c)$ refuses, and Totality reports that refusal. For a negative basis view, both the independent certificate and the observed report use the canonical stable sort and exact-repeat removal from the head of this page. Totality compares those complete reports, then checks the violation returned by put itself against the certificate's first violation (definition of PutGet and Totality). It thus requires equality in report length and order and equality of each violation, including its variant, shape-native element coordinate and variant-specific payload. The tree checker keeps native arc provenance here; conversion to a public graph-edge coordinate belongs to the representation square, not to this equality.
3. PutTwice not implied: on the partial lens with $\mathrm{get}(s_0) = (a, x)$, $\mathrm{get}(s_1) = (a, y)$, $\mathrm{put}(a, x) = s_0$, $\mathrm{put}(a, y) = s_1$, $\mathrm{put}(a, z) = s_0$, $\mathrm{put}(b, y) = s_1$, $\mathrm{put}(b, z) = s_0$ and $\mathrm{put}(b, x)$ undefined, GetPut holds (the first two equations); WeakPutGet holds because every defined put returns a source whose view is $a$ and $\mathrm{put}(a, \cdot)$ returns the same source on each complement where it was defined; PutTwice fails at $(b, z)$: $s' = s_0$, $\mathrm{get}(s_0) = (a, x)$ and $\mathrm{put}(b, x)$ is undefined.
4. For production's graph and tree put, PutGet holds on every view that put accepts, because put returns a source only after running get on it and comparing the view with the given one ([L-lenses-3](#P-lenses-3), step 2, and [L-lenses-5](lenses-child-fields.md#P-lenses-5), step 16). This is a property of production by construction, and it assumes that production's comparison decides the equivalence of [L-lenses-7](#P-lenses-7). The certificate of that law tests the assumption, and no proof covers it. The reference's graph put makes no such comparison, and [L-lenses-3](#P-lenses-3), step 4, gives a view on which PutGet fails for it. Table put makes none either, and this page gives no proof of PutGet for it; the tests below check it. The PutTwice implication is as follows: let $s' = \mathrm{put}(v, c)$ be defined with $\mathrm{get}(s') = (v', c')$. Exact PutGet gives $v' = v$; GetPut at $s'$ gives $\mathrm{put}(v', c') = s'$; substituting, $\mathrm{put}(v, c') = s'$, which is PutTwice.
5. With synthesized carriers the rekeyed form follows in the same way: indexed PutGet gives equal key sets, so $\rho$ is a bijection on synthesized ids with $\mathrm{index}(v, \rho(c')) = \mathrm{index}(v)$, the states $(v, \rho(c'))$ and $(v', c')$ are coherently congruent, Congruence transports put across them, and GetPut at $s'$ identifies the result with $s'$. Congruence is a premise of this step and is not proved here; the tests below check it on finite sets of renamings.
6. For the cross-implementation check, familywise union removes a possible basis-selection confound. Each common candidate receives a production verdict and an independent reference verdict before either outcome is compared. Equality of the complete partitions establishes that both checkers run PutGet, Totality and PutTwice over the same admitted subset, while the shared candidate count establishes that neither checker omits a refused proposal unnoticed. The native reports remain a separate comparison, so replacing the native generator with the common basis cannot conceal a generator defect.
7. GetPut under the hypotheses of the statement. For graphs it is steps 5 and 6 of [L-lenses-2](#P-lenses-2), and for trees it is step 16 of [L-lenses-5](lenses-child-fields.md#P-lenses-5). For tables, the baseline that put reconstructs from an unedited view is the source, and an unedited output is not read as an edit ([L-lenses-12](#P-lenses-12), step 3). The predicates and transforms thus receive their original inputs, and the source satisfies its key and required-cell declarations by hypothesis, so no clause of the put domain reports a violation and put returns the baseline.

### Tests

- Differential test: `lens_laws_agree_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `randomized_lens_law_differential` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_atomic_laws_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `relabel_edge_laws_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Reference test: `a_refused_positive_candidate_is_out_of_the_domain` in `panproto-reference::enumerate_lenses`

<a id="P-lenses-11"></a>

## The table complement records exactly what table get forgets

Used at [The table complement records exactly what table get forgets](https://panproto.dev/book/correctness/lenses.html#L-lenses-11).

### Statement

For a table lens whose plan compiles and a source table on which table get succeeds, the complement holds the following entries in serialized field order. First, `dropped_rows` holds the rows of dropped tables and the rows failing selection, each with its source table and cells; `dropped_cells` holds each source column of a surviving row of which the view row holds no cell of that name, renamed columns included, with its source value; and `dropped_fk_pairs` holds, per source edge, the pairs absent from the view. Next, `original_fk_edges` holds a view pair recorded exactly when the preimage rule of [L-lenses-4](#P-lenses-4) would not return its source edge, with more than one element exactly when the edge map merged pairs; `original_tables` holds a row recorded exactly when the unique reverse vertex map would not return its source table; and `original_cells` holds each source column of a surviving row whose view cell of that name holds another value, with the source value. The remaining entries are `synthesized_fk_pairs` (the contracted pairs), the row id floor, the identity envelope, and `original_absent_cells`. This final set records each declared source column absent from its source row but present under the same name in the view. It is omitted from serialization when empty. The residue comprises the dropped and original maps and the absence set; the synthesized pairs, floor and identity are not residue. The reserved row ids are the keys of `dropped_rows`. The envelope fixes the source schema, target schema, migration, functor complement shape and format version 2.

### Outside the domain

A table plan that does not compile, a migration that expands, or a structural migration that disagrees with the table functor: table get refuses and returns no complement. The finite outside-domain certificate isolates `NotTableRepresentable`, `SurvivalRulesDisagree`, `IncoherentEdgeImage`, `NoEdgeFound`, `AmbiguousEdge`, and `IncoherentPairImage`. It also checks a source outside its relational schema, a refusing predicate and a refusing transform, which return `NonConforming` or the corresponding typed evaluation refusal without a complement.

### Definitions used

Complement, identity envelope and the preimage rule are defined at the head of this page and in [L-lenses-4](#P-lenses-4). A table plan is the restrict plan compiled together with the table functor of the two relational boundaries.

### Proof

1. Table get decides each row's survival by its table's survival under the table plan and its survival predicate; a row that does not survive goes to `dropped_rows` with its table and cells, and no other row does (definition of table get).
2. For a surviving row, each source column is carried by its cell fate: kept under its name, renamed, or dropped. The complement compares the resulting view row with the source coordinate rather than inferring residue from the fate alone. For a present source cell, an absent same-named view cell puts the source value in `dropped_cells`, while a different view value puts it in `original_cells`. For an absent source cell, a present same-named view cell puts the coordinate in `original_absent_cells`. This case split also covers swaps and many-to-one renames, where another source column may place a cell under the renamed column's source name (definition of the cell stage).
3. A pair whose endpoints do not both survive, or whose edge fate is drop, is recorded in `dropped_fk_pairs`; a kept pair is recorded in `original_fk_edges` exactly when its view label does not map back to its source edge; a merged pair records each source edge (definition of the pair stage).
4. A surviving row's table is recorded in `original_tables` exactly when the reverse vertex map does not return it (definition of the row stage).
5. Contracted pairs are synthesized into the view and listed in `synthesized_fk_pairs`; the floor is 0 for a source with no rows and otherwise one above the largest source row id, saturating at `u32::MAX`, so a source holding row id `u32::MAX` has floor `u32::MAX`; get stamps the envelope (definition).
6. Production serialization visits the complement fields in declaration order. The reference `FIELD_ORDER` fixes the same ten names, including the optional trailing absence set, while the semantic-envelope comparison checks both endpoint schemas, the induced migration, the functor shape and the format version (definition of the two identity envelopes). Steps 1 to 6 fill exactly the listed fields with exactly the listed contents.

### Tests

- Differential test: `table_complement_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_table_complement_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-12"></a>

## Table get and put, with put writing through the last writer

Used at [Table get and put, with put writing through the last writer](https://panproto.dev/book/correctness/lenses.html#L-lenses-12).

### Statement

Table get is the table restriction along the table plan compiled for the two boundary protocols, stamped with the table identity envelope; table put verifies the envelope, evaluates the put domain of [L-lenses-4](#P-lenses-4) with rows and pairs for nodes and edges, and on the domain restores. Table put does not run get on the restored source. When the table plan does not compile, production's `check_put_domain` reports no violation and put returns the compile error. Restoration of a row takes its recorded table only when that table's image is the row's view table, otherwise the unique reverse table. A synthesized-only view pair is read only. When one view pair has both a contracted origin and one direct origin, removal is still refused as an edit to synthesized structure, while the unedited put restores the uniquely recoverable direct origin. A dropped column of a view-inserted row stays absent. Get places a row's cells in two stages: the cell fates place the transformed source cells, all at once, and then each declared transform output the transformed row holds overwrites the cell of its column. A declared transform's output at a target column is thus that column's value, and a rename whose image is the same column does not override it; under a rename `a→b`, `b := a + 1` and a drop of `a`, the view of `{a: 1}` is `{b: 2}`. Cells follow the baseline-and-pullback rule: complement residue with the view's same-named cells reconstructs a baseline source, equal to the original source when the view is unedited, and each changed view cell is written back through the table plan's last writer of its column, so an edit to a renamed column is written to the source column.

### Outside the domain

A view outside the put domain: `PutDomain` with the first violation, among them `IdCollision` for a reserved row id, `SynthesizedEdited` for a removed two-origin pair, `AmbiguousReverseAnchor` for a moved row with several preimage tables, `DerivedCellEdited` and `TransformNotInvertible` for edited derived cells. A complement from another lens or shape: `Identity`.

### Definitions used

The table complement is that of [L-lenses-11](#P-lenses-11). The view cells of a transformed row of table $T$ are the cells its fates place, overwritten at each field the migration declares as a transform output of $T$ and the transformed row holds. The last writer of a target column $t$ of table $T$ is the source of the last explicit `Rename(_, t)` in cell-fate order. If no such rename exists, the effective writer is the implicit source column $t$ exactly when $t$ is a source column with no explicit drop or rename fate; otherwise the cell is derived and has no writer.

### Proof

1. Table get compiles the table plan and runs the table restriction, then stamps the envelope (definition), so its view and complement are those of [L-lenses-11](#P-lenses-11). Each surviving row's cells are its view cells (definition): the fates read the transformed row as it was and move every placed cell at once, and only then do the declared outputs overwrite their columns, so an output column's value does not depend on which fate, if any, also targets it.
2. Put verifies the envelope and evaluates the domain clauses on the reconstructed baseline before restoring (definition of table put), as in the first three steps of [L-lenses-3](#P-lenses-3) step 2. It compiles the plan before the domain clauses, so a plan that does not compile is returned as the compile error and not as a domain violation.
3. Baseline: for each surviving row, omit coordinates in `original_absent_cells`; the remaining source cells are the same-named view cells, overridden by `original_cells` and supplemented by `dropped_cells` (definition). On an unedited view the view cells are the images of the source cells, so the baseline equals the source; put compares the view against the view cells of the baseline's transform, the same two-stage placement get used, so an unedited output column is not read as an edit.
4. A changed view cell at column $t$ is assigned to the last explicit `Rename(_, t)`, if one exists. Otherwise it is assigned to the implicit source column $t$ only when no fate displaces that column and the source table has that column. This is the plan's effective writer rule (definition of writeback), so a renamed column's edit reaches its source column and a many-to-one rename writes the last source in fate order. A target-only column fails the source-column check and returns `DerivedCellEdited`.
5. The row and pair restoration rules are the clauses of [L-lenses-4](#P-lenses-4) read on rows and pairs. Pair restoration first uses recorded non-unique origins, then a unique direct preimage. A dropped pair is restored only between rows of its edge's own source and target tables. A view row that reuses the id of a dropped row from another table is refused as an `IdCollision`, and no recorded pair is restored through it, so the baseline the domain clauses read is always a table instance. Only a pair with neither kind of source origin falls through to the synthesized-pair rule. An inserted contraction reports `ContractedEdgeInserted` before the catch-all `UnrepresentableViewEdge`, so the complete report does not assign both refusals to the same pair. This order gives the stated insertion and two-origin behaviour.

### Tests

- Differential test: `table_get_put_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_table_get_put_law_differential` in `panproto-lens::reference_lenses`
- Differential test: `undeclared_transform_stages_keep_every_original_source_as_a_refusal` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_table_functor_refusal_precedes_output_refusal` in `panproto-lens::reference_lenses`
- Reference test: `table_interpretations_declare_structured_transform_outputs` in `panproto-reference::transform_declarations`
- Reference test: `table_functor_refusals_precede_transform_outputs` in `panproto-reference::transform_declarations`
- Reference test: `transformed_cells_recompute_the_baseline_and_use_only_valid_inverses` in `panproto-reference::lens_table_contract`
- Reference test: `schema_and_forward_stability_violations_are_accumulated_before_sorting` in `panproto-reference::lens_table_contract`
- Differential test: `declared_transform_conditional_defaults_track_actual_writes` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_conditional_absent_cells_agree_at_table_get` in `panproto-lens::reference_lenses`
