# Edits

Two people may edit the same record, and an edit to one version of a record may have to be carried to another version. To handle both cases, panproto turns each edit into a *delta*, which records the old value as well as the new one. This page says how deltas compose and undo, when one applies, when two can be merged, and what a lens guarantees when it translates an edit.

## Two edits to one record

A record has a node 1 whose value is `"Ada"`, and Ann and Bob both hold a copy. Ann changes the value to `"Ada King"`, and Bob adds a field `born` with the value `1815` to the same node. The deltas read and write different parts of the node, so they can be merged, and applying them in either order gives the merged result.

Suppose that Bob had changed the value to `"A. King"` instead. Both deltas then record `"Ada"` as the old value. Once Ann's is applied, Bob's is refused as stale, and a merge reports the conflict.

## Deltas

A delta assigns one *action* to each element that it touches. The elements of a graph are its nodes and edges, and the elements of a table instance are its rows and foreign-key pairs. The payload of an element is all the data it carries, such as a node's vertex, value and fields.

| Action | Reads | Writes |
|---|---|---|
| none | nothing | nothing |
| delete `Del(p)` | the whole payload `p` | the element's absence |
| add `Add(q)` | the element's absence | the payload `q` |
| replace `Repl(p,q)` | the whole payload `p` | a new element with payload `q` under the same id |
| change attributes `Attr` | the old value of each named attribute | the new value of each |

The *identity* delta has the action none everywhere. A [`GraphDelta`](https://docs.rs/panproto-inst/latest/panproto_inst/graph_edit/struct.GraphDelta.html) and a [`TableDelta`](https://docs.rs/panproto-inst/latest/panproto_inst/table_delta/struct.TableDelta.html) are both of this form. A [`TreeEdit`](https://docs.rs/panproto-inst/latest/panproto_inst/tree_edit/enum.TreeEdit.html) is a list of primitive steps, such as inserting a leaf or moving a subtree. Each step corresponds to a delta on the tree's graph encoding.

To *compose* `a` with `b`, written $a ; b$, combine the two actions at each element into their net action. For instance, `Add(p)` and then `Del(p)` give none, and `Attr` from 1 to 2 and then from 2 to 3 gives `Attr` from 1 to 3. The composition is refused when `b` reads something that `a` did not write.

<a id="L-edits-2"></a>
<a id="L-edits-3"></a>
**Composition and inverses.** For deltas of graphs and tables:

- the identity delta is a unit on both sides;
- if $(a;b);c$ and $a;(b;c)$ are both defined, they are equal;
- the inverse, which swaps additions with deletions and old values with new ones, satisfies $(a^{-1})^{-1} = a$, and $(a;b)^{-1} = b^{-1};a^{-1}$ when $a;b$ is defined;
- for well-formed tables $A$ and $B$, the computed difference of $A$ and $B$ applies to $A$ and gives $B$, and it is the identity exactly when $A = B$.

For a tree with its graph encoding, applying the composed delta of a list of steps to the graph gives the encoding of the edited tree.

Both hypotheses are needed. For three deltas, one bracketing can be defined and the other refused: with $p \ne q$, `Add(q);Del(q)` is none and composes with `Del(p)`, but `Del(q);Del(p)` is refused. A table is well formed when both rows of every foreign-key pair are in the tables that the key names, and production tables always are. Proofs: [inverses and tables](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-2), [composition and trees](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-3).

<a id="L-edits-4"></a>
Each delta and each tree edit has one [canonical byte encoding](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-4), in which nested lists of steps are flattened, provided that every node a step inserts carries the id that the step states.

<a id="L-edits-7"></a>
**Replacement is an action.** Deleting an element and then adding one under the same id composes to a replacement, even when the two payloads are equal. The result is never the identity.

A replacement ends the old element and starts a new one. Edges that pointed to the old node must be deleted, and a merge treats the element as deleted and added. Dropping `Repl(p,p)` would lose that information. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-7).

## Applying and merging

Two deltas made from the same graph *conflict* at an element when one deletes something that the other deletes, changes or needs, when both change one attribute, or when both add under one id. They also conflict when one changes a node's vertex and the other touches an edge at that node, and when together they could leave a *fan* malformed. (A fan is a node that stands for one hyper-edge. An edge of kind `hyper_parent` leads from it to its parent, and an edge of kind `hyper_label` leads to each member. These two are the *reserved kinds*.) Two deltas with no conflict are *independent*.

<a id="L-edits-1"></a>
<a id="L-edits-5"></a>
**Applying and merging.** Let $G$ be a table instance, or a graph whose fans are well formed.

- A delta applies to $G$ when every payload and old value it reads agrees with $G$, every edge or pair at a deleted element is also deleted, added ids are free, and the edges or pairs of the result have valid endpoints. For a graph, the fans of the result must also be well formed.
- If the delta does not apply, the result is a typed error and $G$ is unchanged.
- If $a$ applies to $G$ and gives $G'$, then $a^{-1}$ applies to $G'$ and gives $G$.
- Two graph deltas merge exactly when they are independent. Suppose also that both apply to $G$, and that at most one of them relabels an edge to or from a reserved kind, which includes renaming a member of a fan. Then applying them in either order and applying the merged delta give the same graph.

Conflicts are found from the two deltas alone, so two deltas may be reported as conflicting though they would commute on this particular graph. A table edit is first written as a delta without reading the table, so a [`TableEdit`](https://docs.rs/panproto-inst/latest/panproto_inst/table_edit/enum.TableEdit.html) has the same guarantees. Proofs: [graphs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-1), [tables](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-5).

## Joining features

<a id="L-edits-6"></a>
**Joining.** `JoinFeatures` merges several tree nodes into one *primary* node. It gives the primary its new payload, deletes the other nodes, and moves their children to the end of the primary's children, in the order in which the nodes were listed. Fans that name a deleted node are deleted. The edit applies when the listed nodes exist and are distinct, and none of them is the primary, the root or an ancestor of the primary. Otherwise it is refused and the tree is unchanged.

No listed node lies between the root and the primary, so moving the children cannot create a cycle. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-6).

## Translating an edit through a lens

A [lens](./lenses.md) has a *get*, which computes a view $v$ and a complement $c$ from a source $s$, and a *put*, which computes a source from a view and a complement. An [`EditLens`](https://docs.rs/panproto-lens/latest/panproto_lens/edit_lens/struct.EditLens.html) carries an edit across the lens. Write $e \cdot s$ for the result of applying $e$ to $s$, and $\operatorname{get}(s)$ for the view alone.

<a id="L-edits-8"></a>
<a id="L-restrict-and-contraction-11"></a>
**Translation reaches the right state.** Let the edit lens be initialized with a source $s$. If it translates an edit $e$ of the source to $e'$, or an edit $e$ of the view to $e'$, then respectively

$$e' \cdot \operatorname{get}(s) = \operatorname{get}(e \cdot s), \qquad e' \cdot s = \operatorname{put}(e \cdot v,\, c).$$

If the translation is refused, the lens keeps its source and complement. The law does not say that translation respects composition. Translating a list of steps at once and translating its steps one by one can give different deltas that reach the same state. The two are equal on a finite set of cases: one tree with a root and two leaves, the lists of at most two leaf insertions and deletions that the [proof page](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-restrict-and-contraction-11) enumerates, and two lenses, one that keeps both kinds of leaf and one that drops one kind.

Production translates the edit, computes the whole-state get or put, compares the two results, and refuses when they differ. The cost of a translation thus grows with the size of the record.

Composition fails when a node survives under a predicate. Let one step make the predicate false and a second step undo the first. Translated one by one, the steps delete the view's node and add it again, which is a replacement. Translated together, they are the identity. An edit can also touch more of the view than it names, since replacing a node replaces the [synthesized edges](./restrict-and-contraction.md) at that node. Proofs: [graph deltas](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-edits-8), [tree edits](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/edits.md#P-restrict-and-contraction-11).

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). A *small instance* has at most three nodes or rows and at most two edges or pairs, over a schema with at most two vertices. A tree has at most three nodes.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Composition and inverses | reference model | every triple from a fixed list of small deltas | lists of up to five edits | every change |
| Composition along lists | reference model | every list of at most three edits, from every small instance | | daily and before a release |
| Canonical encoding | reference model | a fixed list of deltas and tree edits | lists of up to five edits | every change |
| Replacement is an action | reference model | a fixed list of payloads | one node with a random value | every change |
| Applying and merging | reference model | every pair from a fixed list of deltas | lists of up to five edits, and pairs of graph edits | every change |
| Merging on all small graphs | reference model | every pair of single edits of every small graph | | daily and before a release |
| Joining | reference model | fixed examples, with every refusal | lists of up to five edits | every change |
| Translation | reference model | lists of leaf insertions and deletions on one tree, through a lens that keeps both leaves and one that drops a leaf | the same kinds of edit, with random payloads and ids | every change |

## Limits

- The condition on relabelling in the merge law is needed for the reference model. If two deltas each rename one member of a fan, and both choose the same new name, the model reports no conflict, and the merged graph would have a fan with two members of one name, which the model refuses to build. Production's independence check reports every such pair of relabellings as a conflict. No test compares the two on a pair of this kind.
- Merging is stated for graph deltas. Tables have a merge function too, and it has no proof on the linked page.
- Two identical changes conflict, and the merge refuses them. The conflict's `is_benign` method recognizes such a pair.
- The comparison of translations covers leaf edits. Translations that involve predicates, transforms or contraction rest on the check that production makes at run time, and they may be refused where a correct translation exists.
- A list of steps is translated and checked as one edit. It can be accepted even if its first step alone would be refused.
