//! Error types for the theory DSL.

use miette::Diagnostic;
use thiserror::Error;

/// Errors arising from loading, evaluating, or compiling theory documents.
///
/// Non-exhaustive: a match outside this crate keeps a wildcard arm, so a
/// new kind of error is not a breaking change.
#[derive(Debug, Error, Diagnostic)]
#[non_exhaustive]
pub enum TheoryDslError {
    /// Nickel evaluation failed, with no locatable source span.
    ///
    /// The fallback for [`Self::NickelEvalSpanned`]: raised when the
    /// Nickel diagnostic carries no label that resolves to a byte range
    /// within the evaluated source (for instance, an error originating
    /// wholly inside an imported module).
    #[error("nickel evaluation failed: {message}")]
    #[diagnostic(code(panproto_theory_dsl::nickel_eval))]
    NickelEval {
        /// Human-readable error message from the Nickel evaluator.
        message: String,
    },

    /// Nickel evaluation failed, with a source-pointed diagnostic.
    ///
    /// Populated when the Nickel diagnostic carries a label whose byte
    /// range falls within the evaluated source, so a compile error from
    /// a malformed canonical (`.ncl`) theory points at the offending
    /// location instead of losing it through Nickel evaluation.
    #[error("nickel evaluation failed: {message}")]
    #[diagnostic(code(panproto_theory_dsl::nickel_eval_spanned))]
    NickelEvalSpanned {
        /// Human-readable error message from the Nickel evaluator.
        message: String,
        /// The evaluated source text, used by miette for rendering.
        #[source_code]
        src: String,
        /// Span into `src` pointing at the failing element.
        #[label("here")]
        span: miette::SourceSpan,
    },

    /// JSON deserialization failed.
    #[error("JSON parse error: {0}")]
    #[diagnostic(code(panproto_theory_dsl::json))]
    Json(#[from] serde_json::Error),

    /// YAML deserialization failed.
    #[error("YAML parse error: {message}")]
    #[diagnostic(code(panproto_theory_dsl::yaml))]
    Yaml {
        /// Human-readable error message.
        message: String,
    },

    /// File extension not recognized.
    #[error("unsupported file extension '{ext}': expected .ncl, .json, .yaml, or .yml")]
    #[diagnostic(code(panproto_theory_dsl::unsupported_ext))]
    UnsupportedExtension {
        /// The extension that was not recognized.
        ext: String,
    },

    /// Term parsing failed.
    #[error("term parse error in {context}: {message}")]
    #[diagnostic(code(panproto_theory_dsl::term_parse))]
    TermParse {
        /// Where the parse error occurred.
        context: String,
        /// Human-readable parse error.
        message: String,
    },

    /// Expression parsing failed.
    #[error("expression parse error in {context}: {message}")]
    #[diagnostic(code(panproto_theory_dsl::expr_parse))]
    ExprParse {
        /// Where the parse error occurred.
        context: String,
        /// Human-readable parse error.
        message: String,
    },

    /// A referenced theory was not found.
    #[error("theory '{name}' not found (referenced in {context})")]
    #[diagnostic(code(panproto_theory_dsl::theory_not_found))]
    TheoryNotFound {
        /// The missing theory name.
        name: String,
        /// Where it was referenced.
        context: String,
    },

    /// Type-checking a theory failed.
    #[error("type error in theory '{theory}': {message}")]
    #[diagnostic(code(panproto_theory_dsl::typecheck))]
    TypeCheck {
        /// The theory that failed typechecking.
        theory: String,
        /// Human-readable type error.
        message: String,
    },

    /// A theory's directed rewrite system is not provably sound.
    ///
    /// Normalization decides the theory's equality judgment by running
    /// the rewrite system, so a system that is not locally confluent or
    /// not LPO-terminating leaves that judgment unsound. Each entry
    /// names a non-joining critical pair or an LPO violation.
    #[error("theory '{theory}' has an unsound rewrite system: {}", warnings.join("; "))]
    #[diagnostic(code(panproto_theory_dsl::unsound_rewrite_system))]
    UnsoundRewriteSystem {
        /// The theory whose rewrite system was refused.
        theory: String,
        /// One entry per non-joining critical pair or LPO violation.
        warnings: Vec<String>,
    },

    /// The soundness analysis of a theory's rewrite system could not be
    /// completed, so the system is neither proven sound nor refuted.
    #[error("theory '{theory}': rewrite-system check could not be completed: {message}")]
    #[diagnostic(code(panproto_theory_dsl::rewrite_system_check))]
    RewriteSystemCheck {
        /// The theory whose rewrite system could not be analysed.
        theory: String,
        /// What stopped the analysis.
        message: String,
    },

    /// Type-checking a theory failed, with a source-pointed diagnostic.
    ///
    /// Populated when the DSL compiler has the original source text on
    /// hand and can locate a span corresponding to the failing element
    /// (the theory name, an op name, etc.). Nickel-loaded theories
    /// currently fall back to the un-spanned [`Self::TypeCheck`] variant
    /// because spans are lost through Nickel evaluation.
    #[error("type error in theory '{theory}': {message}")]
    #[diagnostic(code(panproto_theory_dsl::typecheck_spanned))]
    TypeCheckSpanned {
        /// The theory that failed typechecking.
        theory: String,
        /// Human-readable type error.
        message: String,
        /// Source text, used by miette for rendering.
        #[source_code]
        src: String,
        /// Span into `src` pointing at the failing element.
        #[label("in this theory")]
        span: miette::SourceSpan,
    },

    /// Morphism validation failed.
    #[error("morphism check failed for '{morphism}': {message}")]
    #[diagnostic(code(panproto_theory_dsl::morphism_check))]
    MorphismCheck {
        /// The morphism that failed validation.
        morphism: String,
        /// Human-readable error.
        message: String,
    },

    /// Colimit composition failed.
    #[error("colimit failed at step {step}: {message}")]
    #[diagnostic(code(panproto_theory_dsl::colimit_failed))]
    ColimitFailed {
        /// Zero-based step index.
        step: usize,
        /// Human-readable error.
        message: String,
    },

    /// Duplicate definition within a document.
    #[error("duplicate definition: {kind} '{name}' defined twice")]
    #[diagnostic(code(panproto_theory_dsl::duplicate))]
    Duplicate {
        /// The kind of definition (theory, morphism, etc.).
        kind: String,
        /// The duplicated name.
        name: String,
    },

    /// IO error reading a theory file.
    #[error("IO error: {0}")]
    #[diagnostic(code(panproto_theory_dsl::io))]
    Io(#[from] std::io::Error),

    /// GAT engine error.
    #[error("GAT engine error: {0}")]
    #[diagnostic(code(panproto_theory_dsl::gat))]
    Gat(#[from] panproto_gat::GatError),

    /// A value-kind string in a theory spec is not one of the recognised
    /// kinds.
    #[error(
        "unknown value kind '{kind}': expected one of boolean/bool, \
         integer/int, float/number, string/str, bytes, token, null, or any"
    )]
    #[diagnostic(code(panproto_theory_dsl::unknown_value_kind))]
    UnknownValueKind {
        /// The offending kind string.
        kind: String,
    },

    /// A coercion-class string in a theory spec is not one of the
    /// recognised classes.
    #[error(
        "unknown coercion class '{class}': expected one of iso, \
         retraction, projection, or opaque"
    )]
    #[diagnostic(code(panproto_theory_dsl::unknown_coercion_class))]
    UnknownCoercionClass {
        /// The offending class string.
        class: String,
    },

    /// An instance binding names a key that is neither a sort param nor
    /// an operation of the class theory.
    #[error(
        "instance '{instance}' has binding '{name}' that is not a sort param \
         or operation of class '{class}'"
    )]
    #[diagnostic(code(panproto_theory_dsl::instance_binding))]
    InstanceBinding {
        /// The instance name.
        instance: String,
        /// The class theory name.
        class: String,
        /// The offending binding key.
        name: String,
    },

    /// An instance binds a class sort to a derived term; a sort binds to a
    /// sort name only.
    #[error(
        "instance '{instance}' binds sort '{sort}' of class '{class}' to a term; \
         a sort binds to a sort name"
    )]
    #[diagnostic(code(panproto_theory_dsl::instance_sort_binding))]
    InstanceSortBinding {
        /// The instance name.
        instance: String,
        /// The class theory name.
        class: String,
        /// The sort bound to a term.
        sort: String,
    },

    /// Sample-based coercion law check detected a declared coercion
    /// class whose forward/inverse pair falsifies the declared law on
    /// the sample registry's samples. Raised by the default
    /// [`compile`](fn@crate::compile) path (which runs the check against the
    /// built-in sample registry) and by
    /// [`crate::compile_theory_with_law_check`];
    /// [`crate::compile_unchecked`] skips the check.
    #[error(
        "coercion law violation in theory '{theory}': {} violation(s) across {distinct_equations} equation(s)",
        violations.len(),
    )]
    #[diagnostic(code(panproto_theory_dsl::coercion_law_violation))]
    CoercionLawViolation {
        /// The theory whose directed equations failed the sample
        /// check.
        theory: String,
        /// One entry per sample-level violation, carrying the
        /// equation name and the structured
        /// [`panproto_lens::coercion_laws::CoercionLawViolation`]
        /// payload (preserved so downstream consumers can tree-shake
        /// by variant: `Backward` / `Forward` / `NonDeterministic` /
        /// `MissingInverse` / `ForwardEvalError` / `InverseEvalError`
        /// / `UnknownClass`).
        violations: Vec<CoercionLawViolationDetail>,
        /// Count of distinct equations that produced at least one
        /// violation. Cached at construction time so the
        /// [`std::fmt::Display`] impl does not rebuild a `HashSet`
        /// on every render.
        distinct_equations: usize,
    },
}

/// One entry in
/// [`TheoryDslError::CoercionLawViolation::violations`]. Pairs the
/// originating equation name with the structured violation the
/// sample-law checker produced.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CoercionLawViolationDetail {
    /// The directed equation on which the violation fired.
    pub equation: String,
    /// The structured violation produced by
    /// [`panproto_lens::coercion_laws::check_directed_equation_with_registry`].
    pub violation: panproto_lens::coercion_laws::CoercionLawViolation,
}

impl std::fmt::Display for CoercionLawViolationDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {:?}", self.equation, self.violation)
    }
}

impl From<panproto_dsl_eval::DslEvalError> for TheoryDslError {
    fn from(err: panproto_dsl_eval::DslEvalError) -> Self {
        match err {
            panproto_dsl_eval::DslEvalError::NickelEval { message } => Self::NickelEval { message },
            panproto_dsl_eval::DslEvalError::NickelEvalSpanned { message, src, span } => {
                Self::NickelEvalSpanned {
                    message,
                    src,
                    span: miette::SourceSpan::new(span.0.into(), span.1),
                }
            }
            panproto_dsl_eval::DslEvalError::Json(e) => Self::Json(e),
            panproto_dsl_eval::DslEvalError::Yaml { message } => Self::Yaml { message },
            panproto_dsl_eval::DslEvalError::Io(e) => Self::Io(e),
        }
    }
}
