# Trees, tables and graphs

panproto stores data as a tree, a graph or a table. This page says when data in one form can be written in another and read back unchanged. Every tree with sound references has a graph form, and so does every table. A graph has a tree form or a table form only under the conditions listed below.

## A tree and its graph

Take a sentence with two words. The sentence is node 0, the words are nodes 1 and 2, and one **arc** runs from the sentence to each word. The tree also has a **fan**, which is one labelled link between several nodes. This fan is called `agreement`. Its parent is the sentence, and its children are the two words, under the labels `subject` and `verb`.

```rust
use panproto_inst::segment::canonical_winstance_bytes;
use panproto_inst::{Fan, GInstance, Node, NodeShape, WInstance};
# use panproto_schema::Edge;
# use std::collections::HashMap;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let word = |name: &str| Edge {
#     src: "sentence".into(),
#     tgt: "word".into(),
#     kind: "prop".into(),
#     name: Some(name.into()),
# };
let tree = WInstance::new(
    HashMap::from([
        (0, Node::new(0, "sentence")),
        (1, Node::new(1, "word")),
        (2, Node::new(2, "word")),
    ]),
    vec![(0, 1, word("first")), (0, 2, word("second"))],
    vec![Fan::new("agreement", 0).with_child("subject", 1).with_child("verb", 2)],
    0,
    "sentence".into(),
);

let (graph, _) = GInstance::from_wtype_embedded(&tree, None)?;
// The three nodes and one for the fan; two arcs and three edges of the fan.
assert_eq!((graph.nodes().len(), graph.edges().len()), (4, 5));
assert_eq!(graph.nodes()[&3].shape, NodeShape::HyperEdge);

let back = graph.to_wtype(0)?;
assert_eq!(canonical_winstance_bytes(&back), canonical_winstance_bytes(&tree));
# Ok(())
# }
```

The graph has no separate place for a fan, so the fan becomes node 3. Reading the graph as a tree with root 0 returns the original tree, which the example checks by comparing [canonical bytes](#canonical-bytes).

## Trees and graphs

<a id="L-representation-1"></a>
**Every tree with sound references has one graph form.** Suppose that each node is stored under its own id, that every arc and fan refers to nodes that exist, that no node has two parent arcs, and that the tree does not itself use the shape or the edge kinds reserved for fans. Then [`GInstance::from_wtype_embedded`](https://docs.rs/panproto-inst/latest/panproto_inst/ginstance/struct.GInstance.html) returns the following graph, unless the node or edge ids run out.

- Each node keeps its id and its data.
- The arcs become edges 0, 1, 2 and so on, in their order.
- Each fan becomes a new node, with an id above all node ids of the tree. It has one edge of kind `hyper_parent` to its parent and one edge of kind `hyper_label` to each child, in the order of the labels.

The conversion runs through the arcs and then the fans in a fixed order, so it has one result. It does not check that every node can be reached from the root. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-1).

<a id="L-representation-2"></a>
**A graph has a tree form under six conditions.** Reading a graph as a tree with a given root succeeds when all six hold, and is refused when any one fails.

1. The root exists and is not a fan node.
2. Every edge joins two nodes of the graph and has no position.
3. Apart from the edges of fans, no edge enters the root and each other node has at most one incoming edge.
4. Every node other than a fan node is reached from the root.
5. Each fan node has the edges described above, with the labels that the conversion from a tree would write, and carries no data of its own.
6. No other node has an edge of a kind reserved for fans.

Conditions 1 to 4 say that the graph without its fans is a rooted tree, and the last two say that the fans could have come from a tree. The refusal is `NotATree` with a [`NotTreeReason`](https://docs.rs/panproto-inst/latest/panproto_inst/ginstance/enum.NotTreeReason.html), or `MissingRoot` if the root does not exist. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-2).

<a id="L-representation-3"></a>
**A tree that is converted to a graph and back is unchanged, provided that it is rooted.** This follows from the two statements above. A tree is **rooted** when its root is a node without a parent and every node is reached from it. If the root is missing or has a parent, or if some node is not reached, the graph form exists and reading it back is refused. In the other direction, a graph that is read as a tree and converted again can receive different ids for its edges and fan nodes. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-3).

## Tables and graphs

<a id="L-representation-6"></a>
**Every table has one graph form.** Row $r$ of a table $t$ becomes node $r$, anchored at $t$, with the cells of the row as its fields. Each pair of rows in a relation becomes an edge with that relation as its label. Edges are numbered from 0 in the order of the pairs. The only refusal is that the edge ids run out, since an [`FInstance`](https://docs.rs/panproto-inst/latest/panproto_inst/functor/struct.FInstance.html) cannot be built with a pair that refers to a missing row. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-6).

<a id="L-representation-7"></a>
**A graph has a table form over a schema under five conditions.** `try_to_finstance` succeeds when all five hold, and is refused when any one fails.

1. Every node is a plain node with fields only, and no field holds a list or a record.
2. Every edge has a label from the schema, joins nodes at the two ends of that label, and has no position or reserved kind.
3. No two edges have the same label and the same two ends.
4. A node has at most one edge of each reference that the schema declares single-valued.
5. A node has an edge of each reference that the schema declares required.

When the conditions hold, each node gives one row and each edge gives one pair, and the edge ids are forgotten. A table that is converted to a graph and back is thus unchanged if its cells hold no lists or records and it meets conditions 4 and 5. The refusal carries a [`NotTableReason`](https://docs.rs/panproto-inst/latest/panproto_inst/ginstance/enum.NotTableReason.html). [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-7).

## Fans in a graph

<a id="L-representation-8"></a>
**The check of a fan node returns every fault, in a fixed order.** A fan node should have exactly one `hyper_parent` edge, at most one `hyper_label` edge for each label, and no other edge in either direction. When a schema is given, it should also declare the hyper-edge and each label. `FanDomain::violations_at` lists all the departures from this at one node, and [`FanViolation`](https://docs.rs/panproto-inst/latest/panproto_inst/fan_violation/enum.FanViolation.html) describes each kind. For a node that is not a fan node, it lists the edges of reserved kinds that leave the node. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-8).

## Canonical bytes

<a id="L-representation-4"></a>
**Equal canonical bytes mean equal data.** A tree, graph or table has a **canonical** byte string when every value in it has [canonical bytes](./values.md). The nodes, edges and rows are written in a fixed order. For tables, and for graphs whose nodes are stored under their own ids and whose edges join nodes of the graph, decoding the bytes returns the value, so two values with the same bytes are equal. For trees, this holds for a tree with sound references and exactly one node without a parent. Its bytes do not record the order of the fans or the stored root, so two trees with the same bytes are equal up to these. A decoder accepts only byte strings that the writer can produce. The writers are part of panproto, and the decoders that the proof uses belong to the reference model. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-4).

<a id="L-representation-5"></a>
The record that ties a [complement](../glossary.md#complement) to its lens and its two schemas also has one byte layout, and different records have different bytes. [Layout and proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/representation.md#P-representation-5).

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). The exhaustive comparisons with production are very small, so the general statements rest on the proofs and the random cases.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Tree to graph](#L-representation-1) and [back](#L-representation-3) | reference model | two trees with two nodes and no fan; fixed examples with fans and refusals | trees of up to six nodes, with at most one fan | every change |
| [Graph to tree](#L-representation-2) | reference model | eight graphs with at most two nodes and one edge; fixed examples of refusals | graphs of up to five nodes and eleven edges | every change |
| [Table to graph](#L-representation-6) | reference model | two tables with at most one row | tables of up to six rows | every change |
| [Graph to table](#L-representation-7) | reference model | the same eight graphs; fixed examples of refusals | graphs of up to five nodes and eleven edges | every change |
| [Fan faults](#L-representation-8) | reference model | the same eight graphs; fixed examples of faults | one node of each random graph | every change |
| [Canonical bytes](#L-representation-4) | reference model | the graphs, tables and trees above | the random graphs, tables and trees above | every change |
| [Record of a complement](#L-representation-5) | reference model | fixed examples | random digests | every change |

## Limits

- When a graph fails several conditions, production and the reference model agree that it is refused and may give different reasons. `try_to_wtype`, which finds the root itself, can also give a different reason from `to_wtype`.
- A row whose cell holds a list or a record has a graph form that cannot be read back as a table.
- The byte guarantee for trees needs the conditions stated with it. Two trees whose nodes are stored under the wrong ids can have the same bytes and differ.
