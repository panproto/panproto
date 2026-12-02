//! The content hash of a theory against the reference definition of
//! same content (L-theories-10).
//!
//! The family is every theory of a small dependent signature carrying a
//! subset of seven content atoms (two equations differing in one side, a
//! `let` and `case` law and its variant with a swapped variable, an
//! involution, a rewrite rule, and an implicit flag), each in five
//! presentations: as written, with every bound name and label renamed,
//! with its declarations reversed and a law repeated, with every
//! equation reoriented, and with every case analysis's branches and every
//! constructor list reversed. Every ordered pair hashes alike exactly
//! when `panproto_reference::content::same_content` holds, and the pairs
//! of one content are pinned by count, so the presentations are seen to
//! agree and the atoms to differ.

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

/// The number of content atoms; a content is a subset of them.
const ATOMS: usize = 7;

/// The number of presentations of each content.
const PRESENTATIONS: usize = 5;

fn bool_sort() -> Sort {
    Sort {
        closure: SortClosure::Closed(vec![Arc::from("t"), Arc::from("ff")]),
        ..Sort::simple("Bool")
    }
}

/// `neg`: `let u = not(x) in case u of t => ff | ff => last`, equal to
/// `not(not(x))`.
fn negation(last: Term) -> Equation {
    Equation::new(
        "neg",
        Term::Let {
            name: Arc::from("u"),
            bound: Box::new(app("not", vec![var("x")])),
            body: Box::new(Term::Case {
                scrutinee: Box::new(var("u")),
                branches: vec![
                    CaseBranch {
                        constructor: Arc::from("t"),
                        binders: vec![],
                        body: app("ff", vec![]),
                    },
                    CaseBranch {
                        constructor: Arc::from("ff"),
                        binders: vec![Arc::from("w")],
                        body: last,
                    },
                ],
            }),
        },
        app("not", vec![app("not", vec![var("x")])]),
    )
}

/// The theory carrying the atoms in `mask`, as written.
fn content(mask: usize) -> Theory {
    let has = |i: usize| mask & (1 << i) != 0;
    let flag = if has(6) { Implicit::Yes } else { Implicit::No };
    let sorts = vec![
        Sort::simple("Ob"),
        Sort::dependent(
            "Hom",
            vec![SortParam::new("a", "Ob"), SortParam::new("b", "Ob")],
        ),
        bool_sort(),
    ];
    let ops = vec![
        Operation::with_implicit(
            "id",
            vec![(Arc::from("x"), SortExpr::from("Ob"), Implicit::No)],
            hom("x", "x"),
        ),
        Operation::with_implicit(
            "comp",
            vec![
                (Arc::from("x"), SortExpr::from("Ob"), flag),
                (Arc::from("y"), SortExpr::from("Ob"), Implicit::No),
                (Arc::from("f"), hom("x", "y"), Implicit::No),
            ],
            hom("x", "y"),
        ),
        Operation::nullary("t", "Bool"),
        Operation::nullary("ff", "Bool"),
        Operation::unary("not", "x", "Bool", "Bool"),
    ];
    let left = || app("comp", vec![var("a"), var("b"), app("id", vec![var("a")])]);
    let mut eqs = Vec::new();
    if has(0) {
        eqs.push(Equation::new("left_id", left(), app("id", vec![var("a")])));
    }
    if has(1) {
        eqs.push(Equation::new(
            "left_id_b",
            left(),
            app("id", vec![var("b")]),
        ));
    }
    if has(2) {
        eqs.push(negation(app("t", vec![])));
    }
    if has(3) {
        eqs.push(negation(var("w")));
    }
    if has(4) {
        eqs.push(Equation::new(
            "involution",
            app("not", vec![app("not", vec![var("y")])]),
            var("y"),
        ));
    }
    let mut directed = Vec::new();
    if has(5) {
        directed.push(DirectedEquation::new(
            "not_t",
            app("not", vec![app("t", vec![])]),
            app("ff", vec![]),
            panproto_expr::Expr::Var("v".into()),
        ));
    }
    Theory::full("T", vec![], sorts, ops, eqs, directed, vec![])
}

/// `term` with every variable and binder name given the suffix `'`.
fn renamed(term: &Term) -> Term {
    let name = |n: &Arc<str>| Arc::from(format!("{n}'"));
    match term {
        Term::Var(v) => Term::Var(name(v)),
        Term::App { op, args } => Term::App {
            op: Arc::clone(op),
            args: args.iter().map(renamed).collect(),
        },
        Term::Hole { .. } => Term::Hole {
            name: Some(Arc::from("label")),
        },
        Term::Let {
            name: binder,
            bound,
            body,
        } => Term::Let {
            name: name(binder),
            bound: Box::new(renamed(bound)),
            body: Box::new(renamed(body)),
        },
        Term::Case {
            scrutinee,
            branches,
        } => Term::Case {
            scrutinee: Box::new(renamed(scrutinee)),
            branches: branches
                .iter()
                .map(|b| CaseBranch {
                    constructor: Arc::clone(&b.constructor),
                    binders: b.binders.iter().map(name).collect(),
                    body: renamed(&b.body),
                })
                .collect(),
        },
    }
}

fn renamed_sort(sort: &SortExpr) -> SortExpr {
    match sort {
        SortExpr::Name(_) => sort.clone(),
        SortExpr::App { name, args } => SortExpr::App {
            name: Arc::clone(name),
            args: args.iter().map(renamed).collect(),
        },
    }
}

/// `term` with every case analysis's branches in reverse order.
fn branches_reversed(term: &Term) -> Term {
    match term {
        Term::Var(_) | Term::Hole { .. } => term.clone(),
        Term::App { op, args } => Term::App {
            op: Arc::clone(op),
            args: args.iter().map(branches_reversed).collect(),
        },
        Term::Let { name, bound, body } => Term::Let {
            name: Arc::clone(name),
            bound: Box::new(branches_reversed(bound)),
            body: Box::new(branches_reversed(body)),
        },
        Term::Case {
            scrutinee,
            branches,
        } => Term::Case {
            scrutinee: Box::new(branches_reversed(scrutinee)),
            branches: branches
                .iter()
                .rev()
                .map(|b| CaseBranch {
                    constructor: Arc::clone(&b.constructor),
                    binders: b.binders.clone(),
                    body: branches_reversed(&b.body),
                })
                .collect(),
        },
    }
}

/// Presentation `k` of `t`, each with `t`'s content.
fn present(t: &Theory, k: usize) -> Theory {
    let mut sorts = t.sorts.clone();
    let mut ops = t.ops.clone();
    let mut eqs = t.eqs.clone();
    let mut directed = t.directed_eqs.clone();
    let mut name = t.name.to_string();
    match k {
        1 => {
            "Renamed".clone_into(&mut name);
            for sort in &mut sorts {
                for p in &mut sort.params {
                    p.name = Arc::from(format!("{}'", p.name));
                    p.sort = renamed_sort(&p.sort);
                }
            }
            for op in &mut ops {
                for (n, s, _) in &mut op.inputs {
                    *n = Arc::from(format!("{n}'"));
                    *s = renamed_sort(s);
                }
                op.output = renamed_sort(&op.output);
            }
            for eq in &mut eqs {
                *eq = Equation::new(
                    format!("{}_label", eq.name),
                    renamed(&eq.lhs),
                    renamed(&eq.rhs),
                );
            }
            for de in &mut directed {
                de.name = Arc::from(format!("{}_label", de.name));
                de.lhs = renamed(&de.lhs);
                de.rhs = renamed(&de.rhs);
            }
        }
        2 => {
            sorts.reverse();
            ops.reverse();
            if let Some(first) = eqs.first().cloned() {
                eqs.push(Equation::new("again", first.lhs, first.rhs));
            }
            eqs.reverse();
            directed.reverse();
        }
        3 => {
            for eq in &mut eqs {
                *eq = Equation::new(Arc::clone(&eq.name), eq.rhs.clone(), eq.lhs.clone());
            }
        }
        4 => {
            for eq in &mut eqs {
                *eq = Equation::new(
                    Arc::clone(&eq.name),
                    branches_reversed(&eq.lhs),
                    branches_reversed(&eq.rhs),
                );
            }
            for sort in &mut sorts {
                if let SortClosure::Closed(cs) = &mut sort.closure {
                    cs.reverse();
                }
            }
        }
        _ => {}
    }
    Theory::full(
        name,
        t.extends.clone(),
        sorts,
        ops,
        eqs,
        directed,
        t.policies.clone(),
    )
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

#[test]
fn content_hashes_agree_exactly_when_the_reference_says_the_content_is_the_same()
-> Result<(), Box<dyn std::error::Error>> {
    let mut family = Vec::new();
    for mask in 0..1usize << ATOMS {
        let written = content(mask);
        for k in 0..PRESENTATIONS {
            let t = present(&written, k);
            family.push((mask, k, hash_theory_content(&t)?, reference(&t)));
        }
    }
    let mut same_pairs = 0usize;
    for (mask_a, k_a, hash_a, a) in &family {
        for (mask_b, k_b, hash_b, b) in &family {
            let hashes_agree = hash_a == hash_b;
            let same = r::same_content(a, b);
            assert_eq!(
                hashes_agree, same,
                "atoms {mask_a:#b} presentation {k_a} vs atoms {mask_b:#b} presentation {k_b}: \
                 hash agreement {hashes_agree}, same content {same}"
            );
            same_pairs += usize::from(same);
        }
    }
    // The presentations of one content agree, and no two subsets of the
    // atoms have one content.
    let contents = 1usize << ATOMS;
    assert_eq!(same_pairs, contents * PRESENTATIONS * PRESENTATIONS);
    Ok(())
}

/// The order of a case analysis's branches is not content.
#[test]
fn branch_order_is_not_content() -> Result<(), Box<dyn std::error::Error>> {
    let written = content(0b100);
    assert_eq!(
        hash_theory_content(&written)?,
        hash_theory_content(&present(&written, 4))?
    );
    Ok(())
}

#[test]
fn the_object_address_still_sees_every_byte() -> Result<(), Box<dyn std::error::Error>> {
    let base = content(0b111_1111);
    let renamed = present(&base, 1);
    assert_ne!(hash_theory(&base)?, hash_theory(&renamed)?);
    assert_eq!(hash_theory_content(&base)?, hash_theory_content(&renamed)?);
    Ok(())
}
