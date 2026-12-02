# Restrict and contraction

Restriction removes instance data that a migration does not carry forward, while contraction reconnects surviving nodes across the removed part. The construction is delicate for a specific reason: the view may contain nodes and edges that have no single source element. The implementation therefore compiles a schema-level plan first, evaluates that plan in a fixed stage order, and records enough residue to distinguish retained source data from synthesized presentation.

This page states seventeen laws. [L-restrict-and-contraction-1](#L-restrict-and-contraction-1) fixes the total edge image; [L-restrict-and-contraction-2](#L-restrict-and-contraction-2) and [L-restrict-and-contraction-3](#L-restrict-and-contraction-3) fix contraction planning and pair resolution; [L-restrict-and-contraction-4](#L-restrict-and-contraction-4) fixes graph execution. [L-restrict-and-contraction-5](#L-restrict-and-contraction-5) through [L-restrict-and-contraction-12](#L-restrict-and-contraction-12) state the cross-shape transport obligations. [L-restrict-and-contraction-13](#L-restrict-and-contraction-13) isolates the exact reachability claim. [L-restrict-and-contraction-14](#L-restrict-and-contraction-14) through [L-restrict-and-contraction-16](#L-restrict-and-contraction-16) state what severed edges do to graph get, tree get and contraction, and [L-restrict-and-contraction-17](#L-restrict-and-contraction-17) states when two migrations have a composite.

The proofs of the last four laws cite definitions on this page and earlier results only, and their evidence is stated apart from them.

Let $S$ and $T$ be source and target schemas, let $m : S \to T$ be a compiled migration with severed set $K$, and let $G$ be a finite source graph. Write $S \setminus K$ for the source schema with the edges of $K$ removed. A source vertex is *endpoint-capable* when it survives $m$. It is *interior-capable* when it is dropped by $m$ or has a conditional-survival predicate, so a conditional vertex is both endpoint-capable and interior-capable. A source node survives when its anchor is endpoint-capable and, where required, its predicate accepts the node in the original graph. A *realized pair* $(x,y)$ consists of surviving source nodes joined by a directed walk along non-fan edges with labels outside $K$, with at least one internal node and all internal nodes dropped and non-fan.

A transform's **output fields** are the top-level fields that any of its operations may write, in operation order. At every surviving source anchor, each output field must be an attribute of the mapped target anchor. This condition includes unrealized anchors, inactive branches and temporary destinations; deleting a top-level field imposes no write obligation, and a nested update names its outer field. Updating a node's own value imposes no field obligation. Production derives these outputs from transform syntax. The reference requires complete ordered output metadata from its caller, including writes that no supplied instance realizes.

Cross-shape statements quantify only over the validated common conversion image. Thus a tree, its graph encoding, and a table-shaped graph are compared only when the relevant encodings and schema-relative shape checks succeed; no law identifies malformed carriers merely because they can be stored by one raw representation.

The reference operations live in [`panproto_reference::restrict`](https://docs.rs/panproto-reference/latest/panproto_reference/restrict/) and [`panproto_reference::lens`](https://docs.rs/panproto-reference/latest/panproto_reference/lens/). The release carrier contains 57 schemas crossed with 27 survival classifications, 375 pair-resolution cases, 12,366 graph cases (each run bare and with decorated node payloads), 585 ordered child-binding words, nine column-fate cases, 70 tree cases, 16 `Keep`/`Drop`-between-survivors tree cases, and one fan-plus-expansion tree case. The tree-edit carrier adds 38 get words, 27 put words, two typed lowering refusals, one common late refusal checked through both source editors and both `get_edit` implementations, and one production-only late refusal.

The executable evidence for this page is a seven-test production/reference suite, four tree-edit tests, two lens-level tree-complement conversion tests and the reference tests they depend on.

## The edge image is total and endpoint coherent {#L-restrict-and-contraction-1}

### Statement

For every declaration-valid $S$, $T$, and $m$ with a valid severed set, `edge_image` assigns exactly one fate to each source schema edge $e : a \to b$. A severed edge or an edge with an endpoint outside the endpoint-capable set has fate `Drop`. Otherwise the plan first tries the direct image and assigns `Keep(e')` if it finds one. If the direct image is absent and an expansion path is declared for $(m(a),m(b))$, it uses pair resolution. If neither rule applies, it assigns `Drop`. A kept label is an edge of $T$ from $m(a)$ to $m(b)$. An expansion is a path in $T$ from $m(a)$ to $m(b)$, with one label per hop. The least incoherent image is refused during plan compilation, and an expansion with more than $2^{16}$ hops is refused before a hop index is converted to `u16`.

### Outside the domain

Invalid source or target declarations are refused before the edge image is compiled. A direct or expanded image that is absent from $T$, has the wrong endpoints, or has a label that does not join its adjacent anchors is refused as `IncoherentEdgeImage`. An unresolved expansion hop is recorded as `Unresolved` in the plan and is reported when execution encounters an instance edge with that fate. Base plan compilation checks source declarations, target declarations, the severed set, edge images, contraction, and then output fields. An undeclared output at a surviving anchor is refused as [`UndeclaredTransformField`](https://docs.rs/panproto-inst/latest/panproto_inst/enum.RestrictError.html), with its source anchor, mapped target anchor, and field.

### Definitions used

For an edge $e$ outside $K$, the *direct image* is its explicit edge remap when present. Otherwise it is an edge of $T$ with the same kind and name between the endpoint images. If neither exists and $e$ is the only edge of $S \setminus K$ between its endpoints, the direct image is the endpoint resolver entry. Pair resolution is defined by [L-restrict-and-contraction-3](#L-restrict-and-contraction-3).

### Proof

`edge_image` traverses the ordered set of source edges once and inserts one map entry per edge. Its branch order is the order in the Statement. After computing a fate, it checks every `Keep` label against the endpoint images and calls `coherent_chain` on every expansion. The map therefore has the source edge set as its exact domain, and every non-dropped image is endpoint coherent. `check_plan_expansion` runs before the map is returned, which establishes the hop bound. The differential compares the reference map with production on all $57 \times 27 = 1{,}539$ identity-schema survival cases. Six additional compact witnesses isolate explicit remap, same-label fallback, endpoint resolution, expansion, unresolved expansion, and incoherent-image refusal. The existing boundary units independently pin acceptance at 65,536 hops and refusal at 65,537; the release differential does not duplicate a 65,000-element carrier.

### Executable counterpart

- Law ID: `restrict.f-r`
- Reference: `panproto_reference::restrict::get`
- Reference: `panproto_reference::restrict::edge_image`
- Enumerator: `panproto_reference::enumerate::restrict_and_contraction::release_schemas` and `survival_classifications`; exact carrier: 1,539 schema/classification cases, plus 6 explicit nonidentity branch witnesses
- Exhaustive differential tests: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope` and `graph_get_and_covered_reachability_agree_on_three_node_carriers` in `crates/panproto-inst/tests/reference_restrict.rs`
- Boundary pins: production `restrict_plan_compile` and reference `lenses` accept 65,536 hops and refuse 65,537
- Evidence scope: `1,539 schema/classification cases, six nonidentity branch witnesses, and the 65,536/65,537-hop boundary`
- Production certificate: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=edge_images_and_contraction_regions_agree_on_the_complete_release_scope)'`
- Independent reference anchor: `graph_get_and_covered_reachability_agree_on_three_node_carriers; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=graph_get_and_covered_reachability_agree_on_three_node_carriers)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/contraction_plan.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_restriction_plan_and_graph_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_restriction_plan_and_graph_differential)'`
- Randomized evidence scope: `randomized_restriction_plan_and_graph_differential`: Independent choices of 57 three-anchor schemas and 27 survival classifications, generated edge-presence bits and arbitrary i64 node fields and annotations; paired total edge fates, contraction regions and resolutions, graph views, complements and refusals, plus independent walk reachability. No value-transform program is generated.
- File: `crates/panproto-inst/src/restrict_plan.rs`

## The contraction plan is the trimmed dropped-interior relation {#L-restrict-and-contraction-2}

### Statement

For each ordered pair $(a,b)$ of endpoint-capable source vertices, the contraction plan contains $(a,b)$ exactly when there is a directed walk in $S \setminus K$ from $a$ to $b$ with at least one internal vertex and every internal vertex is interior-capable. Its region contains exactly the edges lying on some such walk. Let $F_a$ contain the interior-capable vertices reachable from $a$ in $S \setminus K$ while staying inside the interior-capable set, and let $B_b$ contain the interior-capable vertices from which $b$ is reachable under the same restriction. An edge $u \to v$ of $S \setminus K$ belongs to the region exactly when $(u \in F_a \land (v=b \lor v\in B_b))$ or $(u=a \land v\in B_b)$. The pair is bounded exactly when the subgraph of its region induced by interior-capable vertices is acyclic. Its target is $(m(a),m(b))$, and its resolution is given by [L-restrict-and-contraction-3](#L-restrict-and-contraction-3).

### Outside the domain

The law applies after declaration validation. An incoherent pair label or expansion is refused as `IncoherentPairImage`; an overlong expansion is refused as `ExpansionTooLong`. An unresolved pair remains in the plan so that tooling can inspect it and execution can return a typed error if the pair is realized.

### Definitions used

Endpoint-capable and interior-capable vertices are defined at the head of this page. A directed walk may repeat vertices and edges. Boundedness concerns only cycles wholly inside the interior-capable part of the region; cycles that require an endpoint do not make the pair unbounded.

### Proof

The forward search `reach(a, interior, succ)` computes $F_a$ by a visited-set fixed point on $S \setminus K$. It emits a pair only when an edge of $S \setminus K$ from $F_a$ enters $b$, which is equivalent to the required walk. The reverse search computes $B_b$ in the same graph. The filter used to build `region` is the formula in the Statement, so it retains exactly the edges on an $a$-to-$b$ walk through the intersection of forward and backward interior reachability. `has_cycle` repeatedly removes a vertex with no live predecessor. A finite directed graph survives that elimination exactly when it contains a directed cycle. The differential checks the production and reference pair relation, region, and bounded bit, then derives the same region independently by explicit walk enumeration.

### Executable counterpart

- Law ID: `restrict.c1`
- Reference: `panproto_reference::restrict::contraction_plan`
- Enumerator: `release_schemas` crossed with `survival_classifications`; exact carrier: $57 \times 27 = 1{,}539$ cases
- Exhaustive differential test: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope`
- Independent derivation: explicit bounded walk enumeration reconstructs every contraction region
- Evidence scope: `57 release schemas crossed with 27 survival classifications, for 1,539 cases`
- Production certificate: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=edge_images_and_contraction_regions_agree_on_the_complete_release_scope)'`
- Independent reference anchor: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=edge_images_and_contraction_regions_agree_on_the_complete_release_scope)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/contraction_plan.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_restriction_plan_and_graph_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_restriction_plan_and_graph_differential)'`
- Randomized evidence scope: `randomized_restriction_plan_and_graph_differential`: Independent choices of 57 three-anchor schemas and 27 survival classifications, generated edge-presence bits and arbitrary i64 node fields and annotations; paired total edge fates, contraction regions and resolutions, graph views, complements and refusals, plus independent walk reachability. No value-transform program is generated.

## Pair resolution has one fixed precedence order {#L-restrict-and-contraction-3}

### Statement

For target anchors $a'$ and $b'$, pair resolution first takes `resolver[(a',b')]` when present. Without that entry, it takes the unique target edge from $a'$ to $b'$. If there are zero or several such edges and an expansion path is declared, it resolves each adjacent hop by that hop's resolver entry and otherwise by the unique edge for the hop. It returns the expansion when every hop resolves, or the first failing hop with `NoEdge` or `Ambiguous { count }`. Without an expansion path it returns the original direct-pair failure. Resolution of an expansion hop never recursively consults another expansion path.

### Outside the domain

There is no partial input domain: every pair of strings produces `Label`, `Expand`, or `Unresolved`. Coherence with a particular target schema is checked by the caller during plan compilation.

### Definitions used

The *unique target edge* is the sole member of `edges_between(a', b')`, regardless of its name. The declared expansion path supplies intermediate anchors; its labels are derived by resolving adjacent pairs rather than stored independently.

### Proof

`resolve_pair` calls `resolve_edge` first. That helper tests the resolver map before inspecting `edges_between` and returns a typed zero-or-many failure. Only that failure enters the expansion branch. The loop over consecutive anchors appends one resolved label per hop and returns immediately on the first failure. No call in the loop reaches `resolve_pair`, so expansion is not recursive. These branches are disjoint and exhaustive.

### Executable counterpart

- Law ID: `restrict.c2`
- Reference: `panproto_reference::restrict::resolve_pair`
- Enumerator: `pair_resolution_cases`; exact carrier: 375 cases
- Exhaustive differential test: `pair_resolution_precedence_and_first_failure_agree`; census: 225 labelled resolutions, 18 expansions, and 132 typed unresolved results
- Failure pin: production and reference identify the same first failing expansion hop
- Evidence scope: `375 pair-resolution cases: 225 labelled resolutions, 18 expansions, and 132 typed unresolved results`
- Production certificate: `pair_resolution_precedence_and_first_failure_agree; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=pair_resolution_precedence_and_first_failure_agree)'`
- Independent reference anchor: `pair_resolution_precedence_and_first_failure_agree; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=pair_resolution_precedence_and_first_failure_agree)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/contraction_plan.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_pair_resolution_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_pair_resolution_differential)'`
- Randomized evidence scope: `randomized_pair_resolution_differential`: Independently generated direct, first-hop and second-hop states from five alternatives, and three expansion states; paired resolution and first failing hop over the 375-case bounded input space.

## Graph restriction is staged Delta followed by contraction {#L-restrict-and-contraction-4}

### Statement

On a successfully compiled plan and a graph in the fan domain, graph get evaluates non-fan nodes, non-fan edges, realized contraction pairs, and then fan nodes, each in ascending id or pair order. A surviving node keeps its id, takes its target anchor, and receives its declared transform. A non-fan edge whose endpoints survive follows the compiled fate. `Keep` retains its id and position under the image label, `Drop` puts the edge in the complement, and `Expand` puts the edge in the complement and synthesizes its path. The elements of a severed edge enter the complement and are skipped during the search for realized pairs. Each realized pair produces one labelled edge or one expansion path. As a final stage, get assigns synthesized node and edge ids from their separate source floors in synthesis-key order, below `u32::MAX`. It returns the first typed error in stage order.

### Outside the domain

Output declarations are checked during compilation, before any instance is read. Plan mismatch is refused before evaluation. A graph outside the fan domain is refused at its least offending node. An undeclared instance label between surviving endpoints, an unresolved edge fate or pair, a predicate or transform refusal, a fan-label collision, an overlong expansion, and id exhaustion each produce the typed refusal at the stage and element specified by `ErrorKey`.

### Definitions used

The *fan domain* consists of graphs in which every hyper-edge-shaped node and every source of a reserved fan edge participates in a well-formed fan. The node floor is zero for an empty node set and otherwise one above the greatest source node id, saturating at the reserved maximum; the edge floor is analogous. Synthesis keys distinguish direct contraction, source-edge expansion, and contraction expansion.

### Proof

After compilation has checked declarations and output fields, `get_with_plan` validates the plan stamp and fan domain before it constructs `Run`. It records both floors, then calls `nodes`, `edges`, `contract`, `fans`, `allocate`, and `record` in the order stated. Each stage iterates a `BTreeMap` or `BTreeSet`, hence ascending key order. The node and edge stages implement the compiled fates directly. `realized_pairs` uses one visited set per surviving source and inserts pairs into an ordered set, so cycles terminate and duplicate witnesses collapse. Allocation sorts pending objects by synthesis key and draws from half-open ranges ending before `u32::MAX`. The 12,366-case differential runs every graph twice, once bare and once with every node carrying a value, a discriminator, a field, and an annotation. Each run compares the complete view, with every node's id, anchor, value, discriminator, fields, position, shape, and annotations, and the complete complement, with its original fields and original values, together with synthesis keys, floors, and typed refusals. The decorated run also checks that every kept node keeps its payload. The carrier holds no predicate, transform, or fan, so the predicate, transform, fan, overlong-expansion, and id-exhaustion clauses rest on the stage argument above and on the pins of the other laws on this page, not on this differential.

### Executable counterpart

- Law ID: `restrict.c3`
- Reference: `panproto_reference::restrict::get`
- Regression differential test: `undeclared_transform_stages_keep_every_original_source_as_a_refusal; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=undeclared_transform_stages_keep_every_original_source_as_a_refusal)'`
- Regression differential test: `declared_transform_attribute_edges_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_attribute_edges_agree_with_the_reference)'`
- Independent reference test: `transform_outputs_follow_target_attribute_declarations; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=transform_outputs_follow_target_attribute_declarations)'`
- Independent reference test: `transform_output_refusals_keep_anchor_and_write_order; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=transform_output_refusals_keep_anchor_and_write_order)'`
- Independent reference test: `structural_plan_refusals_precede_transform_outputs; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=structural_plan_refusals_precede_transform_outputs)'`
- Independent reference test: `declaration_refusals_precede_structural_and_output_checks; command: cargo nextest run --release -p panproto-reference --test transform_declarations --no-tests=fail -E 'test(=declaration_refusals_precede_structural_and_output_checks)'`
- Reference: `panproto_reference::restrict::edge_image`
- Reference: `panproto_reference::restrict::compile`
- Enumerator: `release_graphs`; exact carrier: 12,366 graph/plan cases
- Exhaustive differential tests: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope` and `graph_get_and_covered_reachability_agree_on_three_node_carriers`
- Compared result: complete view and complement, including node values, discriminators, fields, shapes, annotations, original fields, and original values; id floors, synthesis keys, and deterministic typed errors
- Evidence scope: `12,366 graph/plan cases from the release graph carrier, each run bare and with decorated node payloads; no predicate, transform, or fan in the carrier`
- Production certificate: `graph_get_and_covered_reachability_agree_on_three_node_carriers; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=graph_get_and_covered_reachability_agree_on_three_node_carriers)'`
- Independent reference anchor: `edge_images_and_contraction_regions_agree_on_the_complete_release_scope; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=edge_images_and_contraction_regions_agree_on_the_complete_release_scope)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-reference/tests/transform_declarations.rs`
- File: `crates/panproto-inst/src/restrict_plan.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_restriction_plan_and_graph_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_restriction_plan_and_graph_differential)'`
- Randomized evidence scope: `randomized_restriction_plan_and_graph_differential`: Independent choices of 57 three-anchor schemas and 27 survival classifications, generated edge-presence bits and arbitrary i64 node fields and annotations; paired total edge fates, contraction regions and resolutions, graph views, complements and refusals, plus independent walk reachability. No value-transform program is generated.

## Tree restriction uses the compiled edge image {#L-restrict-and-contraction-5}

### Statement

Let the plan preserve tree shape. This requires an empty severed set and a fate other than `Drop` for each source edge between endpoint-capable vertices. For a tree whose root survives and its graph encoding, tree restriction and graph restriction make the same decision for every direct source arc. Both read the fate from the compiled edge image. `Keep` preserves the carrier under its target label, `Expand` replaces it by the same labelled path, and `Unresolved` returns the same missing-or-ambiguous-hop refusal. Thus the tree view is the graph view of the encoding read back as a tree from the same root.

### Outside the domain

The comparison requires a well-formed tree embedding and a plan valid for the same schemas and migration. Tree-specific root pruning is outside the graph result and is compared only after projecting the graph result back through the embedding.

A `Drop` fate between two surviving vertices is outside the domain. The tree engine drops the arc together with the subtree below it, and the graph engine drops the edge alone. Consider a source schema $a \to b$, $b \to c$ with all three vertices surviving, a target lacking $a \to b$, and no expansion path for $(a,b)$. The edge $a \to b$ has fate `Drop` and $b \to c$ has fate `Keep`. On the tree $0(a) \to 1(b) \to 2(c)$ the tree view is the root alone, which is the root component of the graph view. The graph view also keeps nodes 1 and 2 and the edge $1 \to 2$. The reference tree lens is undefined on plans that fail `preserves_tree_shape`. Law [L-restrict-and-contraction-15](#L-restrict-and-contraction-15) gives conditions for the root-component comparison on plans with severed edges.

A tree whose view would give one node two values on a single-valued edge is also outside the domain. A named edge is a field projection and holds one value per parent, so tree restriction refuses with `MultipleArcsOnSingleValuedEdge` when arcs from two distinct source edges land under one parent on one named target edge. This happens in two ways: the edge map sends sibling fields to one edge, or contraction flattens a nested field onto a parent that already holds that field directly. A kept or expanded arc counts under the source edge it realizes, and a contracted arc under the source edge entering its child; arcs of one source edge keep their multiplicity and are not refused. The graph engine, whose instances may hold parallel edges, keeps such arcs as parallel edges with one label, so the two engines differ there by design and the tree refusal places the input outside the square, as root pruning does. The differential `two_values_on_a_single_valued_edge_are_refused_on_both_sides` pins both causes, a sibling merge and a direct field beside a flattened one, against the reference tree engine, together with the accepted single-source cases and the parallel edges of the graph route.

### Definitions used

Two carriers are *embedding-equivalent* when tree-to-graph encoding identifies the tree nodes and arcs with the graph nodes and structural edges. “The same refusal” means the same typed cause and failing target anchors; wrappers may add shape-specific location data.

### Proof

The reference `tree_get` is a native tree engine, not a call to graph get: it encodes the tree as its graph carrier, walks the tree breadth-first from the root, and shares only the compiled fates and pair resolutions with the graph engine. On a surviving parent and surviving child it applies the arc's fate; on a dropped parent it contracts the child to its nearest surviving ancestor. First, without a `Drop` fate between survivors, every surviving node is reached: either its direct arc is kept or expanded, or it is contracted to its nearest surviving ancestor, which exists because the root survives. Second, in a tree the walk through dropped nodes into a surviving node is unique and starts at that ancestor, so graph contraction realizes exactly the pairs tree contraction joins. Third, kept arcs keep their ids, and synthesized carriers take the same synthesis keys from the same floors ([L-restrict-and-contraction-8](#L-restrict-and-contraction-8)) in the same sibling order ([L-restrict-and-contraction-12](#L-restrict-and-contraction-12)). The two views therefore coincide. Outside the domain, a `Drop`-fated arc $(x,y)$ between survivors removes $y$'s subtree from the tree view, while in the graph view no edge enters that subtree from outside it: a contraction walk into it would have to pass through the surviving node $y$. So the tree view is the root component of the graph view.

The differential builds both plans from the same schemas and migration and checks every direct and expanded route on the 70-case tree carrier against the reference tree engine. On each of the 43 successful cases, and on the `[Expand, Keep]` witness, it also runs graph get on the tree's graph encoding and checks that the graph view read back from the root equals the production tree view. Explicit drop and unresolved witnesses run through both graph and tree engines and compare the resulting view or typed cause. A further 16 cases cross the four `Keep`/`Drop` assignments to the arcs of $a \to b \to c$, with every vertex surviving, with four source trees. On the shape-preserving assignment the tree view equals the graph view and the reference tree view; on the other three the reference tree lens is undefined, the tree view equals the root component of the graph view, and 8 of the 12 cases show the engines' views differ. The counterexample above is pinned separately.

### Executable counterpart

- Law ID: `restrict.tr6`
- Reference: `panproto_reference::lens::tree_get`
- Enumerator: `tree_restrict_cases`; exact carrier: 14 nonempty keep/expand route words crossed with five id-floor shapes, for 70 cases, plus explicit `Drop` and `Unresolved` graph/tree witnesses and the 16-case `Keep`/`Drop`-between-survivors carrier
- Exhaustive differential test: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order`; census: 43 successes, each also compared with graph get, and 27 typed node-id exhaustion refusals; 16 `Keep`/`Drop` cases, 8 of them with different tree and graph views
- Evidence scope: `70 keep/expand route-and-floor cases compared with the reference tree engine and with graph get, explicit Drop and Unresolved witnesses, and 16 Keep/Drop-between-survivors cases`
- Production certificate: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=tree_get_uses_the_graph_plan_keys_floor_and_sibling_order)'`
- Independent reference anchor: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=tree_get_uses_the_graph_plan_keys_floor_and_sibling_order)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_tree_restriction_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_tree_restriction_differential)'`
- Randomized evidence scope: `randomized_tree_restriction_differential`: Generated nonempty Keep/Expand route words of length 1–6 at five compact, gapped and near-exhaustion node-id floors; paired tree outcomes, graph transport, structural synthesis keys and floors.
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`

## Column fate is derived from the schema plan {#L-restrict-and-contraction-6}

### Statement

For every surviving record, graph and table restriction remove or rename a cell exactly when the compiled cell plan removes or renames the corresponding attribute arrow. A dropped target vertex removes the cell. A retained attribute whose compiled edge image is renamed changes the cell name once. The fates place the transformed cells all at once; then each column that a declared field transform writes, and that the transformed record holds, takes the transform's output, so a renamed cell whose image is an output column is overwritten there, as in [L-lenses-12](./lenses.md#L-lenses-12). Tree restriction obtains the same result by applying the corresponding fate to the child carrier. No engine derives column fate by inspecting instance labels after compilation.

### Outside the domain

The law is stated for schemas that admit the relational attribute interpretation used to compile the cell plan. A disagreement between entity survival and graph survival is a plan-compilation refusal rather than an instance-level choice.

### Definitions used

An *attribute arrow* is a schema edge from an entity vertex to its value vertex. A *cell plan* is the per-entity ordered map of `Drop` and `Rename` fates compiled from those arrows. For the default output check, an outgoing edge to a leaf declares an attribute regardless of its edge kind; the attribute takes the edge's name or, when unnamed, its target vertex's name. Protocol-aware compilation also accepts declared table columns with structured values.

### Proof

1. For each surviving source entity, `cell_plan` visits its columns in name order. A column's attribute arrow has one compiled edge fate. A `Keep` image that is an attribute of the mapped target entity yields no action when its name is unchanged and one `Rename` otherwise; every other image yields `Drop`. These cases are disjoint and exhaustive. Reference `column_fates` makes the same distinction in the same source-column order. Table-plan compilation checks agreement with entity survival before executing a row.
2. Fix the field map after the declared transforms have run. `apply_cell_fates` first removes dropped and renamed source keys, saving present renamed values in a pending list, then inserts the saved destinations. Since the first pass inserts nothing and each source column occurs once, induction over the fate list shows that every saved value comes from the fixed map. A rename thus moves its source value once, even when another fate drops or renames its destination. Absent keys contribute nothing, and competing destinations are overwritten in plan order.
3. The transform stage retains a snapshot of that fixed map. After fate placement, `overwrite_with_outputs` visits the declared output fields and restores each value present in the snapshot. Thus a present declared output overrides a structural rename into its column, while an absent output creates no value. This argument applies to an arbitrary finite transform sequence: it uses the final transformed map and the sequence's declared output set. Written target columns then undergo the declared value-fidelity check. This is the output precedence of [L-lenses-12](./lenses.md#L-lenses-12).
4. Graph and table restriction call the same plan transformation with cell fates enabled. Equal record fields and corresponding expression bindings thus yield the same transformed map, fate placement and output overwrite. Tree traversal consumes the attribute arrow's compiled fate on its child carrier: `Keep` retains and relabels the child, and `Drop` removes the attribute. Its field transformation leaves cell-name fates disabled, so the structural rename is not repeated. Scalar values rewritten through child bindings are written back to their surviving attribute children. On the page-level validated common conversion image, these are the same attribute coordinates; the binding conditions are those of [L-restrict-and-contraction-7](#L-restrict-and-contraction-7). The tree-domain clause of [L-restrict-and-contraction-5](#L-restrict-and-contraction-5) already excludes distinct source attributes that merge onto one named target edge: the tree returns `MultipleArcsOnSingleValuedEdge`, so this boundary is refused rather than compared. The nine-case differential checks all fate assignments on its two-column carrier and compares the resulting graph, table and tree observations.

### Executable counterpart

- Law ID: `restrict.tr7`
- Reference: `panproto_reference::restrict::column_fates`
- Enumerator: `column_fate_cases`; exact carrier: $3^2=9$ keep/drop/rename assignments
- Exhaustive differential test: `column_fates_are_derived_from_the_same_schema_plan`; 9 compiled-plan comparisons and 27 runtime shape observations
- Evidence scope: `nine keep/drop/rename assignments and 27 runtime shape observations`
- Production certificate: `column_fates_are_derived_from_the_same_schema_plan; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=column_fates_are_derived_from_the_same_schema_plan)'`
- Independent reference anchor: `column_fates_are_derived_from_the_same_schema_plan; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=column_fates_are_derived_from_the_same_schema_plan)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/restrict_plan.rs`
- File: `crates/panproto-inst/src/table_restrict.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_column_fate_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_column_fate_differential)'`
- Randomized evidence scope: `randomized_column_fate_differential`: Two independently generated Drop/Keep/Rename column states; paired schema-plan fates and runtime table/graph/tree checks for two fixed integer cells. Transform-output collisions remain covered by separate fixed certificates.

## Repeated child names bind an ordered list {#L-restrict-and-contraction-7}

### Statement

When several non-self outgoing children of one element have the same field name and no own field shadows it, the child environment treats that name as repeated and binds it to a list in carrier order. An expression whose free variables include that repeated name is refused before evaluation as `AmbiguousChildField`. An own field takes precedence: shadowed child names contribute neither a child binding nor repetition. Tree and graph nodes contribute child-node scalar values; a table relation contributes its child rows, which have no node scalar value, so the repeated list may be empty. The common claim is repetition, order, duplicate preservation, and typed scalar refusal, not equality of payloads that one shape cannot represent.

A binding read through a child does not move the attribute. When an expression rewrites a field the element does not hold, reading its value from the one child the field names, the tree engines write the result back onto that child's scalar value; the element gains no field of that name. Thus the view holds one value for the attribute, at the child where the source held it, and never a second copy among the element's own fields.

### Outside the domain

Self-loops do not contribute child values. A structural child that cannot be read in the required shape and a value outside the expression carrier produce their own typed predicate refusals.

### Definitions used

For graphs, *edge order* is `ordered_out_edges`, ordered by position with edge id as the tie-breaker. For trees it is sibling arc order; for tables it is ascending target row id within the relation. The list preserves duplicates.

### Proof

`scalar_child_bindings` walks the stored structural children, excludes self-loops and names shadowed by the parent's own fields, and counts the remaining arcs by name. It collects present scalar values in arc order, with a repeated name binding the list even when some of its children contribute no value. This preserves both arc multiplicity and duplicate values. The differential constructs the same word as a production tree and a reference tree, then compares the complete binding map. The carrier contains every word of length zero through three over the eight binding-slot states, for 585 cases. A separate two-child `x,x` witness runs through tree, graph, table, and the table's graph form; each engine then evaluates a transform that demands scalar `x` and returns the real `AmbiguousChildField` refusal. For the write-back location, `declared_read_of_a_child_attribute_writes_it_back_to_the_child` runs an invertible read of a child-held attribute through production and reference tree get and put: the view keeps the value on the child and none on the element, and an edit of the child value is put back onto the child.

### Executable counterpart

- Law ID: `restrict.tr8`
- Reference: `panproto_reference::restrict::scalar_child_bindings`
- Enumerator: `child_binding_cases`; exact carrier: 585 ordered words
- Exhaustive differential test: `repeated_child_bindings_agree_and_preserve_order_and_duplicates`
- Evidence scope: `585 ordered child-binding words`
- Production certificate: `repeated_child_bindings_agree_and_preserve_order_and_duplicates; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=repeated_child_bindings_agree_and_preserve_order_and_duplicates)'`
- Independent reference anchor: `repeated_child_bindings_agree_and_preserve_order_and_duplicates; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=repeated_child_bindings_agree_and_preserve_order_and_duplicates)'`
- Fixed differential test: `scalar_child_bindings_respect_independent_parent_field_shadows; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=scalar_child_bindings_respect_independent_parent_field_shadows)'`
- Fixed differential test: `graph_scalar_child_bindings_follow_positions_then_edge_ids; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=graph_scalar_child_bindings_follow_positions_then_edge_ids)'`
- Additional scope: eight independent parent-field shadow and duplicate-value cases, and six graph-position order cases including absent positions, ties and the maximum position.
- File: `crates/panproto-inst/src/ginstance/mod.rs`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/element_ops.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_ordered_child_binding_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_ordered_child_binding_differential)'`
- Randomized evidence scope: `randomized_ordered_child_binding_differential`: Generated ordered words of length 0–8 over eight self-loop, missing-value and zero/one child slots; paired bindings preserve duplicate values, label order and self-loop exclusion.

## Tree synthesis uses the graph synthesis keys and floor {#L-restrict-and-contraction-8}

### Statement

Tree and graph get name corresponding synthesized carriers with the same `SynthKey` variant and fields. Within each carrier kind, ids are allocated in ascending synthesis-key order beginning at one above the greatest source id of that kind, including fan carriers. The reserved id `u32::MAX` is never allocated. Read the graph view as a tree and retain the resulting graph-to-tree embedding. `tree_complement_to_graph` converts the actual tree complement under the recorded source and view embeddings. The result equals graph get's complete `GraphComplement`, including synthesized nodes, synthesized edges, identity, and both allocation floors. The tree complement's node floor and the source embedding's edge floor equal the converted complement's two floors. A fresh canonical embedding of the tree view is not substituted here, since its arc ids are presentation-relative rather than the graph view's ids.

### Outside the domain

When no non-reserved id remains, get refuses with the appropriate node- or edge-id exhaustion error. A tree that has no graph embedding is outside the comparison.

### Definitions used

The three synthesis-key variants are `Contract { src, tgt, edge }`, `Expand { source_edge, hop }`, and `ContractExpand { src, tgt, hop }`. Node and edge floors are independent.

### Proof

Reference graph allocation is proved in [L-restrict-and-contraction-4](#L-restrict-and-contraction-4), and `tree_get` carries the synthesis map and node floor into its tree complement. The tree floor counts fan carriers for the following reason. Tree get takes its floors over the tree's graph carrier, not over the tree's own nodes. That carrier is the tree's graph encoding, in which each fan becomes a fan node whose id is drawn from the first node id above the tree's nodes. The node floor is therefore one above the greatest tree or fan node id, which is the node floor graph get computes on the same encoding. A synthesized id can thus never equal a fan node id. The fan case pins this: a source with nodes 0, 1, and 2, a fan on the root whose fan node is 3, and an expansion of arc $0 \to 1$. Tree get and graph get both set the node floor to 4 and allocate the expansion's node as 4, and both views agree with the reference. The lens-level differential calls production tree get and graph get, reads the graph view through `to_wtype_embedded`, and verifies that this tree is the production tree view. It then calls public `tree_complement_to_graph` with the real source graph, graph view, tree complement, and both embeddings. The converted complement is compared field by field, including its identity and complete `SynthIndex`, with graph get and the independent reference complement. The raw `Complement::synth_index` is not compared across representations: its documented tree coordinates intentionally let `contraction_choices` classify expansion presentation arcs as `Contract`, while the public conversion translates them to graph `Expand` or `ContractExpand` keys. The differential separately compares the tree node floor and source-embedding edge floor with the reference pair. The 70-case comparison ranges over compact, gapped, last-free, saturated, and already-maximum id shapes: 43 cases succeed and 27 agree on typed node-id exhaustion. Five additional successful observations cover `Contract`, `Expand`, and `ContractExpand`, with compact, gapped, and last-free contraction-expansion floors.

### Executable counterpart

- Law ID: `restrict.tr9`
- Reference: `panproto_reference::lens::tree_get`
- Enumerator: `tree_restrict_cases`; exact carrier: 70 route/floor cases plus 5 structural-key observations and one fan-plus-expansion case
- Exhaustive differential tests: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order`, `tree_restrict_synth_index_matches_graph_and_reference_on_the_70_case_carrier`, and `tree_restrict_synth_index_covers_all_structural_keys_and_successful_floors`; census: 43 successes and 27 typed exhaustion refusals on the enumerated carrier, plus 5 successful structural-key observations
- Evidence scope: `70 route/floor cases, five successful structural-key observations, and one fan-plus-expansion case in tree_get_uses_the_graph_plan_keys_floor_and_sibling_order`
- Production certificate: `tree_restrict_synth_index_matches_graph_and_reference_on_the_70_case_carrier; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=tree_restrict_synth_index_matches_graph_and_reference_on_the_70_case_carrier)'`
- Independent reference anchor: `tree_restrict_synth_index_covers_all_structural_keys_and_successful_floors; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=tree_restrict_synth_index_covers_all_structural_keys_and_successful_floors)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-inst/src/complement.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_tree_restriction_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_tree_restriction_differential)'`
- Randomized evidence scope: `randomized_tree_restriction_differential`: Generated nonempty Keep/Expand route words of length 1–6 at five compact, gapped and near-exhaustion node-id floors; paired tree outcomes, graph transport, structural synthesis keys and floors.
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-lens/src/dispatch.rs`

## Tree put checks predicates and transforms before restoration {#L-restrict-and-contraction-9}

### Statement

Given a complement produced by tree get, tree put admits a view only when every restored node satisfies its source survival predicate and forward replay reproduces the edited presence and value on every coordinate written or erased by either the baseline run or replay. Restoration follows the baseline-and-pullback rule of [L-lenses-4](./lenses.md#L-lenses-4): recorded residue supplies the baseline, independent coordinates retain the view's edits, and available inverse operations carry changed outputs back to source coordinates. Predicate evaluation failures remain typed as predicate refusals. A replay mismatch on a default or computed coordinate is `DerivedCellEdited`; other transform mismatches are `TransformNotInvertible`. Put returns the first violation in its documented domain order and returns a restored source only after the complete check succeeds.

### Outside the domain

Views with an id collision, edited synthesized carrier, unrepresentable edge, ambiguous reverse anchor, predicate refusal, transform replay mismatch or typed transform refusal, invalid key, missing required cell, or malformed fan are outside the put domain. Identity-envelope mismatch is refused before these clauses.

### Definitions used

The *restored node* is the source candidate obtained from the view node plus recorded original anchor, fields, and value. A *derived coordinate* is a field introduced by the forward transform without source storage.

### Proof

1. Public tree put verifies the complement's identity envelope before evaluating its domain. The domain checker compiles the plan, records structural violations and constructs the restorable counterfactual of [L-lenses-5](./lenses.md#L-lenses-5). It retains the structural report while filtering unrestorable view nodes, subtrees, arcs and fans together with shadowed residue. The candidate source used by the remaining checks is constructed without changing the caller's view or complement.
2. Reassembly combines each view node with its recorded source anchor, fields and value. The baseline's executed transform trace identifies the coordinates owned by those operations. Unchanged outputs preserve their exact baseline source representatives; changed outputs pass backwards through applicable renames and declared inverses. Independent coordinates retain their edited presence and value. This is the baseline-and-pullback construction in [L-lenses-4](./lenses.md#L-lenses-4).
3. Predicate checking evaluates the resulting source candidates in the same source context used by get. It checks the nonsynthesized nodes represented in the view, which are the restored nodes defined above. A false result yields `SurvivalPredicateFails`; an evaluation or binding failure yields its typed `SurvivalPredicateRefused`. Hidden dropped residue has no view node and is restored without a new requirement that it survive. The reference applies the same visibility and synthesis filters.
4. Forward replay removes conditional-survival filtering while retaining the transforms, so a predicate failure cannot conceal a transform disagreement. For each restored view node, the checker compares presence and value on the union of coordinates written or erased by the baseline trace and the edited-source trace. It includes own values and supported scalar-child outputs. The last executed writer classifies a mismatch: a default or computation yields `DerivedCellEdited`, and another transform yields `TransformNotInvertible`. An edited derived output that replay reproduces through an independently edited input needs no additional inverse. Trace and replay failures remain typed refusals.
5. Required-value, key and fan checks contribute their violations to the same report. Canonical sorting and exact-repeat removal determine its order, and public put returns the first violation or, when none exists, the restored source. The reference checks the corresponding candidates and projects its reports to native tree coordinates for the law comparison. The graph-square and tree-law certificates compare accepted sources and typed refusals on their stated carriers; the general case argument follows the domain stages above.

### Executable counterpart

- Law ID: `restrict.tr10`
- Regression differential test: `declared_transform_conditional_defaults_track_actual_writes; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_conditional_defaults_track_actual_writes)'`
- Regression differential test: `declared_transform_atomic_laws_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_atomic_laws_agree_with_the_reference)'`
- Regression differential test: `declared_transform_wrappers_preserve_their_active_field_domain; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_wrappers_preserve_their_active_field_domain)'`
- Reference: `panproto_reference::lens::TreeShape::check_put_domain`
- Reference: `panproto_reference::lens::tree_put`
- Exhaustive differential tests: `graph_square_agrees_with_the_reference_exhaustively` and `tree_put_law_certificate` in `crates/panproto-lens/tests/reference_lenses.rs`
- Exact observations: 31,422 graph-square observations and 2,548 tree-law basis observations
- Evidence scope: `31,422 graph-square observations and 2,548 tree-law basis observations`
- Production certificate: `tree_put_law_certificate; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=tree_put_law_certificate)'`
- Independent reference anchor: `graph_square_agrees_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_square_agrees_with_the_reference_exhaustively)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-lens/src/asymmetric.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- Property differential test: `randomized_graph_square_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_graph_square_differential)'`
- Randomized evidence scope: `randomized_graph_square_differential`: Generated stage/source and edit indices select individual cases and single-step basis edits from the bounded graph/tree conversion carrier; paired unedited and edited graph/tree squares include refusal observations. Empty edit bases and refusing gets remain observations.
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`

## Tree restriction participates in the complete lens-law gates {#L-restrict-and-contraction-10}

### Statement

For every tree source on which get succeeds, the corresponding tree lens is checked by the same five gates as the graph and table lenses: exact GetPut, PutGet under the declared target equivalence, totality on admitted single-step mutations, gated PutTwice, and congruence under coherent carrier renaming. A shape dispatcher must execute the tree gates rather than substituting graph results or omitting tree-only mutations.

### Outside the domain

Get refusals do not enter the law domain. Mutations rejected by the put-domain predicate are witnesses of partiality, not totality failures. A law gate may return the first operation error or law violation in gate order.

### Definitions used

The five gates and coherent renaming are defined on the [lenses](./lenses.md) correctness page. The tree single-step basis includes every tree mutation family admitted by the public law checker.

### Proof

`check_tree_laws` executes the five gates using the reference get, put, domain, and equivalence operations over `TreeShape::single_step_basis`. The production dispatcher runs the corresponding gates on the same labelled carrier. The exhaustive comparison contains 200,606 heterogeneous lens-law cases; the graph-square and tree-put certificates provide separate pins for the operations from which those laws are assembled.

### Executable counterpart

- Law ID: `restrict.tr11`
- Regression differential test: `declared_transform_atomic_laws_agree_with_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=declared_transform_atomic_laws_agree_with_the_reference)'`
- Reference: `panproto_reference::lens::check_tree_laws`
- Reference: `panproto_reference::lens::TreeShape::single_step_basis`
- Exhaustive differential tests: `lens_laws_agree_with_the_reference_exhaustively` and `graph_square_agrees_with_the_reference_exhaustively`
- Exact observations: 200,606 heterogeneous law cases, plus the 31,422-observation graph square
- Evidence scope: `200,606 heterogeneous law cases and the 31,422-observation graph square`
- Production certificate: `lens_laws_agree_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=lens_laws_agree_with_the_reference_exhaustively)'`
- Independent reference anchor: `graph_square_agrees_with_the_reference_exhaustively; command: cargo nextest run --release -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=graph_square_agrees_with_the_reference_exhaustively)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-lens/src/laws.rs`
- File: `crates/panproto-lens/src/dispatch.rs`
- File: `crates/panproto-lens/tests/reference_lenses.rs`
- Property differential test: `randomized_lens_law_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_lenses --no-tests=fail -E 'test(=randomized_lens_law_differential)'`
- Randomized evidence scope: `randomized_lens_law_differential`: Generated case and edit indices exercise every core bounded graph/tree/table law family per case, plus one generated additional family; production and independent reference law reports are compared on the declared common basis.
- File: `crates/panproto-reference/src/pages/lenses/laws.rs`

## Tree edit translations commute with whole-state operations {#L-restrict-and-contraction-11}

### Statement

Let $s$ be the tracked source tree and $v=\operatorname{get}(s).\mathrm{view}$. The tracked complement $c$ has the non-floor coordinates of that get and a historical floor $H$ at least as large as its fresh floor. Initialization establishes this invariant, and successful raw calls preserve it. Write $e\cdot s$ for applying an edit word. A successful raw `get_edit` returns a word $e'$ such that $e'\cdot v=\operatorname{get}(e\cdot s).\mathrm{view}$. A successful raw `put_edit` returns a word $e'$ such that $e'\cdot s=\operatorname{put}(e\cdot v,c)$ and $\operatorname{get}(e'\cdot s).\mathrm{view}=e\cdot v$. Each successful call records the resulting source and refreshes its residue from whole-state get. These are endpoint equations; they do not identify distinct edit histories.

The comparisons keep the root, schema root, all node metadata and values, the complete arc sequence, and the complete fan sequence. Cached parent and child maps are derived from arcs. The complement's allocation floor is at least its former floor and every floor reached by an intermediate primitive. Thus cancellation and undo can restore the source, view, and residue while retaining a higher historical floor.

Strict composition, input-support minimality, and translation of source undo have a narrower production certificate: the finite identity/static-projection leaf carrier defined below. On that carrier, lowering a translated whole word yields exactly the composite of the lowered translations of its primitives; both executions produce equal threaded complements. The leaf change agrees with the independent canonical leaf oracle, touches only input ids, and replaces a leaf only when the input replaces it. Source undo restores the original view and residue; it does not lower the historical allocation floor. Identity words translate to identity words. Delete followed by add remains replacement, including equal payloads, as [L-edits-7](edits.md#L-edits-7) requires.

### Outside the domain

A nonidentity raw call without initialization returns `TranslationFailed`. For a nonidentity call, the source edit, translated edit, whole-state operations, and endpoint comparisons must all succeed. Identity calls return identity without initialization or endpoint checks. A whole-state restriction refusal retains `Restrict`; other whole-state refusals retain their typed `LensError` in `WholeState`. A candidate word with a different endpoint returns `TranslationFailed`. These additional guards can refuse a primitive even when a different, more expressive translation exists. Every refusal leaves the tracked source and complement unchanged.

The guard checks a sequence as one atomic word. Its admitted domain need not be closed under prefixes: two field changes can restore the initial endpoint even when the first change alone omits a required computed-field update. No general composition or prefix-admission claim follows from successful endpoint checking. A delete of a missing source id returns `NodeNotFound`, including inside a sequence. Fresh allocation never reuses an id below its recorded floor.

### Definitions used

The *finite leaf carrier* has root 0, visible leaf 1 and hidden leaf 2 initially carrying payload 0, fresh id 3, and payloads 0 or 1. Its source arc sequence is hidden leaf 2 followed by visible leaf 1, so the initial durable embedding assigns arc ids 0 and 1 in that order. The identity lens keeps both leaf kinds; the static projection drops the hidden kind. The view embedding restricts the source embedding to retained arcs and preserves both allocation floors; it assigns the retained visible arc source id 1 even when that arc is the view's only arc. Its 19 source words are identity, two deletions, four insertions, four insert/delete cancellations, and eight delete/reinsert replacements. Both lenses give 38 get cases. All 19 words are put cases for identity; the eight all-visible words are put cases for projection, giving 27 put cases. The arc order is part of this certificate: reversing it makes visible-leaf replacement produce a different source arc sequence from whole-state put, and the raw endpoint guard refuses that word atomically. These words contain only leaf insertion and deletion under the fixed root. They have no conditional survival, field transforms, contraction, synthesis, fans, moves, or attribute updates.

*Residue agreement* here compares the whole-state complement after replacing its floor by the translator's retained historical floor. It does not discard that floor from later allocation or assert equality with the original complement after cancellation. *Strict composition on the finite carrier* compares translating the same word whole with translating its primitives in order under durable embeddings. The independent oracle additionally composes canonical per-leaf changes. This does not assert that general production translation factors through canonical source-delta equality.

### Proof

1. Raw get first applies the input to a cloned source and computes the current whole-state view. It translates the word in staged state and applies that candidate to the view. The guard compares this endpoint with whole-state get of the edited source, using full tree identity. Success gives the get equation. Commit installs the edited source and recomputed residue, retaining the maximum floor; any earlier error discards staged state.
2. Raw put applies the input to a cloned current view and computes whole-state put with the incoming complement. It applies the staged candidate translation to the original source and compares that result with whole-state put. It then recomputes get and compares the replayed view with the edited view. These checks give both put equations. Its commit and refusal behavior is the same as get's. This argument checks a whole word, not each prefix independently.
3. The independent leaf oracle represents a canonical change by optional before and after leaves at one id. Identity keeps each change. Projection filters each endpoint by its fixed leaf kind and records hidden leaves in the complement. Composition keeps the first before-leaf and the last after-leaf. Filtering thus commutes with composition in this structural carrier, including a hidden intermediate leaf. An empty/empty change disappears; a present/present change remains a replacement even when its payloads agree.
4. The oracle acts independently at each id, so it introduces no new touched id. A filtered replacement has both endpoints only if the input has both. Its put admits all-visible changes and returns them unchanged; inversion exchanges their endpoints and get returns the inverse. These arguments concern structural leaf changes, not attribute changes that alter a survival predicate.
5. The production differential compares all 38 get words and 27 put words with that oracle. Whole-word and primitive-by-primitive translations are lowered under durable embeddings and compared exactly; their threaded complements are compared separately. Get endpoints and residue are recomputed from edited sources. Undo distinguishes exact tree-edit inverses from cases whose exact inverse requires the canonical graph carrier. The inverse comparison uses the inherited source/view arc namespace and retained floors: each view insertion receives the same fresh arc id as its source insertion, and a deleted arc is restored under its original id. This certificate does not establish exact inverse translation between independently renumbered embeddings; the surviving before-state carries no correspondence for an arc already deleted. Cancellation and undo compare restored residue while retaining the historical floor.
6. This finite certificate does not extend to general strict composition. With a value-dependent predicate, a retained node can become hidden and then retained again while two source attribute updates compose to identity. The sequential view edits delete and add the node, hence compose to replacement. Direct translation of source identity yields identity. Both routes reach the same view, but replacement semantics distinguishes their deltas. The conditional-survival boundary tests preserve this distinction. Incidence closure in [L-edits-8](edits.md#L-edits-8) supplies the general graph translation square; it does not repair this composition obstruction.

### Executable counterpart

- Law ID: `restrict.tr12`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::lower`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::Lens::get_edit`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::Lens::put_edit`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::Delta::compose`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::Delta::invert`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::Delta::apply`
- Reference: `panproto_reference::pages::restrict_and_contraction::tree_edit_lens::is_minimal`
- Exact carrier: 38 get words, each also checked for get consistency, 27 put words, two typed lowering refusals, one common late refusal checked through both source editors and both `get_edit` implementations, and one production-only late refusal
- Exhaustive differential tests: all four `tree_edit_lens_*` tests in `crates/panproto-lens/tests/reference_tree_edit_lens.rs`
- Evidence scope: `38 get words with get consistency, 27 put words, two typed lowering refusals, one common late refusal through both source editors and both get_edit implementations, and one production-only atomic late refusal`
- Production certificate: `tree_edit_lens_get_functoriality_replacement_and_minimality_match_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=tree_edit_lens_get_functoriality_replacement_and_minimality_match_the_reference)'`
- Independent reference anchor: `tree_edit_lens_put_functoriality_minimality_and_source_undo_match_the_reference; command: cargo nextest run --release -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=tree_edit_lens_put_functoriality_minimality_and_source_undo_match_the_reference)'`
- Production certificate: `edit_lens::tests::raw_get_refuses_an_omitted_computed_output_atomically; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::raw_get_refuses_an_omitted_computed_output_atomically)'`
- Production certificate: `edit_lens::tests::raw_put_refuses_an_uninverted_output_atomically; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::raw_put_refuses_an_uninverted_output_atomically)'`
- Production certificate: `edit_lens::tests::raw_guard_preserves_identity_projection_replacements_and_allocation_floor; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::raw_guard_preserves_identity_projection_replacements_and_allocation_floor)'`
- Production certificate: `edit_lens::tests::graph_edit_guard_refuses_metadata_drift_in_the_supplied_view; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::graph_edit_guard_refuses_metadata_drift_in_the_supplied_view)'`
- Production certificate: `edit_lens::tests::strict_guard_comparison_keeps_global_arc_and_fan_order; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::strict_guard_comparison_keeps_global_arc_and_fan_order)'`
- Production certificate: `edit_lens::tests::raw_nonidentity_edits_require_initialization; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_lens::tests::raw_nonidentity_edits_require_initialization)'`
- Production certificate: `conditional_survival_loop_exposes_strict_functoriality_obstruction; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=conditional_survival_loop_exposes_strict_functoriality_obstruction)'`
- Production certificate: `edits::contracted_same_parent_move_refuses_order_drift_atomically; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_lenses_through_contraction --no-tests=fail -E 'test(=edits::contracted_same_parent_move_refuses_order_drift_atomically)'`
- Production certificate: `edits::kept_insertion_before_contracted_arcs_refuses_order_drift_atomically; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test tree_lenses_through_contraction --no-tests=fail -E 'test(=edits::kept_insertion_before_contracted_arcs_refuses_order_drift_atomically)'`
- Production certificate: `visible_first_leaf_replacement_is_an_atomic_endpoint_refusal; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=visible_first_leaf_replacement_is_an_atomic_endpoint_refusal)'`
- Production certificate: `field_edit_translation_uses_only_the_edited_nodes_anchor; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=field_edit_translation_uses_only_the_edited_nodes_anchor)'`
- Production certificate: `field_removal_recovers_a_shadowed_rename_destination; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=field_removal_recovers_a_shadowed_rename_destination)'`
- Production certificate: `edit_laws::tests::edit_law_checkers_require_the_matching_initialized_source; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_laws::tests::edit_law_checkers_require_the_matching_initialized_source)'`
- Production certificate: `edit_laws::tests::retained_complement_comparison_checks_floor_metadata_and_bookkeeping; command: cargo +1.99 nextest run --cargo-profile ci-test --profile ci -p panproto-lens --lib --no-tests=fail -E 'test(=edit_laws::tests::retained_complement_comparison_checks_floor_metadata_and_bookkeeping)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-lens/src/edit_lens.rs`
- File: `crates/panproto-inst/src/tree_edit.rs`
- File: `crates/panproto-lens/src/edit_error.rs`
- File: `crates/panproto-lens/src/laws.rs`
- File: `crates/panproto-lens/src/edit_pipeline.rs`
- File: `crates/panproto-lens/tests/reference_tree_edit_lens.rs`
- File: `crates/panproto-lens/src/edit_laws.rs`
- Property differential test: `randomized_leaf_edit_lens_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-lens --test reference_tree_edit_lens --no-tests=fail -E 'test(=randomized_leaf_edit_lens_differential)'`
- Randomized evidence scope: `randomized_leaf_edit_lens_differential`: Identity and static leaf projection with hidden-before-visible source arcs: arbitrary u8 source and replacement payloads, fresh ids from 3 through 9,999, get or put, and identity, insertion, insertion/deletion, deletion or replacement get/identity-lens words; projection puts are limited to identity/deletion. Paired deltas, endpoints and hidden residue, atomic-word versus admitted-step composition, and canonical source undo; no conditional-survival composition claim.
- File: `crates/panproto-lens/tests/tree_lenses_through_contraction.rs`

## Tree synthesis preserves source sibling order {#L-restrict-and-contraction-12}

### Statement

Tree restriction emits surviving original siblings first, in their source order. It then emits synthesized attachments in ascending `SynthKey` order. Thus synthesis does not occupy the source position of the arc that caused it. For source siblings `[Expand(0→1), Keep(0→2)]`, the view's root children are `[2, synthesized]`. Encoding the result as a graph and reconstructing the tree yields the same sibling sequence on the validated common image.

### Outside the domain

The comparison requires a tree-reconstructible graph and a coherent source order. A fan's child-label order is governed by the fan signature rather than ordinary sibling position.

### Definitions used

The *witnessing attachment* is the first edge on the breadth-first witness path selected by ascending source edge id. Original sibling positions are the optional positions stored on source structural edges.

### Proof

`tree_get` first appends kept arcs while walking the source siblings, then allocates pending synthesized material after sorting by synthesis key, and emits each parent's children in ascending view edge id. That order is the claimed order for two reasons. First, a kept arc keeps the id of its source arc, and source arc ids are numbered in source sibling order. All of them lie below the edge floor. Second, synthesized edges take ids from the edge floor upward in ascending synthesis-key order. Hence kept arcs precede synthesized attachments, the kept arcs keep their source order, and the synthesized attachments follow `SynthKey` order.

For the re-encoding clause, graph encoding numbers a tree's arcs $0,1,\ldots$ in arc order and gives them no position. Reading a graph back as a tree lists each node's children by `ordered_out_edges`, which sorts by position and then by edge id. With every position absent, that is arc order, so the read-back tree has the same sibling sequence as the encoded one. The differential compares the complete ordered reference and production trees, not unordered graph projections, on all 70 route/floor cases. On each of the 43 successful cases and on the `[Expand, Keep]` witness, it encodes the production tree view as a graph, reads it back from the root, and checks equality with the view. The explicit `[Expand, Keep]` counterexample to source-position insertion pins the observed `[Keep, synthesized]` order.

### Executable counterpart

- Law ID: `restrict.tr13`
- Reference: `panproto_reference::lens::tree_get`
- Enumerator: `tree_restrict_cases`; exact carrier: 70 route/floor cases
- Exhaustive differential test: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order`
- Evidence scope: `70 route/floor cases with exact sibling-order observations, and a graph re-encoding round trip on the 43 successful cases and the [Expand, Keep] witness`
- Production certificate: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=tree_get_uses_the_graph_plan_keys_floor_and_sibling_order)'`
- Independent reference anchor: `tree_get_uses_the_graph_plan_keys_floor_and_sibling_order; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=tree_get_uses_the_graph_plan_keys_floor_and_sibling_order)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-inst/src/complement.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_tree_restriction_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_tree_restriction_differential)'`
- Randomized evidence scope: `randomized_tree_restriction_differential`: Generated nonempty Keep/Expand route words of length 1–6 at five compact, gapped and near-exhaustion node-id floors; paired tree outcomes, graph transport, structural synthesis keys and floors.
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`

## Contraction preserves and reflects dropped-interior reachability {#L-restrict-and-contraction-13}

### Statement

Fix a successful get. For every pair of surviving source nodes $x$ and $y$, the view contains the label or expansion path synthesized for $(x,y)$ exactly when a walk from $x$ to $y$ uses only non-fan edges with labels outside $K$, has at least one internal node, and all its internal nodes are dropped and non-fan. Thus contraction preserves and reflects dropped-interior reachability in the source graph with the severed and fan edges removed. A direct source edge is governed by its edge fate under [L-restrict-and-contraction-1](#L-restrict-and-contraction-1).

### Outside the domain

An unresolved pair and a realized pair absent from the plan make get fail, so they produce no view to which the equivalence applies. No survivor pair is excluded: neither the proof nor the 12,366-case scope yields a pair at which the statement fails, so the law is stated over all survivor pairs.

### Definitions used

A view *contains the synthesized route* when it contains the single `Contract` edge or every adjacent edge of the `ContractExpand` path named by that pair's synthesis keys. The walk may repeat nodes; fan nodes are never internal nodes of it.

### Proof

For preservation, let such a source walk exist. The per-source breadth-first search follows non-fan edges with labels outside $K$ through dropped non-fan nodes, so it reaches $y$ and inserts $(x,y)$ into the realized-pair set. On a successful get the pair has a resolved label or expansion and allocation inserts its synthesized route. For reflection, each synthesized contraction route originates in the same search. A pair enters the result only after the search reaches $y$ by a walk from $x$ along the permitted edges through at least one dropped non-fan node. The differential derives the realized pairs again through `realized_pairs_by_walks` and compares them with the synthesized routes for every survivor pair on the 12,366 graph cases with empty $K$.

### Executable counterpart

- Law ID: `restrict.reachability`
- Reference: `panproto_reference::restrict::get`
- Reference: `panproto_reference::restrict::realized_pairs_by_walks`
- Enumerator: `release_graphs`; exact carrier: 12,366 graph/plan cases
- Exhaustive differential test: `graph_get_and_covered_reachability_agree_on_three_node_carriers`, over all survivor pairs
- Evidence scope: `12,366 graph/plan cases from the three-node release carrier, all survivor pairs`
- Production certificate: `graph_get_and_covered_reachability_agree_on_three_node_carriers; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=graph_get_and_covered_reachability_agree_on_three_node_carriers)'`
- Independent reference anchor: `graph_get_and_covered_reachability_agree_on_three_node_carriers; command: cargo nextest run --release -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=graph_get_and_covered_reachability_agree_on_three_node_carriers)'`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`
- File: `crates/panproto-reference/src/enumerate/restrict_and_contraction.rs`
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-inst/src/contraction_plan.rs`
- File: `crates/panproto-inst/tests/reference_restrict.rs`
- Property differential test: `randomized_restriction_plan_and_graph_differential; command: cargo nextest run --locked --cargo-profile ci-test --profile ci -p panproto-inst --test reference_restrict --no-tests=fail -E 'test(=randomized_restriction_plan_and_graph_differential)'`
- Randomized evidence scope: `randomized_restriction_plan_and_graph_differential`: Independent choices of 57 three-anchor schemas and 27 survival classifications, generated edge-presence bits and arbitrary i64 node fields and annotations; paired total edge fates, contraction regions and resolutions, graph views, complements and refusals, plus independent walk reachability. No value-transform program is generated.

## Graph get with severed edges is graph get of the graph without their elements {#L-restrict-and-contraction-14}

### Statement

Let $m$ be a compiled migration with severed set $K$, and write $m \setminus K$ for the same migration with an empty severed set, read from $S \setminus K$. For a fan-free graph $G$ over $S$, write $\Delta_K G$ for the graph with the nodes of $G$ and the edges whose labels are outside $K$. Suppose both plans compile, each survival predicate and transform has the same result or refusal on $G$ and $\Delta_K G$ wherever it is evaluated, and both executions have enough ids for any objects they synthesize. Then $\operatorname{get}_m(G)$ is defined exactly when $\operatorname{get}_{m \setminus K}(\Delta_K G)$ is. Whenever they are defined, the following two equalities hold.

1. their views are equal modulo keys: they have the same nodes, the same kept edges under the same ids, and the same synthesis keys, and for each key the two synthesized edges or nodes have the same ends, labels and anchors;
2. their dropped nodes and original anchors, fields, values and edge labels are equal, and the dropped edges of $\operatorname{get}_m(G)$ are those of $\operatorname{get}_{m \setminus K}(\Delta_K G)$ together with the edges of $G$ whose label is in $K$.

The synthesized ids themselves are equal when no edge of $G$ with a label in $K$ has an id above every other edge id.

### Outside the domain

A severed edge absent from $S$ is refused as [`UndeclaredSeveredEdge`](https://docs.rs/panproto-inst/latest/panproto_inst/enum.RestrictError.html), and one with an explicit image as `SeveredEdgeHasImage`. Plan compilation checks the severed set after the declarations and before the edge image and names the least offending edge. Compilation also checks the declarations of the reduced source. Declarations that depend on a removed edge may prevent the reduced plan from compiling.

A value operation may observe the cut. For instance, let $S$ have one edge $x \colon a \to b$, let $K = \{x\}$, and let a transform at $a$ compute a field from the child along $x$. On $0(a) \to 1(b)$ it reads the value at node 1. On $\Delta_K G$ it finds no child and refuses. A predicate that counts outgoing edges may likewise change its result after the cut.

The two executions allocate from their respective source floors. If the greatest edge id of $G$ belongs to a severed edge, the run on $G$ may exhaust its ids while the run on $\Delta_K G$ can still allocate the same synthesized edges.

### Definitions used

A vertex, a node and a walk are as at the head of this page. Graph get is the following operation, which [L-restrict-and-contraction-1](#L-restrict-and-contraction-1) and [L-restrict-and-contraction-4](#L-restrict-and-contraction-4) state in stages. A node $n$ of $G$ survives when the image of its anchor does and its predicate, evaluated on $G$, is true. An edge between surviving nodes is kept under the image of its label, replaced by its expansion, or dropped, by the fate of its label. A pair $(x, y)$ of surviving nodes is realized when there is a walk from $x$ to $y$ along edges with a label outside $K$, with at least one internal node, all internal nodes being dropped non-fan nodes; each realized pair yields one label or one expansion by the resolution of its anchors in the plan. A severed label has the fate `Drop`, and every other label the fate that [L-restrict-and-contraction-1](#L-restrict-and-contraction-1) gives it in $S \setminus K$. The **edge floor** of $G$ is one above its greatest edge id, and 0 when it has no edge; synthesized edges take ids from the edge floor upward in the order of their keys, and synthesized nodes likewise from the node floor.

### Proof

1. *Survival.* The nodes of $G$ and of $\Delta_K G$ have the same anchors and original values. The hypotheses give the same predicate and transform outcomes, so the same nodes survive under the same anchors with the same fields and values. The recorded original anchors, fields, and values follow from these outcomes and the shared source nodes.
2. *Fates.* For a label $e \notin K$ the fate under $m$ is by definition the fate of $e$ in $S \setminus K$, which is its fate under $m \setminus K$. In particular an edge is kept, expanded or refused by one operation exactly when by the other.
3. *Kept edges.* An edge of $G$ with a label in $K$ has the fate `Drop` and is not kept. An edge with another label is an edge of $\Delta_K G$ with the same ends. By steps 1 and 2 it is kept by one operation exactly when by the other, under the same image.
4. *Realized pairs.* A walk of $G$ along edges with a label outside $K$ is a walk of $\Delta_K G$, and conversely. By step 1 the dropped nodes are the same, so the realized pairs are the same.
5. *Resolutions.* The plan of $m$ holds the contraction pairs of $S \setminus K$ ([L-restrict-and-contraction-16](#L-restrict-and-contraction-16)), and their resolution depends on the images of the two anchors, the target schema, the resolver and the expansion paths, which $m$ and $m \setminus K$ share. So each realized pair has the same resolution, or the same refusal, in both operations.
6. *Definedness.* Under the hypotheses on plan compilation, fans, and available ids, the possible refusals come from the value operations in step 1, the edge decisions in step 2, and the pair resolutions in step 5. The runs have these same outcomes. A severed label is a declared source label and its fate is `Drop`, so processing the severed edges in $G$ adds no refusal. Thus the runs are defined together.
7. *Claim 1.* Nodes by step 1; kept edges by step 3; keys, ends, labels and anchors of synthesized objects by steps 2, 4 and 5, since a key names the source nodes of a pair or the source edge of an expansion, and no edge with a label in $K$ is expanded.
8. *Claim 2.* The dropped edges of $\operatorname{get}_m(G)$ are the edges of $G$ that are not kept. By step 3 they are the edges of $\Delta_K G$ that are not kept, with the edges of $G$ whose label is in $K$. Original edge labels are recorded for kept edges, as a function of the kept edges, their images and the fates, which are equal by steps 2 and 3; a label in $K$ is the preimage of no target label in either.
9. *The last sentence.* The edge floors of $G$ and $\Delta_K G$ are equal exactly when the greatest edge id of $G$ belongs to an edge with a label outside $K$, or $G$ has no edge. The node floors are always equal. With equal floors the ids are equal, since they are allocated in the order of the keys. $\blacksquare$

### Executable counterpart

- Law ID: `restrict.severed-graph`
- Reference: `panproto_reference::restrict::get`
- Reference: `panproto_reference::restrict::without_severed`
- Enumerator: `panproto_reference::enumerate::restrict_and_contraction::severed_migrations` over `release_schemas`; exact carrier: 11,232 severing migrations, crossed with `release_graphs`, each graph bare and with decorated node payloads, for 253,098 graph gets, of which 247,170 are defined
- Exhaustive differential test: `severed_graph_get_agrees_on_the_complete_release_scope; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=severed_graph_get_agrees_on_the_complete_release_scope)'`
- Exhaustive differential test: `a_severed_edge_is_a_source_edge_without_an_explicit_image; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_severed_edge_is_a_source_edge_without_an_explicit_image)'`
- Evidence scope: production and the reference have the same view, with ids, and the same complement on every graph of the carrier; the reference's view is that of the graph without the severed elements modulo keys. The carrier has three anchors, no predicate that is false, no transform and no fan.
- File: `crates/panproto-inst/src/graph_restrict.rs`
- File: `crates/panproto-inst/src/restrict_plan.rs`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`

## Tree get with severed edges is the root component of graph get {#L-restrict-and-contraction-15}

### Statement

Let $m$ be a compiled migration with valid severed set $K$ and empty expansion, predicate, and transform layers. Let $I$ be a fan-free tree over $S$ whose root survives. Write $\operatorname{prune}_m I$ for the tree that remains after removing every arc with a label in $K$ and every arc between surviving nodes whose label has fate `Drop`, with the subtrees below those arcs. Suppose graph get is defined at the graph of $I$ and the named arcs satisfy the single-valued-edge condition of [L-restrict-and-contraction-5](#L-restrict-and-contraction-5). Then tree get is defined at $I$, its view is the part of the graph view of $I$ reachable from the root, and that part is the tree view of $\operatorname{prune}_m I$. The complement holds the nodes of $I$ outside the view, including nodes with surviving anchors, and all arcs with an end at one of these nodes.

When $K$ is nonempty the plan does not preserve tree shape, so the square of [L-restrict-and-contraction-5](#L-restrict-and-contraction-5) does not apply.

### Outside the domain

Tree get refuses a root that fails to survive with `RootPruned`. An unresolved pair inside a pruned subtree may make graph get refuse while tree get succeeds, since tree get visits only nodes above the cuts. Steps 1 to 3 establish the equality with the tree view of $\operatorname{prune}_m I$ whenever tree get is defined. Predicates and value transforms may distinguish $I$ from its pruning by reading across a cut, so the comparison here uses structural migrations.

### Definitions used

The *root component* of a graph view of a tree is the part of it reachable from the root. Tree get visits the arcs of $I$ from the root. An arc with a label in $K$ is not followed. At another arc from $p$ to $q$: when $p$ and $q$ survive, the fate of the label decides, where `Drop` does not follow the arc and `Keep` joins $p$ to $q$ under the image; when $q$ survives and $p$ does not, $q$ is joined to the nearest surviving ancestor of $p$ by the resolution of their anchors; and when $q$ does not survive, its arcs are visited in turn. The nodes of the view are the surviving nodes so visited, and the complement holds the rest of $I$.

### Proof

0. *Definedness.* By step 4 each pair that tree get meets is realized in the graph of $I$, and each arc that it meets between surviving nodes is an edge of that graph. Definedness of graph get ensures that these pair and edge decisions are resolved. The hypotheses on the root and named arcs give the remaining tree conditions.
1. *The nodes visited.* By induction on the depth of a node: a node of $I$ is visited exactly when no arc on the path from the root to it was not followed, that is when none has a label in $K$ and none runs between surviving nodes under a label with the fate `Drop`. These are the nodes of $\operatorname{prune}_m I$.
2. *The arcs of the view.* Let $q$ be a surviving node of $\operatorname{prune}_m I$ other than the root, and $p$ its nearest surviving ancestor, which exists because the root survives. The path from $p$ to $q$ in $I$ lies in $\operatorname{prune}_m I$, by step 1. If it is one arc, its label has the fate `Keep`, and the view joins $p$ to $q$ under the image. Otherwise its internal nodes do not survive, and the view joins $p$ to $q$ by the resolution of their anchors. The definition gives $q$ no other parent.
3. Steps 1 and 2 name only nodes and arcs of $\operatorname{prune}_m I$, whose own pruning is itself, so the view of $I$ is the view of $\operatorname{prune}_m I$.
4. *The graph view.* Every node of $I$ has one arc into it. A surviving node $q$ other than the root has in the graph view: a kept edge from $p$, when its arc comes from a surviving node $p$, has a label outside $K$ and has the fate `Keep`; an edge from $p$ labelled by the resolution, when $(p, q)$ is a realized pair, that is when the nodes strictly between $p$ and $q$ on the path to $q$ are dropped and at least one, and no arc from $p$ to $q$ has a label in $K$; and no other edge. So an edge enters $q$ in the graph view exactly when the arcs of $I$ from its nearest surviving ancestor $p$ to $q$ are all followed by tree get, and it is then the edge of step 2.
5. *Reachability.* By step 4 and induction, $q$ is reachable from the root in the graph view exactly when every arc on the path from the root to $q$ is followed, that is, by step 1, when $q$ is visited. Its edge is the same in both by step 4. This is the first claim, with step 3.
6. *The complement.* The second claim is the last sentence of the definition, with step 1: a node below an arc that was not followed is not in the view, whatever its anchor. $\blacksquare$

### Executable counterpart

- Law ID: `restrict.severed-tree`
- Reference: `panproto_reference::lens::tree_component_view`
- Enumerator: `severed_migrations` over `release_schemas`, crossed with `panproto_reference::enumerate::restrict_and_contraction::trees; bound: nodes=4`; exact carrier: 479,034 tree gets, of which 311,568 are defined
- Exhaustive differential test: `severed_tree_get_is_the_root_component_of_graph_get; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=severed_tree_get_is_the_root_component_of_graph_get)'`
- Evidence scope: the production tree view equals the reference view of the pruned tree, and the root component of the production graph view wherever graph get is defined; the two engines refuse the same trees. The round trip laws of severing lenses on trees and graphs are the evidence of [L-lenses-21](./lenses.md#L-lenses-21).
- File: `crates/panproto-inst/src/wtype.rs`
- File: `crates/panproto-reference/src/pages/lenses/tree.rs`

## Contraction runs along no severed edge {#L-restrict-and-contraction-16}

### Statement

The contraction plan of a migration with severed set $K$ holds the pairs, the regions and the boundedness that [L-restrict-and-contraction-2](#L-restrict-and-contraction-2) states for the schema $S \setminus K$, and the resolutions of [L-restrict-and-contraction-3](#L-restrict-and-contraction-3). No region holds an edge of $K$.

### Outside the domain

As [L-restrict-and-contraction-2](#L-restrict-and-contraction-2) and [L-restrict-and-contraction-14](#L-restrict-and-contraction-14).

### Definitions used

Those of [L-restrict-and-contraction-2](#L-restrict-and-contraction-2). Severing changes no vertex, so the endpoint-capable and the interior-capable vertices of $S \setminus K$ are those of $S$.

### Proof

1. A walk of $S \setminus K$ is a walk of $S$ with no edge in $K$, and conversely.
2. The plan is defined from the walks of $S \setminus K$ between endpoint-capable vertices through interior-capable ones. With step 1, [L-restrict-and-contraction-2](#L-restrict-and-contraction-2) read for the schema $S \setminus K$ gives the pairs, the regions and the bounded bit. A region is a set of edges of $S \setminus K$, so it holds no edge of $K$.
3. The resolution of a pair depends on the images of its two vertices, the target schema, the resolver and the expansion paths ([L-restrict-and-contraction-3](#L-restrict-and-contraction-3)), none of which $K$ enters. $\blacksquare$

### Executable counterpart

- Law ID: `restrict.severed-contraction`
- Reference: `panproto_reference::restrict::contraction_plan`
- Enumerator: `severed_migrations` over `release_schemas`; exact carrier: 11,232 cases
- Exhaustive differential test: `severed_plans_agree_on_the_complete_release_scope; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=severed_plans_agree_on_the_complete_release_scope)'`
- Exhaustive differential test: `a_severed_parallel_edge_leaves_the_resolver_one_edge_to_name; command: cargo nextest run --locked -p panproto-inst --test reference_restrict --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_severed_parallel_edge_leaves_the_resolver_one_edge_to_name)'`
- Evidence scope: the 11,232 plans, compared with the reference's two-sided reachability and with explicit walks, and one schema with two parallel edges
- File: `crates/panproto-inst/src/contraction_plan.rs`
- File: `crates/panproto-reference/src/pages/restrict_and_contraction.rs`

## A composite migration has the get of its two steps in sequence {#L-restrict-and-contraction-17}

### Statement

Let $S$, $T$, and $U$ be schemas and let $m_1 \colon S \to T$ and $m_2 \colon T \to U$ be structural migrations satisfying (C1) to (C6) below. Let $m_{12}$ be the composite defined below. When each execution that reaches allocation has enough ids for its synthesized carriers, get along $m_1$ and then $m_2$ is defined at a graph $G$ over $S$ exactly when get along $m_{12}$ is. When defined, the views are equal modulo keys. They have the same nodes, the same kept edges under the same ids, and for each pair of nodes the same synthesized edge or none. If (C7) to (C9) also hold, the same definedness claim applies to trees over $S$, with equality up to the order of siblings on different labels when one is named. If (C10) holds and the three table plans compile, the same definedness claim applies to tables over $S$, with equal views.

The identity is a unit on the structural graphs, trees, and tables of the proof. When a schema has fans, composition also checks (C6). For a commit path, an accepted composition built from its suffixes has the get of the full sequence at the final schema, with the equality above.

Composition refuses when a condition fails. If one of (C1) to (C5) fails, no structural migration $S \to U$ has the get of the two steps in sequence. The other refusals are conservative, as stated under Outside the domain.

### Outside the domain

Composition refuses, with a [`ComposeError`](https://docs.rs/panproto-mig/latest/panproto_mig/enum.ComposeError.html) that says which of the following holds:

- the identifiers of the middle schema that the two migrations carry differ (`DomainMismatch`);
- a migration does not compile between its schemas, or has no restrict plan, so that its get is defined nowhere (`NotCompilable`, `NotExecutable`);
- a condition fails (`Inexpressible`, with the reason named after it below).

A compiled migration with an expansion path, a survival predicate or a field transform is not structural, and is refused as `Expansion`, `ConditionalSurvival` or `ValueLayer`. This is conservative: the identity followed by an expansion is an expansion. Coercions are treated after the proof.

The refusals of (C6) and (C10) cover migrations whose get in sequence may be that of one migration on the instances that occur. Condition (C6) refuses a fan resolver beside a severed edge even when no fan has a child below a severed arc. It also refuses more than ten child labels on a hyper-edge whose fan shapes the composite must tabulate. A hyper-edge that neither stage retargets needs no such table. Condition (C10) refuses two relations that land on one relation in the opposite order, though the order of relations decides nothing. The refusals of (C7) and (C8) are conservative only where they quantify over trees: they ask whether a vertex lies below an arc that $m_2$ removes, or whether two arcs lie below one node, and do not ask whether a tree that satisfies the declarations of $S$ has such arcs. For instance, (C8) refuses two steps whose merged field has two source edges that the declarations of $S$ make exclusive.

Fans are outside the proof: with (C6) the fan resolver of the composite holds, for each hyper-edge and each set of its labels whose children are kept, the fan that the two resolvers give in sequence, which is a finite check that composition performs. The composite is compiled between $S$ and $U$ before it is returned, and refused as `NotRealized` when the plan of its document is not that of the definition; the cause can only be a label map of a hyper-edge.

### Definitions used

A **structural migration** $m \colon S \to T$ has four parts. Its vertex map is a partial map $m$ from the vertices of $S$ to those of $T$. A vertex of $S$ whose name lies in the image of $m$ must also lie in its domain. Its severed set $K$ consists of edges of $S$. Its edge map $\varphi$ sends edges of $S$ to edges of $T$ or to $0$. If $\varphi(e) \neq 0$, then $e$ lies outside $K$, $m$ is defined on both ends of $e$, and $\varphi(e)$ joins their images. Its resolver $\rho$ is a partial map sending pairs $(a',b')$ of target vertices to edges from $a'$ to $b'$. The unique edge between a pair defines the resolver there if the migration gives no other value.

A compiled migration with empty expansion, predicate, transform, and fan-resolver layers denotes a structural migration. The vertex map sends each surviving vertex to its image, the edge map takes the `Keep` images from [L-restrict-and-contraction-1](#L-restrict-and-contraction-1), and the resolver takes the labels of [L-restrict-and-contraction-3](#L-restrict-and-contraction-3). Compilation marks the target names in the image as surviving. The plan keeps an explicitly mapped source vertex under its image and an unmapped source vertex under its own name when that name survives. Thus the vertex map meets the domain requirement above.

A **graph over** $S$ has nodes with anchors, and edges with ids and labels, each label running between the anchors of its ends. Fix a graph $G$. **Get** along $m$ is defined at $G$ when $\rho(m\lambda(x), m\lambda(y))$ is defined for every realized pair $(x, y)$, where $\lambda$ gives anchors, and a pair of nodes at which $m$ is defined is realized when a walk joins it along edges with labels outside $K$, with at least one internal node, $m$ being undefined at all of them. Its view then has the nodes at which $m$ is defined, under the image anchors; each edge with $\varphi(\text{label}) \neq 0$, under its id and that label; and one synthesized edge for each realized pair, labelled by $\rho$, under an id greater than every id of $G$. These are the clauses of [L-restrict-and-contraction-14](#L-restrict-and-contraction-14) for structural migrations. The edge synthesized for the pair $(x, y)$ is named by the key $(x, y)$. The second step may give an edge the id of an edge of $G$ that the first step dropped, so ids are not compared: a synthesized edge is compared by its key.

Write $m_1, K_1, \varphi_1, \rho_1$ and $m_2, K_2, \varphi_2, \rho_2$ for the parts of the two migrations. A vertex $v$ of $S$ is **kept** when $m_2 m_1(v)$ is defined, **passed** when $m_1(v)$ is defined and $m_2 m_1(v)$ is not, and **inner** when $m_1(v)$ is not defined; a node is kept, passed or inner with its anchor. An edge $f$ of $T$ is **killed** when $f \in K_2$, or when $m_2$ is defined at both its ends and $\varphi_2(f) = 0$.

An **inner walk** is a walk of $S$ outside $K_1$ with at least one internal vertex, whose internal vertices are inner and whose ends are not. A **piece** from $p$ to $q$ is either an edge $e$ from $p$ to $q$ with $p$ and $q$ not inner, whose label is $\varphi_1(e)$ when that is not $0$; or an inner walk from $p$ to $q$, whose label is $\rho_1(m_1 p, m_1 q)$ when that is defined. A **route** from $a$ to $b$ is a walk of $S$ with at least one internal vertex, whose ends are kept and whose internal vertices are not. Each route is a sequence of pieces in exactly one way, cut at its passed vertices, provided that it has no edge of $K_1$ inside a piece of the second kind; call it **broken** when it has one. A route is **dead** when it is broken, or one of its pieces is an edge $e$ with $\varphi_1(e) = 0$, or has a killed label; otherwise it is **live**. A route is of the **first kind** when it has one piece, which is then an inner walk, and of the **second kind** when it has several, and so a passed vertex. Let $L$ be the set of edges on live routes.

The conditions:

- (C1) *No dropped vertex names an image* (`DroppedVertexNamesAnImage`): a vertex of $S$ that is not kept does not have the name of $m_2 m_1(v)$ for a kept $v$.
- (C2) *No unresolved piece is passed over* (`UnresolvedBeforeDrop`): if there is an inner walk from $p$ to $q$ with $\rho_1(m_1 p, m_1 q)$ undefined, then $p$ and $q$ are kept.
- (C3) *Dead inner walks can be cut* (`SeveredContraction`): no inner walk with a killed label has all its edges in $L$.
- (C4) *One kind of route* (`TwoRoutes`): if there are live routes of both kinds from $a$ to $b$, then $\rho_1$ is undefined at the first and $\rho_2$ at the second.
- (C5) *One label for a pair of images* (`ConflictingResolutions`, `UnresolvedBecomesResolved`). Let $r(a, b)$ be $\varphi_2 \rho_1(m_1 a, m_1 b)$ when there is a live route of the first kind from $a$ to $b$, and $\rho_2(m_2 m_1 a, m_2 m_1 b)$ when there is one of the second, where either may be undefined. If $(a, b)$ and $(c, d)$ have the same images under $m_2 m_1$ and both have live routes, then $r(a, b) = r(c, d)$, or both are undefined; and when $r(a, b)$ is undefined, $U$ does not have exactly one edge between the images.
- (C6) *Fans* (`FanTooLarge`, `FanLeavesTarget`, `FanLabelsCollide`, `FanShapesConflict`, `FanBelowCut`): the fan resolver described under Outside the domain exists.

For trees, say that $q$ lies **below a cut** when there is a path in $T$-arcs, that is a sequence of edges with $\varphi_1 \neq 0$ and of inner walks, from a kept vertex through one whose label is killed to $q$.

- (C7) *The first step refuses nothing below a cut* (`UnresolvedBeforeDrop`, `MergedField`): if $a$ lies below a cut, then $\rho_1(m_1 a, m_1 b)$ is defined for every inner walk from $a$ to $b$, and the next condition's set $M_1(a, f)$ has at most one element for every named $f$.
- (C8) *Merged fields* (`MergedField`). Let $M_1(a, f)$ be the set of the last edges of the pieces from $a$ with label $f$. If $f$ is named and $M_1(a, f)$ has two elements, then $a$ is kept and $\varphi_2(f)$ is a named edge. For kept $a$ and a named edge $g$ of $U$, let $M(a, g)$ be the set of triples of the last edge $e$ of a live route from $a$, or of an edge $e$ from $a$, that lands on $g$, the middle edge $f$ of its last piece, and whether that piece starts at $a$. Two elements of $M(a, g)$ with the same $f$ have the same $e$, unless $f$ is named and both pieces start at $a$; and two elements with the same $e$ have the same $f$.
- (C9) *Order of siblings* (`SiblingOrder`): no kept $a$ has a live route of the first kind and one of the second kind that land on unnamed edges of $U$.

For tables, a **column** of a vertex is named by the edge to it.

- (C10) *Order of columns* (`MergedColumns`): when edges $e_1$ and $e_2$ from $a$ land on one edge of $U$, the one that is placed later in sequence is the one that is placed later at once, where a column that keeps its name is placed first, and the others by name.

The **composite** $m_{12}$ has the vertex map $m_2 m_1$; the edge map $\varphi(e) = \varphi_2 \varphi_1(e)$ where this is an edge of $U$, and $0$ elsewhere; the severed set $K$ of the edges of $K_1$, the edges $e$ between vertices that are not inner with $\varphi_1(e) = 0$ or $\varphi_1(e)$ killed, and the edges outside $L$ on inner walks with a killed label; and the resolver $\rho$ with $\rho(m_2 m_1 a, m_2 m_1 b) = r(a, b)$ for every pair with a live route and $r(a, b)$ defined.

### Proof

**Lemma 1.** *$m_{12}$ is a structural migration, and the compiled migration that states its parts denotes it.* Condition (C1) gives the composite vertex map the required domain. If $\varphi(e) \neq 0$ then $\varphi_1(e) \neq 0$ and $\varphi_2 \varphi_1(e) \neq 0$, so $m_2 m_1$ is defined at both ends of $e$ and $\varphi(e)$ runs between their images. Also $e \notin K$: it is not in $K_1$; it is between vertices that are not inner, with $\varphi_1(e) \neq 0$ and $\varphi_1(e)$ not killed, since $\varphi_2 \varphi_1(e) \neq 0$ excludes both that it is in $K_2$ and that $\varphi_2$ is $0$ at it; and it lies on no inner walk, whose edges each have an inner end. By (C5), $\rho$ is well defined, and its value at a pair runs between the two vertices. The compiled migration states $\varphi$ in full and severs every other edge between kept vertices, so the rules for an edge without an image decide nothing. By (C1) its surviving vertices are the kept ones. By the second half of (C5), where $r$ is undefined the rule for a unique edge of $U$ does not define $\rho$.

**Lemma 2 (sequential get).** *Let get along $m_1$ be defined at $G$, with view $V_1$. The nodes of $V_1$ are the kept and the passed nodes of $G$. Its edges are the edges of $G$ with $\varphi_1 \neq 0$, and one edge for each pair of such nodes joined in $G$ by an inner walk. A walk of $V_1$ between kept nodes, with at least one internal node, all internal nodes passed, and no edge with a label in $K_2$, exists between $x$ and $z$ exactly when $G$ has a walk from $x$ to $z$ whose labels form a live route of the second kind.* The first two sentences are the definition of get. Let such a walk of $V_1$ be given. Each of its edges has a passed end, so its label has an end at which $m_2$ is undefined, and the label is killed exactly when it is in $K_2$; so none is killed. Replace each kept edge by itself and each synthesized edge by an inner walk of $G$ that realizes its pair. The labels of the resulting walk form a route, which is not broken, with pieces that are edges with $\varphi_1 \neq 0$ and inner walks, with labels that are not killed, and several of them. Conversely let a walk of $G$ with the labels of a live route of the second kind be given, and cut it at its passed nodes. A piece that is an edge has $\varphi_1 \neq 0$ and is an edge of $V_1$ with the same ends; a piece that is an inner walk realizes a pair, whose edge is in $V_1$. Their labels are not in $K_2$, and they form the required walk. $\square$

**Lemma 3 (cuts).** *A route has an edge in $K$ exactly when it is dead.* Let the route be live. It is not broken, so it has no edge of $K_1$ inside an inner walk, and a piece that is an edge has $\varphi_1 \neq 0$ and so is not in $K_1$. An edge between vertices that are not inner is a piece, with $\varphi_1 \neq 0$ and a label that is not killed, so it is in $K$ only if it lies on an inner walk, which it does not. An edge with an inner end is in $L$, so it is not among the edges outside $L$. Hence no edge of the route is in $K$. Let the route be dead. If it is broken, it has an edge of $K_1 \subseteq K$. If a piece is an edge $e$ with $\varphi_1(e) = 0$ or a killed label, $e \in K$. Otherwise a piece is an inner walk with a killed label, and by (C3) it has an edge outside $L$, which is in $K$. $\square$

**Theorem 1 (graphs).** *Let (C1) to (C5) hold. Get along $m_1$ and then $m_2$ is defined at $G$ exactly when get along $m_{12}$ is, and the views are equal modulo keys.*

1. *Nodes.* Both views have the kept nodes, under the images of their anchors by $m_2 m_1$.
2. *Kept edges.* In sequence, an edge of $G$ is kept when $\varphi_1 \neq 0$ at its label and $\varphi_2 \neq 0$ at that image, under its id and the label $\varphi_2 \varphi_1$; at once, when $\varphi \neq 0$, which is the same condition with the same label.
3. *Realized pairs at once.* A pair $(x, z)$ of kept nodes is realized along $m_{12}$ when $G$ has a walk from $x$ to $z$ whose labels form a route with no edge in $K$, that is, by Lemma 3, a live route.
4. *In sequence.* Suppose get along $m_1$ is defined at $G$. An edge of $V_1$ between kept nodes $x$ and $z$ that get along $m_1$ synthesized comes from an inner walk of $G$, that is a route of the first kind that is not broken, and is kept by $m_2$ exactly when its label is not killed, that is when the route is live, under the label $\varphi_2 \rho_1$. A pair $(x, z)$ is realized along $m_2$ in $V_1$ exactly when $G$ has a walk whose labels form a live route of the second kind, by Lemma 2.
5. *Definedness.* Suppose get along $m_{12}$ is not defined at $G$: some pair $(x, z)$ joined by a live route has $\rho$ undefined, hence $r(\lambda x, \lambda z)$ undefined, by Lemma 1. If the route is of the first kind, $\rho_1$ is undefined at it, since a live route of the first kind with $\rho_1$ defined has a label that is not killed and runs between kept vertices, so that $\varphi_2$ is not $0$ at it. So get along $m_1$ is not defined. If it is of the second kind, $\rho_2$ is undefined at the images, and either get along $m_1$ is not defined at $G$, or by step 4 the pair is realized along $m_2$ and get along $m_2$ is not defined at $V_1$. Conversely, suppose get along $m_1$ is not defined at $G$: an inner walk realizes a pair with $\rho_1$ undefined. By (C2) its ends are kept, so it is a live route of the first kind, with $r$ undefined, and get along $m_{12}$ is not defined. Suppose get along $m_1$ is defined at $G$ and get along $m_2$ is not defined at $V_1$: a pair is realized along $m_2$ with $\rho_2$ undefined at its images, and by step 4 it is joined by a live route of the second kind, with $r$ undefined.
6. *Synthesized edges.* Suppose both are defined, and let $(x, z)$ be joined by a live route. At once the view has one edge for the key $(x, z)$, labelled $\rho(m_2 m_1 \lambda x, m_2 m_1 \lambda z) = r(\lambda x, \lambda z)$. By (C4), all live routes from $\lambda x$ to $\lambda z$ are of one kind, since otherwise $\rho_1$ would be undefined at a realized pair. If they are of the first kind, then by step 4 the sequence has the one edge that $m_1$ synthesized for $(x, z)$, under the label $\varphi_2 \rho_1 = r$, and none that $m_2$ synthesized. If they are of the second kind, it has the one edge that $m_2$ synthesized for $(x, z)$, under the label $\rho_2 = r$, and none from $m_1$. If $(x, z)$ is joined by no live route, neither view has a synthesized edge for it, by steps 3 and 4. $\square$

**Theorem 2 (trees).** *Let (C1) to (C5) and (C7) to (C9) hold. Then the tree statement holds.* Tree get along a structural migration is the root component of the graph view of the tree, and refuses when the root is not kept, when a pair that it reaches is unresolved, and when arcs from two distinct source edges land below one node on one named edge, where a kept arc counts under its label and a synthesized one under the label of the arc into its end ([L-restrict-and-contraction-15](#L-restrict-and-contraction-15) and [L-restrict-and-contraction-5](#L-restrict-and-contraction-5)).

1. *Arcs.* In a tree each node has one arc into it, so there is one walk from a node to a node below it. Steps 1 to 4 and 6 of Theorem 1 use only that a pair is joined by a walk and not where, so they hold for the graph of the tree; when all pairs concerned are resolved, the arcs of the two graph views into each node are the same.
2. *The tree of the sequence.* The middle tree $I_1$ is the root component of $V_1$. A walk of $V_1$ from the root stays in it, so the root component of the view of $I_1$ along $m_2$ is the root component of the view of $V_1$. Provided that nothing is refused, the sequence and the composite have the same nodes and arcs, by step 1.
3. *Which refusals.* If the root is not kept, both refuse, since it is then inner, or passed and the root of $I_1$. Let it be kept. Suppose $m_1$ refuses $I$, at a node $x$ of $I_1$ with anchor $a$, for an unresolved pair or for arcs that merge. If the path of $V_1$-arcs from the root to $x$ has a killed arc, then $a$ lies below a cut, which (C7) excludes. Otherwise the path is cut nowhere by $m_{12}$, so $m_{12}$ reaches the node whose arcs concern it. For an unresolved pair, its ends are kept by (C2), and the pair is realized along $m_{12}$ with $r$ undefined, so $m_{12}$ refuses. For arcs that merge on a named $f$, $a$ is kept and $\varphi_2(f)$ is named by (C8), so both arcs land on $\varphi_2(f)$ below $x$ along $m_{12}$, counting under the two distinct edges of $M_1(a, f)$, and $m_{12}$ refuses.
4. Suppose $m_1$ does not refuse $I$ and $m_2$ refuses $I_1$. For an unresolved pair, $m_2$ reaches it, so no arc above it is killed, and $m_{12}$ reaches it too and refuses by step 5 of Theorem 1. For arcs that merge below a kept node $x$ on a named $g$, they count under distinct middle edges $f \neq f'$, so by the last clause of (C8) they end in distinct source edges $e \neq e'$, and $m_{12}$ refuses.
5. Conversely, suppose $m_{12}$ refuses $I$. For an unresolved pair, $m_1$ refuses by step 5 of Theorem 1, or $m_2$ does, since no arc above it is killed. For arcs below $x$ that land on a named $g$ with last edges $e \neq e'$, their middle edges satisfy $f \neq f'$, and then $m_2$ refuses if $m_1$ does not; or $f = f'$ is named and both pieces start at $\lambda x$, by (C8), and then $m_1$ refuses, since $e$ and $e'$ are two elements of $M_1(\lambda x, f)$ below one node of $I_1$.
6. *Order.* Tree get lists below each node its kept arcs in the order of the source, and then the synthesized ones in the order of the node they end at. In sequence a kept arc is kept twice, so these come first in the order of the source in both. Of the synthesized arcs, those of $m_1$ come before those of $m_2$ in sequence, each in the order of their ends, and at once all are in the order of their ends. By (C9) the unnamed ones are all of one kind, so their order is the same. The arcs on one named label are of one kind too: pieces of the two kinds have middle edges that differ, the first leaving the image of a kept vertex and the second that of a passed one, so by (C8) they count under distinct edges at once as well, and both executions refuse a node with both. $\square$

**Theorem 3 (tables).** *Let (C1) to (C5) and (C10) hold, and let the three table plans compile.* A table plan keeps rows as graph get keeps nodes, and its pairs are the set of triples of a label and two rows that graph get of the table's graph gives, so the rows and pairs of the two views are equal by Theorem 1, and the two are defined together. The compilation of the plans requires that the table functor of each migration agrees with its edge map on every column. So a column of a kept row is carried to the column of the image of its edge, or dropped where that is $0$, and in sequence to the column of $\varphi_2 \varphi_1$. Where several columns of a row land on one, the last placed wins. In sequence, of two columns with the same middle column the one placed later by $m_1$ is carried on, and of two with different ones the one whose middle column is placed later by $m_2$; by (C10) it is in each case the one placed later at once. This order is total on the columns that land on one column, so among those present in a row the same one wins. $\square$

**Theorem 4 (units).** *Let $m \colon S \to T$ be structural in the scope of Theorems 1 to 3. Both composites of $m$ with an identity are defined and have the get of $m$.* Both composite vertex maps equal $m$, so the domain requirement on $m$ gives (C1).

With the identity of $S$ first, every vertex has an image after the first step. Thus there are no inner walks, and every live route is of the second kind. This gives (C2) to (C4) and (C9). Every middle edge is its own source edge, so each named $f$ has at most one last edge in $M_1(a,f)$ and (C7) and (C8) hold. Condition (C5) follows from the second resolver, and the first step places every column under its own name, giving (C10).

With the identity of $T$ second, every middle vertex and edge keeps its image. Thus every live route is of the first kind, all ends of inner walks are kept, and there are no killed labels. This gives (C2) to (C4), (C7), and (C9). The first resolver gives (C5). For (C8), every last piece starts at the source vertex $a$ and each middle label keeps its name. The edge map determines the middle label of a direct piece. For an inner walk from $a$, the last edge fixes the final vertex $b$, so the middle label is $\rho_1(m_1(a),m_1(b))$. The identity places columns under their existing names, giving (C10). Theorems 1 to 3 now give the get of each sequence, which equals the get of $m$. $\square$

**Commit paths.** The VCS functions `compose_path` and `compose_path_with_coherence` build a composite from the last migration toward the first. Suppose the path lies in the scope of the two-stage law. Write $m_i \colon S_{i-1} \to S_i$ for its original migrations and $b_i \colon S_{i-1} \to S_n$ for the accepted composite of the suffix starting at $i$. For $i=n$, $b_n=m_n$. For $i<n$, the two-stage law compares $b_i$ with $m_i$ followed by $b_{i+1}$. Both the comparison sequence and the original path begin with the same $m_i$, so after a successful first step they give exactly the same input to their respective suffixes. The induction hypothesis compares the two suffixes on that input. This establishes equal definedness and equality of views under the stated observation at $S_n$ by transitivity at that schema. The VCS functions propagate a typed error when composition of a suffix fails.

Tree equality at an intermediate schema may identify two orders that a later relabel distinguishes. The case `a_relabel_exposes_the_sibling_order_of_an_accepted_prefix` has two contractions followed by a relabel that makes both sibling arcs unnamed. The original sequence gives child ids $[4,3]$ and the accepted left fold gives $[3,4]$. The suffix construction refuses this path with `SiblingOrder`. The finite comparison of bracketings below covers triples for which both bracketings succeed.

**Theorem 5 (necessity).** *If one of (C1) to (C5) fails, no structural migration $n \colon S \to U$ has the get of the two steps in sequence on graphs.* Let $n$ have it. On a graph with one node at $v$, the sequence has a view with that node at $m_2 m_1(v)$, or none, so $n$ has the vertex map $m_2 m_1$. On a graph with one edge $e$ between kept vertices and no other, the sequence has the edge $\varphi_2 \varphi_1(e)$ or none, and realizes no pair, so $\varphi_n = \varphi$. Let $K_n$ and $\rho_n$ be the rest of $n$.

- (C1) A compiled migration with the vertex map $m_2 m_1$ keeps every vertex that has the name of an image, so the vertex map of $n$ is not $m_2 m_1$.
- (C2) Let $w$ be an inner walk from $p$ to $q$ with $\rho_1$ undefined at it, and $p$ or $q$ not kept. On the graph of $w$, a path with one node for each visit, get along $m_1$ is not defined. Its only node that can be kept is one end, so along $n$ no pair is realized, and get along $n$ is defined.
- (C3) If $w$ is a live route, the sequence on the graph of $w$ joins its ends or is not defined, by steps 4 and 5 of Theorem 1. So $n$ realizes the pair of its ends, and no edge of $w$ is in $K_n$; hence $K_n$ does not meet $L$. By the last case we may suppose (C2). Let $w$ be an inner walk from $p$ to $q$ with a killed label and its edges in $L$. Its first edge is on a live route and starts at $p$, which is not inner, so a live route reaches $p$, or $p$ is kept; likewise for $q$. Join these: there is a route $w'$ that is the beginning of a live route up to $p$, then $w$, then the end of a live route from $q$, all of whose edges are in $L$. It is dead. On the graph of $w'$ the sequence does not join its ends, and is defined: every inner walk of that graph is a piece of $w'$, whose label is defined, since it is a piece of a live route or $w$; and no pair of kept nodes is realized along $m_2$. But $w'$ has no edge in $K_n$, so $n$ realizes the pair of its ends, and its view joins them or is not defined.
- (C4) Let $w_1$ and $w_2$ be live routes of the two kinds from $a$ to $b$, with a label defined at one. Let $G$ be the graph of the two walks with their ends identified. If both labels are defined, the sequence joins the ends by two synthesized edges, and $n$ by one. If only one is, the sequence is defined on the graph of one of the walks and not on the graph of the other, whereas $n$ realizes the pair of ends on both, by the argument of (C3), and is defined on both or on neither.
- (C5) For pairs with the same images and live routes, $n$ realizes the pairs of their ends on the graphs of the routes, and joins them by $\rho_n$ at the images, or is not defined; the sequence joins them by $r$, or is not defined. So $r$ agrees on them. If $r$ is undefined, $\rho_n$ is, and $U$ does not have exactly one edge between the images. $\blacksquare$

*Coercions.* A step may replace the value of a node by the result of a term. The composite applies, at a kept vertex, the term of the one step that has one, or the second term with the first substituted for its input. Composition refuses a vertex with a term of the first step that is not kept, or that lies below a cut, since the first step refuses a value that has no literal and the composite would accept it (`CoercionBeforeDrop`); a vertex with no term for whose kinds $U$ registers a coercion, which compilation of the composite would apply (`InferredCoercion`); and a vertex with two terms unless the second reads its input and nothing else, evaluates it whatever the input is, and the first evaluates to a scalar or a list of scalars, which is the literal of the value it is written as (`CoercionNotComposable`). Under these conditions, and while no evaluation meets the evaluator's limits on steps and depth, the composite evaluates the second term on the value of the first, or refuses when one of them does. The last refusal is conservative, since a term outside the stated forms may be exact.

### Executable counterpart

- Law ID: `restrict.composition`
- Reference: `panproto_reference::restrict::get`
- Enumerator: triples of schemas over at most four vertices, with every set of edges of the two later schemas and every severed set of both migrations, crossed with every graph of at most three nodes and two or three edges and every tree of at most three or four nodes, in both orders of ids: 26,244 triples in which the first step drops a vertex, 26,244 in which the second does, and 39,366 in which each does
- Exhaustive differential test: `the_composite_is_the_sequence_when_the_first_migration_drops_a_vertex; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_composite_is_the_sequence_when_the_first_migration_drops_a_vertex)'`
- Exhaustive differential test: `the_composite_is_the_sequence_when_the_second_migration_drops_a_vertex; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_composite_is_the_sequence_when_the_second_migration_drops_a_vertex)'`
- Exhaustive differential test: `the_composite_is_the_sequence_when_each_migration_drops_a_vertex; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_composite_is_the_sequence_when_each_migration_drops_a_vertex)'`
- Exhaustive differential test: `a_refused_composite_is_the_get_of_no_migration; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=a_refused_composite_is_the_get_of_no_migration)'`
- Property differential test: `the_composite_is_the_sequence_on_random_triples; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_composite_is_the_sequence_on_random_triples)'`
- Property differential test: `the_identity_is_a_unit_and_composition_is_associative; command: cargo nextest run --locked -p panproto-mig --test composition_is_sequential_get --cargo-profile ci-test --profile ci --no-tests=fail -E 'test(=the_identity_is_a_unit_and_composition_is_associative)'`
- Evidence scope: the exhaustive triples use unnamed edges and vertex maps that keep names; the 40,000 random triples have up to seven vertices, with renamed and merged vertices, named, unnamed and parallel edges, resolvers, severed edges and columns, and 12 graphs, 12 trees and 8 tables each; the units are checked on 24,000 composites and associativity on 7,877 triples. The necessity test compares the sequence with every migration that has its vertex map, on every refused triple of the third carrier and of the first with four source edges, over the carrier's instances, the subgraphs of the source schema and the path trees of at most seven nodes; `SeveredContraction` and `SiblingOrder` are refused on fixed cases, which it compares in the same way. Predicates, transforms and expansions are refused and not in scope; fans are covered by fixed cases.
- File: `crates/panproto-mig/src/compose.rs`
- File: `crates/panproto-mig/src/compose_structure.rs`
- File: `crates/panproto-mig/src/compose_fans.rs`
