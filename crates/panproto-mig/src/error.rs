//! Error types for migration operations.
//!
//! Each error type corresponds to a distinct failure mode in the
//! migration pipeline: existence checking, compilation, lifting,
//! composition, and inversion.

use serde::{Deserialize, Serialize};

use crate::solve::build::BuildError;
use crate::solve::mcsplit::IsoError;

/// Top-level migration error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MigError {
    /// An existence condition was violated.
    #[error("existence check failed: {0}")]
    Existence(#[from] ExistenceError),

    /// Lifting a record failed.
    #[error("lift failed: {0}")]
    Lift(#[from] LiftError),

    /// Migration composition failed.
    #[error("compose failed: {0}")]
    Compose(#[from] ComposeError),

    /// Migration inversion failed.
    #[error("inversion failed: {0}")]
    Invert(#[from] InvertError),

    /// A span search could not produce a span.
    #[error("span search failed: {0}")]
    Span(#[from] SpanError),
}

/// Why a span search could not produce a span.
///
/// None of these variants means "no morphism exists". The span search is total:
/// leaving every source vertex out of the apex is always feasible, so the
/// absence of a match is reported as an empty apex rather than as an error.
/// What is reported here is a search that could not be posed or a result that
/// is not a schema, both of which are defects rather than answers.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SpanError {
    /// The cost function network could not be built from the schema pair.
    #[error("the search network could not be built: {source}")]
    Build {
        /// What the network builder refused.
        #[from]
        source: BuildError,
    },

    /// The apex is not a well-formed sub-schema of the source.
    ///
    /// This carries whatever validating the induced apex against the protocol
    /// reported. Dangling references are one cause and the one the network
    /// guards against, by forbidding the assignments whose apex would carry
    /// one, so a dangling reference here does mean a hard constraint is
    /// missing. It is not the only cause: validation also checks vertex kinds,
    /// edge rules and constraint sorts, none of which the network models, and a
    /// sub-schema of a source the protocol already rejects inherits the
    /// parent's findings. The common case is therefore an invalid input rather
    /// than a missing constraint, and the two are told apart by running
    /// [`validate`](fn@panproto_schema::validate) on the source: if it reports
    /// the same findings, the apex only surfaced them.
    #[error("the apex is not a well-formed sub-schema of the source: {source}")]
    Apex {
        /// What inducing the apex reported.
        #[from]
        source: panproto_schema::SchemaError,
    },

    /// A budget stopped the total-morphism search before it proved an answer
    /// optimal.
    ///
    /// Every morphism [`find_morphisms`](crate::find_morphisms) returns in `Ok`
    /// attains the optimum, and a stopped search has proved no optimum, so it
    /// reports this whether or not it held a total morphism when it stopped.
    /// Distinct from `Ok(vec![])`, which is the search finishing and finding
    /// nothing: with no incumbent, whether a total morphism exists at all is
    /// unknown.
    ///
    /// Branch and bound reaches complete assignments as it dives, so a stop
    /// after the first leaf holds a genuine total morphism (with `⊥` forbidden,
    /// feasibility is exactly totality), only not a proven-optimal one. That
    /// morphism is `incumbent`, which a caller may use knowing it is not proved
    /// optimal. On the isomorphism path the incumbent is carried only when it
    /// is an isomorphism; a partial map is not an answer.
    #[error(
        "the total-morphism search stopped on {limit:?} before it proved an answer optimal{}",
        if incumbent.is_some() {
            "; it holds a total morphism that may not be optimal"
        } else {
            ", so whether a total morphism exists is unknown"
        }
    )]
    Stopped {
        /// Which budget ran out.
        limit: crate::solve::LimitKind,
        /// The best total morphism the search held when it stopped: it passes
        /// every check a returned morphism passes except optimality. `None`
        /// when the search held none.
        incumbent: Option<Box<crate::hom_search::FoundMorphism>>,
    },

    /// The maximum common sub-schema search refused the network.
    ///
    /// Its reward frame has preconditions the network must meet, and it refuses
    /// rather than silently optimising a different objective when one is
    /// broken.
    #[error("the maximum common sub-schema search refused the network: {source}")]
    Iso {
        /// The precondition of the reward frame the network broke.
        #[from]
        source: IsoError,
    },

    /// Surjectivity was asked of a span.
    ///
    /// [`SearchOptions::epic`](crate::SearchOptions::epic) is a property of a
    /// *total* morphism and the span search cannot promise it: a span's right
    /// leg is deliberately partial, the empty apex is always feasible, and
    /// [`find_span`](crate::find_span) is documented never to refuse for want of
    /// a match. Enforcing surjectivity would make it refuse, and ignoring the
    /// flag would answer a different question than the one asked, so the
    /// combination is rejected instead.
    #[error(
        "`epic` asks for a surjective vertex map, which is a property of a total \
         morphism rather than of a span; use `find_morphisms` or \
         `find_best_morphism` for a surjective total morphism"
    )]
    EpicIsNotASpanProperty,

    /// The span's right leg identifies two apex vertices, so it has no pushout.
    ///
    /// A merge along the apex has to commute: an apex vertex must reach the
    /// same merged vertex through either leg. A right leg that sends two apex
    /// vertices to one target vertex makes that impossible, and the square that
    /// comes back is not a cocone over the span it was asked about. Set
    /// [`SearchOptions::iso`](crate::SearchOptions::iso), which is what
    /// [`discover_overlap`](crate::discover_overlap) does, to search for a span
    /// whose right leg is an embedding.
    #[error(
        "the span's right leg identifies two apex vertices, so merging along it \
         would not commute; search with `iso` for a span that embeds"
    )]
    ContractingRightLeg,
}

/// A structured existence error detected by `check_existence`.
///
/// These conditions are theory-derived: the set of applicable checks
/// depends on the sorts present in the protocol's schema and instance
/// theories.
#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[non_exhaustive]
pub enum ExistenceError {
    /// An edge required by the target schema has no preimage in the migration.
    #[error("edge missing: {src} -> {tgt} (kind: {kind})")]
    EdgeMissing {
        /// Source vertex ID.
        src: String,
        /// Target vertex ID.
        tgt: String,
        /// Edge kind.
        kind: String,
    },

    /// A vertex is mapped to targets with inconsistent kinds.
    #[error("kind inconsistency for {kind}: targets = {targets:?}")]
    KindInconsistency {
        /// The vertex kind that is inconsistent.
        kind: String,
        /// The set of target kinds observed.
        targets: Vec<String>,
    },

    /// A label is mapped to targets with inconsistent names.
    #[error("label inconsistency for {label}: targets = {targets:?}")]
    LabelInconsistency {
        /// The label that is inconsistent.
        label: String,
        /// The set of target labels observed.
        targets: Vec<String>,
    },

    /// A severed edge is not an edge of the source schema.
    #[error("the migration severs {edge:?}, which is not an edge of the source schema")]
    UndeclaredSeveredEdge {
        /// The severed edge.
        edge: Box<panproto_schema::Edge>,
    },

    /// A severed edge also has an entry in the edge map.
    #[error("the migration severs {edge:?} and also maps it to {image:?}")]
    SeveredEdgeHasImage {
        /// The severed edge.
        edge: Box<panproto_schema::Edge>,
        /// The image the edge map gives it.
        image: Box<panproto_schema::Edge>,
    },

    /// A required field in the target has no source.
    #[error("required field missing: vertex {vertex}, field {field}")]
    RequiredFieldMissing {
        /// The target vertex ID.
        vertex: String,
        /// The missing field (edge name).
        field: String,
    },

    /// A constraint was tightened (target is more restrictive than source).
    #[error("constraint tightened on {vertex}: {sort} changed from {src_val} to {tgt_val}")]
    ConstraintTightened {
        /// The vertex ID.
        vertex: String,
        /// The constraint sort (e.g., `"maxLength"`).
        sort: String,
        /// Source constraint value.
        src_val: String,
        /// Target constraint value.
        tgt_val: String,
    },

    /// A resolver entry references an invalid vertex pair.
    #[error("resolver invalid for pair ({}, {})", pair.0, pair.1)]
    ResolverInvalid {
        /// The invalid `(src, tgt)` pair.
        pair: (String, String),
    },

    /// A general well-formedness violation.
    #[error("well-formedness: {message}")]
    WellFormedness {
        /// Description of the violation.
        message: String,
    },

    /// A hyper-edge signature is incoherent after mapping.
    #[error("signature incoherent for hyper-edge {hyper_edge}: label {label}")]
    SignatureCoherence {
        /// The hyper-edge ID.
        hyper_edge: String,
        /// The problematic label.
        label: String,
    },

    /// A hyper-edge requires simultaneous presence of labels that the
    /// migration drops.
    #[error("simultaneity violation for hyper-edge {hyper_edge}: missing label {missing_label}")]
    Simultaneity {
        /// The hyper-edge ID.
        hyper_edge: String,
        /// The label that would be missing.
        missing_label: String,
    },

    /// A vertex risks becoming unreachable after migration.
    #[error("reachability risk for vertex {vertex}: {reason}")]
    ReachabilityRisk {
        /// The vertex at risk.
        vertex: String,
        /// Why it risks becoming unreachable.
        reason: String,
    },

    /// The migration's mapped fragment is not a structure-preserving
    /// theory morphism: a mapped edge does not connect the images of its
    /// own endpoints, or a mapped vertex is absent from the target.
    #[error("migration is not a theory morphism on its mapped fragment: {detail}")]
    NotAMorphism {
        /// The underlying structural violation, as reported by
        /// `check_morphism`.
        detail: String,
    },

    /// A label of a mapped hyper-edge cannot be carried onto the attribute
    /// arrows of the two schemas: the label has more than one arrow, its
    /// renamed label has no arrow in the target or is no label of the target
    /// hyper-edge, the edge map sends its arrow elsewhere, or a removed
    /// label's arrow keeps a same-named image.
    #[error("label {label} of hyper-edge {hyper_edge} does not match the attribute arrows")]
    LabelArrowMismatch {
        /// The source hyper-edge.
        hyper_edge: String,
        /// The source label.
        label: String,
    },
}

/// Errors from the lift (record migration) operation.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LiftError {
    /// The underlying restrict operation failed.
    #[error("restrict failed: {0}")]
    Restrict(#[from] panproto_inst::RestrictError),

    /// The target schema is missing.
    #[error("target schema is required for W-type lift")]
    MissingTargetSchema,

    /// The term-level chase failed while closing a `Sigma` result.
    ///
    /// The chase's own error is carried, not flattened to text, because
    /// the two failures it reports call for different responses: a
    /// budget that ran out can be retried with a larger one, while an
    /// equality conflict is a property of the data and the dependencies
    /// and will recur however much budget it is given.
    #[error("chase failed: {0}")]
    Chase(#[from] crate::chase::ChaseError),

    /// The term-level chase ran out of budget before reaching a
    /// fixpoint. Retrying with a larger budget may succeed.
    #[error(
        "term-level chase did not terminate within {max_iterations} iterations / {max_nulls} nulls"
    )]
    ChaseBudgetExhausted {
        /// The iteration ceiling the chase was given.
        max_iterations: usize,
        /// The labeled-null ceiling the chase was given.
        max_nulls: usize,
    },

    /// A Kan extension of table instances failed: the functor the
    /// migration states could not be built, the instance does not conform
    /// to its schema, or the extension is undefined there (for `Pi_F`, a
    /// target column outside the image of the column map) or exceeds its
    /// bound.
    #[error("Kan extension failed: {0}")]
    Adjunction(#[from] panproto_inst::AdjunctionError),

    /// A Kan extension of graph instances failed.
    #[error("graph Kan extension failed: {0}")]
    GraphKan(#[from] panproto_inst::GraphKanError),
}

impl LiftError {
    /// Whether retrying the lift with a larger chase budget could
    /// succeed.
    ///
    /// True exactly for the two budget-exhaustion failures. Every other
    /// variant reports something a larger budget cannot change.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        match self {
            Self::Chase(err) => err.is_retryable(),
            Self::ChaseBudgetExhausted { .. } => true,
            _ => false,
        }
    }
}

/// One of the two migrations of a composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComposeStage {
    /// The migration that runs first.
    First,
    /// The migration that runs second.
    Second,
}

impl std::fmt::Display for ComposeStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::First => "first",
            Self::Second => "second",
        })
    }
}

/// Errors from migration composition.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ComposeError {
    /// The first migration's codomain does not match the second
    /// migration's domain, so the two are not composable.
    #[error(
        "migrations are not composable: first codomain `{first_codomain}` != second domain `{second_domain}`"
    )]
    DomainMismatch {
        /// The codomain identifier of the first migration.
        first_codomain: String,
        /// The domain identifier of the second migration.
        second_domain: String,
    },

    /// One of the two migrations does not compile between its schemas.
    #[error("the {stage} migration does not compile: {source}")]
    NotCompilable {
        /// Which migration.
        stage: ComposeStage,
        /// Why it does not compile.
        #[source]
        source: Box<ExistenceError>,
    },

    /// One of the two migrations has no restrict plan between its schemas, so
    /// `get` along it refuses every instance.
    #[error("the {stage} migration has no restrict plan: {source}")]
    NotExecutable {
        /// Which migration.
        stage: ComposeStage,
        /// Why it has no plan.
        #[source]
        source: Box<panproto_inst::RestrictError>,
    },

    /// `get` along the two migrations in sequence is not `get` along one
    /// migration of the form this crate represents.
    #[error("the composite is not one migration: {0}")]
    Inexpressible(#[from] ComposeRefusal),
}

/// Why two migrations have no composite.
///
/// The vertices and edges named here are those of the first migration's
/// source schema, unless a field says otherwise.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ComposeRefusal {
    /// A migration expands a vertex pair into a path.
    #[error("the {stage} migration expands {src} to {tgt} into a path")]
    Expansion {
        /// Which migration.
        stage: ComposeStage,
        /// The target anchor the path leaves.
        src: String,
        /// The target anchor the path enters.
        tgt: String,
    },

    /// A migration keeps a vertex only under a predicate.
    #[error("the {stage} migration keeps `{vertex}` only under a predicate")]
    ConditionalSurvival {
        /// Which migration.
        stage: ComposeStage,
        /// The vertex, in that migration's source schema.
        vertex: String,
    },

    /// A migration transforms the fields of a vertex.
    #[error("the {stage} migration transforms the fields of `{vertex}`")]
    ValueLayer {
        /// Which migration.
        stage: ComposeStage,
        /// The vertex, in that migration's source schema.
        vertex: String,
    },

    /// A vertex the two migrations drop in sequence has the name of a vertex
    /// they keep something as, and a migration keeps every vertex whose name
    /// is an image.
    #[error("`{vertex}` is dropped, and its name is also the image of a kept vertex")]
    DroppedVertexNamesAnImage {
        /// The vertex.
        vertex: String,
    },

    /// The first migration refuses every instance that realizes a contraction
    /// pair, and the second drops an end of the pair, or removes an arc above
    /// it.
    #[error(
        "the first migration does not resolve the contraction of `{src}` to `{tgt}`, and the \
         second drops an end of it or removes an arc above it"
    )]
    UnresolvedBeforeDrop {
        /// The vertex the pair starts at.
        src: String,
        /// The vertex the pair ends at.
        tgt: String,
    },

    /// The second migration drops the edge that the first contracts a pair
    /// to, and no set of severed edges drops exactly the walks of that pair.
    #[error(
        "the second migration drops the edge that the first contracts `{src}` to `{tgt}` to, and \
         severing no set of edges drops that contraction alone"
    )]
    SeveredContraction {
        /// The vertex the pair starts at.
        src: String,
        /// The vertex the pair ends at.
        tgt: String,
    },

    /// Both migrations contract walks between two vertices.
    #[error("both migrations contract `{src}` to `{tgt}`, along different walks")]
    TwoRoutes {
        /// The vertex the walks start at.
        src: String,
        /// The vertex the walks end at.
        tgt: String,
    },

    /// Contractions between vertices with the same images have different
    /// labels.
    #[error("the contractions to `{src}` and `{tgt}` have different labels")]
    ConflictingResolutions {
        /// The image of the vertices the contractions start at.
        src: String,
        /// The image of the vertices the contractions end at.
        tgt: String,
    },

    /// The first migration does not resolve a contraction that the final
    /// schema determines by a single edge.
    #[error(
        "the first migration does not resolve the contraction of `{src}` to `{tgt}`, and the \
         final schema has one edge between their images"
    )]
    UnresolvedBecomesResolved {
        /// The vertex the pair starts at.
        src: String,
        /// The vertex the pair ends at.
        tgt: String,
    },

    /// Both migrations contract unnamed arcs below one vertex, in an order
    /// one migration does not give.
    #[error("both migrations contract unnamed arcs below `{vertex}`")]
    SiblingOrder {
        /// The vertex.
        vertex: String,
    },

    /// The two migrations in sequence and one migration differ in which trees
    /// give one node two values on a named edge.
    #[error("arcs below `{vertex}` are merged on {edge:?} by one migration and not by the other")]
    MergedField {
        /// The vertex the arcs leave.
        vertex: String,
        /// The edge the arcs land on.
        edge: Box<panproto_schema::Edge>,
    },

    /// Two columns land on one column, and the cell that wins in sequence is
    /// not the one that wins along one migration.
    #[error("the columns of `{vertex}` that land on {edge:?} are merged in another order")]
    MergedColumns {
        /// The vertex the columns belong to.
        vertex: String,
        /// The edge the columns land on.
        edge: Box<panproto_schema::Edge>,
    },

    /// A hyper-edge has too many labels for its fan shapes to be tabulated.
    #[error("hyper-edge `{hyper_edge}` has {labels} labels, and at most {limit} are tabulated")]
    FanTooLarge {
        /// The hyper-edge.
        hyper_edge: String,
        /// How many child labels it has.
        labels: usize,
        /// The largest number tabulated.
        limit: usize,
    },

    /// The first migration sends fans of a hyper-edge to no hyper-edge of the
    /// middle schema, where a graph loses the fan and a tree keeps it.
    #[error("the first migration sends fans of `{hyper_edge}` to no hyper-edge of its target")]
    FanLeavesTarget {
        /// The hyper-edge.
        hyper_edge: String,
    },

    /// The first migration gives two children of a fan one label, and the
    /// second drops one of them.
    #[error(
        "the first migration gives two children of a fan of `{hyper_edge}` one label, and the \
         second drops one of them"
    )]
    FanLabelsCollide {
        /// The hyper-edge.
        hyper_edge: String,
    },

    /// A migration retargets the fans of a hyper-edge, and an edge is severed:
    /// a tree may lose children of a fan that the vertices keep.
    #[error("fans of `{hyper_edge}` are retargeted, and an edge is severed")]
    FanBelowCut {
        /// The hyper-edge.
        hyper_edge: String,
    },

    /// Fans of one hyper-edge with the same surviving labels are sent to
    /// different fans.
    #[error("fans of `{hyper_edge}` with the same surviving labels are sent to different fans")]
    FanShapesConflict {
        /// The hyper-edge.
        hyper_edge: String,
    },

    /// The first migration coerces the values of a vertex that the second
    /// drops, or removes an arc above, so it refuses instances the composite
    /// would accept.
    #[error(
        "the first migration coerces the values of `{vertex}`, which the second drops or removes \
         an arc above"
    )]
    CoercionBeforeDrop {
        /// The vertex.
        vertex: String,
    },

    /// The final schema registers a coercion between the kinds of a vertex
    /// and its image, and the two migrations in sequence apply none.
    #[error("the final schema registers a coercion for the kinds of `{vertex}` and its image")]
    InferredCoercion {
        /// The vertex.
        vertex: String,
    },

    /// Both migrations coerce the values of a vertex, and the second
    /// coercion's term is not one whose substitution is known to be exact.
    #[error("the coercions of `{vertex}` do not compose by substitution")]
    CoercionNotComposable {
        /// The vertex.
        vertex: String,
    },

    /// The composite's document does not compile to the plan the two
    /// migrations have in sequence.
    #[error("the composite's document does not compile to its plan: {detail}")]
    NotRealized {
        /// What differs.
        detail: String,
    },
}

/// Errors from migration inversion.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum InvertError {
    /// The vertex map is not bijective (injective + surjective).
    #[error("vertex map is not bijective: {detail}")]
    NotBijective {
        /// Description of the bijectivity failure.
        detail: String,
    },

    /// The edge map is not bijective.
    #[error("edge map is not bijective: {detail}")]
    EdgeNotBijective {
        /// Description of the bijectivity failure.
        detail: String,
    },

    /// Vertices were dropped (the migration is not surjective on vertices).
    #[error("migration drops vertices: {dropped:?}")]
    DroppedVertices {
        /// The dropped vertex IDs.
        dropped: Vec<String>,
    },

    /// Edges were dropped.
    #[error("migration drops edges")]
    DroppedEdges,

    /// The hyper-edge map is not bijective.
    #[error("hyper-edge map is not bijective: {detail}")]
    HyperEdgeNotBijective {
        /// Description of the bijectivity failure.
        detail: String,
    },

    /// Hyper-edges were dropped (the migration is not surjective on hyper-edges).
    #[error("migration drops hyper-edges: {dropped:?}")]
    DroppedHyperEdges {
        /// The dropped hyper-edge IDs.
        dropped: Vec<String>,
    },

    /// A vertex's value-level coercion records no inverse term, so the
    /// inverted migration has no way to bring its values back.
    #[error(
        "the coercion at vertex `{vertex}` records no inverse term, so the values \
         it rewrites cannot be brought back; the inverse migration is undefined \
         there"
    )]
    CoercionNotInvertible {
        /// The source vertex whose coercion has no inverse.
        vertex: String,
    },
}
