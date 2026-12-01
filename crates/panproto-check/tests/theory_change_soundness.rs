//! The theory change classifier is sound on finite models.
//!
//! For every pair of presentations of a binary operation, a constant and
//! a unary operation,
//! carrying every subset of four laws, a verdict that the old theory
//! includes into the new one (`clients` passed) must mean that the reduct
//! of every model of the new theory is a model of the old one, and a
//! verdict that the new theory includes into the old one (`models`
//! passed) the converse. The models are every algebra over carriers of at
//! most two elements that `panproto_reference::algebra::is_model` accepts,
//! so the check is independent of the morphism checker the classifier
//! uses. Every verdict of the family is also pinned by count.

use std::collections::BTreeMap;
use std::sync::Arc;

use panproto_check::{Classification, classify_theory_change};
use panproto_gat::{CheckStatus, Equation, Operation, Sort, SortExpr, Term, Theory};
use panproto_reference::algebra as r;

fn app(op: &str, args: Vec<Term>) -> Term {
    Term::App {
        op: Arc::from(op),
        args,
    }
}

fn var(name: &str) -> Term {
    Term::Var(Arc::from(name))
}

fn mul(a: Term, b: Term) -> Term {
    app("mul", vec![a, b])
}

/// The four laws, each with its variables in order. No law follows from
/// the others, so a theory includes into another exactly when its laws
/// are a subset of the other's. No side is a bare variable: undirected
/// laws are used in both directions when the morphism check searches for
/// a derivation, and a bare-variable side rewrites into every term.
fn laws() -> Vec<(Equation, Vec<&'static str>)> {
    let e = || app("e", vec![]);
    let inv = |t: Term| app("inv", vec![t]);
    vec![
        (
            Equation::new("comm", mul(var("x"), var("y")), mul(var("y"), var("x"))),
            vec!["x", "y"],
        ),
        (Equation::new("unit_idem", mul(e(), e()), e()), vec![]),
        (Equation::new("inv_unit", inv(e()), e()), vec![]),
        (
            Equation::new(
                "anti",
                inv(mul(var("x"), var("y"))),
                mul(inv(var("y")), inv(var("x"))),
            ),
            vec!["x", "y"],
        ),
    ]
}

fn theory(mask: usize) -> Theory {
    let eqs = laws()
        .into_iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, (eq, _))| eq)
        .collect();
    Theory::new(
        format!("T{mask}"),
        vec![Sort::simple("M")],
        vec![
            Operation::new(
                "mul",
                vec![
                    (Arc::from("a"), SortExpr::from("M")),
                    (Arc::from("b"), SortExpr::from("M")),
                ],
                "M",
            ),
            Operation::nullary("e", "M"),
            Operation::unary("inv", "a", "M", "M"),
        ],
        eqs,
    )
}

fn reference_term(t: &Term, vars: &[&str]) -> r::Term {
    match t {
        Term::Var(v) => r::Term::Arg(
            vars.iter()
                .position(|x| *x == v.as_ref())
                .unwrap_or(usize::MAX),
        ),
        Term::App { op, args } => r::Term::App(
            op.to_string(),
            args.iter().map(|a| reference_term(a, vars)).collect(),
        ),
        other => panic!("not first order: {other}"),
    }
}

fn reference_equations(mask: usize) -> Vec<r::Equation> {
    laws()
        .into_iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, (eq, vars))| r::Equation {
            vars: vec!["M".to_owned(); vars.len()],
            lhs: reference_term(&eq.lhs, &vars),
            rhs: reference_term(&eq.rhs, &vars),
        })
        .collect()
}

fn signature() -> r::Signature {
    r::Signature {
        sorts: vec!["M".to_owned()],
        ops: vec![
            (
                "mul".to_owned(),
                vec!["M".to_owned(), "M".to_owned()],
                "M".to_owned(),
            ),
            ("e".to_owned(), vec![], "M".to_owned()),
            ("inv".to_owned(), vec!["M".to_owned()], "M".to_owned()),
        ],
    }
}

/// Every algebra of the signature over one or two elements.
fn algebras() -> Vec<r::Algebra> {
    let mut out = Vec::new();
    for n in 1..=2usize {
        let elems: Vec<String> = (0..n).map(|i| i.to_string()).collect();
        let pairs = r::tuples(&[elems.clone(), elems.clone()]);
        for results in r::tuples(&vec![elems.clone(); pairs.len()]) {
            for unit in &elems {
                for inverses in r::tuples(&vec![elems.clone(); n]) {
                    let mut a = r::Algebra::default();
                    a.carriers
                        .insert("M".to_owned(), elems.iter().cloned().collect());
                    a.tables.insert(
                        "mul".to_owned(),
                        pairs.iter().cloned().zip(results.clone()).collect(),
                    );
                    a.tables
                        .insert("e".to_owned(), BTreeMap::from([(vec![], unit.clone())]));
                    a.tables.insert(
                        "inv".to_owned(),
                        elems
                            .iter()
                            .map(|x| vec![x.clone()])
                            .zip(inverses)
                            .collect(),
                    );
                    out.push(a);
                }
            }
        }
    }
    out
}

#[test]
fn every_inclusion_verdict_is_sound_on_finite_models() {
    let sig = signature();
    let all = algebras();
    let models_of = |mask: usize| -> Vec<&r::Algebra> {
        let eqs = reference_equations(mask);
        all.iter().filter(|a| r::is_model(&sig, &eqs, a)).collect()
    };
    let mut verdicts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for old in 0..16 {
        for new in 0..16 {
            let report = classify_theory_change(&theory(old), &theory(new));
            // The signatures agree, so a reduct along either inclusion is
            // the model itself.
            if report.clients == CheckStatus::Passed {
                let old_eqs = reference_equations(old);
                for n in models_of(new) {
                    assert!(
                        r::is_model(&sig, &old_eqs, n),
                        "T{old} -> T{new} was accepted, but a model of T{new} is not one of T{old}"
                    );
                }
            }
            if report.models == CheckStatus::Passed {
                let new_eqs = reference_equations(new);
                for m in models_of(old) {
                    assert!(
                        r::is_model(&sig, &new_eqs, m),
                        "T{new} -> T{old} was accepted, but a model of T{old} is not one of T{new}"
                    );
                }
            }
            let key = match report.classification {
                Classification::FullyCompatible => "fully",
                Classification::BackwardCompatible => "backward",
                Classification::Breaking => "breaking",
            };
            *verdicts.entry(key).or_default() += 1;
        }
    }
    // Every superset of a law set keeps that set's clients (81 pairs of a
    // subset and a superset among four laws), and only the 16 equal pairs
    // keep both directions.
    assert_eq!(verdicts.get("fully"), Some(&16));
    assert_eq!(verdicts.get("backward"), Some(&(81 - 16)));
    assert_eq!(verdicts.get("breaking"), Some(&(256 - 81)));
}
