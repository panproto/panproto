//! The one lens of two lenses in sequence.
//!
//! [`fuse_pair`] gives the lens whose get is that of two lenses in sequence and
//! whose put is that of the two run back, on graphs, trees and tables, or none
//! where the conditions below do not hold. A chain of lens steps is then run
//! one step at a time.

use std::collections::{BTreeSet, HashMap, HashSet};

use panproto_gat::Name;
use panproto_inst::restrict_plan::EdgeFate;
use panproto_inst::{CompiledMigration, FieldTransform, PairResolution, RestrictPlan};
use panproto_schema::{Edge, Schema};

use crate::Lens;

/// What a value transform of a step writes, at the nodes over one vertex.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Coordinate {
    /// The node's own value.
    Value,
    /// The field of this name.
    Field(String),
}

/// The lens of `first` and then `second`, where there is one that this
/// construction gives.
///
/// The conditions:
///
/// 1. both migrations keep vertices under their own ids, map no two edges to
///    one, and have no hyper-edges, expansions, survival predicates or
///    operation terms;
/// 2. the structural parts have a composite migration
///    ([`panproto_mig::compose_compiled`]), no contraction of which has the
///    label of an edge it keeps;
/// 3. the schemas of the sources of the two declare no keys, and the second
///    requires of a vertex only images of edges that the first requires of it;
/// 4. every value transform is a constant field or a rewrite of a node's own
///    value, and no two of the two lenses write one coordinate;
/// 5. the field of a constant is an edge that the other lens leaves alone: the
///    second keeps every edge out of the vertex with the name of a constant of
///    the first, and the first has no edge out of it with the name of a
///    constant of the second;
/// 6. a first lens that rewrites values is followed by one that drops nothing;
/// 7. no transform of the second lens reads the instance through a graph
///    builtin. The transform would read the initial instance once fused, but
///    the second lens reads the intermediate view when run separately.
pub fn fuse_pair(first: &Lens, second: &Lens) -> Option<Lens> {
    let (s, t, u) = (&first.src_schema, &second.src_schema, &second.tgt_schema);
    if [first, second].iter().any(|lens| !keeps_names(lens))
        || [s, t, u].iter().any(|x| !x.hyper_edges.is_empty())
        || [s, t].iter().any(|x| declares_a_key(x))
    {
        return None;
    }
    let (structure1, structure2) = (structural(&first.compiled), structural(&second.compiled));
    let plan1 = RestrictPlan::compile(s, t, &structure1).ok()?;
    let plan2 = RestrictPlan::compile(t, u, &structure2).ok()?;
    if !maps_injectively(&plan1, t) || !maps_injectively(&plan2, u) {
        return None;
    }
    if !requires_images(s, t, &plan1) || !transforms_commute(first, second, &plan2) {
        return None;
    }
    let mut compiled = panproto_mig::compose_compiled(&structure1, &structure2, s, t, u).ok()?;
    // The composite names every vertex and edge it keeps. One kept under its
    // own name is remapped by no step, and with no two vertices or edges sent
    // to one (conditions 1 and 2) the migration reads it as kept without an
    // entry, as a fused chain states it (L-lenses-22, clauses 1 and 2).
    compiled.vertex_remap.retain(|from, to| from != to);
    compiled.edge_remap.retain(|from, to| from != to);
    let plan = RestrictPlan::compile(s, u, &compiled).ok()?;
    let contracts_to_an_image = plan.contraction.pairs.values().any(|pair| {
        matches!(&pair.resolution, PairResolution::Label(label) if !plan.edge_image.preimages(label).is_empty())
    });
    if contracts_to_an_image {
        return None;
    }
    compiled
        .field_transforms
        .clone_from(&first.compiled.field_transforms);
    for (anchor, transforms) in &second.compiled.field_transforms {
        if first.compiled.surviving_verts.contains(anchor) && s.vertices.contains_key(anchor) {
            compiled
                .field_transforms
                .entry(anchor.clone())
                .or_default()
                .extend(transforms.iter().cloned());
        }
    }
    let lens = Lens {
        compiled,
        src_schema: s.clone(),
        tgt_schema: u.clone(),
    };
    RestrictPlan::compile(s, u, &lens.compiled).ok()?;
    Some(lens)
}

/// Whether the migration of `lens` keeps vertices under their own ids, and has
/// only a structure and field transforms.
fn keeps_names(lens: &Lens) -> bool {
    let compiled = &lens.compiled;
    compiled.vertex_remap.iter().all(|(from, to)| from == to)
        && compiled.hyper_resolver.is_empty()
        && compiled.conditional_survival.is_empty()
        && compiled.op_term_assignments.is_empty()
        && compiled.expansion_path.is_empty()
}

fn declares_a_key(schema: &Schema) -> bool {
    schema
        .declarations
        .keys
        .values()
        .any(|keys| !keys.is_empty())
}

/// `compiled` without its field transforms.
fn structural(compiled: &CompiledMigration) -> CompiledMigration {
    CompiledMigration {
        field_transforms: HashMap::new(),
        ..compiled.clone()
    }
}

fn maps_injectively(plan: &RestrictPlan, tgt: &Schema) -> bool {
    tgt.edges
        .keys()
        .all(|edge| plan.edge_image.preimages(edge).len() <= 1)
}

/// Whether `t` requires of each vertex only images of edges `s` requires of it,
/// as far as its nodes have preimages.
fn requires_images(s: &Schema, t: &Schema, plan: &RestrictPlan) -> bool {
    t.required.iter().all(|(vertex, edges)| {
        edges.iter().all(|edge| {
            let preimages = plan.edge_image.preimages(edge);
            !s.vertices.contains_key(vertex)
                || s.required.get(vertex).is_some_and(|required| {
                    preimages
                        .iter()
                        .any(|preimage| required.contains(preimage) && preimage.name == edge.name)
                }) && s.defaults.contains_key(&edge.tgt) == t.defaults.contains_key(&edge.tgt)
        })
    })
}

/// The coordinates that the transforms of `lens` write, by anchor, if all of
/// them are constants and rewrites of nodes' own values.
fn coordinates(lens: &Lens) -> Option<BTreeSet<(Name, Coordinate)>> {
    let mut written = BTreeSet::new();
    for (anchor, transforms) in &lens.compiled.field_transforms {
        for transform in transforms {
            let coordinate = match transform {
                FieldTransform::AddField { key, .. } => Coordinate::Field(key.clone()),
                FieldTransform::ApplyExpr { key, .. } if key == "__value__" => Coordinate::Value,
                _ => return None,
            };
            if !written.insert((anchor.clone(), coordinate)) {
                return None;
            }
        }
    }
    Some(written)
}

/// Conditions 4 to 7 of [`fuse_pair`].
fn transforms_commute(first: &Lens, second: &Lens, plan2: &RestrictPlan) -> bool {
    let (Some(one), Some(two)) = (coordinates(first), coordinates(second)) else {
        return false;
    };
    if !one.is_disjoint(&two)
        || second
            .compiled
            .field_transforms
            .values()
            .flatten()
            .any(|transform| transform.footprint().reads_instance)
    {
        return false;
    }
    let (s, t) = (&first.src_schema, &second.src_schema);
    let named = |schema: &Schema, anchor: &Name, field: &str| -> Vec<Edge> {
        schema
            .outgoing_edges(anchor)
            .iter()
            .filter(|edge| edge.name.as_deref() == Some(field))
            .cloned()
            .collect()
    };
    for (anchor, coordinate) in &one {
        match coordinate {
            Coordinate::Field(field) => {
                let kept = second.compiled.surviving_verts.contains(anchor)
                    && named(t, anchor, field)
                        .iter()
                        .all(|edge| matches!(plan2.edge_image.fate(edge), Some(EdgeFate::Keep(image)) if image == edge));
                if !kept {
                    return false;
                }
            }
            Coordinate::Value => {
                let drops = t
                    .vertices
                    .keys()
                    .any(|vertex| !second.compiled.surviving_verts.contains(vertex))
                    || t.edges.keys().any(|edge| {
                        !matches!(plan2.edge_image.fate(edge), Some(EdgeFate::Keep(_)))
                    });
                if drops {
                    return false;
                }
            }
        }
    }
    let from_first: HashSet<&Name> = first
        .compiled
        .surviving_verts
        .iter()
        .filter(|vertex| s.vertices.contains_key(*vertex))
        .collect();
    two.iter().all(|(anchor, coordinate)| match coordinate {
        Coordinate::Field(field) if from_first.contains(anchor) => {
            named(s, anchor, field).is_empty() && named(t, anchor, field).is_empty()
        }
        _ => true,
    })
}
