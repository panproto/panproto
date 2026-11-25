//! Schema-level and data-level migration composition.
//!
//! Given `m1: S -> T` and `m2: T -> U`, [`compose`] gives the one migration
//! `S -> U` whose `get` is `get` along `m1` and then `m2`, or refuses.

use std::collections::HashMap;
use std::hash::Hash;

use panproto_expr::{BuiltinOp, Expr, Literal, Pattern};
use panproto_gat::Name;
use panproto_inst::{CompiledMigration, RestrictPlan, TermAssignment, TermScope};
use panproto_schema::{CoercionSpec, Edge, Schema};

use crate::compose_fans::compose_fans;
use crate::compose_structure::{Stage, Structure, compose_structure};
use crate::error::{ComposeError, ComposeRefusal, ComposeStage};
use crate::migration::{COERCION_INPUT, Migration, compose_coercions};

/// What to do with a source key whose `m1`-image is absent from `m2` when
/// composing two relabeling maps `m1 : A → B` and `m2 : B → B`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnMissing {
    /// Drop the source key from the composite (partial-map semantics). The
    /// dropped keys are reported in [`RelabelComposition::dropped`].
    Drop,
    /// Keep the intermediate value as the composed image (identity fallback):
    /// `m2` is treated as the identity on values it does not remap.
    KeepIntermediate,
}

/// The result of composing two relabeling maps: the composed map together
/// with the source keys dropped under [`OnMissing::Drop`].
#[derive(Clone, Debug)]
pub struct RelabelComposition<A, B> {
    /// The composed map `A → B`.
    pub map: HashMap<A, B>,
    /// Source keys dropped because their intermediate value was absent from
    /// the second map. Always empty under [`OnMissing::KeepIntermediate`].
    pub dropped: Vec<A>,
}

/// Compose two relabeling maps `first : A → B` and `second : B → B` into
/// `A → B`.
///
/// For each `(a, b)` in `first`, look up `b` in `second`:
/// - present as `b ↦ c`: insert `a ↦ c`;
/// - absent: apply `on_missing` — either drop `a` (recording it in
///   [`RelabelComposition::dropped`]) or keep `b` as the composed image.
///
/// This is the shared kernel behind both schema-level migration composition
/// (vertex and edge maps, [`OnMissing::Drop`]) and compiled-lens composition
/// (vertex and edge remaps, [`OnMissing::KeepIntermediate`]). Iteration
/// follows `first`'s order, so callers that record dropped keys observe the
/// same order they did when the loop was inlined.
#[must_use]
pub fn compose_relabeling<A, B>(
    first: &HashMap<A, B>,
    second: &HashMap<B, B>,
    on_missing: OnMissing,
) -> RelabelComposition<A, B>
where
    A: Eq + Hash + Clone,
    B: Eq + Hash + Clone,
{
    let mut map = HashMap::with_capacity(first.len());
    let mut dropped = Vec::new();
    for (a, b) in first {
        match second.get(b) {
            Some(c) => {
                map.insert(a.clone(), c.clone());
            }
            None => match on_missing {
                OnMissing::Drop => dropped.push(a.clone()),
                OnMissing::KeepIntermediate => {
                    map.insert(a.clone(), b.clone());
                }
            },
        }
    }
    RelabelComposition { map, dropped }
}

/// Entries discarded while composing two migrations.
///
/// [`compose`] follows partial-map semantics: a vertex, edge, hyper-edge,
/// resolver entry, or label whose `m1`-image is absent from `m2`'s
/// corresponding map is dropped from the composite. Silent dropping hides
/// mis-paired compositions, so [`compose_with_report`] records every drop
/// here for the caller to inspect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeReport {
    /// Source vertices dropped because `m2` did not map their `m1`-image.
    pub dropped_vertices: Vec<Name>,
    /// Source edges dropped because `m2` did not map their `m1`-image.
    pub dropped_edges: Vec<Edge>,
    /// Source hyper-edges dropped because `m2` did not map their `m1`-image.
    pub dropped_hyper_edges: Vec<Name>,
    /// Resolver keys dropped because an endpoint or edge did not survive `m2`.
    pub dropped_resolver_keys: Vec<(Name, Name)>,
    /// Label keys dropped because the governing hyper-edge did not survive `m2`.
    pub dropped_labels: Vec<(Name, Name)>,
}

impl ComposeReport {
    /// Returns `true` when no entry was dropped during composition.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.dropped_vertices.is_empty()
            && self.dropped_edges.is_empty()
            && self.dropped_hyper_edges.is_empty()
            && self.dropped_resolver_keys.is_empty()
            && self.dropped_labels.is_empty()
    }

    /// Render each dropped entry as a human-readable line.
    #[must_use]
    pub fn to_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for v in &self.dropped_vertices {
            lines.push(format!(
                "compose dropped vertex `{v}` (removed by second migration)"
            ));
        }
        for e in &self.dropped_edges {
            lines.push(format!(
                "compose dropped edge `{}->{}` (removed by second migration)",
                e.src, e.tgt
            ));
        }
        for he in &self.dropped_hyper_edges {
            lines.push(format!(
                "compose dropped hyper-edge `{he}` (removed by second migration)"
            ));
        }
        for (src, tgt) in &self.dropped_resolver_keys {
            lines.push(format!(
                "compose dropped resolver entry `({src}, {tgt})` (endpoint or edge removed by second migration)"
            ));
        }
        for (he, label) in &self.dropped_labels {
            lines.push(format!(
                "compose dropped label `({he}, {label})` (hyper-edge removed by second migration)"
            ));
        }
        lines
    }
}

/// Compose two migrations, `m1` from `s` to `t` and `m2` from `t` to `u`, into
/// one from `s` to `u`.
///
/// When this returns a composite, `get` along it and `get` along `m1` and then
/// `m2` are defined on the same instances of `s` and give equal views, up to
/// the ids of synthesized edges; the book states the exact equality for graphs,
/// trees and tables and proves it. The composite names every kept vertex and
/// every kept edge, severs every other edge between vertices that `m1` keeps,
/// and holds one resolver entry for each pair of vertices it contracts, so no
/// image is left to the rules that apply where a migration says nothing.
///
/// Otherwise it refuses: `get` along the two migrations in sequence need not
/// be `get` along any one migration.
///
/// Composability: when `m1.codomain` and `m2.domain` are both present and
/// unequal, the two migrations describe unrelated schema pairs, and
/// composition returns [`ComposeError::DomainMismatch`]. The composite carries
/// `m1.domain` as its domain and `m2.codomain` as its codomain.
///
/// # Errors
///
/// [`ComposeError::DomainMismatch`]; [`ComposeError::NotCompilable`] or
/// [`ComposeError::NotExecutable`] when a migration does not compile between
/// its schemas, or has no restrict plan; and
/// [`ComposeError::Inexpressible`] with the reason the sequence is not one
/// migration.
pub fn compose(
    m1: &Migration,
    m2: &Migration,
    s: &Schema,
    t: &Schema,
    u: &Schema,
) -> Result<Migration, ComposeError> {
    compose_with_report(m1, m2, s, t, u).map(|(migration, _report)| migration)
}

/// Compose two migrations and report every entry of `m1` that the composite
/// drops.
///
/// Behaves exactly like [`compose`] but additionally returns a
/// [`ComposeReport`].
///
/// # Errors
///
/// As [`compose`].
pub fn compose_with_report(
    m1: &Migration,
    m2: &Migration,
    s: &Schema,
    t: &Schema,
    u: &Schema,
) -> Result<(Migration, ComposeReport), ComposeError> {
    if let (Some(first_codomain), Some(second_domain)) = (&m1.codomain, &m2.domain)
        && first_codomain != second_domain
    {
        return Err(ComposeError::DomainMismatch {
            first_codomain: first_codomain.to_string(),
            second_domain: second_domain.to_string(),
        });
    }
    let compiled = [
        compile_stage(ComposeStage::First, s, t, m1)?,
        compile_stage(ComposeStage::Second, t, u, m2)?,
    ];
    let plans = [
        plan_stage(ComposeStage::First, s, t, &compiled[0])?,
        plan_stage(ComposeStage::Second, t, u, &compiled[1])?,
    ];
    let first = Stage {
        src: s,
        tgt: t,
        compiled: &compiled[0],
        plan: &plans[0],
    };
    let second = Stage {
        src: t,
        tgt: u,
        compiled: &compiled[1],
        plan: &plans[1],
    };
    let structure = compose_structure(&first, &second)?;
    let hyper_resolver = compose_fans(&first, &second, &structure)?;
    let coercions = compose_coercion_tables(&first, &second, &structure, u)?;

    let mut report = ComposeReport::default();
    report_dropped(&first, &second, &structure, m1, &mut report);
    let (hyper_edge_map, label_map) = compose_labels(m1, m2, &mut report);

    let composed = Migration {
        vertex_map: structure.vertices.clone().into_iter().collect(),
        edge_map: structure.edges.clone().into_iter().collect(),
        hyper_edge_map,
        label_map,
        resolver: structure.resolver.clone().into_iter().collect(),
        hyper_resolver: hyper_resolver.clone(),
        expr_resolvers: compose_expr_resolvers(m1, m2, &second),
        coercions,
        domain: m1.domain.clone(),
        codomain: m2.codomain.clone(),
        severed: structure.severed.clone(),
    };
    check_realized(&composed, &structure, &hyper_resolver, s, u)?;
    Ok((composed, report))
}

/// Compose two compiled migrations, `c1` from `s` to `t` and `c2` from `t` to
/// `u`.
///
/// This is [`compose`] on the compiled form, which has no label maps and no
/// hyper-edge map. A value layer composes when it consists of coercions of
/// nodes' own values, whose terms run one after the other; any other is
/// refused.
///
/// # Errors
///
/// [`ComposeError::NotExecutable`] and [`ComposeError::Inexpressible`], as
/// [`compose`].
pub fn compose_compiled(
    c1: &CompiledMigration,
    c2: &CompiledMigration,
    s: &Schema,
    t: &Schema,
    u: &Schema,
) -> Result<CompiledMigration, ComposeError> {
    let plans = [
        plan_stage(ComposeStage::First, s, t, c1)?,
        plan_stage(ComposeStage::Second, t, u, c2)?,
    ];
    let first = Stage {
        src: s,
        tgt: t,
        compiled: c1,
        plan: &plans[0],
    };
    let second = Stage {
        src: t,
        tgt: u,
        compiled: c2,
        plan: &plans[1],
    };
    let structure = compose_structure(&first, &second)?;
    let hyper_resolver = compose_fans(&first, &second, &structure)?;
    let op_term_assignments = compose_assignments(&first, &second, &structure)?;
    Ok(CompiledMigration {
        surviving_verts: structure.vertices.values().cloned().collect(),
        surviving_edges: structure.edges.values().cloned().collect(),
        vertex_remap: structure.vertices.into_iter().collect(),
        edge_remap: structure.edges.into_iter().collect(),
        resolver: structure.resolver.into_iter().collect(),
        hyper_resolver,
        field_transforms: HashMap::new(),
        conditional_survival: HashMap::new(),
        op_term_assignments,
        expansion_path: HashMap::new(),
        severed: structure.severed,
    })
}

fn compile_stage(
    stage: ComposeStage,
    src: &Schema,
    tgt: &Schema,
    migration: &Migration,
) -> Result<CompiledMigration, ComposeError> {
    crate::compile(src, tgt, migration).map_err(|source| ComposeError::NotCompilable {
        stage,
        source: Box::new(source),
    })
}

fn plan_stage(
    stage: ComposeStage,
    src: &Schema,
    tgt: &Schema,
    compiled: &CompiledMigration,
) -> Result<RestrictPlan, ComposeError> {
    RestrictPlan::compile(src, tgt, compiled).map_err(|source| ComposeError::NotExecutable {
        stage,
        source: Box::new(source),
    })
}

/// The entries of `m1` that the composite drops.
fn report_dropped(
    first: &Stage<'_>,
    second: &Stage<'_>,
    structure: &Structure,
    m1: &Migration,
    report: &mut ComposeReport,
) {
    let mut vertices: Vec<&Name> = m1.vertex_map.keys().collect();
    vertices.sort_unstable();
    report.dropped_vertices = vertices
        .into_iter()
        .filter(|v| !structure.vertices.contains_key(*v))
        .cloned()
        .collect();
    let mut edges: Vec<&Edge> = m1.edge_map.keys().collect();
    edges.sort_unstable();
    report.dropped_edges = edges
        .into_iter()
        .filter(|e| first.vertex(&e.src).is_some() && first.vertex(&e.tgt).is_some())
        .filter(|e| !structure.edges.contains_key(*e))
        .cloned()
        .collect();
    let mut keys: Vec<(&(Name, Name), &Edge)> = m1.resolver.iter().collect();
    keys.sort_unstable();
    report.dropped_resolver_keys = keys
        .into_iter()
        .filter(|((a, b), edge)| {
            second.vertex(a).is_none()
                || second.vertex(b).is_none()
                || !matches!(
                    second.plan.edge_image.fate(edge),
                    Some(panproto_inst::EdgeFate::Keep(_))
                )
        })
        .map(|(key, _)| key.clone())
        .collect();
}

/// The hyper-edge map and the label map of the composite. A hyper-edge is
/// mapped when both migrations map it, and a label of a mapped hyper-edge is
/// renamed by both.
#[allow(clippy::type_complexity)]
fn compose_labels(
    m1: &Migration,
    m2: &Migration,
    report: &mut ComposeReport,
) -> (HashMap<Name, Name>, HashMap<(Name, Name), Name>) {
    let mut hyper_edge_map = HashMap::new();
    let mut label_map = HashMap::new();
    let mut hyper_edges: Vec<(&Name, &Name)> = m1.hyper_edge_map.iter().collect();
    hyper_edges.sort_unstable();
    for (source, middle) in hyper_edges {
        let Some(target) = m2.hyper_edge_map.get(middle) else {
            report.dropped_hyper_edges.push(source.clone());
            continue;
        };
        hyper_edge_map.insert(source.clone(), target.clone());
        let mut renamed: std::collections::BTreeSet<&Name> = m1
            .label_map
            .keys()
            .filter(|(hyper_edge, _)| hyper_edge == source)
            .map(|(_, label)| label)
            .collect();
        renamed.extend(
            m2.label_map
                .keys()
                .filter(|(hyper_edge, label)| {
                    hyper_edge == middle
                        && !m1.label_map.contains_key(&(source.clone(), label.clone()))
                })
                .map(|(_, label)| label),
        );
        for label in renamed {
            let key = (source.clone(), label.clone());
            let at_middle = m1.label_map.get(&key).unwrap_or(label);
            let last = m2
                .label_map
                .get(&(middle.clone(), at_middle.clone()))
                .unwrap_or(at_middle);
            label_map.insert(key, last.clone());
        }
    }
    let mut labels: Vec<&(Name, Name)> = m1.label_map.keys().collect();
    labels.sort_unstable();
    report.dropped_labels = labels
        .into_iter()
        .filter(|(hyper_edge, _)| !hyper_edge_map.contains_key(hyper_edge))
        .cloned()
        .collect();
    (hyper_edge_map, label_map)
}

/// The expression resolvers of the composite, keyed by final anchors: those of
/// `m1` whose key `m2` keeps, and those of `m2`, which win.
fn compose_expr_resolvers(
    m1: &Migration,
    m2: &Migration,
    second: &Stage<'_>,
) -> HashMap<(Name, Name), Expr> {
    let mut composed = HashMap::new();
    for ((a, b), expr) in &m1.expr_resolvers {
        if let (Some(a), Some(b)) = (second.vertex(a), second.vertex(b)) {
            composed.insert((a.clone(), b.clone()), expr.clone());
        }
    }
    for (key, expr) in &m2.expr_resolvers {
        composed.insert(key.clone(), expr.clone());
    }
    composed
}

/// The single coercion a stage runs at a vertex, as its compiled form states
/// it.
fn stage_coercion(stage: &Stage<'_>, vertex: &Name) -> Option<CoercionSpec> {
    stage
        .compiled
        .op_term_assignments
        .get(vertex)?
        .iter()
        .find_map(|assignment| match assignment {
            TermAssignment::Compute {
                term,
                inverse,
                coercion_class,
                ..
            } => Some(CoercionSpec {
                forward: term.clone(),
                inverse: inverse.clone(),
                class: *coercion_class,
            }),
            _ => None,
        })
}

/// Refuse a first stage that computes values at a vertex the second drops.
fn refuse_coercion_before_drop(
    first: &Stage<'_>,
    structure: &Structure,
) -> Result<(), ComposeRefusal> {
    let mut vertices: Vec<&Name> = first
        .compiled
        .op_term_assignments
        .iter()
        .filter(|(vertex, terms)| !terms.is_empty() && first.vertex(vertex).is_some())
        .map(|(vertex, _)| vertex)
        .collect();
    vertices.sort_unstable();
    vertices
        .into_iter()
        .find(|vertex| !structure.vertices.contains_key(*vertex))
        .map_or(Ok(()), |vertex| {
            Err(ComposeRefusal::CoercionBeforeDrop {
                vertex: vertex.to_string(),
            })
        })
}

/// The coercions of the composite.
///
/// At a kept vertex that one stage coerces, that stage's coercion; at one that
/// both coerce, the second's term applied to the first's. A vertex that
/// neither coerces, and for whose kinds the final schema registers a coercion,
/// is refused: compiling the composite would apply it.
fn compose_coercion_tables(
    first: &Stage<'_>,
    second: &Stage<'_>,
    structure: &Structure,
    u: &Schema,
) -> Result<HashMap<Name, CoercionSpec>, ComposeRefusal> {
    refuse_coercion_before_drop(first, structure)?;
    let mut composed = HashMap::new();
    for (vertex, image) in &structure.vertices {
        let middle = first.vertex(vertex).unwrap_or(vertex);
        let spec = match (
            stage_coercion(first, vertex),
            stage_coercion(second, middle),
        ) {
            (Some(one), Some(other)) => {
                if !substitution_is_exact(&one.forward, &other.forward) {
                    return Err(ComposeRefusal::CoercionNotComposable {
                        vertex: vertex.to_string(),
                    });
                }
                Some(compose_coercions(&one, &other))
            }
            (Some(spec), None) | (None, Some(spec)) => {
                if reads_the_instance(&spec.forward) && stage_coercion(first, vertex).is_none() {
                    return Err(ComposeRefusal::CoercionNotComposable {
                        vertex: vertex.to_string(),
                    });
                }
                Some(spec)
            }
            (None, None) => None,
        };
        if let Some(spec) = spec {
            composed.insert(vertex.clone(), spec);
        } else if let (Some(source), Some(target)) = (first.src.vertex(vertex), u.vertex(image))
            && source.kind != target.kind
            && u.coercions
                .contains_key(&(source.kind.clone(), target.kind.clone()))
        {
            return Err(ComposeRefusal::InferredCoercion {
                vertex: vertex.to_string(),
            });
        }
    }
    Ok(composed)
}

/// The op-to-term assignments of the composite of two compiled stages: at each
/// kept vertex the first's and then the second's.
fn compose_assignments(
    first: &Stage<'_>,
    second: &Stage<'_>,
    structure: &Structure,
) -> Result<HashMap<Name, Vec<TermAssignment>>, ComposeRefusal> {
    for (stage, which) in [(first, ComposeStage::First), (second, ComposeStage::Second)] {
        let coerces = |assignment: &TermAssignment| {
            matches!(
                assignment,
                TermAssignment::Compute { target, scope: TermScope::Field, term, .. }
                    if target == COERCION_INPUT
                        && (which == ComposeStage::First || !reads_the_instance(term))
            )
        };
        let mut offending: Vec<&Name> = stage
            .compiled
            .field_transforms
            .iter()
            .filter(|(_, transforms)| !transforms.is_empty())
            .map(|(vertex, _)| vertex)
            .chain(
                stage
                    .compiled
                    .op_term_assignments
                    .iter()
                    .filter(|(_, terms)| !terms.iter().all(coerces))
                    .map(|(vertex, _)| vertex),
            )
            .collect();
        offending.sort_unstable();
        if let Some(vertex) = offending.first() {
            return Err(ComposeRefusal::ValueLayer {
                stage: which,
                vertex: vertex.to_string(),
            });
        }
    }
    refuse_coercion_before_drop(first, structure)?;
    let mut composed = HashMap::new();
    for vertex in structure.vertices.keys() {
        let middle = first.vertex(vertex).unwrap_or(vertex);
        let terms: Vec<TermAssignment> = first
            .compiled
            .op_term_assignments
            .get(vertex)
            .into_iter()
            .chain(second.compiled.op_term_assignments.get(middle))
            .flatten()
            .cloned()
            .collect();
        if !terms.is_empty() {
            composed.insert(vertex.clone(), terms);
        }
    }
    Ok(composed)
}

/// Whether `expr` reads the instance around the node it is evaluated at.
fn reads_the_instance(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_) | Expr::Lit(_) => false,
        Expr::Lam(_, body) | Expr::Field(body, _) => reads_the_instance(body),
        Expr::App(f, x) | Expr::Index(f, x) => reads_the_instance(f) || reads_the_instance(x),
        Expr::Record(fields) => fields.iter().any(|(_, e)| reads_the_instance(e)),
        Expr::List(items) => items.iter().any(reads_the_instance),
        Expr::Match { scrutinee, arms } => {
            reads_the_instance(scrutinee) || arms.iter().any(|(_, e)| reads_the_instance(e))
        }
        Expr::Let { value, body, .. } => reads_the_instance(value) || reads_the_instance(body),
        Expr::Builtin(op, args) => {
            matches!(
                op,
                BuiltinOp::Edge
                    | BuiltinOp::Children
                    | BuiltinOp::HasEdge
                    | BuiltinOp::EdgeCount
                    | BuiltinOp::Anchor
                    | BuiltinOp::Edges
            ) || args.iter().any(reads_the_instance)
        }
    }
}

/// Whether evaluating `second` with `first` substituted for its input is
/// evaluating `first`, writing the result as a value, and evaluating `second`
/// on it: `second` reads its input and nothing else, and evaluates it whatever
/// it is, and the result of `first` is a scalar, or a list of such, which a
/// value holds exactly.
fn substitution_is_exact(first: &Expr, second: &Expr) -> bool {
    panproto_expr::free_vars(second)
        .iter()
        .all(|name| &**name == COERCION_INPUT)
        && !reads_the_instance(second)
        && evaluates_input(second)
        && is_exact_value(first)
}

/// Whether evaluating `expr` always evaluates its input.
fn evaluates_input(expr: &Expr) -> bool {
    match expr {
        Expr::Var(name) => &**name == COERCION_INPUT,
        Expr::Lit(_) | Expr::Lam(..) => false,
        Expr::Field(body, _) => evaluates_input(body),
        Expr::App(f, x) | Expr::Index(f, x) => evaluates_input(f) || evaluates_input(x),
        Expr::Record(fields) => fields.iter().any(|(_, e)| evaluates_input(e)),
        Expr::List(items) => items.iter().any(evaluates_input),
        Expr::Match { scrutinee, .. } => evaluates_input(scrutinee),
        Expr::Let { name, value, body } => {
            evaluates_input(value) || (&**name != COERCION_INPUT && evaluates_input(body))
        }
        Expr::Builtin(op, args) => {
            args.len() == op.arity()
                && !matches!(
                    op,
                    BuiltinOp::Map
                        | BuiltinOp::Filter
                        | BuiltinOp::Fold
                        | BuiltinOp::FlatMap
                        | BuiltinOp::Range
                )
                && args.iter().any(evaluates_input)
        }
    }
}

/// Whether the literal `expr` evaluates to is the literal of the value it is
/// written as, read off its form.
fn is_exact_value(expr: &Expr) -> bool {
    match expr {
        Expr::Var(name) => &**name == COERCION_INPUT,
        Expr::Lit(literal) => is_exact_literal(literal),
        Expr::List(items) => items.iter().all(is_exact_value),
        Expr::Match { arms, .. } => arms.iter().all(|(pattern, body)| {
            matches!(pattern, Pattern::Wildcard | Pattern::Lit(_)) && is_exact_value(body)
        }),
        Expr::Builtin(op, args) => args.len() == op.arity() && has_scalar_result(*op),
        Expr::Lam(..)
        | Expr::App(..)
        | Expr::Record(_)
        | Expr::Field(..)
        | Expr::Index(..)
        | Expr::Let { .. } => false,
    }
}

fn is_exact_literal(literal: &Literal) -> bool {
    match literal {
        Literal::Record(_) | Literal::Closure { .. } => false,
        Literal::List(items) => items.iter().all(is_exact_literal),
        _ => true,
    }
}

/// Whether a builtin given all its arguments evaluates to a scalar.
const fn has_scalar_result(op: BuiltinOp) -> bool {
    matches!(
        op,
        BuiltinOp::Sub
            | BuiltinOp::Mul
            | BuiltinOp::Div
            | BuiltinOp::Mod
            | BuiltinOp::Neg
            | BuiltinOp::Abs
            | BuiltinOp::Floor
            | BuiltinOp::Ceil
            | BuiltinOp::Round
            | BuiltinOp::Eq
            | BuiltinOp::Neq
            | BuiltinOp::Lt
            | BuiltinOp::Lte
            | BuiltinOp::Gt
            | BuiltinOp::Gte
            | BuiltinOp::And
            | BuiltinOp::Or
            | BuiltinOp::Not
            | BuiltinOp::Upper
            | BuiltinOp::Lower
            | BuiltinOp::Trim
            | BuiltinOp::Replace
            | BuiltinOp::Join
            | BuiltinOp::Length
            | BuiltinOp::Len
            | BuiltinOp::TruncateStr
            | BuiltinOp::IntToFloat
            | BuiltinOp::FloatToInt
            | BuiltinOp::IntToStr
            | BuiltinOp::FloatToStr
            | BuiltinOp::StrToInt
            | BuiltinOp::StrToFloat
            | BuiltinOp::TypeOf
            | BuiltinOp::IsNull
            | BuiltinOp::IsList
            | BuiltinOp::HasField
            | BuiltinOp::ToString
            | BuiltinOp::ParseDecimal
            | BuiltinOp::DecimalToFloat
            | BuiltinOp::Add
    )
}

/// Check that the composite document compiles to the plan its structure
/// states.
fn check_realized(
    composed: &Migration,
    structure: &Structure,
    hyper_resolver: &panproto_inst::HyperResolverTable,
    s: &Schema,
    u: &Schema,
) -> Result<(), ComposeRefusal> {
    let refuse = |detail: String| ComposeRefusal::NotRealized { detail };
    let compiled = crate::compile(s, u, composed).map_err(|e| refuse(e.to_string()))?;
    let stated = CompiledMigration {
        surviving_verts: structure.vertices.values().cloned().collect(),
        vertex_remap: structure.vertices.clone().into_iter().collect(),
        edge_remap: structure.edges.clone().into_iter().collect(),
        resolver: structure.resolver.clone().into_iter().collect(),
        hyper_resolver: hyper_resolver.clone(),
        severed: structure.severed.clone(),
        ..CompiledMigration::default()
    };
    let plan = |migration: &CompiledMigration| {
        RestrictPlan::compile(s, u, migration).map_err(|e| refuse(e.to_string()))
    };
    let (compiled_plan, stated_plan) = (plan(&compiled)?, plan(&stated)?);
    if compiled_plan.edge_image != stated_plan.edge_image {
        return Err(refuse("the images of the edges differ".to_owned()));
    }
    if compiled_plan.contraction != stated_plan.contraction {
        return Err(refuse("the contractions differ".to_owned()));
    }
    if compiled.vertex_remap != stated.vertex_remap
        || compiled.surviving_verts != stated.surviving_verts
    {
        return Err(refuse("the images of the vertices differ".to_owned()));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::redundant_clone)]
mod tests {
    use super::*;
    use panproto_schema::Edge;

    fn edge(src: &str, tgt: &str, kind: &str, name: &str) -> Edge {
        Edge {
            src: src.into(),
            tgt: tgt.into(),
            kind: kind.into(),
            name: Some(name.into()),
        }
    }

    #[test]
    fn compose_relabeling_drop_and_keep_policies() {
        // first: a→b, c→d ; second: b→B (d missing).
        let mut first: HashMap<Name, Name> = HashMap::new();
        first.insert("a".into(), "b".into());
        first.insert("c".into(), "d".into());
        let mut second: HashMap<Name, Name> = HashMap::new();
        second.insert("b".into(), "B".into());

        // Drop: a→B kept, c dropped (its image d is unmapped).
        let drop = compose_relabeling(&first, &second, OnMissing::Drop);
        assert_eq!(drop.map.get("a"), Some(&Name::from("B")));
        assert!(!drop.map.contains_key("c"));
        assert_eq!(drop.dropped, vec![Name::from("c")]);

        // KeepIntermediate: a→B, c→d (identity fallback), nothing dropped.
        let keep = compose_relabeling(&first, &second, OnMissing::KeepIntermediate);
        assert_eq!(keep.map.get("a"), Some(&Name::from("B")));
        assert_eq!(keep.map.get("c"), Some(&Name::from("d")));
        assert_eq!(keep.dropped, Vec::<Name>::new());
    }

    #[test]
    fn compose_identity_identity_is_identity() {
        let e = edge("a", "b", "prop", "x");

        let id_mig = Migration::identity(
            &[Name::from("a"), Name::from("b")],
            std::slice::from_ref(&e),
        );

        let composed = compose(&id_mig, &id_mig);
        assert!(composed.is_ok());
        let c = composed.unwrap_or_else(|_| panic!("compose should succeed"));

        assert_eq!(c.vertex_map.get("a"), Some(&Name::from("a")));
        assert_eq!(c.vertex_map.get("b"), Some(&Name::from("b")));
        assert_eq!(c.edge_map.get(&e), Some(&e));
    }

    #[test]
    fn compose_left_identity() {
        // id ; m = m
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "y");

        let id_mig = Migration::identity(
            &[Name::from("a"), Name::from("b")],
            std::slice::from_ref(&e_ab),
        );

        let m = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let c = compose(&id_mig, &m).unwrap();
        assert_eq!(c.vertex_map.get("a"), Some(&Name::from("c")));
        assert_eq!(c.vertex_map.get("b"), Some(&Name::from("d")));
        assert_eq!(c.edge_map.get(&e_ab), Some(&e_cd));
    }

    #[test]
    fn compose_right_identity() {
        // m ; id = m
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "y");

        let m = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let id_mig = Migration::identity(
            &[Name::from("c"), Name::from("d")],
            std::slice::from_ref(&e_cd),
        );

        let c = compose(&m, &id_mig).unwrap();
        assert_eq!(c.vertex_map.get("a"), Some(&Name::from("c")));
        assert_eq!(c.vertex_map.get("b"), Some(&Name::from("d")));
        assert_eq!(c.edge_map.get(&e_ab), Some(&e_cd));
    }

    #[test]
    fn compose_associativity() {
        // (m1 ; m2) ; m3 = m1 ; (m2 ; m3)
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "x");
        let e_ef = edge("e", "f", "prop", "x");
        let e_gh = edge("g", "h", "prop", "x");

        let m1 = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let m2 = Migration {
            vertex_map: HashMap::from([("c".into(), "e".into()), ("d".into(), "f".into())]),
            edge_map: HashMap::from([(e_cd.clone(), e_ef.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let m3 = Migration {
            vertex_map: HashMap::from([("e".into(), "g".into()), ("f".into(), "h".into())]),
            edge_map: HashMap::from([(e_ef, e_gh)]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let left = compose(&compose(&m1, &m2).unwrap(), &m3).unwrap();
        let right = compose(&m1, &compose(&m2, &m3).unwrap()).unwrap();

        assert_eq!(left.vertex_map, right.vertex_map);
        assert_eq!(left.edge_map, right.edge_map);
    }

    #[test]
    fn compose_associativity_with_resolver() {
        // Verify associativity holds when resolvers are involved.
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "x");
        let e_ef = edge("e", "f", "prop", "x");
        let e_gh = edge("g", "h", "prop", "x");

        // m1 has a resolver in G2 space (target of m1)
        let resolver_edge = edge("c", "d", "ref", "r");
        let resolver_edge_g3 = edge("e", "f", "ref", "r");
        let resolver_edge_g4 = edge("g", "h", "ref", "r");

        let m1 = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::from([(("c".into(), "d".into()), resolver_edge.clone())]),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let m2 = Migration {
            vertex_map: HashMap::from([("c".into(), "e".into()), ("d".into(), "f".into())]),
            edge_map: HashMap::from([
                (e_cd.clone(), e_ef.clone()),
                (resolver_edge.clone(), resolver_edge_g3.clone()),
            ]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let m3 = Migration {
            vertex_map: HashMap::from([("e".into(), "g".into()), ("f".into(), "h".into())]),
            edge_map: HashMap::from([
                (e_ef.clone(), e_gh.clone()),
                (resolver_edge_g3.clone(), resolver_edge_g4.clone()),
            ]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let left = compose(&compose(&m1, &m2).unwrap(), &m3).unwrap();
        let right = compose(&m1, &compose(&m2, &m3).unwrap()).unwrap();

        assert_eq!(left.vertex_map, right.vertex_map);
        assert_eq!(left.edge_map, right.edge_map);
        assert_eq!(left.resolver, right.resolver);
        // The composed resolver should map (g, h) -> resolver_edge_g4
        assert_eq!(
            left.resolver.get(&("g".into(), "h".into())),
            Some(&resolver_edge_g4),
        );
    }

    #[test]
    fn compose_drops_vertex() {
        // m2 drops a vertex that m1 maps to
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "x");

        let m1 = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        // m2 only maps "c", dropping "d"
        let m2 = Migration {
            vertex_map: HashMap::from([("c".into(), "e".into())]),
            edge_map: HashMap::new(),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let c = compose(&m1, &m2).unwrap();
        assert_eq!(c.vertex_map.len(), 1);
        assert_eq!(c.vertex_map.get("a"), Some(&Name::from("e")));
        assert!(!c.vertex_map.contains_key("b"));
    }

    #[test]
    fn compose_rejects_domain_mismatch() {
        // m1: G1 -> G2, m2: G2b -> G3 with G2 != G2b.
        let mut m1 = Migration::empty();
        m1.domain = Some(Name::from("G1"));
        m1.codomain = Some(Name::from("G2"));
        let mut m2 = Migration::empty();
        m2.domain = Some(Name::from("G2b"));
        m2.codomain = Some(Name::from("G3"));

        let err = compose(&m1, &m2).unwrap_err();
        assert!(matches!(err, ComposeError::DomainMismatch { .. }));

        // Matching endpoints compose, carrying m1.domain and m2.codomain.
        m2.domain = Some(Name::from("G2"));
        let composed = compose(&m1, &m2).unwrap();
        assert_eq!(composed.domain, Some(Name::from("G1")));
        assert_eq!(composed.codomain, Some(Name::from("G3")));

        // Absent endpoints preserve the permissive behavior.
        assert!(compose(&Migration::empty(), &Migration::empty()).is_ok());
    }

    #[test]
    fn deserialize_migration_without_endpoints() {
        // A serialized migration lacking the `domain`/`codomain` fields
        // still deserializes, defaulting both to None (serde back-compat).
        let mut m = Migration::empty();
        m.vertex_map.insert("a".into(), "b".into());
        m.domain = Some(Name::from("G1"));
        m.codomain = Some(Name::from("G2"));

        let mut value: serde_json::Value = serde_json::to_value(&m).unwrap();
        let obj = value.as_object_mut().unwrap();
        obj.remove("domain");
        obj.remove("codomain");
        let text = serde_json::to_string(&value).unwrap();

        let restored: Migration = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.domain, None);
        assert_eq!(restored.codomain, None);
        assert_eq!(restored.vertex_map.get("a"), Some(&Name::from("b")));
    }

    #[test]
    fn compose_reports_dropped_entries() {
        // m2 omits the vertex m1 maps "b" to, so the composed map drops it.
        let e_ab = edge("a", "b", "prop", "x");
        let e_cd = edge("c", "d", "prop", "x");

        let m1 = Migration {
            vertex_map: HashMap::from([("a".into(), "c".into()), ("b".into(), "d".into())]),
            edge_map: HashMap::from([(e_ab.clone(), e_cd.clone())]),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };
        // m2 maps only "c", dropping "d" and the edge c->d.
        let m2 = Migration {
            vertex_map: HashMap::from([("c".into(), "e".into())]),
            edge_map: HashMap::new(),
            hyper_edge_map: HashMap::new(),
            label_map: HashMap::new(),
            resolver: HashMap::new(),
            hyper_resolver: HashMap::new(),
            expr_resolvers: HashMap::new(),
            coercions: HashMap::new(),
            domain: None,
            codomain: None,
            severed: std::collections::BTreeSet::new(),
        };

        let (composed, report) = compose_with_report(&m1, &m2).unwrap();
        assert!(!composed.vertex_map.contains_key("b"));
        assert!(report.dropped_vertices.contains(&Name::from("b")));
        assert!(report.dropped_edges.contains(&e_ab));
        assert!(!report.is_empty());
    }

    #[test]
    fn compose_label_map_drops_removed_hyper_edge() {
        // m1 relabels (he, a) -> b on hyper-edge he; m2 drops he.
        let mut m1 = Migration::empty();
        m1.hyper_edge_map.insert("he".into(), "he".into());
        m1.label_map
            .insert(("he".into(), "a".into()), Name::from("b"));

        let m2 = Migration::empty(); // drops he: not in hyper_edge_map.

        let (composed, report) = compose_with_report(&m1, &m2).unwrap();
        assert!(
            !composed
                .label_map
                .keys()
                .any(|(he, _)| he == &Name::from("he")),
            "label entry keyed by dropped hyper-edge must not survive"
        );
        assert!(
            report
                .dropped_labels
                .contains(&(Name::from("he"), Name::from("a")))
        );
    }

    #[test]
    fn compose_label_map_chains_relabels() {
        // m1 relabels (he, a) -> b; m2 further relabels (he, b) -> c.
        let mut m1 = Migration::empty();
        m1.hyper_edge_map.insert("he".into(), "he".into());
        m1.label_map
            .insert(("he".into(), "a".into()), Name::from("b"));

        let mut m2 = Migration::empty();
        m2.hyper_edge_map.insert("he".into(), "he".into());
        m2.label_map
            .insert(("he".into(), "b".into()), Name::from("c"));

        let composed = compose(&m1, &m2).unwrap();
        assert_eq!(
            composed.label_map.get(&("he".into(), "a".into())),
            Some(&Name::from("c"))
        );
    }
}
