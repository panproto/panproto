//! Equality of theory content, by its definition.
//!
//! Two theories have the same content when their declarations agree as
//! sets, each declaration up to the names of its bound variables: a sort
//! up to its parameter names and the order of its constructors, an
//! operation up to its input names, an equation up to a bijective
//! renaming of its variables and its orientation, and every term up to
//! the names of its `let` and `case` binders and the order of its case
//! branches. Names of theories, equations and holes are labels and are
//! not compared. [`same_content`] decides this directly, by simultaneous
//! traversal with an explicit correspondence of names, matching each
//! case branch with an unmatched branch of the same constructor rather
//! than by position, and is the oracle for a content hash: two theories
//! hash alike exactly when it holds.

use std::collections::BTreeMap;

/// A term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    /// A variable.
    Var(String),
    /// An application.
    App(String, Vec<Self>),
    /// A hole (its name is a label).
    Hole,
    /// `let x = bound in body`.
    Let(String, Box<Self>, Box<Self>),
    /// A case analysis: scrutinee and branches (constructor, binders, body).
    Case(Box<Self>, Vec<(String, Vec<String>, Self)>),
}

/// A sort expression: a head applied to terms.
pub type SortExpr = (String, Vec<Term>);

/// A sort: name, parameter telescope, kind and constructors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sort {
    /// The sort's name.
    pub name: String,
    /// Each parameter's name and sort.
    pub params: Vec<(String, SortExpr)>,
    /// The kind, rendered.
    pub kind: String,
    /// The constructors of a closed sort.
    pub closure: Option<Vec<String>>,
}

/// An operation: name, input telescope with implicit flags, output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Op {
    /// The operation's name.
    pub name: String,
    /// Each input's name, sort and implicit flag.
    pub inputs: Vec<(String, SortExpr, bool)>,
    /// The output sort.
    pub output: SortExpr,
}

/// A theory's content.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Theory {
    /// Sorts.
    pub sorts: Vec<Sort>,
    /// Operations.
    pub ops: Vec<Op>,
    /// Undirected equations, as `(lhs, rhs)`.
    pub eqs: Vec<(Term, Term)>,
    /// Directed equations: sides, and the rest of the declaration rendered.
    pub directed_eqs: Vec<(Term, Term, String)>,
    /// Everything compared as written: policies and parent names, rendered.
    pub rest: Vec<String>,
}

/// A correspondence of names between two terms: bound pairs innermost
/// last, and a bijection of free names.
#[derive(Default, Clone)]
struct Correspondence {
    bound: Vec<(String, String)>,
    free: BTreeMap<String, String>,
    free_back: BTreeMap<String, String>,
}

impl Correspondence {
    fn vars(&mut self, a: &str, b: &str) -> bool {
        let left = self.bound.iter().rev().position(|(x, _)| x == a);
        let right = self.bound.iter().rev().position(|(_, y)| y == b);
        match (left, right) {
            (Some(i), Some(j)) => i == j,
            (None, None) => match (self.free.get(a), self.free_back.get(b)) {
                (Some(x), Some(y)) => x == b && y == a,
                (None, None) => {
                    self.free.insert(a.to_owned(), b.to_owned());
                    self.free_back.insert(b.to_owned(), a.to_owned());
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn terms(&mut self, a: &Term, b: &Term) -> bool {
        match (a, b) {
            (Term::Var(x), Term::Var(y)) => self.vars(x, y),
            (Term::App(f, xs), Term::App(g, ys)) => {
                f == g && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.terms(x, y))
            }
            (Term::Hole, Term::Hole) => true,
            (
                Term::Let(left_name, left_bound, left_body),
                Term::Let(right_name, right_bound, right_body),
            ) => {
                if !self.terms(left_bound, right_bound) {
                    return false;
                }
                self.bound.push((left_name.clone(), right_name.clone()));
                let agree = self.terms(left_body, right_body);
                self.bound.pop();
                agree
            }
            (
                Term::Case(left_scrutinee, left_branches),
                Term::Case(right_scrutinee, right_branches),
            ) => {
                if !self.terms(left_scrutinee, right_scrutinee)
                    || left_branches.len() != right_branches.len()
                {
                    return false;
                }
                // Branches correspond by constructor, whatever their
                // positions: the k-th branch of a constructor on one side
                // with the k-th branch of it on the other.
                let mut unmatched: Vec<&(String, Vec<String>, Term)> =
                    right_branches.iter().collect();
                for (left_ctor, left_binders, left_body) in left_branches {
                    let Some(at) = unmatched.iter().position(|(c, _, _)| c == left_ctor) else {
                        return false;
                    };
                    let (_, right_binders, right_body) = unmatched.remove(at);
                    if left_binders.len() != right_binders.len() {
                        return false;
                    }
                    let depth = self.bound.len();
                    self.bound.extend(
                        left_binders
                            .iter()
                            .cloned()
                            .zip(right_binders.iter().cloned()),
                    );
                    let agree = self.terms(left_body, right_body);
                    self.bound.truncate(depth);
                    if !agree {
                        return false;
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn sorts(&mut self, a: &SortExpr, b: &SortExpr) -> bool {
        a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(x, y)| self.terms(x, y))
    }
}

/// Two telescopes with their sorts, and a final sort read under the whole
/// telescope, agree up to the telescope's names.
fn telescopes(a: &[(String, SortExpr)], b: &[(String, SortExpr)]) -> Option<Correspondence> {
    if a.len() != b.len() {
        return None;
    }
    let mut c = Correspondence::default();
    for ((x, s), (y, t)) in a.iter().zip(b) {
        if !c.sorts(s, t) {
            return None;
        }
        c.bound.push((x.clone(), y.clone()));
    }
    Some(c)
}

fn same_sort(a: &Sort, b: &Sort) -> bool {
    let sorted = |c: &Option<Vec<String>>| {
        c.as_ref().map(|v| {
            let mut v = v.clone();
            v.sort();
            v
        })
    };
    a.name == b.name
        && a.kind == b.kind
        && sorted(&a.closure) == sorted(&b.closure)
        && telescopes(&a.params, &b.params).is_some()
}

fn same_op(a: &Op, b: &Op) -> bool {
    let ta: Vec<(String, SortExpr)> = a
        .inputs
        .iter()
        .map(|(n, s, _)| (n.clone(), s.clone()))
        .collect();
    let tb: Vec<(String, SortExpr)> = b
        .inputs
        .iter()
        .map(|(n, s, _)| (n.clone(), s.clone()))
        .collect();
    a.name == b.name
        && a.inputs
            .iter()
            .map(|i| i.2)
            .eq(b.inputs.iter().map(|i| i.2))
        && telescopes(&ta, &tb).is_some_and(|mut c| c.sorts(&a.output, &b.output))
}

fn same_sides(a: &(Term, Term), b: &(Term, Term)) -> bool {
    let mut c = Correspondence::default();
    c.terms(&a.0, &b.0) && c.terms(&a.1, &b.1)
}

fn same_equation(a: &(Term, Term), b: &(Term, Term)) -> bool {
    same_sides(a, b) || same_sides(a, &(b.1.clone(), b.0.clone()))
}

/// Every element of `xs` has a match in `ys` and every element of `ys` one
/// in `xs`.
fn same_set<T>(xs: &[T], ys: &[T], eq: impl Fn(&T, &T) -> bool) -> bool {
    xs.iter().all(|x| ys.iter().any(|y| eq(x, y))) && ys.iter().all(|y| xs.iter().any(|x| eq(x, y)))
}

/// Whether two theories have the same content.
#[must_use]
pub fn same_content(a: &Theory, b: &Theory) -> bool {
    same_set(&a.sorts, &b.sorts, same_sort)
        && same_set(&a.ops, &b.ops, same_op)
        && same_set(&a.eqs, &b.eqs, same_equation)
        && same_set(&a.directed_eqs, &b.directed_eqs, |x, y| {
            x.2 == y.2 && same_sides(&(x.0.clone(), x.1.clone()), &(y.0.clone(), y.1.clone()))
        })
        && same_set(&a.rest, &b.rest, |x, y| x == y)
}
