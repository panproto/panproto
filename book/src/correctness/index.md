# How to read these pages

Each page in this part takes one kind of operation, shows it on a small example, and states the laws it satisfies. The laws tell you which results you can rely on, and under which conditions. [What panproto verifies](../explanation/what-is-verified.md) is a shorter summary, arranged by the function you call.

## What the proofs cover

The proofs concern a reference model, the crate [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference). It implements each operation a second time, directly from its definition, with exact arithmetic and without regard to speed. It depends on no other panproto crate.

The code you call, which these pages call *production*, is linked to the reference model by two kinds of test. An *exhaustive comparison* runs both on every input of a finite set, such as all graphs with at most two nodes and one edge. A *random comparison* runs both on generated inputs, which can be larger. A refusal counts as a result: the test translates production's error into the model's error and compares the two. On inputs that no test has tried, agreement between production and the model is expected but not proved.

Every chapter below uses both kinds of comparison, though not for every law. The table on each page gives the inputs compared for each law and says when the tests run. The exceptions are seven laws about [readers that preserve the source bytes](./value-io.md#preserving-source-bytes). For six of them, production and the model are tested separately. The seventh concerns [XML namespace prefixes](./value-io.md#L-value-io-31) and is tested on the model alone.

A few laws are argued on their page and tested, but are not proved:

- for [lenses](./lenses.md#the-laws), Totality, Congruence, and PutGet for tables. For graphs and trees, PutGet is not a law of the model either. It holds in production by construction, because put checks it before it returns;
- for [validation](./validation.md#how-this-is-checked), determinism, checking again after an edit, witnesses, agreement between shapes, and keys and references;
- for [theories](./theories.md#how-this-is-checked), the canonical bytes, and the fact that the built-in theories compose, which is established by composing each of them.

## The parts of a page

A page opens with a question and an example. The sections after it define the terms and state the laws, each with its conditions, the reason it holds, and a link to its proof. Two sections close the page.

"How this is checked" is a table with one row for each law or group of laws:

| Column | What it says |
|---|---|
| Proved | *reference model* means that the law is proved for the model. *follows from the row above* means that it is a consequence of an earlier law. *argued, not proved* means that the page gives a reason and the tests supply the evidence. *by construction in production* means that the function you call checks the property on its own result and refuses if it fails. |
| Compared with production, every case | the finite set of inputs in the exhaustive comparison |
| Compared with production, random cases | the kind of inputs that are generated |
| When | on every change, on changes that affect the crate, or on a schedule and before a release |

"Limits" lists the inputs that the laws leave out and the known restrictions and defects of production.

The proofs are in the `panproto-reference` crate, beside the model they concern. [About the proofs](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/README.md) gives their notation and assumptions and shows how to run the tests that each one names.

## The pages

There are 206 laws. Each has at least one test, which its proof page names.

| Page | Laws |
|---|---:|
| [What a value keeps](./values.md) | 4 |
| [Reading values under a kind](./values/coercion.md) | 9 |
| [Floats and decimals](./values/numbers.md) | 11 |
| [Dates and times](./values/temporals.md) | 10 |
| [Bytes and expressions](./values/bytes-and-expressions.md) | 7 |
| [Reading and writing values](./value-io.md) | 31 |
| [Checking and composing theories](./theories.md) | 11 |
| [Morphisms, entailment and models](./theory-morphisms.md) | 2 |
| [Keys and registration](./keys-and-registration.md) | 13 |
| [Trees, tables and graphs](./representation.md) | 8 |
| [Moving data along a schema map](./kan-extensions.md) | 12 |
| [Restriction and contraction](./restrict-and-contraction.md) | 10 |
| [Lens laws](./lenses.md) | 11 |
| [Lenses across trees, graphs and tables](./lenses-across-shapes.md) | 5 |
| [Composing lenses](./lens-composition.md) | 6 |
| [Edits](./edits.md) | 9 |
| [Reference resolution](./resolution.md) | 15 |
| [Validation](./validation.md) | 22 |
| [Segments](./segments.md) | 10 |
