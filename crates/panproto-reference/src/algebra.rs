//! Finite algebras of first-order signatures, their homomorphisms, and the
//! reduct along a signature morphism.
//!
//! The definitions are the textbook ones, computed by brute force: an
//! algebra is a carrier per sort and a total table per operation, a
//! homomorphism is a sort-indexed function that commutes with every table,
//! and [`homs`] enumerates every sort-indexed function and keeps those that
//! commute. They are the oracle for the free extension and the right Kan
//! extension of models along a theory morphism: those are characterized up
//! to isomorphism by the bijections `Hom(Σ M, N) ≅ Hom(M, Δ N)` and
//! `Hom(Δ N, M) ≅ Hom(N, Π M)`, which a test checks by comparing the
//! hom-sets these functions enumerate.

use std::collections::{BTreeMap, BTreeSet};

/// A sort or operation name.
pub type Name = String;

/// An element of a carrier, compared by its rendering.
pub type Elem = String;

/// A first-order signature: sorts, and operations with their input sorts
/// and output sort.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The sorts.
    pub sorts: Vec<Name>,
    /// Each operation's name, input sorts, and output sort.
    pub ops: Vec<(Name, Vec<Name>, Name)>,
}

/// A term over a signature whose variables are argument positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    /// The argument at this position.
    Arg(usize),
    /// An operation applied to terms.
    App(Name, Vec<Self>),
}

/// An equation between two terms over variables of the given sorts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equation {
    /// The sorts of the variables, by position.
    pub vars: Vec<Name>,
    /// The left side.
    pub lhs: Term,
    /// The right side.
    pub rhs: Term,
}

/// A finite algebra: a carrier per sort and a total table per operation.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Algebra {
    /// Each sort's carrier.
    pub carriers: BTreeMap<Name, BTreeSet<Elem>>,
    /// Each operation's table, from argument tuples to results.
    pub tables: BTreeMap<Name, BTreeMap<Vec<Elem>, Elem>>,
}

/// A homomorphism: one function per sort, as a map on elements.
pub type Hom = BTreeMap<Name, BTreeMap<Elem, Elem>>;

/// The value of a term in an algebra under an assignment of the argument
/// positions, or `None` when a table lacks an entry.
#[must_use]
pub fn eval(algebra: &Algebra, term: &Term, args: &[Elem]) -> Option<Elem> {
    match term {
        Term::Arg(i) => args.get(*i).cloned(),
        Term::App(op, sub) => {
            let values: Option<Vec<Elem>> = sub.iter().map(|t| eval(algebra, t, args)).collect();
            algebra.tables.get(op)?.get(&values?).cloned()
        }
    }
}

/// Every tuple of the product of `domains`, in lexicographic order.
#[must_use]
pub fn tuples(domains: &[Vec<Elem>]) -> Vec<Vec<Elem>> {
    let mut out = vec![Vec::new()];
    for domain in domains {
        let mut next = Vec::with_capacity(out.len() * domain.len());
        for prefix in &out {
            for e in domain {
                let mut t = prefix.clone();
                t.push(e.clone());
                next.push(t);
            }
        }
        out = next;
    }
    out
}

fn carrier_vec(algebra: &Algebra, sort: &str) -> Vec<Elem> {
    algebra
        .carriers
        .get(sort)
        .map(|c| c.iter().cloned().collect())
        .unwrap_or_default()
}

/// Whether `algebra` is a total algebra of `sig` satisfying `equations`.
#[must_use]
pub fn is_model(sig: &Signature, equations: &[Equation], algebra: &Algebra) -> bool {
    for (op, inputs, output) in &sig.ops {
        let domains: Vec<Vec<Elem>> = inputs.iter().map(|s| carrier_vec(algebra, s)).collect();
        let Some(table) = algebra.tables.get(op) else {
            return false;
        };
        for args in tuples(&domains) {
            match table.get(&args) {
                Some(v) if algebra.carriers.get(output).is_some_and(|c| c.contains(v)) => {}
                _ => return false,
            }
        }
    }
    equations.iter().all(|eq| {
        let domains: Vec<Vec<Elem>> = eq.vars.iter().map(|s| carrier_vec(algebra, s)).collect();
        tuples(&domains).iter().all(|args| {
            let l = eval(algebra, &eq.lhs, args);
            l.is_some() && l == eval(algebra, &eq.rhs, args)
        })
    })
}

/// Every homomorphism from `a` to `b` over `sig`, by enumerating every
/// sort-indexed function and keeping those that commute with every
/// operation.
#[must_use]
pub fn homs(sig: &Signature, a: &Algebra, b: &Algebra) -> Vec<Hom> {
    let mut candidates: Vec<Hom> = vec![Hom::new()];
    for sort in &sig.sorts {
        let source = carrier_vec(a, sort);
        let target = carrier_vec(b, sort);
        let mut next = Vec::new();
        for images in tuples(&vec![target; source.len()]) {
            let f: BTreeMap<Elem, Elem> = source.iter().cloned().zip(images).collect();
            for partial in &candidates {
                let mut h = partial.clone();
                h.insert(sort.clone(), f.clone());
                next.push(h);
            }
        }
        candidates = next;
    }
    candidates
        .into_iter()
        .filter(|h| commutes(sig, a, b, h))
        .collect()
}

fn commutes(sig: &Signature, a: &Algebra, b: &Algebra, h: &Hom) -> bool {
    sig.ops.iter().all(|(op, inputs, output)| {
        let domains: Vec<Vec<Elem>> = inputs.iter().map(|s| carrier_vec(a, s)).collect();
        tuples(&domains).iter().all(|args| {
            let mapped: Option<Vec<Elem>> = args
                .iter()
                .zip(inputs)
                .map(|(x, s)| h.get(s)?.get(x).cloned())
                .collect();
            let lhs = a
                .tables
                .get(op)
                .and_then(|t| t.get(args))
                .and_then(|v| h.get(output)?.get(v).cloned());
            let rhs = mapped.and_then(|m| b.tables.get(op)?.get(&m).cloned());
            lhs.is_some() && lhs == rhs
        })
    })
}

/// The image of a domain operation under a signature morphism: an
/// operation of the codomain, or a term over the codomain whose argument
/// positions are the domain operation's arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpImage {
    /// A codomain operation.
    Op(Name),
    /// A derived term.
    Term(Term),
}

/// The reduct of a codomain algebra along a signature morphism: the domain
/// algebra whose carrier at `s` is `b`'s at `sort_map[s]` and whose table
/// for `o` is `b`'s evaluation of `op_map[o]`.
#[must_use]
pub fn reduct(
    domain: &Signature,
    sort_map: &BTreeMap<Name, Name>,
    op_map: &BTreeMap<Name, OpImage>,
    b: &Algebra,
) -> Option<Algebra> {
    let mut out = Algebra::default();
    for sort in &domain.sorts {
        out.carriers
            .insert(sort.clone(), b.carriers.get(sort_map.get(sort)?)?.clone());
    }
    for (op, inputs, _) in &domain.ops {
        let domains: Vec<Vec<Elem>> = inputs.iter().map(|s| carrier_vec(&out, s)).collect();
        let term = match op_map.get(op)? {
            OpImage::Op(name) => {
                Term::App(name.clone(), (0..inputs.len()).map(Term::Arg).collect())
            }
            OpImage::Term(t) => t.clone(),
        };
        let mut table = BTreeMap::new();
        for args in tuples(&domains) {
            let v = eval(b, &term, &args)?;
            table.insert(args, v);
        }
        out.tables.insert(op.clone(), table);
    }
    Some(out)
}

/// The reduct of a homomorphism: its components at the images of the
/// domain sorts.
#[must_use]
pub fn reduct_hom(domain: &Signature, sort_map: &BTreeMap<Name, Name>, h: &Hom) -> Option<Hom> {
    domain
        .sorts
        .iter()
        .map(|s| Some((s.clone(), h.get(sort_map.get(s)?)?.clone())))
        .collect()
}

/// The composite `g ∘ f` of two homomorphisms over the sorts `sorts`.
#[must_use]
pub fn compose(sorts: &[Name], f: &Hom, g: &Hom) -> Option<Hom> {
    sorts
        .iter()
        .map(|s| {
            let fs = f.get(s)?;
            let gs = g.get(s)?;
            let composite: Option<BTreeMap<Elem, Elem>> = fs
                .iter()
                .map(|(x, y)| Some((x.clone(), gs.get(y)?.clone())))
                .collect();
            Some((s.clone(), composite?))
        })
        .collect()
}
