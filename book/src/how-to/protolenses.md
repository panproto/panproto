# Reuse a lens across schemas

Use a protolens when the same change applies to many schemas. A [protolens](../glossary.md#protolens) is a change together with a precondition on the schema; giving it a schema that satisfies the precondition yields a [lens](../glossary.md#lens). You need the Rust crate [`panproto-lens`](https://docs.rs/panproto-lens/latest/panproto_lens/).

## Declare a chain

The functions in [`combinators`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/combinators/) build common changes. Each returns a `ProtolensChain`, a list of protolenses applied in order. This one renames the property `legacy_id` to `id`:

```rust,no_run
use panproto_lens::protolens::{ProtolensChain, combinators};

# fn main() {
let rename_legacy_id: ProtolensChain = combinators::rename_field(
    "user", "user:legacy_id", "legacy_id", "id",
);
# let _ = rename_legacy_id;
# }
```

The chain does not yet refer to any concrete schema.

## Instantiate the chain at a schema

```rust,no_run
# use panproto_lens::protolens::{ProtolensChain, combinators};
# use panproto_core::schema::{Protocol, Schema, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let rename_legacy_id: ProtolensChain = combinators::rename_field("user", "user:legacy_id", "legacy_id", "id");
# let protocol: Protocol = panproto_core::protocols::atproto::protocol();
# let user_schema: Schema = SchemaBuilder::new(&protocol)
#     .vertex("user", "object", None)?
#     .vertex("user:legacy_id", "string", None)?
#     .edge("user", "user:legacy_id", "prop", Some("legacy_id"))?
#     .entry("user")
#     .build()?;
let lens_for_users = rename_legacy_id.instantiate(&user_schema, &protocol)?;
# let _ = lens_for_users;
# Ok(()) }
```

`ProtolensChain::instantiate` checks each step's precondition against the schema that step receives, then builds one `Lens`. A schema that lacks the `legacy_id` edge is refused with the unmet conditions; `check_applicability` returns them without building anything. A single `Protolens::instantiate` skips the check, and `instantiate_checked` performs it.

If you need the stages separately, `instantiate_sequential` returns a [`LensPath`](https://docs.rs/panproto-lens/latest/panproto_lens/lens_path/struct.LensPath.html), one lens per step:

```rust,no_run
# use panproto_lens::protolens::{ProtolensChain, combinators};
# use panproto_core::schema::{Protocol, Schema, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let rename_legacy_id: ProtolensChain = combinators::rename_field("user", "user:legacy_id", "legacy_id", "id");
# let protocol: Protocol = panproto_core::protocols::atproto::protocol();
# let base_schema: Schema = SchemaBuilder::new(&protocol)
#     .vertex("user", "object", None)?
#     .vertex("user:legacy_id", "string", None)?
#     .edge("user", "user:legacy_id", "prop", Some("legacy_id"))?
#     .entry("user")
#     .build()?;
let path = rename_legacy_id.instantiate_sequential(&base_schema, &protocol)?;
println!("{} stage(s)", path.stages().len());
# Ok(()) }
```

## Apply two changes in order

Put both protolenses in a `ProtolensChain`, which applies them in order:

```rust,no_run
use panproto_inst::Value;
use panproto_lens::protolens::{ProtolensChain, elementary};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let chain = ProtolensChain::new(vec![
    elementary::rename_sort("string", "text"),
    elementary::add_sort("tags", "array", Value::Null),
]);
# assert_eq!(chain.steps.len(), 2);
# Ok(()) }
```

Do not use `vertical_compose` for this with elementary constructors. It accepts any two of them, but the result performs only the transform of the second. [Protolens composition](../reference/lens-combinators.md#protolens-composition) gives the rule.

## Scope a transform

`elementary::scoped` applies a protolens to the part of a schema under one vertex:

```rust
use panproto_lens::protolens::elementary;

let inner = elementary::rename_edge_name("post", "tags", "tags", "labels");
let scoped = elementary::scoped("post:tags", inner);
```

How the scoped change behaves depends on the edge that leads to the focus. At construction no schema is known, so `optic_kind` returns a conservative answer. Read the edge from your schema and refine it with `refine_scoped_optic`:

```rust
use panproto_lens::protolens::Protolens;
use panproto_lens::{OpticKind, refine_scoped_optic};
use panproto_schema::Schema;

fn classify_scoped(schema: &Schema, scoped: &Protolens) -> OpticKind {
    let incoming = schema
        .incoming_edges("post:tags")
        .iter()
        .find(|edge| edge.src.as_ref() == "post")
        .expect("post:tags must have an incoming edge from post");

    refine_scoped_optic(incoming.kind.as_ref(), scoped.optic_kind())
}
```

A `prop` edge gives one focus, an `item` or `items` edge gives a traversal over elements, and a `variant` edge gives a prism over one case. Unknown edge kinds are treated as `prop`, so validate the schema against its protocol first. The full table is under [Optic kinds](../reference/lens-combinators.md#optic-kinds). The name comes from dependent optics [@vertechi2022dependent], though panproto only classifies by edge kind.

## Check the laws

Run [`check_optic_laws`](https://docs.rs/panproto-lens/latest/panproto_lens/optic/fn.check_optic_laws.html) with the refined kind, the lens and an instance. For a prism it cannot check the review law, because this layer has no review operation. The classification alone proves nothing about the laws.
