# Moving data along a schema map

A map between two schemas moves data in three ways: back along the map, forward by collecting rows, and forward by combining rows. This page says what each operation returns for tables, how the three are related, and when each one refuses. Graphs follow the tables. Trees support the three operations as a matched set only when the map is a renaming. [Lift directions](../explanation/migrations-as-morphisms.md#lift-directions) introduces the operations and says when to use each.

## Two tables become one

Take a source schema with the tables `authors` and `editors`, each with a column `name`, and a target schema with one table `people` that has a column `name`. The map sends both tables to `people` and both columns to its column `name`. The source data has four rows.

| Row | Table | `name` |
|---|---|---|
| 1 | `authors` | Ada |
| 2 | `authors` | Ben |
| 3 | `editors` | Ada |
| 4 | `editors` | Cy |

[`functor_extend`](https://docs.rs/panproto-inst/latest/panproto_inst/table_restrict/fn.functor_extend.html) collects the rows, [`functor_pi_along`](https://docs.rs/panproto-inst/latest/panproto_inst/pi/fn.functor_pi_along.html) combines them, and [`f_delta`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.f_delta.html) reads data of the target schema as data of the source schema.

```rust
use panproto_inst::{FInstance, MigrationFunctor, RowId, f_delta, functor_extend};
use panproto_inst::functor_pi_along;
# use std::collections::{BTreeMap, BTreeSet, HashMap};
# use panproto_inst::{BoundaryProtocols, CompiledMigration, Value};
# use panproto_schema::{Edge, Protocol, ScalarKind, Schema, SchemaBuilder};
# type Row = HashMap<String, Value>;
# fn row(name: &str) -> Row {
#     HashMap::from([("name".to_owned(), Value::Str(name.into()))])
# }
# fn column(table: &str) -> Edge {
#     Edge {
#         src: table.into(),
#         tgt: format!("{table}.name").into(),
#         kind: "prop".into(),
#         name: Some("name".into()),
#     }
# }
# fn schema(
#     protocol: &Protocol,
#     tables: &[&str],
# ) -> Result<Schema, Box<dyn std::error::Error>> {
#     let mut builder = SchemaBuilder::new(protocol);
#     for table in tables {
#         builder = builder
#             .vertex(table, "record", None)?
#             .vertex(&format!("{table}.name"), "string", None)?
#             .edge(table, &format!("{table}.name"), "prop", Some("name"))?;
#     }
#     Ok(builder.build()?)
# }
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = Protocol {
#     value_kinds: BTreeMap::from([("string".to_owned(), ScalarKind::Str)]),
#     non_value_kinds: BTreeSet::from(["record".to_owned()]),
#     ..Protocol::default()
# };
# let protocols = BoundaryProtocols { src: &protocol, tgt: &protocol };
# let source = schema(&protocol, &["authors", "editors"])?;
# let target = schema(&protocol, &["people"])?;
let mut map = CompiledMigration::default();
for table in ["authors", "editors"] {
    map.vertex_remap.insert(table.into(), "people".into());
    map.vertex_remap.insert(format!("{table}.name").into(), "people.name".into());
    map.edge_remap.insert(column(table), column("people"));
}
let data = FInstance::new()
    .with_rows("authors", [(RowId(1), row("Ada")), (RowId(2), row("Ben"))])?
    .with_rows("editors", [(RowId(3), row("Ada")), (RowId(4), row("Cy"))])?;

// Forward, collecting: `people` holds the rows of both tables.
let people = functor_extend(&data, &source, &target, &map, protocols)?;
assert_eq!(people.row_ids(), [1, 2, 3, 4].map(RowId));

// Back: `authors` and `editors` each receive a copy of all four people.
let functor = MigrationFunctor::new(&source, &protocol, &target, &protocol, &map)?;
let back = f_delta(&people, &functor)?;
assert_eq!((back.row_count("authors"), back.row_count("editors")), (4, 4));

// Forward, combining: one row per author and editor with the same name.
let pairs = functor_pi_along(&data, &functor, 100)?;
assert_eq!(pairs.row_count("people"), 1);
assert_eq!(pairs.row(RowId(5)), Some(&row("Ada")));
# Ok(())
# }
```

The three operations are written $\Delta$, $\Sigma$ and $\Pi$. In the example, $\Sigma$ keeps Ada twice, since rows 1 and 3 are different rows with equal cells. $\Pi$ makes one new row, 5, for the pair of rows 1 and 3. Reading the four people back with $\Delta$ does not return the source data, since `people` does not record which table a row came from.

## Schema maps

The operations read a schema as a set of tables with columns and relations between tables. The [protocol](../glossary.md#protocol) of a schema lists some vertex kinds as **value kinds**, such as `string`, and some as **non-value kinds**, such as `record`. A vertex is **declared** a table when it has a key or is one end of a declared reference.

<a id="L-kan-extensions-12"></a>
**A schema is read as tables in one way, or it is refused.** [`RelSchema::new`](https://docs.rs/panproto-inst/latest/panproto_inst/rel_schema/struct.RelSchema.html) reads each part of a schema as follows.

| Part | What it is |
|---|---|
| Table | A declared vertex, or a vertex of a non-value kind |
| Value vertex | An undeclared vertex of a value kind |
| Relation | An edge between two tables |
| Column of a table | An edge from the table to a value vertex, named by its own name, or by its target if it has none |
| Inner edge | An edge that leaves a value vertex, such as the edge from a list to its elements |

It refuses a kind listed as both sorts (`AmbiguousKind`), an undeclared vertex whose kind is listed as neither (`UnclassifiedKind`), an edge from a value vertex to a table (`ValueReachesTable`), and two columns of one table with the same name (`DuplicateColumn`). It checks these in the order given. When all four pass, each vertex and each edge falls under one row of the table above. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-12).

An **instance** of such a schema is a finite set of rows, each at one table with one cell for each column of that table, and a finite set of pairs of rows for each relation. Two values are equal when their canonical bytes are equal. A cell may also hold a **labelled null**, which is a numbered placeholder for an unknown value. The same number means the same unknown value.

<a id="L-kan-extensions-11"></a>
**A migration states at most one map between classified schemas.** A [migration](../glossary.md#migration) lists images for some vertices and edges, and lists others as surviving, which means that they keep their names. The tables, relations and columns that it lists in either way form the **kept part** $S'$ of the source $S$. From these lists, [`MigrationFunctor::new`](https://docs.rs/panproto-inst/latest/panproto_inst/migration_functor/struct.MigrationFunctor.html) either builds a map $F : S' \to T$ or returns the first condition that fails:

1. each kept table goes to a table;
2. each kept relation goes to a relation between the images of its ends;
3. each kept column goes to a column of the image of its table;
4. no relation goes to a column, and no column goes to a relation;
5. each listed inner edge goes to an inner edge with the same name and kind, whose ends have the expected kinds.

The first four conditions make $F$ a functor: it respects the two ends of every relation. The fifth ensures that the map renames vertices inside a value and leaves the value itself unchanged. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-11).

In the example, $S'$ is all of $S$. The **fibre** of a target table is the list of kept tables that $F$ sends to it, so the fibre of `people` is `authors` and `editors`.

## Reading data back: $\Delta$

<a id="L-kan-extensions-1"></a>
**$\Delta_F$ looks up each source table in the target data.** Let $J$ be an instance of $T$. For each kept table $s$ and each row $r$ of $J$ at $F(s)$, the instance $\Delta_F J$ has one copy of $r$ at $s$. The copy's cell at a kept column $\alpha$ is the cell of $r$ at the image of $\alpha$. Two copies form a pair of a kept relation $e$ when the rows they copy form a pair of $F(e)$. $\Delta_F$ creates no labelled null. It is refused if $J$ does not conform to $T$, or if the row ids run out.

The first copy of a row keeps the id of the row, and later copies receive new ids. If $J$ is seen as a functor that sends each table to its rows, then $\Delta_F J$ is the composite of $F$ with $J$, up to the names of the copies. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-1).

The panproto operation called *restrict* is a different one. It moves data from the source schema to the target and drops what the target does not keep. See [Restriction and contraction](./restrict-and-contraction.md).

## Collecting rows: $\Sigma$

<a id="L-kan-extensions-2"></a>
**$\Sigma_F$ places the rows of each fibre side by side.** Let $I$ be an instance of $S$. Then $\Sigma_F I$ is computed from the part of $I$ on the kept part $S'$.

- Each row at a kept table $s$ becomes a row at $F(s)$ with the same id. Rows are never merged.
- Each pair of a kept relation $e$ becomes a pair of $F(e)$. Two relations with one image can give the same pair, which is then present once.
- A cell at a column that is the image of one column of the row's table takes the value from that column. A cell at a column that is the image of none holds a new labelled null.
- If several columns of the row's table have the same image, their values must be equal. A labelled null among them is replaced by the value it is equated with, everywhere it occurs in the instance.

If the last rule equates two different constants, no instance satisfies it, and $\Sigma_F$ is refused with `SigmaConstantClash`. It is also refused if $I$ does not conform to $S$, or if the ids for new nulls run out.

In categorical terms, the rows and pairs are the pointwise left Kan extension of $I$ along $F$, with equal pairs identified. The argument is short because no arrow of the schema leads out of a table: nothing can identify two rows, so the colimit at a table is the disjoint union of its fibre. The equations on cells are those that make the comparison between $I$ and $\Delta_F \Sigma_F I$ [below](#the-two-adjunctions) preserve values. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-2).

For instance, suppose that the table `authors` has the columns `name` and `pen_name`, and that the map sends both to `name`. The first author below is accepted, and the second is refused.

```rust
use panproto_inst::{FInstance, RestrictError, RowId, Value, functor_extend};
# use std::collections::{BTreeMap, BTreeSet, HashMap};
# use panproto_inst::{BoundaryProtocols, CompiledMigration};
# use panproto_schema::{Edge, Protocol, ScalarKind, Schema, SchemaBuilder};
# fn column(table: &str, name: &str) -> Edge {
#     Edge {
#         src: table.into(),
#         tgt: format!("{table}.{name}").into(),
#         kind: "prop".into(),
#         name: Some(name.into()),
#     }
# }
# fn schema(
#     protocol: &Protocol,
#     table: &str,
#     columns: &[&str],
# ) -> Result<Schema, Box<dyn std::error::Error>> {
#     let mut builder = SchemaBuilder::new(protocol).vertex(table, "record", None)?;
#     for name in columns {
#         builder = builder
#             .vertex(&format!("{table}.{name}"), "string", None)?
#             .edge(table, &format!("{table}.{name}"), "prop", Some(name))?;
#     }
#     Ok(builder.build()?)
# }
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = Protocol {
#     value_kinds: BTreeMap::from([("string".to_owned(), ScalarKind::Str)]),
#     non_value_kinds: BTreeSet::from(["record".to_owned()]),
#     ..Protocol::default()
# };
# let protocols = BoundaryProtocols { src: &protocol, tgt: &protocol };
# let source = schema(&protocol, "authors", &["name", "pen_name"])?;
# let target = schema(&protocol, "people", &["name"])?;
let mut map = CompiledMigration::default();
map.vertex_remap.insert("authors".into(), "people".into());
for name in ["name", "pen_name"] {
    map.vertex_remap.insert(format!("authors.{name}").into(), "people.name".into());
    map.edge_remap.insert(column("authors", name), column("people", "name"));
}
let author = |name: &str, pen_name: &str| {
    let cells = [("name", name), ("pen_name", pen_name)]
        .map(|(column, text)| (column.to_owned(), Value::Str(text.into())));
    FInstance::new().with_rows("authors", [(RowId(1), cells.into())])
};

let same = author("Ada", "Ada")?;
assert!(functor_extend(&same, &source, &target, &map, protocols).is_ok());

let different = author("Mary Ann Evans", "George Eliot")?;
let refused = functor_extend(&different, &source, &target, &map, protocols);
assert!(matches!(
    refused,
    Err(RestrictError::SigmaConstantClash { row: RowId(1), .. })
));
# Ok(())
# }
```

**`functor_extend` is $\Sigma_F$ with checks around it.** It first adds to the migration the images that the schemas determine: for instance, a source table that the migration does not mention goes to the target table of the same name, if there is one. Let $F$ be the map of this completed migration. If the migration carries no expressions that change field values, the result of `functor_extend` is $\Sigma_F I$. If it does carry them, the result is $\Sigma_F I$ with the expressions applied afterwards to each row.

Three conditions apply that $\Sigma_F$ alone does not have. Every row, cell and pair of the input must have an image. The input must be valid under the source schema, and the output must be valid under the target schema. The last condition covers everything that the target schema declares, so two source rows with equal values are refused if the target column is a unique key.

## Combining rows: $\Pi$

$\Pi_F$ needs a source for every target column. $F$ is **surjective on attributes** when every column of every target table is the image of some kept column.

<a id="L-kan-extensions-3"></a>
**$\Pi_F$ makes one row for each compatible choice of rows.** Let $F$ be surjective on attributes, let $I$ be an instance of $S$, and let $b$ be a bound on product sizes. As with $\Sigma_F$, only the kept part of $I$ is read.

- At a target table with fibre $s_1, \dots, s_k$, there is one row for each choice of a row from each $s_i$ whose cells agree at every pair of columns with the same image. The shared value is the cell of the new row.
- At a target relation, two rows form a pair when, for every kept relation sent to it, the corresponding chosen rows form a pair in $I$.
- A target table with an empty fibre has no columns and receives one row. A target relation to which no relation is sent holds every pair of rows.

For tables without relations, this is the natural join of the fibre on the columns that have the same image. $\Pi_F$ creates no labelled nulls. A row at a table with a one-table fibre keeps its id, and other rows get new ids.

The bound applies before any row is made. If a fibre has two or more tables and the product of their row counts is above $b$, or if a relation to which nothing is sent would hold more than $b$ pairs, the result is `ProductSizeExceeded`. In the example the product is $2 \cdot 2 = 4$, so a bound of 3 refuses it even though the result has one row.

These rows are the limits in the pointwise formula for the right Kan extension. If $F$ is not surjective on attributes, the refusal is `AttributeOutsideImage`, and no operation could take its place: $\Delta_F$ does not read the column that $F$ misses, so the result would need a row for every possible value there, and an instance is finite. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-3).

## The two adjunctions

The three operations determine each other through maps of data. A **homomorphism** $h : I \to J$ between instances of one schema sends each row to a row of the same table and each pair to a pair. It keeps every constant, and it sends each labelled null to one value, the same at every occurrence. We write $\mathrm{Hom}(I, J)$ for the set of homomorphisms. Each of $\Delta_F$, $\Sigma_F$ and $\Pi_F$ also acts on homomorphisms, and preserves identities and composites.

### Sigma and Delta

<a id="L-kan-extensions-4"></a>
<a id="L-kan-extensions-6"></a>
**$\Sigma_F$ is left adjoint to $\Delta_F$.** Let $I$ be an instance of $S'$ that $\Sigma_F$ accepts, and let $J$ be an instance of $T$. There is a bijection

$$
\Phi : \mathrm{Hom}(\Sigma_F I, J) \cong \mathrm{Hom}(I, \Delta_F J),
$$

where $\Phi(h)$ sends a row $r$ at a table $s$ to the copy of $h(r)$ at $s$. It is natural in both variables. For a homomorphism $c : J \to J'$, naturality says that the following square commutes.

$$
\begin{CD}
\mathrm{Hom}(\Sigma_F I, J) @>{\Phi}>> \mathrm{Hom}(I, \Delta_F J) \\
@V{c \,\circ\, -}VV @VV{\Delta_F c \,\circ\, -}V \\
\mathrm{Hom}(\Sigma_F I, J') @>{\Phi}>> \mathrm{Hom}(I, \Delta_F J')
\end{CD}
$$

The bijection comes from two homomorphisms, the **unit** $\eta_I : I \to \Delta_F \Sigma_F I$, which sends each row to its own copy, and the **counit** $\varepsilon_J : \Sigma_F \Delta_F J \to J$, which sends each copy to the row it copies. They satisfy the triangle identities

$$
\Delta_F \varepsilon_J \circ \eta_{\Delta_F J} = \mathrm{id},
\qquad
\varepsilon_{\Sigma_F I} \circ \Sigma_F \eta_I = \mathrm{id}.
$$

If $\Sigma_F$ refuses $I$ because of a clash, then $\mathrm{Hom}(I, \Delta_F J)$ is empty for every $J$. All of this assumes that the row ids and null ids do not run out.

Both triangle identities can be checked on rows, since a homomorphism is determined by what it does to rows: every labelled null stands in some cell. A row goes to its copy and then back to itself. The bijection and its naturality follow from the identities in the usual way. For the last claim, a homomorphism would send two unequal constants to the same value. Proofs: [unit, counit and clash](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-4), [bijection](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-6).

For a user of the library, this means that $\Sigma_F I$ contains only what the target schema forces. Any way of matching the source data with target data $J$, seen through $F$, comes from one and only one homomorphism out of $\Sigma_F I$.

### Delta and Pi

<a id="L-kan-extensions-5"></a>
<a id="L-kan-extensions-7"></a>
**$\Delta_F$ is left adjoint to $\Pi_F$.** Let $F$ be surjective on attributes, let $J$ be an instance of $T$, and let $I$ be an instance of $S'$ such that $\Pi_F I$ is within the bound. There is a bijection

$$
\Psi : \mathrm{Hom}(\Delta_F J, I) \cong \mathrm{Hom}(J, \Pi_F I),
$$

where $\Psi(g)$ sends a row $r$ to the row of $\Pi_F I$ made from the images under $g$ of the copies of $r$. It is natural in $J$. It is natural in $I$ for homomorphisms $I \to I'$ such that $\Pi_F I'$ is within the bound too. The counit $\Delta_F \Pi_F I \to I$ sends each copy to the row that was chosen from its table. The unit $J \to \Pi_F \Delta_F J$ sends each row to the choice of all its own copies. The two triangle identities hold wherever every $\Pi_F$ that they mention is within the bound. The unit exists only if $\Pi_F \Delta_F J$ is within the bound, and the bijection does not need it.

The copies of one row agree wherever they must, since they copy the same cells, so $g$ sends them to a compatible choice. Conversely, a row of $\Pi_F I$ is determined by its choice, so $\Psi(g)$ and $g$ determine each other. Proofs: [unit and counit](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-5), [bijection](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-7).

## Graphs

A graph can hold the same data as a table: one node for each row, a small tree of value nodes for each cell, and one edge for each pair. It also holds ids, positions and decorations that a table does not have. The graph versions are `g_delta`, `g_sigma` and `g_pi` in [`panproto_inst::graph_kan`](https://docs.rs/panproto-inst/latest/panproto_inst/graph_kan/index.html).

The **encoding** $E$ reads a graph as an instance together with a **layout**, which records everything that the table lacks. The **decoding** $D$ writes an instance as a graph according to a layout. A graph is **encodable** over a schema when each of the following holds; otherwise the encoding is refused with `NotEncodable` and the first offender.

- No node is a hyper-edge node, and every node lies at a table or a value vertex.
- Every edge has a label from the schema, with ends at the right vertices, and no two edges share a label and both ends.
- Each table node has exactly one value for each of its columns, and each value node belongs to exactly one cell and forms a scalar, a record or a list.
- No labelled null lies inside a larger value.

<a id="L-kan-extensions-8"></a>
**A graph operation encodes, runs the table operation, and decodes.** For $X$ one of $\Delta$, $\Sigma$ and $\Pi$, the graph operation $g_X$ is defined so that this square commutes.

$$
\begin{CD}
G @>{g_X}>> g_X(G) \\
@V{E}VV @AA{D}A \\
E(G) @>{X_F}>> X_F(E(G))
\end{CD}
$$

Decoding the encoding of an encodable graph $G$ with its own layout returns $G$. For a conforming table and a layout on which decoding succeeds, encoding the decoded graph returns the table. The homomorphisms between two encodable graphs correspond one to one to those between their tables. Thus the two bijections above also hold for graphs, wherever the decoded graphs that they mention exist. This condition is needed since a decoding can run out of ids or fail the encoding check. The layout of the result keeps the ids, positions and decorations that have a single source, and [the proof page](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-8) gives the full rule.

<a id="L-kan-extensions-9"></a>
**The table and graph routes give the same table.** Let $T$ be a conforming instance whose plain decoding $D(T)$ succeeds. If the table operation refuses $T$, then the graph operation refuses $D(T)$ for the same reason. If the table operation accepts $T$ and its result can be decoded, then encoding $g_X(D(T))$ gives $X_F(T)$. This follows from the square, since encoding undoes decoding. The graph route has more refusals, because its value nodes also need ids. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-9).

There is a second graph operation, [`graph_extend`](https://docs.rs/panproto-inst/latest/panproto_inst/graph_restrict/fn.graph_extend.html). It relabels the nodes and edges and identifies nothing, so two parallel edges stay two edges. $\Sigma$ on graphs identifies them.

## Trees

<a id="L-kan-extensions-10"></a>
**On renamings, the tree operations are the graph operations read back as trees.** Suppose that $F$ is one to one on tables, relations, columns, value vertices and inner edges, that its image is all of $T$, and that the migration carries no expressions that change values. For a tree without hyper-edges, [`w_sigma`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.w_sigma.html), [`w_delta`](https://docs.rs/panproto-inst/latest/panproto_inst/adjunction/fn.w_delta.html) and [`wtype_pi`](https://docs.rs/panproto-inst/latest/panproto_inst/pi/fn.wtype_pi.html) relabel the tree and keep all its ids. The graph form of the result is the result of the graph operation.

For such an $F$, every fibre has one table and every column has one source, so no row is copied, no equation arises and nothing is created. Each graph operation is then the same relabelling. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/kan-extensions.md#P-kan-extensions-10).

For other maps the tree operations refuse or differ. A map that merges two vertices would make $\Delta$ put one node in two places, so `w_delta` and `wtype_pi` refuse it with `NonInjectiveVertexMap`. `w_sigma` accepts it and relabels. It does not solve the equations of $\Sigma$, so no clash is reported.

## When each operation refuses

| Operation | Refused when |
|---|---|
| Any, from a migration | A schema cannot be read as tables, or the migration states no map |
| `f_delta` | The data does not conform to $T$, or row ids run out |
| `f_sigma` | The data does not conform to $S$, two constants clash, or null ids run out |
| `functor_extend` | As `f_sigma`; an element has no image; an expression fails; the input or the output is not valid; or the migration needs paths or hyper-edges |
| `functor_pi_along` | $F$ misses a column, the data does not conform to $S$, a product is above the bound, or row ids run out |
| `g_delta`, `g_sigma`, `g_pi` | As the table operation; the input or the output is not encodable; or ids or positions run out |
| `w_delta` | $F$ merges vertices or edges, or an anchor is outside its image (`AnchorOutsideImage`) |
| `w_sigma` | An element has no image, or an expression fails |
| `wtype_pi` | $F$ merges vertices, the root has no image (`RootPruned`), another node has none (`UnmappedAnchor`), an arc has no unique image, or an expression fails |

A refusal returns no partial result. The functions with `partial` in their names, such as `functor_extend_partial`, leave out the elements without an image and list them.

## How this is checked

The proofs are about the reference model, [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). *Ten maps* below are ten fixed maps that merge tables, merge or rename columns, miss a target table or column, or carry relations. They are run on every instance with at most three rows in a table and six in all, with cells from an alphabet of a few values.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Reading a schema](#L-kan-extensions-12) | reference model | schemas with three vertices and at most two edges | yes | every change |
| [Reading a migration](#L-kan-extensions-11) | reference model | every migration between six schemas with one or two tables | yes | every change |
| [$\Delta$](#L-kan-extensions-1), [$\Sigma$](#L-kan-extensions-2), [$\Pi$](#L-kan-extensions-3) | reference model | the ten maps; product bounds 4 and 81 | up to four tables on each side | on changes to `panproto-inst` |
| `functor_extend` and `graph_extend` | reference model | ten maps on graphs with at most four table nodes, without expressions or keys | no | every change |
| [Adjunctions](#the-two-adjunctions) | reference model | units and counits on every instance of the ten maps; bijections on one representative of each class of pairs that differ by renaming rows and nulls | up to four tables on each side | units and counits on changes to `panproto-inst`; bijections weekly and before a release |
| [Graph square](#L-kan-extensions-8) | reference model | graphs with at most four table nodes, for a fixed set of schemas and maps | yes | on changes to `panproto-inst` |
| [Table and graph routes](#L-kan-extensions-9) | follows from the row above | the ten maps | yes | on changes to `panproto-inst` |
| [Trees](#L-kan-extensions-10) | reference model | the trees among the instances of the ten maps | yes | on changes to `panproto-inst` |

## Limits

- `functor_extend` with expressions that change values is not $\Sigma_F$, and the adjunction says nothing about its result. The comparison with the reference model has no expressions.
- A target column that $F$ misses holds a labelled null after $\Sigma_F$. For a recognized kind, such as `string`, the target schema does not accept a labelled null, so `functor_extend` refuses the result unless an expression fills the column. The validator accepts any value at a kind that it does not recognize, and there the labelled null stays in the output. `f_sigma` returns it in both cases.
- The product bound limits the number of combinations examined. It can refuse a call whose result would be small.
- Deciding that two values are equal means comparing canonical bytes. `Int(1)` and `Float(1.0)` are different constants, and they clash.
- The adjunctions for graphs hold where the decoded graphs exist. We do not claim that the graphs over every schema are closed under the three operations.
- The tree operations never combine or copy rows, so a map that merges tables needs the table or graph versions.
