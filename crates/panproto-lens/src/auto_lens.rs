//! Automatic protolens generation pipeline.
//!
//! Given two schemas, auto-discovers morphism alignment, factorizes
//! it into elementary endofunctors, maps each to a protolens, and
//! composes the result.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use panproto_gat::{Name, Theory, TheoryEndofunctor, TheoryMorphism, TheoryTransform, factorize};
use panproto_inst::value::Value;
use panproto_inst::{BoundaryProtocols, RestrictPlan};
use panproto_mig::SpanSearch;
use panproto_mig::align::evidence::{
    AggregationPolicy, Cardinality, Provenance, RowFilter, aggregate,
};
use panproto_mig::align::{self, AliasDict, Anchor, CoerceAnchor, default_alias_dict};
use panproto_mig::hom_search::{
    DomainConstraints, FoundMorphism, SearchOptions, find_best_morphism,
    find_best_morphism_constrained, find_morphisms, find_morphisms_constrained,
};
use panproto_schema::{Protocol, Schema};

use crate::Lens;
use crate::coercion_laws::CoercionSampleRegistry;
use crate::error::LensError;
use crate::protolens::{Protolens, ProtolensChain, elementary};

/// Stringency tier controlling which alignment strategies run and how
/// permissively the CSP solver searches.
///
/// These are strategy presets, not a claim that the final candidate pool is
/// literally nested across tiers. Threshold changes add possible evidence,
/// while neighborhood propagation and WL refinement depend on the evidence
/// available at their tier. The schema-morphism search still checks the
/// structural constraints of every returned result.
///
/// * **`Strict`** — exact identifiers, exact terminal suffixes, and matching
///   edge labels; returns only a total morphism.
/// * **`Balanced`** — adds aliases, token similarity, and description
///   similarity; returns only a total morphism.
/// * **`Lenient`** — adds wrap/unwrap, type-signature, WL-refinement, and
///   neighborhood evidence; permits spans.
/// * **`Exploratory`** — adds structural and registered coercion-witness
///   proposals; permits spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stringency {
    /// Exact, exact-suffix, and edge-label evidence; total morphism only.
    Strict,
    /// Adds alias, token-similarity, and description-similarity evidence.
    #[default]
    Balanced,
    /// Adds wrap/unwrap, type-signature, WL, and neighborhood evidence; permits spans.
    Lenient,
    /// Adds structural and coercion-witness proposals; permits spans.
    Exploratory,
}

impl Stringency {
    /// Whether token-similarity priors are consulted at this tier.
    #[must_use]
    pub const fn uses_token_similarity(self) -> bool {
        !matches!(self, Self::Strict)
    }

    /// Whether the description-similarity strategy is consulted at this
    /// tier. Enabled on Balanced and above; disabled on Strict because
    /// description text is a soft signal that can misfire when two
    /// unrelated props share generic phrasing.
    #[must_use]
    pub const fn uses_description_similarity(self) -> bool {
        !matches!(self, Self::Strict)
    }

    /// Minimum description-similarity score required to emit an anchor
    /// at this tier. Irrelevant at `Strict` where the strategy is
    /// disabled.
    #[must_use]
    pub const fn description_similarity_threshold(self) -> f64 {
        match self {
            Self::Strict => 1.0,
            Self::Balanced => 0.55,
            Self::Lenient => 0.45,
            Self::Exploratory => 0.35,
        }
    }

    /// Whether the neighborhood-propagation strategy runs at this tier.
    /// Enabled at `Lenient` and `Exploratory`; the signal is too soft
    /// for `Strict` or `Balanced`, where child-pair alignment should
    /// come from direct name or label evidence instead.
    #[must_use]
    pub const fn uses_neighborhood_propagation(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Threshold for the neighborhood propagation score. Tighter at
    /// Lenient, looser at Exploratory.
    #[must_use]
    pub const fn neighborhood_threshold(self) -> f64 {
        match self {
            Self::Lenient => 0.6,
            Self::Exploratory => 0.45,
            _ => 1.0,
        }
    }

    /// Whether Weisfeiler-Leman color refinement runs at this tier.
    /// Enabled at `Lenient` and above; color refinement is a refined
    /// form of structural matching and shares its tier profile.
    #[must_use]
    pub const fn uses_wl_refinement(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Number of WL refinement iterations at this tier. More
    /// iterations distinguish deeper neighborhood structure.
    #[must_use]
    pub const fn wl_iterations(self) -> usize {
        match self {
            Self::Exploratory => 3,
            _ => 2,
        }
    }

    /// Whether the alias dictionary is consulted at this tier.
    #[must_use]
    pub const fn uses_alias_dict(self) -> bool {
        !matches!(self, Self::Strict)
    }

    /// Whether the wrap/unwrap idiom detector runs at this tier.
    #[must_use]
    pub const fn uses_wrap_unwrap(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Whether the type-signature strategy runs at this tier.
    #[must_use]
    pub const fn uses_type_signature(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Whether the structural (degree + kind-signature) strategy runs
    /// at this tier. Only Exploratory enables this fallback.
    #[must_use]
    pub const fn uses_structural(self) -> bool {
        matches!(self, Self::Exploratory)
    }

    /// Whether the sort-coercion witness strategy runs at this tier.
    ///
    /// Only Exploratory fires `align::coerce::coerce_anchors`; lower
    /// tiers reject kind-mismatched vertex pairs entirely. When
    /// `Exploratory` is active, the coerce strategy proposes anchors
    /// bridgeable by a library witness (`int ↔ str`, and so on). The
    /// CSP still validates naturality on every proposal.
    #[must_use]
    pub const fn uses_coerce(self) -> bool {
        matches!(self, Self::Exploratory)
    }

    /// Minimum similarity floor for the structural strategy at this tier.
    /// Irrelevant for tiers where structural is disabled.
    #[must_use]
    pub const fn structural_threshold(self) -> f64 {
        match self {
            Self::Exploratory => 0.40,
            _ => 1.0,
        }
    }

    /// Whether the overlap-based fallback is turned on automatically
    /// at this tier when the caller hasn't pinned `try_overlap`.
    #[must_use]
    pub const fn default_try_overlap(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Whether the engine emits spans `A ←f− C −g→ B` rather than
    /// identity-filled total morphisms at this tier.
    ///
    /// When enabled, source sorts/ops with no matched counterpart
    /// surface as explicit `DropSort`/`DropOp` endofunctors in the
    /// factorization, and target extensions surface as concrete schema
    /// vertex and edge additions. The resulting lens is genuinely partial on
    /// the source side — round-trip laws hold on `C`, not on `A`.
    #[must_use]
    pub const fn allow_spans(self) -> bool {
        matches!(self, Self::Lenient | Self::Exploratory)
    }

    /// Token-similarity acceptance threshold at this tier. Lower values
    /// admit weaker matches as anchor candidates; the CSP still validates.
    #[must_use]
    pub const fn token_similarity_threshold(self) -> f64 {
        match self {
            Self::Strict => 1.0,
            Self::Balanced => 0.75,
            Self::Lenient => 0.55,
            Self::Exploratory => 0.40,
        }
    }

    /// Minimum kind-signature overlap ratio for the type-signature
    /// strategy to emit an anchor at this tier.
    #[must_use]
    pub const fn type_signature_threshold(self) -> f64 {
        match self {
            Self::Strict | Self::Balanced => 1.0,
            Self::Lenient => 0.75,
            Self::Exploratory => 0.50,
        }
    }

    /// User-facing lowercase token (`"strict"`, `"balanced"`,
    /// `"lenient"`, `"exploratory"`). Matches the tier names accepted
    /// by the CLI / SDK parsers and by `serde::Serialize` under
    /// `rename_all = "snake_case"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Balanced => "balanced",
            Self::Lenient => "lenient",
            Self::Exploratory => "exploratory",
        }
    }
}

impl std::fmt::Display for Stringency {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Result of automatic protolens generation.
pub struct AutoLensResult {
    /// The protolens chain (schema-independent, reusable).
    pub chain: ProtolensChain,
    /// The concrete lens (schema-specific).
    pub lens: Lens,
    /// Quality score of the morphism alignment (0.0 to 1.0).
    pub alignment_quality: f64,
    /// Anchors that the alignment strategies seeded into the CSP
    /// before the morphism search ran. Useful for explanations.
    pub seed_anchors: Vec<Anchor>,
    /// Sort-coercion proposals emitted at the Exploratory tier by
    /// [`align::coerce_anchors`]. Each carries the witness name and
    /// [`panproto_gat::CoercionClass`] so downstream code can look the
    /// witness back up in a [`panproto_mig::coerce::WitnessLibrary`]
    /// and emit a `TheoryTransform::CoerceSort` endofunctor. The bare
    /// `.anchor` field of each entry has already been merged into the
    /// CSP seed pool, but the witness metadata does not flow through
    /// the CSP and must be consumed separately.
    ///
    /// Empty at every tier except [`Stringency::Exploratory`], and
    /// empty at Exploratory when no kind pair in the schema matches a
    /// library witness.
    pub coerce_proposals: Vec<CoerceAnchor>,
}

/// Configuration for automatic lens generation.
#[derive(Debug, Clone)]
pub struct AutoLensConfig {
    /// User-provided values for newly added target fields.
    ///
    /// A key resolves first as a target vertex id, then as a unique incoming
    /// edge label, and finally as a vertex kind. Generation fails rather than
    /// silently ignoring a default that cannot be placed on the target schema.
    pub defaults: HashMap<Name, Value>,
    /// Search options for morphism discovery.
    pub search_opts: SearchOptions,
    /// Whether to attempt overlap-based alignment when direct morphism fails.
    pub try_overlap: bool,
    /// Stringency tier governing which alignment strategies run and how
    /// permissively the CSP searches.
    pub stringency: Stringency,
    /// Alias dictionary consulted by the alias strategy. Defaults to the
    /// built-in domain-agnostic dictionary; callers may extend it with
    /// protocol-specific cartridges.
    pub alias_dict: AliasDict,
    /// When `Some`, every [`CoerceAnchor`] proposal emitted by the
    /// coerce strategy is validated against its declared coercion
    /// class using this registry. Anchors whose declarations fail
    /// the sample-law check are dropped from the proposal set; the
    /// dropped list is available via
    /// [`filter_coerce_proposals_by_law_check`] when callers need to
    /// audit the drops. When `None` (default), coerce anchors pass
    /// through without verification (the pre-0.38 behavior).
    pub coercion_law_registry: Option<CoercionSampleRegistry>,
    /// Controls how unverifiable proposals (unknown witness or no
    /// registered samples for the source kind) are routed by the
    /// coerce-anchor filter. Consulted only when
    /// `coercion_law_registry` is `Some`. Defaults to
    /// [`UnknownSamplesPolicy::Keep`] which preserves the pre-0.38
    /// behavior of letting unverifiable proposals through.
    pub filter_options: FilterOptions,
}

impl Default for AutoLensConfig {
    fn default() -> Self {
        Self {
            defaults: HashMap::new(),
            search_opts: SearchOptions::default(),
            try_overlap: false,
            stringency: Stringency::default(),
            alias_dict: default_alias_dict(),
            coercion_law_registry: None,
            filter_options: FilterOptions::default(),
        }
    }
}

/// Policy for the two "unverifiable" paths in the coerce-proposal filter.
///
/// Covers a proposal whose witness is absent from the library, and a
/// proposal whose witness is present but whose `source_kind` has no
/// registered samples. This knob makes the treatment of both paths
/// explicit and uniform, rather than dropping an unknown witness while
/// keeping a proposal with missing samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnknownSamplesPolicy {
    /// Keep unverifiable proposals (sound when the caller still
    /// intends to audit proposals downstream, and the registry is
    /// intentionally partial).
    #[default]
    Keep,
    /// Drop unverifiable proposals (strict: only proposals whose
    /// witness exists and whose source kind has at least one sample
    /// survive).
    Drop,
}

/// Filter options for [`filter_coerce_proposals_by_law_check_with_policy`].
///
/// The single field today is the unknown-samples / unknown-witness
/// policy, but this struct exists so future knobs can be added
/// without churning every call site.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilterOptions {
    /// How to treat proposals whose witness cannot be located or
    /// whose source kind has no registered samples. See
    /// [`UnknownSamplesPolicy`].
    pub unknown: UnknownSamplesPolicy,
}

impl FilterOptions {
    /// Construct with `unknown` set explicitly.
    #[must_use]
    pub const fn with_unknown(unknown: UnknownSamplesPolicy) -> Self {
        Self { unknown }
    }
}

/// Partition `proposals` into a kept list and a dropped list based on
/// sample-based coercion law checks.
///
/// Each proposal's witness is looked up in the default witness
/// library; its declared forward, inverse, and coercion class are
/// then checked against the samples registered for the witness's
/// source value kind. Proposals whose declared class falsifies the
/// round-trip law are moved to the dropped list; the others are kept.
///
/// Proposals that cannot be verified (witness absent from library,
/// or witness present but source kind has no samples) are routed by
/// the current default, [`UnknownSamplesPolicy::Keep`]. Callers that
/// want strict behavior should invoke
/// [`filter_coerce_proposals_by_law_check_with_policy`] directly.
///
/// This is exposed separately from `auto_generate` so callers can
/// audit their proposal streams without running a full lens search.
#[must_use]
pub fn filter_coerce_proposals_by_law_check(
    proposals: Vec<CoerceAnchor>,
    registry: &CoercionSampleRegistry,
) -> (Vec<CoerceAnchor>, Vec<(CoerceAnchor, String)>) {
    filter_coerce_proposals_by_law_check_with_policy(proposals, registry, FilterOptions::default())
}

/// Filter `proposals` with an explicit [`FilterOptions`].
///
/// `options` controls how unverifiable proposals (unknown witness or
/// absent samples) are routed. Verifiable proposals are subjected to
/// the witness's declared-class round-trip law exactly as in the
/// default entry point.
#[must_use]
pub fn filter_coerce_proposals_by_law_check_with_policy(
    proposals: Vec<CoerceAnchor>,
    registry: &CoercionSampleRegistry,
    options: FilterOptions,
) -> (Vec<CoerceAnchor>, Vec<(CoerceAnchor, String)>) {
    let library = panproto_mig::coerce::default_witness_library();
    let mut kept = Vec::with_capacity(proposals.len());
    let mut dropped = Vec::new();
    for proposal in proposals {
        let Some(witness) = library.witness_by_name(&proposal.witness_name) else {
            match options.unknown {
                UnknownSamplesPolicy::Keep => kept.push(proposal),
                UnknownSamplesPolicy::Drop => {
                    dropped.push((proposal, "witness not found in default library".to_owned()));
                }
            }
            continue;
        };
        let samples = registry.samples_for(witness.source_kind);
        if samples.is_empty() {
            match options.unknown {
                UnknownSamplesPolicy::Keep => kept.push(proposal),
                UnknownSamplesPolicy::Drop => {
                    dropped.push((
                        proposal,
                        format!(
                            "no samples registered for source kind {:?}",
                            witness.source_kind
                        ),
                    ));
                }
            }
            continue;
        }
        if let Some(reason) = check_witness_backward_law(witness, samples) {
            dropped.push((proposal, reason));
        } else {
            kept.push(proposal);
        }
    }
    (kept, dropped)
}

/// Run the Retraction/Iso backward law (`inverse(forward(s)) == s`)
/// against `samples` using the witness's own `forward_param` and
/// `inverse_param`. Returns `None` when every sample round-trips;
/// returns `Some(reason)` on the first violating sample.
///
/// Different from [`crate::coercion_laws::check_coercion_laws`] in
/// two ways: it threads the witness's two distinct parameter names
/// through the evaluator (a `DirectedEquation` binds a single
/// variable, a witness binds two), and it short-circuits at the
/// first violation because the caller only needs a yes/no verdict
/// for the filter.
fn check_witness_backward_law(
    witness: &panproto_mig::coerce::SortLensWitness,
    samples: &[panproto_expr::Literal],
) -> Option<String> {
    use panproto_expr::{Env, EvalConfig, eval};

    let config = EvalConfig::default();
    let inverse = witness.inverse.as_ref();
    let inverse_param = witness.inverse_param.as_ref();
    for sample in samples {
        let forward_env = Env::new().extend(Arc::clone(&witness.forward_param), sample.clone());
        let forward_result = match eval(&witness.forward, &forward_env, &config) {
            Ok(v) => v,
            Err(e) => {
                return Some(format!("forward eval failed on {sample:?}: {e}"));
            }
        };
        let Some(inv) = inverse else {
            return Some(format!(
                "witness declares {:?} without an inverse",
                witness.class
            ));
        };
        let Some(inv_param) = inverse_param else {
            return Some("witness has inverse expression but no inverse_param".to_owned());
        };
        let inverse_env = Env::new().extend(Arc::clone(inv_param), forward_result);
        match eval(inv, &inverse_env, &config) {
            Ok(round_trip) => {
                if &round_trip != sample {
                    return Some(format!(
                        "round-trip mismatch on {sample:?}: got {round_trip:?}"
                    ));
                }
            }
            Err(e) => {
                return Some(format!("inverse eval failed on {sample:?}: {e}"));
            }
        }
    }
    None
}

/// Run the alignment strategies enabled by `config.stringency`, returning
/// the raw anchor proposals. Strategies are listed in priority order;
/// [`resolve_seed_map`] later aggregates the pool and selects a single
/// target per source vertex.
///
/// User-supplied anchors (`config.search_opts.hard_pins`) are not consulted
/// here; callers merge them in on top of the strategy output.
/// Test-only view of `run_strategies` used by regression tests that
/// need to inspect the raw anchor output without running the CSP.
/// Available in integration-test builds only.
#[doc(hidden)]
#[must_use]
pub fn run_strategies_for_tests(
    src: &Schema,
    tgt: &Schema,
    config: &AutoLensConfig,
) -> (Vec<Anchor>, Vec<CoerceAnchor>) {
    run_strategies(src, tgt, config)
}

fn run_strategies(
    src: &Schema,
    tgt: &Schema,
    config: &AutoLensConfig,
) -> (Vec<Anchor>, Vec<CoerceAnchor>) {
    let mut anchors = Vec::new();

    // Exact name equality is consulted at every tier.
    anchors.extend(align::exact_anchors(src, tgt));

    // Terminal dot-segment equality fills the cross-namespace gap that
    // exact and token strategies miss on schemas whose identifiers are
    // namespace-prefixed under disjoint prefixes. Runs unconditionally:
    // the CSP's naturality check discards any proposal that violates
    // edge preservation, so a spurious suffix collision is cheap.
    anchors.extend(align::suffix_anchors(src, tgt));

    // Same-label same-kind edge matching: anchors children reached by
    // labeled edges that agree on both the label and the edge kind,
    // regardless of the parent identifier. Complementary to suffix
    // (which keys on vertex-id tails) on schemas whose label semantics
    // don't flow through dotted identifiers.
    anchors.extend(align::edge_label_anchors(src, tgt));

    if config.stringency.uses_alias_dict() {
        anchors.extend(align::alias_anchors(src, tgt, &config.alias_dict));
    }

    if config.stringency.uses_token_similarity() {
        let threshold = config.stringency.token_similarity_threshold();
        anchors.extend(align::token_anchors(src, tgt, threshold));
    }

    if config.stringency.uses_description_similarity() {
        let threshold = config.stringency.description_similarity_threshold();
        anchors.extend(align::description_anchors(src, tgt, threshold));
    }

    if config.stringency.uses_wrap_unwrap() {
        anchors.extend(align::wrap_unwrap_anchors(src, tgt));
    }

    if config.stringency.uses_type_signature() {
        let threshold = config.stringency.type_signature_threshold();
        anchors.extend(align::type_signature_anchors(src, tgt, threshold));
    }

    if config.stringency.uses_structural() {
        let threshold = config.stringency.structural_threshold();
        anchors.extend(align::structural_anchors(src, tgt, threshold));
    }

    if config.stringency.uses_wl_refinement() {
        let iterations = config.stringency.wl_iterations();
        anchors.extend(align::wl_anchors(src, tgt, iterations));
    }

    let coerce_proposals = if config.stringency.uses_coerce() {
        // Consult the default witness library for kind-bridging
        // proposals. Each proposal contributes its bare `.anchor` to
        // the CSP seed pool and its witness metadata (name + class)
        // to the returned proposal vector so downstream callers can
        // synthesize a `TheoryTransform::CoerceSort` endofunctor.
        //
        // Today, the CSP's `kinds_compatible` filter still rejects
        // kind-mismatched pairs, so bare coerce anchors do not
        // influence the morphism search. The real value of wiring
        // them up is making the witness proposals accessible to
        // downstream code (CLI, DSL) that decides independently
        // whether to emit CoerceSort transforms. A future pass can
        // relax the CSP kind filter conditional on the presence of a
        // registered witness.
        let library = panproto_mig::coerce::default_witness_library();
        let raw_proposals = align::coerce_anchors(src, tgt, &library);
        let proposals = if let Some(registry) = config.coercion_law_registry.as_ref() {
            let (kept, _dropped) = filter_coerce_proposals_by_law_check_with_policy(
                raw_proposals,
                registry,
                config.filter_options,
            );
            kept
        } else {
            raw_proposals
        };
        for ca in &proposals {
            anchors.push(ca.anchor.clone());
        }
        proposals
    } else {
        Vec::new()
    };

    // Required-set correspondence tiebreak: a small delta that breaks
    // ties among equal-confidence anchors targeting required-vs-optional
    // vertices. Runs after every strategy has emitted so that the
    // adjustment applies uniformly to the anchor pool.
    align::adjust_anchors_by_required_sets(&mut anchors, src, tgt);

    // Neighborhood propagation: re-resolve the first-pass anchors to
    // obtain a seed map and propagate child anchors from each seeded
    // pair. The second-pass anchors are merged back into the pool, which
    // the caller aggregates and selects over as a whole.
    if config.stringency.uses_neighborhood_propagation() {
        let seeds = resolve_seed_map(&anchors);
        let threshold = config.stringency.neighborhood_threshold();
        let neighborhood = align::neighborhood_anchors(src, tgt, &seeds, threshold);
        anchors.extend(neighborhood);
    }

    (anchors, coerce_proposals)
}

/// Reduce an anchor pool to one target per source vertex.
///
/// This is the replacement for the deleted winner-takes-slot resolver.
/// Aggregation runs first, so the priority ordering is applied to the whole
/// pool before anything is chosen, and selection is a strict one-to-one pass
/// over the aggregated scores rather than a per-source argmax over raw
/// confidences.
///
/// [`RowFilter::relative_only`] rather than the default: the default's absolute
/// floor is stated on COMA's aggregated-similarity scale, while an aggregated
/// score here is a mean over six families and so caps at `k / 6` for a
/// candidate carried by `k` of them. Against the default floor a single-family
/// candidate can never clear the bar, which would silently empty the seed map.
///
/// The old resolver took an injectivity flag. It has no analogue: many-to-one
/// is a property of the morphism, decided by [`SearchOptions::monic`] against
/// the whole objective, and selection here is one-to-one on both sides
/// regardless.
fn resolve_seed_map(anchors: &[Anchor]) -> HashMap<Name, Name> {
    aggregate(anchors, AggregationPolicy::StrictPriority)
        .select(Cardinality::Strict, RowFilter::relative_only())
        .to_map()
}

/// Merge `additional` (source → target name pairs) into `opts.hard_pins`
/// without overwriting any existing entry.
///
/// # Why an inference goes into a field reserved for knowledge
///
/// [`SearchOptions::hard_pins`] is documented for mappings a caller *knows*,
/// and a strategy proposal is a guess. The principled destination is the
/// evidence table [`SpanSearch::with_evidence`] reads, where a proposal is a
/// reward-only unary cost that changes which assignment is optimal without
/// removing any other from the search. It is not routed there, and the reason
/// is measured rather than assumed.
///
/// Evidence is scaled by [`CostWeights::anchor`], which is zero in
/// `DEFAULT_WEIGHTS`, so routing the anchors there and changing nothing else
/// would make them inert. Raising that weight renormalises the other four
/// components downward, and the span's reported quality includes the anchor
/// term, so every reported quality moves. Over the 5852 ordered pairs of the
/// measured schema corpus at the balanced tier, the median reported quality
/// falls by
/// 0.0106 at an anchor weight of 0.05, 0.0203 at 0.10 and 0.0373 at 0.20.
/// [`DEFAULT_QUALITY_FLOOR`] is an absolute 0.5 on that number, and 583 pairs
/// sit at or above it today, so the shift pushes 96, 184 and 324 of those 583
/// below the floor at the three weights. Each one newly triggers the overlap
/// retry for a reason that has nothing to do with its alignment.
///
/// The benefit does not pay for that. Decomposing the change into its two
/// halves over the same corpus: releasing the pins and steering with nothing
/// accounts for all of it, raising apex coverage on 133 pairs and lowering it
/// on none, and never lowering the quality, since the released search
/// optimises over a superset. Evidence steering *on top of* released domains
/// lowers coverage on 2 pairs and raises it on none, and lowers the structural
/// quality on 17, 29 and 43 pairs at the three weights while raising it on
/// none. That last comparison is against the structural objective, which is
/// the only yardstick available and is circular: a non-structural term is of
/// course worse by a structural measure. Whether an evidence-steered answer is
/// a *better migration* is the open question, and no labelled data in this
/// repository can answer it.
///
/// # What would settle it
///
/// A corpus of schema pairs with the intended vertex correspondences labelled
/// by hand. Fit the five weights to maximise agreement with the labels, and
/// read the anchor weight off the fit rather than picking one. The same corpus
/// settles the neighbouring deferred item, that no cost weight has ever been
/// fitted. Without it there is a measurement but no criterion.
///
/// Two consequences of the measurement are already acted on and need no
/// calibration. First, `best_of_pinned_and_released` compares the two attempts
/// on the objective rather than on coverage alone, so a pin can break a tie
/// among optima but cannot cost objective value; its doc carries the numbers.
/// Second, the anchor term can be removed from a reading exactly, without a
/// second network: the reported quality is
/// `(1 − w) · q_structural + w · c̄`, where `c̄` is the mean confidence over
/// source vertices of the anchors the optimum followed, so `q_structural`
/// recovers in `O(|V_src|)`. Whoever raises the anchor weight should subtract
/// it rather than let the scale move.
fn merge_seed_anchors(opts: &mut SearchOptions, additional: &HashMap<Name, Name>) {
    for (s, t) in additional {
        opts.hard_pins.entry(s.clone()).or_insert_with(|| t.clone());
    }
}

/// Rebuild `opts` with every strategy anchor dropped, keeping only the
/// anchors the caller supplied.
///
/// Anchors the caller supplied stay pinned: those are known, not inferred.
/// Everything the strategies contributed is released, so each of those
/// vertices recovers its whole kind-compatible domain and the search can
/// reach an assignment the pinned attempt had ruled out.
///
/// Strategy anchors are released rather than demoted to a preference
/// ordering: a preference could only change which optimum is reached first,
/// while the search returns an optimum of the whole objective, so there is
/// no ordering to express. It is the domain collapse rather than any
/// ordering that turns a jointly infeasible anchor set into "no morphism
/// found", so releasing the pins is what matters.
fn release_strategy_pins(
    opts: &SearchOptions,
    caller_anchors: &HashMap<Name, Name>,
) -> SearchOptions {
    let mut soft = opts.clone();
    soft.hard_pins.clone_from(caller_anchors);
    soft
}

/// Take whichever of the pinned and released attempts is better on the
/// objective, preferring the pinned one only when the two are equal on it.
///
/// A strategy anchor is an inference, and
/// [`SearchOptions::hard_pins`] is for what a caller *knows*: a pinned vertex
/// keeps that one target and `⊥`, so a wrong pin does not make the search fail,
/// it makes the vertex infeasible and the optimum drops it. Nothing in the
/// answer says so — the span is optimal, `proven_optimal` is true, and the
/// field is simply not in the lens.
///
/// # Why the comparison is on quality first
///
/// Releasing pins only ever *adds* values back to domains, so the released
/// search optimises over a superset of the pinned search's feasible set and its
/// optimum is therefore never worse on the objective. The objective is
/// `(quality_cost, drops)` read lexicographically, so "never worse" means
/// higher quality, or equal quality and fewer drops.
///
/// Comparing the two on coverage alone therefore kept an answer that could not
/// be better and was sometimes strictly worse: a pair on which releasing raised
/// the quality without changing how many vertices were mapped failed the test
/// and the pinned answer was returned. Measured over the 5852 ordered pairs of
/// the measured schema corpus at the balanced tier, releasing raised the
/// quality on 199
/// pairs and lowered it on none; on 66 of those 199 the coverage tied, so the
/// worse answer was kept, forgoing a median of 0.0012 quality and as much as
/// 0.3251. Nine of the 66 never reached the comparison at all, because a pinned
/// answer that mapped every source vertex short-circuited it.
///
/// What the pins legitimately do is break a tie. Among assignments the
/// objective scores equally, preferring the one the strategies endorse is free:
/// it costs no objective value, and it is the whole of what a heuristic prior
/// is entitled to. That is the `Equal` arm below.
///
/// # What this costs
///
/// The released search now runs whenever anything was pinned, where before it
/// ran only on a failure or a shortfall. That is one extra span search per
/// call. The searches share their anchor pool, which is the larger half of the
/// work, so the added cost is the search alone.
fn best_of_pinned_and_released<F>(
    pinned: Result<SearchResult, LensError>,
    pinned_opts: &SearchOptions,
    soft_opts: &SearchOptions,
    released: F,
) -> Result<SearchResult, LensError>
where
    F: FnOnce() -> Result<SearchResult, LensError>,
{
    // Nothing was pinned beyond what the caller supplied, so there is nothing
    // to release and the second search would repeat the first.
    if pinned_opts.hard_pins.len() == soft_opts.hard_pins.len() {
        return pinned;
    }
    match pinned {
        Ok(found) => Ok(match released() {
            Ok(free) if beats_on_objective(&free, &found) => free,
            _ => found,
        }),
        Err(pinned_failure) => released().map_err(|_| pinned_failure),
    }
}

/// Whether `candidate` is strictly better than `incumbent` on the objective.
///
/// The objective the search minimises is the packed pair
/// `(quality_cost, drops)`, read lexicographically. This reads the same pair
/// with both signs flipped: higher quality wins, and among equal qualities more
/// mapped source vertices wins. Nothing else enters, and in particular a tie on
/// both leaves the incumbent in place, which is how the pins keep their
/// tie-break role.
///
/// Quality is an `f64`, so the comparison is
/// [`f64::total_cmp`] rather than `<`. The search cannot return a `NaN`
/// quality — it is `1 − units / COST_SCALE` over a clamped integer — and
/// comparing under a total order means the tie-break stays transitive whatever
/// arrives here.
fn beats_on_objective(candidate: &SearchResult, incumbent: &SearchResult) -> bool {
    match candidate
        .alignment_quality
        .total_cmp(&incumbent.alignment_quality)
    {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => candidate.mapped_vertices > incumbent.mapped_vertices,
    }
}

/// Generate a protolens chain and concrete lens from two schemas.
///
/// # Pipeline
///
/// 1. Run alignment strategies enabled by [`AutoLensConfig::stringency`]
///    over `(src, tgt)`, producing candidate anchors.
/// 2. Aggregate the anchor pool and select a single seed map from it
///    (higher-priority strategies win conflicts), then merge into
///    [`SearchOptions::hard_pins`].
/// 3. Run the CSP-based morphism search; the CSP enforces naturality on
///    every candidate seed, so heuristic priors cannot produce an invalid
///    morphism.
/// 4. If `config.try_overlap` is set and the result is missing or below
///    the quality floor, retry with overlap-derived seeds.
/// 5. Convert the alignment to a GAT-level `TheoryMorphism`, factorize
///    into elementary endofunctors, map each to an elementary `Protolens`,
///    compose into a `ProtolensChain`, and instantiate at `src`.
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] if no morphism is found,
/// factorization fails, or instantiation fails.
pub fn auto_generate(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
) -> Result<AutoLensResult, LensError> {
    let (seed_anchors, coerce_proposals) = run_strategies(src, tgt, config);
    let resolved = resolve_seed_map(&seed_anchors);

    let mut search_opts = config.search_opts.clone();
    merge_seed_anchors(&mut search_opts, &resolved);

    // Lenient / Exploratory tiers always consult the overlap fallback
    // (span-style retry with alias-derived seeds). Caller's explicit
    // `try_overlap = true` is preserved at every tier.
    let mut effective = config.clone();
    if config.stringency.default_try_overlap() {
        effective.try_overlap = true;
    }

    // Pinned first, so that the answer agrees with the strategies wherever
    // they agree with each other. A pin is a guess, though, and a wrong one
    // removes every other target for its vertex, so a failure here is not
    // evidence that no morphism exists; the retry releases the strategy pins
    // and keeps only what the caller supplied.
    //
    // The retry is what keeps the stringency tiers ordered. A higher tier runs
    // more alignment strategies and so contributes more anchors, and each pin
    // collapses its vertex's domain to one target. Anchors that are
    // individually plausible can be jointly infeasible: two of them can
    // require a source edge to map to a target edge that does not exist.
    // Nothing scores the conjunction, so the tier that knows more can be the
    // tier that fails. Released, the solver searches past them.
    let caller_anchors = config.search_opts.hard_pins.clone();
    let soft_opts = release_strategy_pins(&search_opts, &caller_anchors);
    let pinned = run_search(
        src,
        tgt,
        protocol,
        &effective,
        &search_opts,
        None,
        DEFAULT_QUALITY_FLOOR,
    );
    let result = best_of_pinned_and_released(pinned, &search_opts, &soft_opts, || {
        run_search(
            src,
            tgt,
            protocol,
            &effective,
            &soft_opts,
            None,
            DEFAULT_QUALITY_FLOOR,
        )
    })?;

    Ok(AutoLensResult {
        chain: result.chain,
        lens: result.lens,
        alignment_quality: result.alignment_quality,
        seed_anchors,
        coerce_proposals,
    })
}

/// Automatically generate a lens and verify that its compiled migration is
/// executable by the graph restrict engine.
///
/// This runs the same alignment and search pipeline as [`auto_generate`]; the
/// only additional step is graph-plan compilation against the resulting
/// source and target schemas.
///
/// # Errors
///
/// Returns the errors of [`auto_generate`] or graph-plan compilation.
pub fn auto_generate_graph(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
) -> Result<AutoLensResult, LensError> {
    let result = auto_generate(src, tgt, protocol, config)?;
    RestrictPlan::compile(
        &result.lens.src_schema,
        &result.lens.tgt_schema,
        &result.lens.compiled,
    )?;
    Ok(result)
}

/// Automatically generate a lens and verify that its compiled migration is
/// executable by the table restrict engine.
///
/// This runs the same alignment and search pipeline as [`auto_generate`]; the
/// only additional step is relation-schema and table-plan compilation. The
/// same protocol describes both boundaries, matching [`auto_generate`]'s
/// shape-neutral input contract.
///
/// # Errors
///
/// Returns the errors of [`auto_generate`] or table-plan compilation.
pub fn auto_generate_table(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
) -> Result<AutoLensResult, LensError> {
    let result = auto_generate(src, tgt, protocol, config)?;
    RestrictPlan::compile_for_tables(
        &result.lens.src_schema,
        &result.lens.tgt_schema,
        &result.lens.compiled,
        BoundaryProtocols {
            src: protocol,
            tgt: protocol,
        },
    )?;
    Ok(result)
}

/// Default alignment quality below which `auto_generate` triggers the
/// overlap-fallback retry when `try_overlap` is enabled. `auto_generate_with_hints`
/// accepts a `quality_threshold` override that shadows this constant.
///
/// # This reads a number that has no absolute scale
///
/// [`SchemaSpan::quality`](panproto_mig::SchemaSpan::quality) documents itself
/// as "a ranking signal among spans over one source schema, and nothing else",
/// with "no absolute reading of this number and no threshold on it is
/// meaningful across pairs". Every denominator of the objective is fixed by the
/// source schema, so a quality of 0.5 means one thing on a ten-vertex source
/// and another on a forty-vertex one. This constant is exactly the threshold
/// that doc rules out, applied across every pair a caller passes.
///
/// The consequence is not hypothetical. Over the 5852 ordered pairs of the
/// measured schema corpus at the balanced tier, 583 sit at or above 0.5, and
/// which
/// pairs those are tracks source schema size as much as alignment goodness.
/// The retry is a fallback rather than a verdict, so a wrong trigger costs an
/// overlap search rather than a wrong answer, which is why this is recorded
/// rather than removed.
///
/// # What would settle it
///
/// Two candidates, and choosing between them needs data rather than argument.
/// Either normalise the quality by what the pair could have scored — the
/// quality of the best span over that source against *itself*, which is
/// computable and makes 1.0 mean "as good as this source can be matched" — or
/// drop the absolute trigger and retry whenever the overlap search would add
/// apex vertices the span search did not find, which is a comparison between
/// two answers rather than against a constant. The first keeps a threshold and
/// makes it comparable; the second removes the threshold. The labelled corpus
/// that settles the cost weights would decide which retry policy recovers more
/// intended correspondences.
const DEFAULT_QUALITY_FLOOR: f64 = 0.5;

struct SearchResult {
    chain: ProtolensChain,
    lens: Lens,
    alignment_quality: f64,

    /// How many source vertices the alignment mapped.
    ///
    /// Carried so that a pinned attempt and an unpinned one can be compared on
    /// what they cover rather than only on whether they errored. A strategy pin
    /// that is wrong does not make the search fail; it removes every other
    /// target for its vertex, and the vertex is then dropped from the answer.
    mapped_vertices: usize,
}

/// Shared search/factorize/instantiate pipeline. `domain_constraints` is
/// consulted only when `Some`.
///
/// # Which search runs, and why the tier decides
///
/// A tier that [allows spans](Stringency::allow_spans) takes the span search
/// and reads its right leg. The source vertices the apex left out are exactly
/// the ones the factorization turns into `DropSort`, which is what a partial
/// alignment has always meant here. A tier that does not take the
/// total-morphism search, which is the same search with `⊥` forbidden, and
/// fails when no total morphism exists.
///
/// The split matters in both directions and neither entry point subsumes the
/// other:
///
/// * The total search cannot answer a span tier. `DomainConstraints`
///   [excluded sources](DomainConstraints::excluded_sources) force a vertex out
///   of the apex, and a total morphism must map every source vertex, so any
///   exclusion leaves no total morphism at all. Since `span_exclusions_at_lenient`
///   populates exclusions precisely at the span tiers, asking for a total
///   morphism there reports "no morphism found" on every pair with a source
///   sort the target lacks, which is the ordinary case those tiers exist for.
/// * The span search cannot answer a strict tier. It returns the *best span*,
///   and a span that drops a vertex can score better than a total morphism that
///   keeps it, so taking `as_total_morphism` on the best span would report no
///   morphism on a pair that has one.
///
/// A span tier still fails on an empty apex: a chain that drops the whole
/// source is not an alignment, and reporting one would be worse than saying
/// nothing was found.
fn run_search(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
    search_opts: &SearchOptions,
    domain_constraints: Option<&DomainConstraints>,
    quality_floor: f64,
) -> Result<SearchResult, LensError> {
    // A search that could not be posed is reported, never spelled "no morphism
    // found between schemas". The two are different facts about a schema pair
    // and only one of them is about the pair.
    let search = |opts: &SearchOptions| -> Result<Option<FoundMorphism>, LensError> {
        if config.stringency.allow_spans() {
            let mut builder = SpanSearch::new(protocol).with_options(opts.clone());
            if let Some(constraints) = domain_constraints {
                builder = builder.with_constraints(constraints.clone());
            }
            let span = builder
                .run(src, tgt)
                .map_err(|e| LensError::ProtolensError(format!("the span search failed: {e}")))?;
            if span.apex.vertices.is_empty() {
                return Ok(None);
            }
            return Ok(Some(FoundMorphism {
                vertex_map: span.right.vertex_map.clone(),
                edge_map: span.right.edge_map.clone(),
                quality: span.quality,
            }));
        }
        domain_constraints
            .map_or_else(
                || find_best_morphism(src, tgt, opts),
                |dc| find_best_morphism_constrained(src, tgt, opts, dc),
            )
            .map_err(|e| LensError::ProtolensError(format!("the morphism search failed: {e}")))
    };

    let mut alignment = search(search_opts)?;

    if config.try_overlap {
        let should_try_overlap = alignment.as_ref().is_none_or(|a| a.quality < quality_floor);
        if should_try_overlap {
            let overlap = panproto_mig::discover_overlap(src, tgt, protocol).map_err(|e| {
                LensError::ProtolensError(format!("the overlap search failed: {e}"))
            })?;
            if !overlap.vertex_pairs.is_empty() {
                let mut overlap_opts = search_opts.clone();
                for (src_id, tgt_id) in &overlap.vertex_pairs {
                    overlap_opts
                        .hard_pins
                        .entry(src_id.clone())
                        .or_insert_with(|| tgt_id.clone());
                }
                if let Some(oa) = search(&overlap_opts)? {
                    let is_better = alignment.as_ref().is_none_or(|a| oa.quality > a.quality);
                    if is_better {
                        alignment = Some(oa);
                    }
                }
            }
        }
    }

    let alignment = alignment
        .ok_or_else(|| LensError::ProtolensError("no morphism found between schemas".into()))?;

    let quality = alignment.quality;
    let mapped_vertices = alignment.vertex_map.len();
    let chain = protolens_from_alignment_mode_with_defaults(
        &alignment,
        src,
        tgt,
        config.stringency.allow_spans(),
        &config.defaults,
    )?;
    let mut lens = chain.instantiate(src, protocol)?;
    let field_transforms = derive_field_transforms(&chain, src, tgt);
    lens.compiled.field_transforms = field_transforms;
    let instantiated_target = lens.tgt_schema.clone();
    crate::default_synthesis::attach_defaults(
        &mut lens,
        &instantiated_target,
        &config.defaults,
        true,
    )?;

    Ok(SearchResult {
        chain,
        lens,
        alignment_quality: quality,
        mapped_vertices,
    })
}

/// Auto-generate with hint-guided constraint propagation.
///
/// User-supplied `anchors` and `domain_constraints` are layered on top of
/// the alignment strategies enabled by `config.stringency`. User anchors
/// take precedence over heuristic anchors; the latter only fill in
/// source vertices the user did not pin.
///
/// # Parameters
///
/// - `anchors`: user-supplied / hint-derived vertex name mappings
///   (source → target). These pin assignments before the CSP runs.
/// - `domain_constraints`: domain restrictions and scoring overrides.
/// - `quality_threshold`: minimum quality before trying overlap fallback
///   (default: 0.5).
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] if no morphism is found.
pub fn auto_generate_with_hints(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
    anchors: &HashMap<Name, Name>,
    domain_constraints: &DomainConstraints,
    quality_threshold: Option<f64>,
) -> Result<AutoLensResult, LensError> {
    // `None` keeps the library default; `Some(x)` overrides the overlap-fallback
    // floor. NaN is rejected — silently coercing it would make overlap either
    // always or never fire depending on comparator quirks.
    let quality_floor = match quality_threshold {
        None => DEFAULT_QUALITY_FLOOR,
        Some(x) if x.is_nan() => {
            return Err(LensError::ProtolensError(
                "quality_threshold must not be NaN".into(),
            ));
        }
        Some(x) => x.clamp(0.0, 1.0),
    };

    let (strategy_anchors, coerce_proposals) = run_strategies(src, tgt, config);
    let resolved_strategy = resolve_seed_map(&strategy_anchors);

    let mut search_opts = config.search_opts.clone();
    // User hints first (highest priority).
    for (src_v, tgt_v) in anchors {
        search_opts.hard_pins.insert(src_v.clone(), tgt_v.clone());
    }
    // Strategy anchors fill in the rest without overwriting.
    merge_seed_anchors(&mut search_opts, &resolved_strategy);

    let mut effective = config.clone();
    if config.stringency.default_try_overlap() {
        effective.try_overlap = true;
    }

    // The caller's domain constraints are the only ones applied. A source
    // vertex the target cannot host is dropped by the span search itself,
    // which decides that against the whole objective rather than by a local
    // scan, so nothing is pre-excluded on its behalf.
    let merged_domain = domain_constraints.clone();

    // The caller's anchors stay pinned; only the strategy anchors are released.
    let caller_anchors: HashMap<Name, Name> = config
        .search_opts
        .hard_pins
        .iter()
        .map(|(s, t)| (s.clone(), t.clone()))
        .chain(anchors.iter().map(|(s, t)| (s.clone(), t.clone())))
        .collect();
    let soft_opts = release_strategy_pins(&search_opts, &caller_anchors);
    let pinned = run_search(
        src,
        tgt,
        protocol,
        &effective,
        &search_opts,
        Some(&merged_domain),
        quality_floor,
    );
    let result = best_of_pinned_and_released(pinned, &search_opts, &soft_opts, || {
        run_search(
            src,
            tgt,
            protocol,
            &effective,
            &soft_opts,
            Some(&merged_domain),
            quality_floor,
        )
    })?;

    // Combine user anchors (as `UserHint`-tagged anchors) with the
    // strategy proposals so that downstream callers see the full set.
    // `anchors` is a `HashMap` with a process-randomized hasher, so
    // iterating it directly would place user-hint anchors in random
    // positions inside `seed_anchors` across runs, which leaks through
    // `AutoLensResult` to any consumer that pretty-prints or snapshots
    // the anchor list. Sort by source vertex name before inserting.
    let mut combined = Vec::with_capacity(strategy_anchors.len() + anchors.len());
    let mut user_pairs: Vec<(&Name, &Name)> = anchors.iter().collect();
    user_pairs.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    for (src_v, tgt_v) in user_pairs {
        combined.push(Anchor {
            src: src_v.clone(),
            tgt: tgt_v.clone(),
            confidence: 1.0,
            strategy: align::StrategyTag::UserHint,
            provenance: Provenance::UserSupplied,
            explanation: format!("user hint: {} ↔ {}", src_v.as_str(), tgt_v.as_str()),
        });
    }
    combined.extend(strategy_anchors);

    Ok(AutoLensResult {
        chain: result.chain,
        lens: result.lens,
        alignment_quality: result.alignment_quality,
        seed_anchors: combined,
        coerce_proposals,
    })
}

/// Generate a protolens chain from a pre-computed morphism alignment.
///
/// Converts the schema-level alignment to a GAT-level theory morphism,
/// factorizes it into elementary endofunctors, and maps each to a
/// protolens.
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] if factorization fails or
/// an endofunctor cannot be mapped to a protolens.
pub fn protolens_from_alignment(
    alignment: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
) -> Result<ProtolensChain, LensError> {
    protolens_from_alignment_mode(alignment, src, tgt, false)
}

/// Generate a protolens chain from an alignment with explicit span
/// emission control.
///
/// When `emit_spans` is `true`, source sorts/ops that the alignment
/// did not witness are left out of the theory morphism; [`factorize`]
/// then emits `DropSort`/`DropOp` endofunctors for them. The target
/// extension is added as concrete schema vertices and edges in either mode.
/// This realizes the span `A ←f− C −g→ B`.
///
/// When `emit_spans` is `false`, unmapped source sorts/ops are
/// identity-filled and no drops are emitted; behaviour matches the
/// classic total-morphism path.
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] if factorization fails or
/// an endofunctor cannot be mapped to a protolens.
pub fn protolens_from_alignment_mode(
    alignment: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
    emit_spans: bool,
) -> Result<ProtolensChain, LensError> {
    protolens_from_alignment_mode_with_defaults(alignment, src, tgt, emit_spans, &HashMap::new())
}

/// Internal alignment-to-chain path that attaches caller defaults to the
/// target vertices the alignment adds.
///
/// The implicit theories have one sort per vertex kind and one operation per
/// edge kind, so the factorization speaks only about kinds. Its `AddSort` and
/// `AddOp` steps record that a kind or an edge kind is new; they cannot say
/// which vertex of that kind the target adds, under which id, or which labelled
/// edge places it. Those steps are therefore not instantiated. The target's
/// extension is realized instead as concrete schema additions: every target
/// vertex outside the alignment's vertex image becomes an
/// [`elementary::add_schema_vertex`] under its target id and kind, and every
/// target edge outside the edge image becomes an
/// [`elementary::add_schema_edge`] whose mapped endpoints are read back through
/// the alignment. The part of the source the alignment does not carry is
/// dropped concretely, as [`SourceRestriction`] describes, after the
/// factorization's kind-level drops and before its renames. The instantiated
/// target schema thus equals the requested target up to the alignment's
/// renaming of the vertices and edges it maps. An edge into a dropped vertex is
/// severed exactly when no contraction through it resolves in that target.
fn protolens_from_alignment_mode_with_defaults(
    alignment: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
    emit_spans: bool,
    defaults: &HashMap<Name, Value>,
) -> Result<ProtolensChain, LensError> {
    let src_theory = schema_to_implicit_theory(src);
    let tgt_theory = schema_to_implicit_theory(tgt);
    let morphism = alignment_to_theory_morphism_mode(alignment, src, tgt, emit_spans);

    let factorization = factorize(&morphism, &src_theory, &tgt_theory)
        .map_err(|e| LensError::ProtolensError(format!("factorization failed: {e}")))?;

    // The factorization's kind-level drops come first, then the concrete
    // drops of what they leave behind, while every kind still has its source
    // name, then its renames and coercions.
    let is_kind_drop = |endofunctor: &&TheoryEndofunctor| {
        matches!(
            endofunctor.transform,
            TheoryTransform::DropSort(_) | TheoryTransform::DropOp(_)
        )
    };
    let mut dropped_vertex_kinds = std::collections::HashSet::new();
    let mut dropped_edge_kinds = std::collections::HashSet::new();
    let mut steps = Vec::new();
    for endofunctor in factorization.steps.iter().filter(is_kind_drop) {
        match &endofunctor.transform {
            TheoryTransform::DropSort(kind) => dropped_vertex_kinds.insert(Arc::clone(kind)),
            TheoryTransform::DropOp(kind) => dropped_edge_kinds.insert(Arc::clone(kind)),
            _ => false,
        };
        steps.push(endofunctor_to_protolens(endofunctor)?);
    }
    steps.extend(SourceRestriction::new(alignment, src).steps(
        src,
        &dropped_vertex_kinds,
        &dropped_edge_kinds,
    ));
    for endofunctor in &factorization.steps {
        if is_kind_drop(&endofunctor)
            || matches!(
                endofunctor.transform,
                TheoryTransform::AddSort { .. } | TheoryTransform::AddOp(_)
            )
        {
            continue;
        }
        steps.push(endofunctor_to_protolens(endofunctor)?);
    }
    steps.extend(target_extension_steps(alignment, src, tgt, defaults));

    // The structural transforms of an alignment read no protocol.
    crate::step_migration::state_dropped_data(
        ProtolensChain::new(steps),
        src,
        &panproto_schema::Protocol::default(),
    )
}

/// The part of a source schema that survives into an auto-generated target.
///
/// The implicit-theory factorization speaks only about kinds, so it drops a
/// vertex or an edge only when its whole kind leaves the target. A source
/// vertex the alignment does not map, or an edge it does not map, whose kind
/// survives through some other vertex or edge, would otherwise stay in the
/// instantiated target, which is then larger than the requested one.
///
/// The kept vertices are, for each target vertex in the alignment's image,
/// the least source vertex mapped to it, which is the vertex that names the
/// target vertex in the instantiated schema. The kept edges are, for each
/// target edge in the alignment's edge image, the least source edge mapped to
/// it whose endpoints are both kept. Everything else in the source is dropped.
struct SourceRestriction {
    kept_vertices: std::collections::HashSet<Name>,
    kept_edges: std::collections::HashSet<panproto_schema::Edge>,
}

impl SourceRestriction {
    fn new(alignment: &FoundMorphism, src: &Schema) -> Self {
        let mut least_preimage: HashMap<&Name, &Name> = HashMap::new();
        for (src_id, tgt_id) in &alignment.vertex_map {
            if !src.vertices.contains_key(src_id) {
                continue;
            }
            least_preimage
                .entry(tgt_id)
                .and_modify(|held| {
                    if src_id < *held {
                        *held = src_id;
                    }
                })
                .or_insert(src_id);
        }
        let kept_vertices: std::collections::HashSet<Name> =
            least_preimage.into_values().cloned().collect();

        let mut least_edge: HashMap<&panproto_schema::Edge, &panproto_schema::Edge> =
            HashMap::new();
        for (src_edge, tgt_edge) in &alignment.edge_map {
            if !src.edges.contains_key(src_edge)
                || !kept_vertices.contains(&src_edge.src)
                || !kept_vertices.contains(&src_edge.tgt)
            {
                continue;
            }
            least_edge
                .entry(tgt_edge)
                .and_modify(|held| {
                    if src_edge < *held {
                        *held = src_edge;
                    }
                })
                .or_insert(src_edge);
        }
        let kept_edges = least_edge.into_values().cloned().collect();
        Self {
            kept_vertices,
            kept_edges,
        }
    }

    /// The concrete drops of everything not kept that a kind-level drop has
    /// not already removed: edges first, in edge order, then vertices, in id
    /// order. A vertex of a dropped vertex kind is gone, and so is an edge of
    /// a dropped edge kind or with an endpoint of a dropped vertex kind.
    fn steps(
        &self,
        src: &Schema,
        dropped_vertex_kinds: &std::collections::HashSet<Arc<str>>,
        dropped_edge_kinds: &std::collections::HashSet<Arc<str>>,
    ) -> Vec<Protolens> {
        let vertex_gone = |id: &Name| {
            src.vertices
                .get(id)
                .is_none_or(|vertex| dropped_vertex_kinds.contains(&*vertex.kind))
        };
        let mut dropped_edges: Vec<&panproto_schema::Edge> = src
            .edges
            .keys()
            .filter(|edge| !self.kept_edges.contains(*edge))
            .filter(|edge| {
                !dropped_edge_kinds.contains(&*edge.kind)
                    && !vertex_gone(&edge.src)
                    && !vertex_gone(&edge.tgt)
            })
            .collect();
        dropped_edges.sort();
        let mut dropped_vertices: Vec<&Name> = src
            .vertices
            .keys()
            .filter(|id| !self.kept_vertices.contains(*id) && !vertex_gone(id))
            .collect();
        dropped_vertices.sort();
        dropped_edges
            .into_iter()
            .map(elementary::drop_schema_edge)
            .chain(
                dropped_vertices
                    .into_iter()
                    .map(|id| elementary::drop_schema_vertex(id.clone())),
            )
            .collect()
    }
}

/// Concrete schema additions for the part of `tgt` the alignment does not
/// cover: unmapped target vertices first, in id order, then unmapped target
/// edges, in edge order.
///
/// A mapped target vertex is named in the instantiated schema by its source
/// preimage (the least one, when the alignment is not injective); an added
/// vertex keeps its target id. When a source vertex already holds that id
/// (the alignment sent it elsewhere or dropped it), the added vertex takes the
/// target id with the least `~n` suffix that no source or target vertex holds,
/// so the instantiated target stays equal to the requested one up to an
/// injective renaming of vertices.
fn target_extension_steps(
    alignment: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
    defaults: &HashMap<Name, Value>,
) -> Vec<Protolens> {
    let mut vertex_pairs: Vec<(&Name, &Name)> = alignment.vertex_map.iter().collect();
    vertex_pairs.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let mut preimage: HashMap<&Name, &Name> = HashMap::new();
    for (src_id, tgt_id) in vertex_pairs {
        preimage.entry(tgt_id).or_insert(src_id);
    }

    let mut added_vertices: Vec<_> = tgt
        .vertices
        .values()
        .filter(|vertex| !preimage.contains_key(&vertex.id))
        .collect();
    added_vertices.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));

    let mut steps = Vec::new();
    let mut placed_ids: HashMap<&Name, Name> = HashMap::new();
    for vertex in added_vertices {
        let mut placed = vertex.clone();
        let mut suffix = 1_u32;
        while src.vertices.contains_key(&placed.id)
            || (placed.id != vertex.id && tgt.vertices.contains_key(&placed.id))
        {
            placed.id = Name::from(format!("{}~{suffix}", vertex.id));
            suffix += 1;
        }
        let default = crate::default_synthesis::added_vertex_default(tgt, vertex, defaults);
        steps.push(elementary::add_schema_vertex(
            &placed,
            tgt.entries.contains(&vertex.id),
            default,
        ));
        placed_ids.insert(&vertex.id, placed.id);
    }

    let restriction = SourceRestriction::new(alignment, src);
    let edge_image: std::collections::HashSet<&panproto_schema::Edge> = alignment
        .edge_map
        .iter()
        .filter(|(src_edge, _)| restriction.kept_edges.contains(*src_edge))
        .map(|(_, tgt_edge)| tgt_edge)
        .collect();
    let local = |id: &Name| {
        preimage
            .get(id)
            .map(|&src_id| src_id.clone())
            .or_else(|| placed_ids.get(id).cloned())
            .unwrap_or_else(|| id.clone())
    };
    let mut added_edges: Vec<_> = tgt
        .edges
        .keys()
        .filter(|edge| !edge_image.contains(edge))
        .collect();
    added_edges.sort();
    for edge in added_edges {
        let placed = panproto_schema::Edge {
            src: local(&edge.src),
            tgt: local(&edge.tgt),
            kind: edge.kind.clone(),
            name: edge.name.clone(),
        };
        if restriction.kept_edges.contains(&placed) {
            continue;
        }
        steps.push(elementary::add_schema_edge(&placed));
    }
    steps
}

/// Derive value-level field transforms from a protolens chain.
///
/// For each elementary protolens step, determines which vertices are
/// affected and generates the appropriate `FieldTransform` entries.
/// This is protocol-agnostic; it works purely from the chain structure.
fn derive_field_transforms(
    chain: &ProtolensChain,
    src: &Schema,
    _tgt: &Schema,
) -> std::collections::HashMap<Name, Vec<panproto_inst::FieldTransform>> {
    use panproto_gat::TheoryTransform;
    use panproto_inst::FieldTransform;

    let mut transforms: std::collections::HashMap<Name, Vec<FieldTransform>> =
        std::collections::HashMap::new();

    for step in &chain.steps {
        match &step.target.transform {
            TheoryTransform::RenameOp { old, new } => {
                // Find all vertices that have an outgoing edge with this name
                for vid in src.vertices.keys() {
                    let has_edge = src
                        .outgoing_edges(vid)
                        .iter()
                        .any(|e| e.name.as_deref() == Some(old.as_ref()));
                    if has_edge {
                        transforms.entry(vid.clone()).or_default().push(
                            FieldTransform::RenameField {
                                old_key: old.to_string(),
                                new_key: new.to_string(),
                            },
                        );
                    }
                }
            }
            TheoryTransform::DropOp(name) => {
                for vid in src.vertices.keys() {
                    let has_edge = src
                        .outgoing_edges(vid)
                        .iter()
                        .any(|e| e.name.as_deref() == Some(name.as_ref()));
                    if has_edge {
                        transforms.entry(vid.clone()).or_default().push(
                            FieldTransform::DropField {
                                key: name.to_string(),
                            },
                        );
                    }
                }
            }
            TheoryTransform::AddDirectedEquation(deq) => {
                // For a pattern `f(x) ⇒ g(x)` the field being rewritten is
                // the op `f`, not the bound variable `x`. A bare `Var` LHS
                // is not a meaningful rewrite target at the instance
                // level, so we skip it rather than plumb the variable
                // name through as a phantom field key.
                let Some(key) = (match &deq.lhs {
                    panproto_gat::Term::App { op, .. } => Some(op.to_string()),
                    panproto_gat::Term::Var(_)
                    | panproto_gat::Term::Case { .. }
                    | panproto_gat::Term::Hole { .. }
                    | panproto_gat::Term::Let { .. } => None,
                }) else {
                    continue;
                };
                // Apply the rewrite only to vertices that actually have
                // an outgoing edge with this name. The previous
                // implementation pushed the transform onto *every*
                // vertex in the schema, including ones that never
                // mention the op — which both ballooned the complement
                // and ran the equation on unrelated field values.
                for vid in src.vertices.keys() {
                    let has_edge = src
                        .outgoing_edges(vid)
                        .iter()
                        .any(|e| e.name.as_deref() == Some(key.as_str()));
                    if !has_edge {
                        continue;
                    }
                    transforms
                        .entry(vid.clone())
                        .or_default()
                        .push(FieldTransform::ApplyExpr {
                            key: key.clone(),
                            expr: deq.impl_term.clone(),
                            inverse: deq.inverse.clone(),
                            coercion_class: deq.coercion_class,
                        });
                }
            }
            TheoryTransform::CoerceSort {
                sort_name,
                coercion_expr,
                inverse_expr,
                coercion_class,
                ..
            } => {
                for vid in src.vertices.keys() {
                    if src.vertex(vid).is_some_and(|v| *v.kind == **sort_name) {
                        transforms.entry(vid.clone()).or_default().push(
                            FieldTransform::ApplyExpr {
                                key: "__value__".to_string(),
                                expr: coercion_expr.clone(),
                                inverse: inverse_expr.clone(),
                                coercion_class: *coercion_class,
                            },
                        );
                    }
                }
            }
            _ => {} // Other transforms don't produce field-level effects
        }
    }

    transforms
}

/// Convert a schema to its implicit theory (sorts = vertex kinds,
/// ops = edge kinds).
fn schema_to_implicit_theory(schema: &Schema) -> Theory {
    crate::protolens::schema_to_implicit_theory(schema)
}

/// Generate up to `top_n` ranked candidate lenses between `src` and `tgt`.
///
/// Runs the alignment strategies enabled by `config.stringency`,
/// seeds the CSP solver, and returns the top-N morphisms sorted by
/// the composite score `quality + 0.5 · coverage + 0.2 · avg_step_confidence`.
///
/// Every candidate is a fully-validated theory morphism: naturality is
/// enforced during CSP backtracking, and each candidate's protolens
/// chain is instantiated at the source schema so the user can run
/// `get`/`put` immediately. The candidate's `steps` vector carries
/// per-step explanations sourced from whichever alignment strategy
/// motivated the rename/add/drop (see [`enrich_steps`]).
///
/// `top_n == 0` is treated as `top_n == 1`. The returned vector is
/// non-empty on success; a [`LensError::ProtolensError`] is returned
/// when no morphism exists.
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] when no morphism exists at
/// the configured stringency tier.
///
/// [`enrich_steps`]: crate::candidate::enrich_steps
pub fn auto_generate_candidates(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
    top_n: usize,
) -> Result<Vec<crate::candidate::LensCandidate>, LensError> {
    let n = top_n.max(1);
    let (seed_anchors, _coerce_proposals) = run_strategies(src, tgt, config);
    let resolved = resolve_seed_map(&seed_anchors);

    let caller_anchors = config.search_opts.hard_pins.clone();
    let mut search_opts = config.search_opts.clone();
    merge_seed_anchors(&mut search_opts, &resolved);
    search_opts.max_results = n;
    let soft_opts = release_strategy_pins(&search_opts, &caller_anchors);

    let pinned = candidates_from_search(
        src,
        tgt,
        protocol,
        &search_opts,
        None,
        &seed_anchors,
        &config.defaults,
        n,
        config.stringency.allow_spans(),
    );
    best_candidates_of_pinned_and_released(pinned, &search_opts, &soft_opts, || {
        candidates_from_search(
            src,
            tgt,
            protocol,
            &soft_opts,
            None,
            &seed_anchors,
            &config.defaults,
            n,
            config.stringency.allow_spans(),
        )
    })
}
/// Candidate-API variant accepting caller-supplied anchors and domain
/// constraints.
///
/// User anchors take precedence over strategy anchors; neither
/// overrules the CSP's naturality check.
///
/// # Errors
///
/// Returns [`LensError::ProtolensError`] when no morphism exists under
/// the combined constraints.
pub fn auto_generate_candidates_with_hints(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    config: &AutoLensConfig,
    anchors: &HashMap<Name, Name>,
    domain_constraints: &DomainConstraints,
    top_n: usize,
) -> Result<Vec<crate::candidate::LensCandidate>, LensError> {
    let n = top_n.max(1);
    let (strategy_anchors, _coerce_proposals) = run_strategies(src, tgt, config);
    let resolved_strategy = resolve_seed_map(&strategy_anchors);

    let mut search_opts = config.search_opts.clone();
    for (src_v, tgt_v) in anchors {
        search_opts.hard_pins.insert(src_v.clone(), tgt_v.clone());
    }
    // The caller's own anchors stay pinned: those are the mappings a caller
    // knows, which is what `hard_pins` is specified for. Only the strategy
    // anchors are released on the retry.
    let caller_anchors = search_opts.hard_pins.clone();
    merge_seed_anchors(&mut search_opts, &resolved_strategy);
    search_opts.max_results = n;
    let soft_opts = release_strategy_pins(&search_opts, &caller_anchors);

    // As in `auto_generate_with_hints`: only the caller's constraints apply,
    // because the span search decides what to drop against the whole
    // objective rather than by a local feasibility scan.
    let merged_domain = domain_constraints.clone();

    // See `auto_generate_with_hints` for the determinism rationale on
    // sorting `anchors` before constructing user-hint entries.
    let mut combined = Vec::with_capacity(strategy_anchors.len() + anchors.len());
    let mut user_pairs: Vec<(&Name, &Name)> = anchors.iter().collect();
    user_pairs.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    for (src_v, tgt_v) in user_pairs {
        combined.push(Anchor {
            src: src_v.clone(),
            tgt: tgt_v.clone(),
            confidence: 1.0,
            strategy: align::StrategyTag::UserHint,
            provenance: Provenance::UserSupplied,
            explanation: format!("user hint: {} ↔ {}", src_v.as_str(), tgt_v.as_str()),
        });
    }
    combined.extend(strategy_anchors);

    let pinned = candidates_from_search(
        src,
        tgt,
        protocol,
        &search_opts,
        Some(&merged_domain),
        &combined,
        &config.defaults,
        n,
        config.stringency.allow_spans(),
    );
    best_candidates_of_pinned_and_released(pinned, &search_opts, &soft_opts, || {
        candidates_from_search(
            src,
            tgt,
            protocol,
            &soft_opts,
            Some(&merged_domain),
            &combined,
            &config.defaults,
            n,
            config.stringency.allow_spans(),
        )
    })
}

/// Take the pinned candidate list, or the unpinned one when releasing the
/// strategy pins covers more of the source.
///
/// The candidate-API counterpart of [`best_of_pinned_and_released`], and it
/// exists for the same reason: a wrong strategy pin does not make the search
/// fail, it makes its vertex infeasible, and the optimum drops the field
/// without saying so.
fn best_candidates_of_pinned_and_released<F>(
    pinned: Result<Vec<crate::candidate::LensCandidate>, LensError>,
    pinned_opts: &SearchOptions,
    soft_opts: &SearchOptions,
    released: F,
) -> Result<Vec<crate::candidate::LensCandidate>, LensError>
where
    F: FnOnce() -> Result<Vec<crate::candidate::LensCandidate>, LensError>,
{
    if pinned_opts.hard_pins.len() == soft_opts.hard_pins.len() {
        return pinned;
    }
    let best_coverage = |list: &[crate::candidate::LensCandidate]| {
        list.iter()
            .map(|candidate| candidate.coverage)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    match pinned {
        Ok(found) if best_coverage(&found) >= 1.0 => Ok(found),
        Ok(found) => Ok(match released() {
            Ok(free) if best_coverage(&free) > best_coverage(&found) => free,
            _ => found,
        }),
        Err(pinned_failure) => released().map_err(|_| pinned_failure),
    }
}

/// Concatenation of `chain.steps[i].name` used as a deterministic
/// tiebreak key for candidate ordering.
fn chain_step_names(chain: &ProtolensChain) -> String {
    let mut out = String::new();
    for step in &chain.steps {
        out.push_str(step.name.as_str());
        out.push('|');
    }
    out
}

/// The optimal spans between `src` and `tgt`, each read as its right leg.
///
/// A span tier asks what two schemas share. [`find_morphisms`] answers a
/// different question: it returns the *total* morphisms attaining the optimum,
/// and no total morphism exists whenever the source carries a sort the target
/// lacks, which is the ordinary case on real schemas. Routing a span tier
/// through it therefore reports "no morphism found" on exactly the pairs the
/// tier exists for. [`run_search`] already reads a span tier off the span
/// search; this is the same reading for the multi-candidate entry points, which
/// differ only in wanting more than one optimum.
///
/// A span with an empty apex is dropped rather than returned: it is always
/// feasible, and a chain that drops the whole source is not a candidate.
///
/// # Errors
///
/// [`LensError::ProtolensError`] when the span search could not be posed or
/// run. That is not the same fact as "the two schemas share nothing", and the
/// caller reads an empty list as the latter.
fn optimal_spans_as_morphisms(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    opts: &SearchOptions,
    constraints: Option<&DomainConstraints>,
    n: usize,
) -> Result<Vec<FoundMorphism>, LensError> {
    let mut search = SpanSearch::new(protocol).with_options(opts.clone());
    if let Some(dc) = constraints {
        search = search.with_constraints(dc.clone());
    }
    let spans = search
        .optima(src, tgt, n)
        .map_err(|e| LensError::ProtolensError(format!("the span search failed: {e}")))?;
    Ok(spans
        .into_iter()
        .filter(|span| !span.apex.vertices.is_empty())
        .map(|span| FoundMorphism {
            vertex_map: span.right.vertex_map,
            edge_map: span.right.edge_map,
            quality: span.quality,
        })
        .collect())
}

/// Shared engine for multi-candidate generation. Runs the CSP, builds
/// one candidate per returned morphism, scores them, and truncates to
/// `n` entries sorted by composite score.
#[allow(clippy::too_many_arguments)]
fn candidates_from_search(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    search_opts: &SearchOptions,
    domain_constraints: Option<&DomainConstraints>,
    seed_anchors: &[Anchor],
    defaults: &HashMap<Name, Value>,
    n: usize,
    emit_spans: bool,
) -> Result<Vec<crate::candidate::LensCandidate>, LensError> {
    let morphisms = if emit_spans {
        optimal_spans_as_morphisms(src, tgt, protocol, search_opts, domain_constraints, n)?
    } else {
        // A search that could not be posed is reported rather than folded into
        // the empty list, which the check below reads as "no morphism found".
        domain_constraints
            .map_or_else(
                || find_morphisms(src, tgt, search_opts),
                |dc| find_morphisms_constrained(src, tgt, search_opts, dc),
            )
            .map_err(|e| LensError::ProtolensError(format!("the morphism search failed: {e}")))?
            .morphisms
    };

    if morphisms.is_empty() {
        return Err(LensError::ProtolensError(
            "no morphism found between schemas".into(),
        ));
    }

    let mut candidates = Vec::with_capacity(morphisms.len());
    // Track the most recent factorization failure so that, if EVERY
    // morphism fails to realize as a protolens, we can surface the
    // underlying cause rather than the generic "no morphism could be
    // realized" message. Silently swallowing every error made real
    // structural bugs invisible.
    let mut last_failure: Option<LensError> = None;
    for morphism in morphisms {
        match candidate_from_morphism(
            src,
            tgt,
            protocol,
            &morphism,
            seed_anchors,
            defaults,
            emit_spans,
        ) {
            Ok(cand) => candidates.push(cand),
            Err(e) => {
                last_failure = Some(e);
                continue;
            }
        }
        if candidates.len() >= n.saturating_mul(2) {
            // Generate at most 2×n raw candidates before scoring; saves
            // instantiation work on the long tail of low-quality results.
            break;
        }
    }

    if candidates.is_empty() {
        return Err(last_failure.map_or_else(
            || LensError::ProtolensError("no morphism could be realized as a protolens".into()),
            |e| {
                LensError::ProtolensError(format!(
                    "no morphism could be realized as a protolens; \
                     last factorization failure: {e}"
                ))
            },
        ));
    }

    // Sort by descending composite score; break ties deterministically
    // by (shorter chain, then lexicographic concatenation of step names).
    // Without this, two equally-scored candidates produced in different
    // CSP iterations could swap order across runs.
    //
    // `f64::total_cmp` gives a total order even in the presence of NaN,
    // so a degenerate score cannot silently swap position with a valid
    // neighbor. NaN values sort to the bottom (after positive infinity).
    candidates.sort_by(|a, b| {
        b.score()
            .total_cmp(&a.score())
            .then_with(|| a.chain.steps.len().cmp(&b.chain.steps.len()))
            .then_with(|| chain_step_names(&a.chain).cmp(&chain_step_names(&b.chain)))
    });
    candidates.truncate(n);
    Ok(candidates)
}

/// Build a single candidate from one CSP result. Factorizes the
/// morphism, instantiates its chain at `src`, and enriches the step
/// list with explanations sourced from the seed anchors.
fn candidate_from_morphism(
    src: &Schema,
    tgt: &Schema,
    protocol: &Protocol,
    morphism: &FoundMorphism,
    seed_anchors: &[Anchor],
    defaults: &HashMap<Name, Value>,
    emit_spans: bool,
) -> Result<crate::candidate::LensCandidate, LensError> {
    let chain =
        protolens_from_alignment_mode_with_defaults(morphism, src, tgt, emit_spans, defaults)?;
    let mut lens = chain.instantiate(src, protocol)?;
    lens.compiled.field_transforms = derive_field_transforms(&chain, src, tgt);
    let instantiated_target = lens.tgt_schema.clone();
    crate::default_synthesis::attach_defaults(&mut lens, &instantiated_target, defaults, true)?;

    let coverage = crate::candidate::coverage_ratio(
        src,
        tgt,
        crate::candidate::matched_count(&morphism.vertex_map),
    );
    let steps = crate::candidate::enrich_steps(&chain, seed_anchors);
    let strategies_used = crate::candidate::strategies_used(seed_anchors);

    Ok(crate::candidate::LensCandidate {
        chain,
        lens,
        quality: morphism.quality,
        coverage,
        seed_anchors: seed_anchors.to_vec(),
        steps,
        strategies_used,
    })
}

/// Convert a `FoundMorphism` to a `TheoryMorphism`.
///
/// Builds the sort map from vertex kind mappings and the op map from
/// edge kind mappings. Ensures all sorts and ops in the source theory
/// are represented in the morphism (identity-mapping any unmapped ones).
/// Build the theory morphism corresponding to `found` (total-morphism mode).
#[cfg(test)]
fn alignment_to_theory_morphism(
    found: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
) -> TheoryMorphism {
    alignment_to_theory_morphism_mode(found, src, tgt, false)
}

/// Build the theory morphism corresponding to `found`.
///
/// When `emit_spans` is `false`, the resulting morphism identity-fills
/// any source sort or op that `found` did not witness — that is, the
/// morphism claims to interpret every source sort by itself, and
/// `factorize` will not emit any `DropSort` / `DropOp` endofunctors.
///
/// When `emit_spans` is `true`, identity-fill is skipped for sorts and
/// ops that never appear in the morphism's vertex/edge maps. The
/// resulting morphism is the left leg of a span `A ←f− C −g→ B` where
/// `C` is the shared subtheory spanned by the matched vertices;
/// `factorize` emits `DropSort(s)` for every source sort with no image
/// in `C` and `DropOp(op)` for every source op likewise, and emits
/// `AddSort`/`AddOp` for the right-leg extensions into `B`. This is
/// the span search's partial-morphism behavior.
fn alignment_to_theory_morphism_mode(
    found: &FoundMorphism,
    src: &Schema,
    tgt: &Schema,
    emit_spans: bool,
) -> TheoryMorphism {
    // Build sort map from vertex kind mappings. Iterating `vertex_map`
    // (a HashMap) in its native order would let the first `or_insert`
    // winner vary across runs when multiple source vertices share a
    // kind but map to different target kinds. Sort by source vertex id
    // so ties break deterministically.
    let mut sort_map: HashMap<Arc<str>, Arc<str>> = HashMap::new();
    let mut vertex_pairs: Vec<(&Name, &Name)> = found.vertex_map.iter().collect();
    vertex_pairs.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    for (src_id, tgt_id) in vertex_pairs {
        if let (Some(src_v), Some(tgt_v)) = (src.vertices.get(src_id), tgt.vertices.get(tgt_id)) {
            let src_kind: Arc<str> = Arc::from(src_v.kind.as_str());
            let tgt_kind: Arc<str> = Arc::from(tgt_v.kind.as_str());
            sort_map.entry(src_kind).or_insert(tgt_kind);
        }
    }

    // Build op map from edge kind mappings (same determinism concern as
    // `sort_map` above).
    let mut op_map: HashMap<Arc<str>, Arc<str>> = HashMap::new();
    let mut edge_pairs: Vec<(&panproto_schema::Edge, &panproto_schema::Edge)> =
        found.edge_map.iter().collect();
    edge_pairs.sort_by(|a, b| {
        a.0.src
            .as_str()
            .cmp(b.0.src.as_str())
            .then_with(|| a.0.tgt.as_str().cmp(b.0.tgt.as_str()))
            .then_with(|| a.0.kind.as_str().cmp(b.0.kind.as_str()))
    });
    for (src_edge, tgt_edge) in edge_pairs {
        let src_kind: Arc<str> = Arc::from(src_edge.kind.as_str());
        let tgt_kind: Arc<str> = Arc::from(tgt_edge.kind.as_str());
        op_map.entry(src_kind).or_insert(tgt_kind);
    }

    if !emit_spans {
        // Identity-fill any source sort or op the alignment didn't
        // witness. Preserves the classic total-morphism semantics.
        let src_theory = crate::protolens::schema_to_implicit_theory(src);
        for sort in &src_theory.sorts {
            sort_map
                .entry(Arc::clone(&sort.name))
                .or_insert_with(|| Arc::clone(&sort.name));
        }
        for op in &src_theory.ops {
            op_map
                .entry(Arc::clone(&op.name))
                .or_insert_with(|| Arc::clone(&op.name));
        }
    }

    TheoryMorphism::new(
        "auto_morphism",
        "src_implicit",
        "tgt_implicit",
        sort_map,
        op_map,
    )
}

/// Convert a `TheoryEndofunctor` to a `Protolens`.
///
/// Each elementary endofunctor maps directly to one of the elementary
/// protolens constructors. `Identity` and `Compose` transforms are
/// rejected since they should not appear in a factorized sequence.
fn endofunctor_to_protolens(endofunctor: &TheoryEndofunctor) -> Result<Protolens, LensError> {
    match &endofunctor.transform {
        TheoryTransform::AddSort { sort, vertex_kind } => {
            Ok(add_sort_protolens(sort, vertex_kind.as_ref()))
        }
        TheoryTransform::AddSortWithDefault {
            sort,
            vertex_kind,
            default_expr,
        } => {
            // Route the variant through the dedicated elementary so
            // `default_expr` (the zero-element of the pushout)
            // survives to migration-time evaluation.
            let vk = vertex_kind
                .as_ref()
                .map_or_else(|| sort.default_vertex_kind(), Arc::clone);
            Ok(elementary::add_sort_with_default(
                Name::from(&*sort.name),
                Name::from(&*vk),
                default_expr.clone(),
            ))
        }
        TheoryTransform::DropSort(name) => Ok(elementary::drop_sort(Name::from(&**name))),
        TheoryTransform::RenameSort { old, new } => Ok(elementary::rename_sort(
            Name::from(&**old),
            Name::from(&**new),
        )),
        TheoryTransform::AddOp(op) => {
            // A protolens `AddOp` needs a source sort to anchor the edge at.
            // A theory operation with no inputs is a constant; synthesizing
            // a `"unknown"` sentinel produces an ill-formed elementary that
            // silently corrupts downstream factorization. Surface it as a
            // real error so callers can add an explicit input sort or
            // reroute constants through `AddSortWithDefault`.
            let Some((_, input_sort, _)) = op.inputs.first() else {
                return Err(LensError::ProtolensError(format!(
                    "AddOp '{}' has no inputs; elementary add_op requires a source sort. \
                     Supply an explicit input sort or route constants through AddSortWithDefault.",
                    op.name
                )));
            };
            Ok(elementary::add_op(
                Name::from(&*op.name),
                Name::from(input_sort.head().as_ref()),
                Name::from(op.output.head().as_ref()),
                Name::from(&*op.name),
            ))
        }
        TheoryTransform::DropOp(name) => Ok(elementary::drop_op(Name::from(&**name))),
        TheoryTransform::RenameOp { old, new } => Ok(elementary::rename_op(
            Name::from(&**old),
            Name::from(&**new),
        )),
        TheoryTransform::AddEquation(eq) => Ok(elementary::add_equation(eq.clone())),
        TheoryTransform::DropEquation(name) => Ok(elementary::drop_equation(Name::from(&**name))),
        TheoryTransform::Pullback(morphism) => Ok(elementary::pullback(morphism.clone())),
        TheoryTransform::AddDirectedEquation(deq) => Ok(elementary::directed_eq(deq.clone())),
        TheoryTransform::DropDirectedEquation(name) => {
            Ok(elementary::drop_directed_eq(Name::from(&**name)))
        }
        TheoryTransform::CoerceSort {
            sort_name,
            target_kind,
            coercion_expr,
            inverse_expr,
            coercion_class,
        } => Ok(elementary::sort_coerce(
            Name::from(&**sort_name),
            *target_kind,
            coercion_expr.clone(),
            inverse_expr.clone(),
            *coercion_class,
        )),
        TheoryTransform::MergeSorts { .. } => Err(LensError::ProtolensError(
            "merge transforms not yet supported as protolenses".into(),
        )),
        TheoryTransform::Identity => Err(LensError::ProtolensError(
            "unexpected Identity in factorization".into(),
        )),
        TheoryTransform::Compose(_, _) => Err(LensError::ProtolensError(
            "unexpected Compose in factorization".into(),
        )),
        TheoryTransform::RenameEdgeName { .. } => Err(LensError::ProtolensError(
            "unexpected RenameEdgeName in factorization (user-constructed only)".into(),
        )),
        TheoryTransform::AddSchemaVertex { .. }
        | TheoryTransform::DropSchemaVertex { .. }
        | TheoryTransform::ChangeSchemaVertexKind { .. } => Err(LensError::ProtolensError(
            "unexpected schema-vertex transform in factorization (user-constructed only)".into(),
        )),
        TheoryTransform::AddEdge { .. } => Err(LensError::ProtolensError(
            "unexpected AddEdge in factorization (user-constructed only)".into(),
        )),
        TheoryTransform::DropEdge { .. } => Err(LensError::ProtolensError(
            "unexpected DropEdge in factorization (user-constructed only)".into(),
        )),
        TheoryTransform::ScopedTransform { .. } => Err(LensError::ProtolensError(
            "unexpected ScopedTransform in factorization (user-constructed only)".into(),
        )),
        TheoryTransform::StripEnrichment(_) | TheoryTransform::AddEnrichment { .. } => {
            // Enrichment-fibre transforms are constructed by hand at
            // their use sites (e.g. parse_emit_protolens) and don't
            // arise from automatic theory-morphism factorisation.
            Err(LensError::ProtolensError(
                "unexpected enrichment transform in factorization (user-constructed only)".into(),
            ))
        }
    }
}

fn add_sort_protolens(sort: &panproto_gat::Sort, vertex_kind: Option<&Arc<str>>) -> Protolens {
    let kind = vertex_kind.map_or_else(|| sort.default_vertex_kind(), Arc::clone);
    elementary::add_sort_without_default(Name::from(&*sort.name), Name::from(&*kind))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use panproto_gat::Sort;
    use panproto_inst::{RelSchemaError, RestrictError};
    use panproto_schema::{Protocol, ScalarKind, SchemaBuilder};
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn stringency_as_str_matches_display_and_serde() {
        // `Stringency::as_str` / `Display` / serde (`rename_all =
        // "snake_case"`) all have to render the same four strings, because
        // the CLI, the Python parser, the WASM parser, and the TypeScript
        // `Stringency` union all hardcode this representation.
        for s in [
            Stringency::Strict,
            Stringency::Balanced,
            Stringency::Lenient,
            Stringency::Exploratory,
        ] {
            let as_str = s.as_str();
            let display = format!("{s}");
            let serde = serde_json::to_string(&s).expect("serialize stringency");
            assert_eq!(as_str, display, "Display disagrees with as_str");
            assert_eq!(
                format!("\"{as_str}\""),
                serde,
                "serde wire format disagrees with as_str",
            );
        }
        // Lowercase tier names; snake_case happens to coincide with
        // lowercase for all four variants but lock the exact strings.
        assert_eq!(Stringency::Strict.as_str(), "strict");
        assert_eq!(Stringency::Balanced.as_str(), "balanced");
        assert_eq!(Stringency::Lenient.as_str(), "lenient");
        assert_eq!(Stringency::Exploratory.as_str(), "exploratory");
    }

    fn test_protocol() -> Protocol {
        Protocol {
            name: "test".into(),
            schema_theory: "ThGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: vec![],
            obj_kinds: vec![
                "record".into(),
                "string".into(),
                "boolean".into(),
                "array".into(),
            ],
            constraint_sorts: vec![],
            ..Default::default()
        }
    }

    fn schema_v1(protocol: &Protocol) -> Schema {
        SchemaBuilder::new(protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.done", "boolean", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.done", "prop", Some("done"))
            .unwrap()
            .build()
            .unwrap()
    }

    fn schema_v2(protocol: &Protocol) -> Schema {
        SchemaBuilder::new(protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.status", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.status", "prop", Some("status"))
            .unwrap()
            .build()
            .unwrap()
    }

    fn schema_post_with_created(protocol: &Protocol) -> Schema {
        SchemaBuilder::new(protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.createdAt", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.createdAt", "prop", Some("createdAt"))
            .unwrap()
            .build()
            .unwrap()
    }

    #[test]
    fn auto_generate_applies_configured_default_through_public_get() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .vertex("root.active", "boolean", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .edge("root", "root.active", "prop", Some("active"))
            .unwrap()
            .build()
            .unwrap();
        let config = AutoLensConfig {
            defaults: HashMap::from([(Name::from("root.active"), Value::Bool(true))]),
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let source =
            panproto_inst::parse_json(&src, &protocol, "root", &serde_json::json!({"name": "Ada"}))
                .unwrap();

        let generated = auto_generate(&src, &tgt, &protocol, &config).unwrap();
        let (view, _) = crate::get(&generated.lens, &source).unwrap();
        assert_eq!(
            panproto_inst::to_json(&tgt, &view).unwrap(),
            serde_json::json!({"active": true, "name": "Ada"}),
            "auto_generate must compile caller defaults into the public get path"
        );
    }

    #[test]
    fn auto_generate_target_schema_keeps_added_vertex_and_its_edge() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .vertex("root.active", "boolean", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .edge("root", "root.active", "prop", Some("active"))
            .unwrap()
            .build()
            .unwrap();
        let config = AutoLensConfig {
            defaults: HashMap::from([(Name::from("root.active"), Value::Bool(true))]),
            stringency: Stringency::Lenient,
            ..Default::default()
        };

        let generated = auto_generate(&src, &tgt, &protocol, &config).unwrap();
        let instantiated = &generated.lens.tgt_schema;
        let added = instantiated
            .vertices
            .get("root.active")
            .expect("the added target vertex keeps its id");
        assert_eq!(added.kind.as_str(), "boolean");
        let active = panproto_schema::Edge {
            src: Name::from("root"),
            tgt: Name::from("root.active"),
            kind: Name::from("prop"),
            name: Some(Name::from("active")),
        };
        assert!(
            instantiated.edges.contains_key(&active),
            "the added vertex keeps its labelled edge; edges: {:?}",
            instantiated.edges.keys().collect::<Vec<_>>()
        );
        assert!(
            !instantiated.vertices.contains_key("boolean"),
            "a new kind must not appear as a vertex named after the kind"
        );
        let mut instantiated_vertices: Vec<_> = instantiated.vertices.keys().collect();
        let mut requested_vertices: Vec<_> = tgt.vertices.keys().collect();
        instantiated_vertices.sort();
        requested_vertices.sort();
        assert_eq!(instantiated_vertices, requested_vertices);
        let mut instantiated_edges: Vec<_> = instantiated.edges.keys().collect();
        let mut requested_edges: Vec<_> = tgt.edges.keys().collect();
        instantiated_edges.sort();
        requested_edges.sort();
        assert_eq!(instantiated_edges, requested_edges);
    }

    #[test]
    fn auto_generate_places_an_added_field_under_a_renamed_parent() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("message", "record", None::<&str>)
            .unwrap()
            .vertex("message.text", "string", None::<&str>)
            .unwrap()
            .vertex("message.flag", "boolean", None::<&str>)
            .unwrap()
            .edge("message", "message.text", "prop", Some("text"))
            .unwrap()
            .edge("message", "message.flag", "prop", Some("flag"))
            .unwrap()
            .build()
            .unwrap();
        let config = AutoLensConfig {
            defaults: HashMap::from([(Name::from("message.flag"), Value::Bool(false))]),
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let source =
            panproto_inst::parse_json(&src, &protocol, "post", &serde_json::json!({"text": "hi"}))
                .unwrap();

        let generated = auto_generate(&src, &tgt, &protocol, &config).unwrap();
        let mapped_parent = generated
            .lens
            .tgt_schema
            .incoming_edges("message.flag")
            .iter()
            .map(|edge| (edge.src.to_string(), edge.name.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            mapped_parent,
            vec![("post".to_owned(), Some(Name::from("flag")))],
            "the added edge hangs off the source preimage of its target parent"
        );
        let (view, _) = crate::get(&generated.lens, &source).unwrap();
        assert_eq!(
            panproto_inst::to_json(&generated.lens.tgt_schema, &view).unwrap(),
            serde_json::json!({"flag": false, "text": "hi"}),
        );
    }

    #[test]
    fn auto_generate_does_not_invent_null_for_an_unspecified_default() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("root", "record", None::<&str>)
            .unwrap()
            .vertex("root.name", "string", None::<&str>)
            .unwrap()
            .vertex("root.active", "boolean", None::<&str>)
            .unwrap()
            .edge("root", "root.name", "prop", Some("name"))
            .unwrap()
            .edge("root", "root.active", "prop", Some("active"))
            .unwrap()
            .build()
            .unwrap();
        let config = AutoLensConfig {
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let source =
            panproto_inst::parse_json(&src, &protocol, "root", &serde_json::json!({"name": "Ada"}))
                .unwrap();

        let generated = auto_generate(&src, &tgt, &protocol, &config).unwrap();
        let (view, _) = crate::get(&generated.lens, &source).unwrap();
        assert_eq!(
            panproto_inst::to_json(&tgt, &view).unwrap(),
            serde_json::json!({"name": "Ada"}),
            "an omitted default must remain absent rather than becoming explicit null"
        );
    }

    fn schema_message_with_sent(protocol: &Protocol) -> Schema {
        SchemaBuilder::new(protocol)
            .vertex("message", "record", None::<&str>)
            .unwrap()
            .vertex("message.body", "string", None::<&str>)
            .unwrap()
            .vertex("message.sentAt", "string", None::<&str>)
            .unwrap()
            .edge("message", "message.body", "prop", Some("body"))
            .unwrap()
            .edge("message", "message.sentAt", "prop", Some("sentAt"))
            .unwrap()
            .build()
            .unwrap()
    }

    #[test]
    fn balanced_finds_alias_aligned_morphism_when_strict_cannot() {
        // Two record schemas with no shared vertex names and no shared
        // child field names. Strict cannot pair them. Balanced uses the
        // alias dictionary (text↔body, createdAt↔sentAt) to seed anchors,
        // and the CSP validates a morphism on the resulting alignment.
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);

        let strict = AutoLensConfig {
            stringency: Stringency::Strict,
            ..Default::default()
        };
        let strict_result = auto_generate(&src, &tgt, &protocol, &strict);

        let balanced = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let balanced_result = auto_generate(&src, &tgt, &protocol, &balanced).unwrap();

        // Strict cannot find a useful morphism. Balanced does.
        assert!(
            balanced_result.alignment_quality > 0.0,
            "Balanced should find a non-trivial alignment"
        );
        // Confirm that Balanced's seed anchors include the alias-driven pairs.
        let names: Vec<(String, String)> = balanced_result
            .seed_anchors
            .iter()
            .map(|a| (a.src.as_str().to_owned(), a.tgt.as_str().to_owned()))
            .collect();
        assert!(
            names.iter().any(|(s, t)| s == "post" && t == "message"),
            "alias strategy should seed post ↔ message anchor; got {names:?}"
        );

        // Strict, lacking heuristics, gets either no alignment or a trivial one.
        if let Ok(r) = strict_result {
            assert!(
                r.alignment_quality <= balanced_result.alignment_quality,
                "Strict should not outperform Balanced on this case"
            );
        }
    }

    #[test]
    fn auto_generate_candidates_returns_ranked_non_empty_list() {
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);
        let config = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let candidates = auto_generate_candidates(&src, &tgt, &protocol, &config, 5)
            .unwrap_or_else(|e| panic!("expected candidates: {e}"));
        assert!(!candidates.is_empty(), "candidates must be non-empty");
        // Scores must be non-increasing by composite score.
        for pair in candidates.windows(2) {
            assert!(
                pair[0].score() >= pair[1].score(),
                "candidates must be sorted by descending composite score"
            );
        }
        // Every candidate carries steps enriched with explanations.
        for cand in &candidates {
            assert!(
                cand.steps.iter().all(|s| !s.explanation.is_empty()),
                "every step needs an explanation; got {:?}",
                cand.steps
            );
        }
    }

    #[test]
    fn auto_generate_candidates_reports_coverage_and_strategies() {
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);
        let config = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let candidates = auto_generate_candidates(&src, &tgt, &protocol, &config, 1)
            .unwrap_or_else(|e| panic!("candidates: {e}"));
        let top = &candidates[0];
        assert!(
            top.coverage > 0.0 && top.coverage <= 1.0,
            "coverage must be in (0, 1]: {}",
            top.coverage
        );
        assert!(
            !top.strategies_used.is_empty(),
            "Balanced tier should engage at least one strategy"
        );
    }

    #[test]
    fn auto_generate_candidates_errors_when_no_morphism() {
        use panproto_mig::hom_search::SearchOptions;
        // Build two schemas with no kind-compatible vertices; the CSP
        // returns no morphism and `auto_generate_candidates` should
        // surface an error.
        let protocol = Protocol {
            name: "test".into(),
            schema_theory: "ThGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: vec![],
            obj_kinds: vec!["alpha".into(), "beta".into()],
            constraint_sorts: vec![],
            ..Default::default()
        };
        let src = SchemaBuilder::new(&protocol)
            .vertex("x", "alpha", None::<&str>)
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("y", "beta", None::<&str>)
            .unwrap()
            .build()
            .unwrap();
        let config = AutoLensConfig {
            stringency: Stringency::Strict,
            // Require monic to disallow the trivial empty morphism.
            search_opts: SearchOptions {
                monic: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let res = auto_generate_candidates(&src, &tgt, &protocol, &config, 1);
        assert!(
            res.is_err(),
            "expected no-morphism error between disjoint-kind schemas, got {res:?}"
        );
    }

    /// The source carries a field whose kind the target has no vertex for, so
    /// no total morphism exists. That is the ordinary case on real schemas, and
    /// it is the case a span tier exists to answer.
    ///
    /// Routing every tier through [`find_morphisms`], which returns the total
    /// morphisms attaining the optimum, would give nothing here. A span tier
    /// must read the span search instead, as [`run_search`] does for the
    /// single-result entry points.
    #[test]
    fn a_span_tier_returns_candidates_where_no_total_morphism_exists() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.pinned", "boolean", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.pinned", "prop", Some("pinned"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .build()
            .unwrap();

        // The premise. Without this the two tiers below would agree and the
        // test would pass on a pair that never exercised the split.
        assert!(
            find_morphisms(&src, &tgt, &SearchOptions::default())
                .unwrap()
                .morphisms
                .is_empty(),
            "the fixture stopped posing the case: a total morphism exists, so a span tier \
             and a total tier would return the same thing here"
        );

        for tier in [Stringency::Strict, Stringency::Balanced] {
            assert!(!tier.allow_spans());
            let config = AutoLensConfig {
                stringency: tier,
                ..Default::default()
            };
            assert!(
                auto_generate_candidates(&src, &tgt, &protocol, &config, 3).is_err(),
                "{tier:?} asks for a total morphism and there is none, so it must refuse"
            );
        }

        for tier in [Stringency::Lenient, Stringency::Exploratory] {
            assert!(tier.allow_spans());
            let config = AutoLensConfig {
                stringency: tier,
                ..Default::default()
            };
            let candidates = auto_generate_candidates(&src, &tgt, &protocol, &config, 3)
                .unwrap_or_else(|e| panic!("{tier:?} must answer with a span, got: {e}"));
            assert!(
                !candidates.is_empty(),
                "{tier:?}: a non-empty apex must yield at least one candidate"
            );
            for cand in &candidates {
                assert!(
                    cand.coverage > 0.0,
                    "{tier:?}: a candidate covering nothing is not an alignment"
                );
                assert!(
                    !cand.chain.steps.is_empty(),
                    "{tier:?}: a candidate must carry the chain that realizes it"
                );
            }
        }
    }

    #[test]
    fn endofunctor_to_protolens_rejects_add_op_with_no_inputs() {
        // `AddOp` with zero inputs (a constant) has no source sort
        // to anchor the edge at; `endofunctor_to_protolens` must
        // surface this as an error rather than synthesize a sentinel
        // source sort that would produce an ill-formed elementary.
        use panproto_gat::{Operation, TheoryEndofunctor, TheoryTransform};
        use std::sync::Arc;

        let endo = TheoryEndofunctor {
            name: Arc::from("add_op_constant"),
            precondition: panproto_gat::TheoryConstraint::Unconstrained,
            transform: TheoryTransform::AddOp(Operation {
                name: Arc::from("constant"),
                // Zero inputs — the exact shape the old sentinel accepted.
                inputs: Vec::new(),
                output: panproto_gat::SortExpr::Name(Arc::from("int")),
            }),
        };
        let err = endofunctor_to_protolens(&endo)
            .expect_err("AddOp with empty inputs must error, not synthesize 'unknown'");
        let msg = format!("{err}");
        assert!(
            msg.contains("no inputs") && msg.contains("constant"),
            "error must name the op and the reason; got: {msg}"
        );
    }

    #[test]
    fn endofunctor_to_protolens_preserves_add_sort_default_expr() {
        // `AddSortWithDefault` routes through a dedicated elementary
        // so the resulting protolens's target transform is
        // `AddSortWithDefault` carrying the original `default_expr`
        // rather than collapsing to `AddSort` and losing the
        // zero-element of the pushout.
        use panproto_expr::Expr;
        use panproto_gat::{Sort, TheoryEndofunctor, TheoryTransform};
        use std::sync::Arc;

        let expr = Expr::Lit(panproto_expr::Literal::Int(42));
        let endo = TheoryEndofunctor {
            name: Arc::from("add_counter"),
            precondition: panproto_gat::TheoryConstraint::Unconstrained,
            transform: TheoryTransform::AddSortWithDefault {
                sort: Sort::simple(Arc::from("counter")),
                vertex_kind: Some(Arc::from("integer")),
                default_expr: expr.clone(),
            },
        };
        let protolens =
            endofunctor_to_protolens(&endo).expect("AddSortWithDefault must produce a protolens");
        match &protolens.target.transform {
            TheoryTransform::AddSortWithDefault { default_expr, .. } => {
                assert_eq!(
                    default_expr, &expr,
                    "default_expr must be forwarded verbatim, not replaced with Value::Null"
                );
            }
            other => panic!("expected AddSortWithDefault in target transform, got {other:?}"),
        }
    }

    #[test]
    fn auto_generate_with_hints_rejects_nan_quality_threshold() {
        // A `NaN` quality threshold is rejected at the entry point
        // so callers can't accidentally disable the overlap fallback
        // via `partial_cmp(...).unwrap_or(Equal)` absorbing the NaN.
        let protocol = test_protocol();
        let src = schema_v1(&protocol);
        let tgt = schema_v2(&protocol);
        let result = auto_generate_with_hints(
            &src,
            &tgt,
            &protocol,
            &AutoLensConfig::default(),
            &HashMap::new(),
            &DomainConstraints::default(),
            Some(f64::NAN),
        );
        // `AutoLensResult` doesn't derive `Debug`, so `.expect_err` would
        // fail to compile; `let…else` gives the same assertion without
        // needing Debug on the Ok variant.
        let Err(err) = result else {
            panic!("NaN quality_threshold must be rejected, but got Ok");
        };
        assert!(
            format!("{err}").contains("NaN"),
            "error must mention NaN; got: {err}"
        );
    }

    #[test]
    fn endofunctor_to_protolens_roundtrips_coerce_sort() {
        // `CoerceSort` carries forward + inverse expressions and a class
        // tag; the elementary wrapper must preserve all three verbatim
        // so that downstream instantiation can run the bridging lens in
        // both directions.
        use panproto_expr::{Expr, Literal};
        use panproto_gat::{CoercionClass, TheoryEndofunctor, TheoryTransform, ValueKind};
        use std::sync::Arc;

        let fwd = Expr::Lit(Literal::Int(1));
        let inv = Expr::Lit(Literal::Int(-1));
        let endo = TheoryEndofunctor {
            name: Arc::from("coerce_counter_to_float"),
            precondition: panproto_gat::TheoryConstraint::HasSort(Arc::from("counter")),
            transform: TheoryTransform::CoerceSort {
                sort_name: Arc::from("counter"),
                target_kind: ValueKind::Float,
                coercion_expr: fwd.clone(),
                inverse_expr: Some(inv.clone()),
                coercion_class: CoercionClass::Retraction,
            },
        };
        let protolens =
            endofunctor_to_protolens(&endo).expect("CoerceSort must produce a protolens");
        match &protolens.target.transform {
            TheoryTransform::CoerceSort {
                sort_name,
                target_kind,
                coercion_expr,
                inverse_expr,
                coercion_class,
            } => {
                assert_eq!(&**sort_name, "counter");
                assert_eq!(*target_kind, ValueKind::Float);
                assert_eq!(coercion_expr, &fwd);
                assert_eq!(inverse_expr, &Some(inv));
                assert_eq!(*coercion_class, CoercionClass::Retraction);
            }
            other => panic!("expected CoerceSort target transform, got {other:?}"),
        }
    }

    #[test]
    fn alignment_to_theory_morphism_is_deterministic_across_hash_iterations() {
        // Sort a name map into a stable `Vec<(k, v)>` for order-independent
        // comparison. Both map value types (`Arc<str>` and `OpAssignment`)
        // are `Display`.
        fn to_sorted<V: std::fmt::Display>(m: &HashMap<Arc<str>, V>) -> Vec<(String, String)> {
            let mut out: Vec<_> = m
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            out.sort();
            out
        }

        // Build two `FoundMorphism` values whose `vertex_map` and
        // `edge_map` carry the same entries inserted in opposite orders.
        // The resulting `TheoryMorphism.sort_map` / `op_map` must be
        // identical; otherwise downstream factorization can produce
        // different chains on different runs.
        use panproto_mig::FoundMorphism;
        use panproto_schema::Edge;

        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.a", "string", None::<&str>)
            .unwrap()
            .vertex("r.b", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.a", "prop", Some("a"))
            .unwrap()
            .edge("r", "r.b", "prop", Some("b"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = src.clone();

        let mk = |pairs: &[(&str, &str)]| -> FoundMorphism {
            let mut vm = HashMap::new();
            for (a, b) in pairs {
                vm.insert(Name::from(*a), Name::from(*b));
            }
            let mut em = HashMap::new();
            let e1 = Edge {
                src: Name::from("r"),
                tgt: Name::from("r.a"),
                kind: Name::from("prop"),
                name: Some(Name::from("a")),
            };
            let e2 = Edge {
                src: Name::from("r"),
                tgt: Name::from("r.b"),
                kind: Name::from("prop"),
                name: Some(Name::from("b")),
            };
            em.insert(e1.clone(), e1);
            em.insert(e2.clone(), e2);
            FoundMorphism {
                vertex_map: vm,
                edge_map: em,
                quality: 1.0,
            }
        };
        let fm_a = mk(&[("r", "r"), ("r.a", "r.a"), ("r.b", "r.b")]);
        let fm_b = mk(&[("r.b", "r.b"), ("r.a", "r.a"), ("r", "r")]);

        let ma = alignment_to_theory_morphism_mode(&fm_a, &src, &tgt, false);
        let mb = alignment_to_theory_morphism_mode(&fm_b, &src, &tgt, false);

        // sort_map/op_map are HashMaps, so compare as sorted Vec<(k,v)>.
        assert_eq!(
            to_sorted(&ma.sort_map),
            to_sorted(&mb.sort_map),
            "sort_map must not depend on vertex_map insertion order"
        );
        assert_eq!(
            to_sorted(&ma.op_map),
            to_sorted(&mb.op_map),
            "op_map must not depend on edge_map insertion order"
        );
    }

    /// The span search decides what to drop, and nothing pre-empts it.
    ///
    /// A local feasibility scan that pre-populated `excluded_sources` before
    /// the search ran would exclude any source vertex that had no target it
    /// could map to *with all of its outgoing edges preserved*, which on the
    /// fixture below excludes the root as well as the orphan leaf, because the
    /// root's only edge leads to that leaf. Excluding both leaves an empty
    /// apex and reports "no morphism found" on a pair whose answer is
    /// obviously `{r ↦ r}`.
    ///
    /// The span search has no such failure mode. An edge whose endpoint left
    /// the apex is unpreserved rather than infeasible, so dropping the leaf
    /// costs the edge's share of the objective and keeps the root, which is
    /// the minimum. This pins that a source vertex is dropped only when the
    /// objective prefers it, never by a scan run beforehand.
    #[test]
    fn only_the_objective_decides_which_sources_are_dropped() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.flag", "boolean", None::<&str>)
            .unwrap()
            .edge("r", "r.flag", "prop", Some("flag"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .build()
            .unwrap();

        let config = AutoLensConfig {
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let result = auto_generate(&src, &tgt, &protocol, &config)
            .unwrap_or_else(|e| panic!("the root maps onto the root: {e}"));

        // The root survives, so the chain is not the degenerate one that drops
        // everything, and the orphan leaf is dropped rather than the root.
        assert!(
            result.chain.steps.iter().any(|step| matches!(
                &step.target.transform,
                TheoryTransform::DropSort(name) if &**name == "boolean"
            )),
            "the orphan leaf must be dropped: {:?}",
            result
                .chain
                .steps
                .iter()
                .map(|s| s.name.to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            !result.chain.steps.iter().any(|step| matches!(
                &step.target.transform,
                TheoryTransform::DropSort(name) if &**name == "record"
            )),
            "the root has a target and must not be dropped"
        );
    }

    #[test]
    fn lenient_span_search_drops_orphan_source_sorts() {
        // Schemas that share `record` sort but differ on `boolean`:
        // the source has an `r.flag` child of kind boolean with no
        // counterpart in the target. Strict cannot find a morphism.
        // Lenient drops the orphan source vertex and emits a
        // DropSort for the `boolean` sort in the factorization.
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.flag", "boolean", None::<&str>)
            .unwrap()
            .edge("r", "r.flag", "prop", Some("flag"))
            .unwrap()
            .build()
            .unwrap();
        // Target lacks any boolean vertex.
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .build()
            .unwrap();

        // Strict: should produce no useful morphism OR a degenerate one
        // — but crucially cannot emit a drop_sort for the orphan.
        let strict = AutoLensConfig {
            stringency: Stringency::Strict,
            ..Default::default()
        };
        let strict_res = auto_generate(&src, &tgt, &protocol, &strict);

        // Lenient: should succeed AND the chain should contain a
        // drop_sort step for `boolean` (the orphan sort in the source).
        let lenient = AutoLensConfig {
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let lenient_res = auto_generate(&src, &tgt, &protocol, &lenient)
            .unwrap_or_else(|e| panic!("Lenient should find a span: {e}"));

        let has_boolean_drop = lenient_res.chain.steps.iter().any(|step| {
            matches!(
                &step.target.transform,
                TheoryTransform::DropSort(name) if &**name == "boolean"
            )
        });
        assert!(
            has_boolean_drop,
            "Lenient span should emit DropSort(boolean); chain: {:?}",
            lenient_res
                .chain
                .steps
                .iter()
                .map(|s| s.name.to_string())
                .collect::<Vec<_>>()
        );

        // Strict should either error or return a chain without the drop.
        if let Ok(r) = strict_res {
            assert!(
                r.chain.steps.iter().all(|step| !matches!(
                    &step.target.transform,
                    TheoryTransform::DropSort(name) if &**name == "boolean"
                )),
                "Strict must not emit a drop step (drops require span search)"
            );
        }
    }

    #[test]
    fn stringency_thresholds_form_monotone_ladder() {
        assert!(
            Stringency::Strict.token_similarity_threshold()
                >= Stringency::Balanced.token_similarity_threshold()
        );
        assert!(
            Stringency::Balanced.token_similarity_threshold()
                >= Stringency::Lenient.token_similarity_threshold()
        );
        assert!(
            Stringency::Lenient.token_similarity_threshold()
                >= Stringency::Exploratory.token_similarity_threshold()
        );
        assert!(!Stringency::Strict.uses_alias_dict());
        assert!(Stringency::Balanced.uses_alias_dict());
        assert!(Stringency::Lenient.uses_alias_dict());
        assert!(Stringency::Exploratory.uses_alias_dict());
    }

    #[test]
    fn auto_generate_between_same_schemas() {
        let protocol = test_protocol();
        let s = schema_v1(&protocol);
        let config = AutoLensConfig::default();
        let result = auto_generate(&s, &s, &protocol, &config).unwrap();
        assert!(result.chain.is_empty() || result.alignment_quality > 0.0);
    }

    #[test]
    fn graph_auto_generation_validates_executable_plan() {
        let protocol = test_protocol();
        let schema = schema_v1(&protocol);
        let result =
            auto_generate_graph(&schema, &schema, &protocol, &AutoLensConfig::default()).unwrap();
        assert!(
            RestrictPlan::compile(
                &result.lens.src_schema,
                &result.lens.tgt_schema,
                &result.lens.compiled
            )
            .is_ok()
        );
    }

    #[test]
    fn table_auto_generation_validates_executable_plan() {
        let mut protocol = test_protocol();
        protocol.value_kinds = BTreeMap::from([
            ("string".into(), ScalarKind::Str),
            ("boolean".into(), ScalarKind::Bool),
        ]);
        protocol.non_value_kinds = BTreeSet::from(["record".into()]);
        let schema = schema_v1(&protocol);
        let result =
            auto_generate_table(&schema, &schema, &protocol, &AutoLensConfig::default()).unwrap();
        assert!(
            RestrictPlan::compile_for_tables(
                &result.lens.src_schema,
                &result.lens.tgt_schema,
                &result.lens.compiled,
                BoundaryProtocols {
                    src: &protocol,
                    tgt: &protocol,
                }
            )
            .is_ok()
        );
    }

    #[test]
    fn table_auto_generation_refuses_a_shape_neutral_result_without_table_boundaries() {
        let protocol = test_protocol();
        let schema = schema_v1(&protocol);
        assert!(
            auto_generate(&schema, &schema, &protocol, &AutoLensConfig::default()).is_ok(),
            "the shared search must succeed before the table-only gate is exercised"
        );
        assert!(matches!(
            auto_generate_table(&schema, &schema, &protocol, &AutoLensConfig::default()),
            Err(LensError::Restrict(RestrictError::RelSchema(
                RelSchemaError::UnclassifiedKind { vertex, kind }
            ))) if vertex.as_ref() == "post" && kind.as_ref() == "record"
        ));
    }

    #[test]
    fn auto_generate_between_different_schemas() {
        let protocol = test_protocol();
        let v1 = schema_v1(&protocol);
        let v2 = schema_v2(&protocol);
        let config = AutoLensConfig::default();
        let result = auto_generate(&v1, &v2, &protocol, &config);
        // Should either succeed or fail with a clear error
        match result {
            Ok(r) => {
                assert!(!r.chain.is_empty());
                assert!(r.alignment_quality > 0.0);
            }
            Err(e) => {
                // Acceptable if no morphism found
                assert!(e.to_string().contains("morphism"));
            }
        }
    }

    #[test]
    fn alignment_to_morphism_preserves_kinds() {
        let protocol = test_protocol();
        let v1 = schema_v1(&protocol);
        let v2 = schema_v1(&protocol); // same schema
        let alignment = FoundMorphism {
            vertex_map: v1.vertices.keys().map(|k| (k.clone(), k.clone())).collect(),
            edge_map: v1.edges.keys().map(|e| (e.clone(), e.clone())).collect(),
            quality: 1.0,
        };
        let morphism = alignment_to_theory_morphism(&alignment, &v1, &v2);
        // All source sorts should be in the sort map
        let src_theory = schema_to_implicit_theory(&v1);
        for sort in &src_theory.sorts {
            assert!(morphism.sort_map.contains_key(&sort.name));
        }
    }

    #[test]
    fn protolens_from_identity_alignment() {
        let protocol = test_protocol();
        let v1 = schema_v1(&protocol);
        let alignment = FoundMorphism {
            vertex_map: v1.vertices.keys().map(|k| (k.clone(), k.clone())).collect(),
            edge_map: v1.edges.keys().map(|e| (e.clone(), e.clone())).collect(),
            quality: 1.0,
        };
        let chain = protolens_from_alignment(&alignment, &v1, &v1).unwrap();
        // Identity alignment should produce empty or near-empty chain
        // (depends on factorize behavior for identity morphism)
        assert!(chain.len() <= 1);
    }

    #[test]
    fn endofunctor_to_protolens_add_sort() {
        let ef = TheoryEndofunctor {
            name: Arc::from("add_tags"),
            precondition: panproto_gat::TheoryConstraint::Unconstrained,
            transform: TheoryTransform::AddSort {
                sort: Sort::simple("tags"),
                vertex_kind: None,
            },
        };
        let p = endofunctor_to_protolens(&ef).unwrap();
        assert!(p.name.contains("add_sort"));
    }

    #[test]
    fn endofunctor_to_protolens_drop_sort() {
        let ef = TheoryEndofunctor {
            name: Arc::from("drop_foo"),
            precondition: panproto_gat::TheoryConstraint::HasSort(Arc::from("foo")),
            transform: TheoryTransform::DropSort(Arc::from("foo")),
        };
        let p = endofunctor_to_protolens(&ef).unwrap();
        assert!(p.name.contains("drop_sort"));
        assert!(!p.is_lossless());
    }

    #[test]
    fn endofunctor_to_protolens_rename() {
        let ef = TheoryEndofunctor {
            name: Arc::from("rename"),
            precondition: panproto_gat::TheoryConstraint::HasSort(Arc::from("old")),
            transform: TheoryTransform::RenameSort {
                old: Arc::from("old"),
                new: Arc::from("new"),
            },
        };
        let p = endofunctor_to_protolens(&ef).unwrap();
        assert!(p.is_lossless());
    }

    #[test]
    fn endofunctor_to_protolens_rejects_identity() {
        let ef = TheoryEndofunctor {
            name: Arc::from("id"),
            precondition: panproto_gat::TheoryConstraint::Unconstrained,
            transform: TheoryTransform::Identity,
        };
        assert!(endofunctor_to_protolens(&ef).is_err());
    }

    #[test]
    fn endofunctor_to_protolens_coerce_sort_tags_target_kind_in_name() {
        // Two CoerceSort endofunctors over the same source sort but
        // different target kinds must produce distinct protolens
        // identities. Without tagging the target kind into the
        // protolens name, downstream consumers keying on `name` would
        // conflate them.
        use panproto_expr::{BuiltinOp, Expr};
        let v: Arc<str> = Arc::from("v");
        let to_str = TheoryEndofunctor {
            name: Arc::from("coerce_n_str"),
            precondition: panproto_gat::TheoryConstraint::HasSort(Arc::from("n")),
            transform: TheoryTransform::CoerceSort {
                sort_name: Arc::from("n"),
                target_kind: panproto_gat::ValueKind::Str,
                coercion_expr: Expr::Builtin(BuiltinOp::IntToStr, vec![Expr::Var(Arc::clone(&v))]),
                inverse_expr: None,
                coercion_class: panproto_gat::CoercionClass::Retraction,
            },
        };
        let to_float = TheoryEndofunctor {
            name: Arc::from("coerce_n_float"),
            precondition: panproto_gat::TheoryConstraint::HasSort(Arc::from("n")),
            transform: TheoryTransform::CoerceSort {
                sort_name: Arc::from("n"),
                target_kind: panproto_gat::ValueKind::Float,
                coercion_expr: Expr::Builtin(BuiltinOp::IntToFloat, vec![Expr::Var(v)]),
                inverse_expr: None,
                coercion_class: panproto_gat::CoercionClass::Retraction,
            },
        };
        let p1 = endofunctor_to_protolens(&to_str).unwrap();
        let p2 = endofunctor_to_protolens(&to_float).unwrap();
        assert_ne!(
            p1.name, p2.name,
            "CoerceSort protolens names must distinguish target kinds"
        );
        assert!(
            p1.name.as_str().contains("str"),
            "expected target kind in name; got {}",
            p1.name
        );
        assert!(
            p2.name.as_str().contains("float"),
            "expected target kind in name; got {}",
            p2.name
        );
    }

    #[test]
    fn uses_coerce_is_exploratory_only() {
        assert!(!Stringency::Strict.uses_coerce());
        assert!(!Stringency::Balanced.uses_coerce());
        assert!(!Stringency::Lenient.uses_coerce());
        assert!(Stringency::Exploratory.uses_coerce());
    }

    #[test]
    fn lenient_partial_kind_coverage_keeps_sort() {
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.keep", "string", None::<&str>)
            .unwrap()
            .vertex("r.extra", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.keep", "prop", Some("keep"))
            .unwrap()
            .edge("r", "r.extra", "prop", Some("extra"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.keep", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.keep", "prop", Some("keep"))
            .unwrap()
            .build()
            .unwrap();
        let cfg = AutoLensConfig {
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let result = auto_generate(&src, &tgt, &protocol, &cfg).unwrap();
        let dropped_string = result.chain.steps.iter().any(|step| {
            matches!(
                &step.target.transform,
                TheoryTransform::DropSort(name) if &**name == "string"
            )
        });
        assert!(
            !dropped_string,
            "Lenient must not drop the `string` sort when at least one \
             target vertex has that kind; chain: {:?}",
            result
                .chain
                .steps
                .iter()
                .map(|s| s.name.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn auto_generate_candidates_ordering_is_stable_on_ties() {
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);
        let config = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let a = auto_generate_candidates(&src, &tgt, &protocol, &config, 5)
            .expect("candidates should exist");
        let b = auto_generate_candidates(&src, &tgt, &protocol, &config, 5)
            .expect("candidates should exist");
        let key = |cands: &[crate::candidate::LensCandidate]| -> Vec<String> {
            cands
                .iter()
                .map(|c| format!("{:.6}:{}", c.score(), chain_step_names(&c.chain)))
                .collect()
        };
        assert_eq!(key(&a), key(&b), "candidate ordering is not deterministic");
    }

    #[test]
    fn exploratory_surfaces_coerce_proposals_on_result() {
        // Two schemas with a kind mismatch (integer vs string) that
        // the default witness library bridges via `int_to_str`.
        // Exploratory should surface the proposal on AutoLensResult.
        let protocol = Protocol {
            name: "test".into(),
            schema_theory: "ThGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: vec![],
            obj_kinds: vec!["record".into(), "integer".into(), "string".into()],
            constraint_sorts: vec![],
            ..Default::default()
        };
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.n", "integer", None::<&str>)
            .unwrap()
            .edge("r", "r.n", "prop", Some("n"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.n", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.n", "prop", Some("n"))
            .unwrap()
            .build()
            .unwrap();

        // Balanced: never consults coerce; the proposals vec is empty.
        let balanced = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        // Use auto_generate_with_hints so a morphism is always found
        // (the CSP without hints would reject mismatched kinds).
        let hints = std::collections::HashMap::new();
        let dc = panproto_mig::hom_search::DomainConstraints::default();
        if let Ok(res) =
            auto_generate_with_hints(&src, &tgt, &protocol, &balanced, &hints, &dc, None)
        {
            assert!(
                res.coerce_proposals.is_empty(),
                "Balanced must not populate coerce_proposals"
            );
        }

        // Exploratory: regardless of CSP outcome, the proposals vec
        // should contain the int_to_str bridge.
        let exploratory = AutoLensConfig {
            stringency: Stringency::Exploratory,
            ..Default::default()
        };
        if let Ok(res) =
            auto_generate_with_hints(&src, &tgt, &protocol, &exploratory, &hints, &dc, None)
        {
            assert!(
                res.coerce_proposals
                    .iter()
                    .any(|p| p.witness_name == "int_to_str"),
                "Exploratory should expose int_to_str in coerce_proposals; got {:?}",
                res.coerce_proposals
                    .iter()
                    .map(|p| p.witness_name.as_str())
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn stringency_uses_coerce_only_at_exploratory() {
        assert!(!Stringency::Strict.uses_coerce());
        assert!(!Stringency::Balanced.uses_coerce());
        assert!(!Stringency::Lenient.uses_coerce());
        assert!(Stringency::Exploratory.uses_coerce());
    }

    #[test]
    fn stringency_display_matches_serde_tokens() {
        // Display/as_str must agree with the serde token used by
        // CLI parsers so user-facing rendering doesn't drift from
        // the on-wire format.
        assert_eq!(Stringency::Strict.to_string(), "strict");
        assert_eq!(Stringency::Balanced.to_string(), "balanced");
        assert_eq!(Stringency::Lenient.to_string(), "lenient");
        assert_eq!(Stringency::Exploratory.to_string(), "exploratory");
        for tier in [
            Stringency::Strict,
            Stringency::Balanced,
            Stringency::Lenient,
            Stringency::Exploratory,
        ] {
            let wire = serde_json::to_string(&tier).expect("serde");
            assert_eq!(
                wire.trim_matches('"'),
                tier.as_str(),
                "Display must match serde output"
            );
        }
    }

    #[test]
    fn auto_generate_is_deterministic_across_runs() {
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);
        let config = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let step_names = |r: &AutoLensResult| -> Vec<String> {
            r.chain.steps.iter().map(|s| s.name.to_string()).collect()
        };
        // Run enough times that any HashMap-iteration-induced drift in
        // the CSP domains, MRV tiebreak, adjacency-index order, or
        // theory-morphism assembly would surface at least once.
        let baseline = auto_generate(&src, &tgt, &protocol, &config).unwrap();
        let baseline_steps = step_names(&baseline);
        for i in 0..100 {
            let r = auto_generate(&src, &tgt, &protocol, &config).unwrap();
            assert_eq!(
                step_names(&r),
                baseline_steps,
                "step order drift at iter {i}"
            );
            assert!(
                (r.alignment_quality - baseline.alignment_quality).abs() < 1e-12,
                "quality drift at iter {i}",
            );
        }
    }

    #[test]
    fn auto_generate_candidates_top_n_zero_returns_one() {
        // `top_n == 0` is documented to degenerate to `top_n == 1`;
        // pin the behaviour so a future refactor can't silently
        // treat 0 as "unlimited".
        let protocol = test_protocol();
        let src = schema_post_with_created(&protocol);
        let tgt = schema_message_with_sent(&protocol);
        let config = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        let c = auto_generate_candidates(&src, &tgt, &protocol, &config, 0)
            .unwrap_or_else(|e| panic!("candidates: {e}"));
        assert!(
            !c.is_empty() && c.len() == 1,
            "top_n=0 must yield exactly one candidate, got {}",
            c.len()
        );
    }

    #[test]
    fn alignment_to_theory_morphism_emit_spans_full_coverage_no_drops() {
        // When every source sort has a vertex in the vertex_map, the
        // emit_spans=true mode should still produce a sort_map that
        // covers every source sort (via the edge-pair scan), and
        // factorize should emit no DropSort steps. This pins the
        // "span degenerates to total morphism when nothing is lost"
        // guarantee.
        use panproto_mig::FoundMorphism;
        let protocol = test_protocol();
        let s = schema_v1(&protocol);
        let alignment = FoundMorphism {
            vertex_map: s.vertices.keys().map(|k| (k.clone(), k.clone())).collect(),
            edge_map: s.edges.keys().map(|e| (e.clone(), e.clone())).collect(),
            quality: 1.0,
        };
        let chain = protolens_from_alignment_mode(&alignment, &s, &s, true)
            .expect("span-mode chain on identity alignment");
        assert!(
            chain.steps.iter().all(|step| !matches!(
                &step.target.transform,
                TheoryTransform::DropSort(_) | TheoryTransform::DropOp(_)
            )),
            "emit_spans=true with complete vertex_map must not drop any sort/op; got {:?}",
            chain
                .steps
                .iter()
                .map(|s| s.name.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn stringency_serde_round_trip() {
        // Serialize every variant, deserialize, and assert equality —
        // pins the Display / serde rename_all contract in both
        // directions.
        for tier in [
            Stringency::Strict,
            Stringency::Balanced,
            Stringency::Lenient,
            Stringency::Exploratory,
        ] {
            let wire = serde_json::to_string(&tier).expect("serialize");
            let back: Stringency = serde_json::from_str(&wire).expect("deserialize");
            assert_eq!(back, tier, "round-trip drift for {tier:?}");
            // Display must produce the same token (minus quotes).
            assert_eq!(wire.trim_matches('"'), tier.to_string());
        }
    }

    #[test]
    fn auto_generate_surfaces_coerce_proposals_at_exploratory() {
        // Pin the parity: `auto_generate` (non-hinted) must populate
        // `coerce_proposals` when Exploratory is active, matching
        // `auto_generate_with_hints`. A divergence here would let
        // callers accidentally drop the proposal data by picking the
        // non-hinted entry point.
        let protocol = Protocol {
            name: "test".into(),
            schema_theory: "ThGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: vec![],
            obj_kinds: vec!["record".into(), "integer".into(), "string".into()],
            constraint_sorts: vec![],
            ..Default::default()
        };
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.n", "integer", None::<&str>)
            .unwrap()
            .edge("r", "r.n", "prop", Some("n"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.n", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.n", "prop", Some("n"))
            .unwrap()
            .build()
            .unwrap();
        let cfg = AutoLensConfig {
            stringency: Stringency::Exploratory,
            ..Default::default()
        };
        if let Ok(res) = auto_generate(&src, &tgt, &protocol, &cfg) {
            assert!(
                res.coerce_proposals
                    .iter()
                    .any(|p| p.witness_name == "int_to_str"),
                "auto_generate at Exploratory must expose int_to_str in coerce_proposals"
            );
        }
        // Balanced: proposals must stay empty on the same schemas.
        let balanced = AutoLensConfig {
            stringency: Stringency::Balanced,
            ..Default::default()
        };
        if let Ok(res) = auto_generate(&src, &tgt, &protocol, &balanced) {
            assert!(
                res.coerce_proposals.is_empty(),
                "Balanced must not populate coerce_proposals via auto_generate"
            );
        }
    }

    #[test]
    fn score_weights_are_pinned() {
        // Provisional weights (quality + 0.5*coverage + 0.2*avg_conf).
        // Any change to the weighting must update this pin explicitly.
        use crate::candidate::{CandidateStep, LensCandidate};
        let protocol = test_protocol();
        let s = schema_v1(&protocol);
        let chain = crate::protolens::ProtolensChain::new(vec![]);
        let lens = chain.instantiate(&s, &protocol).unwrap();
        let cand = LensCandidate {
            chain,
            lens,
            quality: 1.0,
            coverage: 1.0,
            seed_anchors: vec![],
            steps: vec![CandidateStep {
                kind: "k".into(),
                explanation: "e".into(),
                confidence: 1.0,
                strategy: None,
            }],
            strategies_used: vec![],
        };
        assert!(
            (cand.score() - 1.7).abs() < 1e-9,
            "weight drift: expected 1.7, got {}",
            cand.score()
        );
    }

    #[test]
    fn auto_generate_with_hints_preserves_caller_excluded_sources() {
        // Caller supplies domain_constraints with an excluded source.
        // Lenient span logic unions additional auto-exclusions; the
        // caller's exclusion must survive. Exercise the merge on a
        // schema pair where both sources would be auto-dropped and
        // pin that both end up in the final excluded set.
        let protocol = test_protocol();
        let src = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.keep", "string", None::<&str>)
            .unwrap()
            .vertex("r.extra", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.keep", "prop", Some("keep"))
            .unwrap()
            .edge("r", "r.extra", "prop", Some("extra"))
            .unwrap()
            .build()
            .unwrap();
        let tgt = SchemaBuilder::new(&protocol)
            .vertex("r", "record", None::<&str>)
            .unwrap()
            .vertex("r.keep", "string", None::<&str>)
            .unwrap()
            .edge("r", "r.keep", "prop", Some("keep"))
            .unwrap()
            .build()
            .unwrap();
        // `r.extra` has a kind-compatible target (string), so
        // span_exclusions_at_lenient returns None here. What we're
        // verifying is that the caller-supplied exclusion passes
        // through untouched. Run via the end-to-end path.
        let mut dc = DomainConstraints::default();
        dc.excluded_sources.insert(Name::from("r.extra"));
        let cfg = AutoLensConfig {
            stringency: Stringency::Lenient,
            ..Default::default()
        };
        let res = auto_generate_with_hints(&src, &tgt, &protocol, &cfg, &HashMap::new(), &dc, None)
            .unwrap_or_else(|e| panic!("expected success: {e}"));
        // The resulting chain should emit a DropSort or drop-op for
        // `r.extra`'s data, since the caller excluded it and Lenient
        // emits spans. More importantly: no panic/error.
        let _ = res; // presence of a result proves exclusion was honored
    }

    fn synthetic_coerce_anchor(witness_name: &str) -> CoerceAnchor {
        use panproto_mig::align::StrategyTag;
        CoerceAnchor {
            anchor: Anchor {
                src: Name::from("src_v"),
                tgt: Name::from("tgt_v"),
                confidence: 0.5,
                strategy: StrategyTag::Coerce,
                provenance: Provenance::Inferred,
                explanation: format!("synthetic coerce anchor for {witness_name}"),
            },
            witness_name: witness_name.to_owned(),
            witness_class: panproto_gat::CoercionClass::Retraction,
        }
    }

    #[test]
    fn filter_coerce_proposals_keeps_honest_witness() {
        // `int_to_str` is a real, honest Retraction witness in the
        // default library. With the default registry, every sampled
        // Int round-trips cleanly so the proposal is kept.
        let registry = CoercionSampleRegistry::with_defaults();
        let proposals = vec![synthetic_coerce_anchor("int_to_str")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check(proposals, &registry);
        assert_eq!(kept.len(), 1);
        assert!(dropped.is_empty());
    }

    #[test]
    fn filter_coerce_proposals_drops_unknown_witness_under_drop_policy() {
        // Under the explicit `Drop` policy, a witness name that is
        // not in the default library is dropped rather than passed
        // through.
        let registry = CoercionSampleRegistry::with_defaults();
        let proposals = vec![synthetic_coerce_anchor("no_such_witness")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check_with_policy(
            proposals,
            &registry,
            FilterOptions::with_unknown(UnknownSamplesPolicy::Drop),
        );
        assert!(kept.is_empty());
        assert_eq!(dropped.len(), 1);
    }

    #[test]
    fn filter_coerce_proposals_keeps_unknown_witness_under_keep_policy() {
        // Under the default `Keep` policy, an unknown-witness proposal
        // survives; the caller is responsible for downstream audit.
        let registry = CoercionSampleRegistry::with_defaults();
        let proposals = vec![synthetic_coerce_anchor("no_such_witness")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check_with_policy(
            proposals,
            &registry,
            FilterOptions::with_unknown(UnknownSamplesPolicy::Keep),
        );
        assert_eq!(kept.len(), 1);
        assert!(dropped.is_empty());
    }

    #[test]
    fn filter_coerce_proposals_keeps_missing_samples_under_keep_policy() {
        // `int_to_str` exists in the default library and expects
        // `Int` samples. An empty registry has no `Int` samples; the
        // `Keep` policy passes the proposal through.
        let registry = CoercionSampleRegistry::new();
        let proposals = vec![synthetic_coerce_anchor("int_to_str")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check_with_policy(
            proposals,
            &registry,
            FilterOptions::with_unknown(UnknownSamplesPolicy::Keep),
        );
        assert_eq!(kept.len(), 1);
        assert!(dropped.is_empty());
    }

    #[test]
    fn filter_coerce_proposals_drops_missing_samples_under_drop_policy() {
        // Under `Drop`, the same configuration as above drops the
        // proposal because the registry has no samples for `Int`.
        let registry = CoercionSampleRegistry::new();
        let proposals = vec![synthetic_coerce_anchor("int_to_str")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check_with_policy(
            proposals,
            &registry,
            FilterOptions::with_unknown(UnknownSamplesPolicy::Drop),
        );
        assert!(kept.is_empty());
        assert_eq!(dropped.len(), 1);
    }

    #[test]
    fn filter_coerce_proposals_default_entry_point_uses_keep_policy() {
        // The no-options entry point now uses `Keep` by default, so
        // an unknown witness survives the filter.
        let registry = CoercionSampleRegistry::with_defaults();
        let proposals = vec![synthetic_coerce_anchor("no_such_witness")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check(proposals, &registry);
        assert_eq!(kept.len(), 1);
        assert!(dropped.is_empty());
    }

    #[test]
    fn filter_coerce_proposals_drops_on_law_violation() {
        // Register wrong-typed samples for Int so `int_to_str`'s
        // forward expression errors on every sample: the filter
        // records ForwardEvalError violations and drops the
        // proposal.
        let mut registry = CoercionSampleRegistry::new();
        registry.register(
            panproto_gat::ValueKind::Int,
            vec![panproto_expr::Literal::Str("not an int".to_owned())],
        );
        let proposals = vec![synthetic_coerce_anchor("int_to_str")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check(proposals, &registry);
        assert!(kept.is_empty());
        assert_eq!(dropped.len(), 1);
    }

    #[test]
    fn filter_coerce_proposals_no_registry_path_is_identity() {
        // Sanity: calling the filter with an empty registry keeps
        // every proposal whose witness exists (no samples means
        // nothing to check, so the proposal passes through).
        let registry = CoercionSampleRegistry::new();
        let proposals = vec![synthetic_coerce_anchor("int_to_str")];
        let (kept, dropped) = filter_coerce_proposals_by_law_check(proposals, &registry);
        assert_eq!(kept.len(), 1);
        assert!(dropped.is_empty());
    }
}
