# Lens composition: proofs

These are the proofs for [Composing lenses](https://panproto.dev/book/correctness/lens-composition.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

<a id="P-lenses-13"></a>

## The identity path is a left unit

Used at [The identity path is a left unit](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-13).

### Statement

For every lens path $p$ from $S$, $\mathrm{id}_S \mathbin{;} p = p$: the composite has the atomic stages of $p$, the identity envelopes of $p$, and the get and put of $p$ on every source and view.

### Outside the domain

A path whose boundary endpoint differs from the identity's path boundary: composition refuses with `CompositionMismatch`, and no composite exists. A difference confined to validation declarations or other non-boundary annotations is not a mismatch.

### Definitions used

A lens path is the free-category word over atomic lens stages. A path endpoint is the path boundary defined at the head of [Lens laws: proofs](lenses.md). Production represents the distinguished identity at a schema by one identity lens plus an identity marker, while the reference represents it by the empty word at that boundary; composition `then` removes the distinguished representation after checking its endpoint. It otherwise concatenates stages and never fuses.

### Proof

1. Composition checks that the target endpoint of the left path equals the source endpoint of the right path, refusing otherwise (definition of `then`).
2. When the left path is the distinguished identity at $S$ and the endpoints agree, `then` returns the right path unchanged (definition), so the stage sequence and envelopes are those of $p$.
3. Get and put of a path are folds over its atomic stages (definition of the folds), so equal stage sequences give equal get and put.

### Tests

- Differential test: `lens_path_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_path_left_identity_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-14"></a>

## The identity path is a right unit

Used at [The identity path is a right unit](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-14).

### Statement

For every lens path $p$ to $T$, $p \mathbin{;} \mathrm{id}_T = p$: the composite has the atomic stages of $p$, the identity envelopes of $p$, and the get and put of $p$ on every source and view.

### Outside the domain

A path whose boundary endpoint differs from the identity's path boundary: composition refuses with `CompositionMismatch`, and no composite exists. A difference confined to validation declarations or other non-boundary annotations is not a mismatch.

### Definitions used

A lens path is the free-category word over atomic lens stages. A path endpoint is the path boundary defined at the head of [Lens laws: proofs](lenses.md). Production represents the distinguished identity at a schema by one identity lens plus an identity marker, while the reference represents it by the empty word at that boundary; composition `then` removes the distinguished representation after checking its endpoint. It otherwise concatenates stages and never fuses.

### Proof

1. Composition checks that the target endpoint of the left path equals the source endpoint of the right path, refusing otherwise (definition of `then`).
2. When the right path is the distinguished identity at $T$ and the endpoints agree, `then` returns the left path unchanged (definition), so the stage sequence and envelopes are those of $p$.
3. Get and put of a path are folds over its atomic stages (definition), so equal stage sequences give equal get and put.

### Tests

- Differential test: `lens_path_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_path_right_identity_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-15"></a>

## Path composition is associative

Used at [Path composition is associative](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-15).

### Statement

For lens paths $p$, $q$, $r$ with matching path boundaries, $(p \mathbin{;} q) \mathbin{;} r = p \mathbin{;} (q \mathbin{;} r)$ as atomic stage sequences (each stage compared by its lens digest, both schemas included) and as identity-envelope sequences; when a path boundary does not match, both bracketings refuse.

### Outside the domain

A mismatched path boundary between $p$ and $q$ or between $q$ and $r$: each bracketing refuses with `CompositionMismatch` at the mismatched boundary. Distinct adjacent schema annotations on an equal path boundary remain part of their respective stages and do not cause this refusal.

### Definitions used

Lens path, the distinguished identity and composition are defined in [L-lenses-13](#P-lenses-13).

### Proof

1. When none of $p$, $q$, $r$ is the distinguished identity, both bracketings are the concatenation of three stage sequences after two boundary checks, and concatenation is associative.
2. When one of them is the distinguished identity, [L-lenses-13](#P-lenses-13) and [L-lenses-14](#P-lenses-14) reduce both bracketings to the composite of the other two, which is the same.
3. Boundary checks: each bracketing compares the endpoints of $p$ and $q$ and of $q$ and $r$ (the endpoint of a composite is that of its outer stage), so one bracketing refuses exactly when the other does.

### Tests

- Differential test: `lens_path_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_path_associativity_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-16"></a>

## Fusion preserves the sequential behaviour of a path

Used at [Fusion preserves the sequential behaviour of a path](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-16).

### Statement

For every graph or table lens path and source, the normal-form get equals the left-to-right get fold over the atomic stages, and the normal-form put equals the right-to-left put fold, each put taking the view and the complements produced by its own execution's get: one complement entry per normal-form group on the fused side and one per atomic stage on the unfused side. The same statement holds for a tree path when every atomic execution lies in the common reference tree domain. If either execution refuses, so does the other, with the same error attached to the normal-form group that contains the refusing atomic stage.

Graph paths fuse under the tree fusion criterion below: the graph normal form admits an adjacent pair exactly when the tree normal form does. A group of several atomic stages runs as its fused lens only on a source its first stage's source schema **declares**; on any other source it runs its atomic stages in sequence and records one complement per stage. The statement covers every source the public get accepts, declared or not.

Two stages fuse only when both leave every vertex and edge in place, and only the second may have predicates or transforms. A path whose stages rename, add or drop a vertex or an edge runs stage by stage. Two tree stages satisfy the **tree fusion criterion** exactly when:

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

Four inputs lie outside the domain: a path whose complement has the wrong number of entries yields `PathComplementMismatch`, as does a sequential entry whose number of stage complements differs from its group's stage count, located at that group; a refusing stage yields `AtStage` with the group and its atomic stages; a table path with the wrong number of protocols yields `PathContextMismatch`; and a tree execution outside the common reference tree domain is not part of the cross-implementation theorem. The latter has a production consistency regression comparing the normal form with the unfused production fold.

### Definitions used

Lens path and composition are defined in [L-lenses-13](#P-lenses-13). The normal form is the result of repeatedly fusing the leftmost admitted adjacent pair of groups.

A graph source is **declared** by a schema when every node has a declared anchor and is not a reified fan node, and every edge carries a declared label whose endpoints are the anchors of the nodes it joins. A tree source is declared when it has no fan, every node has a declared anchor and is not of the fan shape, and every arc carries a declared label whose endpoints are the anchors of its parent and child. A table source is declared when every row lies in a table of the schema's relational form under the source protocol, every cell lies in a column of its row's table, and every foreign-key pair lies in a declared relation between rows of its endpoint tables. A group's complement entry records either its **fused form**, the one complement of its lens, or its **sequential form**, one complement per atomic stage in forward order; put reads whichever form get recorded.

### Proof

0. Consider one admitted pair $(\ell_1, \ell_2)$ with fused lens $\ell$ and source $s$. If $s$ is not declared by the source schema of $\ell_1$, the group runs $\ell_1$ and then $\ell_2$ and records their two complements, and put runs $\ell_2$ and then $\ell_1$ against them. Both directions are then the atomic fold itself, refusals included, so the remaining steps assume a declared source. The declared-source condition is needed. An identity first stage drops a node at an undeclared anchor into its own complement. A fused complement would hold that node beside the second stage's residue, so a view that reuses its id and also carries an undeclared label would be refused with `IdCollision` by the fused put and with `UnrepresentableViewEdge` by the second atomic put, which runs first. An identity first stage also refuses an undeclared label between two kept nodes with `IncoherentEdgeImage` before a second-stage survival predicate can drop an endpoint, while the fused get evaluates that predicate first and succeeds.
1. For one admitted pair $(\ell_1, \ell_2)$ with fused lens $\ell$, neither stage nor the composite contracts or expands, and every edge fate is keep or drop. Each structural get maps nodes along its vertex map and keeps or drops direct edges. Migration composition, the explicit source-frame vertex comparison and the direct-edge comparison together show that $\ell$ assigns every source carrier the image assigned by the pair. A compiled migration records surviving target names, so the explicit vertex comparison rules out two mismatches: a remap onto such a name may otherwise resurrect a source vertex dropped by $\ell_1$, while an omitted remap may retain the wrong image for an isolated vertex. Hyper-edges remain atomic because even a fan identity can retain a noncanonical raw label in its first complement and normalize it before the second stage; one fused complement cannot retain both observations. For tables, literal functor composition gives the same target coordinate for every source table, relation and column. Injectivity of the second column map preserves the finite-map collision winner, since deleting the intermediate column-name order cannot select a different source cell. These facts make the fused and sequential views equal.
2. The first stage has no value layer. If the second has one, the first is a structural identity on carriers, so the second layer reads the same nodes and fields in both executions. Each effective second-stage value-layer entry is keyed by a declared middle carrier and thus has the corresponding identity preimage in the first stage. This condition matters for edited outside-schema anchors: migration composition intentionally drops a raw entry with no first-stage preimage, while the sequential second stage can still consult it. The second layer may still change or remove declared nodes; its semantics is retained in the fused lens. On tables, a first-stage field transform or op-term assignment remains atomic. The second stage still checks the intermediate finite map against its relational source boundary. A second-stage value layer reads the finite rows themselves: the finite-row lens inserts no placeholder for an absent declared cell, so a predicate or transform that reads one is refused with the same typed error in both executions. The first stage copies every cell unchanged, so a change of protocol or of value kind across it leaves the second layer the same finite map before and after fusion, and table fusion imposes no protocol-equality condition.
3. The first stage is complement-`Unit` and, by condition 6, a structural identity on carriers with no value layer. On a declared source every node has an anchor the first stage keeps, and every edge has a declared, endpoint-coherent label the first stage keeps as itself, so its get keeps every carrier, records no residue and refuses nothing. The plan refusals of step 5 are the only first-stage get refusals left, and the two executions share them. Every get refusal of the sequential fold is thus a second-stage refusal on the unchanged source, which the fused lens evaluates on the same nodes and fields (step 2), with the same error. The fused residue is the second-stage residue transported through the first-stage bijection. Both structural plans fix their carriers under the total reverse map, so reverse fibres are injective before value-layer evaluation, and the second-stage coverage condition gives every target carrier a preimage. Every declared reverse fibre thus follows the same unique preimage in the fused and sequential puts. The structural-identity restriction preserves the put-domain check performed by each operational identity: deleting the sole identity beside a nonidentity stage could otherwise accept an intermediate graph that the identity rejects. It also makes identity extension compose for an edited anchor outside the declared target schema: an undeclared raw remap cannot introduce a second rename that the fused partial inverse would omit. Edge preimages are built from every compiled `Keep` fate, including implicit keeps, so explicit materialization in the composite does not change the reverse edge fibre.
4. Put runs the second stage before the first. The first stage has no source-validation obligation, both middle representations have trivial put domains, and the table rule excludes protocol-derived middle validation. This makes a second-stage refusal the first refusal of the fused put; fusion cannot replace it with an independent first-stage residue or validation error. Together with step 3, this shows that puts return equal sources or equal errors at the same normal-form group.
5. A plan that fails to compile refuses every source. Requiring the two stage plans and the composite plan to compile prevents normalization from hiding that refusal. This includes an undeclared temporary destination or inactive-branch output, even when no instance would realize the write.
6. By induction on the number of fusions in the leftmost strategy, each fusion replaces an adjacent pair by a group with the same behaviour (steps 0 to 5): the fused lens on a declared source, the atomic stages on any other. A group of several fusions applies the same argument to its first stage and the fused remainder, because a declared source of the group is declared for its first stage and, after that stage keeps every carrier, for the remainder. So the normal form's fold equals the atomic fold on graph and table instances and on tree instances in the common reference domain.

### Tests

- Differential test: `lens_path_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_path_fusion_differential` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_paths_agree_with_the_reference` in `panproto-lens::reference_lenses`
- Differential test: `declared_transform_fusion_boundaries_preserve_atomic_behavior` in `panproto-lens::reference_lenses`

The bounded predicate census includes `DropF;ReadF`: composing the migrations returns `ComposeUnboundField` because the second stage reads `f` after the first drops it, so normalization retains the two atomic stages. The bounded lens carrier includes `T`, `ReadF` and `Op` with their sources; their undeclared `f` outputs produce typed compilation refusals. A separate declared-attribute carrier exercises successful defaulting, deletion, field reads and op-term computation. Eight named tree-fusion witnesses cover the following boundaries: structural identity before a value layer; target-only vertices; target-only direct edges; staged error precedence; validation on the second representation of the middle boundary; edited anchors outside the declared schema; extraneous reverse-map entries; and value-layer entries at undeclared anchors. The [L-lenses-10](lenses-across-shapes.md#P-lenses-10) classifier certificate covers validation on the first representation. The table certificate separately exercises protocol-context compilation. On graph and table carriers, the certificate compares every final-stage Single-Step Basis view, including declared refusals. On the tree carrier, it does the same inside the reference tree domain; outside that common domain, it compares the production normal form with an unfused production fold on get and the unedited put. The certificate runs the fold comparison on every counted path-state.

The base table path carrier uses the bounded lens carrier's relational boundaries with no declared columns, so its finite-map preflight covers unknown tables and stray cells but cannot itself express literal column-map composition. The executable certificate adds four named constructions: a noninjective second-stage column map, a protocol change before a second-stage predicate, required-value validation at the middle boundary and a target-only relational carrier. The reference code independently classifies the relational boundaries, compiles the three table plans, and evaluates the ordered table-specific premises. The protocol-drift and required-value fixtures, together with a target-only table produced by protocol drift on an unchanged graph carrier, first establish the structural-fusion precondition covered by the tree certificate. For those reachable boundaries, the test compares the reference decision with production table normalization and compares fused get and put with the two-stage atomic fold on an admitted control. The protocol-drift construction is itself admitted: on a present cell its fused get and put equal the atomic fold, and on an absent cell both executions refuse with the same unbound-variable predicate error.

The column-injectivity premise is a redundant downstream guard under the tree-fusion predicate, not an isolated normalization refusal. Tree fusion requires every direct edge of both stages to be kept as itself, while a collision sends two distinct columns of one source table to the same target column. Thus the collision fixture supplies the explicit composite only to the independent table classifier and retains the production counterexample that shows why noninjectivity would be unsound if the upstream predicate changed. The target-only construction also checks the table-isomorphism boundary directly for target-only table, relation and column declarations; its normalization differential uses the reachable protocol-drift case. Each named construction has an admitted control, so an implementation that never fuses still fails. The structural path-boundary construction similarly bundles vertex-key, edge-key and hyper-edge-key mismatches. These bundled coordinates do not add named cases, so the cardinality is 2,003,096.

The manifest test derives the expected case stream from the bounded lens carrier's endpoints and the independently pinned graph, tree and table state counts. It compares every emitted word, stage triple, carrier, source index and named witness in order while retaining only one expected payload at a time. The associativity property exercises a mismatched triple on every run in addition to a composable triple, and the fusion property runs all four table, three path-boundary and eight tree-fusion witnesses on every run.

<a id="P-lenses-19"></a>

## A protolens instantiates at a schema only where its precondition holds

Used at [A protolens instantiates at a schema only where its precondition holds](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-19).

### Statement

For a protolens with source transform $F$, target transform $G$ and schema $S$, checked instantiation first checks the precondition against $S$ and refuses before either transform is evaluated when it fails. When the precondition holds, the resulting lens has source $F(S)$, target $G(S)$ and the migration computed between them; its plan either compiles or refuses with the plan error. The executable schema certificate covers the four elementary cases in which $F$ is the identity, an ordered two-clause false precondition, and a reachable plan-compilation refusal. The instance certificate in [L-lenses-20](#P-lenses-20) includes those two refusals as application cases rather than inferring them from successful instantiations.

### Outside the domain

A schema that fails the precondition is refused before instantiation: the reference returns `FalsePrecondition`, whereas production returns `LensError::ProtolensInapplicable` with the complete nonempty list of failed clauses. The differential compares this typed inapplicability category and its ordering. Its two transform drivers count calls, and both counts remain zero. A plan that does not compile returns the normalized plan error; the boundary witness produces an expansion with 65,536 intermediate vertices and 65,537 hops, one more than a synthesized key can number.

### Definitions used

A protolens is a schema-indexed family of lenses given by a precondition and a construction of the target schema and migration from the source schema.

### Proof

1. Production's `instantiate_checked` and the reference schema-instantiation operation evaluate the precondition on $S$ and return the refusal when it does not hold, without evaluating either transform or constructing the migration (definition). The false-precondition witness registers counting, rejecting drivers for both transforms; both counters remain zero, while production retains the two failed clauses in their declared order and the reference retains the ordered conjunction. Production's lower-level `instantiate` remains available only for callers that have already discharged this precondition.
2. Otherwise it computes $F(S)$ and $G(S)$, constructs the migration between them, and binds the three as a lens (definition). In the four elementary cases of the executable certificate, $F$ is the identity, so the lens source is $S$.
3. Compiling the plan of that lens is the plan compilation of [L-lenses-3](lenses.md#P-lenses-3) step 1, which either succeeds or refuses. The plan-refusal witness starts with one direct source edge and uses a public enrichment transform to replace it with a path through 65,536 fresh intermediate vertices. Both compilers thus calculate 65,537 hops and return `ExpansionTooLong` with the same endpoints and count.
4. The executable oracle constructs each bounded reference target and migration from the elementary operation itself, without reading production's applicability verdict, target schema or compiled migration. On success, the differential compares the schemas exactly and the migrations by their exact observable semantics, quotienting only a resolver entry that repeats the unique direct target edge. The two boundary witnesses compare the refusal categories, clause order, transform-call counts and normalized plan-error payloads exactly.

### Tests

- Differential test: `protolens_schema_law_certificate` in `panproto-lens::reference_lenses`
- Differential test: `randomized_protolens_schema_differential` in `panproto-lens::reference_lenses`

<a id="P-lenses-20"></a>

## Applying a protolens to an instance is get of its instantiation

Used at [Applying a protolens to an instance is get of its instantiation](https://panproto.dev/book/correctness/lens-composition.html#L-lenses-20).

### Statement

For a graph protolens, a schema $S$ and a graph instance $s$ of $F(S)$, instance application calls checked instantiation at $S$ ([L-lenses-19](#P-lenses-19)) and returns that lens together with $\mathrm{get}$ of it on $s$: the view and the complement bound to the instantiated lens's identity envelope, so a later put cannot detach the residue from the lens that produced it. We call the equality between instance application and instantiated get the protolens-instance graph-parity claim. Its finite certificate specializes to the four elementary cases in which $F$ is the identity and includes three application-level refusal boundaries explicitly.

### Outside the domain

A schema that fails the precondition is refused before either transform runs, as in [L-lenses-19](#P-lenses-19). A 65,537-hop plan refuses during checked instantiation, before graph get begins. The remaining named witness instantiates an exact identity lens over the fan schema and supplies a hyper-edge-shaped node with no parent edge; both implementations return the typed `MalformedFan` refusal from graph get rather than a partial application.

### Definitions used

Protolens and checked instantiation are those of [L-lenses-19](#P-lenses-19); graph get and the identity envelope are defined at the head of [Lens laws: proofs](lenses.md).

### Proof

1. Graph application calls `instantiate_checked` and returns its refusal unchanged (definition; [L-lenses-19](#P-lenses-19) step 1).
2. On success it runs get of the instantiated lens on $s$, which stamps the complement with that lens's envelope ([L-lenses-3](lenses.md#P-lenses-3) step 1), and returns the lens, view and complement (definition). The differential independently recomputes the reference lens and checks that each returned complement carries that implementation's exact envelope. Because production and reference hash different canonical encodings, it compares the envelope's semantic preimage instead of equating the hash bytes. The source and target agree; independently compiled vertex images, edge fates, contraction pairs, hyper-edge resolution, conditional coordinates, transformed-coordinate sets and ordered possible output fields agree; and the shape and format version agree. This comparison quotients a resolver entry only when it repeats the unique direct target edge.
3. The bounded product has four elementary protolenses and sixteen schemas. The independent graph-state count sums to 116,208 over those schemas, giving 464,832 elementary application cases. Three additional variants exercise the false precondition, the overlong plan and the malformed fan in their execution order. The certificate thus has 464,835 cases, and the exhaustive test dispatches each refusal variant as a case.

### Tests

- Differential test: `protolens_transforms_agree_with_the_reference_exhaustively` in `panproto-lens::reference_lenses`
- Differential test: `randomized_protolens_instance_differential` in `panproto-lens::reference_lenses`
