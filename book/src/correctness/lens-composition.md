# Composing lenses

Two lenses can be run one after the other when the first ends at the schema where the second begins. This page says what the composite is, when two stages may be replaced by one, and what you get when a lens is built from a rule that applies to many schemas. The composite is a list of stages, and it behaves as those stages run in order.

## Paths are lists of stages

Take a record with a name and an age. The first lens renames `name` to `displayName`, and the second removes the age.

```rust
# use panproto_inst::{parse_json, to_json};
use panproto_lens::{compose, protolens::combinators};
# use panproto_schema::SchemaBuilder;
use serde_json::json;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = panproto_protocols::atproto::protocol();
# let schema = SchemaBuilder::new(&protocol)
#     .vertex("person", "object", None)?
#     .vertex("person.name", "string", None)?
#     .vertex("person.age", "integer", None)?
#     .edge("person", "person.name", "prop", Some("name"))?
#     .edge("person", "person.age", "prop", Some("age"))?
#     .entry("person")
#     .build()?;
let rename = combinators::rename_field("person", "person.name", "name", "displayName")
    .instantiate(&schema, &protocol)?;
let remove = combinators::remove_field("person.age")
    .instantiate(&rename.tgt_schema, &protocol)?;

let path = compose(&rename, &remove)?;
assert_eq!(path.len(), 2);
assert_eq!(path.tree_normal_form().len(), 2);

let record = json!({"name": "Ada", "age": 36});
let source = parse_json(&schema, &protocol, "person", &record)?;
let (view, complement) = path.get(&source)?;
assert_eq!(to_json(&remove.tgt_schema, &view)?, json!({"displayName": "Ada"}));

let restored = path.put(&view, &complement)?;
assert_eq!(to_json(&schema, &restored)?, record);
# Ok(()) }
```

A [`LensPath`](https://docs.rs/panproto-lens/latest/panproto_lens/lens_path/struct.LensPath.html) is a list of lenses, its **stages**. Its get runs the stages from first to last and keeps one complement for each. Its put runs them from last to first and gives each stage its own complement. An error says which stage refused.

[`compose`](https://docs.rs/panproto-lens/latest/panproto_lens/compose/fn.compose.html) makes a path from two lenses, and `then` joins two paths. Both compare the schemas where the parts meet. The two must have the same protocol, vertices, edges and hyper-edges, or the result is `CompositionMismatch`. They may differ in other declarations, such as required fields, and each stage uses its own copy.

## Units and associativity

We write $p \mathbin{;} q$ for the path $p$ followed by $q$, and $\operatorname{id}_S$ for the identity path at the schema $S$, which has no effect.

<a id="L-lenses-13"></a>
<a id="L-lenses-14"></a>
<a id="L-lenses-15"></a>

**Composition of paths has units and is associative.** For every path $p$ from $S$ to $T$,

$$\operatorname{id}_S \mathbin{;} p = p \qquad\text{and}\qquad p \mathbin{;} \operatorname{id}_T = p.$$

For paths $p$, $q$ and $r$ that meet,

$$(p \mathbin{;} q) \mathbin{;} r = p \mathbin{;} (q \mathbin{;} r).$$

Equal here means that the two paths have the same stages in the same order, so their get and put are the same on every input. If two of the paths do not meet, both sides are refused.

Joining two paths appends one list to the other after comparing the schemas, and appending lists is associative. The identity path is treated as an empty list and disappears when it is joined to another path. Only the path made by `LensPath::identity` is removed in this way. A lens of your own that happens to change nothing stays in the list as a stage. The proof has three parts: [left unit](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-13), [right unit](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-14) and [associativity](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-15).

## Fusion

To run a path, panproto first looks for neighbouring stages that one lens can replace. This replacement is called **fusion**. Suppose that one stage changes nothing and the next applies a transform to a field. The pair can run as a single lens. The path in the example above has two stages that both move or remove something, and it is never fused.

Two stages are fused only when both leave every vertex and edge in place and only the second has predicates or transforms. The remaining conditions are these.

- The plans of both stages and of the composite compile. None of them shortens or lengthens a path.
- The first stage loses nothing, and the second stage's target has no vertex or edge without a source.
- No schema involved has a hyper-edge.
- The schemas on both sides of the first stage, and the source schema of the second, declare no required value and no key.
- For tables, the maps of tables, columns and foreign keys also compose exactly, no two columns of a table are sent to one, and the protocol requires no value at the middle schema.

<a id="L-lenses-16"></a>

**Fusion does not change what a path does.** For every path and every graph or set of tables, get of the fused path gives the same view as the stages run in order. Put, given a view and the complement that its own get returned, gives the same source. If one refuses, the other refuses with the same error, reported at the group that holds the refusing stage. The same holds for a tree when each stage keeps the root, drops no edge between surviving nodes, and meets no hyper-edge.

Under the conditions the first stage passes its data on unchanged and records nothing. The second stage thus sees the original source, and its complement is the complement of the pair. Data can also contain a node or edge that the first schema does not declare. A fused stage could then report a different error, so in that case panproto runs the stages separately and keeps one complement for each. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-16).

## Lenses from rules

A [`Protolens`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/struct.Protolens.html) is a rule that gives a lens for each schema that meets its precondition. Removing `person.age` is such a rule, and its precondition is that the schema has that vertex. We write $F$ and $G$ for the two schema transforms of the rule, so that at a schema $S$ it gives a lens from $F(S)$ to $G(S)$. In the example $F$ changes nothing and $G$ removes the vertex.

<a id="L-lenses-19"></a>

**A protolens gives a lens only where its precondition holds.** For a protolens and a schema $S$, `instantiate_checked` first tests the precondition. If it fails, the result is `ProtolensInapplicable` with every reason, and neither transform runs. If it holds and both transforms succeed, the result is the lens from $F(S)$ to $G(S)$ with the migration computed between them, or the error of the plan if that lens has none. The plain `instantiate` method of a single protolens does not test the precondition. This follows from the order of the steps in the function. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-19).

<a id="L-lenses-20"></a>

**Applying a protolens to a graph is get of the lens it gives.** For a graph $s$ of $F(S)$, `apply` instantiates the rule at $S$ with the test above and returns the lens, together with the view and complement that its get returns for $s$. A refusal of either step is returned as it is. The complement carries the identity of that lens, so a later put with another lens refuses it. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/lens-composition.md#P-lenses-20).

## How this is checked

The proofs concern [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). Its results are compared with production's on small lenses: 16 schemas with at most two vertices and two edges, and one lens for each kind of change.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| Left unit | reference model | small lenses | yes | every change; every case daily and before a release |
| Right unit | reference model | small lenses | yes | every change; every case daily and before a release |
| Associativity | reference model | triples of small lenses | yes | every change; every case daily and before a release |
| Fusion | reference model | small lenses on graphs, trees and tables, with every single edit of the last view, and one example for each condition | yes | every change; every case daily and before a release |
| Precondition of a protolens | reference model | four basic rules on the 16 schemas, a failed precondition, and a plan that does not compile | yes | changes to the crate |
| Application to a graph | follows from the row above and [the law for graph get](./lenses.md#L-lenses-3) | the same rules on graphs of at most three nodes | yes | changes to the crate |

## Limits

- For a tree outside the stated conditions, the fused path is compared only with production's own stages, on get and on put of the unedited view.
- The proof about applying a protolens is for graphs. Trees and tables have no such law here.
- The comparison of protolenses covers rules whose first transform changes nothing.
- [`LensPath::into_single`](https://docs.rs/panproto-lens/latest/panproto_lens/lens_path/struct.LensPath.html#method.into_single) returns one lens only when the path fuses to one. It refuses with `NotSingleStage` for a path such as the example above.
