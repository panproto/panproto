# Lenses, protolenses and optics

This page lists the operations, law checks, classification rules and composition rules of the [`panproto-lens`](https://docs.rs/panproto-lens/latest/panproto_lens/) crate.

A **lens** relates instances of a source schema to instances of a target schema [@foster2007combinators]. Let $S$ be the set of source instances and $V$ the set of target instances, called views. A lens has two functions

$$
\mathsf{get} : S \to V \times C
\qquad
\mathsf{put} : V \times C \rightharpoonup S
$$

where $C$ is the set of complements and the half arrow says that `put` is partial. A **complement** records the source data that the view does not show, an idea from work on updating database views [@bancilhonspyratos1981update]. `put` rebuilds a source from a view and a complement, and it refuses a view that no source can produce.

## Operations

| Operation | Behaviour |
|---|---|
| [`get`](https://docs.rs/panproto-lens/latest/panproto_lens/asymmetric/fn.get.html) | Returns the view and its complement. |
| [`put`](https://docs.rs/panproto-lens/latest/panproto_lens/asymmetric/fn.put.html) | Returns a source, or a `LensError`. |
| [`check_put_domain`](https://docs.rs/panproto-lens/latest/panproto_lens/asymmetric/fn.check_put_domain.html) | Returns every condition on the view that fails, without running `put`. A view that passes can still be refused by the last step of `put`. |
| [`compose`](https://docs.rs/panproto-lens/latest/panproto_lens/compose/fn.compose.html) | Joins two lenses into a `LensPath`. The target schema of the first must equal the source schema of the second. |

These functions work on tree instances. The modules [`graph_lens`](https://docs.rs/panproto-lens/latest/panproto_lens/graph_lens/) and [`table_lens`](https://docs.rs/panproto-lens/latest/panproto_lens/table_lens/) hold the graph and table versions.

A [`LensPath`](https://docs.rs/panproto-lens/latest/panproto_lens/lens_path/struct.LensPath.html) is an ordered list of lenses. Its `get` and `put` first join neighbouring stages into one group where the joined lens is known to behave the same. The complement of a path is a list with one entry per group. `put` runs the groups in reverse order, and it returns `PathComplementMismatch` when the number of entries differs from the number of groups. `into_single` converts a path with one group into a lens and refuses a longer path.

## Law checks {#law-checks}

[GetPut and PutGet](../explanation/lenses-roundtrip.md#round-trip-laws) are the two basic laws of a lens. The functions below test them on the source that you pass. A successful check means that the tested cases contained no counterexample.

| Function | Cases tested |
|---|---|
| [`check_get_put`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_get_put.html) | One case: `put` of an unedited view returns the source. |
| [`check_put_get`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_put_get.html) | The unedited view, and each view that differs from it by one edit from a fixed set of edit kinds, if `put` admits it. `get` after `put` must return the same view. |
| [`check_laws`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_laws.html) | GetPut, PutGet and three further properties on the same edits, listed below. Returns the first violation. |
| [`check_put_put`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_put_put.html) | Two edited views $v_1$ and $v_2$: `put` of $v_1$ followed by `put` of $v_2$ gives the same source as `put` of $v_2$ alone. The first view must differ from the view of the source. |
| [`check_laws_exhaustive`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_laws_exhaustive.html) | Every tree of the source schema up to a given number of nodes and edges. |

The further properties in `check_laws` are totality (`put` accepts each view that the domain check admits), stability (a second `put` of the same view changes nothing) and congruence (new identifiers for generated nodes do not change the result). `check_laws` does not test PutPut, which many useful lenses do not satisfy. [What panproto verifies](../explanation/what-is-verified.md) describes the tests and proofs for the lens crate as a whole.

## Optic kinds {#optic-kinds}

[`OpticKind`](https://docs.rs/panproto-lens/latest/panproto_lens/optic/enum.OpticKind.html) classifies a transform by one of the standard kinds of optic [@pickeringgibbonswu2017profunctor]. The kind of a scoped transform depends on the edge that leads to its focus, so it can be decided only for a given schema. This dependence is the idea behind dependent optics [@vertechi2022dependent].

| Kind | Assigned to |
|---|---|
| `Iso` | The identity, and renames of a sort, an operation or an edge |
| `Lens` | Every other elementary transform, such as adding, dropping or coercing a sort |
| `Prism` | A focus reached through a `variant` edge |
| `Traversal` | A focus reached through an `item` or `items` edge |
| `Affine` | A combination of `Lens` and `Prism` |

A `prop` edge, or an edge of any other kind, gives `Lens`. The kind of the edge is then composed with the kind of the inner transform:

| First ∘ second | `Iso` | `Lens` | `Prism` | `Affine` | `Traversal` |
|---|---|---|---|---|---|
| `Iso` | `Iso` | `Lens` | `Prism` | `Affine` | `Traversal` |
| `Lens` | `Lens` | `Lens` | `Affine` | `Affine` | `Traversal` |
| `Prism` | `Prism` | `Affine` | `Prism` | `Affine` | `Traversal` |
| `Affine` | `Affine` | `Affine` | `Affine` | `Affine` | `Traversal` |
| `Traversal` | `Traversal` | `Traversal` | `Traversal` | `Traversal` | `Traversal` |

[`Protolens::optic_kind`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/struct.Protolens.html#method.optic_kind) classifies one step without a schema, and it gives `Lens` for the edge of a scoped step. [`refine_scoped_optic`](https://docs.rs/panproto-lens/latest/panproto_lens/optic/fn.refine_scoped_optic.html) uses the edge kind.

[`check_optic_laws`](https://docs.rs/panproto-lens/latest/panproto_lens/optic/fn.check_optic_laws.html) tests GetPut and PutGet on the unedited view for every kind. For `Prism` and `Affine` it also tests that the view is stable, for `Traversal` and `Affine` it tests one edited view, and for `Iso` it tests that the complement records no lost data.

## Constructors

A **protolens** describes one schema change without fixing a schema. A [`Protolens`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/struct.Protolens.html) stores a precondition and a transform of theory presentations, and instantiating it at a schema gives a lens. A [`ProtolensChain`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/struct.ProtolensChain.html) is an ordered list of protolenses. [Cambria](https://www.inkandswitch.com/cambria/) uses similar combinators for JSON documents [@littvanhardenberghenry2020cambria].

| Module | Returns | Contents |
|---|---|---|
| [`protolens::elementary`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/elementary/) | `Protolens` | Add, drop and rename sorts, operations, edges and equations; pull back along a theory morphism; coerce a sort; scope a transform |
| [`protolens::combinators`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/combinators/) | `ProtolensChain`, or `Protolens` for `map_items` | `rename_field`, `remove_field`, `add_field`, `add_field_with_label`, `hoist_field`, `nest_field`, `pipeline`, `map_items` |
| [`symmetric`](https://docs.rs/panproto-lens/latest/panproto_lens/symmetric/) | `SymmetricLens` | Two lenses with one shared source, used to synchronize their two views |

`directed_eq_checked` and `sort_coerce_checked` test the declared coercion class on sample values and return an error if a sample contradicts it. `directed_eq` and `sort_coerce` do not test it.

## Complement composition {#complement-composition}

[`ComplementCompose::compose`](https://docs.rs/panproto-lens/latest/panproto_lens/asymmetric/trait.ComplementCompose.html) merges two complements of the same lens and source. A path never calls it, because a path keeps the complements of its groups apart.

The merge is a partial operation. It is commutative and associative where it is defined, and the empty complement is its unit. Property tests check these laws on generated tree complements. The merge fails in two cases:

- `ComplementConflict`: the two complements record different data for the same key.
- `Identity`: the two complements come from different lenses, or one of them records data but no lens identity.

`is_compatible` tests whether the merge would succeed.

## Protolens composition {#protolens-composition}

Each protolens has a source and a target **endofunctor**, that is, a precondition together with a transform of theories. Two operations compose protolenses $\eta$ and $\theta$.

| Function | Condition | Result |
|---|---|---|
| [`vertical_compose`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/fn.vertical_compose.html)`(eta, theta)` | The target of $\eta$ equals the source of $\theta$ in precondition and transform, or the source transform of $\theta$ is the identity. Otherwise `CompositionMismatch`. | Source of $\eta$ and target of $\theta$ |
| [`horizontal_compose`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens/fn.horizontal_compose.html)`(eta, theta)` | None | Transform of $\eta$ followed by that of $\theta$, on both sides, with the precondition of $\eta$ |

The elementary constructors have an identity source, so `vertical_compose` accepts any two of them, but the result performs only the transform of $\theta$. To perform both changes in order, put them in a `ProtolensChain` or use `combinators::pipeline`.

The names come from natural transformations [@eilenbergmaclane1945general]. The idea behind the design is that you can migrate a schema and then apply a protolens, or apply the protolens and then migrate, and reach the same lens. [`check_protolens_naturality`](https://docs.rs/panproto-lens/latest/panproto_lens/protolens_nat/fn.check_protolens_naturality.html) checks a narrower statement for one protolens and one base theory: the two routes rename the operations of the theory in the same way. It does not compare the lenses on data.

## Instantiation {#instantiation}

| Function | Behaviour |
|---|---|
| `Protolens::instantiate` | Builds a lens without testing the precondition. Dropping a sort that the schema lacks then gives a lens that changes nothing. |
| `Protolens::instantiate_checked` | Tests the precondition first and returns `ProtolensInapplicable` if it fails. |
| `ProtolensChain::instantiate` | Tests every step against the schema that the earlier steps produce, joins the steps and returns one `Lens`. |
| `ProtolensChain::instantiate_sequential` | Returns a `LensPath` with one stage per step. It tests the steps of a chain of two or more. |
| `ProtolensChain::check_applicability_with` | Tests every step without building a lens. |
| `ProtolensChain::check_applicability` | Tests only the first step. |

## Errors

[`LensError`](https://docs.rs/panproto-lens/latest/panproto_lens/error/enum.LensError.html) is the error type of every operation above, except that the law checks return [`LawViolation`](https://docs.rs/panproto-lens/latest/panproto_lens/error/enum.LawViolation.html). A refused view is `LensError::PutDomain`, and it contains a [`PutDomainError`](https://docs.rs/panproto-inst/latest/panproto_inst/error_detail/enum.PutDomainError.html) that gives the view element and the reason.
