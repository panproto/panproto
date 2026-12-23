# What panproto verifies

This page says how far you can rely on the result when you migrate a database, merge two versions of a schema, or write an edited view back to its source. The answer has two parts. First, some operations check their own result on your data. Second, the others rely on proofs and tests made in advance, which cover a stated set of inputs.

## What each kind of check shows

| Kind | What it shows | What it leaves open |
|---|---|---|
| Check at run time | a property of the schema, instance or lens that you passed in | every other input |
| Proof | a law, for every input that meets its conditions, about the reference model | whether production agrees with the model |
| Exhaustive comparison | production agrees with the model on every input of a finite set | inputs outside the set |
| Random comparison | production agrees with the model on the inputs that were generated | all other inputs |

The *reference model* is the crate [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference), a second and much simpler implementation of the core operations. *Production* is the code that you call.

## What is checked when you call it

| Operation | What runs without being asked | What you can ask for |
|---|---|---|
| Schema | nothing, until you call `validate` | [`validate`](https://docs.rs/panproto-schema/latest/panproto_schema/fn.validate.html) lists the defects it finds |
| Migration | [`compile`](https://docs.rs/panproto-mig/latest/panproto_mig/compile/fn.compile.html) checks that the mapped part of the schema keeps its structure | [`check_existence`](https://docs.rs/panproto-mig/latest/panproto_mig/existence/fn.check_existence.html) lists the reasons data may fail to migrate |
| Search for a mapping | the common part of the two schemas is validated | the [certificate](https://docs.rs/panproto-mig/latest/panproto_mig/span/struct.SpanCertificate.html) says whether the best mapping was found |
| Lens | put on a graph or a tree compares the view of its result with the view you gave | [`check_laws`](https://docs.rs/panproto-lens/latest/panproto_lens/laws/fn.check_laws.html) tests five laws on one source |
| Theory | [`compose`](https://docs.rs/panproto-gat/latest/panproto_gat/compose/fn.compose.html) type-checks the result and reports on its parts | `verify_universal` tests one alternative |
| Merge | a merge commit is checked against both sides and the base | |

### Schemas

`validate` checks six conditions: the kinds of the vertices, the shapes of the edges, the sorts of the constraints, the endpoints of required edges, the ends of recursion points, and the declarations of keys and references. It returns a list, and the caller decides what to do with it. The command `schema validate` treats any entry as an error and also type-checks the equations of the protocol's theories. Whether a schema satisfies those equations is a separate question, which `schema verify` answers by trying every assignment of the variables. An equation with more than 10,000 assignments, the default limit, is reported as unchecked.

### Migrations

`compile` does not call `check_existence`. A compiled migration can thus still meet data that it cannot carry over, for instance a string longer than the new schema allows. [Check the mapping](../how-to/build-migration.md#check-the-mapping) shows how to run both.

### Search

If the certificate's `proven_optimal` is true, no mapping scores better under the [scoring rules](./morphism-search.md#what-the-score-measures). The solver writes the certificate itself, and no separate program checks it. A high score is not evidence that the fields mean the same thing.

### Lenses

Put refuses an edited graph or tree if get would not return your view. Put on tables makes no such comparison, and neither does [`EditLens::put_edit`](https://docs.rs/panproto-lens/latest/panproto_lens/edit_lens/struct.EditLens.html#method.put_edit). `check_laws` runs only when you call it, on the source you pass and a finite list of single edits. The coercion classes that a theory or lens document declares are tested on sample values when the document is compiled.

### Theories

`compose` refuses a diagram whose result is not well typed. It also checks whether each part maps into the result by a theory morphism, and it puts the outcome in the [report](https://docs.rs/panproto-gat/latest/panproto_gat/compose/struct.CompositionReport.html) without refusing. `colimit_by_name` runs the same composition and returns the theory without the report, so call `compose` if you need to read it. The method [`verify_universal`](https://docs.rs/panproto-gat/latest/panproto_gat/compose/struct.Composition.html#method.verify_universal) checks the composition against one alternative that you supply.

The theories of the built-in protocols are composed when they are registered. The registrar for ATProto returns an error if this fails. The shared function that most other registrars use panics, and it also checks that rewrite rules terminate and do not conflict. The theories registered through it have no rewrite rules at present, so that second check passes trivially.

### Merges

Before a merge is committed, panproto checks that every vertex of both sides has an image in the result, that nothing else was added, and that the two sides agree on what they share. It then checks the equations of the protocol, if the protocol is registered. Rebase and cherry-pick make the first check too. With `no_commit` or `squash`, the merge stops before these checks. A fast-forward combines nothing and is not checked. [Merge as a pushout](./vcs-semantics.md#merge-as-a-pushout) gives the details.

## What is proved

The [Correctness](../correctness/index.md) part states 206 laws, and [the proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/README.md) are in the `panproto-reference` crate, beside the model they concern. They cover the comparison and encoding of values, reading and writing JSON, TOML, YAML, XML, CSV and TSV, the composition of theories, keys, conversion between trees, tables and graphs, moving data along a schema map, lenses, edits, reference resolution, validation, and splitting data into segments.

The proofs are written by hand and concern the reference model. No part of panproto has been proved correct in a proof assistant. A few laws, among them three of the five lens laws and several laws of validation, are argued and tested without a proof about the model. One of the three lens laws, PutGet, holds in production for graphs and trees because put makes the comparison described [above](#lenses). [How to read these pages](../correctness/index.md#what-the-proofs-cover) lists them.

## How production is tested

| Tests | What they do | When they run |
|---|---|---|
| Ordinary tests | unit tests, most comparisons with the model, and every Rust example in this book | every pull request, every push to `main`, and daily |
| Longer comparisons | lenses, theories, edits, and moving data along a schema map | on changes that affect the crate, and daily |
| Largest finite sets | lens laws, coercions, lists of edits, and pairs of theories | nightly and on a release commit |
| Adjunctions | the [bijections](../correctness/kan-extensions.md#the-two-adjunctions) between sets of maps | weekly and on a release commit |
| Sample files | mapping search on ATProto lexicons, and emitters on the sample files of their grammars | nightly and on a release commit |
| Fuzzing | random input to the schema parsers and to the parts of the mapping search | briefly on pull requests, longer every night |
| Memory checks | AddressSanitizer on the parsers, and Miri on the expression, theory and schema crates | nightly |
| Mutation testing | small faults are put into the code to see whether a test fails | on changed lines in pull requests, and weekly on a sample |

A release is published only from a commit on which the ordinary tests, the longer comparisons its changes affect, the largest finite sets, the adjunctions and the sample files have passed. Mutation testing reports its findings and does not block a release.

### Mapping search

The 77 ATProto lexicons in the repository give 5,852 ordered pairs. Every change is tested by searching all of them and requiring the solver to report an optimum. For 2,804 pairs, the number of assignments is small enough to try them all, and the nightly test confirms the solver's optimum that way. The other 3,048 pairs rest on the solver alone.

### Source code emitters

Of the 261 grammars, 255 have a verified emitter. For 248 of them, the test parses, emits and reparses every sample file of the grammar. The other seven have tests of their own over the constructs that panproto emits. [Verification tiers](./emit-pretty.md#verification-tiers) explains the difference.

## What is not verified

The laws leave out some inputs, and production has known restrictions and defects. Each Correctness page ends with a full list. The table gives the cases most likely to affect a decision.

| Situation | What happens |
|---|---|
| Reading a YAML file with a [preserving reader](../correctness/value-io.md#limits) | Some input that YAML forbids is accepted and can change on output. |
| Reading XML, CSV or TSV with a [preserving reader](../correctness/value-io.md#limits) | Bytes that are not valid UTF-8 can be dropped. A NUL byte in a TSV file can abort the process. |
| An integer type [wider than 128 bits](../correctness/values/coercion.md#limits) | The width is read as 128, so a larger number is refused. |
| A migration whose [expressions change values](../correctness/kan-extensions.md#limits) | The laws about moving data along a schema map do not cover the result of `functor_extend`. |
| A migration that [drops an edge](../correctness/restrict-and-contraction.md#limits) between two records it keeps | The tree engine also removes the records below that edge. The graph engine keeps them. |
| Asking whether [put will accept a view](../correctness/lenses.md#limits) | `check_put_domain` can accept a view that put then refuses. |
| Merging [edits to tables](../correctness/edits.md#limits) | The merge has no proof. The merge of edits to graphs is proved for the model, provided that at most one of the two edits relabels an edge that belongs to a hyper-edge. |
| Validating again [after an edit](../correctness/validation.md#limits) | The report is right if each check records everything it reads. Tests support this condition, and it is not proved. |
| Validating [references](../correctness/validation.md#limits) through a path, a text span, a variable or inline text | They are not checked, and the report is marked incomplete. Some of these forms cannot be [resolved](../correctness/resolution.md#limits) either. |
| Adding a [`SortKey` or `Index` key](../correctness/keys-and-registration.md#limits) to existing data | Validation reports duplicate values as failures, even though the change is classified as not breaking. |
| Building a [model of a theory](../correctness/theory-morphisms.md#limits) | `sigma_model` and `pi_model` ignore rewrite rules and do not check their inputs. |

Three further questions are outside all of these checks. The weights of the mapping search have not been fitted to mappings made by people, so the best score may belong to a mapping you would reject. The time that an exact search takes on schemas unlike the ATProto lexicons has not been measured. And two protocols with the same theory can still have parsers that behave differently.

## See also

- [How to read these pages](../correctness/index.md) explains the laws and their tables.
- [Build a migration](../how-to/build-migration.md) runs the checks on an example.
- [Resource limits](../reference/resource-limits.md) lists the limits after which an operation gives up.
