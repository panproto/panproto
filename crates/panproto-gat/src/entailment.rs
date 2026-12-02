//! Deciding, within a budget, whether a theory entails an equation.
//!
//! [`decide_equation`] decides `lhs = rhs` in a theory `T` by equality
//! saturation. The two sides go into an e-graph, a set of terms closed
//! under subterms and partitioned into classes of terms known equal, with
//! each variable of the equation, and each implicit variable its sorts
//! mention, read as a fresh constant of its sort. Rounds then find
//! *instances* of the laws of `T` (its equations and its directed
//! equations, each read as an equality): a law `l = r` with an assignment
//! of a class to each of its variables, respecting their sorts, such that
//! the matched side under the assignment is a term of the e-graph. A
//! *directed* round matches only the left side of each *rewrite rule*, a
//! directed equation whose right side has no variable its left side lacks;
//! an *undirected* round matches either side of every law. Every
//! instance's two sides are added and their classes joined, and the
//! classes are closed under congruence. The search runs directed rounds
//! until one changes nothing, then an undirected round, and repeats, so a
//! derivation by the directed equations read as rewrite rules is found
//! before the e-graph grows by reading them right to left. The equation is
//! derivable as soon as its two sides share a class.
//!
//! Every step only adds consequences of `T`, so a derivable verdict is
//! sound. When an undirected round changes nothing, each class holds every
//! term `T` proves equal to one of its terms, so the equation is not
//! derivable,
//! provided nothing escaped the search: every law of `T` was usable (well
//! typed and free of `case`, `let` and holes), every term added had a
//! sort, and no instance had a variable that the matched side does not
//! bind (it ranges over terms outside the e-graph). A law that escaped in
//! the last way is made up for by *completion*: every operation is
//! applied to every tuple of classes that fits its inputs, and the rounds
//! go on; when a saturated e-graph lacks no application, its classes are
//! a finite model of `T` in which the two sides differ, so again the
//! equation is not derivable. Any other escape leaves a saturated search
//! undecided.
//!
//! The search is bounded by its *capacity*: the number of distinct terms
//! of the e-graph of the two sides, plus `budget`. It stops undecided as
//! soon as the e-graph holds more distinct terms than the capacity, or the
//! instances of a round, the partial assignments of one match, or the
//! partial tuples or missing applications of a completion outnumber it.
//! Every list the search keeps is thus at most the capacity long, each of
//! its entries no longer than a law's variables or an operation's inputs,
//! so its memory is linear in the capacity; and every round but the last
//! adds a term or joins two classes, or is a directed round followed by
//! one that does, so the number of rounds is bounded too.
//!
//! A search that stops undecided is followed by a search for a finite
//! counter-model (the `counter_model` module): a model of `T`, each
//! carrier of at most [`COUNTER_MODEL_ELEMENTS`] elements, in which the
//! equation fails, within [`COUNTER_MODEL_STEPS`] steps. One found shows
//! `T` does not entail the equation.
//!
//! [`COUNTER_MODEL_ELEMENTS`]: crate::COUNTER_MODEL_ELEMENTS
//! [`COUNTER_MODEL_STEPS`]: crate::COUNTER_MODEL_STEPS

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::counter_model::{counter_model_exists, distinct_variables_refuted};
use crate::eq::{Equation, Term, normalize_with_status};
use crate::morphism::equal_in_context;
use crate::op::Implicit;
use crate::sort::{SortExpr, sort_exprs_agree};
use crate::theory::Theory;
use crate::typecheck::{VarContext, check_term, infer_var_sorts, typecheck_term};

/// Whether a theory entails an equation, as far as [`decide_equation`]
/// can tell within its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Derivability {
    /// The two sides were joined by instances of the theory's laws.
    Derivable,
    /// The search saturated without joining the two sides, and nothing
    /// escaped it, so the theory does not entail the equation.
    NotDerivable,
    /// The search stopped at its capacity, or saturated after something
    /// escaped it, so the question is open.
    Unknown,
}

/// Decide whether `theory` entails `lhs = rhs`, its variables universally
/// quantified.
///
/// The decision is the saturation the module documentation describes,
/// its capacity the number of distinct terms of `lhs` and `rhs` together
/// plus `budget`: the e-graph may grow by at most `budget` terms, and no
/// list the search keeps may outnumber the capacity. Memory and work are
/// thus bounded by the size of the equation and `budget`, whatever the
/// laws of `theory`; a search that would outgrow them is
/// [`Derivability::Unknown`], never [`Derivability::Derivable`].
///
/// Two sides that agree in one context are derivable at once, and two
/// distinct variables are decided by whether any law could rewrite a
/// whole variable; when one could, they are not derivable when, for
/// every sort of `theory`, the counter-model search finds a model with
/// two different elements of that sort. Otherwise the variables' sorts are those inferred from
/// the argument positions they fill, a side that is a variable taking the
/// other side's sort, and an equation that does not typecheck under them
/// is [`Derivability::Unknown`]. A saturation that stops undecided is
/// followed by the counter-model search, whose bounds
/// ([`crate::COUNTER_MODEL_ELEMENTS`],
/// [`crate::COUNTER_MODEL_STEPS`]) do not depend on `budget`;
/// a counter-model found makes the equation
/// [`Derivability::NotDerivable`].
#[must_use]
pub fn decide_equation(lhs: &Term, rhs: &Term, theory: &Theory, budget: usize) -> Derivability {
    if equal_in_context(lhs, rhs) {
        return Derivability::Derivable;
    }
    if let (Term::Var(x), Term::Var(y)) = (lhs, rhs) {
        let verdict = distinct_variables(theory);
        if verdict == Derivability::Unknown
            && let Some(laws) = laws_with_sorts(theory)
            && distinct_variables_refuted(x, y, theory, &laws)
        {
            return Derivability::NotDerivable;
        }
        return verdict;
    }
    let Some(context) = equation_sorts(lhs, rhs, theory) else {
        return Derivability::Unknown;
    };
    let verdict = match Saturation::start(theory, &context, lhs, rhs, budget) {
        Ok(mut search) => search.run(),
        Err(stop) => stop,
    };
    if verdict == Derivability::Unknown
        && let Some(laws) = laws_with_sorts(theory)
        && counter_model_exists(&contract(lhs), &contract(rhs), &context, theory, &laws)
    {
        return Derivability::NotDerivable;
    }
    verdict
}

/// Every law of `theory` (its equations, then its directed equations) with
/// the sorts of its variables, or `None` when one is not usable.
fn laws_with_sorts(theory: &Theory) -> Option<Vec<(Term, Term, VarContext)>> {
    theory
        .eqs
        .iter()
        .map(|eq| (&eq.lhs, &eq.rhs))
        .chain(theory.directed_eqs.iter().map(|de| (&de.lhs, &de.rhs)))
        .map(|(l, r)| usable_law(l, r, theory, false).map(|law| (law.lhs, law.rhs, law.context)))
        .collect()
}

/// A node or class of the e-graph, by the index of a node.
type Id = usize;

/// An e-graph node: an operation applied to classes, or a constant
/// standing for a variable or an opaque term (each constant its own node).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node {
    App(Arc<str>, Vec<Id>),
    Atom,
}

/// The sort of a node or class: a sort name applied to classes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ClassSort {
    head: Arc<str>,
    args: Vec<Id>,
}

/// A law of the theory in usable form: its two sides, the sorts of its
/// variables (implicit variables appear only inside those sorts), and
/// whether it is a rewrite rule (a directed equation whose right side has
/// no variable its left side lacks).
struct Law {
    lhs: Term,
    rhs: Term,
    context: VarContext,
    rule: bool,
}

/// Which sides of which laws a round matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// The left side of each rewrite rule.
    Directed,
    /// Either side of every law.
    Undirected,
}

/// An instance of a law: the law's position and the class of each of
/// its variables, by name.
type Instance = (usize, Vec<(Arc<str>, Id)>);

/// An assignment of classes to the variables of a law, implicit ones
/// included.
type Binding = BTreeMap<Arc<str>, Id>;

/// Each class's operation nodes: the operation and the child classes.
type Members = FxHashMap<Id, Vec<(Arc<str>, Vec<Id>)>>;

/// A tuple of classes for an operation's explicit inputs, with the
/// assignment of its input names it fixes.
type Fitted = (Vec<Id>, FxHashMap<Arc<str>, Id>);

/// The sort of a goal constant to give, and the names its arguments
/// mention; `None` when it has none to give.
type PendingSort = Option<(SortExpr, BTreeSet<Arc<str>>)>;

/// The state of one saturation.
struct Saturation<'t> {
    theory: &'t Theory,
    /// The most distinct terms the e-graph may hold, and the most entries
    /// any list of the search may hold.
    capacity: usize,
    laws: Vec<Law>,
    nodes: Vec<Node>,
    node_sorts: Vec<Option<ClassSort>>,
    parent: Vec<Id>,
    size: Vec<usize>,
    /// Each operation node, keyed with its children's classes as of the
    /// last rebuild or its creation, to its node.
    memo: FxHashMap<Node, Id>,
    /// The opaque terms already given a constant.
    opaque: Vec<(Term, Id)>,
    atoms: usize,
    /// Whether something escaped the search that no completion can make
    /// up for: an unusable law, a term without a sort, or an opaque term.
    hard: bool,
    /// Whether an instance had a variable its matched side does not bind,
    /// so a saturated e-graph proves nothing until it is completed.
    extra: bool,
    /// Each class's sort, as of the last rebuild.
    class_sorts: FxHashMap<Id, Option<ClassSort>>,
    /// Each class's operation nodes (operation, child classes), as of the
    /// last rebuild.
    members: Members,
    lhs: Id,
    rhs: Id,
}

impl<'t> Saturation<'t> {
    /// Build the e-graph of the two sides of the goal, after reading the
    /// laws of `theory`.
    fn start(
        theory: &'t Theory,
        context: &VarContext,
        lhs: &Term,
        rhs: &Term,
        budget: usize,
    ) -> Result<Self, Derivability> {
        let mut search = Self {
            theory,
            capacity: usize::MAX,
            laws: Vec::new(),
            nodes: Vec::new(),
            node_sorts: Vec::new(),
            parent: Vec::new(),
            size: Vec::new(),
            memo: FxHashMap::default(),
            opaque: Vec::new(),
            atoms: 0,
            hard: false,
            extra: false,
            class_sorts: FxHashMap::default(),
            members: FxHashMap::default(),
            lhs: 0,
            rhs: 0,
        };
        let sides = theory.eqs.iter().map(|eq| (&eq.lhs, &eq.rhs, false)).chain(
            theory
                .directed_eqs
                .iter()
                .map(|de| (&de.lhs, &de.rhs, true)),
        );
        for (l, r, directed) in sides {
            let rule = directed && term_vars(r).is_subset(&term_vars(l));
            match usable_law(l, r, theory, rule) {
                Some(law) => search.laws.push(law),
                None => search.hard = true,
            }
        }
        let free: BTreeSet<Arc<str>> = lhs
            .free_vars()
            .into_iter()
            .chain(rhs.free_vars())
            .filter(|v| context.contains_key(v))
            .collect();
        let env = search.goal_constants(context, &free);
        let lhs = contract(lhs);
        let rhs = contract(rhs);
        search.lhs = search.add(&lhs, &env, 0);
        search.rhs = search.add(&rhs, &env, 0);
        search.rebuild()?;
        if search.find(search.lhs) == search.find(search.rhs) {
            return Err(Derivability::Derivable);
        }
        search.capacity = search.node_count().saturating_add(budget);
        Ok(search)
    }

    /// Run directed rounds until one changes nothing, then an undirected
    /// round, until the two sides share a class, an undirected round
    /// changes nothing (and completion adds nothing), or the capacity
    /// stops the search.
    fn run(&mut self) -> Derivability {
        loop {
            let step = match self.round(Reading::Directed) {
                Ok(false) => self.round(Reading::Undirected),
                other => other,
            };
            match step {
                Ok(true) => {}
                Ok(false) if self.hard => return Derivability::Unknown,
                Ok(false) if !self.extra => return Derivability::NotDerivable,
                Ok(false) => match self.complete() {
                    Ok(true) => {}
                    Ok(false) => return Derivability::NotDerivable,
                    Err(verdict) => return verdict,
                },
                Err(verdict) => return verdict,
            }
        }
    }

    /// Add every missing application: for each operation of the theory
    /// and each tuple of classes that fits its explicit inputs, the node
    /// when the e-graph lacks it. Returns whether any was missing; when
    /// none is, the classes with the operations on them are a model of
    /// the theory in which the two sides differ. An operation whose input
    /// sort has an argument other than a variable, or more partial tuples
    /// or missing applications than the capacity, leaves the question
    /// undecided.
    fn complete(&mut self) -> Result<bool, Derivability> {
        let classes: Vec<Id> = self
            .members
            .keys()
            .copied()
            .collect::<BTreeSet<Id>>()
            .into_iter()
            .collect();
        let names: BTreeSet<&Arc<str>> = self.theory.ops.iter().map(|o| &o.name).collect();
        let mut missing: Vec<(Arc<str>, Vec<Id>)> = Vec::new();
        for name in names {
            let Some(decl) = self.theory.find_op(name) else {
                continue;
            };
            let inputs: Vec<&SortExpr> = decl
                .inputs
                .iter()
                .filter(|(_, _, implicit)| matches!(implicit, Implicit::No))
                .map(|(_, sort, _)| sort)
                .collect();
            if decl
                .inputs
                .iter()
                .any(|(_, sort, _)| sort.args().iter().any(|a| !matches!(a, Term::Var(_))))
            {
                return Err(Derivability::Unknown);
            }
            let params: Vec<&Arc<str>> = decl
                .inputs
                .iter()
                .filter(|(_, _, implicit)| matches!(implicit, Implicit::No))
                .map(|(param, _, _)| param)
                .collect();
            let mut tuples: Vec<Fitted> = vec![(Vec::new(), FxHashMap::default())];
            for (param, sort) in params.iter().zip(&inputs) {
                let mut grown = Vec::new();
                for (tuple, theta) in &tuples {
                    for &class in &classes {
                        if let Some(theta) = self.fits(sort, class, theta) {
                            let mut theta = theta;
                            theta.insert(Arc::clone(param), class);
                            let mut tuple = tuple.clone();
                            tuple.push(class);
                            grown.push((tuple, theta));
                            self.within(grown.len())?;
                        }
                    }
                }
                tuples = grown;
            }
            for (tuple, _) in tuples {
                if !self
                    .memo
                    .contains_key(&Node::App(Arc::clone(name), tuple.clone()))
                {
                    missing.push((Arc::clone(name), tuple));
                    self.within(missing.len())?;
                }
            }
        }
        if missing.is_empty() {
            return Ok(false);
        }
        for (op, tuple) in missing {
            self.add_node(&op, tuple, 0);
        }
        self.rebuild()?;
        self.within(self.node_count())?;
        Ok(true)
    }

    /// [`Derivability::Unknown`] when `count` exceeds the capacity.
    const fn within(&self, count: usize) -> Result<(), Derivability> {
        if count > self.capacity {
            Err(Derivability::Unknown)
        } else {
            Ok(())
        }
    }

    /// `theta` extended so that `class`'s sort is `sort` under it, every
    /// argument of `sort` a variable; `None` when it is not.
    fn fits(
        &self,
        sort: &SortExpr,
        class: Id,
        theta: &FxHashMap<Arc<str>, Id>,
    ) -> Option<FxHashMap<Arc<str>, Id>> {
        let actual = self.class_sorts.get(&class)?.as_ref()?;
        if sort.head() != &actual.head || sort.args().len() != actual.args.len() {
            return None;
        }
        let mut theta = theta.clone();
        for (arg, &arg_class) in sort.args().iter().zip(&actual.args) {
            let Term::Var(v) = arg else {
                return None;
            };
            match theta.get(v) {
                Some(&bound) if bound != arg_class => return None,
                Some(_) => {}
                None => {
                    theta.insert(Arc::clone(v), arg_class);
                }
            }
        }
        Some(theta)
    }

    /// One round of `reading`: find its instances, add and join each,
    /// close under congruence. Returns whether the round changed the
    /// e-graph, or the verdict when it decided or the capacity stopped it.
    fn round(&mut self, reading: Reading) -> Result<bool, Derivability> {
        let before = (self.node_count(), self.class_count());
        let instances = self.instances(reading)?;
        let mut joins = Vec::with_capacity(instances.len());
        for (law, assignment) in &instances {
            let env: FxHashMap<Arc<str>, Id> = assignment.iter().cloned().collect();
            let (lhs, rhs) = {
                let law = &self.laws[*law];
                (law.lhs.clone(), law.rhs.clone())
            };
            let l = self.add(&lhs, &env, 0);
            let r = self.add(&rhs, &env, 0);
            joins.push((l, r));
        }
        for (l, r) in joins {
            self.union(l, r);
        }
        self.rebuild()?;
        if self.find(self.lhs) == self.find(self.rhs) {
            return Err(Derivability::Derivable);
        }
        self.within(self.node_count())?;
        Ok((self.node_count(), self.class_count()) != before)
    }

    /// Every instance of `reading` against the e-graph as of the last
    /// rebuild, or [`Derivability::Unknown`] when there are more than the
    /// capacity.
    fn instances(&mut self, reading: Reading) -> Result<BTreeSet<Instance>, Derivability> {
        let mut found: BTreeSet<Instance> = BTreeSet::new();
        let classes: Vec<Id> = self
            .members
            .keys()
            .copied()
            .collect::<BTreeSet<Id>>()
            .into_iter()
            .collect();
        let mut escaped = false;
        for (index, law) in self.laws.iter().enumerate() {
            let readings = match reading {
                Reading::Directed if law.rule => vec![(&law.lhs, &law.rhs)],
                Reading::Directed => Vec::new(),
                Reading::Undirected => vec![(&law.lhs, &law.rhs), (&law.rhs, &law.lhs)],
            };
            for (side, other) in readings {
                let bound_by_side = term_vars(side);
                let extra: Vec<Arc<str>> = term_vars(other)
                    .into_iter()
                    .filter(|v| !bound_by_side.contains(v))
                    .collect();
                for &class in &classes {
                    for binding in self.ematch(side, class, &Binding::new(), &law.context)? {
                        if !extra.is_empty() {
                            escaped = true;
                        }
                        self.extend(index, law, &extra, &classes, &binding, &mut found)?;
                    }
                }
            }
        }
        if escaped {
            self.extra = true;
        }
        Ok(found)
    }

    /// Record every instance of law `index` extending `binding` to the
    /// variables `extra` (each over every class of its sort), or
    /// [`Derivability::Unknown`] once there are more than the capacity.
    fn extend(
        &self,
        index: usize,
        law: &Law,
        extra: &[Arc<str>],
        classes: &[Id],
        binding: &Binding,
        found: &mut BTreeSet<Instance>,
    ) -> Result<(), Derivability> {
        let Some((v, rest)) = extra.split_first() else {
            let assignment: Vec<(Arc<str>, Id)> = law
                .context
                .keys()
                .filter_map(|v| binding.get(v).map(|&c| (Arc::clone(v), c)))
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .collect();
            found.insert((index, assignment));
            return self.within(found.len());
        };
        for &class in classes {
            for b in self.bind(v, class, binding, &law.context)? {
                self.extend(index, law, rest, classes, &b, found)?;
            }
        }
        Ok(())
    }

    /// Every extension of `binding` under which `pattern` denotes a term
    /// of `class`, or [`Derivability::Unknown`] once they, or the partial
    /// extensions after an argument, outnumber the capacity.
    fn ematch(
        &self,
        pattern: &Term,
        class: Id,
        binding: &Binding,
        context: &VarContext,
    ) -> Result<Vec<Binding>, Derivability> {
        match pattern {
            Term::Var(v) => self.bind(v, class, binding, context),
            Term::App { op, args } => {
                let mut out = Vec::new();
                let Some(members) = self.members.get(&class) else {
                    return Ok(out);
                };
                for (node_op, children) in members {
                    if node_op != op || children.len() != args.len() {
                        continue;
                    }
                    let mut partial = vec![binding.clone()];
                    for (arg, &child) in args.iter().zip(children) {
                        partial = self.match_each(&partial, arg, child, context)?;
                        if partial.is_empty() {
                            break;
                        }
                    }
                    out.extend(partial);
                    self.within(out.len())?;
                }
                Ok(out)
            }
            Term::Case { .. } | Term::Let { .. } | Term::Hole { .. } => Ok(Vec::new()),
        }
    }

    /// Every extension of each of `partial` under which `pattern` denotes
    /// a term of `class`, or [`Derivability::Unknown`] once they outnumber
    /// the capacity.
    fn match_each(
        &self,
        partial: &[Binding],
        pattern: &Term,
        class: Id,
        context: &VarContext,
    ) -> Result<Vec<Binding>, Derivability> {
        let mut grown = Vec::new();
        for binding in partial {
            grown.extend(self.ematch(pattern, class, binding, context)?);
            self.within(grown.len())?;
        }
        Ok(grown)
    }

    /// Bind the variable `v` to `class` in `binding`, checking the class's
    /// sort against `v`'s sort (which may bind further variables); an
    /// implicit variable, absent from `context`, has no sort of its own.
    /// [`Derivability::Unknown`] once the extensions outnumber the
    /// capacity.
    fn bind(
        &self,
        v: &Arc<str>,
        class: Id,
        binding: &Binding,
        context: &VarContext,
    ) -> Result<Vec<Binding>, Derivability> {
        if let Some(&bound) = binding.get(v) {
            return Ok(if bound == class {
                vec![binding.clone()]
            } else {
                Vec::new()
            });
        }
        let mut extended = binding.clone();
        extended.insert(Arc::clone(v), class);
        let Some(sort) = context.get(v) else {
            return Ok(vec![extended]);
        };
        let Some(Some(actual)) = self.class_sorts.get(&class) else {
            return Ok(Vec::new());
        };
        if sort.head() != &actual.head || sort.args().len() != actual.args.len() {
            return Ok(Vec::new());
        }
        let mut partial = vec![extended];
        for (arg, &arg_class) in sort.args().iter().zip(&actual.args) {
            partial = self.match_each(&partial, arg, arg_class, context)?;
            if partial.is_empty() {
                break;
            }
        }
        Ok(partial)
    }

    /// Give each free variable of the goal (`names`), and each implicit
    /// variable their sorts mention, a constant, then a sort once the
    /// sorts it depends on have one.
    fn goal_constants(
        &mut self,
        context: &VarContext,
        names: &BTreeSet<Arc<str>>,
    ) -> FxHashMap<Arc<str>, Id> {
        let mut env: FxHashMap<Arc<str>, Id> = FxHashMap::default();
        let mut implicit: BTreeSet<Arc<str>> = BTreeSet::new();
        for sort in names.iter().map(|n| &context[n]) {
            for arg in sort.args() {
                for v in term_vars(arg) {
                    if !context.contains_key(&v) {
                        implicit.insert(v);
                    }
                }
            }
        }
        for name in names.iter().chain(&implicit) {
            let id = self.new_atom();
            env.insert(Arc::clone(name), id);
        }
        // The sort of each constant, with the names its arguments mention.
        let mut pending: BTreeMap<Arc<str>, PendingSort> = BTreeMap::new();
        for name in names {
            let sort = context[name].clone();
            let deps = sort.args().iter().flat_map(term_vars).collect();
            pending.insert(Arc::clone(name), Some((sort, deps)));
        }
        for name in &implicit {
            pending.insert(Arc::clone(name), self.implicit_sort(name, context, names));
        }
        let mut sorted: FxHashSet<Arc<str>> = FxHashSet::default();
        loop {
            let ready: Vec<Arc<str>> = pending
                .iter()
                .filter(|(_, s)| {
                    s.as_ref()
                        .is_some_and(|(_, deps)| deps.iter().all(|d| sorted.contains(d)))
                })
                .map(|(n, _)| Arc::clone(n))
                .collect();
            if ready.is_empty() {
                break;
            }
            for name in ready {
                if let Some(Some((sort, _))) = pending.remove(&name) {
                    let args = sort.args().iter().map(|a| self.add(a, &env, 0)).collect();
                    let id = env[&name];
                    self.node_sorts[id] = Some(ClassSort {
                        head: Arc::clone(sort.head()),
                        args,
                    });
                    sorted.insert(name);
                }
            }
        }
        if !pending.is_empty() {
            self.hard = true;
        }
        env
    }

    /// The sort of an implicit variable of the goal, read off the first
    /// free variable (by name) whose sort has it as a whole argument, at the
    /// first such position: that position's parameter sort, its earlier
    /// parameters replaced by the earlier arguments. `None` when no sort
    /// has it as a whole argument or the sort is not declared.
    fn implicit_sort(
        &self,
        name: &Arc<str>,
        context: &VarContext,
        names: &BTreeSet<Arc<str>>,
    ) -> PendingSort {
        for owner in names {
            let sort = &context[owner];
            for (j, arg) in sort.args().iter().enumerate() {
                if !matches!(arg, Term::Var(v) if v == name) {
                    continue;
                }
                let decl = self.theory.find_sort(sort.head())?;
                let param = decl.params.get(j)?;
                let mapping: FxHashMap<Arc<str>, Term> = decl
                    .params
                    .iter()
                    .zip(sort.args())
                    .take(j)
                    .map(|(p, a)| (Arc::clone(&p.name), a.clone()))
                    .collect();
                let param_sort = param.sort.subst(&mapping);
                let deps = param_sort.args().iter().flat_map(term_vars).collect();
                return Some((param_sort, deps));
            }
        }
        None
    }

    fn new_atom(&mut self) -> Id {
        let id = self.nodes.len();
        self.nodes.push(Node::Atom);
        self.atoms += 1;
        self.node_sorts.push(None);
        self.parent.push(id);
        self.size.push(1);
        id
    }

    /// Add `term`, its variables read through `env`, and return its class.
    /// A `case` or a hole becomes a constant with no sort, one per
    /// alpha-equivalence class of such terms.
    fn add(&mut self, term: &Term, env: &FxHashMap<Arc<str>, Id>, depth: usize) -> Id {
        match term {
            Term::Var(v) => {
                if let Some(&id) = env.get(v) {
                    self.find(id)
                } else {
                    self.opaque_constant(term)
                }
            }
            Term::App { op, args } => {
                let children: Vec<Id> = args.iter().map(|a| self.add(a, env, depth)).collect();
                self.add_node(op, children, depth)
            }
            Term::Case { .. } | Term::Let { .. } | Term::Hole { .. } => self.opaque_constant(term),
        }
    }

    fn opaque_constant(&mut self, term: &Term) -> Id {
        if let Some(&(_, id)) = self.opaque.iter().find(|(t, _)| equal_in_context(t, term)) {
            return self.find(id);
        }
        let id = self.new_atom();
        self.opaque.push((term.clone(), id));
        self.hard = true;
        id
    }

    /// Add the node `op(children)`, computing its sort first, and return
    /// its class.
    fn add_node(&mut self, op: &Arc<str>, children: Vec<Id>, depth: usize) -> Id {
        let children: Vec<Id> = children.into_iter().map(|c| self.find(c)).collect();
        let key = Node::App(Arc::clone(op), children.clone());
        if let Some(&id) = self.memo.get(&key) {
            return self.find(id);
        }
        let sort = if depth > self.theory.ops.len() {
            None
        } else {
            self.node_sort(op, &children, depth + 1)
        };
        if let Some(&id) = self.memo.get(&key) {
            return self.find(id);
        }
        if sort.is_none() {
            self.hard = true;
        }
        let id = self.nodes.len();
        self.nodes.push(key.clone());
        self.node_sorts.push(sort);
        self.parent.push(id);
        self.size.push(1);
        self.memo.insert(key, id);
        id
    }

    /// The sort of `op(children)`: the operation's output sort under its
    /// inputs, explicit ones read from the children and implicit ones
    /// solved from the children's sorts. `None` when the children's sorts
    /// do not fit the operation's inputs.
    fn node_sort(&mut self, op: &Arc<str>, children: &[Id], depth: usize) -> Option<ClassSort> {
        let decl = self.theory.find_op(op)?.clone();
        if decl.explicit_arity() != children.len() {
            return None;
        }
        let mut theta: FxHashMap<Arc<str>, Id> = FxHashMap::default();
        let mut explicit = children.iter();
        for (name, sort, implicit) in &decl.inputs {
            if matches!(implicit, Implicit::Yes) {
                continue;
            }
            let child = *explicit.next()?;
            let actual = self.sort_of(child)?;
            if sort.head() != &actual.head || sort.args().len() != actual.args.len() {
                return None;
            }
            for (pattern, &arg) in sort.args().iter().zip(&actual.args) {
                match pattern {
                    Term::Var(v) if !theta.contains_key(v) => {
                        theta.insert(Arc::clone(v), arg);
                    }
                    _ => {
                        if !term_vars(pattern).iter().all(|v| theta.contains_key(v))
                            || !first_order(pattern)
                        {
                            return None;
                        }
                        let id = self.add(pattern, &theta, depth);
                        if self.find(id) != self.find(arg) {
                            return None;
                        }
                    }
                }
            }
            theta.insert(Arc::clone(name), child);
        }
        let mut args = Vec::with_capacity(decl.output.args().len());
        for arg in decl.output.args() {
            if !term_vars(arg).iter().all(|v| theta.contains_key(v)) || !first_order(arg) {
                return None;
            }
            args.push(self.add(arg, &theta, depth));
        }
        Some(ClassSort {
            head: Arc::clone(decl.output.head()),
            args,
        })
    }

    /// The sort of a class: as of the last rebuild, or, for a node added
    /// since, its own.
    fn sort_of(&self, id: Id) -> Option<ClassSort> {
        let root = self.find(id);
        self.class_sorts
            .get(&root)
            .map_or_else(|| self.node_sorts[root].clone(), Clone::clone)
    }

    fn find(&self, mut id: Id) -> Id {
        while self.parent[id] != id {
            id = self.parent[id];
        }
        id
    }

    fn union(&mut self, a: Id, b: Id) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        let (big, small) = if self.size[a] >= self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[small] = big;
        self.size[big] += self.size[small];
        true
    }

    /// Close the classes under congruence, then recompute the memo, each
    /// class's sort and each class's operation nodes. Two members of one
    /// class with different sorts stop the search undecided.
    fn rebuild(&mut self) -> Result<(), Derivability> {
        loop {
            let mut memo: FxHashMap<Node, Id> = FxHashMap::default();
            let mut merged = false;
            for id in 0..self.nodes.len() {
                let Node::App(op, children) = &self.nodes[id] else {
                    continue;
                };
                let key = Node::App(
                    Arc::clone(op),
                    children.iter().map(|&c| self.find(c)).collect(),
                );
                match memo.get(&key) {
                    Some(&other) => {
                        if self.union(other, id) {
                            merged = true;
                        }
                    }
                    None => {
                        memo.insert(key, id);
                    }
                }
            }
            if !merged {
                self.memo = memo;
                break;
            }
        }
        let mut sorts: FxHashMap<Id, Option<ClassSort>> = FxHashMap::default();
        for id in 0..self.nodes.len() {
            let root = self.find(id);
            let sort = self.node_sorts[id].as_ref().map(|s| ClassSort {
                head: Arc::clone(&s.head),
                args: s.args.iter().map(|&a| self.find(a)).collect(),
            });
            let slot = sorts.entry(root).or_insert(None);
            if let Some(sort) = sort {
                if slot.as_ref().is_some_and(|existing| *existing != sort) {
                    return Err(Derivability::Unknown);
                }
                *slot = Some(sort);
            }
        }
        self.class_sorts = sorts;
        let mut members: Members = FxHashMap::default();
        for id in 0..self.nodes.len() {
            members.entry(self.find(id)).or_default();
        }
        for (key, &id) in &self.memo {
            if let Node::App(op, children) = key {
                members
                    .entry(self.find(id))
                    .or_default()
                    .push((Arc::clone(op), children.clone()));
            }
        }
        self.members = members;
        Ok(())
    }

    /// The number of distinct terms: operation nodes up to congruence,
    /// and constants.
    fn node_count(&self) -> usize {
        self.memo.len() + self.atoms
    }

    fn class_count(&self) -> usize {
        self.members.len()
    }
}

/// Whether `theory` entails `x = y` for two distinct variables, whose
/// sort nothing fixes. A step of a derivation from `x` replaces a whole
/// variable, which only a law with a variable for a side does; with every
/// law usable and none such, `x` is equal to itself alone, so the
/// equation is not derivable. Otherwise it is undecided.
fn distinct_variables(theory: &Theory) -> Derivability {
    let sides = theory
        .eqs
        .iter()
        .map(|eq| (&eq.lhs, &eq.rhs))
        .chain(theory.directed_eqs.iter().map(|de| (&de.lhs, &de.rhs)));
    for (l, r) in sides {
        if usable_law(l, r, theory, false).is_none()
            || matches!(l, Term::Var(_))
            || matches!(r, Term::Var(_))
        {
            return Derivability::Unknown;
        }
    }
    Derivability::NotDerivable
}

/// The sorts of the variables of `lhs = rhs`: those [`infer_var_sorts`]
/// gives (from the argument positions they fill) and, for a side that is
/// a variable it leaves out, the other side's sort. `None` when the
/// equation holds a hole, a side does not typecheck under these sorts
/// (a variable without one among them), or the two sides' sorts differ.
/// A side that is a `case` is checked against the other side's sort.
fn equation_sorts(lhs: &Term, rhs: &Term, theory: &Theory) -> Option<VarContext> {
    if has_hole(lhs) || has_hole(rhs) {
        return None;
    }
    let eq = Equation::new("equation", lhs.clone(), rhs.clone());
    let mut context = infer_var_sorts(&eq, theory).ok()?;
    for (side, other) in [(lhs, rhs), (rhs, lhs)] {
        if let Term::Var(v) = side
            && !context.contains_key(v)
        {
            let sort = typecheck_term(other, &context, theory).ok()?;
            context.insert(Arc::clone(v), sort);
        }
    }
    let (l, r) = if matches!(lhs, Term::Case { .. }) && !matches!(rhs, Term::Case { .. }) {
        let r = typecheck_term(rhs, &context, theory).ok()?;
        (check_term(lhs, &r, &context, theory).ok()?, r)
    } else {
        let l = typecheck_term(lhs, &context, theory).ok()?;
        let r = check_term(rhs, &l, &context, theory).ok()?;
        (l, r)
    };
    sort_exprs_agree(&l, &[], &r, &[]).then_some(context)
}

fn has_hole(term: &Term) -> bool {
    match term {
        Term::Hole { .. } => true,
        Term::Var(_) => false,
        Term::App { args, .. } => args.iter().any(has_hole),
        Term::Case {
            scrutinee,
            branches,
        } => has_hole(scrutinee) || branches.iter().any(|b| has_hole(&b.body)),
        Term::Let { bound, body, .. } => has_hole(bound) || has_hole(body),
    }
}

/// A law of `theory` in usable form, `rule` when it is a rewrite rule, or
/// `None` when a side holds a `case`, a `let` or a hole, or
/// [`equation_sorts`] gives it none.
fn usable_law(lhs: &Term, rhs: &Term, theory: &Theory, rule: bool) -> Option<Law> {
    if !first_order(lhs) || !first_order(rhs) {
        return None;
    }
    let context = equation_sorts(lhs, rhs, theory)?;
    Some(Law {
        lhs: lhs.clone(),
        rhs: rhs.clone(),
        context,
        rule,
    })
}

/// Whether `term` is built from variables and applications only.
fn first_order(term: &Term) -> bool {
    match term {
        Term::Var(_) => true,
        Term::App { args, .. } => args.iter().all(first_order),
        Term::Case { .. } | Term::Let { .. } | Term::Hole { .. } => false,
    }
}

/// The free variables of a first-order term, in name order.
fn term_vars(term: &Term) -> BTreeSet<Arc<str>> {
    term.free_vars().into_iter().collect()
}

/// `term` with every `let` replaced by its body under the binding and
/// every `case` on a constructor application contracted to its branch.
fn contract(term: &Term) -> Term {
    normalize_with_status(term, &[], usize::MAX).0
}
