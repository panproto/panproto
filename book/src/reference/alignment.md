# Alignment strategies and scoring

This page lists the strategies that propose matches between two schemas, the scores they receive, and the constraints and weights of the schema search in [`panproto-mig`](https://docs.rs/panproto-mig/latest/panproto_mig/). [Searching for a morphism](../explanation/morphism-search.md) explains the design.

An **anchor** is a proposed match between a source vertex and a target vertex, with a confidence between 0 and 1. The search decides whether a match is used.

## Strategies {#strategies}

The **stringency** of [automatic lens generation](https://docs.rs/panproto-lens/latest/panproto_lens/auto_lens/) selects the strategies. Its levels are `strict`, `balanced` (the default), `lenient` and `exploratory`, and each level runs the strategies of the levels before it. A number in parentheses is the least confidence that the strategy accepts.

| From level | Strategy | Proposes two vertices with |
|---|---|---|
| `strict` | `Exact` | The same identifier |
| `strict` | `ExactSuffix` | The same last segment of the identifier |
| `strict` | `EdgeLabel` | Incoming edges of the same name and kind, from parents of the same kind |
| `balanced` | `Alias` | Names, or names of outgoing edges, that are synonyms in the alias dictionary |
| `balanced` | `TokenSimilarity` | Similar words in the identifiers (0.75; `lenient` 0.55; `exploratory` 0.40) |
| `balanced` | `DescriptionSimilarity` | Similar `description` texts (0.55; `lenient` 0.45; `exploratory` 0.35) |
| `lenient` | `WrapUnwrap` | The same fields, flat on one side and nested on the other |
| `lenient` | `TypeSignature` | Similar outgoing edge kinds and child kinds (0.75; `exploratory` 0.50) |
| `lenient` | `WlRefinement` | A structure that is unique in both schemas, found by Weisfeiler-Leman refinement (2 rounds; `exploratory` 3) |
| `lenient` | `Neighborhood` | Similar edges from parents that are already matched (0.60; `exploratory` 0.45) |
| `exploratory` | `Structural` | Similar degrees and edge kinds (0.40) |
| `exploratory` | `Coerce` | Different kinds with a registered conversion between them |

Every strategy except `Coerce` requires two vertices of the same kind. `ExactSuffix`, `EdgeLabel`, `Alias`, `TokenSimilarity`, `Neighborhood` and `Structural` also require that the target has every constraint of the source with the same value. The search never matches vertices of different kinds, so a `Coerce` anchor does not affect its result. The proposals are returned in [`AutoLensResult::coerce_proposals`](https://docs.rs/panproto-lens/latest/panproto_lens/auto_lens/struct.AutoLensResult.html).

`strict` and `balanced` require a match for every source vertex. `lenient` and `exploratory` can leave source vertices out. A higher level does not always give a better result, because an extra refinement round or a different parent match can remove an anchor.

[`StrategyTag`](https://docs.rs/panproto-mig/latest/panproto_mig/align/enum.StrategyTag.html) has two further values, `UserHint` and `Llm`, for anchors that your own program creates. No strategy in panproto creates an `Llm` anchor.

## Scores

[`aggregate`](https://docs.rs/panproto-mig/latest/panproto_mig/align/evidence/fn.aggregate.html) computes one score for each pair of vertices from all its anchors.

First, the confidence is limited by the kind of input that the strategy read:

| Provenance | Maximum | Strategies |
|---|---:|---|
| `ExactIdentifier`, `UserSupplied` | 1.00 | `Exact`, `UserHint` |
| `DeclaredLabel` | 0.95 | `ExactSuffix` |
| `DeclaredEdgeLabel` | 0.90 | `EdgeLabel`, `Alias` on edge names |
| `Synonym` | 0.85 | `Alias` on identifiers |
| `Derived` | 0.80 | `TokenSimilarity`, `DescriptionSimilarity`, `WrapUnwrap` |
| `Inferred` | 0.75 | `TypeSignature`, `Neighborhood`, `WlRefinement`, `Structural`, `Coerce` |

Second, the rank of the strategy is added. Let $r$ be the rank of the strategy, from 0 to 13, and $c$ the limited confidence. The value of the anchor is

$$
e = \frac{13 - r + c}{14}.
$$

The order is `UserHint`, `Exact`, `EdgeLabel`, `ExactSuffix`, `Alias`, `TypeSignature`, `WrapUnwrap`, `TokenSimilarity`, `DescriptionSimilarity`, `Coerce`, `Neighborhood`, `WlRefinement`, `Structural`, `Llm`. An anchor of a higher rank thus never has a lower value than one of a lower rank. The policy `ConfidenceFirst` uses $e = c$.

Third, the strategies form six families, and each family contributes its largest value $f_j$, or 0 if it has no anchor:

| Family | Strategies |
|---|---|
| User hint | `UserHint` |
| Identifier | `Exact`, `ExactSuffix`, `Alias` on identifiers, `TokenSimilarity` |
| Edge label | `EdgeLabel`, `WrapUnwrap`, `Alias` on edge names |
| Documentation | `DescriptionSimilarity` |
| Structure | `TypeSignature`, `Neighborhood`, `WlRefinement`, `Structural`, `Llm` |
| Coercion | `Coerce` |

Let $h$ be the largest limited confidence of a user hint, or 0. The score of the pair is

$$
s = \max\left(\frac{1}{6}\sum_{j=1}^{6} f_j,\; h\right).
$$

A further anchor can only raise a score or leave it unchanged. The design follows earlier work on combining matchers [@dorahm2002coma; @fariapesquitasantospalmonaricruzcouto2013agreementmakerlight].

Automatic lens generation adjusts the confidences before this computation. It adds 0.05 if both vertices are required fields and subtracts 0.05 if exactly one is. The anchors of `Neighborhood` are computed afterwards and are not adjusted.

It then selects at most one target for each source vertex and one source for each target vertex, in order of score. A pair is considered only if its score is at least 98% of the best score for its source vertex. The selected pairs guide the search as described in [Evidence and pins](../explanation/morphism-search.md#evidence-and-pins).

## Constraints {#constraints}

A search assigns to each source vertex a target vertex or no vertex. The vertices with a target form the **apex** of the result. Every assignment satisfies these constraints.

| Constraint | Condition |
|---|---|
| Vertex kind | A vertex and its target have the same kind. |
| Edge | If both ends of a source edge have targets, a target edge of the same kind joins them. |
| Required edge | If a vertex is kept, both ends of its required edges are kept. |
| Variant | If a coproduct is kept, its variants and their parent vertices are kept. |
| Recursion point | If a recursion marker is kept, the vertex that it refers to is kept. |
| Schema span | The two vertices of a span declared in the schema are both kept or both left out. |
| Hyperedge | The vertices of a hyperedge signature are all kept or all left out. |

Value constraints such as `maxLength` are not part of the search. The [migration check](../how-to/build-migration.md) reports a target that tightens one.

## Results of a search for total mappings {#results}

[`find_morphisms`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/fn.find_morphisms.html) and `find_best_morphism` look for a mapping that gives every source vertex a target. Their results have these meanings.

| Result | Meaning |
|---|---|
| `Ok(None)`, or an empty [`MorphismList`](https://docs.rs/panproto-mig/latest/panproto_mig/hom_search/struct.MorphismList.html) | The search finished and found no total mapping that satisfies the options. |
| `Err(SpanError)` | The search gave no answer. The constraint network could not be built, the search for an isomorphism refused it, or the budget ran out before the first complete assignment. |
| `MorphismList::truncated` is true | More optimal mappings exist than were enumerated. |

## Weights {#weights}

The search minimizes a weighted sum of five costs. Let $V_S$ be the set of source vertices, and let $N_S$ be the set of source vertices with a named outgoing edge.

| Cost | For each item | Divided by | Weight |
|---|---|---|---:|
| Vertex name | Edit distance in bytes, divided by the longer length | $\lvert V_S\rvert$ | 0.25 |
| Edge name | 0 for the same name, 1 for another name or a missing end | Number of source edges | 0.25 |
| Outgoing names | Jaccard distance between the sets of names of outgoing edges, for vertices in $N_S$ | $\lvert N_S\rvert$ | 0.30 |
| Number of outgoing edges | Difference, divided by the larger number | $\lvert V_S\rvert$ | 0.20 |
| Anchor score | $1 - s$ | $\lvert V_S\rvert$ | 0.00 |

A vertex without a target has the full cost in each row that applies to it. The quality of a result is 1 minus the sum. Between results of equal quality, the search prefers the one that keeps more source vertices. Costs are rounded to multiples of $10^{-9}$.

The anchor weight is 0, so scores do not change the result of a direct search by default. To use them, give an evidence table to [`SpanSearch::with_evidence`](https://docs.rs/panproto-mig/latest/panproto_mig/span/struct.SpanSearch.html#method.with_evidence) and set other weights with `with_weights`. [`CostWeights::new`](https://docs.rs/panproto-mig/latest/panproto_mig/solve/cost/struct.CostWeights.html) divides the weights by their sum and refuses a negative or infinite weight.

The weights, limits and ranks are default choices. No set of schemas with known matches was used to choose them.
