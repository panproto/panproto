# Validation: proofs

These are the proofs for [Validation](https://panproto.dev/book/correctness/validation.html). They concern the
functions in `panproto-reference`. [About the proofs](./README.md) gives the notation.

Validation has three linked obligations. First, whole-instance validation must return the same typed outcome for the same schema, protocol, instance, budget, and external evidence. Second, incremental validation must preserve that outcome while recomputing only the checks whose dependencies changed. Third, the smaller validation predicates used by keys, references, indices, and format annotations must agree with their production uses. The first two blocks concern lexical spaces and annotated formats. Laws 1 to 12 concern whole-instance validation, incremental validation, admission, and the validation boundary of restriction. Laws 13, 14 and 16 to 20 fix the auxiliary predicates. The blocks for laws 10 and 15 describe bounded comparisons.

The notation $P$ names a compiled validation plan, $I$ an instance, $X$ an external-verdict projection, and $c$ one check instance. We write $O(P,X,I,c)$ for the ordered diagnostic and incomplete entries produced at $c$, and $R(P,X,I,c)$ for the ordered carrier references read at $c$. Equality of two production reports below includes status, diagnostics, incomplete entries, coverage, multiplicity, and order. A production report and a reference report are compared on status, every diagnostic and incomplete entry with multiplicity and order, and, where stated, coverage counts.

<a id="P-keys-and-registration-17"></a>

## Lexical-space validation preserves the literal and reports ill-typed values as advisory

Used at [Lexical-space validation preserves the literal and reports ill-typed values as advisory](https://panproto.dev/book/correctness/validation.html#L-keys-and-registration-17).

### Statement

Let $s$ be a stored literal lexeme and let $d$ be its declared datatype. If the datatype table assigns $d$ a kind, lexical-space validation reports a `ValueConstraint` diagnostic exactly when $d$ is an XSD datatype whose lexical space is checked and $s$ lies outside that space, or $s$ does not coerce under the assigned kind. The checked lexical spaces are those of `integer`, `decimal`, `double`, `float`, `boolean`, `date`, `dateTime`, `time` and `gYear`. If the table does not assign $d$ a kind, validation reports `UnsupportedDeclaration`. Both entries preserve $s$. Unless `ValidationOptions` makes the constraint required, both are advisory and do not make an otherwise valid graph fail admission.

### Outside the domain

Syntax errors remain parser errors. This law begins after a literal and its datatype have been parsed and stored. It does not claim that the general panproto value readers implement every datatype's lexical grammar.

### Definitions used

A *known datatype* is one present in the protocol's value-kind table. A *derived value* is the successful result of coercing the stored lexeme under that kind. `ConstraintSemantics::LexicalSpace` compiles to a `ValueConstraint` check whose default requirement is advisory.

### Proof

1. `ValidationPlan::compile` resolves the datatype through the edge named by the lexical-space declaration.
2. A known datatype supplies the kind used by the compiled check. For one of the nine datatypes the check first matches $s$ against the datatype's lexical production and its constraints, and it then coerces $s$. It emits a value-constraint diagnostic exactly when either step fails. The first step is needed in the statement: the year `01999` coerces and is outside the lexical space of `gYear`.
3. An unknown datatype cannot supply that check and produces the typed incomplete reason `UnsupportedDeclaration`.
4. Under the default requirement both branches are advisory. Thus neither changes a passing report to failure, and validation has no operation that could replace the graph's stored lexeme; the differential reads the lexeme back after validation.

### Tests

- Differential test: `lexical_space_outcomes_match_the_datatype_table_reference` in `panproto-inst::reference_keys`
- Differential test: `randomized::lexical_space_admission_and_preservation_match_on_generated_literals` in `panproto-inst::reference_keys`

<a id="P-keys-and-registration-18"></a>

## An annotated format is preserved and checked only as advisory

Used at [An annotated format is preserved and checked only as advisory](https://panproto.dev/book/correctness/validation.html#L-keys-and-registration-18).

### Statement

For `ConstraintSemantics::AnnotatedFormat`, validation preserves the stored value and compiles every recognized format check with advisory requirement, unless `ValidationOptions` overrides the requirement of that constraint. A failed recognized check on a text value emits a `ValueConstraint` diagnostic without failing admission. An unrecognized annotation does not impose a required assertion. By contrast, the separate `Format` semantics may require the same recognized predicate.

### Outside the domain

This law does not govern `ConstraintSemantics::Format`, nor a dialect that explicitly enables a format-assertion vocabulary. Those declarations may make a recognized format predicate required.

### Definitions used

An *annotated format* is a named constraint whose semantics are `AnnotatedFormat(family)`. Preservation means that validation leaves the graph value unchanged. The bounded executable carrier uses the recognized `uuid` predicate under both annotated and asserting semantics, and one unrecognized annotation. The reference recognizer reads RFC 9562's textual form: 36 characters, hyphens at positions 8, 13, 18 and 23, and a hexadecimal digit of either case elsewhere.

### Proof

1. Compilation distinguishes `AnnotatedFormat` from `Format` before selecting the same family-specific predicate.
2. The annotated branch sets the default requirement to advisory. Thus a failed predicate records a diagnostic but leaves the report passing.
3. The asserting branch uses required status, so the same failed predicate fails admission. An unrecognized annotation names no predicate, so compilation adds no check for it and its value is neither reported nor refused.
4. Validation borrows the input graph and returns a report. The bounded differential reads the graph after both checks and confirms that its string is unchanged.

### Tests

- Differential test: `annotated_formats_match_the_independent_recognizer` in `panproto-inst::reference_keys`
- Differential test: `randomized::annotated_format_admission_and_preservation_match_on_generated_strings` in `panproto-inst::reference_keys`

<a id="P-validation-1"></a>

## Passed status means that no required check is open

Used at [Passed status means that no required check is open](https://panproto.dev/book/correctness/validation.html#L-validation-1).

### Statement

A report is `Passed` exactly when it contains neither a required diagnostic nor a required incomplete entry. It is `Failed` when at least one required diagnostic exists. Otherwise, it is `Incomplete` exactly when at least one required incomplete entry exists. Advisory entries do not alter status.

### Outside the domain

There is none. The fold accepts an empty sequence, whose status is `Passed`, and it accepts any finite mixture of required and advisory entries.

### Definitions used

An *open required check* is a required diagnostic or required incomplete entry. `CheckStatus::all` is conjunction on `Passed`, `Incomplete`, and `Failed`, with `Passed` as its unit and `Failed` absorbing.

### Proof

1. `status` maps every required diagnostic to `Failed` and every required incomplete entry to `Incomplete`.
2. The conjunction fold returns `Failed` when either input sequence contributes `Failed`; otherwise, it returns `Incomplete` when the incomplete sequence is nonempty.
3. When both required sequences are empty, the fold retains its unit `Passed`. Filtering removes advisory entries before this calculation.

### Tests

- Differential test: `status_fold_agrees_with_the_reference_on_every_short_entry_sequence` in `panproto-inst::reference_validation`
- Differential test: `status_law_holds_with_external_verdicts_on_every_shape_status` in `panproto-inst::reference_validation`
- Differential test: `whole_validation_agrees_exactly_on_the_compact_three_shape_carrier` in `panproto-inst::reference_validation`
- Differential test: `randomized::compact_reports_match_on_generated_shape_and_case` in `panproto-inst::reference_validation`
- Production test: `status_soundness_over_random_verdict_sets` in `panproto-inst::validation`

<a id="P-validation-2"></a>

## Reports and witnesses are deterministic

Used at [Reports and witnesses are deterministic](https://panproto.dev/book/correctness/validation.html#L-validation-2).

### Statement

Fix $P$, $I$, $X$, and a budget. Repeated validation produces byte-identical reports. Repeated incremental execution from the same trusted state, edit, policy, budget, external projection, and witness options produces byte-identical states and witnesses. This includes the order and multiplicity of every finding and refusal.

### Outside the domain

The claim does not compare inputs that differ in application-supplied external evidence or in witness options. It also does not identify observationally similar values whose canonical bytes differ. It compares runs of one native build in separate processes. Identity between the native build and the WebAssembly build on a frozen corpus is a further obligation that this page does not discharge and no test listed here checks; it belongs to the conformance checks for the bindings.

### Definitions used

*Deterministic order* is ascending `CheckInstance` order, followed by each finding type's canonical order. A report or witness is *byte-identical* when its canonical writer emits the same bytes; equality of a field projection does not suffice.

### Proof

1. Every iteration whose order reaches a report, state or witness is over an ordered collection or is followed by a canonical sort. Hashed collections occur, but only for keyed lookup: a node's named fields are stored in a hash map and are read either by name or through the field enumeration, which sorts them by name before returning; the incidence lists, the placeholder table and the strongly connected component and breadth-first search bookkeeping inside the checks are hash maps read only by key, while the component search itself iterates an ordered map. Key and reference indexes are ordered maps and an ordered list.
2. Evaluation traverses the canonical schedule once and sorts every per-check vector before report construction.
3. Canonical writers serialize fields in declaration order and ordered collections in key order. By steps 1 and 2 the values handed to the writers, and their order, are functions of the inputs alone, so equal inputs produce equal bytes in separate processes. The process differential checks the report bytes, the witness bytes and the committed state bytes.

### Tests

- Production test: `validation_reports_are_identical_across_processes` in `panproto-inst::validation_laws`
- Production test: `validation_witnesses_are_identical_across_processes` in `panproto-inst::validation_incremental`
- Reference test: `reference_validation_anchors_are_stable_on_compact_native_carriers` in `panproto-inst::validation_laws`
- Differential test: `randomized::compact_reports_match_on_generated_shape_and_case` in `panproto-inst::reference_validation`

<a id="P-validation-3"></a>

## A footprint contains every changed dependency

Used at [A footprint contains every changed dependency](https://panproto.dev/book/correctness/validation.html#L-validation-3).

### Statement

Let an applicable edit take $I$ to $I'$, from a trusted state paired with $I$. The footprint's `created` and `retired` sets are exactly the two differences between the check-instance sets of $I$ and $I'$. Every persistent check outside `rerun` has equal ordered outcomes and equal read sets before and after the edit. `rerun` contains every persistent instance that a finite baseline budget skipped and every persistent external instance whose verdict or missingness changes. The footprint's `reads` set is exactly the union of baseline and target reads stated by the rerun, created, and retired partitions.

### Outside the domain

The law assumes a trusted state paired with $I$, the same compiled plan on both sides, an applicable normalized edit, and the target external projection. A lowering or application error has no footprint under this law. The argument below is conditional. It rests on trace completeness, trigger completeness and locality, defined below, as conditions on the production checks. The three conditions are tested and are not proved, so this law is not a theorem about production or about the reference model.

### Definitions used

The *persistent set* is the intersection of the baseline and target check-instance sets. The *exact read union* contains both baseline and target reads for rerun instances, target reads for created instances, and baseline reads for retired instances. A *trusted state* of $I$ is a state that `Validated::from_parts` accepts for $I$: its stored open bundles, budget cuts, coverage, external projection and key indexes are those that evaluation of $I$ produces. *Trace completeness* (T) says that an instance's outcome and read sequence are a function of the plan, its external verdict and the values at the elements it reads. *Trigger completeness* says that every element kind whose change can alter an instance's outcome or read set either names that instance's kind in the trigger table or reaches the instance through candidate expansion. *Locality* says that whether an element carries a local check instance depends only on the element and its incident elements, so every element whose instances can appear or vanish is a candidate subject of the edit.

### Proof

1. The footprint applies the edit to a clone and enumerates instances at the candidate subjects on both sides, together with every whole-instance check and every non-local check that a trigger names. By locality, an instance that appears or vanishes has a candidate subject, so the set differences at the candidates are the whole differences, and `created` and `retired` are exact.
2. Every persistent instance whose kind the edit's element kinds trigger, at a candidate subject or with a non-local class, is a rerun candidate. Its baseline and target traces are recomputed, and it is rerun when either trace meets the touched elements. By trace completeness, an instance none of whose read elements changed has the same reads and outcome on both sides; by trigger completeness, every instance one of whose reads changed is a rerun candidate.
3. Two classes are rerun whatever the triggers say: every persistent instance in the baseline's exact budget-skipped suffix, whose stored outcome is a budget refusal rather than its evaluated outcome, and every persistent external instance whose verdict or missingness differs between the two projections.
4. Each partition contributes reads from the side on which that check exists. The differential compares production's footprint with an independent model that builds both complete schedules, takes their exact set differences, finds every persistent instance whose outcome or read set changed, and assigns reads to production's partitions.

### Tests

- Differential test: `incremental_transitions_agree_with_the_independent_reference` in `panproto-inst::reference_validation`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_graph_transition` in `panproto-inst::validation_incremental`
- Reference test: `reference_incremental_witness_anchor_verifies` in `panproto-inst::validation_incremental`
- Differential test: `randomized::incremental_footprints_reports_and_witnesses_match_on_generated_carrier_edits` in `panproto-inst::reference_validation`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_table_transition` in `panproto-inst::validation_incremental`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_tree_step` in `panproto-inst::validation_incremental`
- Production test: `footprint_soundness` in `panproto-inst::validation_incremental`

<a id="P-validation-4"></a>

## Incremental and whole-instance reports agree after one edit

Used at [Incremental and whole-instance reports agree after one edit](https://panproto.dev/book/correctness/validation.html#L-validation-4).

### Statement

Under the premises of [L-validation-3](#P-validation-3), including its three tested conditions, an unlimited `check_edit` report is canonically equal to whole-instance validation of $I'$ under the target external projection, after rewriting only the whole report's scope to the corresponding edit scope.

### Outside the domain

The edit must lower and apply. The target validation budget is unlimited. The baseline may have used a finite budget because checks skipped there are reconsidered by the transition.

### Definitions used

*Edit agreement* means equality of status, every diagnostic, every incomplete entry, and every coverage entry. Scope rewriting changes no validation finding.

### Proof

1. Under [L-validation-3](#P-validation-3), every persistent instance outside the rerun set has equal outcomes on $I$ and $I'$, and its stored bundle is its evaluated outcome on $I$, since every instance that a finite baseline budget skipped is in the rerun set. Carrying its stored bundle thus carries its outcome on $I'$.
2. The transition evaluates every rerun and created check against $I'$ and removes every retired outcome.
3. These three partitions cover the complete target schedule. Whole validation evaluates the same checks, so report construction differs only in scope. The independent model splices the target outcomes of the rerun and created instances into the baseline outcomes of the rest and finds the target's whole report; the differential compares production's edit report with that spliced report on the same rerun set.

### Tests

- Differential test: `incremental_transitions_agree_with_the_independent_reference` in `panproto-inst::reference_validation`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_table_transition` in `panproto-inst::validation_incremental`
- Reference test: `reference_incremental_witness_anchor_verifies` in `panproto-inst::validation_incremental`
- Differential test: `randomized::incremental_footprints_reports_and_witnesses_match_on_generated_carrier_edits` in `panproto-inst::reference_validation`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_graph_transition` in `panproto-inst::validation_incremental`
- Production test: `footprint_soundness_and_edit_agreement_hold_on_every_bounded_tree_step` in `panproto-inst::validation_incremental`
- Production test: `edit_agreement` in `panproto-inst::validation_incremental`

<a id="P-validation-5"></a>

## Agreement composes across admitted edit sequences

Used at [Agreement composes across admitted edit sequences](https://panproto.dev/book/correctness/validation.html#L-validation-5).

### Statement

Assume the three tested conditions of [L-validation-3](#P-validation-3). Start from a trusted validated instance. Apply a sequence of edits, each under an unlimited transition budget. After every admitted edit, the stored state report is canonically equal to whole-instance validation of the current instance, under an unlimited budget and that step's external projection. Every rejected edit leaves the canonical instance and state bytes unchanged.

### Outside the domain

Each generated edit must lower to an applicable normalized transition. The law quantifies over both admission policies and over the external projection supplied at each step. A finite transition budget is outside the domain: the transition charges only the rerun and created instances, while whole validation under the same budget charges the whole schedule, so the two cut at different places. The counterexample is recorded as a test: from a passed baseline, an edit that reruns one instance under `max_reads: Some(0)` yields a report that differs both from whole validation under `Some(0)` and from whole validation under an unlimited budget. The initial value may have been validated under a finite budget.

### Definitions used

The *sequence agreement* is the induction of one-step edit agreement across committed states. *Atomic rejection* means equality of both instance bytes and state bytes before and after the rejected call. A *trusted state* of an instance $I$ is a state that `Validated::from_parts` accepts for $I$: its stored open bundles, budget cuts, coverage, external projection and key indexes are those that evaluation of $I$ produces.

### Proof

1. Initialization stores the state built by whole-instance validation, which is the trusted state of the initial instance. The induction hypothesis is that the committed state is the trusted state of the current instance.
2. If a step is admitted, `apply_edit` commits the state that the transition built for $I'$. Under the hypothesis and an unlimited transition budget, [L-validation-4](#P-validation-4) makes that state's report canonically equal to whole validation of $I'$. The transition evaluated every rerun and created instance on $I'$ and carried every other persistent outcome, which [L-validation-3](#P-validation-3) equates with its outcome on $I'$, so the committed state is the trusted state of $I'$. The tests check this by reattaching every committed state with `Validated::from_parts`.
3. If a step is rejected, the implementation commits neither the target instance nor its simulated state. Thus the preceding induction hypothesis remains true.

### Tests

- Production test: `a_finite_transition_budget_breaks_sequence_agreement` in `panproto-inst::validation_incremental`
- Production test: `sequence_law_holds_on_every_bounded_graph_sequence` in `panproto-inst::validation_incremental`
- Reference test: `reference_incremental_witness_anchor_verifies` in `panproto-inst::validation_incremental`
- Differential test: `randomized::committed_sequences_match_reference_reports_and_admission` in `panproto-inst::reference_validation`
- Production test: `sequence_law_holds_on_every_bounded_table_sequence` in `panproto-inst::validation_incremental`
- Production test: `sequence_law_holds_on_every_bounded_tree_sequence` in `panproto-inst::validation_incremental`
- Production test: `sequence_agreement` in `panproto-inst::validation_incremental`

<a id="P-validation-6"></a>

## Every edit witness replays the committed transition

Used at [Every edit witness replays the committed transition](https://panproto.dev/book/correctness/validation.html#L-validation-6).

### Statement

Given the trusted baseline state and paired instance, every produced edit witness verifies under the same plan, delta, admission policy, budget, target external projection, and witness options. Changing any committed scalar, run, read, scheduler disposition, outcome entry, or replay input yields a typed mismatch unless the change is observationally irrelevant.

### Outside the domain

The law assumes that evaluation is a function of the plan, the external projection and the instance, which is the first tested condition of [L-validation-3](#P-validation-3). The verifier does not establish the provenance of the trusted baseline. It verifies one transition from that baseline. Unused external entries are outside the witness's observable projection.

### Definitions used

A *committed witness field* is any field used to reconstruct the transition schedule, dependency reads, outcome bundles, optional instance digests, or admission decision. A change is *observationally irrelevant* when it leaves all of those reconstructed values unchanged.

### Proof

1. Verification reapplies the delta and recomputes the exact footprint and schedule from the trusted baseline. This is a functional replay check: it uses the same footprint and evaluation code as admission, so its independence comes from the differential, which checks each witness's runs against an independent model of the two schedules: the runs are exactly the rerun and created instances, and each carries the target schedule's reads and outcome multiplicities.
2. It replays budget charging and every check outcome, comparing runs, reads, findings, refusals, options, policy, and optional digests.
3. Thus a changed committed field disagrees at a named comparison. A value outside the active projection is never read and may change without affecting the replay.

### Tests

- Production test: `incremental_transitions_agree_with_the_independent_reference` in `panproto-inst::reference_validation`
- Production test: `witness_law_holds_on_every_bounded_step` in `panproto-inst::validation_incremental`
- Reference test: `reference_incremental_witness_anchor_verifies` in `panproto-inst::validation_incremental`
- Differential test: `randomized::incremental_footprints_reports_and_witnesses_match_on_generated_carrier_edits` in `panproto-inst::reference_validation`
- Production test: `every_witness_verifies_and_mutations_fail` in `panproto-inst::validation_incremental`

<a id="P-validation-7"></a>

## Finite budgets expose an ordered suffix

Used at [Finite budgets expose an ordered suffix](https://panproto.dev/book/correctness/validation.html#L-validation-7).

### Statement

A finite-budget run never returns `Passed` when the unlimited run is `Failed` or `Incomplete`. A limit at least the unlimited work count returns the same report as the unlimited run. When a limit cuts evaluation, every scheduled instance that is not statically incomplete and is not evaluated belongs to the exact suffix of the canonical schedule, and its family-level refusal records the limit, spent count, and first skipped subject.

### Outside the domain

The law assumes the same plan, instance, and external evidence in the finite and unlimited runs. Static findings are not charged as dynamic reads, and statically incomplete instances are neither evaluated, charged nor skipped.

### Definitions used

The *unlimited work count* is the sum, over every scheduled instance that is not statically incomplete, of the size of its exact read trace. It is the count the reference accumulates when no limit is given; a production report under an unlimited budget records no spent count, since it charges nothing. The *budget suffix* begins at the first check instance whose reads would exceed the limit. The production report stores one refusal per affected check key; the reference stores one refusal per skipped instance, each naming the first skipped subject of its key, and the differential collapses the reference's refusals to one per key.

### Proof

1. Evaluation visits the scheduled instances in canonical order, statically incomplete instances removed, and charges each instance's exact trace before evaluating it.
2. Once the next trace exceeds the limit, no later instance is evaluated, which makes the skipped set a suffix of that schedule.
3. A limit at least the unlimited work count never meets an instance whose trace exceeds what remains, so no instance is skipped and every instance is evaluated as in the unlimited run.
4. An instance evaluated under a finite limit is evaluated on its full exact trace, so its outcome equals its unlimited outcome.
5. A skipped instance contributes one budget refusal carrying its own check's requirement. Hence every required diagnostic or required incomplete entry of the unlimited run either reappears, because its instance was evaluated or is static, or is replaced by a required budget refusal, because its instance was skipped. Either way the finite report has a required entry and is not `Passed`. A cut that skips only advisory instances adds only advisory refusals, which is consistent with the law because the unlimited run then has no required entry among the skipped instances.

### Tests

- Differential test: `finite_budget_law_holds_against_the_reference_on_failing_carriers` in `panproto-inst::reference_validation`
- Differential test: `finite_budget_cuts_are_the_same_ordered_suffix` in `panproto-inst::reference_validation`
- Differential test: `randomized::budget_refusals_match_on_generated_existing_limits` in `panproto-inst::reference_validation`
- Production test: `finite_budget_never_passes_where_unlimited_does_not` in `panproto-inst::validation`

<a id="P-validation-8"></a>

## Native and graph presentations commute with shared validation

Used at [Native and graph presentations commute with shared validation](https://panproto.dev/book/correctness/validation.html#L-validation-8).

### Statement

For a tree or table that admits its graph presentation, the diagnostics of every shared check kind other than fan well-formedness, mapped through the corresponding embedding, are the same multiset as those of the graph presentation. Fan diagnostics are compared as the set of (fan record, fan violation) pairs: equal fans of a tree are one element of its fan multiset and give one diagnostic per reason, while the graph presentation has one fan node, and one diagnostic, for each. Native-only tree checks remain outside the comparison. Column constraints are included at their mapped sites.

### Outside the domain

The square is undefined when the production native-to-graph presentation (`GInstance::from_wtype_embedded` for trees, `GInstance::from_finstance` for tables) returns a typed refusal; production refuses a tree that carries reserved vocabulary or a fan naming an absent node, which the reference instead reports as a diagnostic. Such trees are rejected by the property test and replaced by fresh draws. Tree-only root, parent-map, reachability, and reserved-vocabulary checks have no graph-side counterpart.

### Definitions used

A *shared check* is a check kind defined on both the native shape and its graph presentation. The embedding map sends native rows, pairs, nodes, arcs, and fan sites to their graph references while preserving labels and values.

### Proof

1. Presentation preserves anchors, labels, endpoint incidence, value sites, and declared constraints.
2. Every shared predicate reads only those preserved fields, and the embedding maps its complete read set.
3. Applying the same predicate at mapped sites thus yields the same findings with the same multiplicity for every non-fan kind. A fan predicate is evaluated once per fan element on each side; the tree side has one element for a class of equal fans and the graph side one per copy, so fan findings agree as sets of (fan record, reason) pairs, not as multisets. Native-only checks are excluded because presentation intentionally adds no graph analogue for them.

### Tests

- Production test: `the_tree_square_holds_for_equal_fans` in `panproto-inst::validation_laws`
- Production test: `column_constraints_are_read_from_cells_in_every_shape` in `panproto-inst::validation_laws`
- Production test: `a_column_value_held_by_a_child_node_is_not_a_field_site` in `panproto-inst::validation_laws`
- Reference test: `reference_required_value_shape_square` in `panproto-inst::validation_laws`
- Differential test: `randomized::compact_reports_match_on_generated_shape_and_case` in `panproto-inst::reference_validation`
- Production test: `the_table_square_commutes` in `panproto-inst::validation_laws`
- Production test: `the_tree_square_commutes` in `panproto-inst::validation_laws`

<a id="P-validation-9"></a>

## Restriction validates both sides of its boundary

Used at [Restriction validates both sides of its boundary](https://panproto.dev/book/correctness/validation.html#L-validation-9).

### Statement

The *validating restrictions* are `wtype_restrict`, `wtype_restrict_with_synthesis` and `wtype_restrict_validated` for trees; `functor_restrict`, `functor_restrict_with_complement` and `functor_restrict_validated` for tables; and `graph_restrict`, `graph_restrict_with_complement` and `graph_restrict_validated` for graphs. Each first validates its input under the source plan. If restriction succeeds, it validates the output under the target plan. A nonpassing report returns a typed validation error naming `Input` or `Output`. Thus a successful validating restriction has a passed target report.

### Outside the domain

An engine error from the underlying restriction operation remains its own typed error. The law does not cover `poly::restrict_with_complement`, which takes both schemas and validates neither side, or the functions whose names end in `_with_plan` or `_engine`, which leave validation to their caller. The boundary reports use an unlimited budget, the default options and no external verdicts, so a required external check with a subject leaves its report incomplete and the restriction is refused. The `_validated` forms take compiled plans and refuse a plan of another schema with `PlanSchemaMismatch` before they validate.

### Definitions used

The *validation boundary* is the ordered pair of source validation before restriction and target validation after restriction. Boundary side is part of the error and cannot be inferred from the report alone.

### Proof

1. The wrapper obtains the source plan, by compiling it or as an argument, and returns immediately with side `Input` when its report is nonpassing.
2. It then invokes the restriction engine. An engine refusal is preserved rather than relabelled as validation.
3. On an engine result, the wrapper validates under the target plan and returns side `Output` for a nonpassing report. Only a passed output reaches success.

### Tests

- Differential test: `restrict_boundary_agrees_with_the_reference_on_every_status_pair` in `panproto-inst::restrict_boundary`
- Differential test: `restrict_boundary_errors_carry_the_side_and_report` in `panproto-inst::restrict_boundary`
- Differential test: `randomized_restriction_boundary_matches_on_all_status_pairs` in `panproto-inst::restrict_boundary`
- Production test: `restricting_the_probe_under_an_unrelated_schema_fails_at_input` in `panproto-inst::restrict_boundary`
- Production test: `restrict_is_validation_then_compilation_then_the_engine` in `panproto-inst::restrict_boundary`

<a id="P-validation-10"></a>

## Endpoint diagnostics realize the graph-instance equations

Used at [Endpoint diagnostics realize the graph-instance equations](https://panproto.dev/book/correctness/validation.html#L-validation-10).

### Statement

This block describes test coverage on three schemas. On each schema and every graph within its bounds, the `EndpointCoherence` diagnostics of a graph are exactly the refutations of the graph-instance theory's endpoint equations on the model built from that graph and schema, as a multiset of (edge, side, expected anchor, found anchor). The schemas and bounds are: the vertices `a` and `b` with edges `ab` and `aa`, on every graph of at most four nodes and four edges; the same schema with an undeclared anchor `z` and an undeclared label `zb`, on every graph of at most three nodes and three edges; and a schema whose endpoints are a union with two variants, a recursion point and a reference vertex, on every graph of at most three nodes and three edges. On the first two schemas the reference validator reports the same multiset.

### Outside the domain

The bounded model checker may return `ModelCheckLimitExceeded`; such a case is a typed refusal, not agreement, and the sweeps assert that none occurs. The law concerns endpoint coherence, not unrelated validation kinds. Fan nodes and fan edges are exempt from endpoint coherence and are not in the model's edge sort; the sweeps contain no fans. Graphs larger than the bounds are not claimed.

### Definitions used

The *endpoint equation* requires an edge's source and target anchors to belong to the anchor families named by its declared source and target vertices. A finding records the edge, the side, the expected anchor (the label's endpoint vertex) and the found anchor (the endpoint node's).

### Proof

1. The production model builder gives every graph node and edge the same carriers used by validation.
2. The theory's endpoint equations are strict equalities between an edge's endpoint anchor and the anchor its label requires. Anchor families enter through the model builder, which reads an endpoint's anchor as the label's vertex when the node's anchor is in that vertex's family. For unions, recursion points and reference vertices the comparison is therefore between two implementations of family membership, the validator's and the model builder's, not a derivation from the theory.
3. Validation checks the same two equations at the same edge. The sweeps compare the two multisets of findings, expected and found anchors included, on every graph in the bounds.

### Tests

- Differential test: `endpoint_coherence_agrees_with_the_graph_instance_theory` in `panproto-protocols::endpoint_coherence_is_the_graph_instance_theory`
- Production test: `endpoint_coherence_agrees_on_undeclared_anchors_and_labels` in `panproto-protocols::endpoint_coherence_is_the_graph_instance_theory`
- Production test: `endpoint_coherence_agrees_on_anchor_families` in `panproto-protocols::endpoint_coherence_is_the_graph_instance_theory`
- Differential test: `randomized_endpoint_findings_match_the_reference_and_theory` in `panproto-protocols::endpoint_coherence_is_the_graph_instance_theory`

<a id="P-validation-11"></a>

## Keys and references agree with direct finite search

Used at [Keys and references agree with direct finite search](https://panproto.dev/book/correctness/validation.html#L-validation-11).

### Statement

`KeyUnique` and `ReferenceResolves` agree with a brute-force oracle over bounded tables, trees and graphs. The key checked by `KeyUnique` may have any role: production compiles the check without inspecting the role, so duplicates of a `SortKey` or `Index` key are reported as well. Composite keys preserve part order. A null or absent key part excludes the element from a key bucket. `Within(v)` uses the nearest ancestor anchored at $v$; an element with no such ancestor is outside the key's scope.

### Outside the domain

The oracle covers settled key parts, reference cardinalities, resolution policies, and bounded native shapes. An unsupported declaration is reported statically and is not assigned an invented dynamic meaning.

### Definitions used

A *key bucket* groups nonnull key vectors by declared scope. A *reference candidate* is a target in the holder's scope whose key vector equals the reference vector. Zero, one, and several candidates yield dangling, passing, and ambiguous outcomes according to the declaration.

### Proof

1. The oracle reads every key part directly from the native instance and forms scope buckets without calling the maintained production indexes or the production scope function.
2. Pairwise bucket comparison yields exactly the duplicate-key populations, including all members and their ordered key vector. Direct candidate enumeration yields the dangling and ambiguous reference populations.
3. Production builds its key index in one pass over the elements anchored at the key's vertex, in ascending element order. An element with a null or absent part is skipped; under `Within(v)` an element with no ancestor anchored at $v$ is recorded as outside the key; every other element is appended to the bucket named by its scope, the least nearest ancestor anchored at $v$, and the key bytes of its part values under the key's declared equality. A bucket with more than one element is one duplicate-key diagnostic, and a reference looks up its holder's scope and key bytes in the target index. These are the three cases of steps 1 and 2, decided by the same predicates, so the two populations coincide on representation equality, which is the equality every generated key declares. This step is an argument about the code and has no machine-checked proof; the property test compares the two populations as sorted vectors, so multiplicity as well as membership is checked, and the coverage test shows that every failure kind and the outside-scope observation occur on the generated inputs.

### Tests

- Production test: `the_oracle_expects_every_key_and_reference_failure` in `panproto-inst::validation_laws`
- Production test: `fixed_key_and_reference_carrier_reports_each_v11_boundary_exactly` in `panproto-inst::validation`
- Reference test: `reference_validation_anchors_are_stable_on_compact_native_carriers` in `panproto-inst::validation_laws`
- Differential test: `randomized::key_and_reference_reports_match_on_generated_person_values` in `panproto-inst::reference_validation`
- Production test: `keys_and_references_match_the_oracle` in `panproto-inst::validation_laws`

<a id="P-validation-12"></a>

## Admission compares complete required outcome bundles

Used at [Admission compares complete required outcome bundles](https://panproto.dev/book/correctness/validation.html#L-validation-12).

### Statement

`RequirePassed` admits exactly a result whose status is `Passed`: one with no required bundle of any of the three kinds defined below. `NoNewFailures` admits exactly when every required bundle of the result has byte-identical evidence in the baseline or in the baseline's virtual budget-cut bundles. Advisory entries, whether in their own check instance or inside a required one, do not affect admission.

### Outside the domain

The predicate assumes that bundle bytes are canonical and that each map key identifies one check instance or one plan-static finding. It does not validate the provenance of a supplied baseline. Baseline and result share one plan, so their plan-static findings coincide.

### Definitions used

A *required bundle* is one of three things: the required projection of an open check instance (its required diagnostics and required incomplete entries in canonical order, with its advisory entries removed); a *virtual cut bundle*, the required budget refusal assigned to a required instance that a budget skipped; or one required plan-static finding. A key with no required entry has no bundle. By the status fold of [L-validation-1](#P-validation-1), a state is `Passed` exactly when it has no required bundle.

### Proof

1. A report's required entries are exactly the entries of its required bundles: open instances contribute their required projections, a budget cut contributes the refusal of each skipped required instance, and the plan contributes its required static findings. Under `RequirePassed`, an empty bundle map is therefore exactly status `Passed` by [L-validation-1](#P-validation-1), which is the production test `status == Passed`.
2. Under `NoNewFailures`, lookup checks baseline bundles first and then virtual cut bundles. A plan-static bundle is present with equal bytes on both sides because the plan is shared, so it never causes a refusal under this policy.
3. Requiring equal bytes at every result key admits repairs and unchanged open outcomes but refuses new or changed required outcomes. An advisory entry is outside every required projection, so adding, removing or changing one leaves every compared byte string unchanged.

### Tests

- Differential test: `admission_policies_agree_with_their_predicates_on_three_bundles` in `panproto-inst::validation_incremental`
- Differential test: `randomized_admission_matches_reference_on_the_complete_bundle_carrier` in `panproto-inst::validation_incremental`

<a id="P-validation-13"></a>

## Keys compare by the key function of their declared equality

Used at [Keys compare by the key function of their declared equality](https://panproto.dev/book/correctness/validation.html#L-validation-13).

### Statement

Resolution and validation key every key-part value by the key function of the part's declared equality, and two values match exactly when both keys are defined and equal. Representation equality preserves value kind and representation. Other declared equalities identify values only according to their stated numeric, collation and padding rules. The key function of a `Named` collation is undefined on text: resolution then returns a typed refusal, and `KeyUnique` reports an undecided `UnsupportedCollation` entry, never a pass and never a byte comparison.

### Outside the domain

A declared equality whose key function is undefined at a value decides no pair containing that value. The caller must preserve that refusal rather than substitute representation equality. The relation is compared over the six equalities and seven values of the carrier; other collations are named, not evaluated.

### Definitions used

The *key function* of an equality maps a part value to bytes; production computes it with `canonical_key_bytes`, and both resolution's target buckets and validation's key indexes are keyed by it. The *kernel* of the key function is the relation that holds of two values when both keys are defined and equal. The reference relation `declared_key_equality` returns `Some(true)`, `Some(false)`, or `None`; a value is *keyable* under it when the relation decides the value against itself, and its kernel decides a pair only when both values are keyable.

### Proof

1. Resolution looks up a reference's key tuple in an index built with `canonical_key_bytes` of the target key, and validation builds its key and reference indexes with the same function, so both observe exactly the kernel of the production key function.
2. The production key function branches on the declared equality before inspecting a value, and under a `Named` collation it returns `UnsupportedCollation` for text. The resolution lookup maps that error to its typed refusal, and the validation index build maps it to the undecided `UnsupportedCollation` entry.
3. The differential computes the production kernel and the reference kernel on every ordered pair of the carrier and finds them equal, undecided pairs included. The validation test shows the undecided entry on text and a decided duplicate on two equal integers under the same `Named` part.

### Tests

- Differential test: `declared_key_equality_is_the_kernel_of_the_production_key_function` in `panproto-inst::reference_validation`
- Production test: `key_unique_under_a_named_collation_is_undecided_on_text` in `panproto-inst::reference_validation`
- Differential test: `resolution_uses_the_exact_declared_key_equality_operation` in `panproto-io::reference_resolution`
- Differential test: `randomized::declared_key_kernel_matches_on_generated_existing_pairs` in `panproto-inst::reference_validation`

<a id="P-validation-14"></a>

## Variable binding chooses the declared preceding definition

Used at [Variable binding chooses the declared preceding definition](https://panproto.dev/book/correctness/validation.html#L-validation-14).

### Statement

For an occurrence at position $p$ with name $x$, first-defines binding selects the least position below $p$ whose definition has name $x$. Nearest-preceding binding selects the greatest such position. If no matching earlier definition exists, both return no binding.

### Outside the domain

Definitions at or after the occurrence and definitions of other names are outside the candidate set. The law assumes positions have a total order. A holder's name matches a definition's name when they are equal under the binder key's declared equality, so under `NumericValue` the values `1` and `1.0` are one name.

### Definitions used

The *preceding candidate set* contains definitions $(q,x,v)$ with $q\lt p$. First-defines takes its minimum by $q$; nearest-preceding takes its maximum. In the production resolver, this selection is observable as the target of the binding edge emitted for each occurrence.

### Proof

1. The resolver visits holders in document order and partitions occurrences by reference, scope, and the key bytes of the name under the binder key's declared equality, which are equal exactly when the names are equal under that equality.
2. First-defines retains the first matching definition in each partition. Nearest-preceding replaces that definition after each later matching definition, so the stored target is the greatest position strictly below the next occurrence.
3. A later definition cannot affect an earlier occurrence, and a definition from another name or scope belongs to another partition.
4. If a partition has no earlier definition, the resolver emits no binding edge for that occurrence.

### Tests

- Differential test: `variable_binding_matches_the_reference_on_every_bounded_holder_sequence` in `panproto-io::reference_resolution`
- Differential test: `nearest_preceding_binding_ignores_later_and_other_named_definitions` in `panproto-io::reference_resolution`
- Differential test: `randomized::variable_bindings_match_on_generated_bounded_holder_sequences` in `panproto-io::reference_resolution`
- Reference test: `validation_key_binding_and_form_observables_execute_their_exact_paths` in `panproto-reference::validation`

<a id="P-validation-15"></a>

## The finite declaration carrier preserves guard, target-set, sort, and key refusals

Used at [The finite declaration carrier preserves guard, target-set, sort, and key refusals](https://panproto.dev/book/correctness/validation.html#L-validation-15).

### Statement

This block describes test coverage on a finite list of declarations. Across the named finite carrier, production declaration validation and the reference implementation return the same guard, target-set, sort-key, key, and reference refusal classes. The target-set differential has nine declaration fixtures; the eight with resolved member signatures are also projected to the local predicate.

### Outside the domain

The law checks 30 common declaration/refusal cases and nine target-set declaration fixtures, eight of which are projected to the local predicate. It does not quantify over every possible declaration. It concerns declaration form, not the dynamic truth of a well-formed guard or reference.

### Definitions used

The *declaration carrier* is the explicit collection of valid and invalid schemas in `reference_keys.rs`. Its expected observation is the ordered vector of refusal classes. Structural key-path refusals are returned separately and asserted empty, and a finding outside the declaration family fails the test rather than being dropped. Target-set well-formedness requires a nonempty set whose members are distinct, name declared keys of equal arity and equal declared equality, and are keyed in the set's own scope; the carrier refuses an empty set and a set with a member of another scope as well as each of the other failures.

### Proof

1. Each reference schema is converted to the production schema without changing its declaration fields.
2. The reference validator and the production validator independently produce refusal classes on that schema.
3. The tests compare the ordered class vectors and separately compare the target-set predicate on every local member configuration in the carrier. The local `target_set` predicate is checked on the eight resolved signatures against the stated expectations, not against production; production agreement on target sets comes from the refusal vectors and the flagged members of each fixture.

### Tests

- Differential test: `target_sets_match_on_the_complete_local_predicate` in `panproto-schema::reference_keys`
- Differential test: `declaration_validation_matches_reference_on_every_common_refusal` in `panproto-schema::reference_keys`
- Differential test: `randomized::target_set_admission_matches_on_generated_member_words` in `panproto-schema::reference_keys`
- Differential test: `randomized::key_and_reference_admission_match_on_generated_coordinates` in `panproto-schema::reference_keys`

<a id="P-validation-16"></a>

## Index targets are refused and composite null matching follows its declaration

Used at [Index targets are refused and composite null matching follows its declaration](https://panproto.dev/book/correctness/validation.html#L-validation-16).

### Statement

A reference whose target key has role `Index` is refused by declaration validation with the typed `KeyNotResolvable` error, under either unresolved policy, `Complement` included, and the reference declaration validator refuses exactly the same schemas. For a composite foreign key under `Simple` null matching, any null part makes the tuple absent. Under `Full` null matching, an all-null tuple is absent, an all-present tuple is resolved normally, and a partly null tuple remains an occurrence that cannot match a present target tuple.

### Outside the domain

A `Complement` reference to a non-unique key is refused. The null-matching statement concerns resolution. `KeyUnique` and `ReferenceResolves` do not read the null-matching mode, so a partly null tuple of a nullable reference produces no validation diagnostic under either mode. The null-matching statement concerns explicit null values in a composite key. Absent paths, nullable single-part references, target sets, and null-vertex routing have separate resolution rules.

### Definitions used

An *index key* is a declared key whose role is `Index`; it supports ordering but promises neither uniqueness nor reference resolution. A *tuple occurrence* is the exact ordered list of source values retained by the resolution complement. `Simple` retains a tuple only when every part is non-null, while `Full` retains it when at least one part is non-null.

### Proof

1. Declaration validation checks the role of every reference's resolving key before any instance is read and reports `KeyNotResolvable` for an `Index`, whatever the reference's unresolved policy. The reference declaration validator states the same rule, and the differential compares the two refusal vectors on every role and both policies.
2. Resolution compilation runs only on a schema that declaration validation accepts, so no `Index` target reaches the occurrence reader.
3. For a resolvable composite key, the occurrence reader preserves each part, including explicit null, in declaration order. Under `Simple`, the reader drops every tuple containing a null. Under `Full`, it drops only the all-null tuple.
4. An all-present tuple is compared with target tuples under the declared key equality. A partly null `Full` tuple has no equal present target tuple, so resolution records the exact tuple as dangling and does not omit it.

### Tests

- Differential test: `composite_foreign_key_null_matching_uses_real_resolution_occurrences` in `panproto-io::reference_resolution`
- Differential test: `every_index_target_is_refused_under_both_unresolved_policies` in `panproto-schema::reference_keys`
- Differential test: `randomized::index_refusal_matches_under_generated_unresolved_policy` in `panproto-io::reference_resolution`
- Differential test: `randomized::null_match_outcomes_match_on_generated_existing_occurrences` in `panproto-io::reference_resolution`
- Differential test: `randomized::key_and_reference_admission_match_on_generated_coordinates` in `panproto-schema::reference_keys`

<a id="P-validation-17"></a>

## Lexical-space validation selects a kind and preserves the source text

Used at [Lexical-space validation selects a kind and preserves the source text](https://panproto.dev/book/correctness/validation.html#L-validation-17).

### Statement

Let a lexical-space constraint on vertex $v$ name an outgoing tag edge $e$. For a subject $n$ with exactly one outgoing $e$-edge whose target has textual value $d$, validation looks up $d$ in the protocol's value-kind table $T$ and applies that kind to each source lexeme of $n$. If $d$ is an XSD datatype and the lexeme lies outside $d$'s XSD lexical space, or if coercion under $T(d)$ fails, the check reports one advisory `ValueConstraint` whose bound is $d$ and whose value is the unchanged source lexeme; otherwise it reports nothing. The XSD lexical space is checked first because a kind's reader may accept more than the datatype's lexical space: a leap second, the 30th of February and the year `01999` are outside it, while `24:00:00`, `INF`, `1.` and `.5` are inside. If $d$ is absent from $T$, it reports an advisory `UnsupportedDeclaration`. None of these advisory entries changes the report status. The word advisory here means the default requirement, which `ValidationOptions` can override for a constraint.

The selector boundary is typed as well. No matching selector value, a nontextual selector value, or more than one matching selector edge produces an advisory `Unsupported` entry. A constraint that names no schema edge produces a static advisory `UnsupportedDeclaration`; one that ambiguously names several schema edges is ill formed.

### Outside the domain

The statement assumes that the selected value kind has a settled coercion. The XSD lexical spaces checked are those of `integer`, `decimal`, `double`, `float`, `boolean`, `date`, `dateTime`, `time` and `gYear`; for any other datatype only coercion under $T(d)$ decides. Which datatypes $T$ holds, and with which kinds, is the format route's declaration.

### Definitions used

The *source lexeme* is the exact stored `Str`, `Token`, or `CidLink` text. The *selector boundary* comprises the schema edge named by the constraint, the matching instance edge, and that edge's target value. A *declared kind* is the `ValueSpec` obtained from $T(d)$, including the XSD numeral dialect for an XSD datatype IRI.

### Proof

1. Plan compilation resolves the constraint's tag to exactly one schema edge. It records an advisory value check with a copy of the protocol's ordered value-kind table; an unknown tag and an ambiguous tag take the two static branches stated above.
2. Evaluation reads matching outgoing edges before it reads the selected target's own value. The zero-, one-, and many-edge branches thus distinguish a missing selector from a nontextual value and from ambiguous selection, including the case in which one of several targets has no value.
3. On the unique textual branch, table lookup either yields the named kind or the exact `UnsupportedDeclaration { sort: d }`. For a covered XSD datatype the stored text is first matched against the datatype's lexical production and its stated constraints (the day of the month exists, a time is below 24:00:00 or is 24:00:00 with a zero fraction); the kind is then applied through exact coercion. Either failure records the same value and $d$ in `ValueConstraint`.
4. Compilation fixes this check's default requirement as `Advisory`. Report aggregation consequently retains every finding and incomplete entry without changing `Passed` status. The reference decides lexical-space membership from the XSD productions with its own backtracking pattern engine and decides coercion with its own coercion, so the differential compares production with two independent definitions.

### Tests

- Differential test: `lexical_space_reports_exactly_the_ill_typed_literals` in `panproto-inst::reference_validation`
- Differential test: `lexical_space_checks_all_text_carriers_and_preserves_exact_findings` in `panproto-inst::reference_validation`
- Differential test: `supplemental_validation_definitions_have_bounded_production_witnesses` in `panproto-inst::reference_validation`
- Differential test: `lexical_space_is_selected_by_the_declared_tag_edge_and_is_advisory` in `panproto-inst::validation`
- Differential test: `lexical_space_unknown_tag_is_advisory_and_preserves_passed_status` in `panproto-inst::validation`
- Differential test: `lexical_space_ambiguous_tag_remains_a_required_declaration_failure` in `panproto-inst::validation`
- Differential test: `randomized::lexical_advisory_matches_on_generated_existing_literals` in `panproto-inst::reference_validation`

<a id="P-validation-18"></a>

## Without the assertion vocabulary a format does not change the parse

Used at [Without the assertion vocabulary a format does not change the parse](https://panproto.dev/book/correctness/validation.html#L-validation-18).

### Statement

Let a format be an annotation, as JSON Schema, OpenAPI and RAML read it without the format-assertion vocabulary. Then parsing a lexeme at a position under a schema gives the same value, or the same refusal, as parsing it under that schema with every `format` removed: the value of coercion under the kind the position's `type` gives, with no parameter the format names.

### Outside the domain

The law is stated for the generic parse step that every route shares: a route reads a position's value specification from its schema and coerces the lexeme under it. Whether a particular route records its formats as annotations is that route's declaration and is outside this page. Assertion is the subject of [L-validation-20](#P-validation-20).

### Definitions used

An *annotated format* is a constraint whose sort the protocol means as `AnnotatedFormat`. The *value specification* of a position is the kind its vertex kind maps to, with every constraint the protocol means as a value parameter applied.

### Proof

1. A parse coerces a lexeme under the value specification of its position, and the value specification applies only constraints meant as value parameters.
2. An annotated format is not a value parameter, so the value specification with the format equals the one without it, and coercion under equal specifications gives equal results.
3. The differential checks both steps: the two specifications are equal for every format, and production coercion under them equals the reference coercion under the kind alone, written apart from production, on nine numeric lexemes.

### Tests

- Differential test: `supplemental_validation_definitions_have_bounded_production_witnesses` in `panproto-inst::reference_validation`
- Differential test: `randomized::annotated_parse_matches_on_generated_existing_numeric_forms` in `panproto-inst::reference_validation`
- Reference test: `validation_format_observables_distinguish_advisory_and_asserting_use` in `panproto-reference::validation`

<a id="P-validation-19"></a>

## Advisory format reporting is the recognizer complement

Used at [Advisory format reporting is the recognizer complement](https://panproto.dev/book/correctness/validation.html#L-validation-19).

### Statement

Let the requirement of the constraint be the default one. An annotated format compiles to an advisory value check. For a width format (`int8`, `int16`, `int` or `int32`, `long` or `int64`, `float`, `double`) the check reports a value exactly when the value does not coerce under the kind the format names; for a named format such as `uuid` it reports a text value exactly when the format's recognizer rejects it; any other format compiles to no check. No entry of these checks changes the report status.

### Outside the domain

Named formats are covered for `uuid`, whose recognizer is the RFC 9562 textual form. Formats whose meaning depends on a family other than the annotation's are outside this law. A named format applied to a value that is neither text nor temporal is undecided: the check records an incomplete entry in place of a diagnostic.

### Definitions used

The *width kind* of a width format is the signed integer of its width or the binary float of its width. A value *coerces* under a kind when exact coercion returns a value, with no rounding.

### Proof

1. Plan compilation reads the annotated format's value. A named format compiles to a format test with the protocol family's rules; a width format compiles to a coercibility test under its width kind; any other format compiles to nothing.
2. Evaluation applies the compiled test to each stored value and records one `ValueConstraint` diagnostic exactly when the test rejects it. The check's default requirement is advisory, so the status is unchanged.
3. The differential compares production with the reference on the same values: the reference decides a width format by its own exact coercion under the width kind and `uuid` by its own recognizer of the RFC 9562 form, so neither side's answer is derived from the other's.

### Tests

- Differential test: `supplemental_validation_definitions_have_bounded_production_witnesses` in `panproto-inst::reference_validation`
- Differential test: `randomized::annotated_advisory_matches_on_generated_existing_values` in `panproto-inst::reference_validation`
- Production test: `annotated_formats_are_advisory_and_width_formats_use_exact_coercion` in `panproto-inst::validation`

<a id="P-validation-20"></a>

## With the assertion vocabulary acceptance is coercion under the format's width

Used at [With the assertion vocabulary acceptance is coercion under the format's width](https://panproto.dev/book/correctness/validation.html#L-validation-20).

### Statement

Let a format be an assertion, as a JSON Schema resource whose dialect requires the format-assertion vocabulary reads it. For an integer width format the parse accepts a lexeme exactly when the lexeme coerces under the position's kind with the format's width as its integer-width parameter, so 2^31 under `int32` is refused. A named format keeps its required check, and validation passes a text value exactly when the format's recognizer accepts it.

### Outside the domain

The assertion reading writes a width format as the integer-width value parameter; `float` and `double` name no such parameter and are outside this law. Which resources read formats as assertions is the route's declaration. Named formats are covered for `uuid`.

### Definitions used

The *asserting specification* of a position is its value specification with the format's width applied as the integer-width parameter. *Acceptance* is success of coercion under that specification.

### Proof

1. The assertion reading records the width as a value-parameter constraint, which the value specification applies, so a parse coerces under the asserting specification.
2. Coercion under an integer kind with an integer-width parameter refuses a value outside that width, so acceptance is coercion under the kind with the format's width.
3. A named asserting format compiles to a required format check, so validation passes exactly the text values its recognizer accepts.
4. The differential compares production coercion under the asserting specification with the reference coercion under the kind and width, and the required `uuid` check with the reference's own RFC 9562 recognizer.

### Tests

- Differential test: `supplemental_validation_definitions_have_bounded_production_witnesses` in `panproto-inst::reference_validation`
- Differential test: `randomized::assertion_acceptance_matches_on_generated_existing_numeric_forms` in `panproto-inst::reference_validation`
- Reference test: `validation_format_observables_distinguish_advisory_and_asserting_use` in `panproto-reference::validation`
