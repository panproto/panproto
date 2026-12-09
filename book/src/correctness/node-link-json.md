# Node-link JSON

Node-link JSON writes a graph instance as two JSON lists: its nodes, each with its anchor, value and metadata, and its edges, each with its endpoints and the schema edge it instantiates. It is the form [`to_node_link_json`](https://docs.rs/panproto-inst/latest/panproto_inst/fn.to_node_link_json.html) gives a [`GInstance`](https://docs.rs/panproto-inst/latest/panproto_inst/ginstance/struct.GInstance.html), and the `nodelink` protocol (alias `node-link`) reads and writes it. This page states the vocabulary member by member, how numbers and strings are read and printed, what the reader refuses and in which order, what the writer prints, and the laws the reader and the writer satisfy.

## The protocol

The text is [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) JSON. The protocol declares a graph syntactic shape and a graph semantic shape, the constrained multigraph schema theory `ThNodeLinkSchema` and the instance theory `ThNodeLinkInstance`, and reads no schema documents: a document carries data and no schema, and it is read under a schema built in code, whose vertices anchor its nodes and whose edges its edges instantiate. The graph codec, [`NodeLinkCodec`](https://docs.rs/panproto-io/latest/panproto_io/nodelink/struct.NodeLinkCodec.html), is registered by `default_registry` in every build; it needs no grammar.

## The vocabulary

A document is an object with two members, both required: `nodes`, an array of nodes, and `edges`, an array of edges. In the tables, a member marked optional may be left out, and reads as the default given.

| Node member | Required | Form |
|---|---|---|
| `id` | yes | an id: an integer from 0 to 2^32 - 1 |
| `anchor` | yes | a string: the schema vertex (for a fan node, the hyper-edge) it is anchored to |
| `extra_fields` | yes | an object of values |
| `value` | no, default `null` | `null` (no value), or a presence: `"Null"`, `"Absent"` or `{"Present": value}` |
| `discriminator` | no, default `null` | `null` or a string |
| `position` | no, default `null` | `null` or an id |
| `shape` | no, default `{"kind": "plain"}` | an object whose `kind` is `plain`, `list`, `xml_text_segment`, `hyper_edge`, or `xml_element` with a string `tag` |
| `annotations` | no, default `{}` | an object of values |

| Edge member | Required | Form |
|---|---|---|
| `id` | yes | an id |
| `src`, `tgt` | yes | ids of listed nodes |
| `edge` | yes | the schema edge: an object with strings `src`, `tgt` and `kind`, and `name`, `null` or a string, optional with default `null` |
| `position` | no, default `null` | `null` or an id |

A value is the string `"Null"` or an object of exactly one member, whose name is the variant and whose value is its payload:

| Variant | Payload |
|---|---|
| `Bool` | `true` or `false` |
| `Int` | an integer from -2^63 to 2^63 - 1 |
| `Float` | a number, or one of the strings `"NaN"`, `"-NaN"`, `"Infinity"`, `"-Infinity"`, or `"NaN:0x"` followed by the sixteen lowercase hexadecimal digits of the bits of any NaN other than the two named ones |
| `Str`, `CidLink`, `Token` | a string |
| `Bytes` | an array of integers from 0 to 255 |
| `Blob` | an object with strings `ref_` and `mime` and an integer `size` from 0 to 2^64 - 1 |
| `Opaque` | an object with a string `type_` and an object of values `fields` |
| `Unknown` | an object of values |
| `List` | an array of values |
| `LabeledNull` | an integer from 0 to 2^64 - 1 |
| `Decimal`, `BigInt`, `Temporal` | the record its own type's deserializer reads |

`"NaN"` is the quiet NaN with no payload (bits `0x7ff8000000000000`) and `"-NaN"` the same NaN with the sign set, so every float, NaNs included, is read back bit for bit, and each has exactly one spelling.

Nothing else is read. A member the tables do not list, `{"Null": null}` for the `Null` value, an array standing for an object, and every other form a general-purpose deserializer might accept are refused, so that two readers of the vocabulary read the same documents.

## Numbers and strings

RFC 8259 leaves the range and precision of numbers to the implementation (Sec 6). A number is read by its spelling: an integer spelling (no fraction, no exponent) without a sign is an unsigned integer when it is below 2^64, and one with a sign is a signed integer when its magnitude is from 1 to 2^63; every other number, `-0` included, is a float, the binary64 float nearest its value. An id, an unsigned integer and a byte must be unsigned integers in range, and an `Int` an unsigned integer below 2^63 or a signed integer; so `1.0`, `1e0` and `-0` are not ids or integers. A `Float` takes any number, an integer read as the float nearest it. A number whose value is beyond the range of binary64 floats is refused with the text, since no float holds it.

Strings are read by RFC 8259 Sec 7, an escaped unpaired surrogate refused. A leading byte order mark is skipped (Sec 8.1).

## What the reader reads and refuses

The reader reports the first fault in this order:

| Step | Input | Refusal |
|---|---|---|
| 1 | Bytes that are not one JSON text | `ParseInstanceError::Json` |
| 1 | An object naming a member twice, at the first repeat in the text | `ParseInstanceError::DuplicateMember`, with the name and its byte offset |
| 1 | A number beyond the range of binary64 floats | `ParseInstanceError::Json` |
| 2 | A member its object may not have | `UnknownMember`, with its path |
| 2 | A required member its object lacks | `MissingMember`, with its path |
| 2 | A member or entry without its form | `Form`, with its path and the form it should have |
| 2 | A `Decimal`, `BigInt` or `Temporal` payload its own type refuses | `Payload` |
| 3 | A node id listed twice, in document order | `DuplicateNode` |
| 3 | An edge id listed twice, then an edge naming an unlisted `src`, then `tgt`, edge by edge in document order | `DuplicateEdge`, `DanglingEdge` |
| 4 | A node anchored to no vertex of the schema (a fan node, shape `hyper_edge`: to no hyper-edge), in ascending id order | `UnknownAnchor` |
| 4 | An edge, in ascending id order, of kind `hyper_parent` or `hyper_label` that does not leave a fan node, or of any other kind that instantiates no schema edge | `UnknownEdge` |
| 4 | Such an edge joining nodes not anchored to its schema edge's `src` and `tgt` | `EndpointMismatch` |

The refusals of steps 2 to 4 are a [`ParseInstanceError::NodeLink`](https://docs.rs/panproto-io/latest/panproto_io/error/enum.ParseInstanceError.html) carrying a [`NodeLinkReadError`](https://docs.rs/panproto-io/latest/panproto_io/nodelink/enum.NodeLinkReadError.html). Step 2 checks an object in a fixed order, so the fault it reports does not depend on the order the document lists members in: first the least member name, by bytes, that the object may not have; then the first required member, in ascending order, that it lacks; then each member it has, in ascending order. Arrays are checked entry by entry, and `edges` before `nodes`. A shape checks its `kind` (missing, then not a kind) before its other members, since the kind decides which members it may have. A path starts at `$` and adds `.name` for a member and `[i]` for an entry, so `$.nodes[0].value.Present.Int` is the payload of the first node's `Int` value. The forms are named `an object`, `an array`, `a string`, `null or a string`, `an id`, `null or an id`, `a boolean`, `an integer`, `an unsigned integer`, `a byte`, `a float`, `a value`, `null or a presence` and `a shape kind`.

## Canonical output

[`emit_graph`](https://docs.rs/panproto-io/latest/panproto_io/registry/struct.ProtocolRegistry.html#method.emit_graph) and [`nodelink::write`](https://docs.rs/panproto-io/latest/panproto_io/nodelink/fn.write.html) first check the graph against the schema by step 4, refusing with an [`EmitInstanceError::NodeLink`](https://docs.rs/panproto-io/latest/panproto_io/error/enum.EmitInstanceError.html) carrying the same [`NodeLinkSchemaFault`](https://docs.rs/panproto-io/latest/panproto_io/nodelink/enum.NodeLinkSchemaFault.html), and then print the canonical text: compact JSON, with no whitespace and no line ending; nodes and edges in ascending id order; every member written, a default included; and the members of every object in ascending order by bytes.

A string is written with `"` and `\` escaped by a backslash; backspace, tab, line feed, form feed and carriage return as `\b`, `\t`, `\n`, `\f` and `\r`; every other character below U+0020 as `\u00` and two lowercase hexadecimal digits; and every other character, U+007F and U+2028 included, as itself.

A finite float is written from its shortest round-tripping digits `d`, `n` of them, and the position `k` of the decimal point relative to the first digit (the float is `0.d` times `10^k`):

| Case | Written as | Example |
|---|---|---|
| `n <= k <= 16` | `d`, `k - n` zeros, `.0` | `1000000000000000.0` |
| `0 < k < n` | `d` with a point after its first `k` digits | `1234.5678` |
| `-5 < k <= 0` | `0.`, `-k` zeros, `d` | `0.00001` |
| otherwise | `d` with a point after its first digit when `n > 1`, `e`, then `k - 1` with its sign, `+` included | `1e+16`, `1e-6`, `1.7976931348623157e+308` |

A negative float, negative zero included, has a leading `-`. Every printed float reads back as itself.

## Conformance set

No standard test suite exists for this vocabulary. The set under `crates/panproto-io/tests/fixtures/conformance/nodelink` is built from the rules this page cites, and its `MANIFEST` records, for each file, the rule it exercises and its source: RFC 8259's whitespace, byte order mark, string escapes, number spellings, unique names, trailing separators, unpaired surrogates and number range, and the vocabulary's members, defaults, value variants, non-finite floats, shapes, fans, parallel edges, refusals and schema rule. Each positive case lists the canonical text it reads as, computed with Python's `json` module independently of the codec, and each negative case the refusal it draws (`conformance_nodelink.rs`). All 28 cases pass, and the set declares no limit.

## Node-link documents read as the page defines them {#L-node-link-json-1}

### Statement

For a document $d$ of the bounded scope, write $R(d)$ for `read(d, S)` under the scope's schema $S$. When $R(d)$ is a graph, the `nodelink` codec reads $d$ as exactly that graph: the same nodes with the same anchors, values (every float by its bits), discriminators, extra fields, positions, shapes and annotations, and the same edges by id with the same endpoints, schema edges and positions. When $R(d)$ is a refusal, the codec refuses $d$ with the refusal of the same kind and, where the kind carries them, the same member name, path, form, ids and endpoint.

### Outside the domain

A text that is not one JSON text is compared by step only: the reference refuses it with `Json`, and the codec with `Json`, or with `DuplicateMember` when a repeated name comes before the syntax fault in the text. `Decimal`, `BigInt` and `Temporal` values, whose payloads their own types read, are not modelled, and a document holding one is outside the domain. Nesting deeper than 128 levels, which the codec refuses before reading, is not in the scope.

### Definitions used

$R$ reads the text with the reference's own RFC 8259 reader, finds the first repeated name in text order, then a number out of range, then checks the vocabulary by the order of step 2 into the reference's own value, node and edge types, then the ids, then the schema rule. The scope $S$ has vertices `a` and `b`, the hyper-edge `h`, and the schema edges `a -prop x-> b` and `a -item-> a`. The documents are the 24 texts of `JSON_LEVEL` (texts that are not JSON, repeated names at the top and nested, numbers out of range, a byte order mark, whitespace, escapes, number classes, an unpaired surrogate), the canonical texts of the 56 graphs of the writing scope and the 8 graphs outside the schema, and every single mutation of the canonical text of each of the 54 graphs past the first two: each member or entry replaced by each of 24 replacements (one of each JSON kind, each number class at its bounds, and the strings and one-member objects the vocabulary gives meaning to), each member removed and each entry listed twice, and each object given a member before and a member after every name of the vocabulary, 78,488 documents in all, 78,487 of them inside the domain.

### Proof

1. Step 1. The codec checks the text with the crate's lossless JSON reader, which refuses a syntax fault, an unpaired surrogate and a repeated name at the point it meets them, and then parses it with `serde_json`, which refuses a number out of range. The reference parses the whole text, then looks for repeated names in text order, then for a number out of range. On a text that is JSON, the first repeated name in text order is the first the codec meets, and a number out of range is refused by both only when no name repeats.
2. Numbers. `serde_json` reads an integer spelling without a sign below 2^64 as an unsigned integer, one with a sign and a magnitude from 1 to 2^63 as a signed integer, and every other number as a float, `-0` included; the forms of step 2 test the same classes, so the reference's classes decide the same forms.
3. Step 2. The codec's check and the reference's both take an object's unknown names, then its missing required names, then its members, in ascending byte order, arrays entry by entry and `edges` before `nodes`, and test each member against the same form, so the first fault and its path agree.
4. Step 3. The codec builds the graph with serde's derived deserializers, which on a document that passed step 2 read every member as the tables state, then inserts the nodes and the edges in document order, refusing a repeated id and then a missing `src` and `tgt`; the reference does the same.
5. Step 4. Both check the nodes in ascending id order and then the edges, with the same rule.
6. The exhaustive differential checks the agreement on all 78,488 documents, and the property differential on 4,096 generated floats (any bits) and strings.

### Executable counterpart

- Law ID: `node-link-json.reading`
- Reference: `panproto_reference::pages::node_link_json::read`
- Enumerator: `panproto_reference::enumerate::node_link_json::documents; bound: documents=78,488`
- Exhaustive differential test: `node_link_documents_read_as_the_reference_on_every_bounded_document; command: cargo nextest run -p panproto-io --test reference_node_link_json --no-tests=fail -E 'test(=node_link_documents_read_as_the_reference_on_every_bounded_document)'`
- Property differential test: `randomized_floats_and_strings_write_and_read_as_the_reference; command: cargo nextest run -p panproto-io --test reference_node_link_json --no-tests=fail -E 'test(=randomized_floats_and_strings_write_and_read_as_the_reference)'`
- Reference test: `node_link_refusals_follow_the_order_the_page_states; command: cargo nextest run -p panproto-reference --test node_link_json --no-tests=fail -E 'test(=node_link_refusals_follow_the_order_the_page_states)'`
- Reference test: `the_node_link_scopes_have_their_closed_form_counts; command: cargo nextest run -p panproto-reference --test node_link_json --no-tests=fail -E 'test(=the_node_link_scopes_have_their_closed_form_counts)'`
- File: `crates/panproto-io/src/nodelink.rs`
- File: `crates/panproto-io/src/json_pathway.rs`
- File: `crates/panproto-inst/src/ginstance/nodelink.rs`
- File: `crates/panproto-reference/src/pages/node_link_json.rs`

## The writer prints the canonical node-link text {#L-node-link-json-2}

### Statement

For every graph $g$ of the bounded scope, the `nodelink` codec writes $g$ under $S$ as exactly the text `write(g, S)`, the canonical text of the section above; and for every graph outside $S$ of the scope, the codec refuses with the schema fault the reference gives.

### Outside the domain

Graphs holding `Decimal`, `BigInt` or `Temporal` values are not modelled.

### Definitions used

The reference prints each value, presence, shape, node and edge from its own types, strings by the escaping rule and finite floats by the printing rule, with the shortest round-tripping digits taken from Rust's `{:e}` formatting. The scope is the empty graph, a graph with a node, an edge and positions at 2^32 - 1, and one graph for each of 54 values: every variant of the domain, `Int` at its bounds, 21 finite floats (both zeros, each side of every case of the printing rule, the least subnormal and normal floats and the greatest finite float), 6 non-finite floats (both infinities, both named NaNs, a signalling NaN and a negative NaN with a payload), 6 strings covering every escape, other control characters and characters past ASCII, and nested lists, maps and opaque records. Each such graph holds the value in its first node, and by the value's index also as an extra field and an annotation, with a discriminator, a position, each shape, each presence on a second node, and a fan node with its fan edge on every other graph. Outside $S$ there are 8 graphs, one per schema fault and one where two meet.

### Proof

1. The codec writes `to_node_link_json`, whose arrays are in ascending id order and whose objects are built with ascending keys, with `serde_json`'s compact writer, which escapes strings by the rule of the section above and prints floats with the shortest round-tripping digits laid out as its table states; the reference prints the same by its own rules.
2. Both check the schema rule before printing, nodes first, so a graph outside $S$ is refused with the same fault.
3. The exhaustive differential checks equality on all 56 graphs and the 8 graphs outside the schema, and the property differential on 4,096 generated floats (any bits, so every case of the printing rule and every NaN spelling) and strings. The reference test checks the printing rule on its own examples and that every float of the scope reads back as itself.

### Executable counterpart

- Law ID: `node-link-json.canonical-writing`
- Reference: `panproto_reference::pages::node_link_json::canonical_text`
- Reference: `panproto_reference::pages::node_link_json::write`
- Enumerator: `panproto_reference::enumerate::node_link_json::graphs; bound: graphs=56`
- Exhaustive differential test: `canonical_node_link_text_matches_the_reference_on_every_bounded_graph; command: cargo nextest run -p panproto-io --test reference_node_link_json --no-tests=fail -E 'test(=canonical_node_link_text_matches_the_reference_on_every_bounded_graph)'`
- Reference test: `node_link_floats_and_strings_print_by_the_page_rule; command: cargo nextest run -p panproto-reference --test node_link_json --no-tests=fail -E 'test(=node_link_floats_and_strings_print_by_the_page_rule)'`
- File: `crates/panproto-io/src/nodelink.rs`
- File: `crates/panproto-inst/src/ginstance/nodelink.rs`
- File: `crates/panproto-reference/src/pages/node_link_json.rs`

## Every written graph reads back as itself {#L-node-link-json-3}

### Statement

For every graph $g$ of the bounded scope, reading the codec's text of $g$ under $S$ gives a graph identical to $g$: the same nodes and edges, every float by its bits, every edge by its id.

### Outside the domain

Graphs holding `Decimal`, `BigInt` or `Temporal` values are not modelled.

### Definitions used

Identity is `GInstance::identical`. The scope is the 56 graphs of the writing scope.

### Proof

1. By the writing law the text is the reference's canonical text of $g$, and the reference reads its own canonical text of every graph of the scope back as the graph (the reference test).
2. By the reading law the codec reads that text as the reference does.
3. The exhaustive differential checks the round trip on all 56 graphs directly.

### Executable counterpart

- Law ID: `node-link-json.round-trip`
- Reference: `panproto_reference::pages::node_link_json::read`
- Reference: `panproto_reference::pages::node_link_json::canonical_text`
- Enumerator: `panproto_reference::enumerate::node_link_json::graphs; bound: graphs=56`
- Exhaustive differential test: `node_link_graphs_read_back_as_written_on_every_bounded_graph; command: cargo nextest run -p panproto-io --test reference_node_link_json --no-tests=fail -E 'test(=node_link_graphs_read_back_as_written_on_every_bounded_graph)'`
- Reference test: `canonical_node_link_text_reads_back_as_its_graph_on_every_bounded_graph; command: cargo nextest run -p panproto-reference --test node_link_json --no-tests=fail -E 'test(=canonical_node_link_text_reads_back_as_its_graph_on_every_bounded_graph)'`
- File: `crates/panproto-io/src/nodelink.rs`
- File: `crates/panproto-inst/src/ginstance/nodelink.rs`
- File: `crates/panproto-reference/src/pages/node_link_json.rs`
