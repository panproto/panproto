# Keys: proofs

These are the proofs for [Keys and registration](https://panproto.dev/book/correctness/keys-and-registration.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

A key declaration says how to read a tuple, which equality each part uses, and where equal tuples collide; a reference declaration names a key that can resolve such a tuple. The proofs on this page cover how a key is read and compared, which declarations are valid, and how declarations are encoded and classified. The proofs about registered theories are on [Theories: proofs](./theories.md).

A key has an id, an ordered sequence of parts, a role, a scope, and either an empty equality vector or one equality declaration per part. An empty vector means representation equality at every part. A path part is a finite sequence of schema-edge labels. A position part names an ordered edge. Key roles are `Primary`, `Unique`, `Identifier`, `SortKey`, and `Index`; the first three are resolvable uniqueness roles, `SortKey` imposes order without uniqueness, and `Index` imposes neither. Scopes are document-wide, global, or relative to the nearest ancestor of a named vertex.

<a id="P-keys-and-registration-1"></a>

## Key parts read the declared value or return NULL

Used at [Key parts read the declared value or return NULL](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-1).

### Statement

For a graph $G$, node $n$, and key $K$, `key_value(G, n, K)` returns one value per key part exactly when every part has a value. For a path $(e_1,\ldots,e_k)$, traversal follows matching schema-edge labels in edge-id order through $e_1,\ldots,e_{k-1}$. At the last step, each frontier node independently contributes the non-null own values of its matching targets or, when that node has no matching last edge, its field named by the last edge. The first contributed value is the part value. The empty path reads $n$'s non-null own value. A position part for edge $e$ first chooses the least-id ordinary incoming $e$-edge into $n$, orders that parent's ordinary $e$-edges by `(stored position, edge id, target)`, and returns the selected edge's zero-based ordinal in that sequence. The stored position orders siblings but is not itself the returned key value. Parallel edges into the same target retain distinct identities throughout this calculation.

### Outside the domain

The result is `None` when the start node is absent, a path has no successful frontier, a selected own value is absent or null, a last-hop field is absent or null, a position part has no ordinary incoming carrier edge, or its index does not fit `i64`. One missing part makes the whole tuple `None`.

### Definitions used

An *own value* is `Presence::Present(v)` with $v$ unequal to the value variant `Null`. An *ordinary edge* has neither reserved fan kind and joins two non-fan nodes. Edge and node maps are ordered by numeric id.

### Proof

1. `path_value` handles the empty path by `own`. For a nonempty path, each preliminary hop replaces the frontier by matching targets in map order.
2. At the final label, the implementation makes the target-or-field decision separately for each frontier node and retains frontier and edge order. Thus one branch with a matching edge cannot suppress a later branch's field fallback.
3. A position part retains the id of the first qualifying ordinary incoming edge, sorts every ordinary sibling tuple `(stored position, id, target)`, and finds the tuple with that id. This keeps parallel edges distinct before converting the selected ordinal to `i64`.
4. The initial node lookup returns `None` when the start node is absent, including when the key has no parts. For a present node, `Iterator::collect` on `Option` returns a vector exactly when every part returns `Some`, proving tuple totality on the stated domain and NULL propagation outside it.

### Tests

- Differential test: `validation_reconstructs_path_keys_in_document_and_global_scopes` in `panproto-inst::reference_keys`
- Differential test: `validation_reconstructs_position_buckets` in `panproto-inst::reference_keys`
- Differential test: `path_fallback_is_decided_per_last_hop_frontier_node` in `panproto-inst::reference_keys`
- Differential test: `validation_identifies_exact_parallel_position_edges` in `panproto-inst::reference_keys`
- Differential test: `randomized::key_values_and_scoped_buckets_match_on_generated_twin_graphs` in `panproto-inst::reference_keys`
- Differential test: `randomized::position_key_values_and_buckets_match_on_generated_sibling_orders` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-2"></a>

## Key buckets implement declared equality and scope

Used at [Key buckets implement declared equality and scope](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-2).

### Statement

For graph $G$, vertex name $v$, and key $K$, `buckets(G, v, K)` examines precisely the non-fan nodes anchored at $v$, in node-id order. A node with no key value is omitted. Under `Within(a)`, a node belongs to the scope of the least nearest ordinary ancestor anchored at $a$; a node with no such ancestor is returned in the ordered `outside` list. Document and global scopes use no ancestor id. Every remaining node belongs to the bucket indexed by its scope and the canonical bytes of its tuple under $K$'s per-part equality. The bucket retains the first tuple and all member ids in ascending order.

### Outside the domain

The operation refuses only while it keys an element: at the first node that has a complete key value and, under `Within`, an ancestor, it returns `EqualityArity` when a nonempty equality vector does not have one entry per part, and `UnsupportedCollation(name)` when that node's string part requires a named SQL collation, whose comparison is left to the database. A key whose vertex has no keyed element thus returns empty buckets whatever its equality vector, as production `KeyIndex::build` does, and a named collation over a numeric part refuses nothing. A production value constructed with an invalid numeric carrier may instead return `InvalidNumericRepresentation`; such values are outside the well-formed finite reference carrier. A keyed value without canonical bytes, namely a `Temporal` that is not well formed (for instance a fixed offset of 1440 minutes) or a value that contains one, has no representation and no declared equality, and the reference refuses it with `NoCanonicalBytes` at the first keyed node that holds it rather than placing it in a bucket. Production refuses it with the same `NoCanonicalBytes` at the same node, in its bucket bytes, in validation (as the required incomplete reason `NoCanonicalKeyBytes`), and in resolution. Thus equality arity, named collation, and missing canonical bytes are the three typed refusals of both sides.

### Definitions used

The *nearest ancestor* is found breadth-first by reversing ordinary edges one level at a time, excluding the start node; ties at the first matching distance go to the least node id. Tuple bytes are a length-delimited concatenation of the canonical equality key of each part, defined only on values with canonical bytes. Equal tuple bytes have equal declared-key behavior by [L-keys-and-registration-8](#P-keys-and-registration-8).

### Proof

1. The outer loop filters the ordered node map by anchor and non-fan shape, so it visits exactly the stated carrier in ascending order.
2. [L-keys-and-registration-1](#P-keys-and-registration-1) omits NULL tuples. Breadth-first reverse traversal follows only ordinary arcs, so reserved fan incidence and arcs incident on reified hyper-edge nodes cannot supply an ancestor. Sorting each next frontier selects the least matching ancestor at the nearest level.
3. The scope id and equality-key bytes form the ordered map key. Map insertion creates one stored tuple at the first member and appends every later member, preserving node-id order.
4. Equality-vector expansion and equality-key construction are the only fallible calls, and both run inside the loop after a node's key value and scope are known. Their errors are exactly the typed refusals in the outside-domain clause, raised at the first keyed node that meets them; a loop that keys no node raises none.

### Tests

- Differential test: `validation_reconstructs_within_buckets_and_outside_cases` in `panproto-inst::reference_keys`
- Differential test: `validation_preserves_both_reference_keying_refusals` in `panproto-inst::reference_keys`
- Differential test: `within_scope_does_not_traverse_fan_incidence` in `panproto-inst::reference_keys`
- Reference test: `values_without_canonical_bytes_are_a_typed_keying_refusal` in `panproto-inst::reference_keys`
- Differential test: `randomized::key_values_and_scoped_buckets_match_on_generated_twin_graphs` in `panproto-inst::reference_keys`
- Differential test: `randomized::position_key_values_and_buckets_match_on_generated_sibling_orders` in `panproto-inst::reference_keys`
- Differential test: `production_refuses_values_without_canonical_bytes_as_the_reference_does` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-3"></a>

## Canonical schema bytes separate the finite declaration carrier

Used at [Canonical schema bytes separate the finite declaration carrier](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-3).

### Statement

For schemas in the finite declaration carrier, `canonical_bytes` is injective. It writes vertices, edges, hyper-edges, constraints, required edges, orderings, entries, keys, references, and target sets in declaration order. Ordered maps and sets use key order; sequences retain stored order behind a `u64` length; each sum variant has a distinct one-byte tag; strings and schema edges use the canonical primitive layout. Each optional extension inside a reference (a nondefault variable binding, the standoff extension, and the reference envelope of guard, null match, null vertex, and scope chain) is introduced by the eight-byte little-endian marker $2^{63}$, and the trailing target-set extension by the byte `0xff`. Thus two schemas have equal bytes exactly when every represented declaration field is equal. A declaration without these extensions contains no marker.

### Outside the domain

The statement concerns the finite reference `Schema` carrier. A larger production schema field absent from that carrier is outside this function's type and is not claimed to affect these bytes. Guard values outside canonical value encoding, such as a `Temporal` that is not well formed, are represented by the reference writer's declared empty fallback and are excluded from the injectivity claim.

### Definitions used

A *self-delimiting field* has either fixed width or a length prefix. A tagged sum writes its variant tag before its payload. A code is *prefix-free* when no codeword is a proper prefix of another; a concatenation of codes, each chosen by the bytes already read and each prefix-free, is uniquely decodable. The exact declaration carrier has zero through three vertices, one vertex kind, one edge name, and at most three labelled edges. Its two key slots are absent or hold an owner/key descriptor built from five roles, the document, global, and vertex-relative scopes, and the six nonempty words of length at most two over `Path([])` and `Path([v0 -prop:e-> v0])`. These atoms do not depend on the surrounding graph.

### Proof

1. Fixed order separates top-level fields, and a count separates every variable-length collection. Map and set order is canonical; within a collection, primitive encodings and distinct tags separate keys, variants, and payloads. A fixed-width field and a length-prefixed string are prefix-free, since a reader knows each one's extent before reading its content, and a tagged sum is prefix-free when each variant's payload is.
2. An optional extension is the one place where the reader decides presence from the bytes rather than from a tag. Where an extension inside a reference is absent, the next bytes are a `u64` length (the target vertex's name after a variable or standoff source, the next reference's id after a reference), the target-set byte `0xff`, or the end of the bytes. A length is the length of an allocated Rust string, which is at most `isize::MAX` $\lt 2^{63}$, so it never equals the marker; the marker's first byte is `0x00`, never `0xff`; and the marker has eight bytes where the end of the bytes has none. The trailing target-set byte is followed by nothing when absent. Presence is thus decided by whether the next eight bytes are the marker, or for target sets whether any byte remains. This lookahead gives the extension layout a unique parse. The complete schema encodings need not be prefix-free: omitting a trailing target-set extension can leave a proper prefix of the encoding with that extension.
3. Reading equal byte streams from the beginning thus gives equal counts and equal fields by induction over the layout. Applying this argument to every top-level field yields schema equality; determinism gives the converse.
4. There are 1, 2, 15, and 130 structural graphs at vertex counts zero through three. At positive $n$, there are $D_n=30n(n+2)$ owner/key descriptors, hence $(D_n+1)^2$ labelled two-slot declaration contexts per graph.
5. The injectivity on the whole carrier rests on steps 1 to 3. The test executes production and the reference on representatives only: all 148 graphs without keys; at each positive vertex count, on the first graph, every descriptor in both slots and every directed one-axis transition with the other slot empty; and one representative of each class of graph, transition, slot, and absent, same-owner or different-owner second key. The extension of the executed comparisons to every schema of the carrier is an argument and is not executed: graph fields precede declaration fields and the untouched slot is encoded unchanged, so equality of complete byte strings factors through equality of the graph component and the declaration components.

### Tests

- Differential test: `canonical_declaration_factorization_reconciles_the_exact_carrier` in `panproto-schema::reference_keys`
- Production test: `hash::tests::legacy_default_declarations_keep_their_pre_extension_bytes_and_id` in `panproto-vcs`
- Production test: `hash::tests::every_new_declaration_form_changes_the_object_id` in `panproto-vcs`
- Differential test: `declaration_bytes_decode_back_on_every_extension_combination` in `panproto-schema::reference_keys`
- Differential test: `extension_markers_separate_the_audit_counterexample` in `panproto-schema::reference_keys`
- Differential test: `randomized::canonical_bytes_distinguish_generated_descriptor_schemas` in `panproto-schema::reference_keys`
- Differential test: `randomized::extension_declarations_match_and_decode_on_generated_pairs` in `panproto-schema::reference_keys`
- Differential test: `canonical_declaration_bytes_preserve_raw_key_order_and_primary_selection` in `panproto-schema::reference_keys`

The extension decoding test inverts the declaration bytes with a decoder written from the grammar of proof step 2, over every combination of the three in-reference extensions and the target-set extension with neighbouring names whose length prefix begins with `0xff`, 194 declarations in all.

<a id="P-keys-and-registration-4"></a>

## Change classification is the stated backward-compatibility decision

Used at [Change classification is the stated backward-compatibility decision](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-4).

### Statement

Within the declaration-change carrier, `classify_change(A, B)` returns `Identical` exactly when $A=B$. Otherwise it returns `Breaking` when any of the following holds: a primary, unique, or identifier key is added to a vertex already present in $A$; a primary key is removed; the first primary key selected from an existing owner's stored sequence changes to a different id or disappears; an existing key changes parts, equality, or role, widens its scope, or changes between distinct scopes of the same rank; a reference added to an existing holder is non-nullable or fails unresolved values; an existing reference narrows cardinality, nullability, or unresolved handling, or changes any other semantic field; a target set is new or gains a member or changes scope; or the entry sequence changes. Adding a sort key or index is `BackwardCompatible`, as are removals of non-primary keys and the other nonidentical declaration changes not listed above. Reordering keys without changing the selected primary, and adding or removing an empty owner entry, are nonidentical changes and are also `BackwardCompatible`.

### Outside the domain

The independent decision requires distinct key ids within each owner in both schemas and unchanged structural graph fields, apart from the explicitly tested entry sequence. Duplicate key ids cannot be represented by the owner/id maps used in this decision and are outside its oracle domain. Other declaration validity is not required by the finite descriptor carrier. Other vertex, edge, hyper-edge, constraint, required-edge, and ordering changes belong to the production classifier's larger domain. The finite reference function remains total on its data type, but its result outside this declaration-change carrier is not an oracle for production behavior.

### Definitions used

The five roles make different uniqueness, identity, ordering, and resolution promises. Thus every role-to-role change is classified as breaking. Scope ranks are 3 for global, 2 for document, and 1 for within; distinct scopes at one rank count as a tightening in either direction. The *selected primary* is the first primary key in an owner's stored sequence, the choice used by an unnamed reference. Removing any primary key is classified as breaking because it removes an identity and resolution guarantee, even when another primary remains first. A directed *one-axis transition* adds or removes one descriptor, or changes only its role, scope, or part word. The finite carrier assigns fixed key ids to its two slots and stores them in id order; raw permutations and empty owner entries have separate controls.

### Proof

1. Structural equality is tested first and gives exactly `Identical`. `key_is_tightened` is the disjunction of changed parts, equality, role, greater scope rank, and unequal same-rank scopes; `reference_is_tightened` is the corresponding disjunction over every reference field.
2. Ordered-map scans detect added, removed and changed declarations exactly as stated. Removing a primary is breaking independently of its slot or other declarations. A separate scan compares the first primary ids in stored order, while preserving owner presence and key sequence distinguishes harmless changes from equality. An addition on an old vertex is breaking exactly for the three uniqueness-bearing roles. The classifier reads the declared promise of a sort key or index, which includes no uniqueness. Production validation nevertheless applies its duplicate check to keys of every role (`KeyUnique` is compiled without inspecting the role), so data may fail validation after an addition that is classified as `BackwardCompatible`. This law concerns the classification only. The separate target-set predicate detects a changed scope or any new member. The final entry comparison refuses an entry-sequence change.
3. Each descriptor contributes one add, one remove, four role changes, $n+1$ scope changes, and five part changes, giving $D_n(n+12)$ directed transitions per slot. The second slot is either absent, owned by the changed key's vertex, or owned by another vertex. Since its declaration is identical before and after, classification is congruent under that untouched context; the same argument applies to the unchanged structural graph.
4. The differential executes representatives only. At each positive vertex count it runs one transition on every graph, every transition on the first graph, both with the other slot empty, and one representative of each class of graph, transition, slot, and absent, same-owner or different-owner second key. The extension to the rest of each class is the congruence argument of step 3 and is not executed. The removal rule is independent of the untouched slot. A changed first-primary selection in this sorted carrier can arise only from an already-breaking addition, primary removal or role change; thus it introduces no extra dependence on that slot.
5. A separate 28-case same-input matrix holds the structural context fixed while changing equality, reference addition and removal, each reference semantic field, target-set membership and scope, or the entry sequence. It checks both directed relaxation pairs and the explicit entry refusal against production.

### Tests

- Differential test: `every_key_change_classifies_through_the_factorization_certificate` in `panproto-check::reference_classify`
- Differential test: `non_key_classification_axes_match_the_reference` in `panproto-check::reference_classify`
- Differential test: `randomized_key_change_classification` in `panproto-check::reference_classify`
- Differential test: `randomized_reference_change_classification` in `panproto-check::reference_classify`
- Differential test: `stored_key_order_and_primary_removal_match_reference` in `panproto-check::reference_classify`
- Differential test: `key_owner_presence_and_role_selection_are_recorded` in `panproto-check::reference_classify`
- Differential test: `randomized_stored_key_sequence_classification` in `panproto-check::reference_classify`
- Production test: `isolated_primary_selection_metadata_is_classified_and_rendered` in `panproto-check::reference_classify`

<a id="P-keys-and-registration-8"></a>

## Declared key equality is exactly its canonical kernel

Used at [Declared key equality is exactly its canonical kernel](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-8).

### Statement

`key_equivalence(E, x, y)` has the following kernel. `Representation` uses canonical value representation equality. `NumericValue` compares every numeric variant by exact mathematical value, with negative infinity below finite values, positive infinity above them, and all NaNs in one equality class; when either value is nonnumeric it falls back to representation equality. `NumericValueWithinKind(p)` compares two numeric values by exact mathematical value and also requires the primitives assigned to them to agree. Under `Any` the assigned primitive is decimal for an integer or decimal and binary64 for a float, so an integer and a float are never equal. Under a named primitive both values are assigned that primitive, so the second condition always holds and the relation on numeric pairs is that of `NumericValue`. When either value is nonnumeric it falls back to representation equality. SQL equality uses exact numeric equality for numeric pairs, declared collation and padding for string pairs, representation equality for other nonnumeric pairs, and false for a mixed numeric-nonnumeric pair. XML non-CDATA equality normalizes string pairs as in [L-keys-and-registration-14](#P-keys-and-registration-14) and otherwise uses representation equality.

### Outside the domain

Under a named SQL collation, every pair that holds text on either side (text against text, null, a number, or any other value) returns `None` in the reference and `UnsupportedCollation` in production: the key function of that text belongs to the database implementation and is undefined here, so not even inequality with a non-text value is decided. A malformed production numeric carrier may return `InvalidNumericRepresentation`; it has no value in the finite reference carrier. A branch that requires representation equality returns `None` in the reference and `NoCanonicalBytes` in production when either value has no canonical bytes, as for a malformed temporal. Every remaining enumerated input returns `Some(true)` or `Some(false)` in the reference and the corresponding `Ok` value in production.

### Definitions used

Finite numerics are normalized to a sign, a base-ten natural significand without trailing zeroes, and an adjusted exponent. Binary floats enter this carrier exactly when their denominator is a power of two, which always holds for finite IEEE values. SQL `PadSpace` removes trailing U+0020 before collation; `AsciiCaseInsensitive` folds ASCII uppercase letters only.

### Proof

1. The outer match has six arms: one for each of the five equality declarations, and a guarded arm, before the general SQL arm, that refuses a pair holding text under a named collation.
2. Numeric normalization maps integers, decimals, and finite floats to one exact decimal value; special values map to three distinguished keys. Equality of these keys is thus the stated mathematical kernel.
3. The within-kind arm assigns each numeric value a primitive, the declared one or, under `Any`, the one selected by the value's kind, and conjoins equality of the two primitives with equality of the exact values. With a declared primitive the first conjunct is an equality of one term with itself. The SQL and XML arms perform their stated string transformations and use the same fallback for other values.
4. The guarded arm of step 1 refuses exactly the pairs with text under a named collation. Numeric normalization separately propagates `InvalidNumericRepresentation` for an ill-formed production carrier. Each representation-based branch propagates `NoCanonicalBytes` when canonical encoding is unavailable, matching the reference's `None` branch.

### Tests

- Differential test: `equality_carrier_executes_all_pairs_and_triples` in `panproto-inst::reference_keys`
- Differential test: `randomized::key_kernels_and_typed_refusals_match_on_generated_pairs` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-9"></a>

## Representation equality refines every computable declared equality

Used at [Representation equality refines every computable declared equality](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-9).

### Statement

For every equality declaration $E$ and values $x,y$ on which $E$ is computable, if $x$ and $y$ are equal by representation then they are equivalent under $E$. `representation_refines(E, x, y)` returns the truth value of this implication. The reference returns `Some(true)` when representation equality is false or both equalities hold, `Some(false)` only if representation equality holds and declared equality does not, and `None` precisely when the consequent requires an unsupported named SQL collation or either value has no canonical bytes (a `Temporal` that is not well formed, or a value that contains one). Production returns the corresponding `Ok` value or typed refusal.

### Outside the domain

A representationally equal string pair under a named SQL collation returns `None` in the reference and `UnsupportedCollation` in production; the function does not assume a database-specific kernel. An invalid production numeric carrier may additionally return `InvalidNumericRepresentation` and is outside the finite reference carrier. A value without canonical bytes has no representation equality; the reference returns `None` for it and production refuses it with `NoCanonicalBytes`, so the two are compared on such values as well.

### Definitions used

For propositions $P$ and $Q$, implication $P \Rightarrow Q$ is $\neg P \lor Q$. Representation equality and declared equality are those of the value layer and [L-keys-and-registration-8](#P-keys-and-registration-8).

### Proof

1. The function first evaluates representation equality, which is undefined, and returned as `None`, on a value without canonical bytes.
2. It returns `!represented || key_equivalence(E, x, y)?`, which is exactly the Boolean implication.
3. If the antecedent is false, short-circuit evaluation returns true without demanding a declared comparison. If it is true, the result and any refusal are exactly those of the declared equality.

### Tests

- Differential test: `equality_carrier_executes_all_pairs_and_triples` in `panproto-inst::reference_keys`
- Production test: `named_collation_has_the_exact_typed_refusal_boundary` in `panproto-inst::reference_keys`
- Differential test: `randomized::key_kernels_and_typed_refusals_match_on_generated_pairs` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-10"></a>

## Equality declarations have an injective canonical byte layout

Used at [Equality declarations have an injective canonical byte layout](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-10).

### Statement

Within canonical schema bytes, a key with an empty equality vector writes its role tag, 0 through 4, and writes no equality payload. A nonempty vector sets the high bit of that role tag, writes its length, and writes each declaration in order. Equality tags are 0 for representation, 1 for numeric value, 2 for numeric value within kind, 3 for SQL, and 4 for XML non-CDATA. Nested primitive, collation, and padding variants have distinct tags and include their width or name payload. This encoding is injective over key roles, equality-vector presence, and equality declarations.

### Outside the domain

A nonempty equality vector of the wrong arity remains encodable, but declaration validation rejects it. The injectivity statement concerns bytes, not declaration validity.

### Definitions used

The role tags are 0 for primary, 1 for unique, 2 for identifier, 3 for sort key, and 4 for index. The high bit is `0x80`; none of these tags sets it. Vectors are length-prefixed and preserve element order.

### Proof

1. The high bit separates empty from nonempty equality vectors without colliding with a role tag, while the low bits retain the role.
2. Distinct equality variants have distinct tags. Every nested sum also has distinct tags, and scalar payload encodings are injective.
3. The vector length and sequential element encodings distinguish length, order, and contents. Hence equal bytes imply equal role and equality declaration data.

### Tests

- Differential test: `extended_declaration_bytes_match_reference_on_every_sum_variant` in `panproto-schema::reference_keys`
- Differential test: `randomized::equality_declaration_words_match_and_decode` in `panproto-schema::reference_keys`

<a id="P-keys-and-registration-11"></a>

## Sort-key comparison is a total preorder on each declared family

Used at [Sort-key comparison is a total preorder on each declared family](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-11).

### Statement

`sort_order(x, y)` is defined for two non-NaN numeric values, two strings, or two booleans. Numeric values are ordered by exact value with negative infinity first and positive infinity last; equal exact values across numeric representations compare equal. Strings use lexicographic UTF-8 byte order, and booleans use `false < true`. On each of these three families the relation $x \preceq y$ defined by a non-greater result is reflexive, transitive, and total. Its induced numeric equivalence classes are exact-value classes, so the numeric relation is a total preorder rather than representation equality.

### Outside the domain

Comparison returns `None` when either numeric value is NaN, when values come from different families, or when a nonnumeric value is neither a string nor a boolean pair. An invalid production numeric carrier returns `InvalidNumericRepresentation` rather than an ordering and is outside the finite reference carrier.

### Definitions used

A total preorder is reflexive, transitive, and total; antisymmetry is not required. The exact numeric key is the normalized key of [L-keys-and-registration-8](#P-keys-and-registration-8).

### Proof

1. Numeric-key matching places negative infinity, finite exact decimals, and positive infinity in a lexicographic three-part order and removes NaN. This is a total order on normalized keys.
2. Pulling that order back along normalization gives a total preorder on numeric values; two representations of one exact value may be equivalent.
3. UTF-8 byte strings and booleans each carry their standard total order. The match arms return precisely those orders.
4. Every cross-family and unsupported case reaches `None`, proving the domain boundary.

### Tests

- Differential test: `sort_preorder_and_adjacent_descent_match_the_reference` in `panproto-inst::reference_keys`
- Differential test: `randomized::sort_order_and_adjacent_descent_match_on_generated_words` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-12"></a>

## A sort-key sequence is ordered exactly when no adjacent pair descends

Used at [A sort-key sequence is ordered exactly when no adjacent pair descends](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-12).

### Statement

For values $(x_1,\ldots,x_n)$, the reference `key_order` returns `Some(true)` exactly when `sort_order(x_i, x_{i+1})` is defined and not greater for every adjacent pair. It returns `Some(false)` exactly when every adjacent comparison is defined and at least one adjacent pair descends, and `None` when any adjacent pair is incomparable, even if an earlier pair descends. Production returns the corresponding `Ok(Some(_))` or `Ok(None)` value. Empty and singleton sequences are ordered.

### Outside the domain

There is no separate refusal value on the well-formed reference carrier beyond `None` for an incomparable adjacent pair. An invalid production numeric carrier instead returns `InvalidNumericRepresentation`. Comparability need not be checked between nonadjacent elements because transitivity from [L-keys-and-registration-11](#P-keys-and-registration-11) extends adjacent order to the whole sequence.

### Definitions used

An *adjacent descent* is an index $i$ with `sort_order(x_i, x_{i+1}) = Greater`. Rust's `windows(2)` is empty when the sequence has fewer than two elements.

### Proof

1. The function maps every adjacent window to `Some(!order.is_gt())` or propagates `None` from `sort_order`.
2. Its fold starts at true and conjoins every defined Boolean. Conjunction is true exactly when no element is false and false when at least one descent occurs.
3. `Option` propagation makes any incomparable pair return `None`. The empty fold returns its true identity.

### Tests

- Differential test: `sort_preorder_and_adjacent_descent_match_the_reference` in `panproto-inst::reference_keys`
- Differential test: `randomized::sort_order_and_adjacent_descent_match_on_generated_words` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-13"></a>

## Target sets are nonempty, distinct, and signature-compatible

Used at [Target sets are nonempty, distinct, and signature-compatible](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-13).

### Statement

For a sequence of target-set members `(vertex, key, arity, equality)`, `target_set` returns true exactly when the sequence is nonempty, no `(vertex, key)` pair repeats, the first member's equality vector has one entry per part, and every member has the first member's arity and equality vector. The schema-level `validate_declarations` operation does not call this helper. It instead requires (i) an id distinct from every vertex id, (ii) at least one member, and (iii) member keys that exist, do not repeat, have the declared scope, have a well-formed equality vector (empty, or one entry per part), have a role other than `Index`, and share the first valid member's effective signature. Production and the reference flag the same members.

### Outside the domain

The Boolean helper returns false for an empty or incompatible sequence. Schema validation records `TargetSetNameClash` for an id collision and `EmptyTargetSet` for an empty sequence. It records one `TargetSetMemberMismatch` for each absent, repeated, `Index`-role, scope-incompatible, malformed-equality, arity-incompatible, or equality-incompatible member, in target-set and member declaration order. A member key with one part and two equality entries thus yields `EqualityArity` from the key pass and `TargetSetMemberMismatch` from the set pass.

### Definitions used

The *signature* of a member key is its part count and effective equality vector. Its effective vector is the declared nonempty vector, or one `Representation` entry per part when the declaration is empty; a declared vector of the wrong length gives the key no signature. An `Index` key promises no uniqueness and resolves no pair, so it is never a member of a key over several vertices.

### Proof

1. The helper obtains the first signature with `first`; absence returns false. A set cardinality comparison gives pairwise distinctness, and an all-quantifier gives signature compatibility.
2. Schema validation walks ordered target sets. It checks the name clash before member checks, then maintains a set of member pairs and the first valid signature.
3. A member is valid precisely when lookup succeeds, its role is not `Index`, its pair is new, its scope agrees, it has a signature, and that signature agrees. Only a member valid apart from agreement anchors the signature. The negation appends `TargetSetMemberMismatch` naming the member, proving completeness and order for declared members.
4. The schema validator tests emptiness before the member loop and emits `EmptyTargetSet`, then skips the loop. Thus an empty declaration has one typed defect and no arity or member error.

### Tests

- Differential test: `target_sets_match_on_the_complete_local_predicate` in `panproto-schema::reference_keys`
- Differential test: `target_set_members_need_a_well_formed_equality_and_a_resolving_role` in `panproto-schema::reference_keys`
- Differential test: `randomized::target_set_admission_matches_on_generated_member_words` in `panproto-schema::reference_keys`

<a id="P-keys-and-registration-14"></a>

## XML non-CDATA equality has one normalization kernel

Used at [XML non-CDATA equality has one normalization kernel](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-14).

### Statement

`xml_noncdata(s)` replaces each maximal nonempty run of U+0020 by one U+0020 and removes U+0020 from both ends. XML attribute processing has already replaced TAB, CR, and LF before this key function runs, so this kernel preserves those code points if they nevertheless occur in its direct string input. It preserves every other Unicode scalar unchanged. The function is idempotent, and two strings are equivalent under XML non-CDATA equality exactly when their normalized strings are equal.

### Outside the domain

There is none for UTF-8 strings. TAB, CR, LF, nonbreaking space, and every character other than U+0020 are ordinary content at this layer and are not collapsed.

### Definitions used

The implementation splits on U+0020, removes empty pieces, and joins the remaining pieces with one U+0020. Idempotence means $N(N(s))=N(s)$.

### Proof

1. Splitting creates one piece between successive U+0020 runs and empty pieces at a run or endpoint. Filtering empties removes every run and endpoint occurrence.
2. Joining inserts exactly one U+0020 between successive nonempty pieces and changes no character inside a piece, which gives the stated normal form.
3. A normalized output has neither endpoint U+0020 nor adjacent U+0020. Repeating the same operation thus leaves it fixed.
4. The `XmlNonCdata` string branch compares these outputs, so its kernel is equality of normal forms.

### Tests

- Differential test: `xml_kernel_executes_the_exact_key_carrier` in `panproto-inst::reference_keys`
- Differential test: `randomized::key_kernels_and_typed_refusals_match_on_generated_pairs` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-15"></a>

## Valid declarations satisfy every rule and encode without collisions

Used at [Accepted declarations](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-15).

### Statement

The complete key, target-set, and reference declaration carrier is valid exactly when the independent `validate_declarations` function returns `Ok(())`. Key ids are unique per vertex, equality arity is exact, and sort keys have a unique ordered carrier from their `Within` scope. A repeated key id contributes one duplicate defect, regardless of how many later declarations repeat it. Target sets are nonempty and satisfy the schema-level member conditions in [L-keys-and-registration-13](#P-keys-and-registration-13). A reference whose resolving key, or any member key of its target set, has role `SortKey` or `Index` is refused with `KeyNotResolvable`, under either `on_unresolved` policy; no reference resolves through an `Index` key. Every reference names a present target of matching arity and a compatible edge. A reference with no explicit target key selects the first declared `Primary` key; a key-value reference with neither resolves through the empty key, so a nonempty source is refused as an arity mismatch against zero parts. A target-set virtual edge starts at the reference holder and expands to a declared edge for every member. Inline references redirect through a target set. Variable binders name identifier keys of the target vertex itself and use one binding mode. A target set is no vertex and declares no key, so a variable reference to a set names no binder and is refused as an unknown target, and a variable reference whose named `target_key` is absent is refused the same way although its binder would resolve it. For text constraints, standoff lengths are not inclusive; fragmented standoffs are many-valued over an ordered holder edge; guarded partitions have distinct representation values; referenced text and scope-via chains are typed and acyclic; and target-set references carry no redundant per-vertex key. A referenced-text declaration is invalid when any reachable suffix repeats a reference, including when it enters a cycle that does not contain the starting declaration. The production validator agrees on this declaration-local predicate and additionally checks that named vertices, paths, positional carriers, scope ancestors, and protocol-required edges exist in the production schema. Each validator returns every defect in its domain in deterministic declaration order and with the stated multiplicity. A reference to a target set whose only member key is missing yields `TargetSetMemberMismatch` followed by `UnknownTarget`; source arity is not inspected without a resolvable target. Canonical schema bytes distinguish every valid declaration in this carrier whose guard values all have canonical bytes.

### Outside the domain

An invalid carrier returns the nonempty ordered defect vector. Named SQL collation behavior at instance level is outside declaration validity; its name remains part of canonical bytes. Production fields absent from the finite reference carrier are outside the injectivity claim. So is a declaration with a guard value that has no canonical bytes, such as an ill-formed `Temporal`: `validate_declarations` does not test for it, and the writer encodes every such value as the empty string.

### Definitions used

The independent declaration errors are `EqualityArity`, `DuplicateKeyId`, `TargetSetNameClash`, `EmptyTargetSet`, `TargetSetMemberMismatch`, `SortKeyNotOrdered`, `KeyNotResolvable`, `UnknownTarget`, `ReferenceArity`, `InlineRequiresRedirect`, `InlineRequiresTargetSet`, `LengthInclusive`, `InvalidFragments`, `DuplicateGuard`, `EdgeMismatch`, `TargetSetHasKey`, `VariableBinderInvalid`, `BinderModeConflict`, `TextReferenceInvalid`, and `ScopeViaInvalid`. Production splits `UnknownTarget` into `UnknownTarget` and `UnknownTargetKey`, renames `VariableBinderInvalid` to `BinderNotIdentifier` and `ReferenceArity` to `ArityMismatch`; and adds `UnknownVertex`, `PathDoesNotResolve`, `PositionNotOrdered`, `EdgeRequired`, and `WithinNotAncestor` for the graph-aware checks. These substitutions yield the 26 public `KeyRefError` variants. Representation equality determines duplicate guard values.

### Proof

1. `validate_declarations` appends results from key, target-set, reference, binder-mode, and guard passes in that order and returns success exactly when the vector is empty.
2. Each pass traverses ordered maps and stored sequences and appends the defect corresponding to the negation of one condition in the Statement. A repeated-id set limits duplicate diagnostics to one per id. Reference validation independently exercises all five key roles, checks the virtual edge's holder before its member expansions, and selects the first `Primary` key when no target key is named. It first reports a redundant target-set key and, for a variable reference to a vertex, a missing named target key. It then checks the resolving target, recording a separate unknown-target defect when the binder is missing. Only a missing resolving target stops the remaining target-dependent checks; a missing named key does not stop them when the variable binder resolves.
3. The text-reference helper carries the active suffix through recursion, so every reachable repeated node is rejected. The scope-via helper similarly follows its named chain with a visited set. Thus both accept exactly the typed acyclic chains described above.
4. Canonical writing gives every declaration sum a distinct tag, every collection a length, every map a canonical order, and every optional extension a marker that the bytes following its absence cannot begin with. The unique-decoding argument of [L-keys-and-registration-3](#P-keys-and-registration-3) thus applies to this declaration subcarrier.

### Tests

- Differential test: `extended_declaration_bytes_match_reference_on_every_sum_variant` in `panproto-schema::reference_keys`
- Production test: `declaration_validation_matches_reference_on_every_common_refusal` in `panproto-schema::reference_keys`
- Differential test: `target_set_references_check_every_member_key_role` in `panproto-schema::reference_keys`
- Differential test: `extension_markers_separate_the_audit_counterexample` in `panproto-schema::reference_keys`
- Differential test: `declaration_bytes_decode_back_on_every_extension_combination` in `panproto-schema::reference_keys`
- Differential test: `randomized::extension_declarations_match_and_decode_on_generated_pairs` in `panproto-schema::reference_keys`
- Differential test: `randomized::key_and_reference_admission_match_on_generated_coordinates` in `panproto-schema::reference_keys`
- Differential test: `independent_named_key_binder_and_target_set_defects_preserve_multiplicity` in `panproto-schema::reference_keys`
- Differential test: `canonical_declaration_bytes_preserve_raw_key_order_and_primary_selection` in `panproto-schema::reference_keys`

<a id="P-keys-and-registration-16"></a>

## Index keys never resolve references, and null-match mode determines occurrences

Used at [Index keys never resolve references, and null-match mode determines occurrences](https://panproto.dev/book/correctness/keys-and-registration.html#L-keys-and-registration-16).

### Statement

A reference whose resolving key has role `Index` is refused at declaration with `KeyNotResolvable` under both `on_unresolved` policies, so no schema that resolution accepts holds one and no pair is derived through an `Index` key. For a composite referencing tuple, `NullMatch::Simple` creates a resolution occurrence exactly when every part is non-NULL, while `NullMatch::Full` creates one exactly when at least one part is non-NULL. Thus an all-NULL tuple is absent under both modes; a partly NULL tuple is absent under `Simple` and unresolved under `Full`; and an all-present tuple is resolved or dangling according to the declared target key.

### Outside the domain

The law does not assert uniqueness for an `Index` key. A `Complement` reference through an `Index` key is refused like any other, with the typed refusal above. The law also does not implement `MATCH PARTIAL`, which is a typed protocol refusal before resolution.

### Definitions used

A *resolution occurrence* is a holder element together with the tuple read from the reference's declared source parts. An absent occurrence produces neither a pair nor a dangling record. An unresolved occurrence produces a dangling record containing the complete tuple, including its NULL parts.

### Proof

1. Declaration validation refuses every reference whose resolving key has role `Index` ([L-keys-and-registration-15](#P-keys-and-registration-15)), whatever its `on_unresolved` policy, and resolution compiles only declarations that pass it. Thus no value equality, including equality of two absent index fields, can derive a pair through that role.
2. Under `Simple`, the occurrence filter is conjunction over the tuple's non-NULL tests. Under `Full`, it is disjunction. These formulas give the three null cases in the Statement.
3. The filtered occurrences enter the ordinary target lookup. An equal all-present tuple derives one pair; an unequal all-present tuple is dangling. A partly NULL tuple enters that lookup only under `Full`, where it is necessarily dangling against an all-present target.
4. The production/reference differential observes pairs and complement records through the complete `TreeToGraph` resolution operation. It does not infer these outcomes from a separate Boolean helper.

### Tests

- Differential test: `composite_foreign_key_null_matching_uses_real_resolution_occurrences` in `panproto-io::reference_resolution`
- Production test: `index_fields_never_resolve_targets` in `panproto-io::reference_resolution`
- Differential test: `randomized::index_refusal_matches_under_generated_unresolved_policy` in `panproto-io::reference_resolution`
- Differential test: `randomized::null_match_outcomes_match_on_generated_existing_occurrences` in `panproto-io::reference_resolution`
