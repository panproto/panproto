//! Classification of changes to a theory.
//!
//! A theory published as an interface has two kinds of dependents. Its
//! *clients* use its sorts and operations and rely on its laws, so a new
//! version serves them when the old theory includes into the new one: the
//! identity on names is a theory morphism `old -> new`, every old sort and
//! operation present with the same signature and every old law entailed.
//! Its *models* interpret it, so a new version keeps them when the new
//! theory includes into the old one: the identity on names is a theory
//! morphism `new -> old`, so every model of the old theory is, by its
//! reduct, a model of the new one.
//!
//! [`classify_theory_change`] decides both with [`check_morphism`], which
//! checks entailment of laws soundly and incompletely, and reads the
//! verdict from them: fully compatible when both inclusions are
//! morphisms, backward compatible when only the first is, and breaking
//! otherwise, including when the first could not be decided, since an
//! undecided law is not a kept one. Alongside, it lists the changes by
//! declaration, matching equations by content (alpha-equivalence in
//! either orientation), not by name.

use std::collections::HashMap;
use std::sync::Arc;

use panproto_gat::{
    CheckStatus, GatError, OpAssignment, Theory, TheoryMorphism, alpha_equivalent_equation,
    check_morphism, signatures_equivalent_modulo_param_rename,
    sort_params_equivalent_modulo_rename,
};
use serde::{Deserialize, Serialize};

use crate::classify::Classification;

/// What one declaration-level change is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheoryChangeKind {
    /// A sort the old theory lacks.
    AddedSort,
    /// A sort the new theory lacks.
    RemovedSort,
    /// A sort whose parameters, kind, or closure changed.
    ChangedSort,
    /// An operation the old theory lacks.
    AddedOp,
    /// An operation the new theory lacks.
    RemovedOp,
    /// An operation whose signature changed.
    ChangedOp,
    /// An equation the old theory has no equation alpha-equivalent to.
    AddedEquation,
    /// An equation the new theory has no equation alpha-equivalent to.
    RemovedEquation,
    /// An equation whose name both theories use for different content.
    ChangedEquation,
    /// A directed equation the old theory lacks.
    AddedDirectedEquation,
    /// A directed equation the new theory lacks.
    RemovedDirectedEquation,
    /// A directed equation whose name both use for different content.
    ChangedDirectedEquation,
}

/// One declaration-level change between two theories.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheoryChange {
    /// What changed.
    pub kind: TheoryChangeKind,
    /// The declaration's name (in the new theory for an addition).
    pub name: String,
    /// Whether the change can break clients of the old theory: a removed
    /// or changed sort, operation, or law.
    pub breaks_clients: bool,
    /// Whether the change can break models of the old theory: an added or
    /// changed sort, operation, or law.
    pub breaks_models: bool,
}

/// The classification of a change from one theory to another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheoryCompatReport {
    /// The verdict.
    pub classification: Classification,
    /// Whether the identity on names is a theory morphism `old -> new`.
    pub clients: CheckStatus,
    /// Whether the identity on names is a theory morphism `new -> old`.
    pub models: CheckStatus,
    /// Why the client inclusion failed or was undecided, rendered.
    pub client_error: Option<String>,
    /// Why the model inclusion failed or was undecided, rendered.
    pub model_error: Option<String>,
    /// The declaration-level changes, by kind and then name.
    pub changes: Vec<TheoryChange>,
}

/// The identity on names from `from` into `to`, for every sort and
/// operation of `from` that `to` declares.
fn inclusion(from: &Theory, to: &Theory) -> TheoryMorphism {
    let sort_map: HashMap<Arc<str>, Arc<str>> = from
        .sorts
        .iter()
        .filter(|s| to.find_sort(&s.name).is_some())
        .map(|s| (Arc::clone(&s.name), Arc::clone(&s.name)))
        .collect();
    let op_map: HashMap<Arc<str>, OpAssignment> = from
        .ops
        .iter()
        .filter(|o| to.find_op(&o.name).is_some())
        .map(|o| (Arc::clone(&o.name), OpAssignment::Op(Arc::clone(&o.name))))
        .collect();
    TheoryMorphism::new(
        format!("{}_into_{}", from.name, to.name),
        Arc::clone(&from.name),
        Arc::clone(&to.name),
        sort_map,
        op_map,
    )
}

/// Whether the identity on names is a theory morphism `from -> to`, and
/// why not.
fn includes(from: &Theory, to: &Theory) -> (CheckStatus, Option<String>) {
    match check_morphism(&inclusion(from, to), from, to) {
        Ok(()) => (CheckStatus::Passed, None),
        Err(
            e @ (GatError::EquationPreservationUnknown { .. }
            | GatError::RewriteBudgetExhausted { .. }),
        ) => (CheckStatus::Incomplete, Some(e.to_string())),
        Err(e) => (CheckStatus::Failed, Some(e.to_string())),
    }
}

fn change(kind: TheoryChangeKind, name: &str) -> TheoryChange {
    use TheoryChangeKind as K;
    let (breaks_clients, breaks_models) = match kind {
        K::AddedSort | K::AddedOp | K::AddedEquation | K::AddedDirectedEquation => (false, true),
        K::RemovedSort | K::RemovedOp | K::RemovedEquation | K::RemovedDirectedEquation => {
            (true, false)
        }
        K::ChangedSort | K::ChangedOp | K::ChangedEquation | K::ChangedDirectedEquation => {
            (true, true)
        }
    };
    TheoryChange {
        kind,
        name: name.to_owned(),
        breaks_clients,
        breaks_models,
    }
}

fn signature_changes(old: &Theory, new: &Theory, out: &mut Vec<TheoryChange>) {
    use TheoryChangeKind as K;
    for sort in &old.sorts {
        match new.find_sort(&sort.name) {
            None => out.push(change(K::RemovedSort, &sort.name)),
            Some(other) => {
                let same_closure = match (&sort.closure, &other.closure) {
                    (
                        panproto_gat::SortClosure::Closed(a),
                        panproto_gat::SortClosure::Closed(b),
                    ) => {
                        let mut a = a.clone();
                        let mut b = b.clone();
                        a.sort();
                        b.sort();
                        a == b
                    }
                    (panproto_gat::SortClosure::Open, panproto_gat::SortClosure::Open) => true,
                    _ => false,
                };
                if !(sort.kind == other.kind
                    && same_closure
                    && sort_params_equivalent_modulo_rename(&sort.params, &other.params))
                {
                    out.push(change(K::ChangedSort, &sort.name));
                }
            }
        }
    }
    for sort in &new.sorts {
        if old.find_sort(&sort.name).is_none() {
            out.push(change(K::AddedSort, &sort.name));
        }
    }
    for op in &old.ops {
        match new.find_op(&op.name) {
            None => out.push(change(K::RemovedOp, &op.name)),
            Some(other) => {
                if !signatures_equivalent_modulo_param_rename(
                    &op.inputs,
                    &op.output,
                    &other.inputs,
                    &other.output,
                ) {
                    out.push(change(K::ChangedOp, &op.name));
                }
            }
        }
    }
    for op in &new.ops {
        if old.find_op(&op.name).is_none() {
            out.push(change(K::AddedOp, &op.name));
        }
    }
}

/// Match `old` and `new` laws by `same`, then pair the unmatched ones by
/// name as changes, and report the rest as removed or added.
fn law_changes<T>(
    old: &[T],
    new: &[T],
    name: impl Fn(&T) -> &str,
    same: impl Fn(&T, &T) -> bool,
    kinds: [TheoryChangeKind; 3],
    out: &mut Vec<TheoryChange>,
) {
    let [added, removed, changed] = kinds;
    let old_left: Vec<&T> = old
        .iter()
        .filter(|o| !new.iter().any(|n| same(o, n)))
        .collect();
    let new_left: Vec<&T> = new
        .iter()
        .filter(|n| !old.iter().any(|o| same(o, n)))
        .collect();
    for o in &old_left {
        if new_left.iter().any(|n| name(n) == name(o)) {
            out.push(change(changed, name(o)));
        } else {
            out.push(change(removed, name(o)));
        }
    }
    for n in &new_left {
        if !old_left.iter().any(|o| name(o) == name(n)) {
            out.push(change(added, name(n)));
        }
    }
}

/// Classify the change from `old` to `new`.
///
/// The verdict comes from the two inclusions the module documentation
/// describes; `changes` lists the differences by declaration. Equations
/// match by content in either orientation and directed equations by
/// content in their stated orientation with equal implementations, so a
/// renamed or reoriented law, or one with renamed variables, is no change.
#[must_use]
pub fn classify_theory_change(old: &Theory, new: &Theory) -> TheoryCompatReport {
    use TheoryChangeKind as K;
    let (clients, client_error) = includes(old, new);
    let (models, model_error) = includes(new, old);
    let classification = match (clients, models) {
        (CheckStatus::Passed, CheckStatus::Passed) => Classification::FullyCompatible,
        (CheckStatus::Passed, _) => Classification::BackwardCompatible,
        _ => Classification::Breaking,
    };
    let mut changes = Vec::new();
    signature_changes(old, new, &mut changes);
    law_changes(
        &old.eqs,
        &new.eqs,
        |e| &e.name,
        |a, b| {
            alpha_equivalent_equation(&a.lhs, &a.rhs, &b.lhs, &b.rhs)
                || alpha_equivalent_equation(&a.lhs, &a.rhs, &b.rhs, &b.lhs)
        },
        [K::AddedEquation, K::RemovedEquation, K::ChangedEquation],
        &mut changes,
    );
    law_changes(
        &old.directed_eqs,
        &new.directed_eqs,
        |e| &e.name,
        |a, b| {
            alpha_equivalent_equation(&a.lhs, &a.rhs, &b.lhs, &b.rhs)
                && a.impl_term == b.impl_term
                && a.inverse == b.inverse
                && a.source_kind == b.source_kind
                && a.target_kind == b.target_kind
                && a.coercion_class == b.coercion_class
        },
        [
            K::AddedDirectedEquation,
            K::RemovedDirectedEquation,
            K::ChangedDirectedEquation,
        ],
        &mut changes,
    );
    changes.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    TheoryCompatReport {
        classification,
        clients,
        models,
        client_error,
        model_error,
        changes,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use panproto_gat::{Equation, Operation, Sort, SortExpr, Term};

    use super::*;

    fn app(op: &str, args: Vec<Term>) -> Term {
        Term::App {
            op: Arc::from(op),
            args,
        }
    }

    fn var(name: &str) -> Term {
        Term::Var(Arc::from(name))
    }

    fn mul() -> Operation {
        Operation::new(
            "mul",
            vec![
                (Arc::from("a"), SortExpr::from("M")),
                (Arc::from("b"), SortExpr::from("M")),
            ],
            "M",
        )
    }

    fn assoc(name: &str, x: &str, y: &str, z: &str) -> Equation {
        Equation::new(
            name,
            app("mul", vec![app("mul", vec![var(x), var(y)]), var(z)]),
            app("mul", vec![var(x), app("mul", vec![var(y), var(z)])]),
        )
    }

    fn semigroup(eqs: Vec<Equation>, extra_ops: Vec<Operation>) -> Theory {
        let mut ops = vec![mul()];
        ops.extend(extra_ops);
        Theory::new("S", vec![Sort::simple("M")], ops, eqs)
    }

    #[test]
    fn a_relabeled_presentation_is_fully_compatible() {
        let old = semigroup(vec![assoc("assoc", "x", "y", "z")], vec![]);
        let new = semigroup(vec![assoc("associativity", "p", "q", "r")], vec![]);
        let report = classify_theory_change(&old, &new);
        assert_eq!(report.classification, Classification::FullyCompatible);
        assert_eq!(report.changes, Vec::new());
    }

    #[test]
    fn an_added_operation_keeps_clients_and_breaks_models() {
        let old = semigroup(vec![], vec![]);
        let new = semigroup(vec![], vec![Operation::nullary("unit", "M")]);
        let report = classify_theory_change(&old, &new);
        assert_eq!(report.classification, Classification::BackwardCompatible);
        assert_eq!(report.clients, CheckStatus::Passed);
        assert_eq!(report.models, CheckStatus::Failed);
        assert_eq!(
            report.changes,
            vec![change(TheoryChangeKind::AddedOp, "unit")]
        );
    }

    #[test]
    fn a_dropped_law_breaks_clients_and_keeps_models() {
        let old = semigroup(vec![assoc("assoc", "x", "y", "z")], vec![]);
        let new = semigroup(vec![], vec![]);
        let report = classify_theory_change(&old, &new);
        assert_eq!(report.classification, Classification::Breaking);
        assert_eq!(report.clients, CheckStatus::Failed);
        assert_eq!(report.models, CheckStatus::Passed);
        assert!(report.client_error.is_some());
        assert_eq!(
            report.changes,
            vec![change(TheoryChangeKind::RemovedEquation, "assoc")]
        );
    }

    #[test]
    fn a_law_restated_under_its_name_is_a_change() {
        let old = semigroup(vec![assoc("assoc", "x", "y", "z")], vec![]);
        let swapped = Equation::new(
            "assoc",
            app("mul", vec![var("x"), var("y")]),
            app("mul", vec![var("y"), var("x")]),
        );
        let new = semigroup(vec![swapped], vec![]);
        let report = classify_theory_change(&old, &new);
        assert_eq!(report.classification, Classification::Breaking);
        assert_eq!(
            report.changes,
            vec![change(TheoryChangeKind::ChangedEquation, "assoc")]
        );
    }

    #[test]
    fn a_changed_signature_is_breaking_both_ways() {
        let old = semigroup(vec![], vec![Operation::unary("inv", "a", "M", "M")]);
        let new = semigroup(vec![], vec![Operation::nullary("inv", "M")]);
        let report = classify_theory_change(&old, &new);
        assert_eq!(report.classification, Classification::Breaking);
        assert_eq!(report.clients, CheckStatus::Failed);
        assert_eq!(report.models, CheckStatus::Failed);
        assert_eq!(
            report.changes,
            vec![change(TheoryChangeKind::ChangedOp, "inv")]
        );
    }
}
