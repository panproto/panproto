//! The content hash of a theory against the reference definition of
//! same content.
//!
//! Every pair drawn from a family of presentations of one small dependent
//! theory, and of changes to it, hashes alike exactly when
//! `panproto_reference::content::same_content` holds: reordered,
//! repeated, renamed-binder, reoriented and relabeled presentations agree,
//! and a renamed operation, a changed side, a swapped variable, an added
//! law, a flipped implicit flag, a changed constructor list and a
//! reoriented rewrite rule do not.

use std::sync::Arc;

use panproto_gat::{
    CaseBranch, DirectedEquation, Equation, Implicit, Operation, Sort, SortClosure, SortExpr,
    SortParam, Term, Theory,
};
use panproto_reference::content as r;
use panproto_vcs::hash::{hash_theory, hash_theory_content};

fn var(name: &str) -> Term {
    Term::Var(Arc::from(name))
}

fn app(op: &str, args: Vec<Term>) -> Term {
    Term::App {
        op: Arc::from(op),
        args,
    }
}

fn hom(a: &str, b: &str) -> SortExpr {
    SortExpr::app("Hom", vec![var(a), var(b)])
}

/// The names a presentation gives its binders and labels.
#[derive(Clone)]
struct Names {
    theory: &'static str,
    a: &'static str,
    b: &'static str,
    x: &'static str,
    y: &'static str,
    f: &'static str,
    eq: &'static str,
    local: &'static str,
}

const NAMES: Names = Names {
    theory: "Cat",
    a: "a",
    b: "b",
    x: "x",
    y: "y",
    f: "f",
    eq: "left_id",
    local: "u",
};

/// The one thing a variant changes, if any.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    None,
    Reorder,
    RepeatLaw,
    FlipOrientation,
    ListConstructorsApart,
    RenameOp,
    OtherSide,
    SwapVariable,
    AddLaw,
    Implicit,
    ReorientRule,
}

fn sorts(n: &Names, c: Change) -> Vec<Sort> {
    let constructors = if c == Change::ListConstructorsApart {
        vec![Arc::from("t"), Arc::from("ff")]
    } else {
        vec![Arc::from("ff"), Arc::from("t")]
    };
    vec![
        Sort::simple("Ob"),
        Sort::dependent(
            "Hom",
            vec![SortParam::new(n.a, "Ob"), SortParam::new(n.b, "Ob")],
        ),
        Sort {
            closure: SortClosure::Closed(constructors),
            ..Sort::simple("Bool")
        },
    ]
}

const fn id_name(c: Change) -> &'static str {
    if matches!(c, Change::RenameOp) {
        "ident"
    } else {
        "id"
    }
}

fn ops(n: &Names, c: Change) -> Vec<Operation> {
    let flag = if c == Change::Implicit {
        Implicit::Yes
    } else {
        Implicit::No
    };
    vec![
        Operation::with_implicit(
            id_name(c),
            vec![(Arc::from(n.x), SortExpr::from("Ob"), Implicit::No)],
            hom(n.x, n.x),
        ),
        Operation::with_implicit(
            "comp",
            vec![
                (Arc::from(n.x), SortExpr::from("Ob"), flag),
                (Arc::from(n.y), SortExpr::from("Ob"), Implicit::No),
                (Arc::from(n.f), hom(n.x, n.y), Implicit::No),
            ],
            hom(n.x, n.y),
        ),
        Operation::nullary("t", "Bool"),
        Operation::nullary("ff", "Bool"),
        Operation::with_implicit(
            "not",
            vec![(Arc::from(n.x), SortExpr::from("Bool"), Implicit::No)],
            "Bool",
        ),
    ]
}

fn left_identity(n: &Names, c: Change) -> Equation {
    let lhs = app(
        "comp",
        vec![var(n.a), var(n.b), app(id_name(c), vec![var(n.a)])],
    );
    let image = if c == Change::OtherSide { n.b } else { n.a };
    let rhs = app(id_name(c), vec![var(image)]);
    if c == Change::FlipOrientation {
        Equation::new(n.eq, rhs, lhs)
    } else {
        Equation::new(n.eq, lhs, rhs)
    }
}

fn negation(n: &Names, c: Change) -> Equation {
    let last = if c == Change::SwapVariable {
        var(n.local)
    } else {
        app("t", vec![])
    };
    Equation::new(
        "neg",
        Term::Let {
            name: Arc::from(n.local),
            bound: Box::new(app("not", vec![var(n.x)])),
            body: Box::new(Term::Case {
                scrutinee: Box::new(var(n.local)),
                branches: vec![
                    CaseBranch {
                        constructor: Arc::from("t"),
                        binders: vec![],
                        body: app("ff", vec![]),
                    },
                    CaseBranch {
                        constructor: Arc::from("ff"),
                        binders: vec![],
                        body: last,
                    },
                ],
            }),
        },
        app("not", vec![app("not", vec![var(n.x)])]),
    )
}

fn rule(c: Change) -> DirectedEquation {
    let (lhs, rhs) = (app("not", vec![app("t", vec![])]), app("ff", vec![]));
    let (lhs, rhs) = if c == Change::ReorientRule {
        (rhs, lhs)
    } else {
        (lhs, rhs)
    };
    DirectedEquation::new("not_t", lhs, rhs, panproto_expr::Expr::Var("v".into()))
}

fn theory(n: &Names, c: Change) -> Theory {
    let mut sorts = sorts(n, c);
    let mut ops = ops(n, c);
    let mut eqs = vec![left_identity(n, c), negation(n, c)];
    if c == Change::RepeatLaw {
        let again = left_identity(n, c);
        eqs.push(Equation::new("again", again.lhs, again.rhs));
    }
    if c == Change::AddLaw {
        eqs.push(Equation::new(
            "involution",
            app("not", vec![app("not", vec![var(n.y)])]),
            var(n.y),
        ));
    }
    if c == Change::Reorder {
        sorts.reverse();
        ops.reverse();
        eqs.reverse();
    }
    Theory::full(n.theory, vec![], sorts, ops, eqs, vec![rule(c)], vec![])
}

fn reference_term(t: &Term) -> r::Term {
    match t {
        Term::Var(v) => r::Term::Var(v.to_string()),
        Term::App { op, args } => {
            r::Term::App(op.to_string(), args.iter().map(reference_term).collect())
        }
        Term::Hole { .. } => r::Term::Hole,
        Term::Let { name, bound, body } => r::Term::Let(
            name.to_string(),
            Box::new(reference_term(bound)),
            Box::new(reference_term(body)),
        ),
        Term::Case {
            scrutinee,
            branches,
        } => r::Term::Case(
            Box::new(reference_term(scrutinee)),
            branches
                .iter()
                .map(|b| {
                    (
                        b.constructor.to_string(),
                        b.binders.iter().map(ToString::to_string).collect(),
                        reference_term(&b.body),
                    )
                })
                .collect(),
        ),
    }
}

fn reference_sort(s: &SortExpr) -> r::SortExpr {
    (
        s.head().to_string(),
        s.args().iter().map(reference_term).collect(),
    )
}

fn reference_sorts(t: &Theory) -> Vec<r::Sort> {
    t.sorts
        .iter()
        .map(|s| r::Sort {
            name: s.name.to_string(),
            params: s
                .params
                .iter()
                .map(|p| (p.name.to_string(), reference_sort(&p.sort)))
                .collect(),
            kind: format!("{:?}", s.kind),
            closure: match &s.closure {
                SortClosure::Open => None,
                SortClosure::Closed(cs) => Some(cs.iter().map(ToString::to_string).collect()),
            },
        })
        .collect()
}

fn reference_ops(t: &Theory) -> Vec<r::Op> {
    t.ops
        .iter()
        .map(|o| r::Op {
            name: o.name.to_string(),
            inputs: o
                .inputs
                .iter()
                .map(|(n, s, i)| (n.to_string(), reference_sort(s), *i == Implicit::Yes))
                .collect(),
            output: reference_sort(&o.output),
        })
        .collect()
}

fn reference(t: &Theory) -> r::Theory {
    r::Theory {
        sorts: reference_sorts(t),
        ops: reference_ops(t),
        eqs: t
            .eqs
            .iter()
            .map(|e| (reference_term(&e.lhs), reference_term(&e.rhs)))
            .collect(),
        directed_eqs: t
            .directed_eqs
            .iter()
            .map(|d| {
                (
                    reference_term(&d.lhs),
                    reference_term(&d.rhs),
                    format!(
                        "{:?}{:?}{:?}{:?}{:?}",
                        d.impl_term, d.inverse, d.source_kind, d.target_kind, d.coercion_class
                    ),
                )
            })
            .collect(),
        rest: t
            .policies
            .iter()
            .map(|p| format!("{p:?}"))
            .chain(t.extends.iter().map(|e| format!("extends {e}")))
            .collect(),
    }
}

fn family() -> Vec<(&'static str, Theory)> {
    let renamed = Names {
        theory: "Category",
        a: "p",
        b: "q",
        x: "s",
        y: "w",
        f: "g",
        eq: "unit_law",
        local: "z",
    };
    vec![
        ("base", theory(&NAMES, Change::None)),
        ("renamed binders and labels", theory(&renamed, Change::None)),
        ("reordered", theory(&NAMES, Change::Reorder)),
        ("repeated law", theory(&NAMES, Change::RepeatLaw)),
        (
            "flipped orientation",
            theory(&renamed, Change::FlipOrientation),
        ),
        (
            "constructors listed apart",
            theory(&NAMES, Change::ListConstructorsApart),
        ),
        ("renamed operation", theory(&NAMES, Change::RenameOp)),
        ("changed side", theory(&NAMES, Change::OtherSide)),
        ("swapped variable", theory(&NAMES, Change::SwapVariable)),
        ("added law", theory(&NAMES, Change::AddLaw)),
        ("implicit flag", theory(&NAMES, Change::Implicit)),
        ("reoriented rule", theory(&NAMES, Change::ReorientRule)),
    ]
}

#[test]
fn content_hashes_agree_exactly_when_the_reference_says_the_content_is_the_same()
-> Result<(), Box<dyn std::error::Error>> {
    let family = family();
    let mut same_pairs = 0;
    let mut different_pairs = 0;
    for (name_a, a) in &family {
        for (name_b, b) in &family {
            let hashes_agree = hash_theory_content(a)? == hash_theory_content(b)?;
            let same = r::same_content(&reference(a), &reference(b));
            assert_eq!(
                hashes_agree, same,
                "{name_a} vs {name_b}: hash agreement {hashes_agree}, same content {same}"
            );
            if same {
                same_pairs += 1;
            } else {
                different_pairs += 1;
            }
        }
    }
    // The first six presentations have one content; each of the six
    // changes has its own.
    assert_eq!(same_pairs, 6 * 6 + 6);
    assert_eq!(different_pairs, 12 * 12 - same_pairs);
    Ok(())
}

#[test]
fn the_object_address_still_sees_every_byte() -> Result<(), Box<dyn std::error::Error>> {
    let family = family();
    let base = &family[0].1;
    let renamed = &family[1].1;
    assert_ne!(hash_theory(base)?, hash_theory(renamed)?);
    assert_eq!(hash_theory_content(base)?, hash_theory_content(renamed)?);
    Ok(())
}
