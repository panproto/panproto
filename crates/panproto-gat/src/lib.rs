//! # panproto-gat
//!
//! The GAT (Generalized Algebraic Theory) engine for panproto.
//!
//! This is Level 0 of the panproto architecture, the only component
//! implemented directly in Rust rather than as data. It provides:
//!
//! - **Sorts**: Types that may depend on terms of other sorts
//! - **Operations**: Term constructors with typed inputs and outputs
//! - **Equations**: Judgemental equalities between terms
//! - **Theories**: Named collections of sorts, operations, and equations
//! - **Theory morphisms**: Structure-preserving maps between theories
//! - **Colimits**: Pushouts of theories for composing schema languages
//! - **Pullbacks**: Intersections of theories for overlap discovery
//! - **Models**: Interpretations of theories in Set, with the reduct along
//!   a theory morphism and its adjoints (free extension and right Kan
//!   extension)
//! - **Type-checking**: Verification that terms and equations are well-typed
//! - **Natural transformations**: Morphisms between theory morphisms
//! - **Free models**: Initial model construction from theories
//! - **Quotient theories**: Theory simplification by merging identified elements
//!
//! The mathematical foundations are based on Cartmell (1986) and
//! the `GATlab` architecture (Lynch et al., 2024).

pub mod alg_struct;
mod check_model;
pub mod check_status;
mod colimit;
pub mod compose;
pub mod composition;
mod counter_model;
mod enrichment;
mod entailment;
mod eq;
mod error;
mod factorize;
mod free_model;
mod ident;
mod model;
mod model_adjoints;
mod morphism;
mod nat_transform;
mod op;
mod pullback;
mod quotient;
pub mod refinement;
pub mod rewriting;
mod schema_functor;
pub mod serde_helpers;
mod sort;
mod theory;
mod typecheck;
pub mod witness;

pub use check_model::{
    CheckModelOptions, EquationViolation, Incompleteness, InterpretationDefect, VerificationReport,
    VerificationStatus, check_interpretation, check_model, check_model_with_options,
    verify_algebra, verify_model,
};
pub use check_status::CheckStatus;
pub use colimit::{ColimitResult, colimit, colimit_by_name, pushout_by_name};
pub use compose::{
    AddedEquation, CheckOutcome, CheckRecord, CheckSubject, ClashPolicy, ComposeOptions,
    Composition, CompositionCheckKind, CompositionError, CompositionIncomplete, CompositionMode,
    CompositionReport, DEFAULT_VERIFY_BUDGET, DiagramEdge, DiagramNode, Freshening,
    InapplicableReason, NotRepresentableReason, Provenance, SortMismatch, SymKind, SymRef,
    TheoryDiagram, compose,
};
pub use composition::{CompositionSpec, CompositionStep, RecipeEdge, RecipeOpImage, recompose};
pub use factorize::{Factorization, factorize, validate_factorization};

pub use counter_model::{COUNTER_MODEL_ELEMENTS, COUNTER_MODEL_STEPS};
pub use enrichment::{
    Adjacency, EnrichmentKind, LayoutPolicySpec, LayoutRole, LayoutSpec, RuleLayout,
    is_interstitial_text_sort, is_layout_sort,
};
pub use entailment::{Derivability, decide_equation};
pub use eq::{
    CaseBranch, DirectedEquation, Equation, Term, alpha_equivalent, alpha_equivalent_equation,
    compose_subst, match_pattern, normalize, normalize_with_status, normalize_with_witness,
};
pub use error::GatError;
pub use free_model::{FreeModelConfig, FreeModelResult, free_model};
pub use ident::{Ident, Name, NameSite, ScopeTag, SiteRename};
pub use model::{Model, ModelValue, migrate_model, reduct_model};
pub use model_adjoints::{ModelBudget, SigmaResult, pi_model, sigma_model};
pub use morphism::{
    EQUATION_DECISION_BUDGET, OpAssignment, TheoryMorphism, check_morphism,
    check_morphism_with_witnesses, check_morphism_within,
};
pub use nat_transform::{
    NaturalTransformation, check_interchange, check_natural_transformation, horizontal_compose,
    vertical_compose,
};
pub use op::{Implicit, Operation};
pub use pullback::{PullbackResult, pullback};
pub use quotient::quotient;
pub use schema_functor::{TheoryConstraint, TheoryEndofunctor, TheoryTransform};
pub use sort::{
    CoercionClass, Sort, SortClosure, SortExpr, SortKind, SortParam, ValueKind,
    classify_builtin_coercion, positional_param_rename, signatures_equivalent_modulo_param_rename,
    sort_params_equivalent_modulo_rename,
};
pub use theory::{ConflictPolicy, ConflictStrategy, Theory, resolve_theory, th_editable_structure};
pub use typecheck::{
    HoleReport, SignatureDefect, SignatureSite, SortScheme, VarContext, check_term,
    infer_var_sorts, typecheck_equation, typecheck_equation_modulo_rewrites, typecheck_signature,
    typecheck_term, typecheck_term_with_holes, typecheck_theory, typecheck_theory_body,
};

pub use alg_struct::{AlgStruct, StructField, StructParam};
pub use refinement::{RefinedSort, RefinementConstraint, RefinementError};
pub use rewriting::{
    ConfluenceReport, CriticalPair, OpPrecedence, RewriteSystemReport, RuleViolation,
    TerminationReport, check_local_confluence, check_termination_via_lpo, lpo_greater,
    validate_rewrite_system,
};
pub use witness::{EqWitness, WitnessJustification};
