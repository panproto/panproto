# Lenses across shapes: proofs

These are the proofs for [Lenses across trees, graphs and tables](https://panproto.dev/book/correctness/lenses-across-shapes.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

<a id="P-lenses-1"></a>

## One lens value drives every shape

Used at [One lens value drives every shape](https://panproto.dev/book/correctness/lenses-across-shapes.html#L-lenses-1).

### Statement

A lens is exactly the triple $(m, S, T)$, with no further field and no options argument to its operations. For every shape, get and put are functions of the lens, of the shape's context (the two boundary protocols for tables, nothing for graphs and trees) and of their arguments. Two lenses with equal compiled migrations and equal schemas thus have equal get, equal put, equal put domains and equal identity envelopes at every shape.

### Outside the domain

The statement quantifies over every lens and every argument, so no input lies outside it. The refusals the operations return on particular arguments are those of [L-lenses-3](lenses.md#P-lenses-3), [L-lenses-4](lenses.md#P-lenses-4), [L-lenses-11](lenses.md#P-lenses-11) and [L-lenses-12](lenses.md#P-lenses-12); a plan that does not compile is refused by every get with the plan error.

### Definitions used

Lens, plan, get, put, put domain and identity envelope are defined at the head of [Lens laws: proofs](lenses.md).

### Proof

1. The lens type has exactly the fields compiled migration, source schema and target schema (definition of the lens).
2. Graph get compiles the plan from $(S, T, m)$ and restricts the source along it, then stamps $\iota(\ell, \text{graph})$; table get compiles the table plan from $(S, T, m)$ and the two boundary protocols and stamps $\iota(\ell, \text{table})$; tree get compiles the plan from $(S, T, m)$ and stamps $\iota(\ell, \text{tree})$ (definition of get in each shape).
3. Each put reads the lens, the shape context, the view and the complement: it verifies the envelope against $\iota(\ell, \sigma)$, evaluates the put-domain predicate, and restores; production's graph and tree puts then run get on the restored source and compare its view with the one given (definition of put).
4. The envelope $\iota(\ell, \sigma)$ is a digest of the canonical bytes of $S$, $T$ and $m$, of $\sigma$ and of the format version (definition), so it is a function of $(m, S, T, \sigma)$.
5. By steps 2 to 4 every operation is a composite of functions whose only inputs are the lens fields, the shape context and the operation's arguments. Two lenses with equal fields are the same argument to each composite, so their operations coincide.

### Tests

- Differential test: `lens_equivalence_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_lens_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-9"></a>

## Graph get and put of a tree agree with the tree lens

Used at [Graph get and put of a tree agree with the tree lens](https://panproto.dev/book/correctness/lenses-across-shapes.html#L-lenses-9).

### Statement

For a nonfan tree-shaped source $W$ and a lens that preserves tree shape, keeps the root and has no program that rewrites a field a child holds, the graph and tree routes agree on get and put. Under get, the graph-form result is identical to the tree result mapped through the embedding; both routes allocate synthesized ids by synthesis key from the complement's floor, with child order compared separately. Their put results are likewise identical. Within the bounded nonfan stage carrier, the certificate isolates two structural route exclusions: a subtree drop (an edge dropped between surviving vertices) and a pruned root. Contractions, including recursive dropped wrappers, commute.

### Outside the domain

A lens that drops an edge between surviving vertices: the tree route is outside its exact domain and the square reports the route as refused (no agreement is claimed). A pruned root: tree get refuses with `RootPruned` and dispatch falls back to the graph route. An edited tree whose durable embedding does not represent its changed child order is outside the graph/tree square's exact presentation domain, because graph readback orders unpositioned arcs by their retained edge ids. Fan sources are outside this law's stated fragment; dispatch has separate tests for fan conversion and fallback.

### Definitions used

The graph form and embedding are those of [L-lenses-5](lenses-child-fields.md#P-lenses-5); the square is that of [L-lenses-17](#P-lenses-17).

The **tree-to-graph complement conversion** is the one definition of corresponding complements used here and in [L-lenses-17](#P-lenses-17). It reads a tree complement $c_W$, the graph form $G_s$ of the source tree, the graph form $G_v$ of the tree view and the embeddings that produced them, and builds a graph complement field by field.

1. `dropped_nodes` holds every node of $G_s$ absent from $G_v$, and `dropped_edges` every edge of $G_s$ absent from $G_v$, so reified fan nodes and edges and a source edge replaced by an expansion are included.
2. For each arc $(p, q)$ that $c_W$ records in its arc-label map, the view embedding names the edge id of the arc into $q$. When that edge is not synthesized, `original_edges` maps the id to the edge $p \to q$ with the recorded source label. A recorded arc that the view embedding does not name is refused with `NotTreeComplement`.
3. `original_anchors`, `original_extra_fields` and `original_values` are copied unchanged, node id by node id.
4. The synthesized maps are the tree complement's synthesized index in view coordinates. Each synthesized node keeps its key, and the arc into it becomes a synthesized edge under the same key. The edge leaving the last hop of each expansion chain takes the next hop index. An expansion key names its source arc by arc-order position on the tree side and is renamed to the edge id that the source embedding assigns that arc.
5. The id floor takes its node component from the tree node floor and its edge component from the next edge id of the source embedding, the first id the graph form did not use.
6. The identity envelope is re-stamped as $\iota(\ell, \text{graph})$, the envelope graph get stamps.

The tree arc order is not a graph complement field. The graph form carries child order through edge ids and positions, which is why both laws compare child order separately.

### Proof

1. On a tree-shaped input the walk from a surviving node through dropped nodes to the next surviving node is unique, so the graph contraction stage and tree ancestor contraction choose the same pairs, labels and expansions (definition of the contraction plan on a tree).
2. With no subtree drop and the root kept, every surviving tree node keeps its parent arc or acquires the contracted arc of step 1. The graph view is thus the graph form of the tree view, as shown in [L-lenses-5](lenses-child-fields.md#P-lenses-5), step 5.
3. Synthesized objects receive ids in ascending synthesis-key order from the floor on both routes (definition of allocation), so the mapped ids coincide.
4. The two complements correspond field for field under the tree-to-graph complement conversion defined above. Steps 1 to 3 give the dropped sets, recorded labels and synthesized objects of graph get, and the remaining fields are copied, re-floored from the same source embedding or re-stamped with the graph get envelope. Hence the two puts restore the same source ([L-lenses-5](lenses-child-fields.md#P-lenses-5) step 5).

### Tests

- Differential test: `graph_tree_route_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_graph_tree_route_law_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-10"></a>

## Symmetric spans and isomorphism classifiers agree across shapes

Used at [Symmetric spans and isomorphism classifiers agree across shapes](https://panproto.dev/book/correctness/lenses-across-shapes.html#L-lenses-10).

### Statement

Two construction families use the same lens value across shapes. First, graph and table symmetric lenses are spans of two asymmetric lenses out of one middle schema, built only when the two middle schemas have equal canonical bytes. Second, the graph, tree and table isomorphism classifiers report no obstruction only on their certified residue-free fragments, so complement-free put inverts get on every admitted source; each classifier reports a concrete obstruction outside that fragment, and complement-free put refuses on it. For tables, the classifier supplies an operational left inverse on finite, structurally schema-supported `FInstance` values for which get succeeds. Target protocol validation lies outside that raw carrier, so the result does not establish a bijection between source- and target-validation carriers.

### Outside the domain

Two spans whose middle schemas differ: `NoSharedMiddle`. Complement-free put of a lens with an obstruction: `NotAnIsomorphism`.

### Definitions used

Lens, complement and identity envelope are defined at the head of [Lens laws: proofs](lenses.md).

### Proof

1. A span is built from two asymmetric lenses whose sources are the middle schema, and construction compares the canonical bytes of the two middle schemas and refuses with `NoSharedMiddle` when they differ (definition).
2. The graph classifier reports no obstruction exactly when the plan compiles; the source-to-target vertex and edge maps are bijections; every source vertex survives unconditionally; the transform programs are empty; both schemas have no hyper-edge; and neither schema imposes a required-cell or key-validation obligation. The tree classifier imposes the same source and target validation exclusion because tree get does not validate its source while tree put validates the reconstruction. The table classifier requires table, relation and column bijections and excludes source required-value and key obligations that table get admits but table put may reject. It does not inspect target validation, which neither raw table get nor raw table put evaluates (definition of the three classifiers).
3. Under the graph conditions, get keeps every node and edge, records no anchor because every target vertex has one source preimage, records no label because every target edge has one source preimage, changes no field or value, and synthesizes nothing ([L-lenses-2](lenses.md#P-lenses-2) steps 1 to 3). Target surjectivity is needed here: a target-only carrier would make get fail to cover the advertised view space even though it records no source residue. The absence of validation declarations on both sides fixes the carrier on which the inverse is claimed. The complement's residue is empty, so the stamped empty complement is the complement of every source, and put returns the source by [L-lenses-2](lenses.md#P-lenses-2) steps 5 and 6.
4. Conversely each reported graph obstruction identifies a failed part of this bijection or a coordinate on which get records residue or put may refuse: this includes a non-surviving or conditional source vertex, a target-only vertex or edge, a shared image, a transform program, a non-kept or multiply covered edge, a source or target hyper-edge, and a source or target validation declaration. The structural oracle constructs a finite witness for every obstruction class. The tree oracle does the same in its certified fragment. The table oracle covers the structural fragment; supplemental operational witnesses cover source required-value and key refusals and show separately that target validation does not enter the raw carrier. Complement-free put refuses with `NotAnIsomorphism` whenever the relevant classifier reports an obstruction ([L-lenses-3](lenses.md#P-lenses-3) step 5).

### Tests

- Differential test: `reference_lens_constructions` in `panproto-lens::reference_lens_constructions`
- Differential test: `randomized_lens_construction_differential` in `panproto-lens::reference_lens_constructions`

<a id="P-lenses-17"></a>

## The graph and tree routes of a lens commute

Used at [The graph and tree routes of a lens commute](https://panproto.dev/book/correctness/lenses-across-shapes.html#L-lenses-17).

### Statement

For a tree $W$ and a lens, consider two routes: (i) graph get and put applied to the graph form of $W$, and (ii) tree get and put applied to $W$ and mapped back through the recorded embedding. Wherever both routes lie in their exact common domain, they agree on views, complements under the field-for-field conversion, put results and errors; child order is compared separately. Error agreement is stated in public graph coordinates: the square applies the durable-embedding graph projection to the native tree report before comparing it with the graph route. This projection reports `Edge(id)` for an arc violation and applies the graph-specific minimum-edge rule for sibling order; it does not equate a raw `Arc { parent, child }` value with a raw edge value. The round trip is exact on ids: reading the graph form of $W$ as a tree returns $W$, while taking the graph form of a tree read from a tree-shaped graph $G$ returns $G$ through the embedding.

### Outside the domain

A route outside the exact common domain (a subtree drop, a pruned root, a fan the tree route cannot carry, or an edited child order not represented by the durable graph embedding) is reported as refused rather than compared; on such inputs dispatch runs the graph route ([L-lenses-9](#P-lenses-9)).

### Definitions used

The graph form and the embedding are those of [L-lenses-5](lenses-child-fields.md#P-lenses-5). The complements of the two routes correspond under the tree-to-graph complement conversion defined in [L-lenses-9](#P-lenses-9).

### Proof

1. The graph form of a tree assigns each node its id and each arc and fan edge an id recorded in the embedding; reading the graph back as a tree inverts this assignment when the embedding represents the tree's presentation (definition of the encoding), which gives the exact round trip. A sibling reorder that retains the old arc ids is detected as a presentation-domain refusal before the square compares its routes.
2. `graph_square` compares graph get and the unedited put with the tree fast route. `graph_put_square` performs the same comparison for a caller-supplied edited tree presentation and its durable embedding. In their common domain, [L-lenses-9](#P-lenses-9) gives equal views and corresponding complements on the two routes, and [L-lenses-5](lenses-child-fields.md#P-lenses-5) step 5 gives equal puts after the explicit arc-to-edge projection.
3. A graph put-domain refusal is checked before dispatch enters the tree engine, so it remains the exact observable public error. If the graph precheck succeeds but the fast route refuses, dispatch reruns the graph route. If the fast route cannot preserve the edited presentation, the square rejects the input as outside its exact presentation domain. Thus the public square compares graph-coordinate results or reports the input outside its exact presentation domain; the native arc-coordinate law certificate remains the separate claim of [L-lenses-8](lenses.md#P-lenses-8).

### Tests

- Differential test: `graph_square_agrees_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `randomized_graph_square_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-18"></a>

## The graph and table routes of a lens commute

Used at [The graph and table routes of a lens commute](https://panproto.dev/book/correctness/lenses-across-shapes.html#L-lenses-18).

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
3. Each residue coordinate has the same source witness on both routes. Dropped rows correspond to dropped nodes, dropped pairs to dropped edges, original tables to original anchors, dropped and original cells to graph fields, and synthesized pairs to synthesized edges. The conversion does not carry the table complement's envelope or edge floor. It re-stamps the envelope as $\iota(\ell, \text{graph})$, which by [L-lenses-3](lenses.md#P-lenses-3) is exactly the envelope graph get stamps. It keeps the table row floor as the node floor and takes the edge floor from the source embedding's next edge id. Graph get on the graph form of the source computes the same node floor, since rows become nodes with their ids, and the same edge floor, since the embedding assigned the source's edge ids in ascending order from 0. Thus [L-lenses-11](lenses.md#P-lenses-11) gives equal complements coordinate by coordinate, envelope and floors included. The relational certificate asserts the envelope and floor equalities directly, because the observational complement comparison excludes the envelope.
4. On the exact common put domain, each put checks its envelope and restores rows and nodes, cells and fields, and pairs and edges from residue coordinates corresponding under conversion against the supplied view; a changed target cell uses the same last-writer preimage on both routes by [L-lenses-12](lenses.md#P-lenses-12). Insertions, deletions and relation edits thus produce the same source, while a reserved row id produces the corresponding `IdCollision` on both routes.
5. The independent finite certificate represents rows, cells and relation pairs directly rather than calling either lens engine. For each table, it chooses a subset of two row ids; for each present row, it chooses an absent cell, zero or one; and it chooses every subset of the possible relation pairs. The closed form is $\sum_{a=0}^{2}\sum_{b=0}^{2}\binom{2}{a}\binom{2}{b}3^{a+b}2^{ab}=1{,}831$ source states. Across five migrations this gives 9,155 migration-state pairs. For identity, relation projection and table projection, the edit basis changes each visible cell, row and relation coordinate once, inserts one fresh row into each target table, and attempts every reserved-id collision after table projection. For column rename and column projection, it proves the exact-domain boundary by requiring a decline on all 1,831 states apiece. Exact assertions pin 61,126 observations, with per-migration counts $[24{,}957, 1{,}831, 1{,}831, 18{,}837, 13{,}670]$.

### Tests

- Differential test: `graph_and_table_routes_commute_on_the_independent_relational_carrier` in `panproto-lens::reference_table_square_relational`
- Differential test: `table_square_agrees_with_the_reference_on_the_fixture_scope` in `panproto-lens::reference_lenses`
- Differential test: `randomized_relational_table_square_differential` in `panproto-lens::reference_table_square_relational`
