//! The fan resolver of a composite.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use panproto_gat::Name;
use panproto_inst::{FanResolver, HyperResolverTable, canonical_label_shape};
use panproto_schema::HyperEdge;

use crate::compose_structure::{Stage, Structure};
use crate::error::ComposeRefusal;

/// The largest number of child labels of a hyper-edge whose fan shapes a
/// composition tabulates: every set of labels is one shape.
const MAX_TABULATED_LABELS: usize = 10;

/// What the two migrations give a fan in sequence: the final hyper-edge, and
/// the final label of each child that stays.
type Outcome = (Name, BTreeMap<Name, Name>);

/// The fan resolver that gives every fan of every hyper-edge of the first
/// source the fan the two migrations give it in sequence.
///
/// A fan is sent by the set of its labels whose children stay, which the
/// signature of its hyper-edge and the vertex maps determine.
pub fn compose_fans(
    first: &Stage<'_>,
    second: &Stage<'_>,
    structure: &Structure,
) -> Result<HyperResolverTable, ComposeRefusal> {
    let mut table = HyperResolverTable::default();
    let retargets = |stage: &Stage<'_>, id: &Name| {
        stage
            .compiled
            .hyper_resolver
            .keys()
            .any(|(hyper_edge, _)| hyper_edge == id)
    };
    let (resolve_first, resolve_second) = (
        FanResolver::new(first.compiled),
        FanResolver::new(second.compiled),
    );
    let hyper_edges: BTreeMap<&Name, &HyperEdge> = first.src.hyper_edges.iter().collect();
    for (id, hyper_edge) in hyper_edges {
        let parent_stays = hyper_edge
            .signature
            .get(&hyper_edge.parent_label)
            .is_none_or(|parent| structure.vertices.contains_key(parent));
        if !parent_stays {
            continue;
        }
        if !retargets(first, id) && !retargets(second, id) {
            // Every fan keeps its hyper-edge and its labels.
            let some_child_stays = hyper_edge.signature.iter().any(|(label, vertex)| {
                *label != hyper_edge.parent_label && structure.vertices.contains_key(vertex)
            });
            if some_child_stays && leaves_target(first, second, id, id) {
                return Err(ComposeRefusal::FanLeavesTarget {
                    hyper_edge: id.to_string(),
                });
            }
            continue;
        }
        let labels: BTreeMap<&Name, &Name> = hyper_edge
            .signature
            .iter()
            .filter(|(label, _)| **label != hyper_edge.parent_label)
            .collect();
        if labels.len() > MAX_TABULATED_LABELS {
            return Err(ComposeRefusal::FanTooLarge {
                hyper_edge: id.to_string(),
                labels: labels.len(),
                limit: MAX_TABULATED_LABELS,
            });
        }
        if !structure.severed.is_empty() {
            return Err(ComposeRefusal::FanBelowCut {
                hyper_edge: id.to_string(),
            });
        }
        let all: Vec<(&Name, &Name)> = labels.into_iter().collect();
        let mut outcomes: BTreeMap<Vec<Name>, Outcome> = BTreeMap::new();
        for mask in 1u32..1 << all.len() {
            let chosen: Vec<(&Name, &Name)> = all
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, entry)| *entry)
                .collect();
            let fan = Fan { id, chosen };
            if let Some((shape, outcome)) =
                fan.outcome((first, second), &resolve_first, &resolve_second, structure)?
            {
                match outcomes.get(&shape) {
                    Some(other) if *other != outcome => {
                        return Err(ComposeRefusal::FanShapesConflict {
                            hyper_edge: id.to_string(),
                        });
                    }
                    _ => {
                        outcomes.insert(shape, outcome);
                    }
                }
            }
        }
        for (shape, (target, renamed)) in outcomes {
            let renames: HashMap<Name, Name> = renamed.into_iter().collect();
            table.insert((id.clone(), shape), (target, renames));
        }
    }
    Ok(table)
}

/// Whether a graph loses, along the first migration, a fan it would keep along
/// one migration to `target`: the middle schema has no hyper-edge `middle`,
/// and the final schema has `target`.
fn leaves_target(first: &Stage<'_>, second: &Stage<'_>, middle: &Name, target: &Name) -> bool {
    !first.tgt.hyper_edges.contains_key(middle) && second.tgt.hyper_edges.contains_key(target)
}

/// The fans of one hyper-edge that carry one set of labels, each with the
/// vertex of its child.
struct Fan<'f> {
    id: &'f Name,
    chosen: Vec<(&'f Name, &'f Name)>,
}

impl Fan<'_> {
    /// The labels whose children stay, with what the fan becomes; none when no
    /// child stays.
    fn outcome(
        &self,
        (first, second): (&Stage<'_>, &Stage<'_>),
        resolve_first: &FanResolver<'_>,
        resolve_second: &FanResolver<'_>,
        structure: &Structure,
    ) -> Result<Option<(Vec<Name>, Outcome)>, ComposeRefusal> {
        let full = canonical_label_shape(self.chosen.iter().map(|(label, _)| label.as_str()));
        let after_first: Vec<(&Name, bool)> = self
            .chosen
            .iter()
            .filter(|(_, vertex)| first.vertex(vertex).is_some())
            .map(|(label, vertex)| (*label, structure.vertices.contains_key(*vertex)))
            .collect();
        let stays: Vec<&Name> = after_first
            .iter()
            .filter(|(_, stays)| *stays)
            .map(|(label, _)| *label)
            .collect();
        if stays.is_empty() {
            return Ok(None);
        }
        let shape = canonical_label_shape(after_first.iter().map(|(label, _)| label.as_str()));
        let entry = resolve_first.resolve(self.id, &shape, &full);
        let middle_id = entry.map_or(self.id, |(target, _)| target);
        let middle = |label: &Name| {
            entry
                .and_then(|(_, renames)| renames.get(label))
                .unwrap_or(label)
                .clone()
        };
        // A collision that the first migration refuses must be one that the
        // composite refuses: both children stay.
        let mut by_middle: BTreeMap<Name, Vec<bool>> = BTreeMap::new();
        for (label, stays) in &after_first {
            by_middle.entry(middle(label)).or_default().push(*stays);
        }
        let collisions: Vec<&Vec<bool>> = by_middle.values().filter(|s| s.len() > 1).collect();
        if !collisions.is_empty()
            && !collisions
                .iter()
                .any(|stay| stay.iter().filter(|stays| **stays).count() > 1)
        {
            return Err(ComposeRefusal::FanLabelsCollide {
                hyper_edge: self.id.to_string(),
            });
        }
        let middle_full: BTreeSet<Name> = by_middle.keys().cloned().collect();
        let middle_shape: BTreeSet<Name> = stays.iter().map(|label| middle(label)).collect();
        let second_entry = resolve_second.resolve(
            middle_id,
            &canonical_label_shape(&middle_shape),
            &canonical_label_shape(&middle_full),
        );
        let target = second_entry.map_or(middle_id, |(target, _)| target).clone();
        if leaves_target(first, second, middle_id, &target) {
            return Err(ComposeRefusal::FanLeavesTarget {
                hyper_edge: self.id.to_string(),
            });
        }
        let renamed: BTreeMap<Name, Name> = stays
            .iter()
            .map(|label| {
                let at_middle = middle(label);
                let last = second_entry
                    .and_then(|(_, renames)| renames.get(&at_middle))
                    .unwrap_or(&at_middle)
                    .clone();
                ((*label).clone(), last)
            })
            .collect();
        let shape = canonical_label_shape(stays.iter().map(|label| label.as_str()));
        Ok(Some((shape, (target, renamed))))
    }
}
