//! A differential probe of [`decide_equation`] on random theories, against
//! two comparison points: deciding by normal forms under the laws, and a
//! search for small counter-models.
//!
//! Each case draws, from a fixed seed, a theory of one sort `S` with the
//! constants `c`, `d`, the unary `f`, `g` and the binary `m`, carrying one
//! to three equations and up to two directed equations of depth at most 2
//! over the variables `x`, `y`, and a goal equation of depth at most 3. It
//! decides the goal three ways:
//!
//! - *rewriting*: normalize both sides by the directed equations, then by
//!   every directed equation and every equation in both orientations, at
//!   most 512 single steps each and a depth at most 64 past the deepest
//!   rule side and the term, and compare the normal forms, answering not
//!   derivable when both normalizations end and the forms differ, and
//!   `Unknown` when the forms differ and a normalization stopped at its
//!   step or depth bound. A term
//!   past 20,000 symbols, or a rule whose left side is a variable, stops
//!   it as `Outgrows`: the rewriting would not end in bounded memory.
//! - *saturation*: [`decide_equation`] with a budget of 512.
//! - *small models*: a depth-first search of every interpretation over 1,
//!   2 and 3 elements, abandoning a partial table as soon as a law fails,
//!   for a model of the laws in which the goal fails, within a node budget.
//!
//! A derivation by saturation is a proof, so a rewriting `NotDerivable`
//! that saturation derives is a wrong verdict of the rewriting. A small
//! counter-model is a disproof, so it refutes a derivable verdict. The
//! probe fails on any saturation verdict a comparison point contradicts:
//! derivable with a small counter-model, or not derivable where rewriting
//! joined the normal forms. It tallies every pair of verdicts, a
//! saturation `NotDerivable` or `Unknown` split by whether the
//! small-model search finds a counter-model,
//! and compares the tally with the pinned table for the number of cases
//! run.
//!
//! The number of cases is `PROBE_N`, 300 by default; the pinned tables are
//! for 300 and 3,000 cases, and another count prints its tally without a
//! comparison. Run it with
//!
//! ```text
//! PROBE_N=3000 cargo nextest run -p panproto-gat --test equation_decision_probe --no-capture
//! ```
//!
//! The 3,000-case table:
//!
//! ```text
//!    126  rewriting Derivable, saturation Derivable
//!     72  rewriting NotDerivable (rewriting wrong), saturation Derivable
//!    506  rewriting NotDerivable, saturation NotDerivable, a small counter-model exists
//!      2  rewriting NotDerivable, saturation NotDerivable, no small counter-model found
//!      3  rewriting NotDerivable, saturation Unknown, no small counter-model found
//!   1276  rewriting Outgrows, saturation Derivable
//!    214  rewriting Outgrows, saturation NotDerivable, a small counter-model exists
//!    119  rewriting Outgrows, saturation Unknown, no small counter-model found
//!    128  rewriting Unknown, saturation Derivable
//!    540  rewriting Unknown, saturation NotDerivable, a small counter-model exists
//!      4  rewriting Unknown, saturation Unknown, a small counter-model exists
//!     10  rewriting Unknown, saturation Unknown, no small counter-model found
//! ```
//!
//! Of the 583 rewriting `NotDerivable` verdicts, 72 are wrong: saturation
//! derives the equation. No saturation verdict is contradicted. Of the
//! 136 saturation `Unknown` verdicts, 4 have a counter-model of at most
//! three elements that the probe's search finds and the counter-model
//! search of [`decide_equation`] does not reach within
//! `COUNTER_MODEL_STEPS`: they stay undecided, which is sound, and the
//! probe prints them. The two saturation `NotDerivable` verdicts without
//! a small counter-model rest on a saturated e-graph, a finite model of
//! more than three elements.
//!
//! The process runs under a global allocator that refuses every
//! allocation past [`LIMIT`] bytes held at once, so the rewriting's growth
//! and every search stay within it.

use std::alloc::System;
use std::collections::BTreeMap;

use cap::Cap;
use panproto_gat::{
    Derivability, DirectedEquation, Equation, Operation, Sort, Term, Theory,
    alpha_equivalent_equation, decide_equation, normalize_with_status,
};

#[global_allocator]
static ALLOCATOR: Cap<System> = Cap::new(System, usize::MAX);

/// The most bytes the probe may hold at once.
const LIMIT: usize = 1024 * 1024 * 1024;

/// The seed of the case stream.
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// The default number of cases.
const DEFAULT_CASES: usize = 300;

/// The single steps each rewriting normalization may take.
const REWRITE_STEPS: usize = 512;

/// The depth a rewritten term may reach past its rules' sides and itself.
const DEPTH_HEADROOM: usize = 64;

/// The size past which a rewritten term counts as growing without bound.
const SIZE_GUARD: usize = 20_000;

/// The nodes a small-model search may visit to confirm a refutation.
const REFUTATION_NODES: usize = 300_000;

/// The nodes a small-model search may visit to look for a counter-model to
/// a derivable verdict.
const DERIVATION_NODES: usize = 20_000;

/// The pinned tally for each case count.
const PINNED: &[(usize, &[(&str, usize)])] = &[
    (
        300,
        &[
            ("rewriting Derivable, saturation Derivable", 14),
            (
                "rewriting NotDerivable (rewriting wrong), saturation Derivable",
                8,
            ),
            (
                "rewriting NotDerivable, saturation NotDerivable, a small counter-model exists",
                57,
            ),
            ("rewriting Outgrows, saturation Derivable", 132),
            (
                "rewriting Outgrows, saturation NotDerivable, a small counter-model exists",
                20,
            ),
            (
                "rewriting Outgrows, saturation Unknown, no small counter-model found",
                10,
            ),
            ("rewriting Unknown, saturation Derivable", 7),
            (
                "rewriting Unknown, saturation NotDerivable, a small counter-model exists",
                52,
            ),
        ],
    ),
    (
        3000,
        &[
            ("rewriting Derivable, saturation Derivable", 126),
            (
                "rewriting NotDerivable (rewriting wrong), saturation Derivable",
                72,
            ),
            (
                "rewriting NotDerivable, saturation NotDerivable, a small counter-model exists",
                506,
            ),
            (
                "rewriting NotDerivable, saturation NotDerivable, no small counter-model found",
                2,
            ),
            (
                "rewriting NotDerivable, saturation Unknown, no small counter-model found",
                3,
            ),
            ("rewriting Outgrows, saturation Derivable", 1276),
            (
                "rewriting Outgrows, saturation NotDerivable, a small counter-model exists",
                214,
            ),
            (
                "rewriting Outgrows, saturation Unknown, no small counter-model found",
                119,
            ),
            ("rewriting Unknown, saturation Derivable", 128),
            (
                "rewriting Unknown, saturation NotDerivable, a small counter-model exists",
                540,
            ),
            (
                "rewriting Unknown, saturation Unknown, a small counter-model exists",
                4,
            ),
            (
                "rewriting Unknown, saturation Unknown, no small counter-model found",
                10,
            ),
        ],
    ),
];

// ─── random theories ───────────────────────────────────────────────────

/// An xorshift stream.
struct Stream(u64);

impl Stream {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }
}

const OPERATIONS: [(&str, usize); 5] = [("c", 0), ("d", 0), ("f", 1), ("g", 1), ("m", 2)];

fn random_term(stream: &mut Stream, depth: usize, variables: &[&str]) -> Term {
    if depth == 0 || stream.below(3) == 0 {
        if !variables.is_empty() && stream.below(2) == 0 {
            return Term::var(variables[stream.below(variables.len())]);
        }
        return Term::constant(OPERATIONS[stream.below(2)].0);
    }
    let (name, arity) = OPERATIONS[2 + stream.below(3)];
    Term::app(
        name,
        (0..arity)
            .map(|_| random_term(stream, depth - 1, variables))
            .collect(),
    )
}

fn same(a: &Term, b: &Term) -> bool {
    alpha_equivalent_equation(a, b, a, a)
}

/// A law of depth at most 2 whose sides differ.
fn random_law(stream: &mut Stream) -> (Term, Term) {
    loop {
        let lhs = random_term(stream, 2, &["x", "y"]);
        let rhs = random_term(stream, 2, &["x", "y"]);
        if !same(&lhs, &rhs) {
            return (lhs, rhs);
        }
    }
}

fn identity() -> panproto_expr::Expr {
    panproto_expr::Expr::Var("x".into())
}

/// One case: the theory, its laws as pairs, and the goal.
struct Case {
    theory: Theory,
    laws: Vec<(Term, Term)>,
    goal: (Term, Term),
}

fn random_case(stream: &mut Stream) -> Case {
    let equations: Vec<Equation> = (0..=stream.below(3))
        .map(|k| {
            let (lhs, rhs) = random_law(stream);
            Equation::new(format!("e{k}"), lhs, rhs)
        })
        .collect();
    let directed: Vec<DirectedEquation> = (0..stream.below(3))
        .map(|k| {
            let (lhs, rhs) = random_law(stream);
            DirectedEquation::new(format!("r{k}"), lhs, rhs, identity())
        })
        .collect();
    let laws = equations
        .iter()
        .map(|e| (e.lhs.clone(), e.rhs.clone()))
        .chain(directed.iter().map(|d| (d.lhs.clone(), d.rhs.clone())))
        .collect();
    let theory = Theory::full(
        "T",
        Vec::new(),
        vec![Sort::simple("S")],
        vec![
            Operation::nullary("c", "S"),
            Operation::nullary("d", "S"),
            Operation::unary("f", "x", "S", "S"),
            Operation::unary("g", "x", "S", "S"),
            Operation::new(
                "m",
                vec![("a".into(), "S".into()), ("b".into(), "S".into())],
                "S",
            ),
        ],
        equations,
        directed,
        Vec::new(),
    );
    let goal = (
        random_term(stream, 3, &["x", "y"]),
        random_term(stream, 3, &["x", "y"]),
    );
    Case { theory, laws, goal }
}

// ─── rewriting ─────────────────────────────────────────────────────────

/// A verdict of the rewriting comparison point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rewriting {
    Derivable,
    NotDerivable,
    Unknown,
    Outgrows,
}

fn depth(term: &Term) -> usize {
    match term {
        Term::App { args, .. } => 1 + args.iter().map(depth).max().unwrap_or(0),
        _ => 1,
    }
}

fn size(term: &Term) -> usize {
    match term {
        Term::App { args, .. } => 1 + args.iter().map(size).sum::<usize>(),
        _ => 1,
    }
}

/// `term` normalized by `rules`, at most [`REWRITE_STEPS`] single steps
/// and [`DEPTH_HEADROOM`] levels past the deepest rule side and `term`,
/// with whether it is still reducible; `None` past [`SIZE_GUARD`].
fn normalize(term: &Term, rules: &[DirectedEquation]) -> Option<(Term, bool)> {
    let limit = rules
        .iter()
        .map(|rule| depth(&rule.lhs).max(depth(&rule.rhs)))
        .fold(depth(term), usize::max)
        + DEPTH_HEADROOM;
    let mut current = term.clone();
    for _ in 0..REWRITE_STEPS {
        let (next, reduced) = normalize_with_status(&current, rules, 1);
        if !reduced {
            return Some((next, false));
        }
        if size(&next) > SIZE_GUARD {
            return None;
        }
        if depth(&next) > limit {
            return Some((next, true));
        }
        current = next;
    }
    Some((current, true))
}

/// Compare the normal forms of the two sides under `rules`: `Ok(true)`
/// when they agree, `Ok(false)` when both end and differ.
fn joined(lhs: &Term, rhs: &Term, rules: &[DirectedEquation]) -> Result<bool, Rewriting> {
    if rules.iter().any(|rule| matches!(rule.lhs, Term::Var(_))) {
        return Err(Rewriting::Outgrows);
    }
    let (a, a_open) = normalize(lhs, rules).ok_or(Rewriting::Outgrows)?;
    let (b, b_open) = normalize(rhs, rules).ok_or(Rewriting::Outgrows)?;
    if same(&a, &b) {
        Ok(true)
    } else if a_open || b_open {
        Err(Rewriting::Unknown)
    } else {
        Ok(false)
    }
}

fn rewriting(case: &Case) -> Rewriting {
    let (lhs, rhs) = &case.goal;
    if same(lhs, rhs) {
        return Rewriting::Derivable;
    }
    match joined(lhs, rhs, &case.theory.directed_eqs) {
        Ok(true) => return Rewriting::Derivable,
        Ok(false) => {}
        Err(stop) => return stop,
    }
    let mut rules = case.theory.directed_eqs.clone();
    for e in &case.theory.eqs {
        rules.push(DirectedEquation::new(
            format!("{}_forward", e.name),
            e.lhs.clone(),
            e.rhs.clone(),
            identity(),
        ));
        rules.push(DirectedEquation::new(
            format!("{}_backward", e.name),
            e.rhs.clone(),
            e.lhs.clone(),
            identity(),
        ));
    }
    match joined(lhs, rhs, &rules) {
        Ok(true) => Rewriting::Derivable,
        Ok(false) => Rewriting::NotDerivable,
        Err(stop) => stop,
    }
}

// ─── small models ──────────────────────────────────────────────────────

/// A partial interpretation over `n` elements: `c`, `d`, then `f`, `g`
/// and `m` by argument, `None` until filled.
struct Table {
    n: usize,
    cells: Vec<Option<usize>>,
}

impl Table {
    fn value(&self, term: &Term, elements: [usize; 2]) -> Option<usize> {
        match term {
            Term::Var(v) => Some(elements[usize::from(&**v != "x")]),
            Term::App { op, args } => {
                let mut values = [0; 2];
                for (slot, arg) in values.iter_mut().zip(args) {
                    *slot = self.value(arg, elements)?;
                }
                let n = self.n;
                let cell = match &**op {
                    "c" => 0,
                    "d" => 1,
                    "f" => 2 + values[0],
                    "g" => 2 + n + values[0],
                    _ => 2 + 2 * n + values[0] * n + values[1],
                };
                self.cells[cell]
            }
            _ => None,
        }
    }

    /// Whether some elements give both sides values, and different ones.
    fn breaks(&self, (lhs, rhs): (&Term, &Term)) -> bool {
        (0..self.n).any(|x| {
            (0..self.n).any(|y| {
                matches!(
                    (self.value(lhs, [x, y]), self.value(rhs, [x, y])),
                    (Some(a), Some(b)) if a != b
                )
            })
        })
    }
}

/// Whether a model of `laws` over 1, 2 or 3 elements breaks `goal`, found
/// within `nodes` partial tables.
fn small_counter_model(laws: &[(Term, Term)], goal: &(Term, Term), mut nodes: usize) -> bool {
    fn fill(
        table: &mut Table,
        next: usize,
        laws: &[(Term, Term)],
        goal: &(Term, Term),
        nodes: &mut usize,
    ) -> bool {
        if *nodes == 0 {
            return false;
        }
        *nodes -= 1;
        if laws.iter().any(|(l, r)| table.breaks((l, r))) {
            return false;
        }
        if next == table.cells.len() {
            return table.breaks((&goal.0, &goal.1));
        }
        for value in 0..table.n {
            table.cells[next] = Some(value);
            if fill(table, next + 1, laws, goal, nodes) {
                return true;
            }
        }
        table.cells[next] = None;
        false
    }
    (1..=3).any(|n| {
        let mut table = Table {
            n,
            cells: vec![None; 2 + 2 * n + n * n],
        };
        fill(&mut table, 0, laws, goal, &mut nodes)
    })
}

// ─── the probe ─────────────────────────────────────────────────────────

/// The tally key of one case, and whether a comparison point contradicts
/// the saturation verdict.
fn classify(case: &Case) -> (String, Option<String>) {
    let old = rewriting(case);
    let new = decide_equation(&case.goal.0, &case.goal.1, &case.theory, 512);
    let refuted = |nodes| small_counter_model(&case.laws, &case.goal, nodes);
    let contradiction = match (old, new) {
        (Rewriting::Derivable, Derivability::NotDerivable) => {
            Some("rewriting joined what saturation refutes".to_owned())
        }
        (_, Derivability::Derivable) if refuted(DERIVATION_NODES) => {
            Some("a small counter-model refutes a derivable verdict".to_owned())
        }
        _ => None,
    };
    let confirmation = match (old, new) {
        (_, Derivability::NotDerivable | Derivability::Unknown) => {
            if refuted(REFUTATION_NODES) {
                ", a small counter-model exists"
            } else {
                ", no small counter-model found"
            }
        }
        _ => "",
    };
    let wrong = if (old, new) == (Rewriting::NotDerivable, Derivability::Derivable) {
        " (rewriting wrong)"
    } else {
        ""
    };
    (
        format!("rewriting {old:?}{wrong}, saturation {new:?}{confirmation}"),
        contradiction,
    )
}

#[test]
fn saturation_verdicts_agree_with_rewriting_proofs_and_small_models() {
    let held = ALLOCATOR.allocated();
    assert!(
        ALLOCATOR.set_limit(LIMIT).is_ok(),
        "the process already holds {held} bytes"
    );
    let cases = std::env::var("PROBE_N")
        .ok()
        .map(|n| n.parse::<usize>())
        .transpose()
        .unwrap_or_else(|error| panic!("PROBE_N is not a count: {error}"))
        .unwrap_or(DEFAULT_CASES);
    let mut stream = Stream(SEED);
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut contradictions = Vec::new();
    for index in 0..cases {
        let case = random_case(&mut stream);
        let (key, contradiction) = classify(&case);
        if let Some(what) = contradiction {
            contradictions.push(format!(
                "case {index}: {what}: {} = {} under {:?}",
                case.goal.0, case.goal.1, case.laws
            ));
        }
        if key.contains("saturation Unknown, a small counter-model exists") {
            println!(
                "case {index}: a refutation left undecided: {} = {} under {:?}",
                case.goal.0, case.goal.1, case.laws
            );
        }
        *tally.entry(key).or_default() += 1;
        if (index + 1) % 100 == 0 {
            eprintln!("{} cases", index + 1);
        }
    }
    for (key, count) in &tally {
        println!("{count:6}  {key}");
    }
    assert!(contradictions.is_empty(), "{}", contradictions.join("\n"));
    if let Some((_, pinned)) = PINNED.iter().find(|(n, _)| *n == cases) {
        let pinned: BTreeMap<String, usize> = pinned
            .iter()
            .map(|(key, count)| ((*key).to_owned(), *count))
            .collect();
        assert_eq!(tally, pinned);
    }
}
