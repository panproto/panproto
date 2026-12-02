//! `check_morphism` decides equation preservation within a fixed memory
//! limit.
//!
//! A law with a variable for a side can grow a term at every step of a
//! derivation: `idem : mul(x, x) = x` read right to left rewrites `t` to
//! `mul(t, t)`. The tests in this binary run under a global allocator that
//! refuses every allocation past [`LIMIT`] bytes held at once, so a search
//! whose memory grows without bound aborts the test process at the limit,
//! instead of exhausting the machine, and each test passes only when every
//! check it makes answers within the limit.

use std::alloc::System;
use std::sync::Arc;

use cap::Cap;
use panproto_gat::{
    Equation, GatError, Operation, Sort, Term, Theory, TheoryMorphism, check_morphism,
};

#[global_allocator]
static ALLOCATOR: Cap<System> = Cap::new(System, usize::MAX);

/// The most bytes the test process may hold at once, the test harness
/// and every test running in parallel included.
const LIMIT: usize = 256 * 1024 * 1024;

/// Hold the process to [`LIMIT`].
fn bounded() {
    let held = ALLOCATOR.allocated();
    assert!(
        ALLOCATOR.set_limit(LIMIT).is_ok(),
        "the process already holds {held} bytes"
    );
}

fn x() -> Term {
    Term::var("x")
}

fn y() -> Term {
    Term::var("y")
}

fn z() -> Term {
    Term::var("z")
}

fn mul(a: Term, b: Term) -> Term {
    Term::app("mul", vec![a, b])
}

/// Sort `M` with a binary `mul` and a constant `e`, carrying `eqs`.
fn magma(name: &str, eqs: Vec<Equation>) -> Theory {
    Theory::new(
        name,
        vec![Sort::simple("M")],
        vec![
            Operation::new(
                "mul",
                vec![("a".into(), "M".into()), ("b".into(), "M".into())],
                "M",
            ),
            Operation::nullary("e", "M"),
        ],
        eqs,
    )
}

/// The identity on the signature of `from`, read as a morphism to `to`.
fn inclusion(from: &Theory, to: &Theory) -> TheoryMorphism {
    let m = TheoryMorphism::identity(from);
    TheoryMorphism::new(
        "incl",
        Arc::clone(&from.name),
        Arc::clone(&to.name),
        m.sort_map,
        m.op_map,
    )
}

/// `idem` read right to left doubles a term at every step. Deciding
/// whether `idem` entails `lproj : mul(x, y) = x` must still end, and
/// refuse: the two-element left-zero band satisfies `idem` and not
/// `lproj`.
#[test]
fn a_law_with_a_bare_variable_side_is_decided_in_bounded_memory() {
    bounded();
    let idem = Equation::new("idem", mul(x(), x()), x());
    let lproj = Equation::new("lproj", mul(x(), y()), x());
    let old = magma("Old", vec![idem.clone(), lproj]);
    let new = magma("New", vec![idem]);
    let result = check_morphism(&inclusion(&old, &new), &old, &new);
    assert!(
        matches!(&result, Err(GatError::EquationNotPreserved { equation, .. }) if equation == "lproj"),
        "{result:?}"
    );
    let back = check_morphism(&inclusion(&new, &old), &new, &old);
    assert!(back.is_ok(), "{back:?}");
}

/// A law of one sort says nothing about the terms of another: `idem` on
/// `A` does not make `g(y) = h(y)` hold on `B`, and deciding so ends
/// without rewriting `B` terms by an `A` law.
#[test]
fn a_law_of_one_sort_is_not_applied_to_terms_of_another() {
    bounded();
    let ops = vec![
        Operation::new(
            "mul",
            vec![("a".into(), "A".into()), ("b".into(), "A".into())],
            "A",
        ),
        Operation::unary("g", "b", "B", "B"),
        Operation::unary("h", "b", "B", "B"),
    ];
    let sorts = vec![Sort::simple("A"), Sort::simple("B")];
    let idem = Equation::new("idem", mul(x(), x()), x());
    let gh = Equation::new("gh", Term::app("g", vec![y()]), Term::app("h", vec![y()]));
    let domain = Theory::new("D", sorts.clone(), ops.clone(), vec![idem.clone(), gh]);
    let codomain = Theory::new("C", sorts, ops, vec![idem]);
    let result = check_morphism(&inclusion(&domain, &codomain), &domain, &codomain);
    assert!(
        matches!(&result, Err(GatError::EquationNotPreserved { equation, .. }) if equation == "gh"),
        "{result:?}"
    );
}

/// Every ordered pair of subsets of `assoc`, `comm`, `idem` and
/// `unit : mul(e(), x) = x` is decided, each inclusion check ending with
/// an answer. No law of the four follows from the other three, so the
/// inclusion is a morphism exactly when the old laws are a subset of the
/// new ones.
#[test]
fn inclusions_among_laws_with_bare_variable_sides_end() {
    bounded();
    let laws = [
        Equation::new("assoc", mul(mul(x(), y()), z()), mul(x(), mul(y(), z()))),
        Equation::new("comm", mul(x(), y()), mul(y(), x())),
        Equation::new("idem", mul(x(), x()), x()),
        Equation::new("unit", mul(Term::constant("e"), x()), x()),
    ];
    let theory = |mask: usize| {
        magma(
            &format!("T{mask}"),
            laws.iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, eq)| eq.clone())
                .collect(),
        )
    };
    for old in 0..16 {
        for new in 0..16 {
            let (from, to) = (theory(old), theory(new));
            let result = check_morphism(&inclusion(&from, &to), &from, &to);
            if old & !new == 0 {
                assert!(result.is_ok(), "T{old} -> T{new}: {result:?}");
            } else {
                assert!(result.is_err(), "T{old} -> T{new} was accepted");
            }
        }
    }
}

/// The counter-model search keeps one table and one assignment of
/// elements: deciding an equation that neither search settles, in a
/// theory with a law over an operation of six inputs (729 cells over three
/// elements), stays within the limit. `period : s^3(f(c())) = s^9(f(c()))`
/// is not entailed by `shift : f(x) = f(s(x))`, which grows every
/// saturation from `f(c())`, and `first : wide(a, b, c, d, e, g) = a`, and
/// holds in every model of at most three elements.
#[test]
fn a_counter_model_search_is_decided_in_bounded_memory() {
    bounded();
    let f = |t: Term| Term::app("f", vec![t]);
    let s = |t: Term| Term::app("s", vec![t]);
    let power = |n: usize, t: Term| (0..n).fold(t, |t, _| s(t));
    let theory = |name: &str, eqs: Vec<Equation>| {
        Theory::new(
            name,
            vec![Sort::simple("A")],
            vec![
                Operation::nullary("c", "A"),
                Operation::unary("s", "x", "A", "A"),
                Operation::unary("f", "x", "A", "A"),
                Operation::new(
                    "wide",
                    ["a", "b", "c", "d", "e", "g"]
                        .into_iter()
                        .map(|p| (p.into(), "A".into()))
                        .collect(),
                    "A",
                ),
            ],
            eqs,
        )
    };
    let shift = Equation::new("shift", f(x()), f(s(x())));
    let first = Equation::new(
        "first",
        Term::app(
            "wide",
            ["a", "b", "c", "d", "e", "g"]
                .into_iter()
                .map(Term::var)
                .collect(),
        ),
        Term::var("a"),
    );
    let codomain = theory("Q", vec![shift.clone(), first.clone()]);
    let domain = theory(
        "T",
        vec![
            shift,
            first,
            Equation::new(
                "period",
                power(3, f(Term::constant("c"))),
                power(9, f(Term::constant("c"))),
            ),
        ],
    );
    let result = check_morphism(&inclusion(&domain, &codomain), &domain, &codomain);
    assert!(
        matches!(&result, Err(GatError::EquationPreservationUnknown { equation, .. }) if equation == "period"),
        "{result:?}"
    );
}

/// A singleton codomain forces every cell of each wide operation to the
/// same value. Those operations need no stored cells, even over a
/// two-element argument sort.
#[test]
fn singleton_result_operations_do_not_allocate_tables() {
    bounded();
    let f = |t: Term| Term::app("f", vec![t]);
    let s = |t: Term| Term::app("s", vec![t]);
    let mut ops = vec![
        Operation::nullary("c", "A"),
        Operation::unary("s", "x", "A", "A"),
        Operation::unary("f", "x", "A", "A"),
    ];
    let mut laws = vec![Equation::new("shift", f(x()), f(s(x())))];
    for operator in 0..20 {
        let name = format!("wide{operator}");
        let args = (0..20)
            .map(|param| (Arc::from(format!("a{param}")), "A".into()))
            .collect();
        ops.push(Operation::new(name.as_str(), args, "B"));
        let side = Term::app(name.as_str(), vec![x(); 20]);
        laws.push(Equation::new(format!("law{operator}"), side.clone(), side));
    }
    let theory = Theory::new("T", vec![Sort::simple("B"), Sort::simple("A")], ops, laws);
    let lhs = f(Term::constant("c"));
    let rhs = s(lhs.clone());
    assert_eq!(
        panproto_gat::decide_equation(&lhs, &rhs, &theory, 0),
        panproto_gat::Derivability::NotDerivable
    );
}
