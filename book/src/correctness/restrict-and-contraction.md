# Restriction and contraction

When a migration drops part of a schema, the records of that schema lose the corresponding parts. *Restriction* deletes the nodes and edges that the migration does not carry forward. *Contraction* then joins the surviving nodes that were connected only through deleted ones. This page says what is deleted, what is joined, which edge joins it, and where trees and tables differ from graphs.

## A city behind an address

In the source schema a `person` has an `address`, and an address has a `city`. The target schema has no addresses, and a person has a city directly.

```rust
# use panproto_core::gat::Name;
# use panproto_core::inst::{CompiledMigration, GInstance, Node, RestrictPlan, graph_restrict_with_plan};
# use panproto_core::schema::{Edge, Protocol, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = Protocol::default();
# let edge = |src: &str, tgt: &str, name: &str| Edge {
#     src: src.into(), tgt: tgt.into(), kind: "prop".into(), name: Some(name.into()),
# };
let source = SchemaBuilder::new(&protocol)
    .vertex("person", "record", None)?
    .vertex("address", "record", None)?
    .vertex("city", "record", None)?
    .edge("person", "address", "prop", Some("address"))?
    .edge("address", "city", "prop", Some("in"))?
    .build()?;
let target = SchemaBuilder::new(&protocol)
    .vertex("person", "record", None)?
    .vertex("city", "record", None)?
    .edge("person", "city", "prop", Some("city"))?
    .build()?;
let migration = CompiledMigration {
    surviving_verts: ["person", "city"].into_iter().map(Name::from).collect(),
    ..CompiledMigration::default()
};
let record = GInstance::new()
    .with_node(Node::new(0, "person"))
    .with_node(Node::new(1, "address"))
    .with_node(Node::new(2, "city"))
    .with_edge(0, 1, edge("person", "address", "address"))
    .with_edge(1, 2, edge("address", "city", "in"));

let plan = RestrictPlan::compile(&source, &target, &migration)?;
let (view, _complement) = graph_restrict_with_plan(&record, &plan)?;
let joined: Vec<_> = view.edges_sorted().map(|(_, e)| (e.src, e.tgt, &e.edge)).collect();
assert_eq!(joined, [(0, 2, &edge("person", "city", "city"))]);
# Ok(())
# }
```

Node 1 is gone, and nodes 0 and 2 are joined by a new edge. The new edge is *synthesized*: no single source edge corresponds to it. The deleted node and the two deleted edges are kept in the *complement*, which [put](./lenses.md) uses to restore them.

## What the schemas decide

Most decisions depend on the schemas and the migration alone. [`RestrictPlan`](https://docs.rs/panproto-inst/latest/panproto_inst/restrict_plan/struct.RestrictPlan.html) makes them once, before any record is read. Write $S$ and $T$ for the source and target schemas and $m$ for the migration. A vertex of $S$ *survives* when $m$ carries it to a vertex $m(a)$ of $T$. A surviving vertex may also have a predicate, which is then tested on each node and may drop that node.

<a id="L-restrict-and-contraction-1"></a>
**Edge fates.** For valid schemas and a coherent migration, every edge $e : a \to b$ of $S$ has exactly one fate.

- If $a$ or $b$ does not survive, $e$ is dropped.
- Otherwise, if $e$ has a direct image, it is kept under that label. The direct image is the migration's explicit image for $e$. Without one, it is an edge of $T$ from $m(a)$ to $m(b)$ with the same kind and name. Without that either, it is the migration's label for the pair $(m(a),m(b))$, provided that $e$ is the only edge from $a$ to $b$.
- Otherwise, if the migration gives an expansion path from $m(a)$ to $m(b)$, $e$ is resolved as a pair, by the [precedence](#L-restrict-and-contraction-3) below. It is kept under a label, replaced by the path, or recorded as unresolved. An unresolved edge makes a restriction fail when the record contains it between two kept nodes.
- Otherwise $e$ is dropped.

A kept label joins $m(a)$ to $m(b)$ in $T$, and so does an expansion path. The compiler refuses a migration whose images do not join up, and an expansion of more than 65,536 edges. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-1).

A vertex can be passed through when it does not survive, or when it survives under a predicate that may drop its nodes. Call such a vertex *passable*. For a surviving vertex $a$, let $F_a$ be the set of passable vertices that $a$ reaches along walks whose intermediate vertices are all passable. Let $B_b$ be the set of passable vertices that reach $b$ in the same way. In the example, $F_{\text{person}}$ and $B_{\text{city}}$ both contain just `address`.

<a id="L-restrict-and-contraction-2"></a>
**Required pairs.** The plan contains the pair $(a,b)$ of surviving vertices exactly when $F_a$ and $B_b$ share a vertex. The source edges recorded for the pair are those on a walk from $a$ to $b$ through one or more passable vertices.

The plan thus has an entry for every pair of vertices that a deletion could disconnect, and for no other pair. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-2).

## Choosing the new edge

<a id="L-restrict-and-contraction-3"></a>
**Precedence.** The edge that joins a required pair with images $a'$ and $b'$ is the first of these that exists:

1. the label that the migration gives for $(a',b')$;
2. the edge of $T$ from $a'$ to $b'$, when there is exactly one;
3. the expansion path that the migration gives for $(a',b')$. Each step of the path is chosen by rules 1 and 2 alone.

If none exists, the pair is recorded as unresolved, and the plan says whether there was no edge or several. The example used rule 2. A second edge from `person` to `city`, such as `birthplace`, would have made the pair ambiguous, and the migration would have to name one. An unresolved pair does not fail the compilation. It fails a restriction whose record needs it. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-3).

The two choices differ at one point. A pair joined by contraction may take the unique edge of $T$ whatever its name. A direct edge of $S$ does so only if the migration also gives an expansion path for its pair, because otherwise rule 2 is not among the steps for a direct edge. If `person` had an edge `home` to `city` in $S$ and the only such edge in $T$ were `city`, `home` would be dropped unless the migration mapped it or gave an expansion path for the pair.

## Deleting, then joining

<a id="L-restrict-and-contraction-4"></a>
**Restriction of a graph.** Let the plan be compiled and let every *fan* of the graph be well formed. (A fan is a node that stands for one hyper-edge, with a labelled edge to each member.) A successful restriction gives the graph built by these steps:

1. Keep each node whose vertex survives and whose predicate, if any, holds. A kept node keeps its id, takes the image vertex, and has its declared field transforms applied.
2. Treat each edge between kept nodes by its fate. A kept edge keeps its id and position. Dropped and expanded edges go to the complement.
3. Join each *realized pair*, defined below, by one edge or one expansion path. Then restrict the fans.
4. Give the synthesized nodes and edges new ids, in a fixed order, starting above every id of the source.

A walk $x \to z_1 \to \cdots \to z_k \to y$ in the graph realizes the pair $(x,y)$ when $x$ and $y$ are kept, $k \ge 1$, and every $z_i$ is a dropped node outside the fans. With $D$ for the set of dropped nodes outside the fans, and $E$ for the graph's edges,

$$\operatorname{Realized} = \{(x,y) : x,y \text{ kept, and } x \mathrel{E} z_1 \mathrel{E} \cdots \mathrel{E} z_k \mathrel{E} y \text{ for some } k \ge 1,\ z_i \in D\}.$$

A failure in any step is a typed error that identifies the element. If several steps would fail, the error is that of the first. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-4).

<a id="L-restrict-and-contraction-13"></a>
**What is preserved.** Leave the edges of fans aside. After a successful restriction, two surviving nodes are joined by contraction, with one new edge or one expansion path, exactly when the source has a walk from the first to the second that passes through at least one node, and only through dropped nodes that are not fan nodes. The vertices of the two nodes are then a required pair.

Contraction thus keeps every connection that ran through deleted nodes and adds no other. Several such walks between the same two nodes give one edge. A node can be joined to itself when a walk through dropped nodes returns to it. A source edge between two survivors is governed by its fate and is not covered by this law, even when that fate replaces it by an expansion path. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-13).

## Trees

A tree is restricted by its own engine, which walks down from the root and reads the same plan.

<a id="L-restrict-and-contraction-5"></a>
<a id="L-restrict-and-contraction-8"></a>
<a id="L-restrict-and-contraction-12"></a>
**Trees agree with graphs.** Suppose that

- the root survives;
- no edge between two surviving vertices has the fate *dropped*;
- the view does not put two values on one single-valued edge.

Then restricting the tree gives the same result as encoding it as a graph, restricting the graph, and reading the graph back as a tree from the root. The synthesized nodes and edges get the same ids, and the complements correspond. The children of a node are its kept children in source order, followed by its synthesized children in the order of their new ids.

The first two conditions make sure that the walk from the root reaches every survivor. Each surviving node below a deleted one is attached to its nearest surviving ancestor, which is the only node that a walk through deleted nodes can start from in a tree. The two engines number new ids from the same starting point, one above the largest id of the encoded graph, with fan nodes counted. Proofs: [agreement](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-5), [ids](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-8), [order of children](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-12).

A synthesized child does not take the place of the child it replaces. If a node's children are $1$, which is expanded, and then $2$, which is kept, the view lists $2$ first.

## Columns and repeated children

<a id="L-restrict-and-contraction-6"></a>
**Columns follow the schema.** Suppose that the source and target schemas can be read as tables. Then a cell of a surviving row is removed, renamed or kept according to the fate of the schema edge for its column. All renames happen at once, so two columns can exchange names. A column that a field transform writes takes the transform's output, even when a rename also targets it.

Graph and table restriction use one compiled list of column fates. A tree holds the same attributes as child nodes, and there the fate acts on the child. No engine decides a column's fate by looking at the data. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-6).

Transforms and predicates are expressions, and an expression can read a child by its field name.

<a id="L-restrict-and-contraction-7"></a>
**Repeated names.** If a node has several children under one field name and no field of its own with that name, the name is bound to the list of the children's values, in order and with duplicates. An expression that reads the name directly is refused with `AmbiguousChildField`. If the node has its own field with that name, the name means that field.

When a tree transform rewrites a value that it read from a single child, the new value is stored in the child, so the view does not hold a second copy. In a table the children are rows, which have no value of their own, so the list may be empty. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/restrict-and-contraction.md#P-restrict-and-contraction-7).

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). *Small graphs* below means every schema with three vertices and at most four edges between distinct vertices, every choice of drop, keep or predicate for each vertex, and every graph with at most one node per vertex and at most three edges. The target schema equals the source schema in these cases, and the predicates always hold.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Edge fates | reference model | the schemas and vertex choices of the small graphs, and one case for each kind of fate | drawn from the same schemas | every change |
| Required pairs | reference model | the schemas and vertex choices of the small graphs | drawn from the same schemas | every change |
| Precedence | reference model | every combination of a label, a number of edges and an expansion path in a fixed table | drawn from the same table | every change |
| Restriction of a graph | reference model | small graphs, bare and with fields and values | the same schemas, with random edges and values | every change |
| What is preserved | reference model | small graphs | the same schemas, with random edges and values | every change |
| Trees agree with graphs | reference model | a root with one to three children, each kept or expanded, for five choices of starting id; fixed examples for contraction | up to six children | every change |
| Columns follow the schema | reference model | every pair of fates for two columns | drawn from the same cases | every change |
| Repeated names | reference model | every list of at most three children over eight kinds of child | lists of up to eight children | every change |

## Limits

- The small graphs contain no fans and no transforms, and their predicates never fail. For those features the graph law rests on the proof and on separate examples.
- A dropped edge between two survivors separates the engines. The tree engine removes the edge and everything below it. The graph engine removes only the edge, and the nodes below it stay in the view with nothing leading to them.
- Two source edges can land on one named edge of the target, under one parent. The tree engine refuses this with `MultipleArcsOnSingleValuedEdge`. The graph engine keeps both edges.
- Table restriction refuses an expansion path with `NotTableRepresentable`.
- [`graph_restrict_with_plan`](https://docs.rs/panproto-inst/latest/panproto_inst/graph_restrict/fn.graph_restrict_with_plan.html) does not validate the instance against the schemas. The `graph_restrict` functions without a precompiled plan check the input and the output.
