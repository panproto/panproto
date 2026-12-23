# Schemas, protocols and theories

panproto handles ATProto Lexicons, SQL tables, Protobuf messages and many other schema languages with the same code. It can do so because each language is described by a small formal specification, called a *theory*, and a schema in that language is a structure that satisfies the specification. This page explains the three terms and shows how a protocol's theories are assembled from smaller theories that several protocols share.

## An example

The first version of the `user` record can be written as an ATProto Lexicon:

```json
{
  "lexicon": 1,
  "id": "com.example.user",
  "defs": {
    "main": {
      "type": "record",
      "key": "tid",
      "record": {
        "type": "object",
        "properties": {
          "name": { "type": "string" },
          "age": { "type": "integer" }
        }
      }
    }
  }
}
```

panproto reads this as a graph. We abbreviate the identifiers here and in the following pages. There are three vertices, `user` of kind `object`, `user.name` of kind `string` and `user.age` of kind `integer`. There are two edges, each with a source and a target:

| Edge | Source | Target |
|---|---|---|
| `name` | `user` | `user.name` |
| `age` | `user` | `user.age` |

A SQL table with the columns `name` and `age` gives a graph of the same shape, with different kinds on its vertices and edges.

## Schemas, theories and protocols

### Schema

A **schema** is a graph of this form together with annotations. Vertices stand for types and fields, and edges say how they are connected. The annotations include *constraints*, such as a maximum length on a string, and the marks that say which fields are required.

### Theory

The table above has a pattern that every such graph shares: there is a set of vertices, a set of edges, and two functions that take each edge to a vertex. A **theory** writes a pattern like this down without mentioning any particular graph. It lists *sorts*, which are names for sets, and *operations*, which are names for functions between them. It may also list *equations* that the functions must satisfy. The theory of graphs, called `ThGraph` in the code, is

$$
\begin{aligned}
&\mathsf{Vertex}, \mathsf{Edge} && \text{sorts} \\
&\mathsf{src}, \mathsf{tgt} : \mathsf{Edge} \to \mathsf{Vertex} && \text{operations}
\end{aligned}
$$

A *model* of a theory chooses a set for each sort and a function for each operation so that every equation holds. The `user` schema gives a model of `ThGraph`: $\mathsf{Vertex}$ is the set of its three vertices, $\mathsf{Edge}$ is the set of its two edges, and the table gives $\mathsf{src}$ and $\mathsf{tgt}$. If you know Rust or TypeScript, a theory is close to a trait or an interface with laws attached, and a model is close to an implementation.

A sort may depend on elements of another sort. In the theory `ThConstraint`, for each vertex $v$ there is a sort $\mathsf{Constraint}(v)$, the constraints on that vertex. Theories with dependent sorts are called *generalized algebraic theories*, or GATs [@cartmell1986generalised].

### Instances

A record is described the same way. The record `{"name": "Alice", "age": 30}` is a tree of nodes joined by arcs. Each node is *anchored* at the vertex that gives its type, and each arc records which edge it follows. The theory of these trees, `ThWType`, has the equation

$$
\mathsf{anchor}(\mathsf{arc\_src}(a)) = \mathsf{src}(\mathsf{arc\_edge}(a)),
$$

and a matching one for targets. It says that an arc which follows the edge `name` starts at a node anchored at `user`, because `user` is the source of `name`. We call data that conforms to a schema an *instance* of the schema. panproto represents instances as trees, as tables or as general graphs, and each form has its own theory.

### Protocol

A **protocol** is panproto's description of one schema language. It names two theories, one for the language's schemas and one for its instances. It also lists rules that are specific to the language, such as the kinds a vertex may have and the kinds of vertex that an edge may connect.

These two parts are checked by different commands. `schema validate` checks a schema against the protocol's rules. `schema verify` builds a model from the schema and tests the equations of the protocol's theories on it, up to a [bound on the number of cases](../reference/resource-limits.md).

## Composing theories

SQL schemas and ATProto Lexicons both need graphs and constraints. panproto thus defines each of these once, as a small theory, and combines the small theories into the theory that a protocol needs.

Consider how to combine `ThGraph` with `ThConstraint`. Both have a sort named `Vertex`, and we intend it to be the same sort, so that constraints attach to the vertices of the graph. We say so by giving a third theory, `ThVertex`, which contains only the sort `Vertex`, and a map from it into each of the two. A *map of theories* sends sorts to sorts and operations to operations or terms built from them, so that sources, targets and equations are respected. The combined theory is the **pushout** of the two maps:

$$
\begin{CD}
\mathsf{ThVertex} @>>> \mathsf{ThConstraint} \\
@VVV @VVV \\
\mathsf{ThGraph} @>>> P
\end{CD}
$$

Here $P$ has the sorts $\mathsf{Vertex}$, $\mathsf{Edge}$ and $\mathsf{Constraint}(v)$, with one copy of $\mathsf{Vertex}$, and all the operations of both theories. The two paths from $\mathsf{ThVertex}$ to $P$ agree. In addition, $P$ is the most general theory for which they agree: any other theory $Q$ with maps from $\mathsf{ThGraph}$ and $\mathsf{ThConstraint}$ that agree on $\mathsf{ThVertex}$ receives a unique map from $P$ that is compatible with them. $P$ thus contains what the two parts require and nothing further.

A **colimit** is the same construction for any number of theories and shared parts. The schema theory of ATProto, `ThATProtoSchema`, is the colimit of three building blocks. `ThGraph` and `ThConstraint` share `Vertex`, and `ThGraph` and `ThMulti`, which adds edge labels, share `Vertex` and `Edge`. With labels, two edges that connect the same pair of vertices can be told apart.

The library offers two forms. `pushout_by_name` takes the shared theory and maps each of its names to the same name in both theories, as in the example. [`colimit`](https://docs.rs/panproto-gat/latest/panproto_gat/fn.colimit.html) takes the two maps explicitly, and then the shared sort may have different names on the two sides.

## When parts overlap or cannot be combined

The maps from the shared theory may identify elements. If the shared theory has two sorts and one of the maps sends both to the same sort, the two are also identified in the result. In general, the result is a quotient of the two theories side by side.

Names also matter outside the shared part. If both theories declare a sort or operation with the same name and the shared theory does not mention it, `colimit` still treats the two as one when their declarations agree. If the declarations disagree, it returns an error. To keep both, rename one of them before combining.

If the theories cannot be combined, `colimit` returns `GatError::Composition`. This happens if a map does not respect the declarations, or if the parts disagree about a name or a signature, and the error says which check failed. On success, the result includes the map from each part into $P$ and a report of the checks that were run.

A theory describes the form of a schema and leaves its meaning open. The equations constrain structure, such as which node an arc may start from. Whether two fields called `name` hold the same kind of information in two schemas is a separate question, which [Finding correspondences](./morphism-search.md) addresses.

To write your own protocol, see [Build a protocol](../how-to/build-protocol.md).
