# Restriction and contraction: proofs

These are the proofs for [Restriction and contraction](https://panproto.dev/book/correctness/restrict-and-contraction.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

Restriction removes instance data that a migration does not carry forward, while contraction reconnects surviving nodes across the removed part. The construction is delicate because the view may contain nodes and edges that have no single source element. The implementation thus compiles a schema-level plan first, evaluates that plan in a fixed stage order, and records enough residue to distinguish retained source data from synthesized presentation.

This page proves ten laws. Law 9 and law 10 of the same family are proved in [Lens laws: proofs](./lenses.md#P-restrict-and-contraction-9), and law 11 in [Edits: proofs](./edits.md#P-restrict-and-contraction-11). [L-restrict-and-contraction-1](#P-restrict-and-contraction-1) fixes the total edge image; [L-restrict-and-contraction-2](#P-restrict-and-contraction-2) and [L-restrict-and-contraction-3](#P-restrict-and-contraction-3) fix contraction planning and pair resolution; [L-restrict-and-contraction-4](#P-restrict-and-contraction-4) fixes graph execution. [L-restrict-and-contraction-5](#P-restrict-and-contraction-5) through [L-restrict-and-contraction-12](#P-restrict-and-contraction-12) state the cross-shape transport obligations. [L-restrict-and-contraction-13](#P-restrict-and-contraction-13) isolates the exact reachability claim.

Let $S$ and $T$ be source and target schemas, let $m : S \to T$ be a compiled migration, and let $G$ be a finite source graph. A source vertex is *endpoint-capable* when it survives $m$. It is *interior-capable* when it is dropped by $m$ or has a conditional-survival predicate; a conditional vertex is thus both endpoint-capable and interior-capable. A source node survives when its anchor is endpoint-capable and, where required, its predicate accepts the node in the original graph. A *realized pair* $(x,y)$ consists of surviving source nodes joined by a nonempty directed walk whose internal nodes include at least one dropped non-fan node and are all dropped non-fan nodes.

A transform's **output fields** are the top-level fields that any of its operations may write, in operation order. At every surviving source anchor, each output field must be an attribute of the mapped target anchor. This condition includes unrealized anchors, inactive branches and temporary destinations; deleting a top-level field imposes no write obligation, and a nested update names its outer field. Updating a node's own value imposes no field obligation. Production derives these outputs from transform syntax. The reference requires complete ordered output metadata from its caller, including writes that no supplied instance realizes.

Cross-shape statements quantify only over the validated common conversion image. Thus a tree, its graph encoding, and a table-shaped graph are compared only when the relevant encodings and schema-relative shape checks succeed; no law identifies malformed carriers merely because they can be stored by one raw representation.

The reference operations live in the `restrict` and `lens` modules of [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). The blocks below name two finite carriers. The *graph carrier* ranges over every schema with three vertices and at most four edges between distinct vertices, every choice of drop, keep or conditional survival at each vertex, and every graph with at most one node per vertex and at most three edges. The *tree carrier* ranges over a root with one to three children, each child kept or expanded, and five choices of the id floor.

<a id="P-restrict-and-contraction-1"></a>

## The edge image is total and endpoint coherent

Used at [The edge image is total and endpoint coherent](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-1).

### Statement

For every declaration-valid $S$, $T$, and $m$, `edge_image` assigns exactly one fate to every source schema edge $e : a \to b$. If either endpoint is not endpoint-capable, the fate is `Drop`. Otherwise the fate is, in order: `Keep(e')` for the direct image; the result of pair resolution when an expansion path is declared for $(m(a),m(b))$; or `Drop`. A kept label is an edge of $T$ from $m(a)$ to $m(b)$. An expansion is a path in $T$ from $m(a)$ to $m(b)$, with one label per hop. The least incoherent image is refused during plan compilation, and an expansion with more than $2^{16}$ hops is refused before a hop index is converted to `u16`.

### Outside the domain

Invalid source or target declarations are refused before the edge image is compiled. A direct or expanded image that is absent from $T$, has the wrong endpoints, or has a label that does not join its adjacent anchors is refused as `IncoherentEdgeImage`. Failure to resolve an expansion hop is data in the plan (`Unresolved`), not a compilation refusal; execution reports that failure only when an instance edge has the fate. Base plan compilation checks source declarations, target declarations, edge images, contraction, then output fields. An undeclared output is refused as [`UndeclaredTransformField`](https://docs.rs/panproto-inst/latest/panproto_inst/error/enum.RestrictError.html), with its source anchor, mapped target anchor and field; a dropped anchor imposes no output obligation.

### Definitions used

The *direct image* of $e$ is its explicit edge remap when present; otherwise it is an edge of $T$ with the same kind and name between the endpoint images; otherwise, when $e$ is the only source edge between its endpoints, it is the endpoint resolver entry. Pair resolution is defined by [L-restrict-and-contraction-3](#P-restrict-and-contraction-3).

### Proof

`edge_image` traverses the ordered set of source edges once and inserts one map entry per edge. Its branch order is the order in the Statement. After computing a fate, it checks every `Keep` label against the endpoint images and calls `coherent_chain` on every expansion. The map thus has the source edge set as its exact domain, and every non-dropped image is endpoint coherent. `check_plan_expansion` runs before the map is returned, which establishes the hop bound. The differential compares the reference map with production on all $57 \times 27 = 1{,}539$ identity-schema survival cases. Six additional compact witnesses isolate explicit remap, same-label fallback, endpoint resolution, expansion, unresolved expansion, and incoherent-image refusal. The boundary unit tests independently pin acceptance at 65,536 hops and refusal at 65,537; the release differential does not duplicate a 65,000-element carrier.

### Tests

- Differential test: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope` in `panproto-inst::reference_restrict`
- Differential test: `graph_get_and_covered_reachability_agree_on_three_node_carriers` in `panproto-inst::reference_restrict`
- Differential test: `randomized_restriction_plan_and_graph_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-2"></a>

## The contraction plan is the trimmed dropped-interior relation

Used at [The contraction plan is the trimmed dropped-interior relation](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-2).

### Statement

For each ordered pair $(a,b)$ of endpoint-capable source vertices, the contraction plan contains $(a,b)$ exactly when there is a directed walk from $a$ to $b$ with at least one internal vertex and every internal vertex is interior-capable. Its region contains exactly the source edges lying on some such walk. More explicitly, let $F_a$ contain the interior-capable vertices reachable from $a$ while staying inside the interior-capable set, and let $B_b$ contain the interior-capable vertices from which $b$ is reachable under the same restriction. An edge $u \to v$ belongs to the region exactly when $(u \in F_a \land (v=b \lor v\in B_b))$ or $(u=a \land v\in B_b)$. The pair is bounded exactly when the subgraph of its region induced by interior-capable vertices is acyclic. Its target is $(m(a),m(b))$, and its resolution is [L-restrict-and-contraction-3](#P-restrict-and-contraction-3).

### Outside the domain

The law applies after declaration validation. An incoherent pair label or expansion is refused as `IncoherentPairImage`; an overlong expansion is refused as `ExpansionTooLong`. An unresolved pair remains in the plan so that tooling can inspect it and execution can return a typed error if the pair is realized.

### Definitions used

Endpoint-capable and interior-capable vertices are defined at the head of this page. A directed walk may repeat vertices and edges. Boundedness concerns only cycles wholly inside the interior-capable part of the region; cycles that require an endpoint do not make the pair unbounded.

### Proof

The functions named in this proof are those of the reference. Production reaches the same result through a different control flow, so the argument covers production only through the comparison tests listed below. The forward search `reach(a, interior, succ)` computes $F_a$ by the usual visited-set fixed point. A pair is emitted only when an edge from $F_a$ enters $b$, which is equivalent to the required walk. The reverse search computes $B_b$. The filter used to build `region` is the formula in the Statement, so it retains exactly the edges that lie on an $a$-to-$`b`$ walk through the intersection of forward and backward interior reachability. `has_cycle` repeatedly removes a vertex with no live predecessor; a finite directed graph survives that elimination exactly when it contains a directed cycle. The differential checks the production and reference pair relation, region, and bounded bit, then derives the same region independently by explicit walk enumeration.

### Tests

- Differential test: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope` in `panproto-inst::reference_restrict`
- Differential test: `randomized_restriction_plan_and_graph_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-3"></a>

## Pair resolution has one fixed precedence order

Used at [Pair resolution has one fixed precedence order](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-3).

### Statement

For target anchors $a'$ and $b'$, pair resolution first takes `resolver[(a',b')]` when present. Without that entry, it takes the unique target edge from $a'$ to $b'$. If there are zero or several such edges and an expansion path is declared, it resolves each adjacent hop by that hop's resolver entry and otherwise by the unique edge for the hop. It returns the expansion when every hop resolves, or the first failing hop with `NoEdge` or `Ambiguous { count }`. Without an expansion path it returns the original direct-pair failure. Resolution of an expansion hop never recursively consults another expansion path.

### Outside the domain

There is no partial input domain: every pair of strings produces `Label`, `Expand`, or `Unresolved`. Coherence with a particular target schema is checked by the caller during plan compilation.

### Definitions used

The *unique target edge* is the sole member of `edges_between(a', b')`, regardless of its name. The declared expansion path supplies intermediate anchors; its labels are derived by resolving adjacent pairs rather than stored independently.

### Proof

The functions named in this proof are those of the reference. Production reaches the same result through a different control flow, so the argument covers production only through the comparison tests listed below. `resolve_pair` calls `resolve_edge` first. That helper tests the resolver map before inspecting `edges_between` and returns a typed zero-or-many failure. Only that failure enters the expansion branch. The loop over consecutive anchors appends one resolved label per hop and returns immediately on the first failure. No call in the loop reaches `resolve_pair`, so expansion is not recursive. These branches are disjoint and exhaustive.

### Tests

- Differential test: `pair_resolution_precedence_and_first_failure_agree` in `panproto-inst::reference_restrict`
- Differential test: `randomized_pair_resolution_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-4"></a>

## Graph restriction is staged Delta followed by contraction

Used at [Graph restriction is staged Delta followed by contraction](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-4).

### Statement

On a successfully compiled plan and a graph in the fan domain, graph get evaluates in this order: non-fan nodes by ascending id; non-fan edges by ascending id; realized contraction pairs by ascending pair; fan nodes by ascending id; synthesized allocation by ordered synthesis key. A surviving node keeps its id, takes its target anchor, and receives its declared transform. A source edge whose endpoints survive follows the compiled fate: `Keep` retains id and position with the image label, `Drop` enters the complement, and `Expand` enters the complement while its path is synthesized. Every realized pair produces one labelled edge or one expansion path. Fans are evaluated after contraction. The first typed error in stage order is returned. Synthesized node and edge ids begin at their separate source floors, increase in synthesis-key order, and never equal `u32::MAX`.

### Outside the domain

Output declarations are checked during compilation, before any instance is read. Plan mismatch is refused before evaluation. A graph outside the fan domain is refused at its least offending node. An undeclared instance label between surviving endpoints, an unresolved edge fate or pair, a predicate or transform refusal, a fan-label collision, an overlong expansion, and id exhaustion each produce the typed refusal at the stage and element specified by `ErrorKey`.

### Definitions used

The *fan domain* consists of graphs in which every hyper-edge-shaped node and every source of a reserved fan edge participates in a well-formed fan. The node floor is zero for an empty node set and otherwise one above the greatest source node id, saturating at the reserved maximum; the edge floor is analogous. Synthesis keys distinguish direct contraction, source-edge expansion, and contraction expansion.

### Proof

The functions named in this proof are those of the reference. Production reaches the same result through a different control flow, so the argument covers production only through the comparison tests listed below. After compilation has checked declarations and output fields, `get_with_plan` validates the plan stamp and fan domain before it constructs `Run`. It records both floors, then calls `nodes`, `edges`, `contract`, `fans`, `allocate`, and `record` in the order stated. Each stage iterates a `BTreeMap` or `BTreeSet`, hence ascending key order. The node and edge stages implement the compiled fates directly. `realized_pairs` uses one visited set per surviving source and inserts pairs into an ordered set, so cycles terminate and duplicate witnesses collapse. Allocation sorts pending objects by synthesis key and draws from half-open ranges ending before `u32::MAX`. The 12,366-case differential runs every graph twice, once bare and once with every node carrying a value, a discriminator, a field, and an annotation. Each run compares the complete view, with every node's id, anchor, value, discriminator, fields, position, shape, and annotations, and the complete complement, with its original fields and original values, together with synthesis keys, floors, and typed refusals. The decorated run also checks that every kept node keeps its payload. The carrier holds no predicate, transform, or fan, so the predicate, transform, fan, overlong-expansion, and id-exhaustion clauses rest on the stage argument above and on the tests of the other laws on this page, not on this differential.

### Tests

- Differential test: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope` in `panproto-inst::reference_restrict`
- Differential test: `graph_get_and_covered_reachability_agree_on_three_node_carriers` in `panproto-inst::reference_restrict`
- Differential test: `undeclared_transform_stages_keep_every_original_source_as_a_refusal` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_attribute_edges_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Reference test: `transform_outputs_follow_target_attribute_declarations` in `panproto-reference::transform_declarations`
- Reference test: `transform_output_refusals_keep_anchor_and_write_order` in `panproto-reference::transform_declarations`
- Reference test: `structural_plan_refusals_precede_transform_outputs` in `panproto-reference::transform_declarations`
- Reference test: `declaration_refusals_precede_structural_and_output_checks` in `panproto-reference::transform_declarations`
- Differential test: `randomized_restriction_plan_and_graph_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-5"></a>

## Tree restriction uses the compiled edge image

Used at [Tree restriction uses the compiled edge image](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-5).

### Statement

Let the plan preserve tree shape, that is, let no source schema edge between two endpoint-capable vertices have the fate `Drop`. For a tree whose root survives and its graph encoding, tree restriction and graph restriction make the same decision for every direct source arc. Both read the fate from the compiled edge image. `Keep` preserves the carrier under its target label, `Expand` replaces it by the same labelled path, and `Unresolved` returns the same missing-or-ambiguous-hop refusal. Thus the tree view is the graph view of the encoding read back as a tree from the same root.

### Outside the domain

The comparison requires a well-formed tree embedding and a plan valid for the same schemas and migration. Tree-specific root pruning is outside the graph result and is compared only after projecting the graph result back through the embedding.

A `Drop` fate between two surviving vertices is outside the domain, because there the engines decide the arc differently by design: the tree engine drops the arc together with the subtree below it, while the graph engine drops the edge alone. The counterexample is the source schema $a \to b$, $b \to c$ with all three vertices surviving, a target without $a \to b$ and no expansion path for $(a,b)$, so that $a \to b$ has fate `Drop` and $b \to c$ has fate `Keep`. On the tree $0(a) \to 1(b) \to 2(c)$ the tree view is the root alone, while the graph view keeps nodes 1 and 2 and the edge $1 \to 2$. Outside the domain a weaker property holds: the tree view is the component of the graph view that hangs from the root. The reference tree lens is undefined on such plans, and `preserves_tree_shape` is false exactly on them.

A tree whose view would give one node two values on a single-valued edge is also outside the domain. A named edge is a field projection and holds one value per parent, so tree restriction refuses with `MultipleArcsOnSingleValuedEdge` when arcs from two distinct source edges land under one parent on one named target edge. This happens in two ways: the edge map sends sibling fields to one edge, or contraction flattens a nested field onto a parent that already holds that field directly. A kept or expanded arc counts under the source edge it realizes, and a contracted arc under the source edge entering its child; arcs of one source edge keep their multiplicity and are not refused. The graph engine, whose instances may hold parallel edges, keeps such arcs as parallel edges with one label, so the two engines differ there by design and the tree refusal places the input outside the square, as root pruning does. The differential `two_values_on_a_single_valued_edge_are_refused_on_both_sides` pins both causes, a sibling merge and a direct field beside a flattened one, against the reference tree engine, together with the accepted single-source cases and the parallel edges of the graph route.

### Definitions used

Two carriers are *embedding-equivalent* when tree-to-graph encoding identifies the tree nodes and arcs with the graph nodes and structural edges. “The same refusal” means the same typed cause and failing target anchors; wrappers may add shape-specific location data.

### Proof

The reference `tree_get` is a native tree engine, not a call to graph get: it encodes the tree as its graph carrier, walks the tree breadth-first from the root, and shares only the compiled fates and pair resolutions with the graph engine. On a surviving parent and surviving child it applies the arc's fate; on a dropped parent it contracts the child to its nearest surviving ancestor. First, without a `Drop` fate between survivors, every surviving node is reached: either its direct arc is kept or expanded, or it is contracted to its nearest surviving ancestor, which exists because the root survives. Second, in a tree the walk through dropped nodes into a surviving node is unique and starts at that ancestor, so graph contraction realizes exactly the pairs tree contraction joins. Third, kept arcs keep their ids, and synthesized carriers take the same synthesis keys from the same floors ([L-restrict-and-contraction-8](#P-restrict-and-contraction-8)) in the same sibling order ([L-restrict-and-contraction-12](#P-restrict-and-contraction-12)). The two views thus coincide. Outside the domain, a `Drop`-fated arc $(x,y)$ between survivors removes $y$'s subtree from the tree view, while in the graph view no edge enters that subtree from outside it: a contraction walk into it would have to pass through the surviving node $y$. So the tree view is the root component of the graph view.

The differential builds both plans from the same schemas and migration and checks every direct and expanded route on the 70-case tree carrier against the reference tree engine. On each of the 43 successful cases, and on the `[Expand, Keep]` witness, it also runs graph get on the tree's graph encoding and checks that the graph view read back from the root equals the production tree view. Explicit drop and unresolved witnesses run through both graph and tree engines and compare the resulting view or typed cause. A further 16 cases cross the four `Keep`/`Drop` assignments to the arcs of $a \to b \to c$, with every vertex surviving, with four source trees. On the shape-preserving assignment the tree view equals the graph view and the reference tree view; on the other three the reference tree lens is undefined, the tree view equals the root component of the graph view, and 8 of the 12 cases show the engines' views differ. The counterexample above is pinned separately.

### Tests

- Differential test: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order` in `panproto-inst::reference_restrict`
- Differential test: `randomized_tree_restriction_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-6"></a>

## Column fate is derived from the schema plan

Used at [Column fate is derived from the schema plan](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-6).

### Statement

For every surviving record, graph and table restriction remove or rename a cell exactly when the compiled cell plan removes or renames the corresponding attribute arrow. A dropped target vertex removes the cell. A retained attribute whose compiled edge image is renamed changes the cell name once. The fates place the transformed cells all at once; then each column that a declared field transform writes, and that the transformed record holds, takes the transform's output, so a renamed cell whose image is an output column is overwritten there, as in [L-lenses-12](lenses.md#P-lenses-12). Tree restriction obtains the same result by applying the corresponding fate to the child carrier. No engine derives column fate by inspecting instance labels after compilation.

### Outside the domain

The law is stated for schemas that admit the relational attribute interpretation used to compile the cell plan. A disagreement between entity survival and graph survival is a plan-compilation refusal rather than an instance-level choice.

### Definitions used

An *attribute arrow* is a schema edge from an entity vertex to its value vertex. A *cell plan* is the per-entity ordered map of `Drop` and `Rename` fates compiled from those arrows. For the default output check, an outgoing edge to a leaf declares an attribute regardless of its edge kind; the attribute takes the edge's name or, when unnamed, its target vertex's name. Protocol-aware compilation also accepts declared table columns with structured values.

### Proof

1. For each surviving source entity, `cell_plan` visits its columns in name order. A column's attribute arrow has one compiled edge fate. A `Keep` image that is an attribute of the mapped target entity yields no action when its name is unchanged and one `Rename` otherwise; every other image yields `Drop`. These cases are disjoint and exhaustive. Reference `column_fates` makes the same distinction in the same source-column order. Table-plan compilation checks agreement with entity survival before executing a row.
2. Fix the field map after the declared transforms have run. `apply_cell_fates` first removes dropped and renamed source keys, saving present renamed values in a pending list, then inserts the saved destinations. Since the first pass inserts nothing and each source column occurs once, induction over the fate list shows that every saved value comes from the fixed map. A rename thus moves its source value once, even when another fate drops or renames its destination. Absent keys contribute nothing, and competing destinations are overwritten in plan order.
3. The transform stage retains a snapshot of that fixed map. After fate placement, `overwrite_with_outputs` visits the declared output fields and restores each value present in the snapshot. Thus a present declared output overrides a structural rename into its column, while an absent output creates no value. This argument applies to an arbitrary finite transform sequence: it uses the final transformed map and the sequence's declared output set. Written target columns then undergo the declared value-fidelity check. This is the output precedence of [L-lenses-12](lenses.md#P-lenses-12).
4. Graph and table restriction call the same plan transformation with cell fates enabled. Equal record fields and corresponding expression bindings thus yield the same transformed map, fate placement and output overwrite. Tree traversal consumes the attribute arrow's compiled fate on its child carrier: `Keep` retains and relabels the child, and `Drop` removes the attribute. Its field transformation leaves cell-name fates disabled, so the structural rename is not repeated. Scalar values rewritten through child bindings are written back to their surviving attribute children. On the page-level validated common conversion image, these are the same attribute coordinates; the binding conditions are those of [L-restrict-and-contraction-7](#P-restrict-and-contraction-7). The tree-domain clause of [L-restrict-and-contraction-5](#P-restrict-and-contraction-5) already excludes distinct source attributes that merge onto one named target edge: the tree returns `MultipleArcsOnSingleValuedEdge`, so this boundary is refused rather than compared. The nine-case differential checks all fate assignments on its two-column carrier and compares the resulting graph, table and tree observations.

### Tests

- Differential test: `column_fates_are_derived_from_the_same_schema_plan` in `panproto-inst::reference_restrict`
- Differential test: `randomized_column_fate_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-7"></a>

## Repeated child names bind an ordered list

Used at [Repeated child names bind an ordered list](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-7).

### Statement

When several non-self outgoing children of one element have the same field name and no own field shadows it, the child environment treats that name as repeated and binds it to a list in carrier order. An expression whose free variables include that repeated name is refused before evaluation as `AmbiguousChildField`. An own field takes precedence: shadowed child names contribute neither a child binding nor repetition. Tree and graph nodes contribute child-node scalar values; a table relation contributes its child rows, which have no node scalar value, so the repeated list may be empty. The common claim is repetition, order, duplicate preservation, and typed scalar refusal, not equality of payloads that one shape cannot represent.

A binding read through a child does not move the attribute. When an expression rewrites a field the element does not hold, reading its value from the one child the field names, the tree engines write the result back onto that child's scalar value; the element gains no field of that name. Thus the view holds one value for the attribute, at the child where the source held it, and never a second copy among the element's own fields.

### Outside the domain

Self-loops do not contribute child values. A structural child that cannot be read in the required shape and a value outside the expression carrier produce their own typed predicate refusals.

### Definitions used

For graphs, *edge order* is `ordered_out_edges`, ordered by position with edge id as the tie-breaker. For trees it is sibling arc order; for tables it is ascending target row id within the relation. The list preserves duplicates.

### Proof

`scalar_child_bindings` walks the stored structural children, excludes self-loops and names shadowed by the parent's own fields, and counts the remaining arcs by name. It collects present scalar values in arc order, with a repeated name binding the list even when some of its children contribute no value. This preserves both arc multiplicity and duplicate values. The differential constructs the same word as a production tree and a reference tree, then compares the complete binding map. The carrier contains every word of length zero through three over the eight binding-slot states, for 585 cases. A separate two-child `x,x` witness runs through tree, graph, table, and the table's graph form; each engine then evaluates a transform that demands scalar `x` and returns the `AmbiguousChildField` refusal. For the write-back location, `declared_read_of_a_child_attribute_writes_it_back_to_the_child` runs an invertible read of a child-held attribute through production and reference tree get and put: the view keeps the value on the child and none on the element, and an edit of the child value is put back onto the child.

### Tests

- Differential test: `repeated_child_bindings_agree_and_preserve_order_and_duplicates` in `panproto-inst::reference_restrict`
- Differential test: `randomized_ordered_child_binding_differential` in `panproto-inst::reference_restrict`
- Differential test: `scalar_child_bindings_respect_independent_parent_field_shadows` in `panproto-inst::reference_restrict`
- Differential test: `graph_scalar_child_bindings_follow_positions_then_edge_ids` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-8"></a>

## Tree synthesis uses the graph synthesis keys and floor

Used at [Tree synthesis uses the graph synthesis keys and floor](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-8).

### Statement

Tree and graph get name corresponding synthesized carriers with the same `SynthKey` variant and fields. Within each carrier kind, ids are allocated in ascending synthesis-key order beginning at one above the greatest source id of that kind, including fan carriers. The reserved id `u32::MAX` is never allocated. Read the graph view as a tree and retain the resulting graph-to-tree embedding. `tree_complement_to_graph` converts the actual tree complement under the recorded source and view embeddings. The result equals graph get's complete `GraphComplement`, including synthesized nodes, synthesized edges, identity, and both allocation floors. The tree complement's node floor and the source embedding's edge floor equal the converted complement's two floors. A fresh canonical embedding of the tree view is not substituted here, since its arc ids are presentation-relative rather than the graph view's ids.

### Outside the domain

When no non-reserved id remains, get refuses with the appropriate node- or edge-id exhaustion error. A tree that has no graph embedding is outside the comparison.

### Definitions used

The three synthesis-key variants are `Contract { src, tgt, edge }`, `Expand { source_edge, hop }`, and `ContractExpand { src, tgt, hop }`. Node and edge floors are independent.

### Proof

Reference graph allocation is proved in [L-restrict-and-contraction-4](#P-restrict-and-contraction-4), and `tree_get` carries the synthesis map and node floor into its tree complement. The tree floor counts fan carriers. Tree get takes its floors over the tree's graph carrier, not over the tree's own nodes. That carrier is the tree's graph encoding, in which each fan becomes a fan node whose id is drawn from the first node id above the tree's nodes. The node floor is thus one above the greatest tree or fan node id, which is the node floor graph get computes on the same encoding. A synthesized id can thus never equal a fan node id. The fan case pins this: a source with nodes 0, 1, and 2, a fan on the root whose fan node is 3, and an expansion of arc $0 \to 1$. Tree get and graph get both set the node floor to 4 and allocate the expansion's node as 4, and both views agree with the reference. The lens-level differential calls production tree get and graph get, reads the graph view through `to_wtype_embedded`, and verifies that this tree is the production tree view. It then calls public `tree_complement_to_graph` with the source graph, graph view, tree complement, and both embeddings. The converted complement is compared field by field, including its identity and complete `SynthIndex`, with graph get and the independent reference complement. The raw `Complement::synth_index` is not compared across representations: its documented tree coordinates intentionally let `contraction_choices` classify expansion presentation arcs as `Contract`, while the public conversion translates them to graph `Expand` or `ContractExpand` keys. The differential separately compares the tree node floor and source-embedding edge floor with the reference pair. The 70-case comparison ranges over compact, gapped, last-free, saturated, and already-maximum id shapes: 43 cases succeed and 27 agree on typed node-id exhaustion. Five additional successful observations cover `Contract`, `Expand`, and `ContractExpand`, with compact, gapped, and last-free contraction-expansion floors.

### Tests

- Differential test: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order` in `panproto-inst::reference_restrict`
- Differential test: `tree_restrict_synth_index_matches_graph_and_reference_on_the_70_case_carrier` in `panproto-lens::reference_lenses`
- Differential test: `tree_restrict_synth_index_covers_all_structural_keys_and_successful_floors` in `panproto-lens::reference_lenses`
- Differential test: `randomized_tree_restriction_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-12"></a>

## Tree synthesis preserves source sibling order

Used at [Tree synthesis preserves source sibling order](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-12).

### Statement

Tree restriction emits surviving original siblings first, in their source order. It then emits synthesized attachments in ascending `SynthKey` order. Thus synthesis does not occupy the source position of the arc that caused it. For source siblings `[Expand(0→1), Keep(0→2)]`, the view's root children are `[2, synthesized]`. Encoding the result as a graph and reconstructing the tree yields the same sibling sequence on the validated common image.

### Outside the domain

The comparison requires a tree-reconstructible graph and a coherent source order. A fan's child-label order is governed by the fan signature rather than ordinary sibling position.

### Definitions used

The *witnessing attachment* is the first edge on the breadth-first witness path selected by ascending source edge id. Original sibling positions are the optional positions stored on source structural edges.

### Proof

`tree_get` first appends kept arcs while walking the source siblings, then allocates pending synthesized material after sorting by synthesis key, and emits each parent's children in ascending view edge id. That order is the claimed order for two reasons. First, a kept arc keeps the id of its source arc, and source arc ids are numbered in source sibling order. All of them lie below the edge floor. Second, synthesized edges take ids from the edge floor upward in ascending synthesis-key order. Hence kept arcs precede synthesized attachments, the kept arcs keep their source order, and the synthesized attachments follow `SynthKey` order.

For the re-encoding clause, graph encoding numbers a tree's arcs $0,1,\ldots$ in arc order and gives them no position. Reading a graph back as a tree lists each node's children by `ordered_out_edges`, which sorts by position and then by edge id. With every position absent, that is arc order, so the read-back tree has the same sibling sequence as the encoded one. The differential compares the complete ordered reference and production trees, not unordered graph projections, on all 70 route/floor cases. On each of the 43 successful cases and on the `[Expand, Keep]` witness, it encodes the production tree view as a graph, reads it back from the root, and checks equality with the view. The explicit `[Expand, Keep]` counterexample to source-position insertion pins the observed `[Keep, synthesized]` order.

### Tests

- Differential test: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order` in `panproto-inst::reference_restrict`
- Differential test: `randomized_tree_restriction_differential` in `panproto-inst::reference_restrict`

<a id="P-restrict-and-contraction-13"></a>

## Contraction preserves and reflects dropped-interior reachability

Used at [Contraction preserves and reflects dropped-interior reachability](https://panproto.dev/book/correctness/restrict-and-contraction.html#L-restrict-and-contraction-13).

### Statement

Fix a successful get and ignore fan edges. For every pair of surviving source nodes $x$ and $y$, the view contains the label or expansion path synthesized for $(x,y)$ exactly when the source has a nonempty $x$-to-$`y`$ walk with at least one internal node whose internal nodes are all dropped non-fan nodes. The anchors of such a pair are then a pair of the contraction plan. Thus contraction preserves and reflects dropped-interior reachability among all survivors. The statement concerns the contraction stage; a direct source edge with no dropped interior is governed by its edge fate and does not by itself witness the premise. A path synthesized for a direct edge whose fate is an expansion has its own synthesis keys and is not a route of $(x,y)$ in this statement.

### Outside the domain

An unresolved pair and a realized pair absent from the plan make get fail, so they produce no view to which the equivalence applies.

### Definitions used

A view *contains the synthesized route* when it contains the single `Contract` edge or every adjacent edge of the `ContractExpand` path named by that pair's synthesis keys. The walk may repeat nodes; fan nodes are never internal nodes of it.

### Proof

For preservation, let such a source walk exist. The per-source breadth-first search follows non-fan edges through dropped non-fan nodes, so it reaches $y$ and inserts $(x,y)$ into the realized-pair set. Successful get supplies the declared pair and a resolved label or expansion, and allocation inserts its synthesized route. For reflection, every synthesized contraction route originates in a realized pair. The breadth-first search inserts such a pair only after traversing a source walk from $x$ through at least one dropped non-fan node to $y$, so the source reachability witness exists. Neither direction uses the declared region, so no narrower domain is needed. The differential derives the realized pairs again through `realized_pairs_by_walks`, over every survivor pair, and compares that census with the synthesized contraction routes on every successful get of the 12,366 graph cases.

### Tests

- Differential test: `graph_get_and_covered_reachability_agree_on_three_node_carriers` in `panproto-inst::reference_restrict`
- Differential test: `randomized_restriction_plan_and_graph_differential` in `panproto-inst::reference_restrict`
