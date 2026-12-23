# Edits: proofs

These are the proofs for [Edits](https://panproto.dev/book/correctness/edits.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

An edit is useful only when its payload records enough of the old state to reject stale input, compose without consulting a state, and run backward. The laws on this page require this of graph, table, and tree edits. They also fix canonical edit bytes, replacement semantics, and the two whole-state squares that define edit translation through a lens.

The coverage scope of the edit algebra is a finite carrier fixed by its parameters. A schema has at most two vertices, drawn from `a` and `b`, and at most two edges of the one kind `e`, without names, which gives sixteen schemas. Over each schema the scope holds every graph of at most three nodes and two edges, every table of at most three rows and two foreign-key pairs, and every tree of at most three nodes, under every parent map and arc order. Node values, table cells in column `f` and tree fields `f` are absent, `0` or `1`, and every edge, pair and arc is labelled by the schema edge between the vertices of its endpoints. Ids are labelled, so no isomorphic copy is pruned.

A word has at most three edits, and each letter is drawn from an alphabet generated at the state its prefix reaches. Additions of nodes, rows and edges take two ids: the fresh id, one above the largest id present, and the floor, one above the largest id present at any earlier point of the word. The other letters name the state's own elements: deletions with their payloads, changes of a value to another value of the alphabet, foreign-key additions and removals, and for trees leaf deletions, anchor changes and parent changes, the root's included. A letter that refuses ends its word, and its typed refusal is the word's outcome. Thus a graph word ends at a node deletion with incident edges, a table word at the addition of a present pair, and a tree word at the deletion of the root or of an inner node, at any move of the root, or at a move under the node itself or a descendant. Deleting, contracting and moving the root are refused alike as root operations (`RootOperation`), since the root has no parent arc to remove or replace; a move of the root is refused as a root operation before any cycle check, even though every other node is its descendant. `coverage_scope_status` in the enumerator reports these parameters and reports the scope complete.

Over the sixteen schemas the scope holds 61,066 graphs, 32,038 tables and 3,156 trees. From them start 847,822,000 graph words, 403,354,180 table words and 65,871,966 tree words, the empty word of each state included. An independent count agrees with each enumeration: it runs on structures without values, since a value never decides which letters exist or apply, and multiplies by the three values of each node, row or tree node and by the arc orders of each tree. Three exhaustive differentials, run every day and before a release, walk every word and compare production with the reference after each letter. Each compares the letter's outcome, typed refusals included. For graphs and tables they also compare the composite delta of the word, its inverse, its canonical bytes and its application from the initial state; for trees they compare the lowering of the whole word as a sequence, the embedding it reaches, its application to the initial graph form and the word's canonical bytes. A fourth compares independence and merge on every ordered pair of letters at every initial graph, and applies both orders and the merge whenever both letters apply and are independent.

The smaller carriers named in some blocks below keep fixed alphabets and serve as witnesses for cases outside this scope: shapes, fields, positions and edge labels of graph deltas, table renames, fans and joins of trees, and the named projection carrier of edit translation. The statements themselves are not restricted to any carrier unless a law says so.

<a id="P-restrict-and-contraction-11"></a>

## Successful tree edit translations reach the whole-state result

Used at [Translation reaches the right state](https://panproto.dev/book/correctness/edits.html#L-restrict-and-contraction-11).

### Statement

Let $s$ be the tracked source tree and $v=\mathrm{get}(s).\mathrm{view}$. The tracked complement $c$ has the non-floor coordinates of that get and a historical floor $H$ at least as large as its fresh floor. Initialization establishes this invariant, and successful raw calls preserve it. Write $e\cdot s$ for applying an edit word. A successful raw `get_edit` returns a word $e'$ such that $e'\cdot v=\mathrm{get}(e\cdot s).\mathrm{view}$. A successful raw `put_edit` returns a word $e'$ such that $e'\cdot s=\mathrm{put}(e\cdot v,c)$ and $\mathrm{get}(e'\cdot s).\mathrm{view}=e\cdot v$. Each successful call records the resulting source and refreshes its residue from whole-state get. These are endpoint equations; they do not identify distinct edit histories. In particular, translation is not strictly compositional in general: translating a word whole and translating its steps in order may return different deltas that reach the same endpoint, as step 6 of the proof shows.

The comparisons keep the root, schema root, all node metadata and values, the complete arc sequence, and the complete fan sequence. Cached parent and child maps are derived from arcs. The complement's allocation floor is at least its former floor and every floor reached by an intermediate primitive. Thus cancellation and undo can restore the source, view, and residue while retaining a higher historical floor.

Strict composition, input-support minimality, and translation of source undo have a narrower production certificate: the finite identity/static-projection leaf carrier defined below. On that carrier, lowering a translated whole word yields exactly the composite of the lowered translations of its primitives; both executions produce equal threaded complements. The leaf change agrees with the independent canonical leaf oracle, touches only input ids, and replaces a leaf only when the input replaces it. Source undo restores the original view and residue; it does not lower the historical allocation floor. Identity words translate to identity words. Delete followed by add remains replacement, including equal payloads, as [L-edits-7](#P-edits-7) requires.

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
6. This finite certificate does not extend to general strict composition. With a value-dependent predicate, a retained node can become hidden and then retained again while two source attribute updates compose to identity. The sequential view edits delete and add the node, hence compose to replacement. Direct translation of source identity yields identity. Both routes reach the same view, but replacement semantics distinguishes their deltas. The conditional-survival boundary tests preserve this distinction. Incidence closure in [L-edits-8](#P-edits-8) supplies the general graph translation square; it does not repair this composition obstruction.

### Tests

- Differential test: `tree_edit_lens_get_functoriality_replacement_and_minimality_match_the_reference` in `panproto-lens::reference_tree_edit_lens`
- Differential test: `tree_edit_lens_put_functoriality_minimality_and_source_undo_match_the_reference` in `panproto-lens::reference_tree_edit_lens`
- Differential test: `tree_edit_lens_state_reading_lowering_has_the_same_typed_refusals` in `panproto-lens::reference_tree_edit_lens`
- Differential test: `tree_edit_lens_late_sequence_refusal_is_atomic_for_reference_and_production` in `panproto-lens::reference_tree_edit_lens`
- Production test: `edit_lens::tests::raw_get_refuses_an_omitted_computed_output_atomically` in `panproto-lens`
- Production test: `edit_lens::tests::raw_put_refuses_an_uninverted_output_atomically` in `panproto-lens`
- Production test: `edit_lens::tests::raw_guard_preserves_identity_projection_replacements_and_allocation_floor` in `panproto-lens`
- Production test: `edit_lens::tests::graph_edit_guard_refuses_metadata_drift_in_the_supplied_view` in `panproto-lens`
- Production test: `edit_lens::tests::strict_guard_comparison_keeps_global_arc_and_fan_order` in `panproto-lens`
- Production test: `edit_lens::tests::raw_nonidentity_edits_require_initialization` in `panproto-lens`
- Production test: `conditional_survival_loop_exposes_strict_functoriality_obstruction` in `panproto-lens::reference_tree_edit_lens`
- Production test: `field_removal_recovers_a_shadowed_rename_destination` in `panproto-lens::reference_tree_edit_lens`
- Production test: `edit_laws::tests::edit_law_checkers_require_the_matching_initialized_source` in `panproto-lens`
- Production test: `edit_laws::tests::retained_complement_comparison_checks_floor_metadata_and_bookkeeping` in `panproto-lens`
- Differential test: `randomized_leaf_edit_lens_differential` in `panproto-lens::reference_tree_edit_lens`
- Production test: `visible_first_leaf_replacement_is_an_atomic_endpoint_refusal` in `panproto-lens::reference_tree_edit_lens`
- Production test: `field_edit_translation_uses_only_the_edited_nodes_anchor` in `panproto-lens::reference_tree_edit_lens`
- Production test: `edits::contracted_same_parent_move_refuses_order_drift_atomically` in `panproto-lens::tree_lenses_through_contraction`
- Production test: `edits::kept_insertion_before_contracted_arcs_refuses_order_drift_atomically` in `panproto-lens::tree_lenses_through_contraction`

<a id="P-edits-1"></a>

## Graph deltas apply atomically and merge exactly when independent

Used at [Graph deltas apply atomically and merge exactly when independent](https://panproto.dev/book/correctness/edits.html#L-edits-1).

### Statement

For a normalized graph delta $d$ and graph $G$, `apply(d, G)` validates deletion payloads, old attribute values, dangling edges, added ids, added endpoints and the resulting fan domain. Success yields the graph specified by its structural and attribute actions. Failure returns the first typed refusal and leaves $G$ unchanged.

For two deltas based at one graph, `independence` returns the ordered set of their `DeleteDelete`, `DeleteUse`, `UpdateUpdate`, `AddAdd`, `AnchorUse`, and `FanUse` conflicts. `merge` is defined exactly when that set is empty and then returns the normalized union. Whenever both deltas apply and are independent, and at most one of them relabels an edge to or from a reserved kind, applying them in either order and applying their merge give identical graphs.

### Outside the domain

An ill-sorted payload or attribute value is refused as a type mismatch. A stale or absent deletion is refused by the corresponding node or edge error; a stale attribute is refused by its attribute-specific error. Incomplete incident-edge deletion yields `DanglingEdges`. Reused added ids yield `DuplicateNodeId` or `DuplicateEdge`, absent endpoints yield `MissingEndpoint`, and a malformed result yields `MalformedFan`. A nonempty conflict set makes `merge` return its first conflict.

The last claim of the statement excludes two deltas that both relabel an edge to or from a reserved kind. The reference's `independence` compares such a relabelling with the other delta's added and deleted edges and shape changes, and it does not compare two such relabellings with each other. Let fan node 0 have a `hyper_parent` edge to node 1, a `hyper_label` edge named `x` to node 2 and one named `y` to node 3. Let one delta rename `x` to `z` and the other rename `y` to `z`. Both apply, and the reference reports no conflict, while the result of both has two edges named `z` and is refused with `MalformedFan`. Production's `independence` pairs every two such relabellings and reports `FanUse`, so for production's conflict set the exclusion follows from independence. No test covers a pair of this kind, so this comparison of the two functions rests on their source.

### Definitions used

A *normalized graph delta* has no equal old and new attribute values and no attribute entry owned by an element the same delta deletes or adds. A node or edge id in both structural parts is a replacement. The *reserved kinds* are `hyper_parent` and `hyper_label`, the kinds of the edges of a fan. A relabelling is *to or from a reserved kind* when its old or its new label has one, so a new name on a `hyper_label` edge counts. Two graph results are *identical* when all node ids, edge ids, payloads, labels, and positions agree.

### Proof

1. The checker traverses the ordered deletion, addition, and attribute maps without mutating the input. Each early return thus has the stated variant and preserves the graph.
2. The dangling check compares every edge incident to each deleted node with the deletion set. Passing it makes the subsequent structural deletion closed under incidence.
3. Added-id and endpoint checks use the node and id sets after the specified deletions and additions, without changing $G$. Thus the subsequent deletions free replacement ids and every added edge has its required endpoints.
4. Attribute changes belong only to kept elements by normal form. Their old values were checked before mutation, which makes each write defined. Production removes edges and nodes, inserts nodes and edges, then writes kept attributes. If the resulting fan domain is invalid, it applies the inverted actions without repeating the fan check. Each inverse action reads the payload or attribute established by its forward action and restores the recorded predecessor. This restores the original nodes, edges, labels, positions, incidence indexes and allocation floor, so a fan refusal also leaves the caller's graph unchanged. On success the mutation phases give the specified output.
5. `independence` enumerates every shared structural or attribute footprint, both delete-use directions, anchor-sensitive edge use, and the fan-domain interactions other than two relabellings to or from a reserved kind. An empty list thus means that neither application invalidates the other's checked reads: deletion payloads, old attribute values, incident-edge deletion, free added ids and present endpoints.
6. The result checks also survive the merge. Ids and endpoints follow from step 5, since an `AddAdd` or `DeleteUse` conflict would otherwise be reported. For the fan domain, `violations_at(G, n)` reads only whether $n$ has the fan shape and the kinds and names of the edges incident to $n$, so it is local to $n$. If one delta deletes, adds or replaces $n$, independence leaves the other without a change at $n$. If only one delta changes the local view, the merged result has the same view at $n$ as that delta's result, which is in the fan domain. Suppose then that both change it and that $n$ is kept. Call a change at $n$ *strong* when it changes $n$ between plain and fan, adds or deletes a reserved-kind edge leaving $n$, or relabels an edge leaving $n$ to or from a reserved kind.
   - If neither delta makes a strong change, the shape of $n$ and its reserved out-edges are those of $G$ and of both single results. Every edge incident to $n$ in the merged result occurs with the same label in at least one single result. An edge that a fan node may not carry, or a reserved edge leaving a plain node, would thus already be a violation in that single result.
   - If one delta $A$ makes a strong change, the other delta $B$ has only relabellings of edges incident to $n$ between ordinary kinds. Independence excludes an added or deleted edge at $n$ and a shape change in $B$, whatever the strong change of $A$ is. A relabelling in $B$ to or from a reserved kind is excluded by independence when the strong change of $A$ is an added or deleted edge or a shape change, and by the hypothesis on relabellings when it is itself such a relabelling. An edge that $B$ relabels is present and ordinary in both single results, so $n$ is plain in both, since a fan node carries no ordinary edge. $B$ does not change the shape of $n$, so $n$ is plain in $G$ too, and the strong change of $A$ concerns a reserved edge leaving $n$. That edge leaves the plain node $n$ in the result of $A$ when $A$ adds it or relabels it to a reserved kind, and in the result of $B$ when $A$ deletes it or relabels it to an ordinary kind. Either single result would lie outside the fan domain, so this case does not arise.

   Thus the merged result is in the fan domain whenever both single results are.
7. On an independent pair the two maps have disjoint incompatible entries. Their normalized union has the same per-element action as either application order, so both composites and `merge` produce the same graph.

### Tests

- Differential test: `apply_matches_reference_on_every_graph_and_atomic_delta` in `panproto-inst::reference_edits`
- Differential test: `independence_and_merge_match_reference_on_every_atomic_pair` in `panproto-inst::reference_edits`
- Differential test: `independent_deltas_commute_and_merge_on_every_carrier_graph` in `panproto-inst::reference_edits`
- Differential test: `randomized_graph_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `graph_edit_algebra_matches_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-2"></a>

## Inversion and the table delta algebra preserve both legs

Used at [Inversion and the table delta algebra preserve both legs](https://panproto.dev/book/correctness/edits.html#L-edits-2).

### Statement

Inverting a normalized delta exchanges its deleted and added elements and exchanges every attribute's old and new values. Inversion is involutive. Graph and table deltas share this construction; table rows are elements with complete table-and-cell payloads, relation pairs are payload-free elements, and cells and table names are attributes.

For tables, `compose_table(a, b)` is the net compare-and-set delta of applying $a$ and then $b$, whenever their intermediate payloads agree. For well-formed tables $A$ and $B$, `diff_table(A, B)` is normalized, applies to $A$ with result $B$, and is the identity exactly when the table states are equal.

### Outside the domain

Inversion is total on normalized deltas. Table composition returns the first `Mismatch` in element or attribute order when the second delta does not read the state written by the first. Applying an inverted delta may still refuse when it is presented to a state other than the original delta's result.

The `diff_table` claim excludes tables that are not well formed. Applying a table delta checks the endpoints of every resulting pair, not only the touched ones, so on a table whose pair leaves its edge's tables even the identity is refused. For instance, with one row `0` in table `a` and the pair `(a -e-> b, 0, 0)`, `diff_table` of the table with itself is the identity and applying it returns `MissingRowEndpoint` for row `0`.

### Definitions used

The two *legs* of a delta are its deleted and added structural parts. An attribute change is the ordered pair $(o,n)$ of its required old value and written new value. Table equality includes row ids, table names, cells, and relation pairs. A table is *well formed* when the source row of every pair lies in the edge's source table and the target row in its target table; production tables are well formed by construction.

### Proof

1. Exchanging the two structural maps twice restores both maps. Exchanging every ordered attribute pair twice restores each pair, proving involution.
2. Each table row, pair, cell, and table name is represented by the same generic element-or-attribute cases as a graph delta. Thus the generic inversion and composition arguments apply without an additional case.
3. Composition compares the first delta's written intermediate payload with the second delta's required payload. Equality selects the unique net action in the case table; inequality returns the owning element or attribute.
4. `diff_table` walks the union of row ids and relation pairs. Missing items become deletions or additions, and unequal kept fields become attributes. Every deletion and old value is read from $A$, so the checks on $A$ pass; a row of $A$ absent from $B$ has all its pairs absent from $B$, since $B$ is well formed, so those pairs are deleted with it. Applying those disjoint changes yields $B$, whose pairs pass the endpoint check because $B$ is well formed.
5. Equal inputs emit no structural or attribute change. Conversely, identity output means every compared row, cell, table name, and pair agreed, so the inputs were equal.

### Tests

- Differential test: `algebra_matches_reference_on_the_exact_atomic_word_carrier` in `panproto-inst::reference_edits`
- Differential test: `table_apply_and_algebra_match_the_exact_release_carrier` in `panproto-inst::reference_edits`
- Differential test: `diff_table_applies_and_detects_equality_on_every_well_formed_carrier_pair` in `panproto-inst::reference_edits`
- Differential test: `randomized_graph_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `randomized_table_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `table_edits_match_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-3"></a>

## Composition and tree lowering compute one normalized delta

Used at [Composition and tree lowering compute one normalized delta](https://panproto.dev/book/correctness/edits.html#L-edits-3).

### Statement

`compose(a, b)` computes the net normalized graph delta of $a$ followed by $b$. Identity is a two-sided unit, composition agrees across both bracketings whenever both bracketings are defined, and inversion reverses composition order.

For a valid tree $T$ with durable embedding $E$, `graph_delta_from_tree_edit(T, E, e)` lowers one tree edit $e$ to that same algebra. Each step lowers to the change of the embedded graph it makes, with a node id that passes between a fan node and a tree node read as a replacement, and a sequence is lowered step by step and composed left to right into one net delta. Applying the result to the embedded graph gives the graph of applying $e$ to $T$ under the updated embedding. The net delta need not be the graph differ of the two states: deleting a node and inserting a node under its id lowers to a replacement of that node.

### Outside the domain

Graph composition returns `Mismatch` when adjacent element payloads or attribute values disagree, when two additions compete, or when another case has no net action. Tree lowering returns its first typed tree, embedding, or id-allocation refusal and leaves the caller's embedding unchanged. The checked `u32` embedding may return `IdsExhausted`; the unbounded law has no finite-id refusal.

### Definitions used

The *per-element action* is one of none, deletion, addition, replacement, or a finite ordered map of attribute changes. A *durable embedding* records the graph edge of every tree arc and the graph nodes and edges of every fan, together with monotone allocation floors. Two bracketings are *both defined* when `compose(compose(a, b), c)` and `compose(a, compose(b, c))` both return a delta.

### Proof

1. The composition implementation collects every element touched by either input and applies the complete action table independently at each element.
2. Every successful table entry has the same observable effect as executing its row action and then its column action. Combining the entries thus gives the net sequential effect.
3. The none row and column prove both unit laws. Inversion maps `Del(p)` to `Add(p)`, `Repl(p,q)` to `Repl(q,p)` and `Attr(k: o -> n)` to `Attr(k: n -> o)`, and each defined entry of the table at $(a,b)$ is, after inversion, the defined entry at $(b^{-1},a^{-1})$; thus inversion reverses composition order. Associativity needs an argument about the actions themselves, since equal effects on states do not give equal deltas: `Repl(p,p)` and none leave the same state. Read each action on one element as a relation between the state before and the state after. A state is either absent, written $\bot$, or a payload, and a pair of payloads is marked *kept* when the element is the same occurrence and *new* when it is a replacement.

   | Action | Relation |
   |---|---|
   | none | $(s,s)$ kept, for every state $s$ |
   | `Del(p)` | $(p,\bot)$ |
   | `Add(q)` | $(\bot,q)$ |
   | `Repl(p,q)` | $(p,q)$ new |
   | `Attr(m)` | $(r,r')$ kept, where $r$ holds the old value of $m$ at each key of $m$, and $r'$ is $r$ with the new values written there |

   In a composite of relations, a pair of payloads is kept exactly when both factors keep it. Inspection of the table entries gives two facts. First, an entry is defined exactly when the composite of the relations of its two actions is nonempty, and its own relation then contains that composite. Second, one pair of a relation determines the normalized action: $(p,\bot)$ gives `Del(p)`, $(\bot,q)$ gives `Add(q)`, a new pair $(p,q)$ gives `Repl(p,q)`, a kept pair of payloads gives the attribute changes at the keys where they differ, and $(\bot,\bot)$ gives none.

   Let both bracketings of $a$, $b$, $c$ be defined at an element. The relational composite of the three actions is then nonempty. If $b$ is a deletion, an addition or a replacement, its relation is a single pair, and the definedness of $ab$ and $bc$ matches that pair on both sides. If $b$ is none, the definedness of $(ab)c$ matches $a$ with $c$. If $b$ is an attribute change and $a$ is an addition or a replacement, the relation of $ab$ is a single pair, equal to the composite of $a$ and $b$, and $(ab)c$ matches it with $c$; the case where $c$ is a deletion or a replacement is symmetric. If all three are attribute changes or none, the three entries $ab$, $bc$ and $(ab)c$ match the values at every key. Each bracketing's relation contains the composite, so the two relations share a pair, and that pair determines both actions. The two bracketings are thus equal.

   One bracketing may be defined without the other. For `Add(q)`, `Del(q)`, `Del(p)` with $p\ne q$, the entry $ab$ is none and $(ab)c$ is `Del(p)`, while $bc$ is a mismatch. The test asserts the unit laws, regularity, the reversal and agreement of both defined bracketings on every atomic pair and triple of the carrier, in the reference and in production.
4. Tree lowering applies the whole edit to a clone of the embedding first and commits the clone only after all checks succeed. Refusal is thus atomic.
5. Each step lowers to the differ of the embedded graphs before and after it, except at an id whose node changes between a fan node and a tree node. Such an id arises only when a step gives a tree node the id of a fan node, which relocates the fan node to a fresh id; the step deletes the fan node and adds the tree node under that id, which is a replacement. Fresh graph ids are drawn from the cloned floors in edit order.
6. Each step delta applies to the state the earlier steps reach, so their left-to-right composite is defined at every element, and by step 2 applying it gives the final embedded graph. The composite is not in general the differ of the initial and final graphs: a node deleted by one step and inserted by a later one is a replacement in the composite, while the differ would report at most attribute changes. The composite is read off the two end graphs: by the case table of step 1, an id both graphs hold composes to a replacement exactly when some step leaves it out or moves it between a fan node and a tree node, to the differ's attribute changes otherwise, and an id one graph holds to its deletion or addition. Edge ids are drawn from a monotone floor and never reused, so no edge is such an id. The reference thus never builds an intermediate graph, and an id a step allocates beyond `u32` and a later step removes does not prevent the lowering.

### Tests

- Differential test: `algebra_matches_reference_on_the_exact_atomic_word_carrier` in `panproto-inst::reference_edits`
- Differential test: `tree_lowering_and_application_match_reference_for_every_primitive` in `panproto-inst::reference_edits`
- Differential test: `unit_associativity_and_anti_homomorphism_hold_on_every_atomic_triple` in `panproto-inst::reference_edits`
- Differential test: `randomized_graph_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `randomized_tree_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `tree_edits_and_lowering_match_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-4"></a>

## Canonical edit bytes encode normalized parts in one order

Used at [Canonical edit bytes encode normalized parts in one order](https://panproto.dev/book/correctness/edits.html#L-edits-4).

### Statement

Canonical graph-delta bytes begin with the five part counts, followed by deleted nodes, deleted edges, added nodes, added edges, and attribute changes. Canonical table-delta bytes analogously carry six counts and then deleted rows, added rows, deleted pairs, added pairs, cells, and table-name changes. Every map and set uses ascending key order.

On well-filed tree edits that are applicable to their paired release trees, canonical tree-edit bytes contain the flattened sequence after nested sequences are spliced and identities removed. Each remaining primitive has one fixed tag and field order. A primitive and a singleton sequence containing it thus have identical bytes.

### Outside the domain

The graph and table claims range over normalized, well-sorted deltas. The tree claim ranges over edits whose inserted child node carries `child_id`, whose produced join node carries `primary`, and whose sequence is applicable to the paired tree. The independent reference writer returns `None` when one of these filing conditions fails; that option is the reference domain check. The production writer has an infallible streaming interface, so a misfiled input such as `InsertNode { child_id: 1, node.id: 2 }` is outside the law rather than a second canonical encoding.

### Definitions used

A *canonical part order* is the field order stated above, followed by the derived order of each part's keys. Tree *sequence normal form* is the ordered list of nonidentity primitives obtained by recursively flattening every sequence.

### Proof

1. Each writer separates the normalized representation into the stated typed parts. On the law's domain, the five or six part counts account for every source entry.
2. Ordered maps and sets supply ascending records without a second ordering choice. Fixed part order and fixed primitive tags determine the surrounding byte layout.
3. On the stated domain, values and nodes delegate to the canonical value and node writers, which fixes their nested byte layout compositionally.
4. Recursive flattening preserves primitive order and removes only identities. Writing the resulting length followed by each primitive proves equality of a primitive with its singleton sequence and of differently nested sequences with the same flattened list.
5. The independent reference writers spell each count, tag, and field directly. Byte equality on every enumerated edit thus compares the layout itself, rather than two calls to one production serializer.

### Tests

- Differential test: `e3a_graph_delta_bytes_match_reference_on_every_atomic_delta` in `panproto-inst::reference_edits`
- Differential test: `e3a_table_delta_bytes_match_reference_on_every_atomic_delta` in `panproto-inst::reference_edits`
- Differential test: `e3a_tree_edit_bytes_match_reference_for_every_primitive_and_sequence` in `panproto-inst::reference_edits`
- Differential test: `randomized_graph_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `randomized_table_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `randomized_tree_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `graph_edit_algebra_matches_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-5"></a>

## Table edits are checked compare-and-set deltas

Used at [Table edits are checked compare-and-set deltas](https://panproto.dev/book/correctness/edits.html#L-edits-5).

### Statement

Applying a table delta checks complete deleted row payloads and relation pairs, the old values of every changed cell and table name, complete incidence for each deleted row, free added row ids, and existing endpoints for every resulting pair. Success deletes pairs and rows, inserts rows, changes table membership and cells, then inserts pairs.

A surface table edit lowers, without reading a state, to this canonical compare-and-set form: `InsertRow` adds the row, `DeleteRow` deletes the row with its stated payload and every listed pair, `UpdateCell` and `MoveRow` are a cell and a table-name change, `AddForeignKey` and `RemoveForeignKey` add and delete one pair, `Delta` is itself, and `Batch` is the left-to-right composite of its steps. A single surface step first checks the state it names and then applies its lowering. Whenever an edit $e$ applies to a table $T$ with result $T'$, applying the inverse of its lowering to $T'$ gives $T$, and applying the production inverse edit to $T'$ gives $T$.

### Outside the domain

Applying a delta refuses as follows. The first absent row or pair yields `RowNotFound` or `ForeignKeyNotFound`. Payload disagreement yields `StaleTable` or `StaleCell`, and an undeleted incident pair yields `DanglingForeignKeys`. Reused additions yield `DuplicateRow` or `DuplicateForeignKey`, and a relation pair whose source or target has the wrong row table yields `MissingRowEndpoint`.

The surface checks of a single step refuse before its delta is applied. An inserted id already present yields `DuplicateRow`. A deleted, updated or moved row that is absent yields `RowNotFound`, and one in another table yields `StaleTable`. A deleted row whose cells differ yields `StaleCell` at the least differing column, and one whose listed pairs are not exactly its incident pairs in ascending order yields `StaleIncidence`; this is the only source of `StaleIncidence`, which delta application never returns. An updated cell with another old value yields `StaleCell`. A row moved to another table while it has an incident pair yields `MissingRowEndpoint`. An added pair already present yields `DuplicateForeignKey`, and one whose row is outside the edge's table yields `MissingRowEndpoint`, source first. A removed pair that is absent yields `ForeignKeyNotFound`. Batch lowering returns the first `Mismatch` when its steps do not compose. Every refusal leaves the input table unchanged.

### Definitions used

A row payload is its table name together with its complete cell map. A relation pair is the tuple of schema edge, source row id, and target row id. A table delta is *compare-and-set* because every deletion and attribute update records the value it requires before writing.

### Proof

1. `TableDelta::check` reads the original table and computes final endpoint membership through `table_after`, incorporating row deletion, insertion and table changes without mutating the instance.
2. Complete row payload comparison distinguishes table-name and cell staleness. The check also rejects stale pairs, incomplete incident-pair deletion and reused identities. The surface check separately compares the stated incidence and returns `StaleIncidence` when it differs.
3. Every added pair and every retained pair incident to a moved row is checked against final table membership. A row that changes tables can retain no incident pair, since that pair names its original endpoint table.
4. Deletion frees replacement identities before insertion. Row insertion cannot collide, moving a row cannot encounter a retained incident pair, kept-cell updates still name their checked rows, and each pair insertion has present endpoints in the required tables and an unused identity.
5. Thus every possible typed refusal precedes mutation. The implementation deletes pairs and rows, inserts rows, changes table membership and cells, then inserts pairs. These phases implement the delta, and every refusal leaves the original table unchanged.
6. Each surface variant writes its whole compare-and-set payload into its lowering: `DeleteRow` records the row's table, every cell and every listed pair, `UpdateCell` and `MoveRow` record the old value, and the pair edits record the pair. Inversion exchanges the legs and the old and new values (L-edits-2), so the inverse adds back the deleted row with its cells and pairs and restores every old value. When the lowering $d$ applies to $T$, the inverse reads exactly what $d$ wrote, its deletions remove only what $d$ added, and the rows it re-adds carry the pairs it re-adds, so it applies to $T'$ and yields $T$. A `Batch` lowers to a composite, whose inverse is the reversed composite of the inverses (L-edits-3), and the same argument applies to that net delta.

### Tests

- Differential test: `table_apply_and_algebra_match_the_exact_release_carrier` in `panproto-inst::reference_edits`
- Differential test: `surface_table_edits_lower_check_and_invert_like_the_reference` in `panproto-inst::reference_edits`
- Differential test: `randomized_table_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `table_edits_match_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-6"></a>

## Joining tree features reparents every surviving child

Used at [Joining tree features reparents every surviving child](https://panproto.dev/book/correctness/edits.html#L-edits-6).

### Statement

For `JoinFeatures { primary, joined, produce }`, `produce.id` must equal `primary`. The operation removes every joined node and its incoming arc, replaces the primary payload by `produce`, and appends each joined node's children to the primary in joined-node order and then original child-arc order. Each reparented edge keeps its kind and name and changes its source anchor to the produced primary anchor. Every fan whose parent or member is a joined node is removed; other fans, including fans naming a reparented child or the primary, are kept in order. Stale parent-map entries are removed.

Tree application and graph lowering agree: applying the tree edit and embedding the result yields the same graph as lowering the edit to a graph delta and applying that delta to the original embedded graph.

### Outside the domain

A missing primary or joined node, a repeated joined id, a joined id equal to the primary, a joined id equal to the root, a joined node that is an ancestor of the primary, a produced node with the wrong id, a malformed embedding, or an exhausted allocation floor returns its corresponding typed tree-edit refusal. Both implementations name the refusals alike: a missing node is `NodeNotFound`, a joined id equal to the primary or repeated is `InvalidJoin` naming that id, a produced node with the wrong id is `MisfiledNode` with the expected and actual ids, and a joined root is `RootOperation` naming the root, as deleting, contracting or moving the root is. The reference names a joined ancestor `Cycle`, and production returns `CycleDetected` with the same node and primary. The tree and embedding remain unchanged.

### Definitions used

The *incoming arc* of a nonroot tree node is its unique parent arc. *Joined-node order* is the stored order of the `joined` vector; *child-arc order* is the order in the tree's arc sequence. Reparenting preserves that nested order.

### Proof

1. Preflight validates the primary, the produced id, each joined id (present, not the primary, not repeated, not the root, not an ancestor of the primary) and the embedding before modifying cloned state. Excluding the root and the ancestors of the primary keeps the result a tree: no joined node lies on the primary's root path, so reparenting under the primary closes no cycle.
2. For each joined node, the algorithm records its outgoing arcs in their stored order, removes its incoming arc and node, and deletes its parent-map entry.
3. Recorded child arcs are appended under the primary by the two stated iteration orders. Updating each edge's source anchor makes the label coherent with `produce`.
4. A fan naming a joined node would name an absent node, so it is removed with its fan node and fan edges; every other fan names only surviving nodes and is kept, its embedding entry unchanged.
5. The graph lowering performs the same deletions, removes the same fan nodes and edges, emits the same replacement attributes on the primary (with the fan label changes a new anchor implies for fan edges into the primary), and allocates one new edge per reparented child in that order.
6. The updated embedding records those allocated ids. Thus embedding the tree result and applying the graph delta produce identical nodes, edge payloads, and allocation floors.

### Tests

- Differential test: `tree_lowering_and_application_match_reference_for_every_primitive` in `panproto-inst::reference_edits`
- Differential test: `tree_join_refusals_match_reference_and_leave_tree_and_embedding_unchanged` in `panproto-inst::reference_edits`
- Differential test: `randomized_tree_edit_algebra_differential` in `panproto-inst::reference_edits`

<a id="P-edits-7"></a>

## Delete followed by add is replacement, even for equal payloads

Used at [Delete followed by add is replacement, even for equal payloads](https://panproto.dev/book/correctness/edits.html#L-edits-7).

### Statement

Composing deletion of element $x$ with a later addition under the same id yields a replacement containing both payloads. This remains a replacement when the payloads are equal. It is not normalized to the identity, its inverse is again the corresponding replacement, and applying it removes the predecessor's incident residue before installing the successor.

### Outside the domain

The composition is defined for every well-sorted deletion followed by every well-sorted addition under the same element id. Applying the replacement may refuse if the recorded predecessor is stale, its required incident deletions are incomplete, the successor has missing endpoints, or the result violates the fan domain.

### Definitions used

A *replacement* is one id present in both the deleted and added structural maps. Equal payloads do not identify the two occurrences: the left occurrence names the old element and the right occurrence names its successor.

### Proof

1. The `Del(p)` then `Add(q)` entry of the composition table is `Repl(p,q)` without an equality side condition.
2. Normalization removes attributes owned by a structural change but retains every id in both structural maps. It thus retains `Repl(p,p)`.
3. Inversion exchanges the maps, turning `Repl(p,q)` into `Repl(q,p)`; equal payloads make that replacement self-inverse without making it identity.
4. Application deletes the old element before adding the new one. The dangling check is made against the predecessor, so residue attached to that occurrence does not transfer merely because the payload compares equal.

### Tests

- Differential test: `decision_9_delete_then_add_is_replacement_even_for_equal_payloads` in `panproto-inst::reference_edits`
- Differential test: `randomized_graph_edit_algebra_differential` in `panproto-inst::reference_edits`
- Differential test: `graph_edit_algebra_matches_reference_on_every_word_of_the_coverage_scope` in `panproto-inst::reference_edits`

<a id="P-edits-8"></a>

## Edit translation preserves endpoints and closes replacements under incidence

Used at [Edit translation preserves endpoints and closes replacements under incidence](https://panproto.dev/book/correctness/edits.html#L-edits-8).

### Statement

Let a lens map source graph $S$ to view $V$ and complement $C$. Define *incidence-closed replacement differ* $\mathrm{IC}(A,B,d)$ by starting with `diff(A,B)`, keeping every replacement of $d$ whose id is present in both endpoints, and closing node deletions and additions under the incident edges of $A$ and $B$, respectively. All structural payloads come from those endpoints. No intermediate state enters this closure.

For an applicable source delta $d$, the reference `get_edit` returns $\mathrm{IC}(V,V',d)$, where $V'=\mathrm{get}(d\cdot S).\mathrm{view}$, and the complement of that get. For an applicable view delta $e$, reference `put_edit` returns $\mathrm{IC}(S,S',e)$, where $S'=\mathrm{put}(S,e\cdot V,C).\mathrm{source}$, and the complement returned by that put oracle. Applying either returned delta gives its stated endpoint. Production `get_graph_edit` uses the same construction in its supplied view edge-id namespace, checks agreement with whole-state tree get, and commits only after every check succeeds.

On the named projection carrier, raw tree translations lowered under durable embeddings agree with the reference equations. General successful raw tree calls satisfy the endpoint equations of [L-restrict-and-contraction-11](#P-restrict-and-contraction-11), retaining their translated words rather than replacing them by a state diff. Their complement is recomputed by whole-state get with its historical allocation floor retained.

The closure adds no support beyond the endpoint differ, the surviving input replacement seeds, and edges incident to structurally changed nodes in either endpoint. It is the least added incidence required after those seeds are fixed.

### Outside the domain

The reference requires valid endpoint graphs. If the incoming delta does not apply, it returns `EditTranslationError::Apply` with the exact graph refusal; a whole-state refusal returns `EditTranslationError::Lens` with that refusal. Production may additionally refuse an incoherent embedding, a delta outside the tree image, or failure of its strict tree endpoint comparison. Raw tree guards and their atomic refusals are specified by [L-restrict-and-contraction-11](#P-restrict-and-contraction-11).

### Definitions used

`diff(A,B)` is the normalized id-keyed graph delta taking $A$ to $B$ without equal-payload replacements. A replacement has its id in both structural maps. To compute $\mathrm{IC}$, first add surviving input replacement seeds with payloads from $A$ and $B$. For each edge of $A$ incident to a deleted node, insert its deletion and, if its id also occurs in $B$, its addition. For each edge of $B$ incident to an added node, insert its addition and, if its id also occurs in $A$, its deletion. Remove attributes owned by structural changes and normalize. A translation square commutes when applying the translated edit after the state operation gives the same endpoint as editing first and then performing the state operation.

### Proof

1. The differ gives the required endpoint changes. Adding a replacement seed changes occurrence identity while retaining its endpoint payloads. Each edge incident to a deleted node in $A$ is now explicitly deleted, so the dangling check succeeds. Each edge incident to an added node in $B$ is explicitly added; if it formerly existed, its old occurrence is deleted first. Every inserted edge uses its payload and endpoints from the valid graph $B$.
2. No unchanged edge outside this incidence is added by the closure. Each added deletion is forced by deleting its incident node or by replacing that same edge; each added insertion restores an edge required by $B$ after that deletion or creates an edge incident to a newly added node. Thus, relative to the fixed differ and replacement seeds, removing one of these extra entries would leave a dangling predecessor, a missing successor edge, or an occupied id. Adding edges does not create new node changes, so the two endpoint scans complete the closure.
3. Attributes owned by a structural entry are absorbed into its endpoint payload. Every remaining attribute changes the corresponding old value in $A$ to its value in $B$. After deleting the recorded predecessors and installing their successors, all node and edge payloads equal $B$; the final fan check succeeds because $B$ is valid. This proves that $\mathrm{IC}(A,B,d)$ applies to $A$ with result $B$.
4. Replacement seeds implement the occurrence identity policy of [L-edits-7](#P-edits-7). A state differ cannot recover an equal-payload replacement. Preserving such a seed is a stated translation policy, not a consequence of an unrestricted functoriality theorem. For identity input and equal endpoints, the differ and seeds are empty, so the closure is identity. This yields identity translation when the underlying state operations obey their identity round trips.
5. The reference translators compute their stated endpoints and call this closure; Step 3 gives both squares, and their returned complements belong to the corresponding whole-state operations. Production graph get computes graph restriction before and after, applies the replacement/incidence closure, and then renames the old view edge ids into the supplied view namespace. This coherent edge-id renaming preserves incidence and endpoint payloads. It checks application of the resulting delta and strict agreement of the reconstructed tree with whole-state get before committing source and complement.
6. Consider a retained root 0, hidden intermediate node 1, and retained descendant 2, with restriction contracting the path to a synthesized edge. Replacing node 2 and its source incoming edge leaves the synthesized view edge payload unchanged. The output must still delete and re-add that edge because its old endpoint occurrence is deleted. The input need not name the synthesized edge id. A translated delta may thus touch an id that the input does not name.
7. The finite projection differential compares exact deltas and residue for retained and hidden leaf deletions and replacements. Its source places hidden arcs before visible arcs; the projected durable embedding retains the visible arcs’ source ids and the source allocation floors. The equal-payload graph witness distinguishes a replacement from a state diff; the synthesized-incidence helper witness checks closure against supplied source and view graphs. The conditional-survival loop distinguishes endpoint agreement from strict composition. These bounded witnesses supplement the closure argument without extending the finite strict-composition certificate.

### Tests

- Differential test: `generic_whole_state_edit_oracles_match_actual_tree_lens_translation` in `panproto-lens::reference_edit_translation`
- Differential test: `graph_get_keeps_same_payload_replacements_of_the_input` in `panproto-lens::reference_edit_translation`
- Production test: `edit_lens::tests::graph_edit_guard_refuses_metadata_drift_in_the_supplied_view` in `panproto-lens`
- Production test: `edit_lens::tests::strict_guard_comparison_keeps_global_arc_and_fan_order` in `panproto-lens`
- Production test: `edit_lens::tests::synthetic_incidence_is_replaced_without_touching_unrelated_edges` in `panproto-lens`
- Production test: `conditional_survival_loop_exposes_strict_functoriality_obstruction` in `panproto-lens::reference_tree_edit_lens`
- Differential test: `randomized_whole_state_edit_translation_differential` in `panproto-lens::reference_edit_translation`
