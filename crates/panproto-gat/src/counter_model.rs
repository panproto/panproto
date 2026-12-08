//! Refuting an equation with a finite model.
//!
//! [`counter_model_exists`] searches for a model of a theory, each carrier
//! finite and small, in which an equation fails. Such a model shows that
//! the theory does not entail the equation, which a bounded saturation
//! cannot show once the classes it would have to build are infinitely
//! many: a law with a variable on one side only, such as
//! `mul(x, zero()) = zero()`, makes the saturation of an equation it does
//! not settle grow at every round.
//!
//! The search applies to a theory whose sorts are open and have no
//! parameters, whose laws (its equations and its directed equations, each
//! read as an equality) are built from variables and applications, and
//! whose operations that a law or the equation mentions take explicit
//! inputs only. It interprets those operations, over the sorts of their
//! inputs and outputs and of the variables (the *used* sorts): any table
//! for another operation, over one element for each other sort, completes
//! a model. It takes the *size assignments*, a number of elements from 1
//! to [`COUNTER_MODEL_ELEMENTS`] for each used sort, in order of their
//! total and, for one total, lexicographically over the used sorts in
//! declaration order.
//! For each it fills the operations' tables depth first: the operations by
//! name, each one's cells by input tuple (the first input most
//! significant), each cell's values in increasing order, a cell whose
//! output carrier has one element represented by the constant 0. It abandons a partial
//! table as soon as a law fails under some assignment of elements to its
//! variables (both sides having values, and different ones; the
//! assignments taken in order with the first variable by name changing
//! fastest), and a
//! complete one in which the equation holds. Every size assignment it
//! starts, every value it tries in a cell, and every assignment of
//! elements to the variables of a law or the equation it checks counts
//! one step, and the search stops, finding nothing, when the steps would
//! exceed [`COUNTER_MODEL_STEPS`]. A model it finds is a model of the
//! theory in which the equation fails; it misses one only when every such
//! model has a carrier of more than [`COUNTER_MODEL_ELEMENTS`] elements
//! or lies past the steps. Its memory is the tables and one assignment of
//! elements at a time, and its work is bounded by the two constants.
//!
//! [`distinct_variables_refuted`] applies the search to `x = y` for two
//! variables that nothing in the equation gives a sort: they may be of any
//! sort, so it refutes the equation only when, for every sort in
//! declaration order, a model with two different elements of that sort
//! satisfies the laws, all the sorts sharing one budget of steps.

use std::collections::BTreeSet;
use std::sync::Arc;

use rustc_hash::FxHashMap;

use crate::eq::Term;
use crate::op::Implicit;
use crate::sort::{SortClosure, SortExpr};
use crate::theory::Theory;
use crate::typecheck::VarContext;

/// The most elements a carrier of a counter-model has.
pub const COUNTER_MODEL_ELEMENTS: usize = 3;

/// The most steps the counter-model search for one equation takes.
///
/// A step is a size assignment started, a cell value tried or an
/// assignment of elements checked. Each is one evaluation of the two
/// sides of a law or less, so the search's time is linear in this bound.
pub const COUNTER_MODEL_STEPS: usize = 1 << 20;

/// A term over the finite signature: a variable by position, or an
/// operation by position applied to terms.
enum Expr {
    Var(usize),
    App(usize, Vec<Self>),
}

/// An operation of the finite signature: its input sorts and output sort,
/// by position among the sorts.
struct Symbol {
    inputs: Vec<usize>,
    output: usize,
}

/// An equation over the finite signature: its two sides and the sort of
/// each of its variables.
struct Law {
    lhs: Expr,
    rhs: Expr,
    variables: Vec<usize>,
}

/// The finite signature of a theory and its laws.
struct Signature {
    sorts: Vec<Arc<str>>,
    symbols: Vec<Symbol>,
    index: FxHashMap<Arc<str>, usize>,
    laws: Vec<Law>,
}

/// Whether some model of `theory`, within the bounds the module
/// documentation describes, makes `lhs = rhs` (its variables' sorts in
/// `context`) fail for some values of its variables. `laws` are the
/// theory's laws with their variables' sorts. `false` when no model
/// within the bounds does, or the search does not apply.
pub fn counter_model_exists(
    lhs: &Term,
    rhs: &Term,
    context: &VarContext,
    theory: &Theory,
    laws: &[(Term, Term, VarContext)],
) -> bool {
    let mut steps = COUNTER_MODEL_STEPS;
    refuted(lhs, rhs, context, theory, laws, &mut steps)
}

/// Whether, for every sort of `theory` in declaration order, some model
/// within the bounds the module documentation describes has two
/// different elements of that sort, so that `x = y` fails for `x` and
/// `y` of that sort. The sorts share one budget of
/// [`COUNTER_MODEL_STEPS`]. Two variables that nothing else fixes may be
/// of any sort, so the equation is refuted only when it fails at each.
/// `false` when `theory` has no sorts, when some sort has no such model
/// within the bounds, or when the search does not apply.
pub fn distinct_variables_refuted(
    x: &Arc<str>,
    y: &Arc<str>,
    theory: &Theory,
    laws: &[(Term, Term, VarContext)],
) -> bool {
    let (lhs, rhs) = (Term::Var(Arc::clone(x)), Term::Var(Arc::clone(y)));
    let mut steps = COUNTER_MODEL_STEPS;
    !theory.sorts.is_empty()
        && theory.sorts.iter().all(|sort| {
            let sort = SortExpr::Name(Arc::clone(&sort.name));
            let context: VarContext = [(Arc::clone(x), sort.clone()), (Arc::clone(y), sort)]
                .into_iter()
                .collect();
            refuted(&lhs, &rhs, &context, theory, laws, &mut steps)
        })
}

/// [`counter_model_exists`] within the `steps` left, taking the steps it
/// uses from them.
fn refuted(
    lhs: &Term,
    rhs: &Term,
    context: &VarContext,
    theory: &Theory,
    laws: &[(Term, Term, VarContext)],
    steps: &mut usize,
) -> bool {
    let Some((signature, goal)) = Signature::of(theory, laws, (lhs, rhs, context)) else {
        return false;
    };
    let mut found = false;
    let count = signature.sorts.len();
    let mut sizes = vec![1; count];
    for total in count..=count * COUNTER_MODEL_ELEMENTS {
        let stopped = size_assignments(&mut sizes, 0, total, &mut |sizes| {
            if *steps == 0 {
                return true;
            }
            *steps -= 1;
            let Some(mut model) = Model::new(&signature, sizes) else {
                return false;
            };
            match model.search(&signature, &goal, steps) {
                Search::Found => {
                    found = true;
                    true
                }
                Search::Exhausted => true,
                Search::None => false,
            }
        });
        if stopped {
            break;
        }
    }
    found
}

/// How a depth-first search of a size assignment's tables ended.
enum Search {
    /// A model of the theory in which the equation fails.
    Found,
    /// The steps ran out.
    Exhausted,
    /// Every table was abandoned.
    None,
}

/// Visit every size assignment that keeps `sizes[..position]` and totals
/// `total`, lexicographically, until `visit` returns `true`. Returns
/// whether it did.
fn size_assignments(
    sizes: &mut [usize],
    position: usize,
    total: usize,
    visit: &mut impl FnMut(&[usize]) -> bool,
) -> bool {
    let rest = sizes.len() - position;
    if rest == 0 {
        return total == 0 && visit(sizes);
    }
    for size in 1..=COUNTER_MODEL_ELEMENTS {
        let Some(left) = total.checked_sub(size) else {
            break;
        };
        if left < rest - 1 || left > (rest - 1) * COUNTER_MODEL_ELEMENTS {
            continue;
        }
        sizes[position] = size;
        if size_assignments(sizes, position + 1, left, visit) {
            return true;
        }
    }
    false
}

impl Signature {
    /// The finite signature of `theory` for `laws` and `goal`, with the
    /// goal over it, or `None` when the search does not apply. It holds
    /// the operations a law or the goal mentions and the sorts of their
    /// inputs and outputs and of the variables: any table for another
    /// operation, over one element for each other sort, completes a model.
    fn of(
        theory: &Theory,
        laws: &[(Term, Term, VarContext)],
        (lhs, rhs, context): (&Term, &Term, &VarContext),
    ) -> Option<(Self, Law)> {
        if theory
            .sorts
            .iter()
            .any(|sort| !sort.params.is_empty() || !matches!(sort.closure, SortClosure::Open))
        {
            return None;
        }
        let equations: Vec<(&Term, &Term, &VarContext)> = laws
            .iter()
            .map(|(l, r, c)| (l, r, c))
            .chain(std::iter::once((lhs, rhs, context)))
            .collect();
        let mut names: BTreeSet<Arc<str>> = BTreeSet::new();
        let mut used: BTreeSet<Arc<str>> = BTreeSet::new();
        for &(l, r, c) in &equations {
            for side in [l, r] {
                mentioned(side, &mut names);
                for v in side.free_vars() {
                    if let Some(SortExpr::Name(sort)) = c.get(&v) {
                        used.insert(Arc::clone(sort));
                    }
                }
            }
        }
        let mut declarations = Vec::with_capacity(names.len());
        for name in &names {
            let op = theory.find_op(name)?;
            for (_, sort, implicit) in &op.inputs {
                if matches!(implicit, Implicit::Yes) {
                    return None;
                }
                used.insert(Arc::clone(sort.head()));
            }
            used.insert(Arc::clone(op.output.head()));
            declarations.push((name, op));
        }
        let mut sorts: Vec<Arc<str>> = Vec::new();
        for sort in &theory.sorts {
            if used.contains(&sort.name) && !sorts.contains(&sort.name) {
                sorts.push(Arc::clone(&sort.name));
            }
        }
        let mut signature = Self {
            sorts,
            symbols: Vec::new(),
            index: FxHashMap::default(),
            laws: Vec::new(),
        };
        for (name, op) in declarations {
            let inputs = op
                .inputs
                .iter()
                .map(|(_, sort, _)| signature.sort(sort))
                .collect::<Option<Vec<usize>>>()?;
            let output = signature.sort(&op.output)?;
            signature
                .index
                .insert(Arc::clone(name), signature.symbols.len());
            signature.symbols.push(Symbol { inputs, output });
        }
        for (l, r, c) in laws {
            let law = signature.law(l, r, c)?;
            signature.laws.push(law);
        }
        let goal = signature.law(lhs, rhs, context)?;
        Some((signature, goal))
    }

    /// The position of a sort that is a declared name.
    fn sort(&self, expr: &SortExpr) -> Option<usize> {
        match expr {
            SortExpr::Name(name) => self.sorts.iter().position(|s| s == name),
            SortExpr::App { .. } => None,
        }
    }

    /// `lhs = rhs` over the signature, its variables' sorts in `context`,
    /// or `None` when a side is not built from variables of declared
    /// sorts and applications of declared operations at their arity.
    fn law(&self, lhs: &Term, rhs: &Term, context: &VarContext) -> Option<Law> {
        let names: BTreeSet<Arc<str>> =
            lhs.free_vars().into_iter().chain(rhs.free_vars()).collect();
        let names: Vec<Arc<str>> = names.into_iter().collect();
        let lhs = self.expr(lhs, &names)?;
        let rhs = self.expr(rhs, &names)?;
        let variables = names
            .iter()
            .map(|name| self.sort(context.get(name)?))
            .collect::<Option<Vec<usize>>>()?;
        Some(Law {
            lhs,
            rhs,
            variables,
        })
    }

    /// `term` over the signature, each variable by its position in
    /// `names`.
    fn expr(&self, term: &Term, names: &[Arc<str>]) -> Option<Expr> {
        match term {
            Term::Var(v) => names.iter().position(|n| n == v).map(Expr::Var),
            Term::App { op, args } => {
                let symbol = *self.index.get(op)?;
                if self.symbols[symbol].inputs.len() != args.len() {
                    return None;
                }
                let args = args
                    .iter()
                    .map(|a| self.expr(a, names))
                    .collect::<Option<Vec<Expr>>>()?;
                Some(Expr::App(symbol, args))
            }
            Term::Case { .. } | Term::Let { .. } | Term::Hole { .. } => None,
        }
    }
}

/// Add the name of every operation `term` applies to `names`.
fn mentioned(term: &Term, names: &mut BTreeSet<Arc<str>>) {
    match term {
        Term::App { op, args } => {
            names.insert(Arc::clone(op));
            for arg in args {
                mentioned(arg, names);
            }
        }
        Term::Case {
            scrutinee,
            branches,
        } => {
            mentioned(scrutinee, names);
            for branch in branches {
                mentioned(&branch.body, names);
            }
        }
        Term::Let { bound, body, .. } => {
            mentioned(bound, names);
            mentioned(body, names);
        }
        Term::Var(_) | Term::Hole { .. } => {}
    }
}

/// The number of input tuples of `symbol` under `sizes`.
fn cells(symbol: &Symbol, sizes: &[usize]) -> Option<usize> {
    symbol
        .inputs
        .iter()
        .try_fold(1usize, |n, &s| n.checked_mul(sizes[s]))
}

/// A finite model under construction: the carrier sizes and each
/// operation's table, a cell `None` until filled.
struct Model<'s> {
    sizes: &'s [usize],
    tables: Vec<Vec<Option<usize>>>,
    /// The cells left to fill, as (operation, cell), each with more than
    /// one possible value.
    open: Vec<(usize, usize)>,
}

impl<'s> Model<'s> {
    /// The empty tables under `sizes`, or `None` when the total number of
    /// undecided cells exceeds [`COUNTER_MODEL_STEPS`]. An operation into
    /// a singleton has one possible result for every tuple, so it has
    /// no cells to store.
    fn new(signature: &Signature, sizes: &'s [usize]) -> Option<Self> {
        let mut tables = Vec::with_capacity(signature.symbols.len());
        let mut open = Vec::new();
        for (index, symbol) in signature.symbols.iter().enumerate() {
            if sizes[symbol.output] == 1 {
                tables.push(Vec::new());
                continue;
            }
            let count = cells(symbol, sizes).filter(|&n| n <= COUNTER_MODEL_STEPS - open.len())?;
            tables.push(vec![None; count]);
            open.extend((0..count).map(|cell| (index, cell)));
        }
        Some(Self {
            sizes,
            tables,
            open,
        })
    }

    /// Fill the open cells in order, depth first, until a complete table
    /// breaks `goal` and no law. A partial table is abandoned as soon as a
    /// law breaks under it. Each value tried and each assignment of
    /// elements checked counts a step.
    fn search(&mut self, signature: &Signature, goal: &Law, steps: &mut usize) -> Search {
        let mut filled = 0;
        loop {
            let mut consistent = true;
            for law in &signature.laws {
                match self.breaks(signature, law, steps) {
                    Some(false) => {}
                    Some(true) => {
                        consistent = false;
                        break;
                    }
                    None => return Search::Exhausted,
                }
            }
            if consistent {
                if let Some(&(symbol, cell)) = self.open.get(filled) {
                    if *steps == 0 {
                        return Search::Exhausted;
                    }
                    *steps -= 1;
                    self.tables[symbol][cell] = Some(0);
                    filled += 1;
                    continue;
                }
                match self.breaks(signature, goal, steps) {
                    Some(true) => return Search::Found,
                    Some(false) => {}
                    None => return Search::Exhausted,
                }
            }
            // Advance the last filled cell to its next value, emptying the
            // cells whose values are used up.
            loop {
                let Some(last) = filled.checked_sub(1) else {
                    return Search::None;
                };
                let (symbol, cell) = self.open[last];
                let next = self.tables[symbol][cell].map_or(0, |value| value + 1);
                if next < self.sizes[signature.symbols[symbol].output] {
                    if *steps == 0 {
                        return Search::Exhausted;
                    }
                    *steps -= 1;
                    self.tables[symbol][cell] = Some(next);
                    break;
                }
                self.tables[symbol][cell] = None;
                filled = last;
            }
        }
    }

    /// Whether some assignment of elements to the variables of `law`
    /// gives its two sides values, and different ones, each assignment
    /// checked counting a step; `None` when the steps run out first.
    fn breaks(&self, signature: &Signature, law: &Law, steps: &mut usize) -> Option<bool> {
        let mut values = vec![0; law.variables.len()];
        loop {
            if *steps == 0 {
                return None;
            }
            *steps -= 1;
            if let (Some(l), Some(r)) = (
                self.eval(signature, &law.lhs, &values),
                self.eval(signature, &law.rhs, &values),
            ) && l != r
            {
                return Some(true);
            }
            let mut position = 0;
            loop {
                let Some(&sort) = law.variables.get(position) else {
                    return Some(false);
                };
                values[position] += 1;
                if values[position] < self.sizes[sort] {
                    break;
                }
                values[position] = 0;
                position += 1;
            }
        }
    }

    /// The value of `expr` under `values`, or `None` when it needs a cell
    /// not yet filled.
    fn eval(&self, signature: &Signature, expr: &Expr, values: &[usize]) -> Option<usize> {
        match expr {
            Expr::Var(position) => values.get(*position).copied(),
            Expr::App(symbol, args) => {
                let declaration = &signature.symbols[*symbol];
                if self.sizes[declaration.output] == 1 {
                    return Some(0);
                }
                let mut cell = 0;
                for (arg, &sort) in args.iter().zip(&declaration.inputs) {
                    cell = cell * self.sizes[sort] + self.eval(signature, arg, values)?;
                }
                *self.tables[*symbol].get(cell)?
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::Equation;
    use crate::op::Operation;
    use crate::sort::Sort;
    use crate::typecheck::infer_var_sorts;

    fn mul(a: Term, b: Term) -> Term {
        Term::app("mul", vec![a, b])
    }

    fn band(laws: Vec<(Term, Term)>) -> (Theory, Vec<(Term, Term, VarContext)>) {
        let eqs: Vec<Equation> = laws
            .into_iter()
            .enumerate()
            .map(|(i, (l, r))| Equation::new(format!("e{i}"), l, r))
            .collect();
        let theory = Theory::new(
            "Band",
            vec![Sort::simple("M")],
            vec![Operation::new(
                "mul",
                vec![("a".into(), "M".into()), ("b".into(), "M".into())],
                "M",
            )],
            eqs.clone(),
        );
        let laws = eqs
            .iter()
            .map(|eq| {
                let context = infer_var_sorts(eq, &theory).unwrap_or_default();
                (eq.lhs.clone(), eq.rhs.clone(), context)
            })
            .collect();
        (theory, laws)
    }

    fn context(names: &[&str]) -> VarContext {
        names
            .iter()
            .map(|n| (Arc::from(*n), SortExpr::Name(Arc::from("M"))))
            .collect()
    }

    /// The two-element left-zero band (`mul(a, b) = a`) satisfies `idem`
    /// and breaks commutativity. Every model of `lproj` satisfies `idem`,
    /// so no model refutes `idem` from `lproj`.
    #[test]
    fn a_two_element_counter_model_refutes_commutativity_of_a_band() {
        let (x, y) = (Term::var("x"), Term::var("y"));
        let (theory, laws) = band(vec![(mul(x.clone(), x.clone()), x.clone())]);
        assert!(counter_model_exists(
            &mul(x.clone(), y.clone()),
            &mul(y.clone(), x.clone()),
            &context(&["x", "y"]),
            &theory,
            &laws,
        ));
        // Every model of `lproj` satisfies `idem`, so none refutes it.
        let (theory, laws) = band(vec![(mul(x.clone(), y), x.clone())]);
        assert!(!counter_model_exists(
            &mul(x.clone(), x.clone()),
            &x,
            &context(&["x"]),
            &theory,
            &laws,
        ));
    }

    /// `x = y` fails in the two-element left-zero band, a model of `idem`;
    /// under `lproj : mul(x, y) = x` and `rproj : mul(x, y) = y` every
    /// model has one element, so nothing refutes it.
    #[test]
    fn distinct_variables_are_refuted_only_by_a_model_with_two_elements() {
        let (x, y) = (Term::var("x"), Term::var("y"));
        let (a, b): (Arc<str>, Arc<str>) = (Arc::from("a"), Arc::from("b"));
        let (theory, laws) = band(vec![(mul(x.clone(), x.clone()), x.clone())]);
        assert!(distinct_variables_refuted(&a, &b, &theory, &laws));
        let (theory, laws) = band(vec![
            (mul(x.clone(), y.clone()), x.clone()),
            (mul(x, y.clone()), y),
        ]);
        assert!(!distinct_variables_refuted(&a, &b, &theory, &laws));
    }

    /// Size assignments come in order of their total, then
    /// lexicographically.
    #[test]
    fn size_assignments_are_ordered_by_total_then_lexicographically() {
        let mut seen = Vec::new();
        let mut sizes = vec![1; 2];
        for total in 2..=2 * COUNTER_MODEL_ELEMENTS {
            size_assignments(&mut sizes, 0, total, &mut |s| {
                seen.push(s.to_vec());
                false
            });
        }
        assert_eq!(
            seen,
            vec![
                vec![1, 1],
                vec![1, 2],
                vec![2, 1],
                vec![1, 3],
                vec![2, 2],
                vec![3, 1],
                vec![2, 3],
                vec![3, 2],
                vec![3, 3],
            ]
        );
    }
}
