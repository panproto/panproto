# Lenses

This page proves the laws of panproto's asymmetric lenses in their three instance shapes: graphs, tables and trees. It also proves the laws of the lens path category built from them, the commuting squares that relate the shapes, and the protolens constructions that produce lenses from schemas. Each block states a law with its domain, proves it from the definitions below, and names the executable reference semantics and the differential tests that compare the production code with it.

## Scope boundary

Call laws L1 through L21, restricted to the finite carriers stated below, the **finite lens scope**. The named tests define its executable boundary. The scope covers graph lens operations, their table and tree representation checks, the named path and fusion laws, the two representation squares, protolens instantiation and application, and the instance semantics of the elementary protolens kinds. Each claim is limited by its stated domain and executable bound; the scope does not establish completeness of the public lens API.

The finite lens scope excludes complement conversion and composition outside the two stated squares, law-report sublaws not named by L1 through L21, the remaining public `LensPath` put squares and stateful path behavior, broader optic laws, and binding-path collapsing. Shared implementation machinery does not bring an excluded operation into the scope.

A **lens** is a triple $\ell = (m, S, T)$ of a compiled migration $m$, a source schema $S$ and a target schema $T$. Its **plan** $P_\ell$ is the result of compiling $(S, T, m)$: the edge image (the fate of every source edge: kept as a target edge, dropped, contracted or expanded), the contraction plan, and the fan resolver. Compilation either succeeds or refuses with a typed plan error, and it reads no instance. A **source** is an instance of $S$ and a **view** an instance of $T$; the shapes are graphs (nodes and edges with ids), tables (rows with ids and foreign-key pairs) and trees (nodes, ordered arcs and fans).

Compilation checks every field that a transform may write at a surviving source anchor against the attributes of its mapped target anchor, as defined in [Restrict and contraction](./restrict-and-contraction.md). Inactive branches, temporary destinations and anchors absent from an instance still impose this obligation. The reference records all possible writes in ordered output metadata supplied before compilation; production derives the same information from transform syntax. An undeclared output produces a typed plan refusal even when the source instance is empty.

The **path boundary** of a schema is its protocol together with the key sets of its vertices, edges and hyper-edges. Two adjacent schema representations meet when their path boundaries are equal. Their validation declarations and other annotations may differ; the two adjacent stages retain and evaluate those representations separately.

The **get** of $\ell$ maps a source $s$ to a pair $(v, c)$ of a view and a **complement**: the part of $s$ outside the image of get, together with the coordinates get forgets (recorded anchors, fields, values and edge labels), the synthesized objects get created, an id floor and an identity envelope. The **identity envelope** $\iota(\ell, \sigma)$ of a lens at a shape $\sigma$ is a digest of the canonical bytes of $S$, $T$ and $m$ together with $\sigma$ and the complement format version; get stamps it on every complement it returns. The **put** of $\ell$ maps a view and a complement to a source. Its **domain** at a complement $c$ is the set $D_\ell(c)$ of views on which the put-domain predicate reports no violation. The predicate returns every violation in a canonical stable order: variant declaration order; then the declared shape-native `ViewRef` order (`Node`, `Edge`, `Arc`, `Row`, `Pair`, with payload order), using the least element for `DuplicateKey`, the fan node for `MalformedFan`, and no element for `KeyRefused` and `PlanCompilation`; then table and canonical key value for `DuplicateKey`, table and key id for `KeyRefused`, or field for `MissingRequiredCell`. Other comparator ties retain discovery order. After sorting, exact repeats are removed within each comparator-equivalent run. This removal includes repetitions that were separated in discovery order by a distinct violation with the same comparator keys. Duplicate-key identity uses canonical value identity, so equal NaN bit patterns deduplicate while signed zeroes remain distinct. Put returns the first violation when the view is outside the domain. A put first verifies the envelope of the complement it receives, so a complement produced by another lens or shape is refused before the domain is read.

We write $s \subseteq s'$ for **subinstance**: every node and edge of $s$ is a node and edge of $s'$ with the same id and the same content. A subinstance is **endpoint closed** when every edge it holds has both endpoints in it. A lens is on the **Delta fragment** when every surviving vertex and edge keeps its own name, the target schema is a subschema of the source schema, and the migration states no resolver, expansion, fan resolver, survival predicate or transform.

The **Single-Step Basis** of a view is the finite set of one-step edits a law checker tries: one alternate payload for each editable coordinate, every finite structural single edit, and the negative edits (reusing a reserved id, editing or removing a synthesized object, inserting a contracted edge, making a fan malformed), in the order of the mutation families. A **law report** runs five gates in order (GetPut, PutGet, Totality, PutTwice, Congruence) over the basis and reports the first that fails.

Every finite claim below is checked by an exhaustive differential test over a stated scope and by a property-based test that perturbs its operational families. For small fixed boundary families, the property test traverses every case that the shared scope assigns to it. Such a test reports that no counterexample was found through its printed bound; it does not prove the law, which the proof does.

The twenty-nine laws proceed in seven groups: L1–L4 fix lens identity, graph complements, graph operations and the graph put domain; L5–L12 extend these results to trees, tables, complement merging and the five law gates; L13–L16 establish the lens path category and fusion; L17–L18 state the graph/tree and graph/table commuting squares; L19–L27 cover protolens instantiation and application, the elementary protolens kinds, fused chains, scoped protolenses, sequential composites, sort coercions, sort merges and the value-level steps; L28 states what removing a field does; and L29 states how a case step puts a view back.

## One lens value drives every shape {#L-lenses-1}

### Statement

A lens is exactly the triple $(m, S, T)$, with no further field and no options argument to its operations. For every shape, get and put are functions of the lens, of the shape's context (the two boundary protocols for tables, nothing for graphs and trees) and of their arguments. Two lenses with equal compiled migrations and equal schemas thus have equal get, equal put, equal put domains and equal identity envelopes at every shape.

### Outside the domain

The statement quantifies over every lens and every argument, so no input lies outside it. The refusals the operations return on particular arguments are those of [L-lenses-3](#L-lenses-3), [L-lenses-4](#L-lenses-4), [L-lenses-11](#L-lenses-11) and [L-lenses-12](#L-lenses-12); a plan that does not compile is refused by every get with the plan error.

### Definitions used

Lens, plan, get, put, put domain and identity envelope are defined at the head of this page.

### Proof

1. The lens type has exactly the fields compiled migration, source schema and target schema (definition of the lens).
2. Graph get compiles the plan from $(S, T, m)$ and restricts the source along it, then stamps $\iota(\ell, \text{graph})$; table get compiles the table plan from $(S, T, m)$ and the two boundary protocols and stamps $\iota(\ell, \text{table})$; tree get compiles the plan from $(S, T, m)$ and stamps $\iota(\ell, \text{tree})$ (definition of get in each shape).
3. Each put reads the lens, the shape context, the view and the complement: it verifies the envelope against $\iota(\ell, \sigma)$, evaluates the put-domain predicate, and restores (definition of put).
4. The envelope $\iota(\ell, \sigma)$ is a digest of the canonical bytes of $S$, $T$ and $m$, of $\sigma$ and of the format version (definition), so it is a function of $(m, S, T, \sigma)$.
5. By steps 2 to 4 every operation is a composite of functions whose only inputs are the lens fields, the shape context and the operation's arguments. Two lenses with equal fields are the same argument to each composite, so their operations coincide.

### Executable counterpart

- Law ID: `lenses.l1`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_lens_equivalence_case; bound: graph_stage_states=144397, tree_stage_states=2548, table_projection_cases=9921, cases=156866`
- Exhaustive differential test: `lens_equivalence_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_equivalence_law_certificate)'`
- Property differential test: `randomized_lens_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_lens_law_differential)'`
- File: `crates/panproto-lens/src/lib.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/identity.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## The graph complement records exactly what get forgets {#L-lenses-2}

### Statement

Let $\ell$ be a lens whose plan compiles and $s$ a schema-valid source graph on which graph get succeeds, with $\operatorname{get}_\ell(s) = (v, c)$. Then $c$ holds the following information, field for field. The `dropped_nodes` field contains the nodes of $s$ absent from $v$, while `dropped_edges` contains the edges of $s$ absent from $v$ (expanded source edges included). The `original_edges` field contains exactly the surviving edges whose source label the preimage rule of [L-lenses-4](#L-lenses-4) would not return from their view label and endpoints. The `original_anchors` field contains exactly the surviving nodes whose source anchor the unique reverse vertex map would not return. The `original_extra_fields` field contains exactly the surviving nodes whose view fields differ from their source fields, with the source fields; `original_values` contains exactly the surviving nodes whose view value differs from its source value, with the source value. The `synthesized_nodes` and `synthesized_edges` fields contain the objects get created, each under its synthesis key. The remaining fields hold the id floor of $s$ and the identity envelope $\iota(\ell, \text{graph})$. The pair $(v, c)$ determines $s$: get paired with its complement is injective on the schema-valid sources where it succeeds. A source that violates its schema's declarations lies outside this injectivity claim: put may refuse even its unedited view, for instance with `DuplicateKey`, so the restoration argument of step 6 does not reach it.

### Outside the domain

A plan that does not compile, and an element on which restriction refuses, give no complement: get refuses with the plan error or with the evaluation error at the first element in error-key order, and no field of this statement applies.

### Definitions used

Lens, plan, get, complement and identity envelope are defined at the head of this page. The preimage rule and the reverse vertex map are those of [L-lenses-4](#L-lenses-4). A synthesis key names a synthesized object by the source data that produced it: a contracted pair with its label, or a hop of an expansion.

### Proof

1. Graph get first decides, node by node, whether a node survives (its anchor survives and its survival predicate holds); a node that does not survive is inserted into `dropped_nodes`, and nothing else is (definition of the restrict stage 0).
2. An edge whose endpoints do not both survive is inserted into `dropped_edges`; an edge between surviving nodes takes its fate from the edge image: kept (into the view, recorded in `original_edges` exactly when the preimage rule would not recover its label), dropped (into `dropped_edges`), contracted or expanded (into `dropped_edges`, with the synthesized replacements in the view and their keys in the synthesized maps) (definition of the restrict stage 1 and of the contraction stage).
3. For a surviving node, get records the source anchor when the reverse remap does not recover it, the source fields when they differ from the view fields as maps, and the source value when the presences differ (definition of stage 0). These are the iff conditions of the statement.
4. Steps 1 to 3 assign every node and edge of $s$ either to the view or to a dropped map, and every coordinate the view changes to an `original_*` map, so the fields hold exactly the listed contents.
5. The unedited view lies in the put domain. Its ids are disjoint from the dropped ids; every synthesized object and chain is present with the content get assigned; every surviving edge has either its recorded source label or the unique preimage get used; and every surviving node has either its recorded source anchor or the unique reverse anchor. Restoring its recorded fields and values yields the corresponding source node, so predicates and transforms receive exactly their original inputs. Finally, the restored source is $s$, which already satisfies its key, required-cell and fan declarations. Thus none of the put-domain clauses reports a violation.
6. Put now restores every dropped node and edge, every recorded label, anchor, field and value, and removes every synthesized object, so it returns $s$ by the restoration definition. If $s'$ is another schema-valid source with $\operatorname{get}_\ell(s) = \operatorname{get}_\ell(s')$, applying this same deterministic restoration to their common pair gives both $s$ and $s'$. Hence $s=s'$.

### Executable counterpart

- Law ID: `lenses.l2`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_lens_equivalence_case; bound: graph_stage_states=144397, tree_stage_states=2548, table_projection_cases=9921, cases=156866`
- Exhaustive differential test: `lens_equivalence_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_equivalence_law_certificate)'`
- Property differential test: `randomized_lens_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_lens_law_differential)'`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/graph_complement.rs`
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Graph get is stamped restriction and graph put is checked restoration {#L-lenses-3}

### Statement

For every lens $\ell$ and source graph $s$: $\operatorname{get}_\ell(s)$ is the restriction of $s$ along the plan compiled from $(S, T, m)$, with its complement stamped with $\iota(\ell, \text{graph})$. For every view $v$ and complement $c$: put first verifies the envelope of $c$ (a matching envelope is accepted, an empty unstamped complement is accepted as unbound, anything else is refused), then evaluates the put-domain predicate and returns its first violation when there is one, and otherwise returns the restored source. Plan compilation is the first domain clause: a compilation failure yields `PlanCompilation`, so put is total on $D_\ell(c)$. The complement-free put of an isomorphism stamps an empty complement and puts; for a lens that is not an isomorphism it refuses. For an allocation floor $f$, let $K$ contain the view ids, the ids reserved by dropped residue and the synthesized presentation ids of the relevant kind. The fresh view id is $f$ when no member of $K$ lies at or above $f$, and $\max(f, 1 + \max K)$ otherwise. The allocator refuses when this value would be the reserved top id, which it never returns.

### Outside the domain

A plan that does not compile: get refuses with the plan error, while the put-domain predicate reports `PlanCompilation` for every view and put returns that first domain violation. A complement whose envelope names another lens, shape or format: put refuses with `Identity` (`Mismatch`). A complement that records residue but carries no envelope: put refuses with `Identity` (`UnboundComplement`). A view outside $D_\ell(c)$: put refuses with `PutDomain` and the first violation in report order ([L-lenses-4](#L-lenses-4)). Complement-free put of a lens with residue: `NotAnIsomorphism`.

### Definitions used

Lens, plan, get, put, put domain, report order and identity envelope are defined at the head of this page; the put-domain predicate and restoration are those of [L-lenses-4](#L-lenses-4).

### Proof

1. Graph get compiles the plan, including its output-field checks, before running the graph restriction engine. It then sets the complement's identity to $\iota(\ell, \text{graph})$ (definition of graph get); the reference get does the same with the reference restriction.
2. Checked put runs three steps in order: envelope verification, the domain predicate, restoration (definition of checked put). Envelope verification returns `Mismatch` for a present envelope different from $\iota(\ell, \text{graph})$, accepts an absent envelope exactly when every residue map of the complement is empty, and otherwise returns `UnboundComplement` (definition of verification).
3. When the domain predicate returns a non-empty sorted list, put returns its first element as `PutDomain`; otherwise put returns the restoration (step 2).
4. Totality on the domain: the predicate first compiles the plan and reports `PlanCompilation` if it cannot. After successful compilation, restoration is a total function of the view and complement once the remaining clauses hold, because every condition that could fail during restoration (an unrepresentable edge, an ambiguous anchor, a refused survival predicate, an edited derived field, a duplicate key, a key the keying kernel refuses, a malformed fan) is one of those clauses, checked before restoration ([L-lenses-4](#L-lenses-4), steps 1 to 3). Thus a view in $D_\ell(c)$ never reaches a refusal.
5. Complement-free put: when the isomorphism classifier reports an obstruction the operation refuses with `NotAnIsomorphism`; otherwise it stamps an empty complement with $\iota(\ell, \text{graph})$ and runs step 2, whose verification accepts it (definition).
6. Fresh ids: let $K$ contain the view, reserved and synthesized ids of the relevant kind. If $K$ has no id at or above the complement's floor $f$, the allocator returns $f$. Otherwise it returns $\max(f, 1 + \max K)$. It refuses with `NodeIdsExhausted` or `EdgeIdsExhausted` when the result would be the reserved top id (definition of the fresh-id rule).

### Executable counterpart

- Law ID: `lenses.l3`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_graph_put_law_case; bound: boundary_cases=21, graph_stage_states=144397, base_cases=144418`
- Exhaustive differential test: `graph_put_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_put_law_certificate)'`
- Property differential test: `randomized_graph_put_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_graph_put_law_differential)'`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-inst/src/graph_complement.rs`
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/support/graph_put_contract.rs`
- File: `crates/panproto-lens/tests/reference_graph_put_contract.rs`
- File: `crates/panproto-inst/src/segment/ids.rs`
- File: `crates/panproto-inst/src/identity.rs`

## The graph put domain and restoration, and the cascade on the Delta fragment {#L-lenses-4}

### Statement

For a lens $\ell$, a complement $c$ produced by $\operatorname{get}_\ell$ and a view $v$, the put-domain predicate returns every violation of the following clauses, sorted by report order, and $v \in D_\ell(c)$ exactly when it returns none:

1. `IdCollision`, a view node or edge whose id is a dropped id;
2. `SynthesizedEdited`, a synthesized object changed in the view, held by it while an endpoint of its chain is missing (get of no source synthesizes such an object), or missing from it while both endpoints of its chain remain;
3. the edge back-mapping: a non-synthesized view edge maps back to its recorded label when `original_edges` records it with the same endpoints, else to the unique source edge whose fate keeps its label and which runs from the restored anchor of its source endpoint to the restored anchor of its target endpoint (each a preimage of that endpoint's view anchor: the recorded anchor when its image is the view anchor, else the anchor's unique preimage), so that the restored edge is an edge of the source schema between its restored endpoints even where a migration merges several source vertices into one, and otherwise refuses with `ContractedEdgeInserted` (when the endpoints form a planned pair resolving to its label) or `UnrepresentableViewEdge`; a fan edge maps back through its hyper-edge's labels;
4. `AmbiguousReverseAnchor`, a view-added or re-anchored node whose anchor has no preimage or more than one, carrying the preimages as its candidates (none for an anchor at a target vertex no surviving source vertex reaches);
5. `SurvivalPredicateFails` and `SurvivalPredicateRefused`, read on one get of the restored source: when get returns, each restored view node it does not keep is `SurvivalPredicateFails`, and when get refuses, the clause reports that one refusal and nothing else (except a pair get finds no edge for where clause (10) reports a dropped edge restored at a moved endpoint, which is that clause's), as `SurvivalPredicateRefused` at the element the refusal names (an edge for a refusal at the edge stage, a node otherwise, node `0` when it names none), carrying a survival predicate's typed refusal as it is and any other refusal as `EvaluationFailed` with that refusal's message;
6. `TransformNotInvertible` and `DerivedCellEdited`, read on the replay of the transforms at each restored view node, one node at a time, whether get of the restored source returns or refuses and whether or not it keeps the node, comparing presence exactly and present values under value equivalence. The coordinates compared and their two refusals are those of the baseline-and-pullback rule below. A node whose own transforms refuse the restored source has no replay, and the clause reports nothing at it; a node clause (11) refuses reports that clause instead;
7. `DuplicateKey` and `MissingRequiredCell`, read on the uniqueness keys (roles `Primary`, `Unique` and `Identifier`) of the source schema: a key buckets the non-fan elements of its vertex whose key tuple is complete (an absent or `Null` part is SQL NULL) and, under a `Within` scope, that have a scope element, by the shared keying kernel's bytes under the key's declared equality; a primary key also reports `MissingRequiredCell` for each absent part of a restored view element;
8. `MalformedFan`;
9. `KeyRefused`, a uniqueness key whose keying the kernel refuses at some bucketed element, for instance a value that is, or contains, a temporal without canonical bytes. The reason is the refusal at the least such element, at its first refused part, and the key then reports no `DuplicateKey`, since its equality is undefined. On a table lens a named SQL collation is not a `KeyRefused`: table restoration reports it as unresolved named-collation evidence, as before;
10. `ResidueEndpointMoved`, on graphs and trees: a dropped edge whose label is an edge $e$ of the source schema, which put would restore at a view node, of an id that is not dropped, whose restored anchor is not the endpoint of $e$ there. The refusal names the node, $e$ and the anchor. On tables, both rows of a recorded dropped pair must be present to apply the clause. The refusal names each row restored in a table different from its endpoint, together with the schema edge and the restored table. Removing either row removes the pair by the usual cascade;
11. `CaseBranchSwitched`, on every shape: a restored view node or row whose replay differs from the view and selects, at the first case at which the two runs differ, another branch than the baseline run that put pulled it back through. The refusal names both branches, `None` for no branch, and replaces the node's clause (6) refusals.

The structural clauses read the original view and complement. We call the filtered state read by the later clauses the **restorable counterfactual**. It retains what put can still restore without erasing the structural violations already found: it is the source put restores from the original view and complement, without the view nodes that have no single source anchor (with their incident edges) and without the view edges that have no single source label. A node with an edit that clause (6) refuses is in it, with the fields and value put restores it to. In particular, a colliding view object is treated as the source representative at its reused id; [L-lenses-5](#L-lenses-5) specifies the tree counterfactual needed to realize that rule without retaining shadowed source residue. On the domain, put restores: the non-synthesized view nodes with their recorded anchors (when the recorded anchor's image is the view anchor), fields and values, the dropped nodes, the view edges with their mapped-back labels, and the dropped edges minus the cascade, which removes the dropped edges incident to a surviving source node absent from the view. On the Delta fragment, for every source $s$ with $\operatorname{get}_\ell(s) = (v, c)$ and every endpoint-closed $v' \subseteq v$ that lies in $D_\ell(c)$, $r = \operatorname{put}_\ell(v', c)$ is the largest endpoint-closed subinstance of $s$ whose view is $v'$, and every endpoint-closed subinstance $t \subseteq s$ whose view is a subinstance of $v'$ is a subinstance of $r$.

Field restoration follows the **baseline-and-pullback rule (BPR)**. Put first reconstructs a baseline source from the view and complement, then evaluates the transforms at each restored source anchor. Only the selected branch of a `Case` contributes operations. When every predicate of a case reads only fields of the node that no transform of the node's program writes, drops or renames, the baseline takes those fields' presence and value from the view, so the baseline run selects the branch the view shows ([L-lenses-29](#L-lenses-29)); any other case selects on the recorded source. A default that finds its field already present and a rename whose source field is absent make no write; edits to these coordinates remain independent unless another executed operation affects them. Put preserves the edited presence and value of independent coordinates and carries edits with registered inverses back through the executed operations. An inverse is evaluated at the element whose edit it carries back, the root as any other, and its graph builtins read the source the element's baseline run read: on a graph or a table the restored baseline, on a tree the source structure $\bar w$ of [L-lenses-5](#L-lenses-5) (definition 3), whatever contents the search of a field a child holds tries, and for an inserted table row, which has no baseline, the restored source with every inserted row's view cells at their writers. It then recomputes the forward result and checks every coordinate written or erased by either the baseline run or this replay, including fields removed by `DropField` or `KeepFields`. A branch change that prevents the replay from reproducing the view is thus a typed refusal, `CaseBranchSwitched` by clause (11). A node's own value and an ordinary field named `__value__` remain separate coordinates throughout. A coordinate at which the replay differs from the view is refused as `DerivedCellEdited` when a computation or a default made its value, that is, when the last operation of the baseline run and the replay to write or erase it, passing over the rewrites (`ApplyExpr`) that carry a value on, is a computation or a default, and as `TransformNotInvertible` otherwise. At one node the refusals are listed in the order of those last operations, the latest first.

The transforms of a node may read other nodes, so they may refuse the baseline source at a node and not the restored source. A baseline run that refuses has executed no operation through which an edit could be carried back: the node keeps its baseline fields and value, the run itself is not a violation, and the replay alone decides the node. Every coordinate at which that replay differs from the view is refused, and one that no operation of the replay writes or erases is `TransformNotInvertible`, since no executed operation carries its edit back. A view whose shown payload the replay reproduces is admitted there, which is what `PutGet` asks.

When an executed operation writes a node's own value, an edit with the same presence and, when present, the same canonical value identity as the baseline output retains the baseline source value exactly. A changed value is carried through the executed own-value inverses in reverse order when every such writer has an inverse and each inverse evaluation succeeds. Otherwise, the baseline remains authoritative and forward replay determines whether the edit is admitted.

### Outside the domain

A view with any violation of clauses (1) to (11) is outside $D_\ell(c)$; put refuses with `PutDomain` and the first violation, and the predicate returns the full sorted list. In particular a view whose restoration lies outside the domain of get is outside $D_\ell(c)$: `PutGet` requires get of the restored source to return the view, so put cannot accept a view whose restored source get refuses, and it refuses it with clause (5)'s `SurvivalPredicateRefused` rather than returning a source no get reads. A complement from another lens is refused by envelope verification first ([L-lenses-3](#L-lenses-3)). The cascade statement is made only on the Delta fragment and only for deletion-only edits $v' \subseteq v$ that remain inside $D_\ell(c)$. The cascade still runs outside this fragment, but the largest-preimage reading is not claimed.

### Definitions used

Lens, put domain, report order, subinstance, endpoint closed and the Delta fragment are defined at the head of this page. The view of $t$ means the first component of $\operatorname{get}_\ell(t)$.

### Proof

1. The predicate evaluates the structural clauses over every view element, evaluates the remaining clauses on the restorable counterfactual, and collects all violations before checked put makes a decision. It then applies the report comparator from the head of this page with a stable sort and removes exact repeats within each comparator-equivalent run. This includes a repeat separated before sorting by another violation with the same comparator keys. Restoration by checked put runs only when the resulting report is empty (definition of the predicate and of checked put). The clauses are exactly (1) to (11).
2. Clause (5) runs get on the restored source once. When get returns, the clause compares its kept nodes with the restored view nodes; when get refuses, the clause reports that refusal as stated and no restored source is returned, so every source put returns is one get reads, which is the premise of `PutGet`. Clause (6) evaluates the transforms of each restored view node on the restored source by itself. Stage 0 of get evaluates the same transforms on the same source, so where get returns, the replay of a node it keeps is the payload get gives that node. The comparison needs neither the other stages of get nor the node's survival, so a refusal of get at any stage, and a node get does not keep, leave every edited derived coordinate reported. A malformed fan is left to clause (8), which reports every fan violation of the restored source, and a pair get finds no edge for because a dropped edge is restored at a moved endpoint is left to clause (10), which names that endpoint.
3. Graph restoration keeps a colliding view node in the restorable part, so the visible node occupies the dropped node's id when the later clauses inspect the counterfactual source. It leaves out only a node with no single source anchor, together with its incident edges, or an edge with no single source label; the anchors and labels are those clauses (3) and (4) read off the original view. Restoration then builds the source from the remaining view nodes, the dropped nodes, the mapped-back view edges and the dropped edges, and removes the cascade (definition of restoration). Each mapped-back label exists because clause (3) admitted the edge. The native tree implementation realizes the same collision rule by the residue transformation proved in [L-lenses-5](#L-lenses-5). For payload coordinates, clause (6) compares presence and value on the union of the baseline and replayed writes and erasures. Coordinates outside that union retain the view's edited presence and value, and replay leaves them unchanged. Thus an admitted branch change cannot silently discard a field or own-value edit. At a node whose baseline run refuses there are no baseline writes and erasures and the restored payload is the baseline's, so clause (6) compares every coordinate there. In both cases a node without a clause (6) violation whose transforms do not refuse the restored source has a replay equal to its view payload, so when get keeps it, get of the restored source shows it as the view does.
4. Now let $\ell$ be on the Delta fragment. Then get keeps a node exactly when its anchor is a surviving vertex, keeps an edge exactly when both endpoints are kept and its label is a surviving edge, changes no anchor, field, value or label, and synthesizes nothing (definition of get with no remap, resolver, expansion, fan resolver, predicate or transform). So $c$ records no `original_*` entry, `dropped_nodes` is the set of nodes with a non-surviving anchor, and `dropped_edges` is the set of edges not kept.
5. Let $v' \subseteq v$ be endpoint closed and suppose $v' \in D_\ell(c)$. This premise includes the key, required-cell and fan clauses, which a deletion can violate even when $s$ is valid. The structural clauses can also be read directly: $v'$ uses only ids of $v$, no synthesized object exists on the Delta fragment, and every edge maps back to its own uniquely surviving label. Clause (10) reports nothing, since $v'$ changes no anchor and the edges of $s$ join nodes of their endpoints. Thus, put defines $r = \operatorname{put}_\ell(v', c)$.
6. By step 3, $r$ consists of the nodes of $v'$, the dropped nodes, the edges of $v'$, and the dropped edges not incident to a node of $v$ absent from $v'$. Every element of $r$ is an element of $s$ with the same content (step 4), and $r$ is endpoint closed: a kept dropped edge has no endpoint among the removed surviving nodes, and its other endpoints are dropped nodes or nodes of $v'$.
7. The view of $r$ is $v'$: the kept nodes of $r$ are those with a surviving anchor, which are the nodes of $v'$ (dropped nodes have non-surviving anchors by step 4); the kept edges of $r$ are those with both endpoints kept and a surviving label, which are the edges of $v'$ together with any dropped edge between two nodes of $v'$ with a surviving label. Such a dropped edge would have been kept by get on $s$ (its endpoints are in $v \supseteq v'$ and its label survives), contradicting step 4, so there is none.
8. Universal property: let $t \subseteq s$ be endpoint closed with view $w \subseteq v'$. A node $x$ of $t$ with a surviving anchor is in $w$, hence in $v'$, hence in $r$; a node with a non-surviving anchor is a dropped node, hence in $r$. An edge $e$ of $t$ kept by get on $t$ is in $w \subseteq v'$, hence in $r$. An edge $e$ of $t$ not kept is a dropped edge of $s$ (a non-surviving label or a non-surviving endpoint gives the same verdict in $s$); it is missing from $r$ only if it is incident to a node $y$ of $v$ absent from $v'$. But $y$ is an endpoint of $e$, so $y$ is in $t$ (endpoint closure) with a surviving anchor, so $y \in w \subseteq v'$, a contradiction. Hence $t \subseteq r$.
9. Largest: $r$ is itself an endpoint-closed subinstance of $s$ with view $v'$ (steps 6 and 7), and by step 8 every endpoint-closed subinstance with view $v'$ is contained in $r$. A largest element is unique, so $r$ is the largest exact preimage.

### Executable counterpart

- Law ID: `lenses.l4`
- Regression differential test: `declared_transform_conditional_defaults_track_actual_writes; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_conditional_defaults_track_actual_writes)'`
- Regression differential test: `declared_transform_attribute_edges_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_attribute_edges_agree_with_the_reference)'`
- Regression differential test: `declared_transform_wrappers_preserve_their_active_field_domain; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_wrappers_preserve_their_active_field_domain)'`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_graph_put_cascade_law_case; bound: named_domain_families=12, graph_stage_states=144397, delta_deletion_edits=604, within_delta_edits_fixtures=2, within_delta_edits_sources=133, nested_subinstance_probes=5792, cases=145013`
- Exhaustive differential test: `graph_put_domain_and_cascade_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_put_domain_and_cascade_law_certificate)'`
- Property differential test: `randomized_graph_put_domain_and_cascade_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_graph_put_domain_and_cascade_differential)'`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_replay_refusal_case; bound: refusal_stages=6, field_edits=7, edited_nodes=2, hidden_states=2, cases=588`
- Exhaustive differential test: `every_edited_derived_field_is_reported_beside_the_refusal_of_the_next_get; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=every_edited_derived_field_is_reported_beside_the_refusal_of_the_next_get)'`
- Property differential test: `randomized_replay_refusal_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_replay_refusal_differential)'`
- Regression differential test: `a_refusing_baseline_run_leaves_the_replay_to_decide_the_node; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=a_refusing_baseline_run_leaves_the_replay_to_decide_the_node)'`
- Regression differential test: `graph_put_refuses_key_values_without_canonical_bytes_like_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_put_refuses_key_values_without_canonical_bytes_like_the_reference)'`
- Regression differential test: `graph_put_key_clause_agrees_with_the_reference_on_declared_semantics; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_put_key_clause_agrees_with_the_reference_on_declared_semantics)'`
- File: `crates/panproto-inst/src/key.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-inst/src/graph_complement.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`

## The tree put domain refuses what the graph put domain refuses {#L-lenses-5}

### Statement

Tree put runs a native tree put-domain predicate before restoring and reports the corresponding `PutDomainError` variants of graph put. These include `IdCollision` for a view node that reuses a dropped node's id and `AmbiguousReverseAnchor` for a view-added or re-anchored node whose anchor has several preimages. The native production predicate and the private reference law adapter name an arc by `ViewRef::Arc { parent, child }`. The public reference tree operations and the representation square retain the stable graph-coordinate API, which reports `ViewRef::Edge(id)`. These coordinates are not literally equal; the square compares reports only after applying the durable-embedding graph projection. A reparented synthesized arc has both its original and current arc as native witnesses. A sibling-order refusal uses the least synthesis key and arc natively, while the public projection uses the least embedded edge id. The tree complement records a surviving node's source anchor exactly when the unique reverse vertex map would not return it. Tree put applies that recorded anchor only when its image under the vertex map equals the node's view anchor. Thus, a view relabel is kept rather than reverted. The complement also records the source arc order and the contracted or expanded arcs that the view alone does not identify. It records, too, the position of every view node as get produced it: the root with its anchor, or a parent, an edge and the node's index among that parent's children on that edge in arc order. These positions are bookkeeping rather than residue, since they are a function of the view. A view read back from a serialization that keeps no node ids, such as JSON, is numbered afresh by its reader, while the complement keys its residue by the ids get assigned. A serialized put therefore aligns the parsed view to the recorded positions before it puts. Walking the view from its root, a node takes the id recorded at its position when its parent took its own recorded id, and every other node, an insertion or a node below one, takes a fresh id at or above the complement's id floor and above every recorded id. A recorded node whose position the view does not fill is absent, which put reads as a deletion. Alignment refuses, with a typed refusal, a complement that records no positions, positions that name no single root or one position twice, and a view rooted at another vertex than the recorded root. Put itself is unchanged: it takes the view with the ids get assigned, and its refusals and laws are those stated here. The reference tree complement records the same positions and defines the same alignment, and the two agree on every bounded tree carrier, edited and inserted serialized views included. Its identity envelope records `ComplementShape::WType`, and tree put verifies that envelope against the lens before reading the domain. This envelope is distinct from the `ComplementShape::Graph` envelope used along the graph route. For nonfan schemas in the certified tree domain (the lens keeps the tree shape and the root survives) and lenses whose programs rewrite no field that a child holds (no `ApplyExpr` key of a vertex is the column of one of its outgoing edges), tree get and put agree with graph get and put on the tree's graph form. Where a program does rewrite such a field the two differ: tree get writes the result onto the child when the child holds a scalar, while graph get leaves it among the node's own fields; the tree complement then also records what clause (C2) below requires.

**Fields that children hold.** A record read from JSON holds each field as a child of the record's node. A rewrite of such a field reads the child, so the field is one coordinate of the record, whose value get shows on the child or among the record's own fields. Let $\ell$ be a tree lens in the certified tree domain whose children have no value transforms of their own, $s$ a schema-valid source (definition 11) on which get succeeds, and $(v, c) = \operatorname{get}_\ell(s)$. Then:

1. (GetPut) $\operatorname{put}_\ell(v, c) = s$, and, where JSON holds both $s$ and $v$ as they are ($s$ written as JSON and read back is $s$ again, and $v$ written as JSON and read back as the JSON put entry point reads it, the serialized form $\sigma(v)$ of definition 6 below, is $v$ again), that entry point, given $v$ written as JSON, returns $s$ written as JSON (step 15). JSON need not hold either. It does not hold a source record that holds as its own field a key its schema gives a child edge, which it writes as that child; nor a view whose field get left on a record holds a value the schema types otherwise at that key (an empty record or list, or a record with a `$type`, under a key typed as a scalar), which it reads back otherwise; nor a view that holds a field over, or made of, a child that holds a discriminator and no value (an atproto `blob`, or a record with a `$type`), which no record of the complement gives back (definition 5). Of such views put through JSON may refuse the unedited view or return another source; of 1,322 sources JSON holds as they are (907 drawn at random, the others written by hand or generated in loops), it returned the source for all 723 whose views JSON holds as they are, and for 389 of the 599 others. This holds wherever no other source shares $s$'s view and complement in the route's representation (step 16): by the restoration lemma (step 16), which steps 12 to 15 prove, put proposes $s$, and the gate returns it. A view whose source put never proposes is put as an edited one; by the lemma, the unedited view of a source is never such a view.
2. (PutGet) For every view $w$ put accepts in memory, $\operatorname{get}_\ell(\operatorname{put}_\ell(w, c))$ equals $w$ as definition 10 states; for every JSON view $J$ put accepts, the source it returns, written as JSON and read back, has a get whose JSON is $J$ as the target schema's reader and writer give it. This holds by construction for tree put, graph put, table put and the JSON put entry points, each of which ends with the gate of step 16, whatever source put proposed, and for `EditLens::put_edit`, which commits only the source whole-state tree put returns and checks that get of it is the edited view node for node.
3. (Domain) Put accepts $w$ exactly when a candidate of step 16, each a source the procedure of definition 7 admits, passes the gate. In memory the gate passes no candidate for a view that holds on a childless child a field its parent does not hold and get would write on the parent (definition 10), though the procedure may admit one; the JSON route, where the two are one key, reads such a view. The procedure can miss a solution: on the bounded carrier below, eight views have a combination of candidates that put would admit and the procedure does not reach. Each of them has guards that read each other's results, and put refuses each. The smallest is the program $[\texttt{case } m = 1 \Rightarrow n := n + 1,\ \texttt{case } n = 4 \Rightarrow m := m + 10]$ (each with its inverse) over $\{n: 3, m: 1\}$, whose view edited to $\{n: 4, m: 1\}$ is one of the eight, for which $\{n: 4, m: -9\}$ is admitted. The procedure also inverts no operation that declares no inverse: its candidates carry a shown value back through such an operation unchanged (definition 7.1), so where only a preimage under it gives an edit, put refuses though a source exists. A rewrite without an inverse that maps several values to one, following computations of the same field, is one case: $[a := a + 1,\ a := 3a,\ a := a \bmod 4]$ (the computations with their inverses, the remainder truncated) over $\{a: -3\}$, viewed as $\{a: -2\}$ and edited to $\{a: -1\}$, is refused, though $\{a: -12\}$ gives it. A computation of a field from another without an inverse is another: $[t := u + 1,\ u := u \bmod 4,\ t := t + u]$ (the last with its inverse $t - u$, the first two without) over $\{u: 8\}$, viewed as $\{t: 9, u: 0\}$ and edited to $\{t: 1, u: 0\}$, is refused with `DerivedCellEdited`, though $\{u: 0\}$ gives it. The reference (`panproto_reference::lens::child_put`) implements the procedure independently on records, and the differential below compares the two: in memory, put returns the reference's source wherever the reference puts a view, but for views that get of the reference's source shows otherwise (definition 10), which put refuses there and the JSON route puts to the reference's source. No source's get shows most of these. For the rest, the procedure admits, by definition 8, which reads what a view shows up to where a field is held, a source whose get shows the view otherwise; the gate refuses it, the procedure stops, and put refuses a view that another source shows. One case is the program $[m := 2m,\ \texttt{rename } n \to k,\ n := (0 \text{ if } n \text{ is null, else } n)]$ (the last with its inverse, null if $n = 0$ and $n$ otherwise) over $\{m: 3\}$, viewed as $\{m: 6\}$ and edited in memory to add a child $n: 0$, which the source with $n: 0$ gives. The differential counts those that a source the reference admits shows; a search over other sources finds a few more. On the JSON route the differential checks the laws and counts where the two read a key differently: the JSON route reads a key that a computation or a default of the record's program writes as that field (`fold_computed_children_into_fields`), the reference as the child of that name, so on a few edited serialized views one refuses what the other puts, or the two return different sources; the counts are pinned by the tests.
4. (Stages) Let $\ell$ be a lens of stages $\ell_1, \dots, \ell_k$ with $k \ge 2$ (`StagedLens`), the target schema of each stage the source schema of the next. Get runs the stages in order, $(v_i, c_i) = \operatorname{get}_{\ell_i}(v_{i-1})$ with $v_0 = s$, and gives the view $v_k$ and the complement $c = (c_1, \dots, c_k)$. Put runs the puts of the stages from the last, each on the source the stage after it returned, and returns the source only once get of every stage in order shows the view again: in memory as the gate compares a view (step 16), the nodes the last stage synthesized matched by their synthesis keys; through JSON, where each stage is put through its JSON entry point and the source it returns, written by its schema, is the view of the stage before, as the JSON entry point compares a view. Let each $\ell_i$, with the source $v_{i-1}$, satisfy what this paragraph asks of $\ell$ and $s$. Then (GetPut) $\operatorname{put}_\ell(v_k, c) = s$, and where JSON holds $s$ and every $v_i$ as they are, the JSON put of $\ell$, given $v_k$ written as JSON, returns $s$ written as JSON; and (PutGet) holds of $\ell$ as statement 2 states it, in memory and through JSON. JSON may hold $s$ and $v_k$ and not a view between them. Let $\ell_1$ rewrite $n$ to $0$ where it is null (its inverse null where $n = 0$ and $n$ otherwise) and $\ell_2$ rewrite $n$ to $n + 1$ and then drop the field it wrote. The first view of $\{n: \text{null}, m: 1\}$ holds $n$ as $0$ on the record and as null on its child, which JSON writes as one key; put in memory returns the source of its unedited view, and the JSON put refuses that view. The check of the whole lens is needed: from the source $\{n: 3, m: 1\}$, each stage puts the view $\{n: 0, m: 1\}$ through JSON, the two together giving $\{n: \text{null}, m: 1\}$, whose get through both stages in memory shows $n$ as null, and the JSON put of $\ell$ refuses the view.

### Outside the domain

A tree view outside the put domain: tree put refuses with `PutDomain` and the first violation. A lens that drops an edge between two surviving vertices is outside the tree lens's domain, where the graph keeps the endpoints and drops the edge while the tree would drop the subtree; tree get is not claimed to agree there (the reference returns no result). A source whose root is pruned is refused with `RootPruned` and falls back to the graph path in dispatch ([L-lenses-17](#L-lenses-17)). The broad bounded lens carrier shared by the graph and tree routes excludes fan schemas. The [L-lenses-5](#L-lenses-5) certificate adds one focused malformed-fan boundary for the tree put domain; [L-lenses-17](#L-lenses-17) states the representation theorem on its exact common domain, including representable fans.

### Definitions used

Lens, put domain and report order are defined at the head of this page; the clauses are those of [L-lenses-4](#L-lenses-4). The graph form of a tree is its embedding with arcs as edges and fans reified.

The statements on fields that children hold use these definitions.

1. *Column.* The column of an edge is its name, or its target vertex when it has none. The children of a node of column $k$ are the targets of its arcs whose edge has column $k$.
2. *Content and shown value.* The content of a node is its own value (`Present`, `Null`, `Absent` or none) with its own fields. The value a childless node shows is its present value; null when its value is `Null` or `Absent`; the empty list when it has no value and is list-shaped; and otherwise the record of its fields.
3. *Coordinate.* Let $w$ be a view, $\bar w$ its source structure (the view's nodes under their restored source anchors with their recorded fields, the dropped nodes, and the source arcs, before any field is restored), $p$ a node of $w$ with source anchor $A$, and $k$ a key that an `ApplyExpr` of the program of $A$ rewrites, or that a `ComputeField` with an inverse computes from $k$ alone where every other operation of the program that may write $k$ is such a computation or an `ApplyExpr`, in any branch of a `Case` and under no path or an empty one. When $p$ has exactly one child $d$ of column $k$ in $\bar w$, $d$ is a childless node of $w$, neither $p$ nor $d$ was synthesized, and $p$ holds no field $k$ in $w$ when the arc of $w$ into $d$ leaves $p$ with column $k$, then $(p, k, d)$ is a **coordinate** of $w$. It **collapses** when that arc leaves $p$ with column $k$: a serialization then shows $p$'s field $k$ and the child under one key. Its **shown value** $\operatorname{shown}(q)$ is the value $d$ shows in $w$.
4. *Run and outcome.* The run of a node's program on a source executes its operations in order, as get does, except that an `ApplyExpr` whose value a child holds and that does not evaluate leaves the value as it is and counts as having run. The operations that made a key's value out of its child's are the `ApplyExpr` operations on the key from the one that read the child on, and the `ComputeField` operations with an inverse that compute the key from its own value; a rename, drop, overwrite or computation of the key from anything else ends them. Get writes the result onto the child when they began with a read of the child and the child holds a present value, and leaves it among the node's own fields otherwise. The **outcome** of a source at a coordinate $q = (p, k, d)$ is the value get shows there: the value written onto $d$; the value left among $p$'s fields when $q$ collapses; else the value $d$ shows. It is undefined when the run fails or a rewrite of $k$ did not evaluate.
5. *Records* (clause (C) of get). Get records the source content of $d$ (its value, and its fields when it has no value) for every coordinate $(p, k, d)$ of $v$ on which an operation of definition 4 that made $k$'s value ran, when (C1) the view's child has another content than the source's; (C2) the result is left among $p$'s fields and $q$ collapses; or (C3) carrying $\operatorname{shown}(q)$ back through the inverses of the operations that made it (definition 7.1) gives another value, or one of those inverses does not evaluate. (C4) Get also records the source content of every childless child $d$ of a node $p$, the only child of its column $k$ and $p$'s child in the source, where $p$'s own fields in $v$ hold $k$: a field written over the child, which a serialization presents on the child. Values are compared by canonical bytes and presences exactly. A child that has a discriminator and no value is not recorded. A record applies to a coordinate of a view $w$ when the complement records $d$'s source parent as $p$ and, where it records $d$'s position, the arc of $w$ into $d$ has the recorded parent and edge.
6. *Serialized form.* $\sigma(w)$ is $w$ written as JSON and read back, aligned and folded as a serialized put entry point does: each collapsing coordinate's child holds what $p$'s field $k$ showed, which $p$ no longer holds. A child recorded by (C4) whose parent $p$ holds no field $k$, where $k$ is a key that a computation, a default or a rename of $p$'s program writes and not a coordinate's, is **given back** when $p$ takes the value the child shows as its field $k$ and the child takes its recorded content, which is what get shows in memory; step 16 says in which order put reads a view with its children given back and as it holds them.
7. *Procedure.* (7.1) The **candidates** of a coordinate after a tried source are, without repeats: (a) $\operatorname{shown}(q)$ carried back through the inverses of the operations that made $k$'s value in that source's run, last first, each evaluated with $k$ bound to the value so far beside the values the view shows in $p$'s other children, an operation without an inverse or whose inverse does not evaluate passing the value on; (b) the content $d$ holds in the view; (c) $\operatorname{shown}(q)$ carried back through the inverse of each operation with one that ran on $k$ alone, last first, where it evaluates. A value is held as a record of fields when the record (else the view's child) held one. (7.2) The first source tried holds each coordinate at its recorded content, or at its view content when it has none. A coordinate is **edited** when it has no record or the outcome of that source is not its shown value. When none is, put admits that source or refuses. (7.3) Otherwise, in rounds: first every edited coordinate takes its first candidate under the first source; then each edited coordinate whose outcome is not its shown value takes its candidate after the one it holds (the first, after the last), all at once; when all are reproduced and the source is not admitted, every edited coordinate does so. A round ends the search when it would try a source it has tried (7.7), and the search ends after $(m + 2)\,e + 2$ sources, the first source among them, each of which it checks for admission, where $e$ is the number of edited coordinates and $m$ the most operations with an inverse that write one key. (7.4) When that search admits nothing, a second search runs in the same way except that each round moves only the first coordinate that would move, in ascending parent and key, and it ends after $(m + 2)\,e\,(e + 1) + 2$ sources. (7.5) When neither admits anything, the coordinates that a tried source did not reproduce and that were not edited are counted as edited, and both searches start again from the first source, until there are none; then, once, with every coordinate counted as edited. (7.6) *Parts.* The fields of an element are those it and its children hold and those its program may write. A name an expression reads binds, as the expression's environment binds it, the field of that name, the field it qualifies under `attrs.` (other than `attrs`, `name`, `$type` and `parents`), and the field `attrs`, whose entries it binds under their qualified names and under their own where no field has it. An operation **joins** the fields its names bind with the fields it may write, where its names bind any: its names are the free variables of its expressions (an inverse is not run forward), the key an `ApplyExpr` binds, the field a rename moves, the field whose presence decides whether `AddField` writes, and, for a `Case`, what its predicates and branches read; one that reads `self`, or removes fields it does not name depending on a field, joins every field of its element. A survival predicate joins the fields it reads. A field read that a structural child holds joins every coordinate below that child, whose values the child's binding is made of. An expression that applies a graph builtin, or names one as a value, reads the identities, anchors, edges and own fields of elements, not their values: it joins the coordinates whose children hold a record as fields and those whose parents hold fields of their own. The **parts** are the classes of the coordinates, a coordinate standing for its key at its parent; every coordinate is in one part where the source schema declares a uniqueness key. With one part, put is the search of 7.2 to 7.5. Otherwise each part with an edited coordinate is searched as in 7.3 to 7.5 over its own coordinates, in the subtree of its parent $p$ where it has one parent and is not **exposed**, on the whole tree otherwise, every other coordinate holding its content in the first source, and a source it tries is accepted when the part's coordinates are reproduced and its transforms evaluate. A part whose coordinates the first source reproduces, each edited one at its first candidate, keeps its first contents without a search, as the first round of its search would; and where every edited coordinate is so and the first source is admitted, put returns it. A graph builtin that a run in the subtree evaluates reads a node the subtree holds, and the arcs out of it, in the subtree, and any other node, and the arcs out of it, in the whole source structure with every coordinate at its content in the first source (for the runs of definition 4 on a tried source) or in the source restored from it (for the runs on the restored source). A part is **exposed** when some expression of the lens may read the fields of an element $a$ outside the subtree of $p$ that runs a program or a survival predicate and that is a proper ancestor of $p$, or, where a builtin can see a coordinate of the part, whose own expressions may read the fields of the children of a node in that subtree. A builtin can see a coordinate one of whose contents, its recorded content, its content in the view or its child's in the source structure, holds a record as fields, or whose parent holds fields of its own in the source structure or the view; it sees none whose every content is a value (19.0b). An expression may read the fields of the children of a node $N$ when it applies `edge`, `edges` or `children` to $N$ named by a literal id, of every node when it applies one of them to anything but a literal id or `"self"` or names a graph builtin as a value, and so it may read the fields of $a$ when it may read those of the children of $a$'s parent. Put refuses the view when a part accepts nothing, with the violations of 7.5. The source in which every part holds what its search accepted is tried whole, and put admits it when it is admitted. Where a parent's two subtrees hold different view nodes, or where that source is not admitted, put is the search of 7.2 to 7.5 over every coordinate. (7.7) A search ends when a round would try a source it has tried in that search. Every choice is made in a fixed order of the coordinates or for all of them at once, so the result does not depend on the order in which a map is iterated.
8. *Admission and $\approx$.* A tried source is admitted when every coordinate's outcome is its shown value and the put-domain clauses of [L-lenses-4](#L-lenses-4), read on that source, report nothing, a field that a collapsing coordinate leaves among $p$'s fields being compared with the value the child shows. A field left among $p$'s fields does not determine a source child of its name of which nothing is recorded when the operations that made it did not read the child's value, or the child holds a record as fields (which may have had a discriminator besides); such a coordinate is not reproduced. Two views are $\approx$ when they are equal after each collapsing coordinate that one holds on the child alone is held where the other holds it, the two showing the same value there.
9. *Environment.* The expression of an `ApplyExpr` on a key $k$ is evaluated with $k$ alone bound, to the value $p$ holds under $k$, else its child's. Every other expression at an element $p$ (of a `ComputeField`, a `Case` predicate or a survival predicate) is evaluated in an environment that binds: (9.1) each field of $p$, and each child of $p$ under its column where $p$ holds no field of that name, under its name, the value of a child that has children being made of its subtree; (9.2) each of these under `attrs.`$k$ as well, for a name $k$ other than `attrs`, `name`, `$type` and `parents`; (9.3) each entry $k$ of a record that the field `attrs` holds under `attrs.`$k$, and under $k$ where $p$ holds no field $k$; and (9.4) `self` to the record of all the values of 9.1. The evaluator reads the environment at the free variables of the expression only, a binder hiding the names it binds; it resolves a free variable the environment does not bind to the builtin of that name; and a graph builtin, applied or named, reads the identities, anchors and edges of the instance's elements, and `edge`, `edges` and `children` also the own fields of the children of the node they name, never a value: what it returns is a function of the structure (the nodes' ids and anchors and the arcs) and of those fields. An operation's other reads are the key an `ApplyExpr` binds, the field a rename moves and the field whose presence decides whether `AddField` writes. Definition 7.6 joins every free variable of an `ApplyExpr`'s expression as if it were bound, which only over-approximates what the expression reads.
10. *View equality.* The gate of step 16 decides whether the view $w'$ get shows of a candidate is the view $w$ put was given. It decides the law equivalence of the view's shape, the relation every law check of this chapter compares views by (`TreeShape::equivalent` and `GraphShape::equivalent` in `panproto_lens::lens_shape`, and `TableShape::equivalent`, which reads the graph forms of two table instances as `GraphShape::equivalent` reads graphs, defined from one function per shape that also names the first difference). On a tree route, the nodes get synthesized in each are matched by their synthesis keys, and every other node by its id; matched, $w$ and $w'$ are equal when they have the same root and schema root, the same nodes, each with the same anchor, discriminator, position, shape, annotations, value and fields, each parent the same children in the same order, each under the same schema edge, and the same fans. A value present as null is the null value, as instance validation and every serialization read both. Nothing else is identified: in particular, a view that holds on a childless child the field $k$ of its parent, the parent holding no field $k$, is another view than the one that holds $k$ on the parent, and since get holds a field it writes on the node it writes it on, no source's get shows the first. Only a serialization holds the two alike, under one key, and so only the JSON route below reads such a view. Values are equal under value equivalence, the equality the put-domain clauses use (clause 6 of [L-lenses-4](#L-lenses-4)): two floats are equal when they are equal as numbers, so `-0.0` equals `0.0`, as `serde_json` compares two floats, and a NaN equals a NaN; a list equals a list of equal items in the same order; a record, and an opaque value of one type, equals one with the same keys and equal values under them; and every other value equals only a value of its own kind with the same content, so an integer never equals a float. Get copies each of these parts from the source node into the view, and a view holds each, so put must give each back. A graph route compares in the same way, each node by its anchor, discriminator, position, shape, annotations, value and fields, the fields exactly and the value as on a tree, a value present as null being the null value, since a graph view holds no field on a child and no field is compared with a child's value, and each edge by its endpoints, its schema edge and its position, a fan edge (`hyper_label` or `hyper_parent`) by the kind and name of its schema edge alone. The vertices a fan edge's schema edge joins are those its endpoints' anchors select: graph put maps a fan edge back from those anchors (clause 3 of [L-lenses-4](#L-lenses-4), the fan labels), the reference's put among them, so two views that differ only there put to one source, and get labels the fan edge from the anchors, which are compared at the nodes. So a view that re-anchors a hyper-edge's member and keeps the label of the edge into it is the view that relabels it, and the gate admits the source the reference's put returns for it. Every other edge is put back under its label as it is, and compared by its whole label. A route that puts JSON $J$ reads the candidate's JSON back at the candidate's schema root, requires the view $w'$ get shows of it to be rooted at the vertex $J$ was read at, and compares the JSON the target schema's writer gives of $w'$ with $J$ as that writer gives it; so a candidate whose schema root is another vertex is refused even where its JSON reads back alike there. Left out, each for the reason given: (i) the ids get gives the nodes and edges it synthesizes, which each get numbers afresh from the complement's floor, so they name nothing of the data; (ii) the complement's identity envelope and the legacy fingerprint of the source schema, which belong to the complement and not to the view, and which put verifies before it runs; (iii) the interleaving of arcs of different parents in a tree's flat list of arcs, which encodes the per-parent sequences and nothing else; (iv) a tree's parent and child maps, which are computed from its arcs; (v) on the JSON route, what JSON does not carry (node ids, positions, shapes, annotations and the order of a record's fields), which no caller of that route can see.
11. *Schema-valid.* A source $s$ is schema-valid when clauses (7) to (9) of [L-lenses-4](#L-lenses-4), read on $s$ itself, report nothing: every uniqueness key of the source schema can key the elements it buckets and buckets no two alike, every required cell is present, and every fan is well formed. Get does not check these declarations; put reads them on the source it restores, so it may refuse even the unedited view of a source that violates them (for instance with `MissingRequiredCell` where a required field is absent), and statement 1 and the restoration lemma (step 16) do not speak of such a source.

### Proof

1. Tree put verifies the envelope, then runs its native structural pass on the original tree nodes, arcs, synthesis keys and contraction choices. It removes structurally unrestorable subtrees, reassembles the determined part, and runs the value, predicate, key, required-cell and fan checks on that restored tree. It applies the canonical stable sort and exact-repeat removal from the head of this page to the accumulated violations, and refuses with the first one (definition of tree put).
2. A view node whose id is a key of `dropped_nodes` is detected by the native structural pass, so the original report retains `IdCollision` for it. Before the restored-source clauses run, the implementation gathers every such node id into one ordered set and removes from an ephemeral complement only those dropped nodes and the residue directly incident on or dependent on them: dropped arcs and fans, contraction and parent choices, recorded arcs and arc order, original anchors, fields and values, contraction targets, colliding synthesized carriers, and synthesis keys that mention a colliding endpoint, holder or incident source edge. It scans the original source arc order once, deletes incident source edges, and rewrites each surviving `Expand.source_edge` to its rank in the retained order. Processing all collisions together makes the transformation deterministic; unrelated complement state, including noncolliding synthesized carriers and keys, is preserved. The independent reference performs the same simultaneous collision and dependency filtering on its graph complement. Its surviving `Expand.source_edge` values do not require reindexing because they are stable graph edge ids rather than source arc-order positions.
3. Clauses (5) and (6) of [L-lenses-4](#L-lenses-4) are read on the restored tree as they are on a graph: one tree get of it, and the replay of the transforms at each restored node by itself. Tree get has no view when the root's own predicate fails, so that failure is read on the graph form of the tree, which keeps and drops each node by itself; so is the get of a restorable counterfactual that is no rooted tree. On a lens that keeps the tree shape, a refusal of tree get is located by the graph form, with `ViewRef::Arc` for an edge, so the tree and its graph form name one element. A tree get that merges two fields of one node refuses at that node. The same structural pass constructs the reverse-anchor fibres and reports `AmbiguousReverseAnchor` for a view-added or re-anchored node with several preimages. Such a node and the view subtree below it are absent from the restorable counterfactual because put has no determined source anchor for them (step 1).
4. Tree get records a surviving node's source anchor exactly when the reverse vertex map does not return it (definition of tree get, the same recording rule as graph get, [L-lenses-2](#L-lenses-2) step 3); tree restoration applies the recorded anchor exactly when its image equals the view anchor, else the unique reverse anchor (definition of tree restoration). The structural synthesis checks still read the original complement. A synthesized reparent thus retains both its original and current native arc witnesses, while the sibling-order rule selects the least synthesis key and arc independently of discovery order.
5. On the nonfan tree lens domain, no edge between survivors is dropped. The graph restriction of the tree's graph form thus keeps exactly the arcs whose endpoints survive, and unique tree paths make its contraction choices equal to the native tree choices. The durable embedding maps an arc-local native witness to its public graph edge and applies the graph-specific minimum-edge rule to a sibling-order witness. After this explicit projection, the native structural and value passes of step 1 inspect the same restored nodes and source labels as graph restoration. Each route verifies its own shape-specific envelope. Thus their views, projected domain reports and restored sources agree under the embedding.

6. Call the association from each view node to its root or child position the *position map*. For a rooted tree, the root has one root position, and every other node has one parent arc. Counting that parent’s children separately for each edge in arc order gives each child a distinct index. Thus the position map records one id at each occupied position. Production and reference get record the same map on the common tree domain because step 5 gives the same root, anchors and ordered arcs. A reader’s renumbering preserves these positions when it preserves the root anchor, edge labels and sibling order.

7. Alignment traverses the parsed view breadth first, with children in arc order. The root receives the recorded root id. Inductively, suppose the assignments before a child agree in both implementations. If its parent received a recorded id, the parent id, edge and sibling index determine the same lookup in the position map. Both implementations assign the recorded child id when that lookup succeeds. Otherwise both mark the child fresh. Every descendant of a fresh child is also fresh: its parent has no recorded id with which to perform a lookup. The two traversals thus make identical recorded-or-fresh assignments at every reached node. Nodes outside the root walk, when present, follow in ascending input-id order and are fresh.

8. Recorded assignments are injective. The root id occurs only at its root position, distinct child positions name distinct recorded ids, and the inductive parent assignments keep child lookup keys distinct. Fresh allocation begins at the maximum of the complement’s node floor and the saturating successor floor of the recorded view, dropped and synthesized node ids; `u32::MAX` is the exhaustion sentinel. For complements just returned by get, these bounds agree in production and reference. Production’s `tree_id_floor` and the reference source-graph floor both reserve the source nodes on this nonfan domain. The keys of production’s synthesized-key map already occur among its synthesized node ids. The recorded source floor also covers retained source metadata. Allocation advances in traversal order. Each fresh id is thus distinct from every recorded id and every earlier fresh id, or allocation refuses with `IdsExhausted` before returning an aligned view.

9. Each implementation applies this injective renaming to node-map keys, stored node ids, arc endpoints, fan endpoints and the root. It preserves payloads, arc order, edge labels and fan labels. The results thus agree as trees. For an unedited get-view subjected only to a bijective renumbering, induction along the original root paths makes every position lookup succeed with its original id, so alignment recovers that view exactly. When the child of the last arc is a leaf outside every fan, deleting that child leaves its position unoccupied; appending its copy creates an unrecorded position and thus a fresh id. These are the deletion and insertion edits in the bounded certificate. An unoccupied recorded position contributes no node to the aligned view, so the existing put-domain and restoration rules treat that positional absence as a deletion, subject to their ordinary refusal conditions.

10. The production wrapper checks the complement’s lens identity before alignment. For the get-produced complements compared here, that check succeeds. If a rooted input is paired with no recorded positions, alignment returns `PositionsNotRecorded`; a recorded map with no single root or repeated child position returns `MalformedPositions`; a different root anchor returns `RootAnchorMismatch` with the recorded and found anchors. These checks precede fresh allocation. They follow directly from the position-index construction and root check, though the bounded carrier certificate does not exercise every malformed-map or exhausted-id case. After successful alignment, the serialized wrapper places each parent's synthesized arcs after its other arcs, in synthesis-key order, since a reader that orders children by schema edge records no order between a kept and a synthesized child; for a view get returned this is get's own order. Put is then the original operation on the renamed view and the original complement. Steps 1 through 5 thus determine its refusal report and restored source.
11. *Lemma.* For a coordinate $q = (p, k, d)$ of $v$ without a record, $d$'s content in $v$ equals its content in $s$. By definition 5, a coordinate of $v$ on which an `ApplyExpr` ran and that has no record fails (C1), so its child has the source's content; a coordinate on which none ran was not written by get (definition 4 writes only after a read), and a child get does not write keeps its content, the children having no transforms of their own. Renames of edges and contraction change the arc into $d$, not its content, and a view in which the arc differs from the recorded one has no record that applies (definition 5), so the lemma speaks only of $d$'s own content.
12. *The first source is $s$.* The recorded coordinates hold their recorded contents, which are the source contents (definition 5); the others hold their view contents, which are the source contents (step 11). The source structure of $v$ is $s$ apart from the coordinates' children and the restored fields ([L-lenses-4](#L-lenses-4), restoration), so the first source tried is $s$.
13. *No coordinate is edited by its outcome.* The run of $s$ is get's run, whose result $v$ shows (definition 4); so every outcome is its shown value.
14. *GetPut in memory.* If no coordinate lacks a record, nothing is edited (step 13) and put admits $s$, since the clauses of [L-lenses-4](#L-lenses-4), as the tree predicate reads them on $(v, c)$ with $s$ restored, report nothing. This is shown clause by clause on the tree route itself: the bridge to the graph route ([L-lenses-9](#L-lenses-9), which rests on step 5) is not used, since step 5 is stated for lenses whose tree and graph views agree, and a lens that rewrites a field a child holds is not one (step 18). (1) The ids of $v$ are those of the surviving nodes of $s$ and those get gave the objects it synthesized, which it allocates from the complement's floor, above every id of $s$; the dropped ids are those of the nodes of $s$ that did not survive; so no id of $v$ is dropped. (2) $v$ holds every synthesized object as get made it. (3) The complement records the contracted or expanded arcs that the view alone does not identify (the statement above), with their endpoints as $v$ holds them, and every other arc of $v$ is one the view identifies, whose source label the preimage rule returns; so every arc of $v$ maps back, to its arc in $s$. (4) No node of $v$ is added or re-anchored: each holds the anchor get gave it. (5) The restored source is $s$ (step 12), and the survival predicates of the nodes of $v$ held on $s$ and evaluated there, as get evaluated them. (6) The run of each program on $s$ is get's run (step 13), so no coordinate it writes or erases differs from $v$. (7) to (9) read on the restored source, which is $s$, and $s$ is schema-valid (definition 11), so they report nothing. Otherwise the coordinates without a record are edited. For each, (C3) failed, so every inverse evaluated and carried the shown value to itself, and candidate (a) is the view content, which is the source content (step 11); the coordinates with a record keep it. The first round therefore tries $s$ again (step 12), and put admits it as before. Searched by parts (definition 7.6), the first round of each part tries $s$ on the part's subtree, whose coordinates it reproduces (step 13), so the whole source tried is $s$, which put admits.
15. *GetPut through the serialization.* Let JSON hold $s$ and $v$ as they are (statement 1), so $\sigma(v) = v$. Every candidate step 16 proposes before the view as it holds it reads a field on a child that the serialized view shows there: a child (C4) records given back to a parent $p$ that holds no field $k$, or a child read as a field a rename moves. Since $\sigma(v) = v$ and get holds every field it writes on the node it writes it on, the serialized view shows no field on a child, every parent of a (C4) record holds its field $k$, and so every such candidate is $v$ restored as it holds it, $R(v, c)$, which is $s$ by the restoration lemma (step 16). Get of $s$, read back from its JSON, is get of $s$, since JSON holds $s$ as it is; it shows $v$, whose JSON is the view put was given, and gives back $c$. So the gate admits $s$, which reproduces the view and complement, and the JSON put entry point returns it. Where JSON does not hold $v$ as it is, $\sigma(v)$ differs from $v$, and nothing above applies: a child that holds a discriminator and no value is recorded by no clause (definition 5), and a value read back otherwise than get wrote it is another value. For instance, a rewrite $n := n$ of a `blob` field $n$, whose source child holds `$type` among its fields, shows $n$ without `$type`; `put` returns the source and `put_json` refuses the view.
16. *The gate.* Put proposes candidate sources: where a serialized view shows a field written over a source child on the child, the view read with every child (C4) records given back, then with those that show other than their record given back (one a serialization shows as its record does, an absent value as null, taking its record), each kept where the source holds at the nodes given back to only fields of its own the source held; then, where the view shows on a child a field that a rename moves to a key at which the source has no child, the view with each such child read as the field, with the children given back by each of the two readings above and with none, each kept the same way; then the view as it holds it, $R(w, c)$. A child is read as a field only under a key the program writes by a computation, a default or a rename and does not then remove: a field a later `DropField` or `KeepFields` removes is never shown, so no child presents it. A source is admitted by definition 7 before it is proposed. Tree put, graph put, table put and every JSON put entry point then end with one gate, and `EditLens::put_edit` commits only the source whole-state tree put returns through its gate, refusing where the source its translated edit gives is not that source node for node or get of it is not the edited view node for node. Get of a candidate, as the route hands it back, must show the view put was given, equal as definition 10 states: node by node and in order on a route that puts a tree, node and edge by node and edge on a route that puts a graph, and on the graph forms of the two instances, each row the node of its id and each pair an edge, on a route that puts a table, and as JSON on a route that puts JSON $J$, where the candidate is written as JSON and read back as a caller reads it; the JSON put entry points of every binding (Python, WASM, the C ABI and the CLI) are one function that ends this way. A candidate that fails is not returned; where none passes, put refuses with `ViewNotReproduced` at the first node and part that differ (a field, `__value__` for a node's own value and the other parts definition 10 compares, or the JSON path on the serialized route), a refusal of its own, since no transform need be involved; `TransformNotInvertible` stays the refusal of an edit a transform cannot carry back. Of the candidates that pass, put returns first one whose get also gives back $c$, compared field by field without the identity envelope and the legacy schema fingerprint; otherwise it returns the first candidate that passes. *PutGet* (statement 2) holds because the gate is the last step of each of those routes. *Restoration lemma.* For every schema-valid source $s$ (definition 11) on which get succeeds, with $(v, c) = \operatorname{get}_\ell(s)$, $R(v, c) = s$, so its get gives back $(v, c)$: $R$ runs the procedure of definition 7 on $v$ as it holds it, and steps 12 to 14 show that the procedure admits $s$, the first source it tries. On a route that puts JSON, where JSON holds $s$ and $v$ as they are, every candidate before the view as it holds it is $R(v, c)$ too (step 15), so the first candidate is $s$. The lemma is also checked over every corpus and over drawn programs and sources. *GetPut* (statement 1): where the lemma holds at $s$, $R(v, c)$ is a candidate whose get gives back $(v, c)$, so put returns a source $s'$ with $\operatorname{get}_\ell(s') = \operatorname{get}_\ell(s)$; where no other source shares them, $s' = s$. *Lemma (forced refusal).* Where two sources $s \neq s'$ have the same view and complement, no put satisfies GetPut for both, since $\operatorname{put}(\operatorname{get}(s)) = \operatorname{put}(\operatorname{get}(s'))$ is one source; put returns at most one of them. A view whose source put never proposes reproduces nothing and is put as an edited one, where only PutGet is promised: no complement records whether its view was edited, so put cannot refuse it on that ground.
17. *Termination and determinacy.* The first search tries at most $(m + 2)\,e + 2$ sources (definition 7.3) and the second at most $(m + 2)\,e\,(e + 1) + 2$ (definition 7.4), each counting its first source, so a run of both tries at most $(m + 2)\,e\,(e + 2) + 4$, which is at most $(e + 2)((m + 2)\,e + 2) = (m + 2)\,e\,(e + 2) + 2e + 4$. Each restart adds at least one coordinate to the edited ones, of which a part has finitely many, $c$, or makes every coordinate edited, which happens once (definition 7.5); so the search of a part runs at most $c + 1$ times, and with $e \le c$ it tries at most $A = (c + 1)(c + 2)((m + 2)\,c + 2)$ sources, the bound the changelog states. A part whose first source is admitted tries one. A search that would try a source it has tried ends (definition 7.7), and loses nothing by it: each round's source is a function of the source before it, so every later round would try a source it has tried, none of them admitted. Searched by parts, each part is searched once and the whole source tried once (definition 7.6). Every step is a function of the view, the complement and the program, and the coordinates of one round move together, so the result does not depend on any visiting order.
18. *Graph agreement.* The graph engine leaves every result among the node's own fields, so the tree and graph views differ exactly at coordinates whose result tree get writes onto the child; for a lens with none, steps 1 to 10 apply unchanged, since no coordinate exists.
19. *Parts.* (19.0) *Footprint lemma.* Every value an operation or a survival predicate at $p$ reads comes from a field or coordinate that definition 7.6 joins with what the operation writes. By definition 9 the evaluator reads only free variables, and a free variable $n$ is bound by one of four routes, each of which definition 7.6 covers: by 9.1, to the field or child $n$, which is among the fields $n$ binds; by 9.2, $n$ being `attrs.`$k$, to the field $k$, which it binds as well; by 9.3, to an entry of the field `attrs`, which a qualified name, and a name $p$ holds no field of, bind; by 9.4, `self`, which joins every field. A field that a child with children holds binds a value made of the child's subtree, and definition 7.6 joins every coordinate below that child. A free variable bound by none of the four is a builtin; a graph builtin reads only the own fields of elements (definition 9), which change with a coordinate's content only where its child holds a record as fields or its parent holds fields of its own, and those are the coordinates definition 7.6 joins it with. The other reads of definition 9 are among an operation's names by construction. An inverse, which restoration (at every restored node, the root as any other) and the candidates of 7.1 evaluate, reads through a graph builtin the source structure $\bar w$ alone ([L-lenses-4](#L-lenses-4)), which no tried content changes; its other reads are the value it carries back and the values the view and the complement give its element's fields or its parent's other children, so it reads no tried content but the one it carries back, a content its operation joins. (19.0a) *Subtree lemma.* Let $P$ be a part searched in the subtree $T$ of its parent $p$ (definition 7.6), $c$ an assignment of contents to $P$'s coordinates, and $W$ the whole source structure with $P$'s coordinates at $c$ and every other coordinate at its content in the first source. Then the run of every node $q$ of $T$ on the subtree source, with graph builtins read as definition 7.6 says, is its run in $W$, and likewise on the restored sources. (i) By definition 9, what a graph builtin returns is a function of the structure and of the own fields of the children of the node it names. (ii) No tried source changes the structure: definition 7 builds a tried source from the source structure $ar w$ by giving each coordinate's child a content (definition 2), a value with the child's own fields, and adds, removes and moves no node or arc; restoration (the baseline-and-pullback rule of [L-lenses-4](#L-lenses-4), run on the tried source as its baseline, whose runs definition 4 defines) likewise rewrites the fields and values of nodes the view holds. So the structure the subtree's runs read, inside $T$ from the subtree and outside it from the whole source structure, is $W$'s. (iii) Inside $T$ the subtree source holds $W$'s contents, since $P$'s coordinates are all in $T$. Outside $T$, the whole source at the first contents holds $W$'s contents, since every coordinate there is another part's and holds its first content in $W$ as well. The restored fields of a node $a$ outside $T$ are a function of $a$'s run (definition 4) by the baseline-and-pullback rule, and that run reads $a$'s fields and children, each child's subtree among them, and what its graph builtins read; it differs between the first source and $W$ only if $a$ is a proper ancestor of $p$, or if a graph builtin of $a$ reads the fields of the children of a node in $T$, since everything else it reads is outside $T$ and, by (ii) and the above, the same in both. Where $a$'s builtins read the fields of the children of a node in $T$, they see a content of the part only through a coordinate a builtin can see (19.0b): every content a coordinate takes in a tried source is its first content (7.2), its recorded or view content, or a candidate of 7.1, which is its view content or a value presented as a record only where its record or its view child holds one, so a coordinate none of whose recorded, view or source structure contents is a record takes values alone, which no builtin returns. A part with no coordinate a builtin can see thus leaves $a$'s run as in the first source. A builtin of the subtree's runs reads such an $a$'s fields only where the part is exposed, and an exposed part is searched on the whole tree. *Chains of readers.* The same holds where $a$'s run depends on the part only through the fields of another runner $b$ outside $T$ that $a$ reads by id: by induction on the length of the chain of runners from the part to $a$, each reading the fields of the next by id. A chain of length one is a runner whose fields an expression of the lens reads and that is a proper ancestor of $p$, or a runner reading the fields of the children of a node in $T$ through a coordinate a builtin can see, and the part is then exposed (definition 7.6); a runner whose fields no expression reads affects no other run. For a longer chain, its first runner is of that kind, so the part is exposed already, and an exposed part is searched on the whole tree, where the lemma is not needed. The exposure test thus closes over every chain: a part none of whose chains starts is one no runner outside $T$ depends on. The bindings of definition 9 at $q$ are made of $q$'s fields and children and their subtrees, all inside $T$. Hence every value a run at $q$ reads is what it reads in $W$, and the runs agree by induction over the operations. A part's search in its subtree thus tries, source by source, what the search of that part on the whole tree tries. The reference models a record without the tree around it, so it has no structure for a graph builtin to read; this class is checked instead against the search of every coordinate together on the whole tree, a different algorithm in production, on lists whose guards read the list, a record inside the part's own subtree and a record named by a computed id, by structure and by fields, and on groups that run a program, whose fields the records' guards read (the executable counterpart). (19.0b) *Values reach no builtin.* What a graph builtin returns is the same in two trees alike but for the values their nodes hold. By definition 9 it returns ids, anchors and arcs, and the record of a node's own fields with its id and anchor, never its value. A tried source that gives the coordinates of a part value contents only (definition 2) thus leaves every builtin's result as the first source's, wherever it is evaluated; the executable counterpart evaluates every graph builtin over trees differing only in their values (different values, absent, null and none), through the tree, its index by parent, a subtree read with the tree around it, and the instance resolver. (19.1) Let $P_1, \dots, P_r$ be the parts, $c$ an assignment of contents to the coordinates, $c_i$ its restriction to $P_i$, and $c^0$ the first source's. An operation changes only the fields it may write, as a function of the fields it reads (19.0), at every node a part's search runs as on the whole tree (19.0a), so by induction over the operations of each program in order, in a run that has not failed, each field's value after each operation is a function of the values the fields joined to it started with; restoration restores each field from the run of the baseline, field by field. Hence, when the runs under $c$ do not fail, the outcome at a coordinate of $P_i$ is its outcome under $c_i$ with $c^0$ elsewhere. The runs under $c$ fail exactly when, for some $i$, those under $c_i$ with $c^0$ elsewhere do: the first operation that fails under $c$ reads fields joined to one another, and before it they hold what they hold under $c_i$ with $c^0$ elsewhere, where no operation before it fails, since the operations of the other fields see the first source, whose runs evaluate (definition 7.2). Each violation of the clauses of [L-lenses-4](#L-lenses-4) is at a node and a field or none, and is a function of the fields it reads, which are joined (19.0). So $c$ is admitted exactly when, for each $i$, $c_i$ with $c^0$ elsewhere is admitted on $P_i$, and no violation that reads no coordinate shows: the admitted assignments are the product of each part's admitted assignments, or none. (19.2) Put by parts returns a source only after trying it whole and finding it admitted (definition 7.6), so step 16 applies to it whatever the parts are. (19.3) Put by parts refuses when the search of a part accepts nothing. Where that part has no admitted assignment, no assignment is admitted (19.1), and the search of every coordinate together refuses as well; the refusal is the one of definition 7.5. Where the part has an admitted assignment its search does not reach, put refuses as the search of every coordinate may (statement 3); the executable counterpart counts the views on which the two searches differ in refusing, on the reference, whose parts come from the fields its operations declare they read. (19.4) Put by parts of an unedited view returns $s$: the first round of each part tries $s$ on its coordinates, which it reproduces (step 13), and the whole source is then $s$, which put admits (step 14).
20. *Stages.* (20.1) *GetPut in memory.* Statement 1 for $\ell_k$ at $v_{k-1}$ gives $\operatorname{put}_{\ell_k}(v_k, c_k) = v_{k-1}$, and so on for each stage, from the last, to $\operatorname{put}_{\ell_1}(v_1, c_1) = s$. Get of $s$ through every stage is $v_k$ with the complement $c$, so the check compares $v_k$ with itself, the synthesis keys of $c_k$ on both sides, and passes. (20.2) *GetPut through JSON.* Let JSON hold $s$ and every $v_i$. The JSON put of $\ell_k$ is given $v_k$ written as JSON; since JSON holds $v_{k-1}$ and $v_k$, statement 1 for $\ell_k$ at $v_{k-1}$ returns $v_{k-1}$ written as JSON (step 15), which the stage before reads back as $v_{k-1}$, since JSON holds it. So, from the last stage, the stages return $s$ written as JSON. Read back, it is $s$, whose get through every stage is $v_k$, so the check passes. (20.3) *PutGet.* Put of $\ell$ returns a source only where the check passes, and the check is the comparison statement 2 states: in memory, the relation of definition 10 that the gate decides, the nodes the last stage synthesized matched by their keys; through JSON, the source written as JSON and read back has a get through every stage whose JSON is the view's. (20.4) *The two examples.* Both are run by the executable counterpart, which also checks (20.1) to (20.3) on every lens of two stages each of seven programs over the fields $n$ and $m$ of a record, on the four records with $n$ null, $0$, $3$ or absent, and on every view that sets one field of the view to null, $0$, $1$ or $4$.

### Executable counterpart

- Law ID: `lenses.l5`
- Regression differential test: `declared_transform_conditional_defaults_track_actual_writes; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_conditional_defaults_track_actual_writes)'`
- Regression differential test: `declared_transform_wrappers_preserve_their_active_field_domain; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_wrappers_preserve_their_active_field_domain)'`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Reference: `panproto_reference::lens::tree_get`
- Reference: `panproto_reference::lens::tree_put`
- Reference: `panproto_reference::lens::align_tree_view`
- Reference: `panproto_reference::lens::child_get`
- Reference: `panproto_reference::lens::child_put`
- Reference: `panproto_reference::lens::child_put_together`
- Reference: `panproto_reference::lens::child_put_solutions`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_tree_put_law_case; bound: named_validation_cases=3, tree_stage_states=2548, base_cases=2551`
- Exhaustive differential test: `tree_put_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=tree_put_law_certificate)'`
- Property differential test: `randomized_tree_put_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_tree_put_law_differential)'`
- Exhaustive differential test: `every_edited_derived_field_is_reported_beside_the_refusal_of_the_next_tree_get; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=every_edited_derived_field_is_reported_beside_the_refusal_of_the_next_tree_get)'`
- Property differential test: `randomized_tree_replay_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_tree_replay_differential)'`
- Regression differential test: `tree_aligned_put_agrees_with_the_reference; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=tree_aligned_put_agrees_with_the_reference)'`
- Regression differential test: `every_program_of_rewrites_puts_back_as_the_reference_on_integers; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_restores_rewritten_children --no-tests=fail -E 'test(=every_program_of_rewrites_puts_back_as_the_reference_on_integers)'`
- Regression differential test: `the_round_trip_laws_hold_for_every_program_of_two_operations; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_restores_rewritten_children --no-tests=fail -E 'test(=the_round_trip_laws_hold_for_every_program_of_two_operations)'`
- Regression differential test: `the_round_trip_laws_hold_for_every_program_of_three_operations; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_restores_rewritten_children --no-tests=fail -E 'test(=the_round_trip_laws_hold_for_every_program_of_three_operations)'`
- Regression differential test: `the_round_trip_laws_hold_on_graphs_for_every_program_of_two_operations; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_restores_rewritten_children --no-tests=fail -E 'test(=the_round_trip_laws_hold_on_graphs_for_every_program_of_two_operations)'`
- Exhaustive differential test: `put_agrees_with_the_reference_on_fields_of_children_1; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_child_fields --no-tests=fail -E 'test(=put_agrees_with_the_reference_on_fields_of_children_1)'`
- Exhaustive differential test: `put_agrees_with_the_reference_on_fields_of_children_2; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_child_fields --no-tests=fail -E 'test(=put_agrees_with_the_reference_on_fields_of_children_2)'`
- Exhaustive differential test: `put_agrees_with_the_reference_on_fields_of_children_3; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_child_fields --no-tests=fail -E 'test(=put_agrees_with_the_reference_on_fields_of_children_3)'`
- Exhaustive differential test: `put_agrees_with_the_reference_on_fields_of_children_4; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_child_fields --no-tests=fail -E 'test(=put_agrees_with_the_reference_on_fields_of_children_4)'`
- Regression differential test: `a_child_moved_to_another_record_is_put_back_through_its_new_parents_rewrites; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_of_fields_that_children_hold --no-tests=fail -E 'test(=a_child_moved_to_another_record_is_put_back_through_its_new_parents_rewrites)'`
- Regression differential test: `children_exchanged_between_two_fields_are_put_back_as_the_view_shows_them; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_of_fields_that_children_hold --no-tests=fail -E 'test(=children_exchanged_between_two_fields_are_put_back_as_the_view_shows_them)'`
- Regression differential test: `a_field_that_get_leaves_on_the_record_is_one_with_the_child_of_its_name; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_of_fields_that_children_hold --no-tests=fail -E 'test(=a_field_that_get_leaves_on_the_record_is_one_with_the_child_of_its_name)'`
- Regression differential test: `an_iso_rewrite_has_the_optic_laws_where_it_leaves_a_value_unchanged; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_of_fields_that_children_hold --no-tests=fail -E 'test(=an_iso_rewrite_has_the_optic_laws_where_it_leaves_a_value_unchanged)'`
- Regression differential test: `complements_with_and_without_the_new_records_put_alike_through_the_graph; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_put_of_fields_that_children_hold --no-tests=fail -E 'test(=complements_with_and_without_the_new_records_put_alike_through_the_graph)'`
- Exhaustive differential test: `every_lens_of_two_stages_satisfies_the_laws_in_memory_and_through_json; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test staged_lenses_satisfy_the_laws --no-tests=fail -E 'test(=every_lens_of_two_stages_satisfies_the_laws_in_memory_and_through_json)'`
- Regression differential test: `put_through_json_refuses_a_source_each_stage_puts_that_get_shows_otherwise; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test staged_lenses_satisfy_the_laws --no-tests=fail -E 'test(=put_through_json_refuses_a_source_each_stage_puts_that_get_shows_otherwise)'`
- Regression differential test: `json_does_not_hold_the_view_of_the_first_stage_of_a_null; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test staged_lenses_satisfy_the_laws --no-tests=fail -E 'test(=json_does_not_hold_the_view_of_the_first_stage_of_a_null)'`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/view_alignment.rs`
- File: `crates/panproto-inst/src/complement.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/lens_shape.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/pages/lenses/alignment.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/support/tree_validation.rs`
- File: `crates/panproto-lens/tests/tree_put_restores_rewritten_children.rs`
- File: `crates/panproto-lens/tests/reference_child_fields.rs`
- File: `crates/panproto-lens/tests/tree_put_of_fields_that_children_hold.rs`
- File: `crates/panproto-lens/src/child_fields.rs`
- File: `crates/panproto-reference/src/pages/lenses/child_fields.rs`
- File: `crates/panproto-lens/tests/reference_tree_validation.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-lens/src/staged.rs`
- File: `crates/panproto-lens/tests/staged_lenses_satisfy_the_laws.rs`

## Complements of one lens merge as a partial commutative monoid, and composition is a path {#L-lenses-6}

### Statement

Let the carrier contain the internally coherent, identity-admissible tree complements. Modulo merge equivalence, `ComplementCompose` forms a partial commutative monoid: the empty complement is a two-sided unit, and merge is commutative and associative where defined. Internal coherence means that each synthesized id names one synthesis key and each synthesis key names one id within each operand. A complement is identity-admissible when it carries a verified identity envelope, carries a nonzero legacy fingerprint, or records nothing; the last case admits the unbound empty complement as the unit. Merge equivalence compares the source fingerprint, identity envelope, id floor, keyed maps, sequence fields and arc order, using value equivalence for stored values and set equality for the deduplicated sequences. Merge is defined exactly when (i) the identity bindings combine, (ii) shared keyed entries agree, (iii) the two coherent operands remain jointly coherent, and (iv) two nonempty arc-order records are equal. It retains the left representative of an equivalent shared value, deduplicates the sequence fields, and takes the maximum id floor. Merge is not cancellative and is not lens composition. Composing two lenses yields the lens path of the two stages ([L-lenses-13](#L-lenses-13)); its behaviour is the sequential fold, and fusion is applied only where it preserves that behaviour ([L-lenses-16](#L-lenses-16)).

### Outside the domain

An operand whose synthesized metadata is incoherent, or that records data without either a verified envelope or a nonzero legacy fingerprint, lies outside the algebraic carrier. A production merge presented with the latter refuses with `Identity(UnboundComplement)`. Two carrier complements that disagree on a shared key, assign distinct synthesis keys to one id across operands, or assign one synthesis key to distinct ids across operands: merge refuses with `ComplementConflict` naming the map and the conflicting entry. Two bound complements whose identities do not combine: merge refuses with `Identity`. Two lenses whose shared boundary differs: composition refuses with `CompositionMismatch`.

### Definitions used

Complement is defined at the head of this page. Agreement on a shared key means equal values under that key in every keyed map; for synthesized maps the id and the synthesis key must both agree. Merge equivalence is the relation used by the property tests: it compares the binding fields and id floor exactly, keyed values under value equivalence (equality with NaN reflexive), sequence fields as deduplicated collections, and the arc-order record exactly. This relation is stricter than the observational law equivalence of [L-lenses-7](#L-lenses-7).

### Proof

1. Merge first combines the two identity bindings (refusing with `Identity` when they do not combine), then takes the keywise union of each keyed map, keeping the left operand's value on a shared key and refusing at the first shared key whose values are not equivalent. Internal coherence supplies the one-to-one synthesized index within each operand; the cross-operand id and inverse-key checks preserve that property in the union. Merge then combines the sequence fields by deduplicated concatenation, requires equal arc-order records when both are nonempty, and sets the floor to the maximum of the two floors (definition of merge).
2. Unit: the empty complement has no keys or sequence entries, floor zero, no arc-order record and no envelope. Because it records nothing, its unbound identity combines with any identity-admissible carrier complement, so the union is structurally equivalent to the other complement and the maximum is its floor.
3. Commutativity: keywise union of maps whose shared values are equivalent is symmetric up to the representative kept on a shared key, which is equivalent to the other one. Deduplicated sequence union is symmetric under structural equivalence, the nonempty arc-order compatibility condition is symmetric, and maximum is commutative. Identity composition and the refusal conditions are likewise symmetric on compatible complements.
4. Associativity: where both bracketings are defined, each key of the union of three pairwise agreeing maps takes a value equivalent to every operand's value at that key (the equivalence is transitive), and deduplicated sequence union and maximum are associative under structural equivalence. The arc-order rule retains the unique nonempty record, if any, and identity composition is associative on compatible bindings. If one bracketing refuses at a shared key, arc order or identity binding, the other encounters the same incompatible data and refuses.
5. Not cancellative: merging a complement with floor 5 into floors 3 and 5 gives equal results from unequal arguments.
6. Composition builds the two-stage path; its get and put are the folds of [L-lenses-16](#L-lenses-16), whose proof gives the behaviour.

### Executable counterpart

- Law ID: `lenses.l6`
- Reference: `panproto_reference::lens::compose_complement`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_complement_monoid_case; bound: provenance_regimes=2, atom_subsets=8, ordered_triples=1024, named_refusals=15, focused_witnesses=3, cases=1042`
- Exhaustive differential test: `complement_partial_monoid_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_complement_monoid --no-tests=fail -E 'test(=complement_partial_monoid_law_certificate)'`
- Property differential test: `randomized_complement_partial_monoid_differential; command: cargo nextest run --release -p panproto-lens --test reference_complement_monoid --no-tests=fail -E 'test(=randomized_complement_partial_monoid_differential)'`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/compose.rs`
- File: `crates/panproto-inst/src/identity.rs`
- File: `crates/panproto-inst/src/complement.rs`
- File: `crates/panproto-reference/src/pages/lenses.rs`
- File: `crates/panproto-reference/src/pages/lenses/lens.rs`
- File: `crates/panproto-reference/src/pages/lenses/path.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_complement_monoid.rs`

## Law equivalence is equality modulo synthesized presentation ids {#L-lenses-7}

### Statement

Every law that compares views compares them with the shape's equivalence under the synthesized index of the complement that produced each view (a user-edited view takes the index of the complement it is put against, restricted to the synthesized objects the view still holds, so a removed object names nothing in the restricted index). An incoherent index is inequivalent to every instance, including itself. On coherent indices, graph equivalence holds exactly when the node and edge synthesis-key sets are equal and, after renaming each synthesized id to the id its key has on the other side, the two graphs agree on every node (anchor, discriminator, position and shape exactly; value, fields and annotations under value equivalence) and every edge (endpoints, label and position exactly). Tree equivalence performs the corresponding key normalization for expansion nodes and is exact elsewhere, child order included. Table equivalence embeds rows and foreign-key pairs in the canonical graph presentation and applies graph equivalence, so synthesized pair ids are presentation coordinates rather than literal table equality. Presentation ids are normalized to synthesis keys in every compared coordinate. After normalization, complements are compared on every restoration field and on the id floor. Exact floor equality is a uniform conservative contract across views, rather than the coarsest quotient for one fixed view. The source fingerprint and identity envelope are excluded from this observational relation. Claims about put use it only after both complements have independently verified against the same lens and source schema; it is not the merge equivalence of [L-lenses-6](#L-lenses-6).

### Outside the domain

The comparison function is total on pairs of instances with indices. An incoherent index, unequal key sets or unequal normalized contents gives `false`, never a refusal. The equivalence relation itself is the restriction of that function to coherent indices.

### Definitions used

Complement and synthesis key are defined at the head of this page and in [L-lenses-2](#L-lenses-2). **Value equivalence** is the value relation of this law. Two floats are value-equivalent when they are equal under IEEE 754 numeric comparison or are both NaN, so $+0$ and $-0$ are equivalent and every NaN is equivalent to every NaN, whatever its sign or payload. Lists are value-equivalent when they have equal lengths and value-equivalent entries in order; records when they have the same keys and value-equivalent entries under each key; opaque values when, in addition, their type tags are equal; every other pair of values when the two are equal, so `Int(1)` and `Float(1.0)` stay distinct. A node value compares its presence (absent, null or present) exactly and a present value under value equivalence. This relation is coarser than the canonical value identity of the page head, which keeps signed zeroes and NaN payloads distinct; the two meet on every value that holds no float.

### Proof

1. Equivalence first verifies that each synthesized id has one key, each key has one id, and every indexed node or edge id exists in the corresponding instance. It returns inequivalent when either index is incoherent or when the two coherent indices' node or edge key sets differ (definition).
2. With equal key sets, each key names exactly one id on each side by coherence from step 1, so the renaming is a bijection on synthesized ids and the identity elsewhere.
3. After renaming, the comparison checks the two graphs' node and edge maps coordinate by coordinate: exact equality on anchors, discriminators, positions, shapes, endpoints and labels, and value equivalence on values, fields and annotations (definition). Value equivalence is itself an equivalence relation: IEEE numeric equality restricted to non-NaN floats is reflexive, symmetric and transitive, the NaNs form one further class, and the list and keyed clauses preserve the three properties entrywise.
4. On coherent indices, equivalence is thus an equivalence relation: reflexive (equal key sets, identity renaming), symmetric (the inverse bijection), and transitive (composition of bijections preserves key sets). Table embedding is deterministic and tree normalization uses the same bijection, so the argument applies to all three shapes.
5. The complement comparison normalizes synthesized presentation ids to keys in the dropped and original maps, including the tree arc-order and arc-label coordinates, then compares every restoration field and the id floor (definition). The graph floor has separate node and edge components, and the corresponding writers read them as the lower bounds for fresh node and edge allocation. A tree complement inherits the graph node floor, which its fresh-node writer reads. The table floor is both the lower bound for fresh-row allocation and the threshold by which put distinguishes source rows from newly inserted view rows before applying inverse field transforms. The graph and table witnesses compare floors zero and one: the graph writers choose node and edge ids zero and one, and the table writer chooses row ids zero and one. The tree witness compares floors 0 and 12 with view node 10, which makes the fresh-node writer choose ids 11 and 12. The table put witness also restores the same row-zero view differently across that threshold. Exact floor equality thus supplies one conservative contract for every view. For a fixed occupied view, a coarser quotient may identify unequal floors that happen to choose the same next id. Suppose both complements have first verified against the same lens and source schema. Their excluded source fingerprint and identity envelope then have the same required meaning. Thus observationally equivalent complements give equal restored values on every view for which both puts pass their domain checks ([L-lenses-4](#L-lenses-4)) and make the same deterministic writer allocation. Without that common-binding premise, the relation makes no claim about put success.
6. The certificate's float family fixes six witnesses: $+0$, $-0$, the canonical quiet NaN, a quiet NaN with payload one, the negative quiet NaN and $1$. It places a witness in the first leaf's value and in its `measure` field (a cell for tables) and compares every ordered pair of witnesses at every shape, the two sides under disjoint presentations. An independent normalization, which calls no lens-shape code, sends $-0$ to $+0$ and every NaN to one class, so value equivalence has exactly the classes $\{+0, -0\}$, the three NaNs and $\{1\}$. The $3 \cdot 36 = 108$ float comparisons and the 151 presentation, incoherence and floor cases give the 259 cases of the bound.

### Executable counterpart

- Law ID: `lenses.l7`
- Reference: `panproto_reference::lens::GraphShape::equivalent`
- Reference: `panproto_reference::lens::TreeShape::equivalent`
- Reference: `panproto_reference::encode::tree_to_graph`
- Reference: `panproto_reference::encode::table_to_graph`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_law_equivalence_oracle_case; bound: coherent_pairs=54, coherent_triples=81, incoherent_families=12, floor_divergences=3, float_witness_pairs=108, operational_floor_cases=1, cases=259`
- Exhaustive differential test: `lens_equivalence_normalization_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lens_equivalence --no-tests=fail -E 'test(=lens_equivalence_normalization_certificate)'`
- Property differential test: `randomized_lens_equivalence_normalization; command: cargo nextest run --release -p panproto-lens --test reference_lens_equivalence --no-tests=fail -E 'test(=randomized_lens_equivalence_normalization)'`
- File: `crates/panproto-lens/src/lens_shape.rs`
- File: `crates/panproto-lens/src/table_shape.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lens_equivalence.rs`

## The five law gates {#L-lenses-8}

### Statement

Let $\operatorname{get}_\ell(s) = (v, c)$, and let $B$ be the ordered Single-Step Basis of $v$. Partition $B$ into positive cases $B^+$ and deliberately refused cases $B^-$, and write $v_b$ for the view carried by case $b$. The admitted positive cases are

$$A_c = \{b \in B^+ \mid v_b \in D_\ell(c)\}.$$

A case in $B^+ \setminus A_c$ remains in the generated-basis counts, but PutGet, Totality and PutTwice omit it. Each $b \in B^-$ carries a **negative certificate** $\nu_b$: a nonempty complete ordered put-domain report constructed without consulting either the domain predicate or $\operatorname{put}_\ell$. A tree certificate uses native `Arc { parent, child }` coordinates. The public graph/tree square instead applies the durable-embedding graph projection and reports `Edge(id)`, so the two APIs do not compare a literal arc value with a literal edge value.

The differential retains each implementation's native basis report and also forms a **common family basis**. For each mutation family, this basis is the exact-presentation union of the candidates generated independently by production and reference code, with duplicates removed only within that family. Both complete five-gate checkers then run on that same basis. The certificate pins the resulting count for every family and compares the two exact domain partitions before comparing the gate outcomes. A candidate outside the common put domain is still presented to both checkers; the exact predicate excludes it from the three positive gates as the definition of $A_c$ requires.

The law report runs five gates in order and returns the first violation. GetPut is first and requires $\operatorname{put}_\ell(\operatorname{get}_\ell(s)) = s$. PutGet follows, strict on every coordinate in every contraction mode: for every $b \in A_c$ on which put succeeds, the view of $\operatorname{put}_\ell(v_b, c)$ is equivalent to $v_b$ under [L-lenses-7](#L-lenses-7). The Totality gate requires every view in $A_c$ to put without error. For each $b \in B^-$, the domain predicate evaluated at $(v_b, c)$ must return $\nu_b$, and $\operatorname{put}_\ell(v_b, c)$ must return the first violation in $\nu_b$. For each $b \in A_c$, PutTwice then requires $\operatorname{put}_\ell(v_b, \rho(c')) = s'$ for $s' = \operatorname{put}_\ell(v_b, c)$ and $(v', c') = \operatorname{get}_\ell(s')$, with $\rho$ the coherent rekeying from the index of $v'$ to that of $v_b$. Congruence is last: coherently renumbered view and complement pairs have equal domain verdicts and equivalent puts. Shapes skip what they cannot express. GetPut and WeakPutGet together do not imply PutTwice; GetPut at the once-put source together with exact PutGet does.

### Outside the domain

A get that refuses makes the report a refusal before any gate runs. The domain predicate may exclude a positive proposal before PutGet, Totality and PutTwice; this exclusion is a domain classification, not a law failure. A refusal during GetPut, during re-get in PutGet, or during either operation in PutTwice is reported at that gate. If $\operatorname{put}_\ell(v_b, c)$ refuses for some $b \in A_c$, PutGet skips the case and Totality reports the refusal. A negative basis view whose complete ordered put-domain report differs from its negative certificate, or for which put itself does not return the negative certificate's first violation, fails Totality.

### Definitions used

Single-Step Basis, law report and equivalence are defined at the head of this page and in [L-lenses-7](#L-lenses-7). A finite partial lens has two sources, two views and three complements, an injective total get and a partial put. **WeakPutGet** is the named, non-gating checker that puts the re-got view against the original complement: for every view $v$ and complement $c$ with $s' = \operatorname{put}_\ell(v, c)$ defined and $(v'', c'') = \operatorname{get}_\ell(s')$, it requires $\operatorname{put}_\ell(v'', c) = s'$. It is not a gate, because exact PutGet gives $v'' = v$ and so implies it.

### Proof

1. The report runs the gates in the stated order and returns at the first failure (definition of the checker).
2. The checker constructs $A_c$ by retaining exactly those positive cases whose views the domain predicate admits. PutGet skips $b \in A_c$ if $\operatorname{put}_\ell(v_b, c)$ refuses, and Totality reports that refusal. For a negative basis view, both the independent certificate and the observed report use the canonical stable sort and exact-repeat removal from the head of this page. Totality compares those complete reports, then checks the violation returned by put itself against the certificate's first violation (definition of PutGet and Totality). It thus requires equality in report length and order and equality of each violation, including its variant, shape-native element coordinate and variant-specific payload. The tree checker keeps native arc provenance here; conversion to a public graph-edge coordinate belongs to the representation square, not to this equality.
3. PutTwice not implied: on the partial lens with $\operatorname{get}(s_0) = (a, x)$, $\operatorname{get}(s_1) = (a, y)$, $\operatorname{put}(a, x) = s_0$, $\operatorname{put}(a, y) = s_1$, $\operatorname{put}(a, z) = s_0$, $\operatorname{put}(b, y) = s_1$, $\operatorname{put}(b, z) = s_0$ and $\operatorname{put}(b, x)$ undefined, GetPut holds (the first two equations); WeakPutGet holds because every defined put returns a source whose view is $a$ and $\operatorname{put}(a, \cdot)$ returns the same source on each complement where it was defined; PutTwice fails at $(b, z)$: $s' = s_0$, $\operatorname{get}(s_0) = (a, x)$ and $\operatorname{put}(b, x)$ is undefined.
4. Implication: let $s' = \operatorname{put}(v, c)$ be defined with $\operatorname{get}(s') = (v', c')$. Exact PutGet gives $v' = v$; GetPut at $s'$ gives $\operatorname{put}(v', c') = s'$; substituting, $\operatorname{put}(v, c') = s'$, which is PutTwice.
5. With synthesized carriers the rekeyed form follows in the same way: indexed PutGet gives equal key sets, so $\rho$ is a bijection on synthesized ids with $\operatorname{index}(v, \rho(c')) = \operatorname{index}(v)$, the states $(v, \rho(c'))$ and $(v', c')$ are coherently congruent, Congruence transports put across them, and GetPut at $s'$ identifies the result with $s'$.
6. For the cross-implementation check, familywise union removes a possible basis-selection confound. Each common candidate receives a production verdict and an independent reference verdict before either outcome is compared. Equality of the complete partitions establishes that both checkers run PutGet, Totality and PutTwice over the same admitted subset, while the shared candidate count establishes that neither checker silently omits a refused proposal. The native reports remain a separate comparison, so replacing the native generator with the common basis cannot conceal a generator defect.

### Executable counterpart

- Law ID: `lenses.l8`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Regression differential test: `declared_transform_atomic_laws_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_atomic_laws_agree_with_the_reference)'`
- Regression differential test: `relabel_edge_laws_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=relabel_edge_laws_agree_with_the_reference)'`
- Independent reference test: `a_refused_positive_candidate_is_out_of_the_domain; command: cargo nextest run --release -p panproto-reference --test enumerate_lenses --no-tests=fail -E 'test(=a_refused_positive_candidate_is_out_of_the_domain)'`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Reference: `panproto_reference::lens::check_graph_laws`
- Reference: `panproto_reference::lens::check_laws_report`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_lens_law_case; bound: partial_lens_source_cases=43740, graph_stage_states=144397, tree_stage_states=2548, table_projection_cases=9921, cases=200606`
- Exhaustive differential test: `lens_laws_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_laws_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_lens_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_lens_law_differential)'`
- File: `crates/panproto-lens/src/laws.rs`
- File: `crates/panproto-lens/src/lens_shape.rs`
- File: `crates/panproto-lens/src/table_shape.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-reference/tests/enumerate_lenses.rs`

## Graph get and put of a tree agree with the tree lens {#L-lenses-9}

### Statement

For a nonfan tree-shaped source $W$ and a lens that preserves tree shape and keeps the root, the graph and tree routes agree on get and put. Under get, the graph-form result is identical to the tree result mapped through the embedding; both routes allocate synthesized ids by synthesis key from the complement's floor, with child order compared separately. Their put results are likewise identical. Within the bounded nonfan stage carrier, the certificate isolates two structural route exclusions: a subtree drop (an edge dropped between surviving vertices) and a pruned root. Contractions, including recursive dropped wrappers, commute.

### Outside the domain

A lens that drops an edge between surviving vertices: the tree route is outside its exact domain and the square reports the route as refused (no agreement is claimed). A pruned root: tree get refuses with `RootPruned` and dispatch falls back to the graph route. An edited tree whose durable embedding does not represent its changed child order is outside the graph/tree square's exact presentation domain, because graph readback orders unpositioned arcs by their retained edge ids. Fan sources are outside this law's stated fragment; dispatch has separate tests for fan conversion and fallback.

### Definitions used

The graph form and embedding are those of [L-lenses-5](#L-lenses-5); the square is that of [L-lenses-17](#L-lenses-17).

The **tree-to-graph complement conversion** is the one definition of corresponding complements used here and in [L-lenses-17](#L-lenses-17). It reads a tree complement $c_W$, the graph form $G_s$ of the source tree, the graph form $G_v$ of the tree view and the embeddings that produced them, and builds a graph complement field by field.

1. `dropped_nodes` holds every node of $G_s$ absent from $G_v$, and `dropped_edges` every edge of $G_s$ absent from $G_v$, so reified fan nodes and edges and a source edge replaced by an expansion are included.
2. For each arc $(p, q)$ that $c_W$ records in its arc-label map, the view embedding names the edge id of the arc into $q$. When that edge is not synthesized, `original_edges` maps the id to the edge $p \to q$ with the recorded source label. A recorded arc that the view embedding does not name is refused with `NotTreeComplement`.
3. `original_anchors`, `original_extra_fields` and `original_values` are copied unchanged, node id by node id.
4. The synthesized maps are the tree complement's synthesized index in view coordinates. Each synthesized node keeps its key, and the arc into it becomes a synthesized edge under the same key. The edge leaving the last hop of each expansion chain takes the next hop index. An expansion key names its source arc by arc-order position on the tree side and is renamed to the edge id that the source embedding assigns that arc.
5. The id floor takes its node component from the tree node floor and its edge component from the next edge id of the source embedding, the first id the graph form did not use.
6. The identity envelope is re-stamped as $\iota(\ell, \text{graph})$, the envelope graph get stamps.

The tree arc order is not a graph complement field. The graph form carries child order through edge ids and positions, which is why both laws compare child order separately.

### Proof

1. On a tree-shaped input the walk from a surviving node through dropped nodes to the next surviving node is unique, so the graph contraction stage and tree ancestor contraction choose the same pairs, labels and expansions (definition of the contraction plan on a tree).
2. With no subtree drop and the root kept, every surviving tree node keeps its parent arc or acquires the contracted arc of step 1. The graph view is thus the graph form of the tree view, as shown in [L-lenses-5](#L-lenses-5), step 5.
3. Synthesized objects receive ids in ascending synthesis-key order from the floor on both routes (definition of allocation), so the mapped ids coincide.
4. The two complements correspond field for field under the tree-to-graph complement conversion defined above. Steps 1 to 3 give the dropped sets, recorded labels and synthesized objects of graph get, and the remaining fields are copied, re-floored from the same source embedding or re-stamped with the graph get envelope. Hence the two puts restore the same source ([L-lenses-5](#L-lenses-5) step 5).

### Executable counterpart

- Law ID: `lenses.l9`
- Reference: `panproto_reference::lens::GraphLens::check_put_domain`
- Reference: `panproto_reference::lens::GraphLens::put`
- Reference: `panproto_reference::lens::get`
- Reference: `panproto_reference::lens::put`
- Reference: `panproto_reference::lens::graph_square`
- Reference: `panproto_reference::lens::graph_put_square`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_graph_tree_route_law_case; bound: schemas=16, nonfan_stages=29, nodes=3, schema_tree_states=2020, stage_tree_bases=2548, expanded_edited_views=28864, named_nonfan_validation_cases=2, base_cases=2550, observations=31414`
- Exhaustive differential test: `graph_tree_route_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_tree_route_law_certificate)'`
- Property differential test: `randomized_graph_tree_route_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_graph_tree_route_law_differential)'`
- File: `crates/panproto-lens/src/dispatch.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-reference/src/pages/lenses/squares.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/support/tree_validation.rs`
- File: `crates/panproto-lens/tests/reference_tree_validation.rs`

- File: `crates/panproto-lens/tests/reference_lenses.rs`

## Symmetric spans and isomorphism classifiers agree across shapes {#L-lenses-10}

### Statement

Two construction families use the same lens value across shapes. First, graph and table symmetric lenses are spans of two asymmetric lenses out of one middle schema, built only when the two middle schemas have equal canonical bytes. Second, the graph, tree and table isomorphism classifiers report no obstruction only on their certified residue-free fragments, so complement-free put inverts get on every admitted source; each classifier reports a concrete obstruction outside that fragment, and complement-free put refuses on it. For tables, the classifier supplies an operational left inverse on finite, structurally schema-supported `FInstance` values for which get succeeds. Target protocol validation lies outside that raw carrier, so the result does not establish a bijection between source- and target-validation carriers.

### Outside the domain

Two spans whose middle schemas differ: `NoSharedMiddle`. Complement-free put of a lens with an obstruction: `NotAnIsomorphism`.

### Definitions used

Lens, complement and identity envelope are defined at the head of this page.

### Proof

1. A span is built from two asymmetric lenses whose sources are the middle schema, and construction compares the canonical bytes of the two middle schemas and refuses with `NoSharedMiddle` when they differ (definition).
2. The graph classifier reports no obstruction exactly when the plan compiles; the source-to-target vertex and edge maps are bijections; every source vertex survives unconditionally; the transform programs are empty; both schemas have no hyper-edge; and neither schema imposes a required-cell or key-validation obligation. The tree classifier imposes the same source and target validation exclusion because tree get does not validate its source while tree put validates the reconstruction. The table classifier requires table, relation and column bijections and excludes source required-value and key obligations that table get admits but table put may reject. It does not inspect target validation, which neither raw table get nor raw table put evaluates (definition of the three classifiers).
3. Under the graph conditions, get keeps every node and edge, records no anchor because every target vertex has one source preimage, records no label because every target edge has one source preimage, changes no field or value, and synthesizes nothing ([L-lenses-2](#L-lenses-2) steps 1 to 3). Target surjectivity is needed here: a target-only carrier would make get fail to cover the advertised view space even though it records no source residue. The absence of validation declarations on both sides fixes the carrier on which the inverse is claimed. The complement's residue is empty, so the stamped empty complement is the complement of every source, and put returns the source by [L-lenses-2](#L-lenses-2) steps 5 and 6.
4. Conversely each reported graph obstruction identifies a failed part of this bijection or a coordinate on which get records residue or put may refuse: this includes a non-surviving or conditional source vertex, a target-only vertex or edge, a shared image, a transform program, a non-kept or multiply covered edge, a source or target hyper-edge, and a source or target validation declaration. The structural oracle constructs a finite witness for every obstruction class. The tree oracle does the same in its certified fragment. The table oracle covers the structural fragment; supplemental operational witnesses cover source required-value and key refusals and show separately that target validation does not enter the raw carrier. Complement-free put refuses with `NotAnIsomorphism` whenever the relevant classifier reports an obstruction ([L-lenses-3](#L-lenses-3) step 5).

### Executable counterpart

- Law ID: `lenses.l10`
- Reference: `panproto_reference::lens::construction_obstruction`
- Reference: `panproto_reference::lens::span_has_shared_middle`
- Reference: `panproto_reference::table::is_isomorphism`
- Reference: `panproto_reference::table::obstruction_to_isomorphism`
- Reference: `panproto_reference::table::put_without_complement`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_lens_construction_case; bound: family_bundles=10, stage_classifications=31, graph_restorations=117004, tree_restorations=2082, structural_witnesses=21, value_witnesses=8, tree_open_field_witnesses=1, unit_boundaries=9, resolver_witnesses=2, table_projection_cases=9921, table_writer_cases=81, span_assertions=4, validation_boundaries=5`
- Exhaustive differential test: `reference_lens_constructions; command: cargo nextest run --release -p panproto-lens --test reference_lens_constructions --no-tests=fail -E 'test(=reference_lens_constructions)'`
- Property differential test: `randomized_lens_construction_differential; command: cargo nextest run --release -p panproto-lens --test reference_lens_constructions --no-tests=fail -E 'test(=randomized_lens_construction_differential)'`
- File: `crates/panproto-lens/src/graph_symmetric.rs`
- File: `crates/panproto-lens/src/table_symmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/lib.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/constructions.rs`
- File: `crates/panproto-reference/src/pages/lenses/table.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lens_constructions.rs`

## The table complement records exactly what table get forgets {#L-lenses-11}

### Statement

For a table lens whose plan compiles and a source table on which table get succeeds, the complement holds the following entries in serialized field order. First, `dropped_rows` holds the rows of dropped tables and the rows failing selection, each with its source table and cells; `dropped_cells` holds each source column of a surviving row of which the view row holds no cell of that name, renamed columns included, with its source value; and `dropped_fk_pairs` holds, per source edge, the pairs absent from the view. Next, `original_fk_edges` holds a view pair recorded exactly when the preimage rule of [L-lenses-4](#L-lenses-4) would not return its source edge, with more than one element exactly when the edge map merged pairs; `original_tables` holds a row recorded exactly when the unique reverse vertex map would not return its source table; and `original_cells` holds each source column of a surviving row whose view cell of that name holds another value, with the source value. The remaining entries are `synthesized_fk_pairs` (the contracted pairs), the row id floor, the identity envelope, and `original_absent_cells`. This final set records each declared source column absent from its source row but present under the same name in the view. It is omitted from serialization when empty. The residue comprises the dropped and original maps and the absence set; the synthesized pairs, floor and identity are not residue. The reserved row ids are the keys of `dropped_rows`. The envelope fixes the source schema, target schema, migration, functor complement shape and format version 2.

### Outside the domain

A table plan that does not compile, a migration that expands, or a structural migration that disagrees with the table functor: table get refuses and returns no complement. The finite outside-domain certificate isolates `NotTableRepresentable`, `SurvivalRulesDisagree`, `IncoherentEdgeImage`, `NoEdgeFound`, `AmbiguousEdge`, and `IncoherentPairImage`. It also checks a source outside its relational schema, a refusing predicate and a refusing transform, which return `NonConforming` or the corresponding typed evaluation refusal without a complement.

### Definitions used

Complement, identity envelope and the preimage rule are defined at the head of this page and in [L-lenses-4](#L-lenses-4). A table plan is the restrict plan compiled together with the table functor of the two relational boundaries.

### Proof

1. Table get decides each row's survival by its table's survival under the table plan and its survival predicate; a row that does not survive goes to `dropped_rows` with its table and cells, and no other row does (definition of table get).
2. For a surviving row, each source column is carried by its cell fate: kept under its name, renamed, or dropped. The complement compares the resulting view row with the source coordinate rather than inferring residue from the fate alone. For a present source cell, an absent same-named view cell puts the source value in `dropped_cells`, while a different view value puts it in `original_cells`. For an absent source cell, a present same-named view cell puts the coordinate in `original_absent_cells`. This case split also covers swaps and many-to-one renames, where another source column may place a cell under the renamed column's source name (definition of the cell stage).
3. A pair whose endpoints do not both survive, or whose edge fate is drop, is recorded in `dropped_fk_pairs`; a kept pair is recorded in `original_fk_edges` exactly when its view label does not map back to its source edge; a merged pair records each source edge (definition of the pair stage).
4. A surviving row's table is recorded in `original_tables` exactly when the reverse vertex map does not return it (definition of the row stage).
5. Contracted pairs are synthesized into the view and listed in `synthesized_fk_pairs`; the floor is 0 for a source with no rows and otherwise one above the largest source row id, saturating at `u32::MAX`, so a source holding row id `u32::MAX` has floor `u32::MAX`; get stamps the envelope (definition).
6. Production serialization visits the complement fields in declaration order. The reference `FIELD_ORDER` fixes the same ten names, including the optional trailing absence set, while the semantic-envelope comparison checks both endpoint schemas, the induced migration, the functor shape and the format version (definition of the two identity envelopes). Steps 1 to 6 fill exactly the listed fields with exactly the listed contents.

### Executable counterpart

- Law ID: `lenses.t3`
- Reference: `panproto_reference::table::get`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_table_complement_law_case; bound: fixture_cases=9921, field_order=1, named_constructions=7, named_typed_refusals=9, cases=9938`
- Exhaustive differential test: `table_complement_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=table_complement_law_certificate)'`
- Property differential test: `randomized_table_complement_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_table_complement_law_differential)'`
- File: `crates/panproto-inst/src/table_complement.rs`
- File: `crates/panproto-inst/src/identity.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/identity.rs`
- File: `crates/panproto-reference/src/pages/lenses/table.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`

## Table get and put, with put writing through the last writer {#L-lenses-12}

### Statement

Table get is the table restriction along the table plan compiled for the two boundary protocols, stamped with the table identity envelope; table put verifies the envelope, evaluates the put domain of [L-lenses-4](#L-lenses-4) with rows and pairs for nodes and edges, and on the domain restores. Restoration of a row takes its recorded table only when that table's image is the row's view table, otherwise the unique reverse table. A synthesized-only view pair is read only. When one view pair has both a contracted origin and one direct origin, removal is still refused as an edit to synthesized structure, while the unedited put restores the uniquely recoverable direct origin. A dropped column of a view-inserted row stays absent. A dropped pair is restored when its rows are in the tables of its edge, so a view row moved to another table takes back none of the pairs that are dropped with its id. Get places a row's cells in two stages: the cell fates place the transformed source cells, all at once, and then each declared transform output the transformed row holds overwrites the cell of its column. A declared transform's output at a target column is thus that column's value, and a rename whose image is the same column does not override it; under a rename `a→b`, `b := a + 1` and a drop of `a`, the view of `{a: 1}` is `{b: 2}`. Cells follow the baseline-and-pullback rule: complement residue with the view's same-named cells reconstructs a baseline source, equal to the original source when the view is unedited, and each changed view cell is written back through the table plan's last writer of its column, so an edit to a renamed column is written to the source column. Clauses (5) and (6) of [L-lenses-4](#L-lenses-4) are read on rows: one table get of the restored source, and the replay of each restored row's transforms by itself, with the restored source leaving out only a row with no single source table (with its pairs) and a pair with no source pair. A refusal of get is reported at the row it arose at, at the pair for a refusal of the pair stage, and at the source row of a refused contraction. A column at which the replay differs from the view is `DerivedCellEdited` when it has no effective writer or when a computation or a default wrote its writer last, and `TransformNotInvertible` otherwise. Put ends with the gate of [L-lenses-5](#L-lenses-5) (step 16): it returns the restored source only when table get of it shows the view, equal on the graph forms of the two instances (definition 10), and refuses with `ViewNotReproduced` at the first difference otherwise, so get of every source table put returns shows the view put was given.

### Outside the domain

A view outside the put domain: `PutDomain` with the first violation, among them `IdCollision` for a reserved row id, `SynthesizedEdited` for a removed two-origin pair, `AmbiguousReverseAnchor` for a moved row with several preimage tables, `DerivedCellEdited` and `TransformNotInvertible` for edited derived cells. A complement from another lens or shape: `Identity`.

### Definitions used

The table complement is that of [L-lenses-11](#L-lenses-11). The view cells of a transformed row of table $T$ are the cells its fates place, overwritten at each field the migration declares as a transform output of $T$ and the transformed row holds. The last writer of a target column $t$ of table $T$ is the source of the last explicit `Rename(_, t)` in cell-fate order. If no such rename exists, the effective writer is the implicit source column $t$ exactly when $t$ is a source column with no explicit drop or rename fate; otherwise the cell is derived and has no writer.

### Proof

1. Table get compiles the table plan and runs the table restriction, then stamps the envelope (definition), so its view and complement are those of [L-lenses-11](#L-lenses-11). Each surviving row's cells are its view cells (definition): the fates read the transformed row as it was and move every placed cell at once, and only then do the declared outputs overwrite their columns, so an output column's value does not depend on which fate, if any, also targets it.
2. Put verifies the envelope and evaluates the domain clauses on the reconstructed baseline before restoring (definition of table put), as in [L-lenses-3](#L-lenses-3) steps 2 to 4.
3. Baseline: for each surviving row, omit coordinates in `original_absent_cells`; the remaining source cells are the same-named view cells, overridden by `original_cells` and supplemented by `dropped_cells` (definition). On an unedited view the view cells are the images of the source cells, so the baseline equals the source; put compares the view against the view cells of the baseline's transform, the same two-stage placement get used, so an unedited output column is not read as an edit.
4. A changed view cell at column $t$ is assigned to the last explicit `Rename(_, t)`, if one exists. Otherwise it is assigned to the implicit source column $t$ only when no fate displaces that column and the source table has that column. This is the plan's effective writer rule (definition of writeback), so a renamed column's edit reaches its source column and a many-to-one rename writes the last source in fate order. A target-only column fails the source-column check and returns `DerivedCellEdited`.
5. The row and pair restoration rules are the clauses of [L-lenses-4](#L-lenses-4) read on rows and pairs. Pair restoration first uses recorded non-unique origins, then a unique direct preimage. A dropped pair is restored only between rows of its edge's own source and target tables. A view row that reuses the id of a dropped row from another table is refused as an `IdCollision`, and no recorded pair is restored through it, so the baseline the domain clauses read is always a table instance. Only a pair with neither kind of source origin falls through to the synthesized-pair rule. An inserted contraction reports `ContractedEdgeInserted` before the catch-all `UnrepresentableViewEdge`, so the complete report does not assign both refusals to the same pair. This order gives the stated insertion and two-origin behaviour.
6. The row replay is the transform and cell placement that table get runs at that row, on the same restored source, so its outcome does not depend on any other row, on a predicate or on the pair and contraction stages (definition of table get). A cell that differs from the one the baseline run gives and has no effective writer is refused whatever the replay gives (step 4); a baseline run that refuses gives no cells, and then only the replay is compared. Any other changed cell is pulled back where the last executed operation on its writer moves a value or has an inverse, or none touches it; elsewhere the writer keeps its baseline, and the cell is admitted exactly when the replay shows it.
7. The gate is the last step of table put (statement), so a source it returns is one table get of which shows the view, whatever restoration gave; with the restored source corrupted, by a cell moved or a row dropped, put refuses with `ViewNotReproduced`.

### Executable counterpart

- Law ID: `lenses.t4`
- Production test: `table_put_ends_with_its_gate_under_an_injected_fault; command: cargo nextest run -p panproto-lens --lib --no-tests=fail -E 'test(=table_lens::tests::table_put_ends_with_its_gate_under_an_injected_fault)'`
- Regression differential test: `declared_transform_conditional_defaults_track_actual_writes; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_conditional_defaults_track_actual_writes)'`
- Regression differential test: `declared_transform_conditional_absent_cells_agree_at_table_get; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_conditional_absent_cells_agree_at_table_get)'`
- Regression differential test: `undeclared_transform_stages_keep_every_original_source_as_a_refusal; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=undeclared_transform_stages_keep_every_original_source_as_a_refusal)'`
- Regression differential test: `declared_transform_table_functor_refusal_precedes_output_refusal; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_table_functor_refusal_precedes_output_refusal)'`
- Independent reference test: `table_interpretations_declare_structured_transform_outputs; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=table_interpretations_declare_structured_transform_outputs)'`
- Independent reference test: `table_functor_refusals_precede_transform_outputs; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=table_functor_refusals_precede_transform_outputs)'`
- Independent reference test: `transformed_cells_recompute_the_baseline_and_use_only_valid_inverses; command: cargo nextest run --release -p panproto-reference --test lens_table_contract --no-tests=fail -E 'test(=transformed_cells_recompute_the_baseline_and_use_only_valid_inverses)'`
- Independent reference test: `schema_and_forward_stability_violations_are_accumulated_before_sorting; command: cargo nextest run --release -p panproto-reference --test lens_table_contract --no-tests=fail -E 'test(=schema_and_forward_stability_violations_are_accumulated_before_sorting)'`
- Reference: `panproto_reference::table::TablePlan::writer`
- Reference: `panproto_reference::table::compile_for_tables`
- Reference: `panproto_reference::table::get`
- Reference: `panproto_reference::table::TableLens::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_table_get_put_law_case; bound: projection_observations=156513, edited_writer_views=180, of_which_two_explicit_writer_edits=36, derived_column_edits=2, relation_pair_observations=5, named_identity_and_domain_refusals=4, cases=156704`
- Exhaustive differential test: `table_get_put_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=table_get_put_law_certificate)'`
- Property differential test: `randomized_table_get_put_law_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_table_get_put_law_differential)'`
- Exhaustive differential test: `every_edited_cell_is_reported_beside_the_refusal_of_the_next_table_get; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=every_edited_cell_is_reported_beside_the_refusal_of_the_next_table_get)'`
- Property differential test: `randomized_row_replay_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_row_replay_differential)'`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/table_shape.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-inst/src/table_complement.rs`
- File: `crates/panproto-reference/src/pages/lenses/table.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-reference/tests/lens_table_contract.rs`
- File: `crates/panproto-reference/tests/transform_declarations.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`

## The identity path is a left unit {#L-lenses-13}

### Statement

For every lens path $p$ from $S$, $\operatorname{id}_S \mathbin{;} p = p$: the composite has the atomic stages of $p$, the identity envelopes of $p$, and the get and put of $p$ on every source and view.

### Outside the domain

A path whose boundary endpoint differs from the identity's path boundary: composition refuses with `CompositionMismatch`, and no composite exists. A difference confined to validation declarations or other non-boundary annotations is not a mismatch.

### Definitions used

A lens path is the free-category word over atomic lens stages. A path endpoint is the path boundary defined at the head of this page. Production represents the distinguished identity at a schema by one identity lens plus an identity marker, while the reference represents it by the empty word at that boundary; composition `then` removes the distinguished representation after checking its endpoint. It otherwise concatenates stages and never fuses.

### Proof

1. Composition checks that the target endpoint of the left path equals the source endpoint of the right path, refusing otherwise (definition of `then`).
2. When the left path is the distinguished identity at $S$ and the endpoints agree, `then` returns the right path unchanged (definition), so the stage sequence and envelopes are those of $p$.
3. Get and put of a path are folds over its atomic stages (definition of the folds), so equal stage sequences give equal get and put.

### Executable counterpart

- Law ID: `lenses.path-left-identity`
- Reference: `panproto_reference::path::LensPath::then`
- Reference: `panproto_reference::path::get_path`
- Reference: `panproto_reference::path::put_path`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_path_law_case; bound: left_unit_words=537, right_unit_words=537, associative_triples=29791, graph_operational_cases=1855809, tree_fusion_cases=15596, table_fusion_cases=100811, named_table_boundaries=4, target_only_relational_subcases=3, named_path_boundaries=3, structural_key_mismatch_subcases=3, named_tree_fusion_boundaries=8, cases=2003096`
- Exhaustive differential test: `lens_path_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_path_law_certificate)'`
- Property differential test: `randomized_path_left_identity_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_path_left_identity_differential)'`
- File: `crates/panproto-lens/src/lens_path.rs`
- File: `crates/panproto-lens/src/compose.rs`
- File: `crates/panproto-reference/src/pages/lenses/path.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## The identity path is a right unit {#L-lenses-14}

### Statement

For every lens path $p$ to $T$, $p \mathbin{;} \operatorname{id}_T = p$: the composite has the atomic stages of $p$, the identity envelopes of $p$, and the get and put of $p$ on every source and view.

### Outside the domain

A path whose boundary endpoint differs from the identity's path boundary: composition refuses with `CompositionMismatch`, and no composite exists. A difference confined to validation declarations or other non-boundary annotations is not a mismatch.

### Definitions used

A lens path is the free-category word over atomic lens stages. A path endpoint is the path boundary defined at the head of this page. Production represents the distinguished identity at a schema by one identity lens plus an identity marker, while the reference represents it by the empty word at that boundary; composition `then` removes the distinguished representation after checking its endpoint. It otherwise concatenates stages and never fuses.

### Proof

1. Composition checks that the target endpoint of the left path equals the source endpoint of the right path, refusing otherwise (definition of `then`).
2. When the right path is the distinguished identity at $T$ and the endpoints agree, `then` returns the left path unchanged (definition), so the stage sequence and envelopes are those of $p$.
3. Get and put of a path are folds over its atomic stages (definition), so equal stage sequences give equal get and put.

### Executable counterpart

- Law ID: `lenses.path-right-identity`
- Reference: `panproto_reference::path::LensPath::then`
- Reference: `panproto_reference::path::get_path`
- Reference: `panproto_reference::path::put_path`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_path_law_case; bound: left_unit_words=537, right_unit_words=537, associative_triples=29791, graph_operational_cases=1855809, tree_fusion_cases=15596, table_fusion_cases=100811, named_table_boundaries=4, target_only_relational_subcases=3, named_path_boundaries=3, structural_key_mismatch_subcases=3, named_tree_fusion_boundaries=8, cases=2003096`
- Exhaustive differential test: `lens_path_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_path_law_certificate)'`
- Property differential test: `randomized_path_right_identity_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_path_right_identity_differential)'`
- File: `crates/panproto-lens/src/lens_path.rs`
- File: `crates/panproto-lens/src/compose.rs`
- File: `crates/panproto-reference/src/pages/lenses/path.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Path composition is associative {#L-lenses-15}

### Statement

For lens paths $p$, $q$, $r$ with matching path boundaries, $(p \mathbin{;} q) \mathbin{;} r = p \mathbin{;} (q \mathbin{;} r)$ as atomic stage sequences (each stage compared by its lens digest, both schemas included) and as identity-envelope sequences; when a path boundary does not match, both bracketings refuse.

### Outside the domain

A mismatched path boundary between $p$ and $q$ or between $q$ and $r$: each bracketing refuses with `CompositionMismatch` at the mismatched boundary. Distinct adjacent schema annotations on an equal path boundary remain part of their respective stages and do not cause this refusal.

### Definitions used

Lens path, the distinguished identity and composition are defined in [L-lenses-13](#L-lenses-13).

### Proof

1. When none of $p$, $q$, $r$ is the distinguished identity, both bracketings are the concatenation of three stage sequences after two boundary checks, and concatenation is associative.
2. When one of them is the distinguished identity, [L-lenses-13](#L-lenses-13) and [L-lenses-14](#L-lenses-14) reduce both bracketings to the composite of the other two, which is the same.
3. Boundary checks: each bracketing compares the endpoints of $p$ and $q$ and of $q$ and $r$ (the endpoint of a composite is that of its outer stage), so one bracketing refuses exactly when the other does.

### Executable counterpart

- Law ID: `lenses.path-associativity`
- Reference: `panproto_reference::path::LensPath::then`
- Reference: `panproto_reference::path::get_path`
- Reference: `panproto_reference::path::put_path`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_path_law_case; bound: left_unit_words=537, right_unit_words=537, associative_triples=29791, graph_operational_cases=1855809, tree_fusion_cases=15596, table_fusion_cases=100811, named_table_boundaries=4, target_only_relational_subcases=3, named_path_boundaries=3, structural_key_mismatch_subcases=3, named_tree_fusion_boundaries=8, cases=2003096`
- Exhaustive differential test: `lens_path_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_path_law_certificate)'`
- Property differential test: `randomized_path_associativity_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_path_associativity_differential)'`
- File: `crates/panproto-lens/src/lens_path.rs`
- File: `crates/panproto-lens/src/compose.rs`
- File: `crates/panproto-reference/src/pages/lenses/path.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Fusion preserves the sequential behaviour of a path {#L-lenses-16}

### Statement

For every graph or table lens path and source, the normal-form get equals the left-to-right get fold over the atomic stages, and the normal-form put equals the right-to-left put fold, each put taking the view and the complements produced by its own execution's get: one complement entry per normal-form group on the fused side and one per atomic stage on the unfused side. The same statement holds for a tree path when every atomic execution lies in the common reference tree domain. If either execution refuses, so does the other, with the same error attached to the normal-form group that contains the refusing atomic stage.

Graph paths fuse under the tree fusion criterion below: the graph normal form admits an adjacent pair exactly when the tree normal form does. A group of several atomic stages runs as its fused lens only on a source its first stage's source schema **declares**; on any other source it runs its atomic stages in sequence and records one complement per stage. The statement covers every source the public get accepts, declared or not.

Two tree stages satisfy the **tree fusion criterion** exactly when:

1. their compiled migrations compose, and the first-stage, second-stage and composite plans all compile; none contracts or expands a path, and every edge fate is `Keep` or `Drop`;
2. the composite gives every source vertex the pair's survival verdict and surviving image, and gives every direct source edge the pair's fate;
3. the first stage is a complement-`Unit` bijection, so its source and target impose no validation obligations, and every target vertex and direct edge of the second stage has a source preimage;
4. the second stage's representation of the middle schema declares no required cell or uniqueness key; the first-stage representation is already covered by condition 3;
5. the first stage has no value layer, and a second-stage value layer is admitted only when the first stage is a structural identity on carriers and every effective second-stage value-layer entry is keyed by a declared middle carrier;
6. before value-layer evaluation, both structural plans fix every declared carrier and every raw vertex-remap entry, including an entry outside the declared schema, is a self-map; and
7. neither stage retargets a fan, and none of the four schema objects representing the source, the two copies of the middle boundary and the target declares a hyper-edge.

Table stages must also satisfy the **table fusion criterion**:

1. the three table plans compile under their boundary protocols;
2. the first table stage is a complement-`Unit` bijection, so its table, relation and column maps are both injective from the source and surjective onto the middle relational schema;
3. the first target and second source relational schemas are equal, and the second source has no protocol-derived required-value obligation;
4. the first stage carries neither field transforms nor op-term assignments;
5. the three entity functors compose literally on every source table, relation and column, and the second-stage column map is injective within each middle table.

### Outside the domain

Four inputs lie outside the domain: a path whose complement has the wrong number of entries, yields `PathComplementMismatch`, as does a sequential entry whose number of stage complements differs from its group's stage count, located at that group; a refusing stage yields `AtStage` with the group and its atomic stages; a table path with the wrong number of protocols yields `PathContextMismatch`; and a tree execution outside the common reference tree domain is not part of the cross-implementation theorem. The latter still has a production consistency regression comparing the normal form with the unfused production fold.

### Definitions used

Lens path and composition are defined in [L-lenses-13](#L-lenses-13). The normal form is the result of repeatedly fusing the leftmost admitted adjacent pair of groups.

A graph source is **declared** by a schema when every node has a declared anchor and is not a reified fan node, and every edge carries a declared label whose endpoints are the anchors of the nodes it joins. A tree source is declared when it has no fan, every node has a declared anchor and is not of the fan shape, and every arc carries a declared label whose endpoints are the anchors of its parent and child. A table source is declared when every row lies in a table of the schema's relational form under the source protocol, every cell lies in a column of its row's table, and every foreign-key pair lies in a declared relation between rows of its endpoint tables. A group's complement entry records either its **fused form**, the one complement of its lens, or its **sequential form**, one complement per atomic stage in forward order; put reads whichever form get recorded.

### Proof

0. Consider one admitted pair $(\ell_1, \ell_2)$ with fused lens $\ell$ and source $s$. If $s$ is not declared by the source schema of $\ell_1$, the group runs $\ell_1$ and then $\ell_2$ and records their two complements, and put runs $\ell_2$ and then $\ell_1$ against them. Both directions are then the atomic fold itself, refusals included, so the remaining steps assume a declared source. The declared-source condition is needed. An identity first stage drops a node at an undeclared anchor into its own complement. A fused complement would hold that node beside the second stage's residue, so a view that reuses its id and also carries an undeclared label would be refused with `IdCollision` by the fused put and with `UnrepresentableViewEdge` by the second atomic put, which runs first. An identity first stage also refuses an undeclared label between two kept nodes with `IncoherentEdgeImage` before a second-stage survival predicate can drop an endpoint, while the fused get evaluates that predicate first and succeeds.
1. For one admitted pair $(\ell_1, \ell_2)$ with fused lens $\ell$, neither stage nor the composite contracts or expands, and every edge fate is keep or drop. Each structural get maps nodes along its vertex map and keeps or drops direct edges. Migration composition, the explicit source-frame vertex comparison and the direct-edge comparison together show that $\ell$ assigns every source carrier the image assigned by the pair. A compiled migration records surviving target names, so the explicit vertex comparison rules out two mismatches: a remap onto such a name may otherwise resurrect a source vertex dropped by $\ell_1$, while an omitted remap may retain the wrong image for an isolated vertex. Hyper-edges remain atomic because even a fan identity can retain a noncanonical raw label in its first complement and normalize it before the second stage; one fused complement cannot retain both observations. For tables, literal functor composition gives the same target coordinate for every source table, relation and column. Injectivity of the second column map preserves the finite-map collision winner, since deleting the intermediate column-name order cannot select a different source cell. These facts make the fused and sequential views equal.
2. The first stage has no value layer. If the second has one, the first is a structural identity on carriers, so the second layer reads the same nodes and fields in both executions. Each effective second-stage value-layer entry is keyed by a declared middle carrier and thus has the corresponding identity preimage in the first stage. This condition matters for edited outside-schema anchors: migration composition intentionally drops a raw entry with no first-stage preimage, while the sequential second stage can still consult it. The second layer may still change or remove declared nodes; its semantics is retained in the fused lens. On tables, a first-stage field transform or op-term assignment remains atomic. The second stage still checks the intermediate finite map against its relational source boundary. A second-stage value layer reads genuine finite rows: the finite-row lens inserts no placeholder for an absent declared cell, so a predicate or transform that reads one is refused with the same typed error in both executions. The first stage copies every cell unchanged, so a change of protocol or of value kind across it leaves the second layer the same finite map before and after fusion, and table fusion imposes no protocol-equality condition.
3. The first stage is complement-`Unit` and, by condition 6, a structural identity on carriers with no value layer. On a declared source every node has an anchor the first stage keeps, and every edge has a declared, endpoint-coherent label the first stage keeps as itself, so its get keeps every carrier, records no residue and refuses nothing. The plan refusals of step 5 are the only first-stage get refusals left, and the two executions share them. Every get refusal of the sequential fold is thus a second-stage refusal on the unchanged source, which the fused lens evaluates on the same nodes and fields (step 2), with the same error. The fused residue is the second-stage residue transported through the first-stage bijection. Both structural plans fix their carriers under the total reverse map, so reverse fibres are injective before value-layer evaluation, and the second-stage coverage condition gives every target carrier a preimage. Every declared reverse fibre thus follows the same unique preimage in the fused and sequential puts. The structural-identity restriction preserves the put-domain check performed by each operational identity: deleting the sole identity beside a nonidentity stage could otherwise accept an intermediate graph that the identity rejects. It also makes identity extension compose for an edited anchor outside the declared target schema: an undeclared raw remap cannot introduce a second rename that the fused partial inverse would omit. Edge preimages are built from every compiled `Keep` fate, including implicit keeps, so explicit materialization in the composite does not change the reverse edge fibre.
4. Put runs the second stage before the first. The first stage has no source-validation obligation, both middle representations have trivial put domains, and the table rule excludes protocol-derived middle validation. This makes a second-stage refusal the first refusal of the fused put; fusion cannot replace it with an independent first-stage residue or validation error. Together with step 3, this shows that puts return equal sources or equal errors at the same normal-form group.
5. A plan that fails to compile refuses every source. Requiring the two stage plans and the composite plan to compile prevents normalization from hiding that refusal. This includes an undeclared temporary destination or inactive-branch output, even when no instance would realize the write.
6. By induction on the number of fusions in the leftmost strategy, each fusion replaces an adjacent pair by a group with the same behaviour (steps 0 to 5): the fused lens on a declared source, the atomic stages on any other. A group of several fusions applies the same argument to its first stage and the fused remainder, because a declared source of the group is declared for its first stage and, after that stage keeps every carrier, for the remainder. So the normal form's fold equals the atomic fold on graph and table instances and on tree instances in the common reference domain.

### Executable counterpart

- Law ID: `lenses.fusion-soundness`
- Regression differential test: `declared_transform_fusion_boundaries_preserve_atomic_behavior; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_fusion_boundaries_preserve_atomic_behavior)'`
- Regression differential test: `declared_transform_paths_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_paths_agree_with_the_reference)'`
- Reference: `panproto_reference::path::get_path`
- Reference: `panproto_reference::path::put_path`
- Reference: `panproto_reference::lens::TreeShape::get`
- Reference: `panproto_reference::lens::TreeShape::put`
- Reference: `panproto_reference::lens::TableShape::get`
- Reference: `panproto_reference::lens::TableShape::put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_path_law_case; bound: left_unit_words=537, right_unit_words=537, associative_triples=29791, graph_operational_cases=1855809, tree_fusion_cases=15596, table_fusion_cases=100811, named_table_boundaries=4, target_only_relational_subcases=3, named_path_boundaries=3, structural_key_mismatch_subcases=3, named_tree_fusion_boundaries=8, cases=2003096`
- Undeclared-source census: `fused_graph_groups_agree_with_the_reference_on_undeclared_sources; bound: fused_composites=258, source_states=752958, undeclared_anchor_sources=752958, undeclared_label_sources=752700, cases=1505658`
- Exhaustive differential test: `lens_path_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_path_law_certificate)'`
- Property differential test: `randomized_path_fusion_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_path_fusion_differential)'`
- File: `crates/panproto-lens/src/lens_path.rs`
- File: `crates/panproto-lens/src/compose.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/lens_shape.rs`
- File: `crates/panproto-lens/src/table_shape.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-reference/src/pages/lenses/path.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`
- File: `crates/panproto-reference/src/pages/lenses/table.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`

The bounded predicate census includes `DropF;ReadF`: composing the migrations returns `ComposeUnboundField` because the second stage reads `f` after the first drops it, so normalization retains the two atomic stages. The original bounded lens carrier retains `T`, `ReadF` and `Op` with their original sources; their undeclared `f` outputs now produce typed compilation refusals. A separate declared-attribute carrier exercises successful defaulting, deletion, field reads and op-term computation. Eight first-class tree-fusion witnesses cover the following boundaries: structural identity before a value layer; target-only vertices; target-only direct edges; staged error precedence; validation on the second representation of the middle boundary; edited anchors outside the declared schema; extraneous reverse-map entries; and value-layer entries at undeclared anchors. The [L-lenses-10](#L-lenses-10) classifier certificate covers validation on the first representation. The table certificate separately exercises protocol-context compilation. On graph and table carriers, the certificate compares every final-stage Single-Step Basis view, including declared refusals. On the tree carrier, it does the same inside the reference tree domain; outside that common domain, it compares the production normal form with an unfused production fold on get and the unedited put. The certificate runs the fold comparison on every counted path-state.

The original table path carrier uses the bounded lens carrier's relational boundaries with no declared columns, so its finite-map preflight covers unknown tables and stray cells but cannot itself express literal column-map composition. The executable umbrella adds four named constructions: a noninjective second-stage column map, a protocol change before a second-stage predicate, required-value validation at the middle boundary and a target-only relational carrier. The reference code independently classifies the relational boundaries, compiles the three table plans, and evaluates the ordered table-specific premises. The protocol-drift and required-value fixtures, together with a target-only table produced by protocol drift on an unchanged graph carrier, first establish the structural-fusion precondition covered by the tree certificate. For those reachable boundaries, the test compares the reference decision with production table normalization and compares fused get and put with the two-stage atomic fold on an admitted control. The protocol-drift construction is itself admitted: on a present cell its fused get and put equal the atomic fold, and on an absent cell both executions refuse with the same unbound-variable predicate error.

The column-injectivity premise is a redundant downstream guard under the present tree-fusion predicate, not an isolated normalization refusal. Tree fusion requires every direct edge of both stages to be kept as itself, while a collision sends two distinct columns of one source table to the same target column. Thus the collision fixture supplies the explicit composite only to the independent table classifier and retains the production counterexample that shows why noninjectivity would be unsound if the upstream predicate changed. The target-only construction also checks the table-isomorphism boundary directly for target-only table, relation and column declarations; its normalization differential uses the reachable protocol-drift case. Each named construction has a genuinely admitted control, so an implementation that never fuses still fails. The structural path-boundary construction similarly bundles vertex-key, edge-key and hyper-edge-key mismatches. These bundled coordinates do not add named cases, so the cardinality remains 2,003,096.

The manifest test derives the expected case stream from the bounded lens carrier's endpoints and the independently pinned graph, tree and table state counts. It compares every emitted word, stage triple, carrier, source index and named witness in order while retaining only one expected payload at a time. The associativity property exercises a mismatched triple on every run in addition to a composable triple, and the fusion property runs all four table, three path-boundary and eight tree-fusion witnesses on every run.

## The graph and tree routes of a lens commute {#L-lenses-17}

### Statement

For a tree $W$ and a lens, consider two routes: (i) graph get and put applied to the graph form of $W$, and (ii) tree get and put applied to $W$ and mapped back through the recorded embedding. Wherever both routes lie in their exact common domain, they agree on views, complements under the field-for-field conversion, put results and errors; child order is compared separately. Error agreement is stated in public graph coordinates: the square applies the durable-embedding graph projection to the native tree report before comparing it with the graph route. This projection reports `Edge(id)` for an arc violation and applies the graph-specific minimum-edge rule for sibling order; it does not equate a raw `Arc { parent, child }` value with a raw edge value. The round trip is exact on ids: reading the graph form of $W$ as a tree returns $W$, while taking the graph form of a tree read from a tree-shaped graph $G$ returns $G$ through the embedding.

### Outside the domain

A route outside the exact common domain (a subtree drop, a pruned root, a fan the tree route cannot carry, or an edited child order not represented by the durable graph embedding) is reported as refused rather than compared; on such inputs dispatch runs the graph route ([L-lenses-9](#L-lenses-9)).

### Definitions used

The graph form and the embedding are those of [L-lenses-5](#L-lenses-5). The complements of the two routes correspond under the tree-to-graph complement conversion defined in [L-lenses-9](#L-lenses-9).

### Proof

1. The graph form of a tree assigns each node its id and each arc and fan edge an id recorded in the embedding; reading the graph back as a tree inverts this assignment when the embedding represents the tree's presentation (definition of the encoding), which gives the exact round trip. A sibling reorder that retains the old arc ids is detected as a presentation-domain refusal before the square compares its routes.
2. `graph_square` compares graph get and the unedited put with the tree fast route. `graph_put_square` performs the same comparison for a caller-supplied edited tree presentation and its durable embedding. In their common domain, [L-lenses-9](#L-lenses-9) gives equal views and corresponding complements on the two routes, and [L-lenses-5](#L-lenses-5) step 5 gives equal puts after the explicit arc-to-edge projection.
3. A graph put-domain refusal is checked before dispatch enters the tree engine, so it remains the exact observable public error. If the graph precheck succeeds but the fast route refuses, dispatch reruns the graph route. If the fast route cannot preserve the edited presentation, the square rejects the input as outside its exact presentation domain. Thus the public square compares graph-coordinate results or reports the input outside its exact presentation domain; the native arc-coordinate law certificate remains the separate claim of [L-lenses-8](#L-lenses-8).

### Executable counterpart

- Law ID: `lenses.fb-graph-square`
- Reference: `panproto_reference::lens::graph_square`
- Reference: `panproto_reference::lens::graph_put_square`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_bounded_lens_tree_square_case; bound: schemas=16, nonfan_stages=29, nodes=3, schema_tree_states=2020, stage_tree_bases=2548, expanded_edited_views=28864, observations=31412`
- Exhaustive differential test: `graph_square_agrees_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_square_agrees_with_the_reference_exhaustively)'`
- Property differential test: `randomized_graph_square_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_graph_square_differential)'`
- File: `crates/panproto-lens/src/dispatch.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-reference/src/pages/lenses/squares.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`

## The graph and table routes of a lens commute {#L-lenses-18}

### Statement

For a table instance and a lens, the graph and table routes are compared only when both the graph plan and the protocol-indexed table plan compile and the lens satisfies the **table-shape criterion**:

1. no edge fate is `Expand` or `Unresolved`, no contraction expands, and no fan is retargeted;
2. explicit edge images are injective;
3. no vertex fibre combines an implicit self-image with another source table;
4. every structurally inferred kept edge is also an edge of the table functor;
5. every required or to-one target edge has exactly one lift from each source table in the fibre over its holder; and
6. the protocol-indexed cell plan is graph-neutral, with no `Drop` or `Rename` fate.

On a particular source, a synthesized contracted pair must also be distinct from every direct pair with the same target coordinates. Under these conditions, the graph route (graph get and put of the graph form of the table) and the table route (table get and put, mapped back through the table embedding) give identical views, complements under the field-for-field conversion, and put results wherever both routes are in their exact common domain.

### Outside the domain

A plan with a nonneutral structural cell fate, a migration outside the other table-shape conditions, or a source with coincident synthesized and direct pairs: the table route declines and the square reports it as refused; dispatch runs the graph route. A protocol classification failure or another table-route error likewise returns the graph route's result.

### Definitions used

The graph form of a table maps each row to the node with its id and each pair to an edge with the id the embedding assigns; the complement conversion maps dropped rows to dropped nodes, dropped pairs to dropped edges, recorded tables to recorded anchors, cells to fields, and synthesized pairs to synthesized edges. The relational certificate fixes two row ids for each of two tables, one scalar column on each table and one relation between them. Its five migrations are identity, column rename, column projection, relation projection and table projection. The two column migrations exercise the exact-domain boundary; the other three exercise route commutation.

### Proof

1. The graph form maps rows to nodes with their ids and cells to fields. It maps pairs in ascending order and records the assigned edge ids. Reading along that embedding recovers the table exactly, which proves the carrier part of the square.
2. Under table-shape preservation, graph restriction keeps a node exactly when table restriction keeps its row and keeps an edge exactly when table restriction keeps its pair. A graph-neutral cell plan leaves every column coordinate unchanged, so cell absence and scalar values also agree. The two gets thus produce the same view under the embedding. A column drop or rename is instead a structural table operation with no protocol-free graph counterpart, which is why condition 6 excludes it.
3. Each residue coordinate has the same source witness on both routes. Dropped rows correspond to dropped nodes, dropped pairs to dropped edges, original tables to original anchors, dropped and original cells to graph fields, and synthesized pairs to synthesized edges. The conversion does not carry the table complement's envelope or edge floor. It re-stamps the envelope as $\iota(\ell, \text{graph})$, which by [L-lenses-3](#L-lenses-3) is exactly the envelope graph get stamps. It keeps the table row floor as the node floor and takes the edge floor from the source embedding's next edge id. Graph get on the graph form of the source computes the same node floor, since rows become nodes with their ids, and the same edge floor, since the embedding assigned the source's edge ids in ascending order from 0. Thus [L-lenses-11](#L-lenses-11) gives equal complements coordinate by coordinate, envelope and floors included. The relational certificate asserts the envelope and floor equalities directly, because the observational complement comparison excludes the envelope.
4. On the exact common put domain, each put checks its envelope and restores rows and nodes, cells and fields, and pairs and edges from residue coordinates corresponding under conversion against the supplied view; a changed target cell uses the same last-writer preimage on both routes by [L-lenses-12](#L-lenses-12). Insertions, deletions and relation edits thus produce the same source, while a reserved row id produces the corresponding `IdCollision` on both routes.
5. The independent finite certificate represents rows, cells and relation pairs directly rather than calling either lens engine. For each table, it chooses a subset of two row ids; for each present row, it chooses an absent cell, zero or one; and it chooses every subset of the possible relation pairs. The closed form is $\sum_{a=0}^{2}\sum_{b=0}^{2}\binom{2}{a}\binom{2}{b}3^{a+b}2^{ab}=1{,}831$ source states. Across five migrations this gives 9,155 migration-state pairs. For identity, relation projection and table projection, the edit basis changes each visible cell, row and relation coordinate once, inserts one fresh row into each target table, and attempts every reserved-id collision after table projection. For column rename and column projection, it proves the exact-domain boundary by requiring a decline on all 1,831 states apiece. Exact assertions pin 61,126 observations, with per-migration counts $[24{,}957, 1{,}831, 1{,}831, 18{,}837, 13{,}670]$.

### Executable counterpart

- Law ID: `lenses.fb-table-square`
- Reference: `panproto_reference::lens::table_square`
- Reference: `panproto_reference::lens::table_put_square`
- Reference: `panproto_reference::lens::relational_table_get`
- Reference: `panproto_reference::lens::relational_table_put`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_relational_table_source; bound: tables=2, row_ids_per_table=2, scalar_cell_states=3, relations=1, source_states=1831, migrations=5, migration_states=9155`
- Fixture-square enumerator: `panproto_reference::enumerate::lenses::for_each_table_fixture; bound: projection_cases=9921, edited_views=146592, observations=156513`
- Exhaustive differential test: `graph_and_table_routes_commute_on_the_independent_relational_carrier; command: cargo nextest run --release -p panproto-lens --test reference_table_square_relational --no-tests=fail -E 'test(=graph_and_table_routes_commute_on_the_independent_relational_carrier)'`
- Fixture-square differential test: `table_square_agrees_with_the_reference_on_the_fixture_scope; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=table_square_agrees_with_the_reference_on_the_fixture_scope)'`
- Property differential test: `randomized_relational_table_square_differential; command: cargo nextest run --release -p panproto-lens --test reference_table_square_relational --no-tests=fail -E 'test(=randomized_relational_table_square_differential)'`
- File: `crates/panproto-lens/src/dispatch.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-inst/src/error_detail.rs`
- File: `crates/panproto-inst/src/view_ref.rs`
- File: `crates/panproto-lens/tests/reference_table_square_relational.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-reference/src/pages/lenses/squares.rs`
- File: `crates/panproto-reference/src/pages/lenses/lens.rs`
- File: `crates/panproto-reference/src/pages/lenses/domain.rs`
- File: `crates/panproto-reference/src/pages/lenses/graph.rs`
- File: `crates/panproto-reference/src/pages/lenses/table.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A protolens instantiates at a schema only where its precondition holds {#L-lenses-19}

### Statement

For a protolens with source transform $F$, target transform $G$ and schema $S$, checked instantiation first checks the precondition against $S$ and refuses before either transform is evaluated when it fails. When the precondition holds, the resulting lens has source $F(S)$, target $G(S)$ and the migration that its steps state: each vertex and edge of $F(S)$ has the image that the elementary steps of $G$ give it, the edges that the complement constructor severs are severed, and the data of a dropped edge is nested where the constructor says under which vertices; its plan either compiles or refuses with the plan error. The executable schema certificate covers the four elementary cases in which $F$ is the identity, an ordered two-clause false precondition, and a reachable plan-compilation refusal. The instance certificate in [L-lenses-20](#L-lenses-20) includes those two refusals as application cases rather than inferring them from successful instantiations.

### Outside the domain

A schema that fails the precondition is refused before instantiation: the reference returns `FalsePrecondition`, whereas production returns `LensError::ProtolensInapplicable` with the complete nonempty list of failed clauses. The differential compares this typed inapplicability category and its ordering. Its two transform drivers count calls, and both counts remain zero. A plan that does not compile returns the normalized plan error; the boundary witness produces an expansion with 65,536 intermediate vertices and 65,537 hops, one more than a synthesized key can number.

### Definitions used

A protolens is a schema-indexed family of lenses given by a precondition and a construction of the target schema and migration from the source schema.

### Proof

1. Production's `instantiate_checked` and the reference schema-instantiation operation evaluate the precondition on $S$ and return the refusal when it does not hold, without evaluating either transform or constructing the migration (definition). The false-precondition witness registers counting, rejecting drivers for both transforms; both counters remain zero, while production retains the two failed clauses in their declared order and the reference retains the ordered conjunction. Production's lower-level `instantiate` remains available only for callers that have already discharged this precondition.
2. Otherwise it computes $F(S)$ and $G(S)$, evaluating each transform once, constructs the migration that the steps state, and binds the three as a lens (definition). In the four elementary cases of the executable certificate, $F$ is the identity, so the lens source is $S$.
3. Compiling the plan of that lens is the plan compilation of [L-lenses-3](#L-lenses-3) step 1, which either succeeds or refuses. The plan-refusal witness starts with one direct source edge and uses a public enrichment transform to replace it with a path through 65,536 fresh intermediate vertices, under which its complement constructor nests the edge. Both compilers thus calculate 65,537 hops and return `ExpansionTooLong` with the same endpoints and count.
4. The executable oracle constructs each bounded reference target and migration from the elementary operation itself, without reading production's applicability verdict, target schema or compiled migration. On success, the differential compares the schemas exactly and the migrations by their exact observable semantics, quotienting only a resolver entry that repeats the unique direct target edge. The two boundary witnesses compare the refusal categories, clause order, transform-call counts and normalized plan-error payloads exactly.

### Executable counterpart

- Law ID: `lenses.protolens-schema-transform`
- Reference: `panproto_reference::lens::protolens_schema`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_protolens_schema_case; bound: cases=66, elementary_cases=64, refusal_witnesses=2, failed_precondition_clauses=2, expansion_intermediates=65536, expansion_hops=65537`
- Exhaustive differential test: `protolens_schema_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=protolens_schema_law_certificate)'`
- Property differential test: `randomized_protolens_schema_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_protolens_schema_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/graph_protolens.rs`
- File: `crates/panproto-lens/src/error.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Applying a protolens to an instance is get of its instantiation {#L-lenses-20}

### Statement

For a graph protolens, a schema $S$ and a graph instance $s$ of $F(S)$, instance application calls checked instantiation at $S$ ([L-lenses-19](#L-lenses-19)) and returns that lens together with $\operatorname{get}$ of it on $s$: the view and the complement bound to the instantiated lens's identity envelope, so a later put cannot detach the residue from the lens that produced it. We call the equality between instance application and instantiated get the protolens-instance graph-parity claim. Its finite certificate specializes to the four elementary cases in which $F$ is the identity and includes three application-level refusal boundaries explicitly.

### Outside the domain

A schema that fails the precondition is refused before either transform runs, as in [L-lenses-19](#L-lenses-19). A 65,537-hop plan refuses during checked instantiation, before graph get begins. The remaining named witness instantiates an exact identity lens over the fan schema and supplies a hyper-edge-shaped node with no parent edge; both implementations return the typed `MalformedFan` refusal from graph get rather than a partial application.

### Definitions used

Protolens and checked instantiation are those of [L-lenses-19](#L-lenses-19); graph get and the identity envelope are defined at the head of this page.

### Proof

1. Graph application calls `instantiate_checked` and returns its refusal unchanged (definition; [L-lenses-19](#L-lenses-19) step 1).
2. On success it runs get of the instantiated lens on $s$, which stamps the complement with that lens's envelope ([L-lenses-3](#L-lenses-3) step 1), and returns the lens, view and complement (definition). The differential independently recomputes the reference lens and checks that each returned complement carries that implementation's exact envelope. Because production and reference hash different canonical encodings, it compares the envelope's semantic preimage instead of equating the hash bytes. The source and target agree; independently compiled vertex images, edge fates, contraction pairs, hyper-edge resolution, conditional coordinates, transformed-coordinate sets and ordered possible output fields agree; and the shape and format version agree. This comparison quotients a resolver entry only when it repeats the unique direct target edge.
3. The bounded product has four elementary protolenses and sixteen schemas. The independent graph-state count sums to 116,208 over those schemas, giving 464,832 elementary application cases. Three additional variants exercise the false precondition, the overlong plan and the malformed fan in their execution order. The certificate thus has 464,835 cases, and each refusal variant is dispatched by the exhaustive test rather than recorded as supplemental metadata.

### Executable counterpart

- Law ID: `lenses.protolens-instance-transform`
- Reference: `panproto_reference::lens::protolens_instance`
- Enumerator: `panproto_reference::enumerate::lenses::for_each_protolens_instance_case; bound: schemas=16, protolenses=4, nodes=3, edges=3, graph_states=116208, elementary_cases=464832, false_preconditions=1, plan_refusals=1, get_refusals=1, refusal_witnesses=3, cases=464835`
- Exhaustive differential test: `protolens_transforms_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=protolens_transforms_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_protolens_instance_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_protolens_instance_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/graph_protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/protolens.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Each elementary protolens kind is a relabelling, a restriction or an extension of the schema {#L-lenses-21}

### Statement

The lens DSL compiles `rename_sort`, `rename_op`, `pullback`, `add_equation`, `drop_equation`, `drop_sort`, `drop_op`, `add_sort` and `add_op` to one elementary protolens each, `rename_field` to an edge-name rename and `remove_field` to a sort drop; drop edge and add edge are the remaining kinds its fused chains use. Each of these twelve kinds has one of three shapes. At a schema $S$ that satisfies the kind's precondition, the kind constructs a target $T$ and a migration $m$ from $S$ to $T$, and its instance semantics is the graph lens $(m, S, T)$, so get, put, the complement and every put-domain refusal are those of [L-lenses-3](#L-lenses-3) and [L-lenses-4](#L-lenses-4). The shapes, and what get and put do on a schema-valid source $s$ with $\operatorname{get}(s) = (v, c)$, are these.

1. A **relabelling** renames vertex kinds, and renames edges by a map $\rho$ that is injective on the edges of $S$. Every vertex and edge survives, and each renamed edge is recorded in the edge remap. Rename sort, rename operation, rename edge name, pullback along a renaming morphism, add equation and drop equation are relabellings, the last two with the identity map because a schema records no equations. The view $v$ is $s$ with each edge label $e$ replaced by $\rho(e)$, and $c$ records no node, edge, anchor, field or value. GetPut holds on every source, and PutGet holds on every view in $D(c)$, which admits a view exactly when its anchors are vertices of $T$, its labels are edges of $T$ and it satisfies the remaining clauses of [L-lenses-4](#L-lenses-4).
2. A **restriction** keeps a subschema of $S$, and $m$ is its inclusion. Drop sort removes every vertex whose id or kind is the name, drop operation every edge of the kind, and drop edge every edge between the two vertices with the name, of any kind; an edge or hyper-edge incident to a removed vertex goes with it. The view $v$ is $s$ without the nodes anchored at removed vertices and without the edges whose label was removed or which touch a removed node, and $c$ holds exactly those nodes and edges. GetPut holds on every source and PutGet on every view in $D(c)$. A restriction is on the Delta fragment, so the cascade and the largest-preimage reading of [L-lenses-4](#L-lenses-4) apply to deletions from $v$.
3. An **extension** adds a vertex or an edge, so that $S$ is a subschema of $T$, and every source vertex and edge survives under its own name. Add sort adds its vertex, and add edge and add operation add their edge when both endpoints are vertices of $S$. The view $v$ is $s$ itself and $c$ records nothing. GetPut holds on every source, and PutGet holds on every view in $D(c)$, which contains no node anchored at an added vertex and no edge with an added label. An extension thus loses nothing at get, while put accepts only views that leave the added part empty.

The instance-level carrier enumerates sixteen parameterizations of the twelve kinds over fourteen two-vertex schemas: 10,848 applications and 388,847 puts.

### Outside the domain

A schema that fails the precondition is refused before instantiation with `LensError::ProtolensInapplicable`, as in [L-lenses-19](#L-lenses-19): rename sort needs a vertex of the renamed kind, drop sort a vertex with the name as its id or kind, and rename operation and drop operation an edge of the kind; the other kinds apply to every schema. A rename of operations that would send two distinct edges to one edge is refused at instantiation with `LensError::ProtolensError` (the reference's `IdentifiesEdges`, naming the least such pair), since identifying two edges is not a relabelling. A view outside $D(c)$ is refused by put with the first violation of [L-lenses-4](#L-lenses-4). For the three shapes the characteristic violations are `UnrepresentableViewEdge` for a view edge whose label is a source label the relabelling renamed, a removed label or an added label; `AmbiguousReverseAnchor` with no candidates for a view node anchored at a removed or an added vertex; and `IdCollision` for a view node or edge that reuses the id of a node or edge a restriction set aside.

### Definitions used

Lens, get, put, put domain and the Delta fragment are defined at the head of this page; restoration and the cascade are those of [L-lenses-4](#L-lenses-4), and checked instantiation is that of [L-lenses-19](#L-lenses-19). Three choices fix the kinds where the theory leaves the schema operation open, and the reference makes the same choices. A rename of an edge name onto a name that an edge between the same vertices already carries leaves that edge unrenamed, so the rename stays injective. A pullback renames every vertex kind at once and then every edge kind at once, so a morphism that swaps two sorts swaps them. Add sort with the id of a vertex already in $S$ replaces that vertex's kind, and add edge or add operation with an endpoint that is not a vertex of $S$ leaves the schema unchanged. Protolenses that carry a value-level transform (sort coercion, directed equations, `add_field`, `apply_expr` and `compute_field`), the sort merge, fused chains of several kinds (`add_field`, `hoist_field` and `nest_field`) and scoped protolenses are not in this law's domain; [L-lenses-22](#L-lenses-22) to [L-lenses-27](#L-lenses-27) state them.

### Proof

1. Production instantiation computes $T$ by the kind's schema transform and $m$ by comparing $S$ with $T$, recording explicitly the vertices a transform drops or adds by id and the operations it renames; the reference constructs $T$ and $m$ directly from the shape (definition of the three shapes). The differential compares production's target schema with the reference's, then the instance outputs.
2. Relabelling, get: $m$ is the identity on vertices and $\rho$ on edges, so the plan keeps every edge, with the edge-remap image as its direct image, and drops nothing ([L-lenses-3](#L-lenses-3) step 1). The complement's dropped sets are empty, every recorded anchor, field and value equals its view counterpart, and the preimage rule returns each source label from its image because $\rho$ is injective, so `original_edges` is empty ([L-lenses-2](#L-lenses-2)). Hence $v = \rho(s)$ and $c$ records nothing.
3. Relabelling, GetPut and PutGet: for a view $w \in D(c)$, clause 3 maps each edge back to $\rho^{-1}$ of its label, the unique preimage, and every anchor is its own preimage. Restoration therefore returns $\rho^{-1}(w)$ with nothing added from $c$ ([L-lenses-4](#L-lenses-4)). For $w = v$ this is $s$, and get of $\rho^{-1}(w)$ is $w$ by step 2.
4. Restriction: the plan drops exactly the removed vertices and labels, and an edge with a dropped endpoint, so $v$ and $c$ are as stated ([L-lenses-2](#L-lenses-2)). For $w \in D(c)$, restoration returns $w$ together with the dropped nodes and the dropped edges minus the cascade, with no id collision (clause 1); get removes exactly what $c$ restored, because every restored node has a removed anchor and every restored edge a removed label or a removed endpoint, and keeps $w$, whose anchors and labels lie in $T$ (clauses 3 and 4). Thus PutGet holds, and for $w = v$ the cascade is empty, so put returns $s$.
5. Extension: every source vertex and edge survives under its own name, so the plan keeps each edge as itself, $v = s$, and $c$ records nothing ([L-lenses-2](#L-lenses-2)). A view node anchored at an added vertex has no preimage anchor and fails clause 4, and a view edge with an added label has no source edge whose fate keeps that label and fails clause 3. On the remaining views restoration and get are both the identity, which gives GetPut and PutGet.
6. Refusals: the precondition is checked before either transform runs ([L-lenses-19](#L-lenses-19) step 1). Production's operation rename checks injectivity in edge order and refuses on the first collision; the reference relabelling refuses on the least colliding pair. The carrier exercises both collisions, renaming `p` onto `q` on the schemas that hold both `p/x` and `q/x`.
7. The certificate's counts are derived without the generators. A carrier schema with $k$ edges, all from `a` to `b`, has $21 + 8k + 8k^2$ source states with at most two nodes and two edges: one empty state, four one-node states, and for two nodes four anchor pairs and four value masks, of which the two mixed pairs admit $1 + k + k^2$ edge sequences. A view schema with $V$ vertices and $k_U$ edges has $1 + 2V + 4V^2 + 8k_U$ views with at most two nodes and one edge. Summing over the fourteen schemas gives 678 sources and so 10,848 applications. The sixteen parameterizations have 19 inapplicable and 2 identifying pairs among their 224 kind and schema pairs, leaving 203 instantiated pairs, and summing sources times views over those pairs gives 388,847 puts.

### Executable counterpart

- Law ID: `lenses.elementary-protolens-instances`
- Reference: `panproto_reference::lens::ElementaryProtolens::target_and_migration`
- Enumerator: `panproto_reference::enumerate::lenses::elementary_protolens_count_certificate; bound: kinds=16, schemas=14, source_states=678, get_cases=10848, inapplicable=19, identifying=2, instantiated=203, put_cases=388847`
- Exhaustive differential test: `elementary_protolens_kinds_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=elementary_protolens_kinds_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_elementary_protolens_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_elementary_protolens_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/graph_protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/elementary.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A fused chain is the graph lens of its structural migration {#L-lenses-22}

### Statement

The lens DSL compiles `add_field`, `hoist_field` and `nest_field` to chains of elementary kinds that are fused into one protolens, and a horizontal composition fuses each part's chain the same way. A fused chain $P_1; \dots; P_n$ applies at a schema $S$ when each $P_i$'s precondition holds at $S_{i-1}$, where $S_0 = S$ and $S_i$ is the target of $P_i$ at $S_{i-1}$ ([L-lenses-21](#L-lenses-21)). Its target is $T = S_n$, and its instance semantics is the single graph lens $(m, S, T)$ of the *structural migration* $m$, so get, put, the complement and every put-domain refusal are those of [L-lenses-3](#L-lenses-3) and [L-lenses-4](#L-lenses-4). The structural migration is defined from $S$, $T$ and the image $\rho$ of each source vertex and edge, which follows it through each step's own map, each step at its running schema, and is undefined once a step drops it:

1. a vertex survives when every step keeps it (no kind renames a vertex id, so $\rho$ is the identity on the vertices it keeps);
2. an edge $e$ with $\rho(e)$ defined survives with image $\rho(e)$, is remapped when $\rho(e) \ne e$, and the surviving edges are both ends of every surviving edge; an edge $e$ of $S$ from $u$ to $v$, both surviving, with $\rho(e)$ undefined is severed when some edge of $T$ runs from $u$ to $v$, so that get drops it even where that edge of $T$ carries the name of $e$ as the image of another edge (a swap of two operations and then the drop of one, say);
3. the contraction resolver sends each pair $(u, v)$ of surviving vertices that no edge of $S$ joins, and that exactly one edge of $T$ joins from $u$ to $v$, to that edge;
4. an edge of $S$ from $u$ to $v$, where $u$ and $v$ are vertices of $T$ that no edge of $T$ joins, expands along the unique shortest path of $T$ from $u$ to $v$ whose interior vertices are vertices of $T$ absent from $S$, when that interior is nonempty.

For `hoist_field` (add an edge from the parent to the child, then drop the intermediate), clause 3 contracts each path from a parent node through an intermediate node to a child node onto the new edge: get synthesizes that edge, the complement records it under its contraction key with the intermediate node and both path edges as dropped, and put of a view that deletes or rewires a synthesized edge is refused with `SynthesizedEdited`. For `nest_field` (add the intermediate vertex and the two edges through it, then drop the direct edge), clause 4 expands each direct edge into a synthesized intermediate node and two synthesized edges, and put of a view that deletes or edits one of them is refused with `SynthesizedEdited`. For `add_field`, the added field vertex has no node, and get writes the field's default under the field's name on every node of the parent that lacks that field; put removes a default it wrote and refuses a view that changes or removes it with `DerivedCellEdited`, while a field the source already carried stays an ordinary editable field. GetPut holds on every source whose get succeeds, and PutGet on every view in $D(c)$.

The fused carrier enumerates the three fused DSL chains and seven scoped protolenses ([L-lenses-23](#L-lenses-23)) over the eight schemas on the vertices `p`, `i` and `c` with each subset of the edges `p -> i`, `i -> c` and `p -> c`: 74,480 applications and 1,534,344 puts. The fused two-step carrier enumerates every ordered pair of the sixteen elementary parameterizations of [L-lenses-21](#L-lenses-21) as one fused chain over the fourteen two-vertex schemas: 112,128 applications and 961,969 puts.

### Outside the domain

A schema at which some step's precondition fails is refused before instantiation with `LensError::ProtolensInapplicable`, its reasons naming the step; a step whose relabelling would identify two edges is refused the same way, its reason carrying the identification. A source whose get refuses is refused as in [L-lenses-3](#L-lenses-3): 192 sources of the fused carrier, each a `hoist_field` (plain, or scoped at `p`) on the schema that already has the direct edge `p -> c`, at a source holding a path from a `p` node through an `i` node to a `c` node: the target then has two edges from `p` to `c`, the hoisted one and the direct one, so the resolver resolves neither and get refuses the contraction with `AmbiguousEdge`. A view outside $D(c)$ is refused by put with the first violation of [L-lenses-4](#L-lenses-4).

### Definitions used

Lens, get, put, put domain and the complement are defined at the head of this page, the graph lens's contraction and expansion keys in [L-lenses-2](#L-lenses-2) and [L-lenses-4](#L-lenses-4), and the elementary kinds in [L-lenses-21](#L-lenses-21). A fused chain is one lens, not the composite of its steps' lenses ([L-lenses-24](#L-lenses-24)); the two differ exactly where clause 3 or 4 contracts or expands a path. Clauses 1 and 2 are the composite's: a vertex or edge a step drops stays dropped even when a later step adds one under its name, so a fused drop and re-add loses the data as the sequential composite does. Clauses 3 and 4 are what make `hoist_field` and `nest_field` move data rather than drop it. The reference's `FusedAddFieldDefault` value layer is the `add_field` default at the parent `p` with the field `f` and the default `0`, written once beside the reference rather than derived from production's transform.

### Proof

1. Production instantiates a fused chain by composing its steps' schema transforms into one transform, computing $T$, and comparing $S$ with $T$; it then follows each source vertex and edge through the steps' own instantiated maps, each at its running schema, and keeps the resolver on surviving vertices. The reference computes $T$ by recursion on the steps and $\rho$ by composing the steps' images ([L-lenses-21](#L-lenses-21)), and builds $m$ by clauses 1 to 4. The differential compares the targets and then the instance outputs.
2. Clauses 1 and 2 make $m$ a migration whose edge map is the composite of the steps' edge maps restricted to what survives to $T$; on a chain with no contraction or expansion, get is therefore restriction along that composite ([L-lenses-3](#L-lenses-3)), and GetPut and PutGet hold on $D(c)$ by [L-lenses-4](#L-lenses-4).
3. Clause 3 resolves a pair only when no source edge joins it. A source edge between surviving vertices therefore keeps its own image or is dropped, and is never carried onto another target edge; a path through a dropped vertex is contracted onto the resolved edge, which is the edge `hoist_field` adds when the schema has no other edge from the parent to the child.
4. Clause 4 expands a direct edge that a chain dropped while adding a path through new vertices, which is `nest_field`'s shape; the synthesized nodes and edges are keyed by the source edge and hop, so put restores the direct edge and refuses an edit of a synthesized element ([L-lenses-4](#L-lenses-4)).
5. The `add_field` default is a value-layer field writer whose restore removes a written default and refuses its edit, so PutGet holds on the views that leave a written default unchanged ([L-lenses-4](#L-lenses-4) clause on derived cells).
6. The certificate counts are derived without the generators: a carrier schema's source states come from the anchor-multiplicity formula of [L-lenses-21](#L-lenses-21), here with three vertices, at most three nodes and at most two edges (7,448 sources over the eight schemas); the puts are, for every source whose get succeeds, the view and its one-step edits, counted by the closed-form per-view edit count of [L-lenses-8](#L-lenses-8)'s single-step basis.

### Executable counterpart

- Law ID: `lenses.fused-protolens-instances`
- Reference: `panproto_reference::lens::ProtolensTerm::at`
- Reference: `panproto_reference::lens::structural_migration`
- Enumerator: `panproto_reference::enumerate::lenses::fused_protolens_count_certificate; bound: kinds=10, schemas=8, source_states=7448, get_cases=74480, inapplicable=0, identifying=0, instantiated=80, get_refusals=192, put_cases=1534344`
- Enumerator: `panproto_reference::enumerate::lenses::composite_protolens_count_certificate; bound: kinds=256, schemas=14, source_states=438, get_cases=112128, inapplicable=777, identifying=54, instantiated=2753, get_refusals=0, put_cases=961969`
- Exhaustive differential test: `fused_and_scoped_protolenses_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=fused_and_scoped_protolenses_agree_with_the_reference_exhaustively)'`
- Exhaustive differential test: `fused_two_step_chains_of_elementary_protolenses_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=fused_two_step_chains_of_elementary_protolenses_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_fused_and_scoped_protolens_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_fused_and_scoped_protolens_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/graph_protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/composite.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A scoped protolens applies its inner protolens to the part of the schema reachable from its focus {#L-lenses-23}

### Statement

The lens DSL compiles a `scoped` step to `map_items` of its inner steps' fused chain at the focus vertex. At a schema $S$ whose vertices include the focus $f$, let the scope $R$ be the set of vertices reachable from $f$ along edges, $f$ included, and $S_R$ the subschema on $R$ with the edges between its vertices. The scoped target is the merge of $S$ outside $R$ with the inner protolens's schema transform of $S_R$: the vertices outside $R$ with the transformed scope's vertices, the edges with an endpoint outside $R$ with the transformed scope's edges, less every edge with an endpoint that is no longer a vertex. Edge images are the inner images inside the scope and the identity outside it. The instance semantics is the graph lens of the structural migration of [L-lenses-22](#L-lenses-22) from $S$ to that target, with get, put, complement, refusals, GetPut and PutGet as there.

The carrier scopes at `i` a sort drop, a sort rename, an edge-name rename, an edge drop and a sort addition, at `p` the fused `hoist_field`, and at `c` the drop of the focus itself; its counts are those of [L-lenses-22](#L-lenses-22)'s fused carrier.

### Outside the domain

A schema without the focus vertex is refused before instantiation with `LensError::ProtolensInapplicable`. The inner protolens's own precondition is not checked: within the scope its transform runs as a schema transform, so an inner rename of a kind the scope lacks is the identity there. A view outside $D(c)$ is refused by put as in [L-lenses-4](#L-lenses-4).

### Definitions used

Reachability, the scope, the merge and the structural migration are defined in the statement and in [L-lenses-22](#L-lenses-22). Two choices fix what the theory leaves open. A vertex the transformed scope shares with the outside takes the scope's kind. An edge from outside the scope into a vertex the inner protolens removed goes with that vertex, as a sort drop takes its incident edges ([L-lenses-21](#L-lenses-21)).

### Proof

1. Production extracts the reachable subschema, applies the inner transform, merges it back, and then removes every vertex the inner transform removed together with the edges and declarations outside the scope that name it; the reference computes the same merge from its definition. The differential compares the targets, including the scoped drop of the focus `c` beside the edge `p -> c`, whose edge the merge removes.
2. With the target fixed, the instance semantics is that of [L-lenses-22](#L-lenses-22) on the scoped edge images, and its laws follow from there.

### Executable counterpart

- Law ID: `lenses.scoped-protolens-instances`
- Reference: `panproto_reference::lens::ProtolensTerm::transform`
- Enumerator: `panproto_reference::enumerate::lenses::fused_protolens_count_certificate; bound: kinds=10, schemas=8, source_states=7448, get_cases=74480, inapplicable=0, identifying=0, instantiated=80, get_refusals=192, put_cases=1534344`
- Exhaustive differential test: `fused_and_scoped_protolenses_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=fused_and_scoped_protolenses_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_fused_and_scoped_protolens_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_fused_and_scoped_protolens_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/composite.rs`

## A sequential composite of protolenses composes get and put, with the pair of complements {#L-lenses-24}

### Statement

The lens DSL instantiates the stages of a compiled step list one after another, each at the schema its predecessor produced, and joins the lenses into a path ([Lens DSL semantics](../explanation/semantics/lens-dsl.md)). For protolenses $P_1, \dots, P_n$ applicable at their running schemas, with lenses $\ell_i$ from $S_{i-1}$ to $S_i$, the composite has

$$
\mathsf{get}(s) = (v_n, (c_1, \dots, c_n)) \text{ where } (v_i, c_i) = \mathsf{get}_{\ell_i}(v_{i-1}),\ v_0 = s,
$$

$$
\mathsf{put}(w, (c_1, \dots, c_n)) = \mathsf{put}_{\ell_1}(\cdots \mathsf{put}_{\ell_n}(w, c_n) \cdots, c_1).
$$

Its put domain is exact: $w$ is in $D(c_1, \dots, c_n)$ when $w_n = w$ lies in $D_{\ell_n}(c_n)$ and, for each $i$ from $n$ down to 2, $w_{i-1} = \mathsf{put}_{\ell_i}(w_i, c_i)$ lies in $D_{\ell_{i-1}}(c_{i-1})$. Every refusal is therefore some part's: `SynthesizedEdited` for an edited contraction or expansion of [L-lenses-22](#L-lenses-22), `DerivedCellEdited` for an edited default, and every other clause of [L-lenses-4](#L-lenses-4), reported at the rightmost part whose domain fails. GetPut holds on every source whose get succeeds, and PutGet on every view in the domain.

The composite carrier enumerates every ordered pair of the sixteen elementary parameterizations of [L-lenses-21](#L-lenses-21) over the fourteen two-vertex schemas with sources of at most two nodes and one edge: 112,128 applications and 953,227 puts.

### Outside the domain

A schema at which some part's precondition fails at its running schema, or whose relabelling would identify two edges, is refused before instantiation with `LensError::ProtolensError`, as each stage of a compiled document is; of the carrier's 3,584 pair and schema combinations, 777 fail a precondition and 54 identify two edges, leaving 2,753 composites, the same counts as the fused two-step carrier of [L-lenses-22](#L-lenses-22). A source whose get refuses at some part is refused there, located at that part. A view outside the domain is refused by put with the refusal of the rightmost part whose domain fails, located at its group of the path.

### Definitions used

Lens paths, their groups and located refusals are those of [L-lenses-13](#L-lenses-13) to [L-lenses-16](#L-lenses-16). Production's path may fuse two adjacent parts into one group ([L-lenses-16](#L-lenses-16)); its complement then holds one entry for both, and the differential compares that complement through put alone, comparing it entry by entry with the reference's list otherwise.

### Proof

1. GetPut: for $s$ with $\mathsf{get}(s) = (v_n, (c_i))$, GetPut of $\ell_n$ gives $\mathsf{put}_{\ell_n}(v_n, c_n) = v_{n-1}$, and induction down to $\ell_1$ gives $s$.
2. PutGet: for $w$ in the domain, each $w_{i-1}$ is in $D_{\ell_{i-1}}(c_{i-1})$ by definition, so PutGet of each part gives $\mathsf{get}_{\ell_i}(w_{i-1}) = (w_i, c'_i)$ for $i = 1, \dots, n$, and the composite view is $w_n = w$.
3. Domain: put of the composite is defined exactly when each part's put is, which is the stated condition, and the first failure met going right to left is the rightmost failing part.
4. Production instantiates each stage with its single-step chain at the running schema and folds get and put over the path's groups; the differential compares targets, views, complements (when unfused), restored sources, refusals and the domain reports with the reference's `CompositeLens`.

### Executable counterpart

- Law ID: `lenses.sequential-protolens-composites`
- Reference: `panproto_reference::lens::CompositeLens::get`
- Reference: `panproto_reference::lens::CompositeLens::put`
- Reference: `panproto_reference::lens::CompositeLens::check_put_domain`
- Enumerator: `panproto_reference::enumerate::lenses::composite_protolens_count_certificate; bound: kinds=256, schemas=14, source_states=438, get_cases=112128, inapplicable=777, identifying=54, instantiated=2753, get_refusals=0, put_cases=953227`
- Exhaustive differential test: `sequential_composites_of_elementary_protolenses_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=sequential_composites_of_elementary_protolenses_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_sequential_composite_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_sequential_composite_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/lens_path.rs`
- File: `crates/panproto-reference/src/pages/lenses/composite.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A sort coercion rewrites every value of its sort and puts an edit back by its inverse {#L-lenses-25}

### Statement

The lens DSL compiles `coerce_sort` to a sort coercion with a forward expression $f$, an optional inverse $g$ and a declared class. At a schema $S$ with a vertex of the coerced kind, the target is $S$ (the coercion is recorded beside the schema, its vertices and edges unchanged), every vertex and edge survives under its own name, and every vertex of the coerced kind is transformed. Get replaces the value $x$ of each node of such a vertex by $f(x)$ when $x$ is present, and leaves an absent or null value as it is; the complement records the source value of each node whose value get changed. Put restores each such node's value from its view value $y$ and the recorded source value $x$:

1. when $y = f(x)$, put returns $x$, so an unedited value comes back exactly whatever the class;
2. when get recorded nothing and $f$ fixes $y$, put returns $y$;
3. otherwise $y$ is an edit: a coercion with no inverse refuses it with `TransformNotInvertible`, and one with an inverse returns $g(y)$ for a present $y$ (refusing a $y$ outside $g$'s domain the same way) and $y$ itself for an absent or null one.

A node at a vertex of another kind keeps its view value. GetPut holds on every source whose get succeeds. PutGet holds on the views whose edited values $y$ satisfy $f(g(y)) = y$, which is what the declared class promises: an isomorphism or a retraction declares $f \circ g = \mathrm{id}$ on the view's values, so every edit within $g$'s domain round-trips, while a projection or an opaque coercion has no inverse and its put domain is the views that edit no coerced value. The class decides what the complement must keep: an isomorphism keeps nothing it needs (its recorded values equal $g$ of the view's), a retraction keeps what $g$ cannot recover, and a projection or opaque coercion keeps every source value, which is why `invertible: true` refuses those classes.

The carrier enumerates four coercions of the kind `integer` (integer to string with its parse as inverse, declared an isomorphism; successor with predecessor as inverse, declared a retraction; successor with no inverse, declared a projection, and declared opaque) over three schemas: 324 applications and 3,624 puts.

### Outside the domain

A schema with no vertex of the coerced kind is refused before instantiation with `LensError::ProtolensInapplicable`. A source value outside $f$'s domain is refused by get with the field transform's failure. A view outside the put domain is refused by put with `TransformNotInvertible` at the edited node, or with the first other violation of [L-lenses-4](#L-lenses-4).

### Definitions used

The value layer and its restoration are those of [L-lenses-3](#L-lenses-3) and [L-lenses-4](#L-lenses-4). The reference's `SortCoercion` takes $f$ and $g$ as functions on its own values. The carrier's maps are written beside the reference on its values, not evaluated by the expression language; for an arbitrary coercion the expression evaluator, checked on the [Values](values.md) page, is the trusted boundary between a document's expressions and these maps. A coercion's declared class is checked against samples when the lens DSL compiles the step ([Lens DSL](lens-dsl.md)); this law takes the declaration as given, so an isomorphism whose $f \circ g$ is not the identity on some view value loses PutGet there.

### Proof

1. Production instantiates the coercion by recording the coercion beside the schema and attaching to every surviving vertex of the coerced kind a value transform with $f$, $g$ and the class; the reference's `SortCoercion::target_and_migration` marks the same vertices transformed. The differential compares the targets, views and complements.
2. GetPut: get records $x$ whenever $f(x) \ne x$, so clause 1 or 2 returns the source value of every node.
3. PutGet: for an edit $y$ in the domain, put returns $g(y)$ and get then shows $f(g(y)) = y$; for an unedited value it returns $x$ and get shows $f(x) = y$.
4. Refusals: an edit with no inverse has no source value whose image is $y$ that put could choose without guessing, so it is refused, which keeps PutGet on the domain.

### Executable counterpart

- Law ID: `lenses.sort-coercion-instances`
- Reference: `panproto_reference::lens::SortCoercion::target_and_migration`
- Enumerator: `panproto_reference::enumerate::lenses::coercion_count_certificate; bound: kinds=4, schemas=3, source_states=81, get_cases=324, inapplicable=0, identifying=0, instantiated=12, get_refusals=0, put_cases=3624`
- Exhaustive differential test: `sort_coercions_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=sort_coercions_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_sort_coercion_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_sort_coercion_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/coercion.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A sort merge relabels both sorts as the merged sort and keeps every node {#L-lenses-26}

### Statement

Merging two sorts identifies them: the lens DSL compiles `merge_sorts` with sorts $a$ and $b$ and merged name $m$ to one protolens, and the theory-level transform it denotes renames both $a$ and $b$ to $m$. At a schema $S$ with a vertex of kind $a$ and a vertex of kind $b$, the target $T$ is $S$ with every vertex of kind $a$ or $b$ given the kind $m$, all at once; vertex ids and edges are unchanged. The merge is thus a relabelling of [L-lenses-21](#L-lenses-21) with the kind map $a \mapsto m$, $b \mapsto m$ and the identity on edges, and its instance semantics is that relabelling's graph lens: get returns the source as the view, the complement records nothing, GetPut holds on every source, and PutGet holds on every view in $D(c)$. No two nodes are identified, since every node keeps its vertex, so the merger expression the step carries has no pair of values to combine and does not act on data.

The carrier enumerates four merges (of `s` and `t` into the fresh `m`, of `s` and `t` into `s`, of `s` with itself into `m`, and of `s` with the absent `u`) over the fourteen two-vertex schemas of [L-lenses-21](#L-lenses-21): 2,712 applications and 45,276 puts.

### Outside the domain

A schema without a vertex of kind $a$, or without one of kind $b$, is refused before instantiation with `LensError::ProtolensInapplicable`. A view outside $D(c)$ is refused by put with the first violation of [L-lenses-4](#L-lenses-4).

### Definitions used

Relabelling, its graph lens and its put domain are those of [L-lenses-21](#L-lenses-21). The protolens records the data of both sorts in its complement constructor and declares itself lossy, since the theory map that identifies two sorts is not injective; at the instance level every vertex keeps its id, so a view node's anchor names its source vertex and the complement of every application is empty.

### Proof

1. Production instantiates the merge by the simultaneous sort renaming that `rename_sort` uses, with both sorts sent to $m$, and compares $S$ with $T$; the reference's `ElementaryProtolens::target_and_migration` builds the relabelling with the same kind map. The differential compares the targets, then the views, complements and puts.
2. A kind map acts on vertices only, so the edge map is the identity, which is injective, and the relabelling never identifies two edges; the laws follow from [L-lenses-21](#L-lenses-21), step 3.
3. The certificate's counts are derived without the generators: the merges of `s` and `t` apply at the seven schemas whose vertices have kinds `s` and `t`, the merge of `s` with itself at all fourteen, and the merge with `u` at none, leaving 28 instantiated pairs of 56. A relabelling's view schema is its source schema, so a schema with $k$ edges contributes $(21 + 8k + 8k^2)(21 + 8k)$ puts, from the source and view counts of [L-lenses-21](#L-lenses-21) step 7; over the seven edge sets of a kind assignment that is $441 + 3 \cdot 1{,}073 + 3 \cdot 2{,}553 = 11{,}319$, and the four merges give $11{,}319 \cdot 4 = 45{,}276$ puts.

### Executable counterpart

- Law ID: `lenses.sort-merge-instances`
- Reference: `panproto_reference::lens::ElementaryProtolens::target_and_migration`
- Enumerator: `panproto_reference::enumerate::lenses::merge_sorts_count_certificate; bound: kinds=4, schemas=14, source_states=678, get_cases=2712, inapplicable=28, identifying=0, instantiated=28, put_cases=45276`
- Exhaustive differential test: `sort_merges_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=sort_merges_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_sort_merge_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_sort_merge_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-reference/src/pages/lenses/elementary.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## A value-level step rewrites the fields it names and puts an edit back through its inverse {#L-lenses-27}

### Statement

The value-level steps change data without changing the schema's shape. The lens DSL compiles `apply_expr` of a field $k$ by an expression $f$ with optional inverse $g$ to a rewrite of $k$ at the body vertex, `compute_field` of a target $t$ by an expression $f$ over a field $r$ to a computation of $t$, and an `add_field` of $t$ with a default $d$ to the fused addition of the field's vertex and edge ([L-lenses-22](#L-lenses-22)) together with the default, followed by a computation of $t$ when the step has an expression; a step with no declared class is a projection. A directed equation whose left side is an application $o(\dots)$ is a rewrite of the field $o$ at every vertex with an outgoing edge labelled $o$, with the equation's implementation as $f$ and its inverse as $g$, both reading the field's value as $x$; an equation whose left side is a variable names no field and leaves the data as it is. The schema transform of each step is that of its structure: the identity, or the field addition. At every node of the vertex the step runs at, get runs the step's program on the node's fields:

1. a rewrite replaces a present $k$ by $f(k)$ and leaves an absent $k$ absent;
2. a computation writes $f(r)$ under $t$, and refuses a node without $r$;
3. a default writes $d$ under $t$ when the node lacks $t$, and only where the step adds the field's vertex.

The complement records the source fields of every node whose fields get changed. Put follows the baseline-and-pullback rule of [L-lenses-4](#L-lenses-4): the baseline is the recorded fields with every view field no step writes (the view's fields when nothing was recorded); a field no executed step writes takes the view's presence and value; an output the view changed is taken back through the inverse of the step that wrote it, the latest first, a rewrite's inverse to $k$ and a computation's to $r$ when the view no longer shows $r$; the program is then replayed, and every written field the replay does not reproduce is refused, with `DerivedCellEdited` when a computation or a default wrote it last and `TransformNotInvertible` otherwise. Thus a rewrite with an inverse accepts any edit of $k$; a rewrite without one accepts only the edits that leave $k$ as get showed it; a computed field is derived from $r$, so an edit of $t$ is accepted only together with the edit of $r$ that reproduces it; and a written default must stay as written. GetPut holds on every source whose get succeeds and PutGet on every view in $D(c)$.

The carrier runs nine steps (`apply_expr` with and without an inverse, `compute_field` with and without one, `add_field` with and without an expression, and three directed equations) at the vertex `p` of two schemas, `p` with the attribute `n` and with the attributes `n` and `d`, over sources of at most two nodes at `p` whose fields `n` and `d` are each absent, `0` or `1`, putting back every view that changes each node by at most one edit (a field set absent or to `0`, `1` or `2`, or the node removed), with or without an added node: 1,638 applications and 144,992 puts.

### Outside the domain

A step whose written field is not an attribute of its vertex in the target schema is refused at instantiation with the plan refusal `UndeclaredTransformField`: of the carrier's eighteen pairs, the two computations on the schema without `d`. A source whose get runs a computation at a node without its read field, or a map outside its domain, is refused by get with `FieldTransformFailed` naming the written field: 192 sources of the carrier, at the four pairs that compute `d`. A view outside the put domain is refused by put with `DerivedCellEdited` or `TransformNotInvertible` at the node and field the replay does not reproduce, with `SurvivalPredicateRefused` at a node whose replay get refuses, or with the first other violation of [L-lenses-4](#L-lenses-4). A view edited at several nodes is reported completely: every node's `DerivedCellEdited` or `TransformNotInvertible`, and of the nodes whose replay get refuses only the first, since one get refuses once. Put returns the first of these in the order of [L-lenses-4](#L-lenses-4).

### Definitions used

The value layer, restoration and the baseline-and-pullback rule are those of [L-lenses-3](#L-lenses-3) and [L-lenses-4](#L-lenses-4), and the fused addition that of [L-lenses-22](#L-lenses-22). The reference's `FieldProgram` takes each step's maps as functions on its own values, written beside the reference and not evaluated by the expression language; for an arbitrary document the expression evaluator, checked on the [Values](values.md) page, is the trusted boundary between a step's expressions and these maps. The differential compares an evaluation failure's location and kind and not the evaluator's message. A field held by a child node rather than by the node itself is outside this law's domain.

### Proof

1. Production instantiates the structural part of each step (the empty chain, the fused field addition, or the directed equation's protolens, which attaches its rewrite at instantiation) and appends the step's field transforms at the body vertex, as a compiled stage is instantiated; the reference's `ValueStepTerm::at` builds the same target and migration with a `FieldProgram`. The differential compares the targets, views, complements, puts and domain reports.
2. GetPut: get records the source fields of every node it changes, so the baseline is the source's fields, every output is unchanged, nothing is pulled back, and the replay reproduces the view.
3. PutGet: on a view in the domain the replay reproduces every written field by the refusal clause, and every other field is the view's, so get of the restored source returns the view.
4. Refusals: a written field the replay cannot reproduce has no restored source whose get shows the view, so put refuses it rather than return a source whose view differs, which keeps PutGet on the domain.
5. The certificate's counts are derived without the generators. A node's fields take $3 \cdot 3 = 9$ maps, so each schema has $1 + 9 + 81 = 91$ sources, and the two schemas $182$; nine steps give $1{,}638$ applications. A view with $m$ nodes has $2 \cdot 8^m$ put views (each node unchanged, given one of three other choices for one of its two fields, or removed, with and without the added node). A step that computes nothing succeeds at every source, giving $2 + 9 \cdot 16 + 81 \cdot 128 = 10{,}514$ puts at each of its twelve pairs; a step that computes $d$ refuses the $91 - 43 = 48$ sources with a node lacking `n` and gives $2 + 6 \cdot 16 + 36 \cdot 128 = 4{,}706$ puts at each of its four pairs, so $12 \cdot 10{,}514 + 4 \cdot 4{,}706 = 144{,}992$.

### Executable counterpart

- Law ID: `lenses.value-level-step-instances`
- Reference: `panproto_reference::lens::FieldProgram::output_fields`
- Enumerator: `panproto_reference::enumerate::lenses::value_step_count_certificate; bound: kinds=9, schemas=2, source_states=182, get_cases=1638, inapplicable=2, identifying=0, instantiated=16, get_refusals=192, put_cases=144992`
- Exhaustive differential test: `value_level_steps_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=value_level_steps_agree_with_the_reference_exhaustively)'`
- Property differential test: `randomized_value_level_step_differential; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_value_level_step_differential)'`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/auto_lens.rs`
- File: `crates/panproto-reference/src/pages/lenses/field_program.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`

## Removing a field severs the edges into it {#L-lenses-28}

### Statement

Let $S$ be a schema and $\tau$ a field, and let $R$ be the set of the vertices of $S$ whose id or kind is $\tau$. The lens `remove_field`($\tau$) at $S$ has the target $S$ without the vertices of $R$ and their edges, and the structural migration that keeps every other vertex and every edge between two of them under its name, and severs the edges into $R$. The target schema is induced on the retained vertices, so a declaration that refers to a removed field is restricted or removed by schema induction. The statements below concern an instantiated lens and sources and views with no fans.

1. *Get.* On the domain of restriction to the induced schema, the graph view removes every node over $R$ and every edge with an end over $R$, with no synthesized edges. For a tree in the domain of restriction whose root lies outside $R$, the view removes every subtree whose root is over $R$.
2. *GetPut.* If the source satisfies the source constraints tested by put and $(v, c) = \operatorname{get}(s)$, then $\operatorname{put}(v, c) = s$.
3. *PutGet.* Let $(v, c) = \operatorname{get}(s)$, and let $w$ be a graph over the target, none of whose nodes or edges has the id of one that $c$ drops, and in which any retained endpoint of an edge in $c$ has its anchor from $s$. Suppose also that $w$ passes the put domain of [L-lenses-4](#L-lenses-4), including the source key and required cell checks on the restored source. Then $\operatorname{get}(\operatorname{put}(w, c)) = w$, with equal ids. The same holds for trees in the tree put domain, with equality of their visible sibling order.

A lens derived from a schema diff or from an alignment severs an edge into a removed vertex exactly when contraction runs along the edge and no contraction pair whose region holds it resolves in the target. `drop_sort`($\tau$) severs no edge.

### Outside the domain

A tree whose root is over $R$ is refused as `RootPruned`. Restriction may also refuse a schema or instance that violates a declaration. A fan whose hyperedge meets $R$ may be removed even when its holder is over a retained vertex. The graph and tree descriptions in statement 1 exclude this case. A schema with no vertex of id or kind $\tau$ is refused before instantiation ([L-lenses-19](#L-lenses-19)). The migration that the lens holds names only those edges into $R$ that lie on a walk between two vertices outside $R$ whose internal vertices are in $R$; by step 1 this is the same lens.

### Definitions used

A structural migration, its get on graphs and the words kept, realized and region are those of [L-restrict-and-contraction-17](./restrict-and-contraction.md#L-restrict-and-contraction-17), and tree get that of [L-restrict-and-contraction-15](./restrict-and-contraction.md#L-restrict-and-contraction-15). For the lens of the statement the complement of a graph holds the nodes over $R$ and the edges with an end over $R$, and put adds them to the view, an edge only when both its ends are there; the nodes of the view keep their anchors and its edges their labels, since the migration is the identity where it is defined. For a tree the complement holds the removed subtrees and the arcs into them, and put restores them where their endpoints remain. It pulls back visible arcs in view order, using the order in the complement to place the restored arcs.

### Proof

1. *Which edges matter.* Let $e$ be an edge into $R$ on no walk between two vertices outside $R$ through vertices in $R$. Get along a structural migration reads an edge of the graph that is not kept only as part of a walk that realizes a pair; a graph walk that realizes a pair has the labels of such a schema walk, and none of them is $e$. So severing $e$ changes no realized pair, and no view. In a tree, a kept node below an arc labelled $e$ would give such a walk, from the nearest node above the arc outside $R$, which exists when the root is outside $R$. So there is none, and the subtree below the arc is not in the view either way.
2. *Get on graphs.* Every vertex outside $R$ is kept under its name, and the vertices of $R$ are not. An edge between kept vertices is in the target and is not severed, since it does not end in $R$; it is kept under its label. A walk with an internal node over $R$ has an edge into $R$, which is severed. Thus no pair is realized, and the restriction on the stated domain keeps exactly the nodes and edges in statement 1.
3. *Get on trees.* An arc into a node over $R$ is severed, so the subtree below it is not visited; no other arc is severed, and no arc between kept nodes has the fate `Drop`. So the tree that remains is the tree without the subtrees whose roots are over $R$, and all its nodes are kept, with their arcs. Each label is its own image, so arcs from two source edges never land on one edge.
4. *GetPut.* By step 2 the view and the complement of a graph have together exactly its nodes and edges, with their anchors, payloads and labels, and both ends of each edge of the complement are there. This restoration reconstructs $s$, so its source constraints hold by hypothesis. By step 3, the same holds of a tree. In the unedited view, the visible arcs already have their source order, so placing the dropped arcs at their recorded positions recovers the source order.
5. *PutGet.* Let $h = \operatorname{put}(w, c)$. By the hypothesis on ids, the nodes of $h$ are those of $w$ and the dropped nodes of $c$, with no clash. Its edges consist of those in $w$ and those in $c$ with both ends present. The edges of $w$ have their labels between the same anchors in $S$ as in the induced schema. Each restored edge has its label from $s$, and its endpoints have their anchors from $s$ by restoration or by hypothesis. Thus $h$ has the required incidence and satisfies the source constraints by the put-domain premise. By step 2 for $h$, its view has the nodes that are not over $R$, which are those of $w$, and the edges without an end over $R$. Each edge of $c$ has an end over $R$ and each edge of $w$ has none, so these are the edges of $w$. Ids are unchanged. For a tree, restoration attaches the dropped subtrees at the endpoints that remain in $w$, interleaving their arcs with the visible arcs in the order $w$ gives those visible arcs. By step 3, get removes the restored subtrees, leaving the nodes, arcs, and visible sibling order of $w$.
6. *Diffs, alignments and `drop_sort`.* These sentences define which edges the lenses sever. $\blacksquare$

### Executable counterpart

- Law ID: `lenses.remove-field`
- Reference: `panproto_reference::lens::tree_component_view`
- Enumerator: every schema over `a`, `b` and `c` with one to three of four edges, every nonempty set of kept vertices and every nonempty severed set, crossed with every tree of at most three nodes and its graph
- Exhaustive differential test: `every_severing_lens_passes_the_law_gates_on_every_small_tree_and_graph; command: cargo nextest run --locked -p panproto-lens --test severed_edges_satisfy_the_lens_laws --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=every_severing_lens_passes_the_law_gates_on_every_small_tree_and_graph)'`
- Fixed differential test: `remove_field_drops_the_field_and_what_lies_below_it; command: cargo nextest run --locked -p panproto-lens --test severed_edges_satisfy_the_lens_laws --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=remove_field_drops_the_field_and_what_lies_below_it)'`
- Fixed differential test: `a_diff_lens_severs_exactly_where_no_contraction_resolves; command: cargo nextest run --locked -p panproto-lens --test severed_edges_satisfy_the_lens_laws --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_diff_lens_severs_exactly_where_no_contraction_resolves)'`
- Fixed differential test: `drop_sort_still_contracts; command: cargo nextest run --locked -p panproto-lens --test severed_edges_satisfy_the_lens_laws --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=drop_sort_still_contracts)'`
- Evidence scope: the five law gates of production on the single-step edits of each view, for the 350 severing lenses of the carrier, on the 1,990 trees and 3,490 graphs at which get is defined; these lenses are more than those of `remove_field`
- File: `crates/panproto-lens/src/protolens.rs`
- File: `crates/panproto-lens/src/diff_to_protolens.rs`
- File: `crates/panproto-lens/src/auto_lens.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`

## A case step puts a view back through the branch the view shows {#L-lenses-29}

### Statement

The lens DSL compiles a `case` step to one case transform at the body vertex: ordered branches, each a predicate and the value-level steps of [L-lenses-27](#L-lenses-27) it runs, and an `otherwise` list compiled as a last branch whose predicate is `true`. At every node of the vertex, get evaluates the predicates in order on the node's full fiber (its own fields and the values of its schema children), runs the steps of the first branch whose predicate is `true` and leaves a node no predicate selects as it is; a predicate that is `false` or not a boolean passes to the next branch, and one whose evaluation fails refuses get with `FieldTransformFailed` naming `<case branch i>`. Call the case *recognized* in the program of its vertex when its predicates read only fields of the node and no transform of that program writes, drops or renames a field they read.

Put follows the baseline-and-pullback rule of [L-lenses-27](#L-lenses-27), with one change to the baseline and one to the replay check:

1. *Recognition.* For a recognized case, the fields its predicates read take their presence and value from the view in the baseline, so the baseline run selects the branch the view shows; for any other case the baseline is the recorded source, and the run selects the branch get selected.
2. *Pullback.* An edited output is taken back through the inverses of the steps of the branch the baseline run selected, the latest first.
3. *Switch.* When the replay of the restored source selects another branch than the baseline run and does not show the view, put refuses the node with `CaseBranchSwitched`, naming the branch it inverted and the branch the replay selects, in place of the node's field refusals. A replay that selects another branch and shows the view is accepted.

GetPut holds on every source whose get succeeds, and PutGet on every view in $D(c)$. A view that edits a recognized discriminator moves the node to the branch the view shows, and put accepts every edit that branch's inverses reach; the coercion class of a recognized case is thus the composite of its branches' classes, that of a case whose branches are all the identity is `Iso`, and that of any other case is `Opaque`.

The carrier runs five case steps at the vertex `p` of the two schemas of [L-lenses-27](#L-lenses-27), over its sources and views: branches on `d = 0` and `d = 1` rewriting `n` by successor and by predecessor, each with the other as inverse; a branch on `n = 0` rewriting `n` by successor before an unconditional branch rewriting it by predecessor; a branch on `d = 0` rewriting `n` twice by successor before an unconditional branch rewriting it by successor with no inverse; a branch on `n = 0` computing `d` as the successor of `n` with no inverse; and a branch on `d = 0` computing `d` with predecessor as its inverse. The first, third and fourth are recognized; the second and fifth read a field one of their branches writes. These give 910 applications and 37,008 puts.

### Outside the domain

A branch that computes `d` at the schema without `d` is refused at instantiation with `UndeclaredTransformField`: two of the carrier's ten pairs. A source with a node whose first evaluated predicate reads an absent field, or whose selected branch computes from an absent field, is refused by get: 396 sources of the carrier. A view outside the put domain is refused with `CaseBranchSwitched` at a node whose replay selects another branch and differs from the view, with `DerivedCellEdited` or `TransformNotInvertible` at a node whose replay selects the same branch and does not reproduce a written field, or with the first other violation of [L-lenses-4](#L-lenses-4).

### Definitions used

The value layer, the baseline-and-pullback rule and the value-level steps are those of [L-lenses-4](#L-lenses-4) and [L-lenses-27](#L-lenses-27). The reference's `CaseProgram` takes each branch as a guard, the fields it reads and a `FieldProgram`, its guards and maps written as functions on the reference's values and not evaluated by the expression language; the expression evaluator is the trusted boundary for an arbitrary predicate, as in [L-lenses-27](#L-lenses-27). Recognition in production reads a predicate's footprint, which refuses to name fields for a predicate that reads other elements or the instance; such a case is not recognized. A case under a path, at a child of the node, is `Opaque`.

### Proof

1. Production compiles the step to a `FieldTransform::Case` appended at the body vertex, as a compiled stage is instantiated; the reference's `CaseStepTerm::at` builds the same target and migration with a `CaseProgram`. The differential compares the targets, views, complements, puts and domain reports.
2. GetPut: get records the source fields of every node it changes. On the unedited view a recognized case's discriminators equal the recorded ones, so in either case the baseline is the source's fields and selects the recorded branch; every output is unchanged, nothing is pulled back, and the replay reproduces the view.
3. PutGet: on a view in the domain the replay either selects the baseline's branch and reproduces every written field by the refusal clause of [L-lenses-27](#L-lenses-27), or selects another branch and shows the view by the switch clause; every other field is the view's, so get of the restored source returns the view.
4. Refusals: a node whose replay disagrees with the view has no restored source through the inverted branch whose get shows the view, so put refuses it rather than return a source whose view differs; reporting the switch in place of the field refusals names the cause, a branch the pullback did not invert.
5. Class: for a recognized case every view determines the branch the baseline selects, and the pullback runs that branch's inverses, so put accepts what the branch's class admits and the case's class is the composite of its branches' classes; for an unrecognized case put inverts only the recorded branch and refuses a switch the replay does not reproduce, so no class finer than `Opaque` holds of every branch it may meet.
6. The certificate's counts are derived without the generators. Each kind has 182 sources over the two schemas, so five kinds give 910 applications. A view node has 2 alternatives (unchanged or removed) and, for each of its two fields, the choices among absent, `0`, `1` and `2` other than the one it shows, three when it shows one of them and four when an arm wrote a value outside them; a view has twice the product of its nodes' alternatives. Summed over the sources whose get succeeds, the five kinds give 9,804, 9,412, 9,804, 4,706 and 3,282 puts, 37,008 in all. Get refuses the 48 sources per schema with a node lacking the first guard's field for each of the three kinds at both schemas and for the fourth at the schema with `d`, and the 60 sources with a node lacking `d` or holding `d = 0` without `n` for the fifth: $3 \cdot 96 + 48 + 60 = 396$. $\blacksquare$

### Executable counterpart

- Law ID: `lenses.case-step-instances`
- Reference: `panproto_reference::lens::CaseProgram::output_fields`
- Enumerator: `panproto_reference::enumerate::lenses::case_step_count_certificate; bound: kinds=5, schemas=2, source_states=182, get_cases=910, inapplicable=2, identifying=0, instantiated=8, get_refusals=396, put_cases=37008`
- Exhaustive differential test: `case_steps_agree_with_the_reference_exhaustively; command: cargo nextest run --locked -p panproto-lens --test reference_lenses --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=case_steps_agree_with_the_reference_exhaustively)'`
- Fixed differential test: `a_case_the_view_shows_puts_back_every_view_its_inverses_reach; command: cargo nextest run --locked -p panproto-lens --test case_transforms_round_trip --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_case_the_view_shows_puts_back_every_view_its_inverses_reach)'`
- Fixed differential test: `the_first_branch_whose_predicate_holds_runs_and_no_match_passes_through; command: cargo nextest run --locked -p panproto-lens --test case_transforms_round_trip --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_first_branch_whose_predicate_holds_runs_and_no_match_passes_through)'`
- Fixed differential test: `a_table_case_puts_a_discriminator_edit_back_through_the_branch_the_view_shows; command: cargo nextest run --locked -p panproto-lens --test table_lens_laws --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_table_case_puts_a_discriminator_edit_back_through_the_branch_the_view_shows)'`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-lens/src/graph_lens.rs`
- File: `crates/panproto-lens/src/table_lens.rs`
- File: `crates/panproto-reference/src/pages/lenses/field_program.rs`
- File: `crates/panproto-reference/src/enumerate/lenses.rs`
