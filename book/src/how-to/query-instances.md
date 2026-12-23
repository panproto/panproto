# Query instances

Use a query to pick nodes out of a parsed record. A query has an anchor (a schema vertex), an optional path of edge kinds, an optional predicate and an optional list of fields to return. You need a schema and an [instance](../glossary.md#instance) parsed against it.

## Query from TypeScript

This schema is a feed with an array of posts:

```ts
import { Panproto, executeQuery, parseExpr } from '@panproto/core';

const p = await Panproto.init();
const schema = p.protocol('atproto').schema()
  .vertex('feed', 'object')
  .vertex('feed.posts', 'array')
  .vertex('post', 'object')
  .vertex('post.title', 'string')
  .vertex('post.likes', 'integer')
  .edge('feed', 'feed.posts', 'prop', { name: 'posts' })
  .edge('feed.posts', 'post', 'items')
  .edge('post', 'post.title', 'prop', { name: 'title' })
  .edge('post', 'post.likes', 'prop', { name: 'likes' })
  .build();

const instance = p.parseJson(schema, JSON.stringify({
  posts: [{ title: 'first', likes: 3 }, { title: 'second', likes: 30 }],
}));

const popular = executeQuery(
  { anchor: 'post', predicate: parseExpr('likes > 10', p._wasm), projection: ['title'] },
  instance,
  p._wasm,
);
console.log(popular.map((m) => m.fields));
```

```text
[ { title: { Str: 'second' } } ]
```

Field values are tagged with their types. `parseExpr` reads the [expression language](../reference/expression-language.md). `executeQuery` and `parseExpr` take the WebAssembly module, which you reach through `p._wasm`; that field is internal and may change.

## Follow edges

`path` lists edge kinds (not property names), followed in order from the anchor:

```ts
const titles = executeQuery(
  { anchor: 'feed', path: ['prop', 'items'], projection: ['title'] },
  instance,
  p._wasm,
);
console.log(titles.map((m) => m.fields));
```

```text
[ { title: { Str: 'first' } }, { title: { Str: 'second' } } ]
```

## Query from Rust

[`execute_query`](https://docs.rs/panproto-inst/latest/panproto_inst/query/fn.execute.html) takes the query, the instance and the schema. `project` limits the `fields` of each match and leaves its value, id and anchor alone.

```rust,no_run
use panproto_core::gat::Name;
use panproto_core::inst::{InstanceQuery, QueryError, QueryMatch, WInstance, execute_query};
use panproto_core::schema::Schema;

fn titles(schema: &Schema, instance: &WInstance) -> Result<Vec<QueryMatch>, QueryError> {
    let query = InstanceQuery {
        anchor: Name::from("post"),
        project: Some(vec!["id".into(), "title".into()]),
        limit: Some(50),
        ..InstanceQuery::default()
    };

    execute_query(&query, instance, schema)
}
```

With a path, the anchor picks the starting nodes:

```rust,no_run
# use panproto_core::gat::Name;
# use panproto_core::inst::{InstanceQuery, QueryError, WInstance, execute_query};
# use panproto_core::schema::Schema;
# fn run(schema: &Schema, instance: &WInstance) -> Result<(), QueryError> {
let query = InstanceQuery {
    anchor: Name::from("user"),
    path: vec![Name::from("authored")],
    project: Some(vec!["title".into()]),
    ..InstanceQuery::default()
};
let posts = execute_query(&query, instance, schema)?;
# let _ = posts;
# Ok(())
# }
```

## Write predicates

A predicate can read a node's fields, the scalar values of its children by edge label, and the variables `_anchor`, `_id`, `_value` and `_children_count`. The graph builtins (`Edge`, `Edges`, `Children`, `HasEdge`, `EdgeCount`) see the current node.

A node is returned only if the predicate evaluates to `true`. Most evaluation failures exclude the node without an error. A few make the whole query fail, such as reading a child name that two children share; see the [Rust SDK reference](../reference/sdk-rust.md). `limit` applies to nodes in ascending id order, so repeated runs return the same matches. An anchor that the schema does not contain is not reported as an error. Expressions run with the default [resource limits](../reference/resource-limits.md), which a query cannot raise.
