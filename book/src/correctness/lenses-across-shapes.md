# Lenses across trees, graphs and tables

The same record can be held as a tree, as a graph or as rows in tables. This page says whether a lens that is run on one of these forms gives the same result as on another. The tree and the graph agree, and so do the table and the graph, for the lenses described below. The page also lists the lenses for which they do not agree.

Suppose that a person has a name and a team.

```text
tree     person 0 ── team ──> team 1

graph    nodes  0 person { name: "Ada" }
                1 team   { title: "Compilers" }
         edges  0 --team--> 1

tables   person  id 0  name  "Ada"
         team    id 1  title "Compilers"
         pairs of the key person.team  (0, 1)
```

The three hold the same ids and the same values. We call the data's kind its **shape**. Each tree and each set of tables has a **graph form**: a tree's nodes keep their ids and its arcs become edges, while a row becomes a node, its cells become fields and each pair of a foreign key becomes an edge. An **embedding** records which edge came from which arc or pair, so the original can be read back.

## One lens for every shape

<a id="L-lenses-1"></a>

**A lens is the same value for every shape.** A [`Lens`](https://docs.rs/panproto-lens/latest/panproto_lens/struct.Lens.html) holds a compiled migration, a source schema and a target schema, and nothing else. Tables also need the protocols of the two schemas, which say which vertices are tables. If two lenses have equal schemas and equal migrations, then for each shape their get and put give equal results on equal arguments, they accept the same views, and they have the same identity.

Every operation reads only these parts and its own arguments, so equal parts give equal results. No operation has a setting that the lens does not show. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-across-shapes.md#P-lenses-1).

The statement compares two lenses at one shape. It does not say that a lens gives the same result at two shapes, which is the subject of [the next section](#two-routes-to-the-same-result).

A **symmetric lens** relates two views of one middle schema and is made from two lenses that start there. A lens **loses nothing** when its source can be rebuilt from the view alone.

<a id="L-lenses-10"></a>

**Symmetric lenses and lossless lenses are built from the same lens value.** It has two parts.

- [`SymmetricLens::from_span`](https://docs.rs/panproto-lens/latest/panproto_lens/symmetric/struct.SymmetricLens.html#method.from_span) accepts two lenses only if their middle schemas are equal as canonical bytes. Otherwise it refuses with `NoSharedMiddle`. Graphs and tables use the same construction.
- For each shape there is a test that says whether a lens loses nothing. If the test passes and get succeeds on a source, put of the view with no complement returns that source. If it fails, put without a complement refuses with `NotAnIsomorphism` and gives a reason.

The test passes when the lens matches the vertices and edges of the two schemas one to one, and has no predicates, no transforms and no hyper-edges. For graphs and trees, neither schema may declare a required value or a key. For tables, the source schema may not, and tables, columns and keys must match one to one. A lens that passes drops, changes and creates nothing, so its complement holds no data. For tables, the result concerns the rows themselves. It does not say that the view meets the rules of the target protocol. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-across-shapes.md#P-lenses-10).

## Two routes to the same result

Take a tree or a set of tables $x$, and write $\gamma(x)$ for its graph form. There are two ways to get the graph form of its view.

$$
\begin{CD}
x @>{\operatorname{get}}>> v\\
@V{\gamma}VV @VV{\gamma}V\\
\gamma(x) @>>{\operatorname{get}}> \gamma(v)
\end{CD}
$$

You can run the lens on $x$ and convert the view, or convert $x$ and run the lens on the graph. The diagram **commutes** when both ways give the same graph. For put, there is a similar square with the arrows between $x$ and $v$ reversed. The complements correspond too: a dropped row matches a dropped node, for instance, and a dropped arc or pair matches a dropped edge.

<a id="L-lenses-9"></a>
<a id="L-lenses-17"></a>

**The tree and the graph routes agree.** Let the lens drop no edge between two nodes that survive, keep the root, and have no program that rewrites a field a child holds. Let the tree have no hyper-edge. Then the two routes give the same view, with the same ids for nodes that get creates, and corresponding complements. They accept and refuse the same edited views, and they return the same sources. The errors agree once an arc of the tree is read as its edge in the graph. For an edited view, the embedding must still give the order of the children, which is compared separately. A tree with a hyper-edge is covered when the tree route can carry it.

Reading the graph form of a tree gives the same tree back, with the same ids. The converse holds for a graph that has the shape of a tree.

In a tree there is only one path from a node to any node below it. When a lens drops the nodes on such a path, the tree and the graph thus shorten the same path and choose the same edge for it. New nodes take ids in the order of their synthesis keys on both routes. The [first proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-across-shapes.md#P-lenses-9) gives this argument and the conversion of complements, and the [second proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-across-shapes.md#P-lenses-17) gives the round trip and the errors.

<a id="L-lenses-18"></a>

**The table and the graph routes agree.** Let the plans for the graph and for the tables both compile, and let the following hold.

1. No path is lengthened, no hyper-edge is changed, and no edge needs a choice that the plan cannot make.
2. The edges that the migration maps explicitly go to different edges.
3. No table keeps its own name while another table is renamed to that name.
4. Every edge that the graph plan keeps is also kept as a foreign key.
5. Each required or single-valued key of the target comes from exactly one source key, for each source table that maps to the table that holds it.
6. No column is dropped or renamed.
7. No pair that get creates in this source coincides with a pair already there.

Then the two routes give the same view and corresponding complements. Their puts return the same source wherever both accept the view.

Under these conditions a row survives exactly when its node does, and a pair exactly when its edge does. The cells are not moved, so they agree too. Each entry of the table complement has one counterpart in the graph complement. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lenses-across-shapes.md#P-lenses-18).

## Lenses for which the routes differ

| Lens or data | Route | Example |
|---|---|---|
| Drops an edge between two surviving nodes | tree | The person and the team stay and the edge `team` goes. The graph keeps both nodes, and the tree has no place for the team |
| Drops the root | tree | The lens removes `person`. Tree get refuses with `RootPruned`, and the graph keeps the team |
| Rewrites a field that a child holds | tree | `name := upper(name)`, with the name in a child. The tree writes the result on the child, and the graph writes it among the record's own fields |
| Reorders children under their old edge ids | tree | Two members of a list are swapped. The graph orders them by edge id, and the swap is lost |
| Drops or renames a column | table | `name` becomes `displayName`. Tables rename the column, and the graph plan has no columns |
| Lengthens a path | table | A new `membership` table is placed between `person` and `team`. Table get refuses |
| Sends two keys to one | table | `person.team` and `person.club` both become `person.group` |
| Creates a pair that is already there | table | A person is linked to an office directly and through a team, and the team is dropped |

[`graph_get_via_tree`](https://docs.rs/panproto-lens/latest/panproto_lens/dispatch/fn.graph_get_via_tree.html) and the three functions beside it take the longer way around the square. They return `None` for a case that they cannot convert, and use the graph engine when the other engine fails. Ordinary graph get and put always use the graph engine.

## How this is checked

The proofs concern [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). Its results are compared with production's. The *small lenses* cover 16 schemas with at most two vertices and two edges, with one lens for each kind of change, on data of at most three nodes.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| One lens for every shape | reference model | small lenses | yes | changes to the crate |
| Symmetric and lossless lenses | reference model | small lenses, and an example for each reason to refuse | yes | every change |
| Tree and graph routes, get and unedited put | reference model | small lenses | yes | every change |
| Tree and graph routes, edited put and errors | reference model | small lenses, every single edit | yes | every change |
| Table and graph routes | reference model | all data for two tables with two possible rows each, one column each and one key between them, under five migrations | yes | every change |

## Limits

- The agreement of edited puts between the tree and the graph is stated for the reference model without the last step of production's graph put, which [Lens laws](./lenses.md#L-lenses-3) describes. For production it is claimed on the inputs that the tests compare.
- The table comparison covers three migrations that satisfy the conditions and two, a renamed and a removed column, that do not. For those two the tests check that the conversion is declined.
- Hyper-edges are outside the small lenses. The conversion of a tree with a hyper-edge has separate tests on examples.
