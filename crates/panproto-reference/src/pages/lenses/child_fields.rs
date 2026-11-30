//! Fields of a record that its children hold.
//!
//! A record holds a field either itself or through a child. A rewrite of a
//! field reads the field the record holds itself, else the child's value,
//! and get leaves its result on the child when the child holds a scalar and
//! among the record's own fields otherwise. The definitions here are those
//! of `L-lenses-5` for one record whose source holds no field of its own,
//! whose names no lens renames, whose children have no transforms of their
//! own, and whose program inverts computations only of fields it can also
//! rewrite. Expressions are functions, so no evaluator is modelled.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::value::{Presence, Value};

/// Values by name.
pub type Bindings = BTreeMap<String, Value>;

/// A partial function of the values it reads.
pub type Function = Rc<dyn Fn(&Bindings) -> Option<Value>>;

/// A partial predicate of the values it reads.
pub type Predicate = Rc<dyn Fn(&Bindings) -> Option<bool>>;

/// One operation of a record's program.
#[derive(Clone)]
pub enum Operation {
    /// Rewrite a field from its own value, the only value `to` reads.
    Rewrite {
        /// The field.
        key: String,
        /// The result.
        to: Function,
        /// The inverse, over the values the view shows.
        from: Option<Function>,
    },
    /// Compute a field from the record's values.
    Compute {
        /// The field.
        key: String,
        /// The fields `to` reads, the only values it is given.
        reads: BTreeSet<String>,
        /// The result.
        to: Function,
        /// The inverse of a computation that reads its own field alone.
        from: Option<Function>,
    },
    /// Move a field the record holds itself.
    Rename {
        /// The field.
        from: String,
        /// Its new name.
        to: String,
    },
    /// Drop a field the record holds itself.
    Drop(String),
    /// Add a field the record does not hold itself.
    Add(String, Value),
    /// Drop every field the record holds itself but these.
    Keep(BTreeSet<String>),
    /// Run the operations of the first branch whose predicate holds, each
    /// predicate given the values of the fields it declares it reads.
    Case(Vec<(BTreeSet<String>, Predicate, Vec<Self>)>),
}

/// What a child holds: a value, or, having none, a record as its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// A value, null or nothing.
    Value(Presence),
    /// The fields of a record.
    Fields(Bindings),
}

impl Content {
    /// Definition: the value a child shows.
    #[must_use]
    pub fn shown(&self) -> Value {
        match self {
            Self::Value(Presence::Present(value)) => value.clone(),
            Self::Value(Presence::Null | Presence::Absent) => Value::Null,
            Self::Fields(fields) => Value::Unknown(fields.clone()),
        }
    }

    const fn is_scalar(&self) -> bool {
        matches!(self, Self::Value(Presence::Present(_)))
    }
}

/// A record: the fields it holds itself and those its children hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The fields the record holds itself.
    pub own: Bindings,
    /// The fields its children hold.
    pub children: BTreeMap<String, Content>,
}

impl Record {
    /// Definition: the value the record shows for `key`: its own field, else
    /// its child's.
    #[must_use]
    pub fn shown(&self, key: &str) -> Option<Value> {
        self.own
            .get(key)
            .cloned()
            .or_else(|| self.children.get(key).map(Content::shown))
    }

    /// Definition: what a serialization of the record and a reader of it give
    /// back: a field the record holds itself and a child of that name are one
    /// field, which the child then holds, a null as null and a record as
    /// fields.
    #[must_use]
    pub fn serialized(&self) -> Self {
        let mut read = self.clone();
        for (key, content) in &mut read.children {
            let shown = read.own.remove(key).unwrap_or_else(|| content.shown());
            *content = match shown {
                Value::Null => Content::Value(Presence::Null),
                Value::Unknown(fields) => Content::Fields(fields),
                value => Content::Value(Presence::Present(value)),
            };
        }
        read
    }

    /// Definition: the fields two records show agree.
    #[must_use]
    pub fn presents(&self, other: &Self) -> bool {
        let keys = |record: &Self| -> BTreeSet<String> {
            record
                .own
                .keys()
                .chain(record.children.keys())
                .cloned()
                .collect()
        };
        keys(self) == keys(other)
            && keys(self)
                .iter()
                .all(|key| self.shown(key) == other.shown(key))
    }
}

/// How the value under a key was made of the value of the child it names.
#[derive(Clone, Default)]
struct Made {
    /// The operations, with their inverses.
    by: Vec<Option<Function>>,
    /// Whether the value is still the child's to hold.
    on_child: bool,
}

/// The state of a run: the record's own fields, how the values under its
/// keys were made of children's values, and the keys rewritten so far.
#[derive(Default)]
struct State {
    own: Bindings,
    made: BTreeMap<String, Made>,
    rewritten: BTreeSet<String>,
    /// Every operation with an inverse that ran on a key, in order.
    inverted: BTreeMap<String, Vec<Function>>,
    /// The rewrites that did not evaluate, where the run passes over them.
    failing: Option<BTreeSet<String>>,
}

/// The values of the fields `reads` names, of a record holding `own` itself
/// and `children` through its children.
fn bindings(
    own: &Bindings,
    children: &BTreeMap<String, Content>,
    reads: &BTreeSet<String>,
) -> Bindings {
    let mut all: Bindings = children
        .iter()
        .filter(|(key, _)| reads.contains(*key))
        .map(|(key, content)| (key.clone(), content.shown()))
        .collect();
    all.extend(
        own.iter()
            .filter(|(key, _)| reads.contains(*key))
            .map(|(key, value)| (key.clone(), value.clone())),
    );
    all
}

/// Run `program` on a record whose children are `children`. `None` when an
/// operation does not evaluate, unless it is a rewrite of a value a child
/// holds and the run passes over it.
fn execute(
    program: &[Operation],
    children: &BTreeMap<String, Content>,
    state: &mut State,
) -> Option<()> {
    for operation in program {
        match operation {
            Operation::Rewrite { key, to, from } => {
                let held = state.own.get(key).cloned();
                let from_child = held.is_none();
                let Some(value) = held.or_else(|| children.get(key).map(Content::shown)) else {
                    continue;
                };
                let result = to(&BTreeMap::from([(key.clone(), value.clone())]));
                let result = match (result, &mut state.failing) {
                    (Some(result), _) => result,
                    (None, Some(failing)) if from_child || state.made.contains_key(key) => {
                        failing.insert(key.clone());
                        value
                    }
                    (None, _) => return None,
                };
                state.own.insert(key.clone(), result);
                state.rewritten.insert(key.clone());
                if let Some(from) = from {
                    let inverted = state.inverted.entry(key.clone()).or_default();
                    inverted.push(from.clone());
                }
                if from_child {
                    let made = Made {
                        by: vec![from.clone()],
                        on_child: true,
                    };
                    state.made.insert(key.clone(), made);
                } else if let Some(made) = state.made.get_mut(key) {
                    made.by.push(from.clone());
                }
            }
            Operation::Compute {
                key,
                reads,
                to,
                from,
            } => {
                let from_child = !state.own.contains_key(key) && children.contains_key(key);
                let result = to(&bindings(&state.own, children, reads))?;
                state.own.insert(key.clone(), result);
                if let Some(from) = from {
                    let inverted = state.inverted.entry(key.clone()).or_default();
                    inverted.push(from.clone());
                }
                let mut made = state.made.remove(key).unwrap_or_default();
                if from.is_some() && (from_child || !made.by.is_empty()) {
                    if computes_itself(key, reads) {
                        state.rewritten.insert(key.clone());
                    }
                    made.by.push(from.clone());
                    made.on_child = false;
                    state.made.insert(key.clone(), made);
                }
            }
            Operation::Rename { from, to } => {
                if let Some(value) = state.own.remove(from) {
                    state.made.remove(from);
                    state.made.remove(to);
                    state.own.insert(to.clone(), value);
                }
            }
            Operation::Drop(key) => {
                state.own.remove(key);
                state.made.remove(key);
            }
            Operation::Add(key, value) => {
                if !state.own.contains_key(key) {
                    state.own.insert(key.clone(), value.clone());
                    state.made.remove(key);
                }
            }
            Operation::Keep(keys) => {
                state.own.retain(|key, _| keys.contains(key));
                state.made.retain(|key, _| keys.contains(key));
            }
            Operation::Case(branches) => {
                for (reads, predicate, operations) in branches {
                    if predicate(&bindings(&state.own, children, reads))? {
                        execute(operations, children, state)?;
                        break;
                    }
                }
            }
        }
    }
    Some(())
}

/// Where get leaves what a run makes of a child's field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    OnChild,
    OnRecord,
    Nowhere,
}

/// What a run makes of a child's field.
struct Outcome {
    left: Left,
    /// The value get shows, when the rewrites evaluate.
    value: Option<Value>,
    /// The operations that made it of the child's value.
    by: Vec<Option<Function>>,
    /// Every operation with an inverse that ran on the key.
    inverted: Vec<Function>,
}

/// The view of a run that has ended, and what it made of each child's field.
fn finish(
    children: &BTreeMap<String, Content>,
    state: &State,
    completed: bool,
) -> (Record, BTreeMap<String, Outcome>) {
    let mut view = Record {
        own: state.own.clone(),
        children: children.clone(),
    };
    let mut outcomes = BTreeMap::new();
    for (key, content) in children {
        let made = state.made.get(key);
        let on_child = made.is_some_and(|made| made.on_child) && content.is_scalar();
        let left = match view.own.get(key).cloned() {
            None => Left::Nowhere,
            Some(value) if on_child => {
                view.own.remove(key);
                let written = Content::Value(Presence::Present(value));
                view.children.insert(key.clone(), written);
                Left::OnChild
            }
            Some(_) => Left::OnRecord,
        };
        let evaluates = completed
            && state
                .failing
                .as_ref()
                .is_none_or(|failing| !failing.contains(key));
        let by = if left == Left::Nowhere {
            Vec::new()
        } else {
            made.map(|made| made.by.clone()).unwrap_or_default()
        };
        outcomes.insert(
            key.clone(),
            Outcome {
                left,
                value: view.shown(key).filter(|_| evaluates),
                by,
                inverted: state.inverted.get(key).cloned().unwrap_or_default(),
            },
        );
    }
    (view, outcomes)
}

/// Definition: the values a view shows in the fields its children hold,
/// other than null and the empty record.
fn shown_fields(view: &Record) -> Bindings {
    view.children
        .keys()
        .filter_map(|key| Some((key.clone(), view.shown(key)?)))
        .filter(|(key, value)| match value {
            Value::Null => false,
            Value::Unknown(fields) => !fields.is_empty() || view.own.contains_key(key),
            _ => true,
        })
        .collect()
}

/// Definition: the shown value of `key` carried back: through the inverses
/// of the operations `by`, last first, one without an inverse or whose
/// inverse is not defined passing it on; with whether every inverse is
/// defined.
fn carried_back(by: &[Option<Function>], key: &str, view: &Record) -> Option<(Value, bool)> {
    let mut fields = shown_fields(view);
    let mut value = view.shown(key)?;
    let mut defined = true;
    for inverse in by.iter().rev().flatten() {
        fields.insert(key.to_owned(), value.clone());
        match inverse(&fields) {
            Some(result) => value = result,
            None => defined = false,
        }
    }
    Some((value, defined))
}

/// What get keeps of a source besides its view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChildComplement {
    /// The keys of the source's children.
    pub held: BTreeSet<String>,
    /// The source content of the children that put cannot give back without
    /// it.
    pub recorded: BTreeMap<String, Content>,
    /// The keys of the children that a computation, a default or a rename may
    /// write a field over and that none shadows: the view shows their own
    /// content, and the entry says the complement was taken with the clause
    /// that records the shadowed ones.
    pub unshadowed: BTreeSet<String>,
}

/// Definition: get.
///
/// The program runs on the source. A child's field whose value was made of
/// the child's is left on the child when the child holds a scalar, and any
/// other result among the record's own fields. The source content of a child
/// is recorded when
///
/// 1. the view's child holds another content;
/// 2. the record's own fields hold the field, which a serialization presents
///    on the child; or
/// 3. a rewrite ran on the field, and the value the view shows there,
///    carried back through the inverses of the operations that made it, is
///    another value, or one of the inverses is not defined.
///
/// A child under a key that a computation, a default or a rename may write,
/// and recorded by none of these, is listed as unshadowed.
///
/// `None` outside the domain: the source holds a field of its own, or an
/// operation does not evaluate.
///
/// Book anchors: `L-lenses-5`.
#[must_use]
pub fn child_get(program: &[Operation], source: &Record) -> Option<(Record, ChildComplement)> {
    if !source.own.is_empty() {
        return None;
    }
    let mut state = State::default();
    execute(program, &source.children, &mut state)?;
    let (view, outcomes) = finish(&source.children, &state, true);
    let mut over = BTreeSet::new();
    written_over(program, &mut over);
    let mut complement = ChildComplement::default();
    for (key, content) in &source.children {
        complement.held.insert(key.clone());
        let outcome = &outcomes[key];
        let another = view.children[key] != *content;
        let ran = state.rewritten.contains(key);
        let shadowed = outcome.left == Left::OnRecord;
        let lost = ran
            && outcome.left == Left::OnChild
            && carried_back(&outcome.by, key, &view)
                .is_none_or(|(value, defined)| !defined || Some(value) != view.shown(key));
        if another || shadowed || lost {
            complement.recorded.insert(key.clone(), content.clone());
        } else if over.contains(key) {
            complement.unshadowed.insert(key.clone());
        }
    }
    Some((view, complement))
}

/// Whether a computation of `key` reading `reads` reads `key` alone.
fn computes_itself(key: &str, reads: &BTreeSet<String>) -> bool {
    reads.len() == 1 && reads.contains(key)
}

/// The keys a program can rewrite, in any branch, and the keys a
/// computation with an inverse computes from themselves where every other
/// operation that may write the key is one of these.
fn rewritable(program: &[Operation]) -> BTreeSet<String> {
    let (mut rewritten, mut computed, mut written) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let every = writers(program, &mut rewritten, &mut computed, &mut written);
    if !every {
        rewritten.extend(computed.difference(&written).cloned());
    }
    rewritten
}

/// Collect the keys `program` rewrites, those its computations with an
/// inverse compute from themselves, and those its other operations may
/// write; whether one may drop fields it does not name.
fn writers(
    program: &[Operation],
    rewritten: &mut BTreeSet<String>,
    computed: &mut BTreeSet<String>,
    written: &mut BTreeSet<String>,
) -> bool {
    let mut every = false;
    for operation in program {
        match operation {
            Operation::Rewrite { key, .. } => {
                rewritten.insert(key.clone());
            }
            Operation::Compute {
                key,
                reads,
                from: Some(_),
                ..
            } if computes_itself(key, reads) => {
                computed.insert(key.clone());
            }
            Operation::Compute { key, .. } | Operation::Drop(key) | Operation::Add(key, _) => {
                written.insert(key.clone());
            }
            Operation::Rename { from, to } => {
                written.insert(from.clone());
                written.insert(to.clone());
            }
            Operation::Keep(_) => every = true,
            Operation::Case(branches) => {
                for (_, _, operations) in branches {
                    every |= writers(operations, rewritten, computed, written);
                }
            }
        }
    }
    every
}

/// What an operation reads and may change, from what it declares: a rewrite
/// its own field, a computation the fields it declares and its own, a rename
/// both its fields, a default the field whose presence decides it; a case the
/// fields its predicates declare and what its branches read and change, every
/// field where a branch keeps some.
#[derive(Default)]
struct Touched {
    reads: BTreeSet<String>,
    writes: BTreeSet<String>,
    every: bool,
}

fn touched(operation: &Operation) -> Touched {
    let named = |reads: &[&String], writes: &[&String]| Touched {
        reads: reads.iter().map(|name| (*name).clone()).collect(),
        writes: writes.iter().map(|name| (*name).clone()).collect(),
        every: false,
    };
    match operation {
        Operation::Rewrite { key, .. } | Operation::Add(key, _) => named(&[key], &[key]),
        Operation::Compute { key, reads, .. } => Touched {
            reads: reads.clone(),
            writes: BTreeSet::from([key.clone()]),
            every: false,
        },
        Operation::Rename { from, to } => named(&[from], &[from, to]),
        Operation::Drop(key) => named(&[], &[key]),
        Operation::Keep(_) => Touched::default(),
        Operation::Case(branches) => {
            let mut all = Touched::default();
            for (reads, _, operations) in branches {
                all.reads.extend(reads.iter().cloned());
                for operation in operations {
                    let inner = touched(operation);
                    all.reads.extend(inner.reads);
                    all.writes.extend(inner.writes);
                    all.every |= inner.every || matches!(operation, Operation::Keep(_));
                }
            }
            all
        }
    }
}

/// Definition: the parts of the coordinates searched apart. The fields of a
/// record are those its view holds and those an operation may write; an
/// operation that reads one of them joins the fields it reads and may write
/// that are among them, every field where it is a case that keeps some. The
/// parts are the classes of the coordinates, in ascending order of their
/// least.
fn parts(
    program: &[Operation],
    view: &Record,
    coordinates: &BTreeSet<String>,
) -> Vec<BTreeSet<String>> {
    let touches: Vec<Touched> = program.iter().map(touched).collect();
    let mut fields: BTreeSet<String> = view
        .own
        .keys()
        .chain(view.children.keys())
        .cloned()
        .collect();
    for touch in &touches {
        fields.extend(touch.writes.iter().cloned());
    }
    let mut class: BTreeMap<String, usize> = fields
        .iter()
        .cloned()
        .enumerate()
        .map(|(at, f)| (f, at))
        .collect();
    let merge = |class: &mut BTreeMap<String, usize>, names: &BTreeSet<String>| {
        let joined: BTreeSet<usize> = names
            .iter()
            .filter_map(|name| class.get(name).copied())
            .collect();
        if let Some(&target) = joined.first() {
            for value in class.values_mut() {
                if joined.contains(value) {
                    *value = target;
                }
            }
        }
    };
    for touch in &touches {
        let read: BTreeSet<String> = touch.reads.intersection(&fields).cloned().collect();
        if read.is_empty() {
            continue;
        }
        let names: BTreeSet<String> = if touch.every {
            fields.clone()
        } else {
            read.union(&touch.writes).cloned().collect()
        };
        merge(&mut class, &names);
    }
    let mut parts: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for key in coordinates {
        parts.entry(class[key]).or_default().insert(key.clone());
    }
    let mut parts: Vec<BTreeSet<String>> = parts.into_values().collect();
    parts.sort_by(|a, b| a.first().cmp(&b.first()));
    parts
}

/// The contents the coordinates of a view hold in a source put tries.
pub type Assignment = BTreeMap<String, Content>;

/// A put: a program, the view, the complement and the coordinates.
struct Put<'a> {
    program: &'a [Operation],
    view: &'a Record,
    complement: &'a ChildComplement,
    coordinates: BTreeSet<String>,
}

/// A source put tries, and what get makes of it.
struct Try {
    source: Record,
    outcomes: BTreeMap<String, Outcome>,
    /// Whether its program evaluates, rewrites of children's values apart.
    evaluated: bool,
    /// The view get shows of it, when its program evaluates.
    again: Option<Record>,
}

impl<'a> Put<'a> {
    fn new(program: &'a [Operation], view: &'a Record, complement: &'a ChildComplement) -> Self {
        let coordinates = rewritable(program)
            .into_iter()
            .filter(|key| view.children.contains_key(key) && !view.own.contains_key(key))
            .collect();
        Self {
            program,
            view,
            complement,
            coordinates,
        }
    }

    /// The source in which the coordinates hold `assignment`.
    fn attempt(&self, assignment: &Assignment) -> Try {
        let mut children = self.view.children.clone();
        children.extend(assignment.clone());
        let mut state = State {
            failing: Some(BTreeSet::new()),
            ..State::default()
        };
        let evaluated = execute(self.program, &children, &mut state).is_some();
        let (again, outcomes) = finish(&children, &state, evaluated);
        let refused = state.failing.as_ref().is_some_and(|f| !f.is_empty());
        Try {
            source: Record {
                own: Bindings::new(),
                children,
            },
            outcomes,
            evaluated,
            again: (evaluated && !refused).then_some(again),
        }
    }

    /// Definition: get of the tried source shows at `key` what the view
    /// shows.
    ///
    /// A field left among the record's own fields does not determine the
    /// child it shadows when the child is the source's, nothing of it is
    /// recorded, and the field was not made of the child's value or the child
    /// holds a record, which may have had a discriminator besides.
    fn reproduces(&self, tried: &Try, assignment: &Assignment, key: &str) -> bool {
        let outcome = &tried.outcomes[key];
        let undetermined = outcome.left == Left::OnRecord
            && self.complement.held.contains(key)
            && !self.complement.recorded.contains_key(key)
            && (outcome.by.is_empty() || matches!(assignment[key], Content::Fields(_)));
        !undetermined && outcome.value.is_some() && outcome.value == self.view.shown(key)
    }

    fn missed(&self, tried: &Try, assignment: &Assignment) -> BTreeSet<String> {
        self.coordinates
            .iter()
            .filter(|key| !self.reproduces(tried, assignment, key))
            .cloned()
            .collect()
    }

    /// Definition: put admits the tried source: get shows the view of it,
    /// where a field that a child alone holds in the view may be one that
    /// get leaves among the record's own fields.
    fn admits(&self, tried: &Try, assignment: &Assignment) -> bool {
        let Some(again) = &tried.again else {
            return false;
        };
        if !self.missed(tried, assignment).is_empty() {
            return false;
        }
        self.view
            .own
            .iter()
            .all(|(key, value)| again.own.get(key) == Some(value))
            && again
                .own
                .keys()
                .all(|key| self.view.own.contains_key(key) || self.coordinates.contains(key))
            && self.view.children.iter().all(|(key, content)| {
                self.coordinates.contains(key) || again.children.get(key) == Some(content)
            })
    }

    fn on_child(&self, key: &str) -> Content {
        self.view.children[key].clone()
    }

    /// Definition: the candidates for `key` after a tried source, without
    /// repeats: the shown value carried back through the inverses of the
    /// operations that made its value there; the content the view holds;
    /// the shown value carried back through the inverse of each operation
    /// that ran on the key alone, the last first, where it is defined.
    fn candidates(&self, tried: &Try, key: &str) -> Vec<Content> {
        let on_child = self.on_child(key);
        let shown = self.view.shown(key);
        let fielded = matches!(
            self.complement.recorded.get(key).unwrap_or(&on_child),
            Content::Fields(_)
        );
        let content = |value: Value| {
            if Some(&value) == shown.as_ref() {
                return on_child.clone();
            }
            match value {
                Value::Null => Content::Value(Presence::Null),
                Value::Unknown(fields) if fielded => Content::Fields(fields),
                value => Content::Value(Presence::Present(value)),
            }
        };
        let outcome = &tried.outcomes[key];
        let by = &outcome.by;
        let mut candidates = Vec::new();
        let mut offer = |candidate: Content| {
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        };
        if let Some((value, _)) = carried_back(by, key, self.view) {
            offer(content(value));
        }
        offer(on_child.clone());
        for inverse in outcome.inverted.iter().rev() {
            if let Some((value, true)) = carried_back(&[Some(inverse.clone())], key, self.view) {
                offer(content(value));
            }
        }
        candidates
    }

    /// Definition: the candidate after `holding`: the first when it holds
    /// none or the last.
    fn next(&self, tried: &Try, key: &str, holding: &Content) -> Content {
        let candidates = self.candidates(tried, key);
        let after = candidates
            .iter()
            .position(|candidate| candidate == holding)
            .map_or(0, |held| held + 1);
        candidates.get(after).unwrap_or(&candidates[0]).clone()
    }

    /// The inverses of operations of the program, in any branch, that write
    /// `key`, and two.
    fn widest(&self, key: &str) -> usize {
        fn count(program: &[Operation], key: &str) -> usize {
            program
                .iter()
                .map(|operation| match operation {
                    Operation::Rewrite {
                        key: written,
                        from: Some(_),
                        ..
                    }
                    | Operation::Compute {
                        key: written,
                        from: Some(_),
                        ..
                    } => usize::from(written == key),
                    Operation::Case(branches) => branches
                        .iter()
                        .map(|(_, _, operations)| count(operations, key))
                        .sum(),
                    _ => 0,
                })
                .sum()
        }
        count(self.program, key) + 2
    }

    /// Definition: the coordinates edited after the first source: those
    /// without a record and those get of it misses.
    fn edited(&self, tried: &Try, base: &Assignment) -> BTreeSet<String> {
        let missed = self.missed(tried, base);
        self.coordinates
            .iter()
            .filter(|key| !self.complement.recorded.contains_key(*key) || missed.contains(*key))
            .cloned()
            .collect()
    }

    /// Definition: each coordinate at its recorded content, else as the view
    /// holds it.
    fn base(&self) -> Assignment {
        self.coordinates
            .iter()
            .map(|key| {
                let recorded = self.complement.recorded.get(key).cloned();
                (key.clone(), recorded.unwrap_or_else(|| self.on_child(key)))
            })
            .collect()
    }

    /// Definition: one search of the coordinates `scope` over the candidates
    /// of `edited`, giving the assignment of `scope` it ends with, which
    /// `accepts` takes once every coordinate of `scope` is reproduced, or the
    /// coordinates of `scope` outside `edited` that a tried source missed. A
    /// search ends when a round would try an assignment it has tried.
    fn search(
        &self,
        base: &Assignment,
        scope: &BTreeSet<String>,
        edited: &BTreeSet<String>,
        one_at_a_time: bool,
        accepts: &dyn Fn(&Try, &Assignment) -> bool,
    ) -> Result<Assignment, BTreeSet<String>> {
        let tried = self.attempt(base);
        let mut last = base.clone();
        for key in edited {
            last.insert(key.clone(), self.candidates(&tried, key)[0].clone());
        }
        let mut seen = vec![last.clone()];
        let mut others = BTreeSet::new();
        let widest = edited.iter().map(|key| self.widest(key)).max().unwrap_or(2);
        let rounds = widest * edited.len() * if one_at_a_time { edited.len() + 1 } else { 1 } + 2;
        for _ in 0..rounds {
            let tried = self.attempt(&last);
            let missed: BTreeSet<String> = self
                .missed(&tried, &last)
                .intersection(scope)
                .cloned()
                .collect();
            if missed.is_empty() && tried.evaluated && accepts(&tried, &last) {
                return Ok(last);
            }
            others.extend(missed.difference(edited).cloned());
            let mut moving: BTreeSet<String> = missed.intersection(edited).cloned().collect();
            if moving.is_empty() {
                moving.clone_from(edited);
            }
            if one_at_a_time {
                moving = moving.into_iter().take(1).collect();
            }
            let mut next = last.clone();
            for key in moving {
                let content = self.next(&tried, &key, &last[&key]);
                next.insert(key, content);
            }
            if seen.contains(&next) {
                break;
            }
            seen.push(next.clone());
            last = next;
        }
        Err(others)
    }

    /// Definition: the search of `scope` from `base` with `edited` counted as
    /// edited: both searches, then again with the coordinates of `scope` a
    /// tried source missed counted as edited, until there are none; then,
    /// once, with every coordinate of `scope`.
    fn search_scope(
        &self,
        base: &Assignment,
        scope: &BTreeSet<String>,
        edited: &BTreeSet<String>,
        accepts: &dyn Fn(&Try, &Assignment) -> bool,
    ) -> Option<Assignment> {
        let mut edited = edited.clone();
        loop {
            let mut others = BTreeSet::new();
            for one_at_a_time in [false, true] {
                match self.search(base, scope, &edited, one_at_a_time, accepts) {
                    Ok(found) => return Some(found),
                    Err(missed) => others.extend(missed),
                }
            }
            if others.is_empty() {
                if edited.len() == scope.len() {
                    return None;
                }
                others.extend(scope.iter().cloned());
            }
            edited.extend(others);
        }
    }

    /// Every assignment of `candidates`.
    fn assignments(candidates: &BTreeMap<String, Vec<Content>>) -> Vec<Assignment> {
        candidates
            .iter()
            .fold(vec![Assignment::new()], |partial, (key, contents)| {
                partial
                    .iter()
                    .flat_map(|assignment| {
                        contents.iter().map(|content| {
                            let mut longer = assignment.clone();
                            longer.insert(key.clone(), content.clone());
                            longer
                        })
                    })
                    .collect()
            })
    }
}

/// Definition: put of a view of a source with the complement get gave.
///
/// The coordinates are the fields the program can rewrite that the view holds
/// on a child alone. The first source tried holds each at its recorded
/// content, else at what the view shows; a coordinate is edited when it has
/// no record or get of that source misses it. With none edited that source
/// is the only one tried. Otherwise, with more than one part (`parts`), each
/// part with an edited coordinate is searched alone, the others holding their
/// first contents, a source being accepted when the part's coordinates are
/// reproduced; put refuses when a part accepts nothing, and returns the
/// assignment of every part's when put admits it. Where put does not admit
/// that assignment, and with one part, put is [`child_put_together`].
///
/// `None` when put refuses the view.
///
/// Book anchors: `L-lenses-5`.
#[must_use]
pub fn child_put(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
) -> Option<Record> {
    gated(
        program,
        view,
        complement,
        candidates(program, view, complement, child_put_as_held),
    )
}

/// Definition: the sources put proposes for `view`: the view read with
/// every child the complement records given back, then with only those
/// showing other than their record given back, each kept where the source
/// holds no field of its own, then the view as it holds its fields, each
/// put by `as_held`.
fn candidates(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
    as_held: fn(&[Operation], &Record, &ChildComplement) -> Option<Record>,
) -> Vec<Record> {
    let mut found: Vec<Record> = [true, false]
        .into_iter()
        .filter_map(|every| given_back(program, view, complement, every))
        .filter_map(|given| {
            as_held(program, &given, complement).filter(|source| source.own.is_empty())
        })
        .collect();
    found.extend(as_held(program, view, complement));
    found
}

/// Definition: the gate put ends with. Of the `candidates`, the first whose
/// get shows `view` and gives back `complement`, or `complement` without
/// the records of children whose content the view shows, unless a source
/// differing from it in one unrecorded child that a field may be written
/// over does too (then `None`: no put gives both back); otherwise the first
/// whose get shows `view`, or that holds a field of its own, which get's
/// model here does not take; otherwise `None`.
fn gated(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
    candidates: Vec<Record>,
) -> Option<Record> {
    let mut shows_view = None;
    for candidate in candidates {
        // A source holding a field of its own is outside get's model here:
        // it is the one put gives where nothing else shows the view.
        if !candidate.own.is_empty() {
            shows_view.get_or_insert(candidate);
            continue;
        }
        let Some((again, taken)) = child_get(program, &candidate) else {
            continue;
        };
        if !shows(&again, view) {
            continue;
        }
        if reproduces(complement, &again, &taken) {
            return (!second_source(program, view, complement, &candidate)).then_some(candidate);
        }
        shows_view.get_or_insert(candidate);
    }
    shows_view
}

/// Definition: whether a record get shows, `again`, shows `view` as a tree
/// put compares them: under each key, a field both hold is the same and so
/// is the child under it; a field one holds and the other holds on its child
/// alone is the same value, the child it shadows not compared; a child both
/// hold alone is the same content. A null value held as null and as the null
/// value are alike.
fn shows(again: &Record, view: &Record) -> bool {
    let alike = |content: Option<&Content>| -> Option<Content> {
        content.map(|content| match content {
            Content::Value(Presence::Present(Value::Null)) => Content::Value(Presence::Null),
            other => other.clone(),
        })
    };
    let keys: BTreeSet<&String> = again
        .own
        .keys()
        .chain(again.children.keys())
        .chain(view.own.keys())
        .chain(view.children.keys())
        .collect();
    keys.into_iter()
        .all(|key| match (again.own.get(key), view.own.get(key)) {
            (Some(got), Some(put)) => {
                got == put && alike(again.children.get(key)) == alike(view.children.get(key))
            }
            (Some(got), None) => view
                .children
                .get(key)
                .is_some_and(|child| child.shown() == *got),
            (None, Some(put)) => again
                .children
                .get(key)
                .is_some_and(|child| child.shown() == *put),
            (None, None) => alike(again.children.get(key)) == alike(view.children.get(key)),
        })
}

/// Definition: whether get, showing `again` and taking `taken`, gives back
/// `complement`, or `complement` is `taken` without the records of children
/// whose content `again` shows and without the unshadowed entries, as a
/// release that does not record source children takes it.
fn reproduces(complement: &ChildComplement, again: &Record, taken: &ChildComplement) -> bool {
    if taken == complement {
        return true;
    }
    let mut earlier = taken.clone();
    earlier.unshadowed.clear();
    earlier
        .recorded
        .retain(|key, content| again.children.get(key) != Some(content));
    earlier == *complement
}

/// Definition: whether a source differing from `source` in one child that
/// holds a scalar, which `complement` records nothing of, under a key the
/// program may write a field over, its value moved to another of its kind
/// (an integer or a float one more, a string with one more character, the
/// other boolean), has a get that shows `view` and gives back `complement`.
fn second_source(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
    source: &Record,
) -> bool {
    let mut over = BTreeSet::new();
    written_over(program, &mut over);
    source.children.iter().any(|(key, content)| {
        if !over.contains(key) || complement.recorded.contains_key(key) {
            return false;
        }
        let Content::Value(Presence::Present(value)) = content else {
            return false;
        };
        let moved = match value {
            Value::Int(n) => Value::Int(n.checked_add(1).unwrap_or(n - 1)),
            Value::Float(bits) => Value::Float((f64::from_bits(*bits) + 1.0).to_bits()),
            Value::Str(text) => Value::Str(format!("{text}_")),
            Value::Bool(holds) => Value::Bool(!holds),
            _ => return false,
        };
        let mut other = source.clone();
        other
            .children
            .insert(key.clone(), Content::Value(Presence::Present(moved)));
        child_get(program, &other).is_some_and(|(again, taken)| {
            shows(&again, view) && reproduces(complement, &again, &taken)
        })
    })
}

/// Definition: `view` with each child given back that a field of the
/// record shadows in a serialization: a child the complement records, under
/// a key the program writes by a computation, a default or a rename and
/// does not rewrite, which the record does not hold itself: every such
/// child where `every` says so, and otherwise those showing other than their
/// recorded content, a child shown as a serialization shows its record (an
/// absent value as null) taking its record alone. The record takes the value
/// the child shows and the child its recorded content. `None` where there is
/// none.
fn given_back(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
    every: bool,
) -> Option<Record> {
    let searched = rewritable(program);
    let mut over = BTreeSet::new();
    written_over(program, &mut over);
    let mut back = view.clone();
    let mut any = false;
    for (key, content) in &view.children {
        let Some(recorded) = complement.recorded.get(key) else {
            continue;
        };
        if view.own.contains_key(key)
            || searched.contains(key)
            || !over.contains(key)
            || (!every && recorded == content)
        {
            continue;
        }
        // A child a serialization shows as its record does (an absent value
        // as null) takes its record without giving it back.
        let alike = *content == Content::Value(Presence::Null)
            && *recorded == Content::Value(Presence::Absent);
        if !every && alike {
            back.children.insert(key.clone(), recorded.clone());
            any = true;
            continue;
        }
        back.own.insert(key.clone(), content.shown());
        back.children.insert(key.clone(), recorded.clone());
        any = true;
    }
    any.then_some(back)
}

/// The keys a computation, a default or a rename of `program` writes, in
/// any branch.
fn written_over(program: &[Operation], keys: &mut BTreeSet<String>) {
    for operation in program {
        match operation {
            Operation::Compute { key, .. } | Operation::Add(key, _) => {
                keys.insert(key.clone());
            }
            Operation::Rename { to, .. } => {
                keys.insert(to.clone());
            }
            Operation::Case(branches) => {
                for (_, _, operations) in branches {
                    written_over(operations, keys);
                }
            }
            Operation::Rewrite { .. } | Operation::Drop(_) | Operation::Keep(_) => {}
        }
    }
}

/// Put of `view` as it holds its fields: [`child_put`] after giving back.
fn child_put_as_held(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
) -> Option<Record> {
    let put = Put::new(program, view, complement);
    let base = put.base();
    let tried = put.attempt(&base);
    if !tried.evaluated {
        return None;
    }
    let edited = put.edited(&tried, &base);
    if edited.is_empty() {
        return put.admits(&tried, &base).then_some(tried.source);
    }
    let parts = parts(program, view, &put.coordinates);
    if parts.len() > 1 {
        let mut assignment = base.clone();
        for part in &parts {
            let edited_here: BTreeSet<String> = part.intersection(&edited).cloned().collect();
            if edited_here.is_empty() {
                continue;
            }
            let found = put.search_scope(&base, part, &edited_here, &|_, _| true)?;
            for key in part {
                assignment.insert(key.clone(), found[key].clone());
            }
        }
        let tried = put.attempt(&assignment);
        if put.admits(&tried, &assignment) {
            return Some(tried.source);
        }
    }
    together_as_held(program, view, complement)
}

/// Definition: put of a view searching every coordinate together: the
/// search of `child_put` over all the coordinates, accepting a source that
/// put admits.
///
/// `None` when put refuses the view.
///
/// Book anchors: `L-lenses-5`.
#[must_use]
pub fn child_put_together(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
) -> Option<Record> {
    gated(
        program,
        view,
        complement,
        candidates(program, view, complement, together_as_held),
    )
}

/// [`child_put_together`] of `view` as it holds its fields.
fn together_as_held(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
) -> Option<Record> {
    let put = Put::new(program, view, complement);
    let base = put.base();
    let tried = put.attempt(&base);
    if !tried.evaluated {
        return None;
    }
    let edited = put.edited(&tried, &base);
    if edited.is_empty() {
        return put.admits(&tried, &base).then_some(tried.source);
    }
    let found = put.search_scope(&base, &put.coordinates, &edited, &|tried, assignment| {
        put.admits(tried, assignment)
    })?;
    Some(put.attempt(&found).source)
}

/// Definition: every source admitted by brute force.
///
/// The candidates of a coordinate are its recorded content, its shown value
/// and every value it is carried back to under the operations that ran in
/// some combination of candidates; they are collected until no combination
/// gives another. The sources are those of the combinations put admits, in
/// the order of the candidates.
///
/// Book anchors: `L-lenses-5`.
#[must_use]
pub fn child_put_solutions(
    program: &[Operation],
    view: &Record,
    complement: &ChildComplement,
) -> Vec<Record> {
    let put = Put::new(program, view, complement);
    let mut candidates: BTreeMap<String, Vec<Content>> = put
        .coordinates
        .iter()
        .map(|key| {
            let mut contents: Vec<Content> =
                complement.recorded.get(key).cloned().into_iter().collect();
            let on_child = put.on_child(key);
            if !contents.contains(&on_child) {
                contents.push(on_child);
            }
            (key.clone(), contents)
        })
        .collect();
    loop {
        let before: usize = candidates.values().map(Vec::len).sum();
        for assignment in Put::assignments(&candidates) {
            let tried = put.attempt(&assignment);
            for (key, contents) in &mut candidates {
                for candidate in put.candidates(&tried, key) {
                    if !contents.contains(&candidate) {
                        contents.push(candidate);
                    }
                }
            }
        }
        if candidates.values().map(Vec::len).sum::<usize>() == before {
            break;
        }
    }
    let mut sources: Vec<Record> = Vec::new();
    for assignment in Put::assignments(&candidates) {
        let tried = put.attempt(&assignment);
        if put.admits(&tried, &assignment) && !sources.contains(&tried.source) {
            sources.push(tried.source);
        }
    }
    sources
}
