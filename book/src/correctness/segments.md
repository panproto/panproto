# Segments

A large instance can be cut into pieces and put back together without changing it. A *segment* holds part of a tree, table instance or graph, together with a record of the edges that cross into other segments. This page says what each segment holds, when joining the segments restores the original, and how a sealed manifest detects a changed piece.

## Five nodes in two segments

Take a graph with nodes 0 to 4 and the edges $0 \to 1$, $1 \to 3$ and $3 \to 4$. A *partition* gives each segment one or more ranges of node ids. Let segment $A$ have the ids 0 to 2 and segment $B$ the ids 3 to 9.

| | Segment $A$ | Segment $B$ |
|---|---|---|
| Nodes | 0, 1, 2 | 3, 4 |
| Edges | $0 \to 1$, $1 \to 3$ | $3 \to 4$ |
| Boundary | node 3 is held by $B$ | the edge $1 \to 3$ arrives from $A$ |

The edge $1 \to 3$ crosses the boundary. It is stored once, in the segment of its source. $A$ also keeps a *ghost* for node 3, giving its id, its owner and its vertex. $B$ keeps an *incoming stub* for the edge, giving its two ends, its label, and the owner and vertex of its source.

## Who holds what

A partition is valid when its ranges do not overlap, its segments are numbered from zero without gaps, and each segment lists its ranges in ascending order. If a segment declares a range for new node ids, that range must lie inside its own ranges.

<a id="L-segments-1"></a>
**Ownership.** In a valid partition, every node id in a declared range has exactly one owner, and an id outside all the ranges has none. An edge belongs to the owner of its source. For tables, the same holds with rows for nodes and foreign-key pairs for edges.

Splitting an instance that contains a node without an owner is refused with `Unowned`. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-1).

<a id="L-segments-2"></a>
**The boundary is the cut.** Write $P(n)$ for the owner of node $n$. In segments produced by a split, the edges with an incoming stub are

$$\{\, x \to y \;:\; P(x) \ne P(y) \,\},$$

each held in the segment $P(y)$. The ghosts of segment $i$ are the targets of its own crossing edges.

A segment can thus be read on its own: it says where each of its edges leads, and which edges arrive from elsewhere. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-2).

## Splitting, then joining

<a id="L-segments-3"></a>
<a id="L-segments-9"></a>
**Joining restores the instance.** Let $P$ be a valid partition for the shape of the instance $I$, with an owner for every node of $I$. If $I$ is a tree, let it agree with its stored graph encoding, including that the ids of the edges from fan nodes to their parents ascend in the order of the fans. Then

$$\operatorname{join}_P(\operatorname{split}_P(I)) = I.$$

It follows that any function of the whole instance gives the same result on the joined segments as on $I$.

The equality is exact. For a tree it covers the root, the order of children and of fans (nodes that stand for hyper-edges), and the ids that the encoding uses. The encoding that panproto builds for a tree has ascending ids, and tree edits keep them so. A tree with an encoding that does not agree is refused with `NotEmbedded`. Joining refuses duplicate elements and boundaries that do not match. The second sentence is only a corollary. It says nothing about a program that computes on the segments separately and never joins them. Proofs: [joining](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-3), [functions of the whole](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-9).

## A sealed manifest

A [`SegmentManifest`](https://docs.rs/panproto-inst/latest/panproto_inst/segment/struct.SegmentManifest.html) lists one record per segment and binds the records under one digest. The digests cover the following data.

| Digest | Computed from |
|---|---|
| segment content | the format version, shape, schema digest, id ranges, all nodes and edges held, and the boundary |
| record | the ranges, counts, largest ids, a digest of the edge ids, the content digest, and one digest for the edges to and from each other segment |
| root | all the records, as a Merkle tree |
| manifest | the header, with its schema digest, and all of the above |

<a id="L-segments-4"></a>
**Sealed manifests.** Let the digest of the original manifest be known from a trusted source, and assume that no two different inputs have the same digest. Then a manifest that verifies against this digest is the original one, and a segment that verifies against that manifest has the original content.

A change to the schema digest in the header is detected even when every record is unchanged. The trusted digest must come from outside: hashing the manifest under test proves nothing about its origin. Verifying one segment does not require the others. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-4).

## New ids

<a id="L-segments-10"></a>
**Allocation.** Let a segment have the range $R$ for new ids. The next id is one more than the largest id of $R$ that the source holds or that is already in use, or the lower end of $R$ if there is none. If that id is outside $R$ or equal to `u32::MAX`, allocation fails.

An operation thus never reuses an id of its source, even when the element that had it is dropped. Two segments with disjoint ranges can allocate without consulting each other. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-10).

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). The random cases for most laws are drawn from the same finite lists as the complete ones, so they add no new inputs.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Ownership | reference model | every assignment of the nodes of 25 graphs to two or three segments | drawn from fixed examples | every change |
| Boundary | reference model | the same assignments, and one example with a crossing edge for each shape | drawn from fixed examples | every change |
| Joining | reference model | the same assignments, and every assignment of two trees with fans to two segments | drawn from fixed examples | every change |
| Functions of the whole | follows from the row above | the same graphs, with ranges for new ids | drawn from the same cases | every change |
| Sealed manifests | reference model | fixed examples, each changed in one or two places | drawn from the same changes | every change |
| Allocation | reference model | every range within 0 to 4, with every set of ids from 0 to 5 | drawn from the same cases | every change |

## Limits

- Sealing requires more than splitting. A partition that reserves a range for new edge ids can be sealed only if the range starts above every edge id in use. Otherwise sealing is refused with `AllocationBelowFloor`.
- The remaining guarantees concern storage formats and errors:

| Topic | Guarantee | Proof |
|---|---|---|
| <a id="L-segments-5"></a>Task records | The names of phases and artifacts in stored files are fixed. A stored result is reusable exactly when its task, input digest and output digest all match. Nothing is claimed about a particular storage backend. | [5](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-5) |
| <a id="L-segments-6"></a>Errors | The same invalid input always gives the same typed error with the same details. A segment that breaks its contract is reported with every violation. | [6](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-6) |
| <a id="L-segments-7"></a>Node ids | Validating a graph or tree segment refuses a node stored under an id other than its own. | [7](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-7) |
| <a id="L-segments-8"></a>Size | A graph or tree segment can be validated on its own only if its edges and incoming stubs number at most $2^{32}$. A larger one is refused before validation starts. | [8](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/segments.md#P-segments-8) |
