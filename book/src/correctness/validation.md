# Validation

Validation decides whether an instance satisfies its schema, and whether it still satisfies the schema after an edit. It answers with a report that has one of three statuses, *passed*, *failed* or *incomplete*. After an edit it reruns only the checks that the edit can affect. This page says what each status means, when the shorter run gives the same report as a full one, and which checks never affect the status.

## A record with two faults

Take a schema in which a `person` has a required `name` of at most ten characters, and this record:

```json
{ "name": "Augusta Ada King", "note": "check spelling" }
```

The name is too long, and the schema declares no attribute `note`. Validation reports both faults.

```rust
# use panproto_core::gat::CheckStatus;
# use panproto_core::inst::validation::{validate_graph, Violation};
# use panproto_core::inst::{GInstance, Node, Value};
# use panproto_core::schema::{ConstraintSemantics, Edge, EdgeRule, LengthUnit, Protocol, ScalarKind, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = Protocol {
#     name: "people".into(),
#     edge_rules: vec![EdgeRule {
#         edge_kind: "prop".into(),
#         src_kinds: vec!["object".into()],
#         tgt_kinds: vec!["string".into()],
#     }],
#     obj_kinds: vec!["object".into(), "string".into()],
#     constraint_sorts: vec!["maxLength".into()],
#     constraint_semantics: [(
#         "maxLength".to_owned(),
#         ConstraintSemantics::MaxLength(LengthUnit::Chars),
#     )]
#     .into(),
#     value_kinds: [("string".to_owned(), ScalarKind::Str)].into(),
#     non_value_kinds: ["object".to_owned()].into(),
#     ..Protocol::default()
# };
# let name = Edge {
#     src: "person".into(),
#     tgt: "name".into(),
#     kind: "prop".into(),
#     name: Some("name".into()),
# };
let schema = SchemaBuilder::new(&protocol)
    .vertex("person", "object", None)?
    .vertex("name", "string", None)?
    .edge("person", "name", "prop", Some("name"))?
    .constraint("name", "maxLength", "10")
    .required("person", vec![name.clone()])
    .build()?;

let record = GInstance::new()
    .with_node(Node::new(0, "person").with_extra_field("note", Value::Str("check spelling".into())))
    .with_node(Node::new(1, "name"))
    .with_value(1, Value::Str("Augusta Ada King".into()))
    .with_edge(0, 1, name);

let report = validate_graph(&record, &schema, &protocol);
assert_eq!(report.status, CheckStatus::Failed);
assert_eq!(report.diagnostics.len(), 2);
assert!(report.diagnostics.iter().any(|d| {
    d.violation == Violation::UndeclaredAttribute { key: "note".into() }
}));
# Ok(())
# }
```

A [`ValidationReport`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/struct.ValidationReport.html) lists two kinds of entry. A *diagnostic* is a fault that a check found. An *incomplete entry* is a check that could not be decided, together with the reason: for instance, a constraint whose meaning panproto does not know, or an application judgment that nobody supplied. Each entry is either *required* or *advisory*. Schema constraints are required by default. Lexical-space constraints, format annotations and references declared to tolerate unresolved values are advisory by default, and [`ValidationOptions`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/struct.ValidationOptions.html) can change the setting for one declaration.

## What the status says

<a id="L-validation-1"></a>
**Status.** A report is failed when it has a required diagnostic. It is incomplete when it has a required incomplete entry and no required diagnostic. Otherwise it is passed.

A passed report thus means that every required check ran and found nothing. Advisory entries stay in the report and never affect the status. The status is computed from the entries, and decoding a stored report refuses one whose status disagrees with them. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-1).

<a id="L-validation-2"></a>
**Determinism.** Validating the same instance with the same plan, budget and external judgments gives a byte-identical report, in the same process or in another run of the same build. The same holds for the state and the witness that an edit produces, when the starting state, the edit, the admission policy and the witness options are also the same.

Checks run in one fixed order, and every collection whose order reaches the output is sorted. Reports can thus be stored and compared by digest. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-2).

## Validating with a budget

A [`ValidationBudget`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/struct.ValidationBudget.html) limits how many elements the checks may read. Each check is charged for the elements it needs before it runs. The first check that does not fit is skipped, and so is every later one. The report then has one budget entry for each kind of check that was cut, giving the limit, the amount spent and the first element skipped.

<a id="L-validation-7"></a>
**Finite budgets.** Fix the plan, the instance and the external judgments.

1. If the unlimited report is not passed, no budget gives a passed report.
2. If the budget is at least the number of reads that all the checks need, the report is the unlimited one.
3. The skipped checks are a suffix of the fixed order. Every check before the cut has its unlimited outcome.

A check runs with all the elements it reads or it does not run, so a budget cannot change an outcome. A skipped required check leaves a required entry, which keeps the report from passing. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-7).

## Checking again after an edit

A validated instance can be kept with its report in a [`Validated`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/struct.Validated.html) value. The value accepts edits, and each edit is checked before it is applied. Below, the first edit is admitted and the second is refused, and the refusal leaves the instance and the stored state as they were.

```rust
# use std::sync::Arc;
# use panproto_core::inst::validation::{
#     AdmissionPolicy, EditRejection, ExternalVerdicts, ValidatedGraph, ValidationBudget,
#     ValidationOptions, ValidationPlan,
# };
# use panproto_core::inst::{FieldPresence, GInstance, GraphEdit, Node, Value};
# use panproto_core::schema::{ConstraintSemantics, LengthUnit, Protocol, ScalarKind, SchemaBuilder};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let protocol = Protocol {
#     name: "people".into(),
#     obj_kinds: vec!["object".into(), "string".into()],
#     constraint_sorts: vec!["maxLength".into()],
#     constraint_semantics: [(
#         "maxLength".to_owned(),
#         ConstraintSemantics::MaxLength(LengthUnit::Chars),
#     )]
#     .into(),
#     value_kinds: [("string".to_owned(), ScalarKind::Str)].into(),
#     non_value_kinds: ["object".to_owned()].into(),
#     ..Protocol::default()
# };
# let schema = SchemaBuilder::new(&protocol)
#     .vertex("name", "string", None)?
#     .constraint("name", "maxLength", "10")
#     .build()?;
# let text = |s: &str| Some(FieldPresence::Present(Value::Str(s.into())));
# let record = GInstance::new()
#     .with_node(Node::new(1, "name"))
#     .with_value(1, Value::Str("Ada".into()));
let plan = Arc::new(ValidationPlan::compile(&schema, &protocol, &ValidationOptions::default()));
let (budget, external) = (ValidationBudget::default(), ExternalVerdicts::default());
let (mut person, report) = ValidatedGraph::new(plan, record, &budget, &external);
assert!(report.passed());

let fits = GraphEdit::SetValue { node: 1, old: text("Ada"), new: text("Augusta") };
person.apply_edit(&fits, AdmissionPolicy::RequirePassed, &budget, &external)?;

let before = person.clone();
let too_long = GraphEdit::SetValue { node: 1, old: text("Augusta"), new: text("Augusta Ada King") };
let refused = person.apply_edit(&too_long, AdmissionPolicy::RequirePassed, &budget, &external);
assert!(matches!(refused, Err(EditRejection::NotAdmitted { .. })));
assert_eq!(person.instance(), before.instance());
assert_eq!(person.state().canonical_bytes(), before.state().canonical_bytes());
# Ok(())
# }
```

An edit changes the *footprint* of checks: some checks appear because the edit added an element, some disappear, and some must run again because something they read has changed. The three results below hold under one set of conditions.

> **Conditions for checking again.**
>
> 1. The stored state belongs to the current instance. A `Validated` value keeps this true, and `Validated::from_parts` checks it for a state that was stored elsewhere.
> 2. The plan is the same before and after, and the edit applies to the instance.
> 3. The run after the edit has an unlimited budget. The first validation may have had a finite one.
> 4. The outcome of a check depends only on the plan, on its external judgment and on the elements it records as read. The table that maps kinds of change to kinds of check lists every check that a change can affect. Whether an element carries a check depends only on the element and on what it is connected to.
>
> The fourth condition is about the code of the checks. It is tested, and it is not proved.

<a id="L-validation-3"></a>
**The footprint is large enough.** Under conditions 1, 2 and 4, the footprint lists the checks that appear and the checks that disappear, with none missing and none extra. A check that exists both before and after, and that the footprint does not rerun, has the same outcome and reads the same elements in both. The footprint always reruns the checks that an earlier budget skipped and the checks whose external judgment changed.

The footprint may rerun a check that would have given the same outcome. This costs time and does not change the report. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-3).

<a id="L-validation-4"></a>
**One edit.** Under all four conditions, the report after an edit equals the report of validating the edited instance from the start, except for the field that says the report came from an edit.

By the previous result, an outcome that is carried over is the outcome that a new run would find. Every other outcome was computed on the edited instance. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-4).

<a id="L-validation-5"></a>
**A sequence of edits.** Under all four conditions at every step, the stored report after each admitted edit equals the report of validating the current instance from the start with that step's external judgments. An edit that is refused changes neither the instance nor the stored state.

This follows by induction on the number of edits. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-5).

The third condition is needed. Suppose the instance has passed and an edit makes one check run again with a budget of zero reads. The run after the edit skips that one check and keeps the other outcomes. A full validation with a budget of zero reads skips every check that reads an element. The two reports differ, and both differ from the unlimited report.

## Which edits are admitted

The admission policy decides what to do with the report after an edit. [`RequirePassed`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/enum.AdmissionPolicy.html) is the default. `NoNewFailures` is for data that already has faults: it lets you repair one fault while others remain.

<a id="L-validation-12"></a>
**Admission.** `RequirePassed` admits an edit when the new report is passed, and refuses it otherwise. `NoNewFailures` admits an edit when each check that has required entries after the edit had the same required entries before it, byte for byte, and refuses it otherwise. A required check that a budget skipped counts as having one required entry, the budget refusal.

Under `NoNewFailures`, a name that was too long may stay as it was, and it may be shortened to ten characters. Changing it to a different name that is also too long is refused, because the entry records the value. Advisory entries are not compared. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-12).

An admitted edit returns an [`EditWitness`](https://docs.rs/panproto-inst/latest/panproto_inst/validation/struct.EditWitness.html), a record of the checks that ran, the elements each one read and what each one found.

<a id="L-validation-6"></a>
**Witnesses.** Given the state and the instance before the edit, a produced witness verifies against the same plan, edit, policy, budget, external judgments and witness options. If one of these inputs or a recorded field is changed so that the replay computes something different, verification returns an error that gives the field that disagrees.

Verification repeats the edit from the state before it. It uses the same code that produced the witness. It thus detects a witness that was altered or matched with the wrong edit, and it would not detect a mistake in a check. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-6).

## Trees, tables and graphs

Trees, tables and graphs each have their own validator. A tree or a table can also be converted to a graph, and the graph can be validated. The diagnostics agree wherever a check is defined for both.

<a id="L-validation-8"></a>
**Agreement across shapes.** Take a tree or a table that converts to a graph. For every check that both forms have, except the check on fans, the diagnostics of the original are the diagnostics of the graph, with the same number of each, once rows, pairs, nodes and arcs are renamed to the graph elements that represent them.

A *fan* is the instance of a hyper-edge, that is, one parent joined to several labelled children. For fans the two sides agree on which fans are faulty and why, and they may differ in how often each fault is listed: a tree with two equal faulty fans gives one diagnostic, and its graph gives two.

The conversion keeps anchors, labels, values and connections, and the shared checks read nothing else. The checks on a tree's root, parents and reachability have no counterpart in a graph and are not compared. A tree that uses panproto's reserved names, or that has a fan which refers to an absent node, does not convert. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-8).

## Validation around a restriction

A restriction takes data from a source schema to a target schema by dropping what the target lacks (see [Restriction and contraction](restrict-and-contraction.md)). The functions that take both schemas validate the data on both sides:

- [`wtype_restrict`](https://docs.rs/panproto-inst/latest/panproto_inst/wtype/fn.wtype_restrict.html), `wtype_restrict_with_synthesis` and `wtype_restrict_validated` for trees;
- [`functor_restrict`](https://docs.rs/panproto-inst/latest/panproto_inst/table_restrict/fn.functor_restrict.html), `functor_restrict_with_complement` and `functor_restrict_validated` for tables;
- [`graph_restrict`](https://docs.rs/panproto-inst/latest/panproto_inst/graph_restrict/fn.graph_restrict.html), `graph_restrict_with_complement` and `graph_restrict_validated` for graphs.

<a id="L-validation-9"></a>
**Validated restriction.** For the functions listed above, a successful result has a passed report under the target schema. If the input does not pass under the source schema, the function returns [`RestrictError::Validation`](https://docs.rs/panproto-inst/latest/panproto_inst/error/enum.RestrictError.html) with the side `Input` and the report. If the input passes and the restriction runs but its output does not pass, the error has the side `Output`. An error of the restriction itself keeps its own type.

Each function validates the input, restricts and validates the output, and it stops at the first step that does not succeed. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-9).

The functions whose names end in `_with_plan` or `_engine`, and [`restrict_with_complement`](https://docs.rs/panproto-inst/latest/panproto_inst/poly/fn.restrict_with_complement.html) for trees, do not validate. If you call one of them, validate the data yourself.

## Keys and references

A *key* says which values identify an element, and a *reference* says how a value refers to an element through a key. [Keys and registration](keys-and-registration.md) defines both.

<a id="L-validation-11"></a>
**Keys and references.** The check on a key reports each group of two or more elements that have equal key values in the same scope. An element is left out when a key part is absent or null. When the scope is "within an ancestor", the scope is the nearest ancestor of the declared kind, and an element without such an ancestor is reported as outside the scope. The check on a reference looks for elements with the referenced key value in the scope of the element that holds the reference. It reports a dangling reference when it finds none and an ambiguous reference when it finds more than one.

The statement assumes that every key part can be read and compared. A part that cannot be compared leaves the check incomplete. [Argument](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-11).

<a id="L-validation-13"></a>
**One comparison for keys.** Validation and [reference resolution](resolution.md) compare key values in the same way: two values match when the declared equality assigns both of them a key and the two keys are equal. When the declaration specifies a database collation, text has no key. The check on the key is then incomplete, and resolution returns an error. Neither compares the bytes of the text as a substitute.

Both call one function, [`canonical_key_bytes`](https://docs.rs/panproto-inst/latest/panproto_inst/key/fn.canonical_key_bytes.html), and index elements by its result. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-13).

<a id="L-validation-14"></a>
**Variables.** A reference can mean "the definition of this name that comes earlier in the document". With `FirstDefines` it binds to the earliest definition of the name that comes before the occurrence, and with `NearestPreceding` to the latest one that comes before it. If there is none, the occurrence is left unbound. Definitions of the name in another scope are not considered. Names are compared by the equality of the key that defines them, so under numeric equality `1` and `1.0` are one name.

Resolution makes this choice in one pass in document order. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-14).

<a id="L-validation-16"></a>
**Index keys and partly null references.** A schema whose reference goes through a key with the role `Index` is refused with [`KeyRefError::KeyNotResolvable`](https://docs.rs/panproto-schema/latest/panproto_schema/keys/enum.KeyRefError.html), whether or not the reference tolerates unresolved values. When a reference has several nullable parts, resolution treats null parts as follows.

| Referencing values | `NullMatch::Simple` | `NullMatch::Full` |
|---|---|---|
| `("a", "x")` | looked up | looked up |
| `("a", null)` | ignored | recorded as unresolved |
| `(null, null)` | ignored | ignored |

An index key does not promise that its values are unique, so it cannot say which element is meant. A target element with a null key part is never matched, which is why a partly null reference cannot resolve. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-16). [Reference resolution](resolution.md#L-resolution-12) describes what happens to the unresolved values.

## Formats and lexical spaces

Some schema languages attach a type or a format to a value without refusing data that does not fit. JSON Schema's `format` is one case, and the datatype of an RDF literal is another. In the table, *advisory* means the default setting. Each check keeps the stored value as it was.

| Declaration | What is checked | Effect on the status |
|---|---|---|
| <a id="L-keys-and-registration-17"></a>The datatype of a literal | The text is reported when it is outside the XSD lexical space of the datatype, or when it does not convert to the kind that the protocol gives for the datatype. A datatype that the protocol does not list gives an incomplete entry. | Advisory. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-keys-and-registration-17) |
| <a id="L-validation-17"></a>The datatype, when an edge of the data names it | The datatype is read from the edge that the constraint specifies. The checks are then those of the row above. An edge that is missing, repeated or not text gives an incomplete entry. | Advisory. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-17) |
| <a id="L-keys-and-registration-18"></a>A format as an annotation | A text that a named format such as `uuid` rejects is reported. A format that panproto does not know is ignored. | Advisory. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-keys-and-registration-18) |
| <a id="L-validation-19"></a>A width format as an annotation (`int32`, `double` and similar) | The value is reported when it does not convert exactly to that width. | Advisory. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-19) |
| <a id="L-validation-18"></a>A format as an annotation, when the data is parsed | Nothing. Parsing gives the same value, or the same refusal, as it would without the format. | None. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-18) |
| <a id="L-validation-20"></a>A format as an assertion | Parsing refuses a number that does not fit an asserted integer width, so `2147483648` is refused under `int32`. A text that a named format rejects is reported. | Required. [Proof](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-20) |

XSD lexical spaces are checked for nine datatypes: `integer`, `decimal`, `double`, `float`, `boolean`, `date`, `dateTime`, `time` and `gYear`. The check is stricter than conversion in some cases. The year `01999`, for instance, converts to a year and is still reported, because XSD does not allow the leading zero. For any other datatype only the conversion decides.

A constraint may name an edge label that several edges of the schema share. It is then ambiguous, and the report has a required entry even though the check itself would be advisory.

## How this is checked

"The model" is the set of small functions in [`panproto-reference`](https://github.com/panproto/panproto/tree/main/crates/panproto-reference) that the proofs are about. Where a cell says that production is compared with itself, two routes through production are compared and the model is not used.

| Law | Proved | Compared with production, every case | Compared with production, random cases | When |
|---|---|---|---|---|
| [Status](#L-validation-1) | reference model | every sequence of at most three entries; four small instances of each shape | the same small instances | every change |
| [Determinism](#L-validation-2) | argued, not proved | no; production is compared with itself in separate processes on a fixed set of instances | repeated runs in one process | every change |
| [Finite budgets](#L-validation-7) | reference model | three failing graphs at every limit; one passing graph at three limits | the passing graph | every change |
| [Footprint](#L-validation-3) and [one edit](#L-validation-4) | argued, not proved | twelve edits of four small graphs; also production with itself on all small graphs, tables and trees within fixed bounds | the same twelve edits; also production with itself on generated schemas | every change |
| [A sequence of edits](#L-validation-5) | follows from the row above | no; production is compared with itself on all short sequences within fixed bounds | up to four edits of four small graphs | every change |
| [Admission](#L-validation-12) | reference model | all pairs of states of three required checks and one advisory check | the same states | every change |
| [Witnesses](#L-validation-6) | argued, not proved | the admitted edits among the twelve above; altered witnesses are tested on production alone | the same edits | every change |
| [Agreement across shapes](#L-validation-8) | argued, not proved | no | production with itself: generated trees and tables against their graphs | every change |
| [Validated restriction](#L-validation-9) | reference model | one example of each pair of input and output status | the same examples | every change |
| [Keys and references](#L-validation-11) | argued, not proved | no | four people with generated keys; also a separate brute-force search over generated trees, tables and graphs | every change |
| [One comparison for keys](#L-validation-13) | reference model | six equalities on all pairs of seven values | the same pairs | every change |
| [Variables](#L-validation-14) | reference model | all sequences of one to five holders over three names | the same sequences | every change |
| [Index keys and null parts](#L-validation-16) | reference model | four key roles under both policies; five null patterns under both modes | the same cases | every change |
| [Datatypes](#L-keys-and-registration-17), [by edge](#L-validation-17) | reference model | fixed lists of literals, including dates that do not exist, leap seconds and leading zeros | the same literals | every change |
| [Named formats](#L-keys-and-registration-18), [width formats](#L-validation-19) | reference model | six formats on eight values | the same values, and generated texts for `uuid` | every change |
| [Formats when parsing](#L-validation-18), [as assertions](#L-validation-20) | reference model | nine number texts under each width format; five texts for `uuid` | the same number texts | every change |

Two more comparisons are test coverage and state no law of their own.

| Coverage | What is compared | When |
|---|---|---|
| <a id="L-validation-10"></a>Edges join the right kinds of node | The diagnostics for edges whose ends have the wrong anchor agree with the endpoint equations of the graph theory. This is checked on every graph of at most four nodes and four edges over one schema, and on every graph of at most three nodes and three edges over two others. [Details](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-10) | every change |
| <a id="L-validation-15"></a>Refused declarations | The production check of declarations and the model refuse the same faulty keys, sort keys, target sets, guards and references, on a fixed list of declarations and on random variations. [Details](https://github.com/panproto/panproto/blob/main/crates/panproto-reference/proofs/validation.md#P-validation-15) | every change |

## Limits

- The fourth condition for checking again rests on tests. A check that read an element without recording it could make the report after an edit wrong. The tests compare edits with full validation to find such a check.
- Verifying a witness starts from the state before the edit. If you do not trust that state, validate the instance from the start.
- External judgments are supplied by the application. A required external check without a judgment leaves the report incomplete. The validating restriction functions have no parameter for external judgments, so they refuse data under a schema that has such a check on any of its elements.
- Validation does not check references whose source is a path, a standoff annotation, a variable or an inlined value. Each leaves a required incomplete entry in every report. Resolution handles them.
- Validation does not read `NullMatch`. A nullable reference that is partly null passes validation under `Full`, and resolution then records it as unresolved.
- The two format rows for annotations are stated for text and, for width formats, for numbers. A named format applied to a number or another nontext value gives an incomplete entry.
- `Format` supports [sixteen named formats](https://docs.rs/panproto-inst/latest/panproto_inst/validation/enum.ValueFormat.html). As an assertion, any other name gives a required incomplete entry. Of the sixteen, only `uuid` (the text form in RFC 9562) is compared with the model.
- Determinism is checked between processes of one native build. Native and WebAssembly builds are not compared here.
