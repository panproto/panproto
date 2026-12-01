//! Fields of a tree node that a child of the node holds.
//!
//! A record read from JSON holds each field as a child of the record's node.
//! An `ApplyExpr` on such a field reads the child's value, and get leaves the
//! result on the child, or among the node's own fields when the child holds
//! no scalar. Either way the field is one **coordinate** of the node, shown
//! by the node's own field of that name when it has one and by the child
//! otherwise, and a serialized view, which presents both under one key, may
//! hold on the child what get left on the node.
//!
//! [`record`] says which source values of such children get records, and
//! [`solve`] how put finds the source value of each.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use panproto_gat::Name;
use panproto_inst::value::{FieldPresence, Value};
use panproto_inst::{
    ChildField, ChildFieldResult, Complement, FieldTransform, Node, NodeRun, PutDomainError,
    RestrictError, RestrictPlan, TreeRuns, ViewPosition, WInstance,
};
use panproto_schema::Edge;

use crate::Lens;
use crate::asymmetric;
use crate::error::LensError;

/// The column an edge binds its child under.
fn column(edge: &Edge) -> &str {
    edge.name.as_deref().unwrap_or(&edge.tgt)
}

/// The arcs of a tree, by parent and by child.
struct Arcs<'a> {
    below: HashMap<u32, Vec<(u32, &'a Edge)>>,
    into: HashMap<u32, (u32, &'a Edge)>,
}

impl<'a> Arcs<'a> {
    fn new(tree: &'a WInstance) -> Self {
        let mut below: HashMap<u32, Vec<(u32, &Edge)>> = HashMap::new();
        let mut into = HashMap::new();
        for (parent, child, edge) in &tree.arcs {
            below.entry(*parent).or_default().push((*child, edge));
            into.entry(*child).or_insert((*parent, edge));
        }
        Self { below, into }
    }

    fn below(&self, parent: u32) -> &[(u32, &'a Edge)] {
        self.below.get(&parent).map_or(&[], Vec::as_slice)
    }

    /// Whether a serialization presents the field `key` of `parent` and the
    /// child `child` under one key.
    fn collapses(&self, parent: u32, key: &str, child: u32) -> bool {
        self.into
            .get(&child)
            .is_some_and(|(above, edge)| *above == parent && column(edge) == key)
    }
}

/// The value a childless node presents: its own value, null for one that is
/// null or absent, and the record (or empty list) of its fields otherwise.
fn presented(node: &Node) -> Value {
    match &node.value {
        Some(FieldPresence::Present(value)) => value.clone(),
        Some(FieldPresence::Null | FieldPresence::Absent) => Value::Null,
        None if node.is_list() => Value::List(Vec::new()),
        None => Value::Unknown(node.extra_fields.clone()),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    a.canonical_cmp(b).is_eq()
}

/// The values a view shows in the fields of `parent` that its children hold,
/// by name: those an inverse of a rewrite is evaluated under. A field that
/// shows null, or a child that has children, binds nothing.
fn shown_fields(view: &WInstance, arcs: &Arcs<'_>, parent: u32) -> HashMap<String, Value> {
    let own = view.nodes.get(&parent).map(|node| &node.extra_fields);
    let mut shown = HashMap::new();
    for (child, edge) in arcs.below(parent) {
        let Some(node) = view.nodes.get(child) else {
            continue;
        };
        let name = column(edge);
        let value = match own.and_then(|fields| fields.get(name)) {
            Some(value) => value.clone(),
            None if node.value.is_none()
                && (node.extra_fields.is_empty() || !arcs.below(*child).is_empty()) =>
            {
                continue;
            }
            None => presented(node),
        };
        if value != Value::Null {
            shown.insert(name.to_owned(), value);
        }
    }
    shown
}

/// `shown`, the value of `key`, carried back through the inverses of
/// `rewrites` in reverse order, each evaluated with `key` bound to the value
/// so far beside `fields` and graph builtins read in the tree of `at` at its
/// node, with whether every inverse evaluated. A rewrite without an inverse,
/// or whose inverse does not evaluate, passes the value on.
fn carried_back(
    rewrites: &[&FieldTransform],
    key: &str,
    shown: &Value,
    mut fields: HashMap<String, Value>,
    at: (&WInstance, u32),
) -> (Value, bool) {
    let mut value = shown.clone();
    let mut evaluated = true;
    for rewrite in rewrites.iter().rev() {
        let (FieldTransform::ApplyExpr {
            inverse: Some(inverse),
            ..
        }
        | FieldTransform::ComputeField {
            inverse: Some(inverse),
            ..
        }) = rewrite
        else {
            continue;
        };
        fields.insert(key.to_owned(), value.clone());
        let env = panproto_inst::build_env_from_extra_fields(&fields);
        let config = panproto_expr::EvalConfig::default();
        match panproto_inst::eval_with_instance(inverse, &env, &config, at.0, Some(at.1)) {
            Ok(result) => value = panproto_inst::expr_literal_to_value(&result),
            Err(_) => evaluated = false,
        }
    }
    (value, evaluated)
}

/// Record the source content of each child of `fields` that put could not
/// give back without it: the source value, and the source fields of a child
/// that holds no value.
///
/// `fields` is what get's run of the transforms made of the fields an
/// `ApplyExpr` ran on. The content is recorded when
///
/// * the view's child differs from the source's;
/// * get leaves a value for the key among the parent's own fields, where a
///   serialized view loses the child; or
/// * the value the view shows, carried back through the inverses that ran,
///   is another value, or an inverse does not evaluate.
///
/// Values are compared by canonical bytes and presences exactly. In every
/// other case the value the view shows is the source value, and put's first
/// candidate for it is that value. A child with a discriminator and no value
/// is not recorded: the record of its fields does not determine it.
pub fn record(
    source: &WInstance,
    view: &WInstance,
    fields: &[ChildField<'_>],
    original_values: &mut HashMap<u32, Option<FieldPresence>>,
    original_extra_fields: &mut HashMap<u32, HashMap<String, Value>>,
) {
    if fields.is_empty() {
        return;
    }
    let arcs = Arcs::new(view);
    for field in fields {
        let (Some(before), Some(after)) =
            (source.nodes.get(&field.child), view.nodes.get(&field.child))
        else {
            continue;
        };
        if before.value.is_none() && before.discriminator.is_some() {
            continue;
        }
        let rewrites = match &field.result {
            ChildFieldResult::Written(_) => field.rewrites.as_slice(),
            ChildFieldResult::OnParent(_)
                if arcs.collapses(field.parent, &field.key, field.child) =>
            {
                &[]
            }
            ChildFieldResult::OnParent(_) | ChildFieldResult::Passed => &[],
        };
        let shadowed = matches!(field.result, ChildFieldResult::OnParent(_))
            && arcs.collapses(field.parent, &field.key, field.child);
        let determined = !shadowed
            && asymmetric::same_canonical_presence(before.value.as_ref(), after.value.as_ref())
            && asymmetric::same_canonical_fields(&before.extra_fields, &after.extra_fields)
            && (rewrites.is_empty() || {
                let shown = presented(after);
                let beside = shown_fields(view, &arcs, field.parent);
                let (value, evaluated) =
                    carried_back(rewrites, &field.key, &shown, beside, (source, field.parent));
                evaluated && same(&value, &shown)
            });
        if determined {
            continue;
        }
        original_values.insert(field.child, before.value.clone());
        if before.value.is_none() {
            original_extra_fields.insert(field.child, before.extra_fields.clone());
        }
    }
}

/// Record the source content of each child that a field of its parent in
/// `view` shadows: a childless child, the only one of its column, of a node
/// whose own fields hold that column, the child being the source's child of
/// that node. A serialization presents the parent's field on the child, so
/// put needs the child's own content from the complement. A child already
/// recorded, and one with a discriminator and no value, are left as they
/// are.
pub fn record_shadowed(
    source: &WInstance,
    view: &WInstance,
    original_values: &mut HashMap<u32, Option<FieldPresence>>,
    original_extra_fields: &mut HashMap<u32, HashMap<String, Value>>,
) {
    let arcs = Arcs::new(view);
    let source_arcs = Arcs::new(source);
    for (&parent, node) in &view.nodes {
        for key in node.extra_fields.keys().map(String::as_str) {
            let mut named = arcs
                .below(parent)
                .iter()
                .filter(|(child, edge)| *child != parent && column(edge) == key);
            let (Some(&(child, _)), None) = (named.next(), named.next()) else {
                continue;
            };
            let sourced = source_arcs
                .below(parent)
                .iter()
                .any(|(below, _)| *below == child);
            let Some(before) = source.nodes.get(&child) else {
                continue;
            };
            if !sourced {
                continue;
            }
            if !arcs.below(child).is_empty()
                || original_values.contains_key(&child)
                || (before.value.is_none() && before.discriminator.is_some())
            {
                continue;
            }
            original_values.insert(child, before.value.clone());
            if before.value.is_none() {
                original_extra_fields.insert(child, before.extra_fields.clone());
            }
        }
    }
}

/// `view` with each field that a rewrite of `lens` may change and that the
/// view holds on a child alone held where `again` holds it, when both show
/// the same value there.
///
/// A serialization presents a node's own field and the child of that name
/// under one key, so this changes no serialized view.
pub fn held_as(lens: &Lens, view: &WInstance, again: &WInstance) -> WInstance {
    let mut keys_of: HashMap<&Name, BTreeSet<String>> = HashMap::new();
    for (anchor, program) in &lens.compiled.field_transforms {
        let image = lens.compiled.vertex_remap.get(anchor).unwrap_or(anchor);
        rewritable_keys(program, keys_of.entry(image).or_default());
    }
    let arcs = Arcs::new(view);
    let mut held = view.clone();
    for (id, node) in &view.nodes {
        let (Some(keys), Some(again_node)) = (keys_of.get(&node.anchor), again.nodes.get(id))
        else {
            continue;
        };
        for key in keys {
            if node.extra_fields.contains_key(key) {
                continue;
            }
            let mut named = arcs
                .below(*id)
                .iter()
                .filter(|(_, edge)| column(edge) == key);
            let (Some((child, _)), None) = (named.next(), named.next()) else {
                continue;
            };
            let (Some(shown), Some(again_child)) = (view.nodes.get(child), again.nodes.get(child))
            else {
                continue;
            };
            let left = again_node.extra_fields.get(key);
            let value = left.map_or_else(|| presented(again_child), Clone::clone);
            if !arcs.below(*child).is_empty() || !asymmetric::value_equiv(&presented(shown), &value)
            {
                continue;
            }
            if let Some(node) = held.nodes.get_mut(child) {
                Content::of(again_child).put_on(node);
            }
            if let (Some(left), Some(node)) = (left, held.nodes.get_mut(id)) {
                node.extra_fields.insert(key.clone(), left.clone());
            }
        }
    }
    held
}

/// The nodes of a tree or a graph and the children of each, as `PutGet`
/// compares two views ([`put_get_divergence`]).
pub trait Shown {
    /// The ids of the nodes.
    fn ids(&self) -> Vec<u32>;
    /// The node `id`.
    fn shown_node(&self, id: u32) -> Option<&Node>;
    /// The children of `id`, with the column each is under.
    fn shown_children(&self, id: u32) -> Vec<(u32, &str)>;
}

impl Shown for WInstance {
    fn ids(&self) -> Vec<u32> {
        self.nodes.keys().copied().collect()
    }

    fn shown_node(&self, id: u32) -> Option<&Node> {
        self.nodes.get(&id)
    }

    fn shown_children(&self, id: u32) -> Vec<(u32, &str)> {
        self.arcs
            .iter()
            .filter(|(parent, child, _)| *parent == id && *child != id)
            .map(|(_, child, edge)| (*child, column(edge)))
            .collect()
    }
}

impl Shown for panproto_inst::GInstance {
    fn ids(&self) -> Vec<u32> {
        self.nodes().keys().copied().collect()
    }

    fn shown_node(&self, id: u32) -> Option<&Node> {
        self.node(id)
    }

    fn shown_children(&self, id: u32) -> Vec<(u32, &str)> {
        self.out_edges(id)
            .iter()
            .filter_map(|edge| self.edge(*edge))
            .filter(|edge| edge.tgt != id)
            .map(|edge| (edge.tgt, column(&edge.edge)))
            .collect()
    }
}

/// The first node of `view`, and field of it, at which `again`, the view get
/// shows of the source put returns, shows something else, or none.
///
/// The nodes get synthesized, and those `again` does not hold, are left out.
/// A field one of the two holds on a node and the other does not is one
/// field with the node's child of that name, shown by the node in the one
/// and by the child in the other, as a serialization presents both, where
/// that child is the only one of its column, is childless, carries nothing
/// beyond its value (no discriminator, position or annotations, and no
/// fields beside a value), and shows the field's value, and where the view
/// put was given holds it under the field, shows the field's value there
/// too ([`folds`]). The child so paired is not compared itself; every other
/// field is compared with the same field.
pub fn put_get_divergence<T: Shown>(
    view: &T,
    again: &T,
    synthesized: &BTreeSet<u32>,
) -> Option<(u32, String)> {
    let mut ids: Vec<u32> = view
        .ids()
        .into_iter()
        .filter(|id| !synthesized.contains(id) && again.shown_node(*id).is_some())
        .collect();
    ids.sort_unstable();
    // The children a field of their parent shows in one of the two, which
    // are not compared themselves.
    let mut shadowed = BTreeSet::new();
    for &id in &ids {
        let (Some(put_node), Some(got_node)) = (view.shown_node(id), again.shown_node(id)) else {
            continue;
        };
        for key in put_node
            .extra_fields
            .keys()
            .chain(got_node.extra_fields.keys())
        {
            let child = match (
                put_node.extra_fields.get(key),
                got_node.extra_fields.get(key),
            ) {
                (None, Some(field)) => folds(view, again, id, key, field, false),
                (Some(field), None) => folds(again, view, id, key, field, true),
                _ => None,
            };
            shadowed.extend(child);
        }
    }
    for &id in &ids {
        if shadowed.contains(&id) {
            continue;
        }
        let (Some(put_node), Some(got_node)) = (view.shown_node(id), again.shown_node(id)) else {
            continue;
        };
        let keys: BTreeSet<&String> = put_node
            .extra_fields
            .keys()
            .chain(got_node.extra_fields.keys())
            .collect();
        for key in keys {
            let agrees = match (
                put_node.extra_fields.get(key),
                got_node.extra_fields.get(key),
            ) {
                (Some(a), Some(b)) => asymmetric::value_equiv(a, b),
                (None, Some(field)) => folds(view, again, id, key, field, false).is_some(),
                (Some(field), None) => folds(again, view, id, key, field, true).is_some(),
                (None, None) => true,
            };
            if !agrees {
                return Some((id, key.clone()));
            }
        }
    }
    ids.into_iter()
        .filter(|id| !shadowed.contains(id))
        .find(|&id| {
            !asymmetric::presence_equiv(
                view.shown_node(id).and_then(|node| node.value.as_ref()),
                again.shown_node(id).and_then(|node| node.value.as_ref()),
            )
        })
        .map(|id| (id, "__value__".to_owned()))
}

/// The child of `id` in `tree` that shows `field`, the field of column
/// `key` that `other` holds on `id` and `tree` does not, or `None`.
///
/// In `tree` it is the only child of that column, childless, carrying
/// nothing beyond its value (no discriminator, position or annotations, and
/// no fields beside a value), and its value is `field`. Where `other` holds
/// that child too, under its field, it carries nothing beyond its value
/// there either; and where `other` is the view put was given
/// (`other_is_view`), its value there is `field` as well, since a value the
/// view holds on it would otherwise be lost. Where `other` is the view get
/// shows of the candidate, the value it holds there is get's, hidden under
/// the field, which shows what the view's child shows. A child that carries
/// more, or whose view value is another, is a part of the view the field
/// does not show, and is not set aside.
fn folds<T: Shown>(
    tree: &T,
    other: &T,
    id: u32,
    key: &str,
    field: &Value,
    other_is_view: bool,
) -> Option<u32> {
    let mut named = tree
        .shown_children(id)
        .into_iter()
        .filter(|(_, column)| *column == key)
        .map(|(child, _)| child);
    let (Some(child), None) = (named.next(), named.next()) else {
        return None;
    };
    let bare = |within: &T, shows: bool| {
        within.shown_children(child).is_empty()
            && within.shown_node(child).is_some_and(|node| {
                node.discriminator.is_none()
                    && node.position.is_none()
                    && node.annotations.is_empty()
                    && (node.value.is_none() || node.extra_fields.is_empty())
                    && (!shows || asymmetric::value_equiv(&presented(node), field))
            })
    };
    (bare(tree, true) && (other.shown_node(child).is_none() || bare(other, other_is_view)))
        .then_some(child)
}

/// What a child holds in place of a value: put restores these and nothing
/// else of the node.
#[derive(Clone, Debug)]
struct Content {
    value: Option<FieldPresence>,
    fields: HashMap<String, Value>,
}

impl Content {
    fn of(node: &Node) -> Self {
        Self {
            value: node.value.clone(),
            fields: node.extra_fields.clone(),
        }
    }

    /// The content that presents `value` on a child that holds a record as
    /// its fields exactly when `fielded` says so.
    fn presenting(value: Value, fielded: bool) -> Self {
        match value {
            Value::Null => Self {
                value: Some(FieldPresence::Null),
                fields: HashMap::new(),
            },
            Value::Unknown(fields) if fielded => Self {
                value: None,
                fields,
            },
            value => Self {
                value: Some(FieldPresence::Present(value)),
                fields: HashMap::new(),
            },
        }
    }

    fn same(&self, other: &Self) -> bool {
        asymmetric::same_canonical_presence(self.value.as_ref(), other.value.as_ref())
            && asymmetric::same_canonical_fields(&self.fields, &other.fields)
    }

    fn put_on(&self, node: &mut Node) {
        node.value.clone_from(&self.value);
        node.extra_fields.clone_from(&self.fields);
    }
}

/// A field of a node that one child of the node holds in the view and that
/// the node's transforms may rewrite.
struct Coordinate {
    parent: u32,
    key: String,
    child: u32,
    /// Whether a serialization presents the parent's own field of that name
    /// and the child under one key.
    collapses: bool,
    /// Whether the child's own transforms write its value.
    own: bool,
    /// Whether the child is one the source held.
    held: bool,
    /// The value the view shows.
    shown: Value,
    /// The child's content in the view.
    on_child: Content,
    /// The recorded source content of a child the view has not moved.
    recorded: Option<Content>,
    /// How many candidates the coordinate can have.
    candidates_at_most: usize,
}

/// How many operations of `program`, in any branch, with an inverse write
/// `key`.
fn inverses_of(program: &[FieldTransform], key: &str) -> usize {
    program
        .iter()
        .map(|transform| match transform {
            FieldTransform::ApplyExpr {
                key: written,
                inverse: Some(_),
                ..
            }
            | FieldTransform::ComputeField {
                target_key: written,
                inverse: Some(_),
                ..
            } => usize::from(written == key),
            FieldTransform::PathTransform { path, inner } if path.is_empty() => {
                inverses_of(std::slice::from_ref(inner), key)
            }
            FieldTransform::Case { branches } => branches
                .iter()
                .map(|branch| inverses_of(&branch.transforms, key))
                .sum(),
            FieldTransform::ApplyExpr { inverse: None, .. }
            | FieldTransform::ComputeField { inverse: None, .. }
            | FieldTransform::PathTransform { .. }
            | FieldTransform::RenameField { .. }
            | FieldTransform::DropField { .. }
            | FieldTransform::AddField { .. }
            | FieldTransform::KeepFields { .. }
            | FieldTransform::MapReferences { .. } => 0,
        })
        .sum()
}

/// Whether a computation of `key` by `expr` reads `key` and nothing else.
fn computes_from_itself(key: &str, expr: &panproto_expr::Expr) -> bool {
    let names = panproto_expr::free_vars(expr);
    names.len() == 1 && names.iter().all(|name| &**name == key)
}

/// The keys the `ApplyExpr` operations of `program` rewrite, in any branch,
/// and the keys that computations with an inverse compute from themselves
/// where every other operation that may write the key is one of these.
pub fn rewritable_keys(program: &[FieldTransform], keys: &mut BTreeSet<String>) {
    let mut computed = BTreeSet::new();
    let mut written = BTreeSet::new();
    let mut every = false;
    writers(program, keys, &mut computed, &mut written, &mut every);
    if !every {
        keys.extend(computed.difference(&written).cloned());
    }
}

/// Collect the keys of `program`'s `ApplyExpr` operations into `rewritten`,
/// those its computations with an inverse compute from themselves into
/// `computed`, and those any other operation may write into `written`, with
/// `every` set where one may remove fields it does not name.
fn writers(
    program: &[FieldTransform],
    rewritten: &mut BTreeSet<String>,
    computed: &mut BTreeSet<String>,
    written: &mut BTreeSet<String>,
    every: &mut bool,
) {
    for transform in program {
        match transform {
            FieldTransform::ApplyExpr { key, .. } if key != "__value__" => {
                rewritten.insert(key.clone());
            }
            FieldTransform::PathTransform { path, inner } if path.is_empty() => {
                writers(
                    std::slice::from_ref(inner),
                    rewritten,
                    computed,
                    written,
                    every,
                );
            }
            FieldTransform::Case { branches } => {
                for branch in branches {
                    writers(&branch.transforms, rewritten, computed, written, every);
                }
            }
            FieldTransform::ComputeField {
                target_key,
                expr,
                inverse: Some(_),
                ..
            } if computes_from_itself(target_key, expr) => {
                computed.insert(target_key.clone());
            }
            FieldTransform::ApplyExpr { .. }
            | FieldTransform::PathTransform { .. }
            | FieldTransform::RenameField { .. }
            | FieldTransform::DropField { .. }
            | FieldTransform::AddField { .. }
            | FieldTransform::KeepFields { .. }
            | FieldTransform::ComputeField { .. }
            | FieldTransform::MapReferences { .. } => {
                let footprint = transform.footprint();
                *every |= footprint.writes_others;
                written.extend(footprint.writes);
            }
        }
    }
}

/// The recorded source content of `child`, when get recorded one and the
/// view still holds the child where get put it.
fn recorded_content(
    complement: &Complement,
    arcs: &Arcs<'_>,
    parent: u32,
    child: u32,
    node: &Node,
) -> Option<Content> {
    let value = complement.original_values.get(&child)?;
    if complement.original_parent.get(&child) != Some(&parent) {
        return None;
    }
    if let Some(position) = complement.view_positions.get(&child) {
        let (above, label) = arcs.into.get(&child)?;
        let unmoved = matches!(
            position,
            ViewPosition::Child { parent, edge, .. } if parent == above && edge == *label
        );
        if !unmoved {
            return None;
        }
    }
    let fields = match complement.original_extra_fields.get(&child) {
        Some(fields) => fields.clone(),
        None if value.is_some() && node.value.is_none() => HashMap::new(),
        None => node.extra_fields.clone(),
    };
    Some(Content {
        value: value.clone(),
        fields,
    })
}

/// The coordinates of `view`, whose source structure is `structure`, in
/// ascending parent and key.
///
/// A field that the view's parent holds itself is none: the child is then a
/// coordinate of its own, restored as the view shows it.
fn coordinates(
    view: &WInstance,
    complement: &Complement,
    plan: &RestrictPlan,
    structure: &WInstance,
    arcs: &Arcs<'_>,
) -> Vec<Coordinate> {
    let mut keys_of: HashMap<&Name, BTreeSet<String>> = HashMap::new();
    let mut parents: Vec<u32> = Vec::new();
    for (&id, node) in &structure.nodes {
        if !view.nodes.contains_key(&id) || complement.synthesized_nodes.contains(&id) {
            continue;
        }
        let keys = keys_of.entry(&node.anchor).or_insert_with(|| {
            let mut keys = BTreeSet::new();
            rewritable_keys(plan.program(&node.anchor), &mut keys);
            keys
        });
        if !keys.is_empty() {
            parents.push(id);
        }
    }
    if parents.is_empty() {
        return Vec::new();
    }
    parents.sort_unstable();
    let source_arcs = Arcs::new(structure);
    let mut found = Vec::new();
    for parent in parents {
        let mut by_column: BTreeMap<&str, Option<u32>> = BTreeMap::new();
        for (child, edge) in source_arcs.below(parent) {
            if *child != parent {
                by_column
                    .entry(column(edge))
                    .and_modify(|only| *only = None)
                    .or_insert(Some(*child));
            }
        }
        for key in &keys_of[&structure.nodes[&parent].anchor] {
            let Some(Some(child)) = by_column.get(key.as_str()).copied() else {
                continue;
            };
            let Some(node) = view.nodes.get(&child) else {
                continue;
            };
            if complement.synthesized_nodes.contains(&child) || !arcs.below(child).is_empty() {
                continue;
            }
            let collapses = arcs.collapses(parent, key, child);
            if collapses && view.nodes[&parent].extra_fields.contains_key(key) {
                continue;
            }
            found.push(Coordinate {
                parent,
                key: key.clone(),
                child,
                collapses,
                own: structure.nodes.get(&child).is_some_and(|node| {
                    plan.program(&node.anchor)
                        .iter()
                        .any(asymmetric::transforms_node_value)
                }),
                held: complement.original_parent.contains_key(&child),
                shown: presented(node),
                on_child: Content::of(node),
                recorded: recorded_content(complement, arcs, parent, child, node),
                candidates_at_most: inverses_of(
                    plan.program(&structure.nodes[&parent].anchor),
                    key,
                ) + 2,
            });
        }
    }
    found
}

/// What get of a tried source makes of a coordinate.
struct Outcome<'p> {
    /// The value it shows, when its transforms evaluate.
    value: Option<Value>,
    /// Whether the value is written onto the child.
    written: bool,
    /// Whether the value is left among the parent's fields.
    on_parent: bool,
    /// The operations that made the value out of the child's.
    rewrites: Vec<&'p FieldTransform>,
    /// Every operation with an inverse that ran on the key.
    inverted: Vec<&'p FieldTransform>,
    /// The child as the rule for its own transforms restores it.
    restored: Content,
}

/// A source put tries for some of the coordinates, with what get makes of
/// them.
struct Attempt<'p> {
    source: WInstance,
    /// The run of the transforms of each view node in the baseline.
    traces: HashMap<u32, asymmetric::TransformTrace>,
    /// What get makes of each coordinate tried, in the order tried.
    outcomes: Vec<Outcome<'p>>,
    /// The first refusal of a transform, if there is one.
    error: Option<RestrictError>,
}

/// An attempt with the contents the coordinates tried hold, in the order
/// tried.
struct Tried<'p> {
    contents: Vec<Content>,
    attempt: Attempt<'p>,
    /// Whether a value is reproduced only by one of equal canonical bytes,
    /// as in the source that decides which coordinates are edited; by an
    /// equivalent one otherwise.
    exactly: bool,
}

/// What get's runs make of `coordinate`: `run` is the run of its parent's
/// transforms, one of `runs`, and `restored` the child as the rule for its
/// own transforms restores it.
fn outcome<'p>(
    coordinate: &Coordinate,
    run: &NodeRun<'p>,
    runs: &TreeRuns<'_, 'p>,
    child: &Node,
    restored: Content,
) -> Outcome<'p> {
    let field = run
        .child_fields
        .iter()
        .find(|field| field.key == coordinate.key && field.child == coordinate.child);
    let (value, written, rewrites) = match field {
        Some(ChildField {
            result: ChildFieldResult::Written(value),
            rewrites,
            ..
        }) => (Some(value.clone()), true, rewrites.clone()),
        Some(ChildField {
            result: ChildFieldResult::OnParent(value),
            rewrites,
            ..
        }) if coordinate.collapses => (Some(value.clone()), false, rewrites.clone()),
        _ => (
            run.shown
                .get(&coordinate.key)
                .filter(|_| coordinate.collapses)
                .cloned(),
            false,
            Vec::new(),
        ),
    };
    let on_parent = value.is_some() && !written;
    let evaluated = run.error.is_none() && !run.failing.contains(&coordinate.key);
    let value = match value {
        _ if !evaluated => None,
        Some(value) => Some(value),
        None => {
            let own = runs.run(coordinate.child);
            own.error.is_none().then(|| {
                let mut child = child.clone();
                child.value = own.value;
                child.extra_fields = own.shown;
                presented(&child)
            })
        }
    };
    Outcome {
        value,
        written,
        on_parent,
        rewrites,
        inverted: field
            .map(|field| field.inverted.clone())
            .unwrap_or_default(),
        restored,
    }
}

fn same_contents(a: &[Content], b: &[Content]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b))
}

/// The trees an attempt runs in: the source structure and the view, whole
/// or cut down to the subtree of one parent, with the coordinates they hold.
struct World<'w> {
    structure: Cow<'w, WInstance>,
    view: Cow<'w, WInstance>,
    /// The view nodes whose transforms an attempt runs, ascending.
    ids: Cow<'w, [u32]>,
    /// The children of the coordinates the world holds.
    children: Cow<'w, BTreeSet<u32>>,
    /// The coordinates the world holds, with the contents they hold where
    /// an attempt does not try them.
    held: Vec<(usize, Content)>,
    /// The whole source structure at the first contents tried, and the
    /// source restored from it, which the graph builtins of a subtree's runs
    /// on the source and on the restored source read where they name a node
    /// the subtree does not hold; none for the whole tree.
    outside: Option<Outside<'w>>,
}

/// What the programs of a tree read of elements named otherwise than as
/// `"self"` ([`panproto_inst::FieldFootprint`]).
#[derive(Default)]
struct ById {
    /// Whether any expression reads such an element.
    any: bool,
    /// The nodes, named by literal ids, whose children's fields are read.
    below: BTreeSet<u32>,
    /// Whether the children's fields of any node may be read.
    below_any: bool,
}

/// The whole tree a subtree's runs read around it ([`World::outside`]).
#[derive(Clone, Copy)]
struct Outside<'w> {
    source: &'w panproto_inst::OutsideTree<'w>,
    restored: &'w panproto_inst::OutsideTree<'w>,
}

/// What the elements of a tree read by id, with the tree's parents.
struct ByIdReads {
    /// What every element reads.
    all: ById,
    /// The parent of each node.
    parents: HashMap<u32, u32>,
    /// Whether an element whose fields may be read and that runs a program
    /// reads the children's fields of any node.
    runners_below_any: bool,
    /// The nodes whose children's fields such elements read.
    named_by_runners: BTreeSet<u32>,
}

/// What the search by parts comes to.
enum ByParts {
    /// The source every part accepted, admitted whole.
    Admitted(Box<WInstance>),
    /// A part accepted nothing.
    Refused,
    /// The parts cannot be cut apart, or their source is not admitted whole.
    Together,
}

/// What one search runs over: the trees, the coordinates of a part, the
/// first source tried, and which of the sources it tries it admits.
struct Scope<'s, 'a> {
    world: &'s World<'s>,
    part: &'s [usize],
    base: &'s Tried<'a>,
    admits: &'s dyn Fn(&Tried<'a>) -> bool,
}

/// Classes of slots, a slot being a field of an element, joined by the
/// operations that read or write them together.
#[derive(Default)]
struct Classes {
    slot: HashMap<(u32, String), usize>,
    above: Vec<usize>,
}

impl Classes {
    fn index(&mut self, element: u32, field: &str) -> usize {
        let key = (element, field.to_owned());
        if let Some(&at) = self.slot.get(&key) {
            return at;
        }
        let at = self.above.len();
        self.above.push(at);
        self.slot.insert(key, at);
        at
    }

    fn root(&mut self, mut at: usize) -> usize {
        while self.above[at] != at {
            self.above[at] = self.above[self.above[at]];
            at = self.above[at];
        }
        at
    }

    fn join(&mut self, slots: impl IntoIterator<Item = usize>) {
        let mut slots = slots.into_iter();
        let Some(first) = slots.next() else {
            return;
        };
        let first = self.root(first);
        for slot in slots {
            let slot = self.root(slot);
            self.above[slot] = first;
        }
    }
}

impl Content {
    /// A digest of the content, of the canonical bytes [`Self::same`]
    /// compares: equal for contents that are the same.
    fn digest(&self, into: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        match &self.value {
            None => 0_u8.hash(into),
            Some(FieldPresence::Present(value)) => {
                1_u8.hash(into);
                value.canonical_bytes().hash(into);
            }
            Some(FieldPresence::Null) => 2_u8.hash(into),
            Some(FieldPresence::Absent) => 3_u8.hash(into),
        }
        let fields: BTreeMap<&String, Vec<u8>> = self
            .fields
            .iter()
            .map(|(key, value)| (key, value.canonical_bytes()))
            .collect();
        for (key, value) in &fields {
            key.hash(into);
            value.hash(into);
        }
    }
}

/// A digest of `contents`, with which the sources a search has tried are
/// found again.
fn digest(contents: &[Content]) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for content in contents {
        content.digest(&mut hasher);
    }
    hasher.finish()
}

/// The search for the source of a view.
pub struct Search<'a> {
    lens: &'a Lens,
    view: &'a WInstance,
    complement: &'a Complement,
    plan: &'a RestrictPlan,
    /// The arcs of the view.
    arcs: Arcs<'a>,
    /// The source with its recorded fields, each coordinate's child as the
    /// view holds it.
    structure: WInstance,
    /// The arcs of the source structure by parent, as indices.
    structure_below: HashMap<u32, Vec<usize>>,
    /// The names of each node's children in the source structure.
    columns: HashMap<u32, BTreeSet<String>>,
    coordinates: Vec<Coordinate>,
    /// The view nodes put restores, ascending.
    ids: Vec<u32>,
    /// The children of the coordinates.
    children: BTreeSet<u32>,
    /// How many node runs the attempts have made.
    #[cfg(test)]
    runs: std::cell::Cell<usize>,
    /// Whether every coordinate is searched together on the whole tree, the
    /// search by parts left out.
    #[cfg(test)]
    together: std::cell::Cell<bool>,
    /// How many sources the searches have tried.
    #[cfg(test)]
    sources: std::cell::Cell<usize>,
    /// For each search, the sources it tried and the most definition 7.3
    /// or 7.4 lets it try.
    #[cfg(test)]
    searches: std::cell::RefCell<Vec<(usize, usize)>>,
    /// The most sources a search may try, in place of definition 7.3's.
    #[cfg(test)]
    most: std::cell::Cell<Option<usize>>,
}

impl<'a> Search<'a> {
    /// The search for the source of `view`.
    ///
    /// # Errors
    ///
    /// A structural refusal of the restoration.
    pub fn new(
        lens: &'a Lens,
        view: &'a WInstance,
        complement: &'a Complement,
        plan: &'a RestrictPlan,
    ) -> Result<Self, LensError> {
        let structure = asymmetric::restored_structure(lens, view, complement)?;
        let arcs = Arcs::new(view);
        let mut columns: HashMap<u32, BTreeSet<String>> = HashMap::new();
        let mut structure_below: HashMap<u32, Vec<usize>> = HashMap::new();
        for (at, (parent, _, edge)) in structure.arcs.iter().enumerate() {
            columns
                .entry(*parent)
                .or_default()
                .insert(column(edge).to_owned());
            structure_below.entry(*parent).or_default().push(at);
        }
        let coordinates = coordinates(view, complement, plan, &structure, &arcs);
        let mut ids: Vec<u32> = view
            .nodes
            .keys()
            .copied()
            .filter(|id| !complement.synthesized_nodes.contains(id))
            .collect();
        ids.sort_unstable();
        let children = coordinates.iter().map(|c| c.child).collect();
        Ok(Self {
            lens,
            view,
            complement,
            plan,
            arcs,
            structure,
            structure_below,
            columns,
            coordinates,
            ids,
            children,
            #[cfg(test)]
            runs: std::cell::Cell::new(0),
            #[cfg(test)]
            together: std::cell::Cell::new(false),
            #[cfg(test)]
            sources: std::cell::Cell::new(0),
            #[cfg(test)]
            searches: std::cell::RefCell::new(Vec::new()),
            #[cfg(test)]
            most: std::cell::Cell::new(None),
        })
    }

    /// The coordinates split into parts searched apart.
    ///
    /// A slot is a field of an element of the source structure, a
    /// coordinate's slot its key at its parent. The fields of an element are
    /// those it and its children hold and those its program may write. An
    /// operation of an element's program, or its survival predicate, joins
    /// the slots of the fields its names bind
    /// ([`panproto_inst::FieldFootprint::fields_read`]) with those it may write,
    /// where it reads anything; one that reads `self`, or removes unnamed
    /// fields depending on a field, joins every field of the element. A field
    /// read that a structural child holds joins every coordinate below that
    /// child, whose values the child's binding is made of. An operation that
    /// reads the instance through a graph builtin sees the fields of
    /// elements, not their values: it joins the coordinates whose children
    /// hold a record as fields, and those of parents holding fields of their
    /// own, which their restoration writes. Every coordinate is in one part
    /// where the source schema declares a uniqueness key, which compares
    /// elements. The parts are the classes of the coordinates' slots, each
    /// ascending, in the order of their first coordinates.
    fn partition(&self) -> Vec<Vec<usize>> {
        let count = self.coordinates.len();
        if count == 0 {
            return Vec::new();
        }
        let keyed = self.lens.src_schema.declarations.keys.values().any(|keys| {
            keys.iter().any(|key| {
                matches!(
                    key.role,
                    panproto_schema::KeyRole::Primary
                        | panproto_schema::KeyRole::Unique
                        | panproto_schema::KeyRole::Identifier
                )
            })
        });
        if keyed {
            return vec![(0..count).collect()];
        }
        let mut classes = Classes::default();
        let slots: Vec<usize> = self
            .coordinates
            .iter()
            .map(|coordinate| classes.index(coordinate.parent, &coordinate.key))
            .collect();
        let visible: Vec<usize> = (0..count)
            .filter(|&at| self.visible(at))
            .map(|at| slots[at])
            .collect();
        let mut ids: Vec<u32> = self.structure.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            self.join_element(id, &mut classes, &slots, &visible);
        }
        let mut parts: Vec<Vec<usize>> = Vec::new();
        let mut part_of: HashMap<usize, usize> = HashMap::new();
        for (at, &slot) in slots.iter().enumerate() {
            let root = classes.root(slot);
            let part = *part_of.entry(root).or_insert_with(|| {
                parts.push(Vec::new());
                parts.len() - 1
            });
            parts[part].push(at);
        }
        parts
    }

    /// Join the slots the program and survival predicate of element `id`
    /// read and write together ([`Self::partition`]); `slots` are the
    /// coordinates' slots and `visible` those a graph builtin sees.
    fn join_element(&self, id: u32, classes: &mut Classes, slots: &[usize], visible: &[usize]) {
        let node = &self.structure.nodes[&id];
        let program = self.plan.program(&node.anchor);
        let predicate = self.lens.compiled.conditional_survival.get(&node.anchor);
        if program.is_empty() && predicate.is_none() {
            return;
        }
        let mut columns: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for &at in self.structure_below.get(&id).map_or(&[][..], Vec::as_slice) {
            let (_, child, edge) = &self.structure.arcs[at];
            if *child != id {
                columns
                    .entry(column(edge).to_owned())
                    .or_default()
                    .push(*child);
            }
        }
        let footprints: Vec<panproto_inst::FieldFootprint> = program
            .iter()
            .map(FieldTransform::footprint)
            .chain(predicate.map(panproto_inst::FieldFootprint::of_predicate))
            .collect();
        let written: BTreeSet<&String> = footprints.iter().flat_map(|f| &f.writes).collect();
        let present = |name: &str| {
            node.extra_fields.contains_key(name)
                || columns.contains_key(name)
                || written.contains(&name.to_owned())
        };
        for footprint in &footprints {
            let everything =
                footprint.reads_element || (footprint.writes_others && !footprint.reads.is_empty());
            let mut fields: BTreeSet<String> = if everything {
                node.extra_fields
                    .keys()
                    .chain(columns.keys())
                    .cloned()
                    .collect()
            } else {
                footprint.fields_read(&present)
            };
            if fields.is_empty() && !footprint.reads_instance {
                continue;
            }
            let read = fields.clone();
            fields.extend(footprint.writes.iter().cloned());
            let mut joined: Vec<usize> = fields
                .iter()
                .map(|field| classes.index(id, field))
                .collect();
            for field in &read {
                for &child in columns.get(field).map_or(&[][..], Vec::as_slice) {
                    if self.structure_below.contains_key(&child) {
                        joined.extend(self.coordinates_below(child, slots));
                    }
                }
            }
            if footprint.reads_instance {
                joined.extend(visible.iter().copied());
            }
            classes.join(joined);
        }
    }

    /// Whether element `id` has a program or a survival predicate.
    fn runs_at(&self, id: u32) -> bool {
        self.structure.nodes.get(&id).is_some_and(|node| {
            !self.plan.program(&node.anchor).is_empty()
                || self
                    .lens
                    .compiled
                    .conditional_survival
                    .contains_key(&node.anchor)
        })
    }

    /// What the program and survival predicate of `anchor` read of elements
    /// they name otherwise than as `"self"`.
    fn by_id_at(&self, anchor: &Name) -> ById {
        let footprints = self
            .plan
            .program(anchor)
            .iter()
            .map(FieldTransform::footprint)
            .chain(
                self.lens
                    .compiled
                    .conditional_survival
                    .get(anchor)
                    .map(panproto_inst::FieldFootprint::of_predicate),
            );
        let mut reads = ById::default();
        for footprint in footprints {
            reads.any |= footprint.by_id.any;
            reads.below.extend(footprint.by_id.fields_below);
            reads.below_any |= footprint.by_id.fields_below_any;
        }
        reads
    }

    /// What the elements of the source structure read by id, and around
    /// which parents a part searched in the subtree may read what the whole
    /// tree would show otherwise ([`Self::reads_around`]).
    fn by_id(&self) -> ByIdReads {
        let anchors: BTreeSet<&Name> = self.structure.nodes.values().map(|n| &n.anchor).collect();
        let at: HashMap<&Name, ById> = anchors
            .into_iter()
            .map(|anchor| (anchor, self.by_id_at(anchor)))
            .collect();
        let mut all = ById::default();
        for reads in at.values() {
            all.any |= reads.any;
            all.below.extend(reads.below.iter().copied());
            all.below_any |= reads.below_any;
        }
        let mut parents = HashMap::new();
        let mut runners_below_any = false;
        let mut named_by_runners = BTreeSet::new();
        if all.any {
            for (parent, child, _) in &self.structure.arcs {
                if parent == child {
                    continue;
                }
                parents.insert(*child, *parent);
                let shown = all.below_any || all.below.contains(parent);
                if shown && self.runs_at(*child) {
                    let reads = &at[&self.structure.nodes[child].anchor];
                    runners_below_any |= reads.below_any;
                    named_by_runners.extend(reads.below.iter().copied());
                }
            }
        }
        ByIdReads {
            all,
            parents,
            runners_below_any,
            named_by_runners,
        }
    }

    /// Whether a graph builtin can see a content coordinate `at` may take:
    /// one of its candidates, its recorded content, its content in the view
    /// and its child's in the source structure, holds a record as fields,
    /// which a builtin reaching the child returns, or its parent holds fields
    /// of its own, which restoration may make of them. A builtin returns
    /// ids, anchors and fields, never a value, so a coordinate whose every
    /// content is a value is seen by none.
    fn visible(&self, at: usize) -> bool {
        let coordinate = &self.coordinates[at];
        let in_structure = self.structure.nodes.get(&coordinate.child);
        let fielded = coordinate
            .recorded
            .iter()
            .chain(std::iter::once(&coordinate.on_child))
            .any(|content| content.value.is_none())
            || in_structure
                .is_some_and(|node| node.value.is_none() || !node.extra_fields.is_empty());
        let holding = |tree: &WInstance| {
            tree.nodes
                .get(&coordinate.parent)
                .is_some_and(|node| !node.extra_fields.is_empty())
        };
        fielded || holding(&self.structure) || holding(self.view)
    }

    /// Whether a part whose coordinates are fields of `parent` alone, searched
    /// in the subtree of `parent` with the whole tree around it at the first
    /// contents tried, may read what the whole tree would show otherwise:
    /// where an expression may read the fields of an element outside the
    /// subtree that runs a program or predicate whose run may depend on the
    /// part's contents. Such an element is a proper ancestor of `parent`, or,
    /// where a builtin can see a coordinate of the part (`seen`), one whose
    /// expressions read the children's fields of a node they name by id, any
    /// node or one in the subtree.
    fn reads_around(&self, parent: u32, reads: &ByIdReads, seen: bool) -> bool {
        let shown = |id: u32| {
            reads
                .parents
                .get(&id)
                .is_some_and(|above| reads.all.below_any || reads.all.below.contains(above))
        };
        let mut at = parent;
        while let Some(&above) = reads.parents.get(&at) {
            if at != parent && self.runs_at(at) && shown(at) {
                return true;
            }
            at = above;
        }
        if !seen {
            return false;
        }
        if reads.runners_below_any {
            return true;
        }
        reads.named_by_runners.iter().any(|&named| {
            let mut at = named;
            loop {
                if at == parent {
                    return true;
                }
                match reads.parents.get(&at) {
                    Some(&above) => at = above,
                    None => return false,
                }
            }
        })
    }

    /// The slots of the coordinates whose children are below `node` in the
    /// source structure.
    fn coordinates_below(&self, node: u32, slots: &[usize]) -> Vec<usize> {
        let mut below = BTreeSet::from([node]);
        let mut pending = vec![node];
        while let Some(id) = pending.pop() {
            for &at in self.structure_below.get(&id).map_or(&[][..], Vec::as_slice) {
                let child = self.structure.arcs[at].1;
                if below.insert(child) {
                    pending.push(child);
                }
            }
        }
        self.coordinates
            .iter()
            .zip(slots)
            .filter(|(coordinate, _)| below.contains(&coordinate.child))
            .map(|(_, &slot)| slot)
            .collect()
    }

    /// The coordinates searched together, each part ascending.
    #[cfg(test)]
    fn parts(&self) -> Vec<Vec<usize>> {
        self.partition()
    }

    /// Each part with whether the search by parts searches it on the whole
    /// tree: its coordinates have several parents, or a run outside its
    /// subtree may depend on it.
    #[cfg(test)]
    fn exposure(&self) -> Vec<(Vec<usize>, bool)> {
        let reads = self.by_id();
        self.partition()
            .into_iter()
            .map(|part| {
                let parent = self.coordinates[part[0]].parent;
                let exposed = part.iter().any(|&at| self.coordinates[at].parent != parent)
                    || self.reads_around(parent, &reads, part.iter().any(|&at| self.visible(at)));
                (part, exposed)
            })
            .collect()
    }

    /// The child of coordinate `at`.
    #[cfg(test)]
    fn child_of(&self, at: usize) -> u32 {
        self.coordinates[at].child
    }

    /// The whole source structure and view.
    fn whole(&self) -> World<'_> {
        World {
            structure: Cow::Borrowed(&self.structure),
            view: Cow::Borrowed(self.view),
            ids: Cow::Borrowed(&self.ids),
            children: Cow::Borrowed(&self.children),
            held: Vec::new(),
            outside: None,
        }
    }

    /// The subtrees of `parent` in the source structure and the view, their
    /// coordinates holding `contents`, read with `outside` around them where
    /// it is given: none where the two do not hold the same view nodes below
    /// `parent`.
    fn world_below<'w>(
        &'w self,
        parent: u32,
        contents: &[Content],
        outside: Option<Outside<'w>>,
    ) -> Option<World<'w>> {
        let mut structure_ids = BTreeSet::from([parent]);
        let mut structure_arcs = Vec::new();
        let mut pending = vec![parent];
        while let Some(id) = pending.pop() {
            for &at in self.structure_below.get(&id).map_or(&[][..], Vec::as_slice) {
                let arc = &self.structure.arcs[at];
                structure_arcs.push(arc.clone());
                if structure_ids.insert(arc.1) {
                    pending.push(arc.1);
                }
            }
        }
        let mut view_ids = BTreeSet::from([parent]);
        let mut view_arcs = Vec::new();
        let mut pending = vec![parent];
        while let Some(id) = pending.pop() {
            for (child, edge) in self.arcs.below(id) {
                view_arcs.push((id, *child, (*edge).clone()));
                if view_ids.insert(*child) {
                    pending.push(*child);
                }
            }
        }
        let restored = |id: &&u32| !self.complement.synthesized_nodes.contains(*id);
        let ids: Vec<u32> = view_ids.iter().filter(restored).copied().collect();
        let held_in_view = structure_ids
            .iter()
            .filter(restored)
            .filter(|id| self.view.nodes.contains_key(*id));
        if !held_in_view.eq(ids.iter()) {
            return None;
        }
        let nodes_of = |tree: &WInstance, ids: &BTreeSet<u32>| -> HashMap<u32, Node> {
            ids.iter()
                .filter_map(|id| tree.nodes.get(id).map(|node| (*id, node.clone())))
                .collect()
        };
        let mut structure = WInstance::new(
            nodes_of(&self.structure, &structure_ids),
            structure_arcs,
            Vec::new(),
            parent,
            self.structure.nodes.get(&parent)?.anchor.clone(),
        );
        let view = WInstance::new(
            nodes_of(self.view, &view_ids),
            view_arcs,
            Vec::new(),
            parent,
            self.view.nodes.get(&parent)?.anchor.clone(),
        );
        let held: Vec<(usize, Content)> = (0..self.coordinates.len())
            .filter(|&at| structure_ids.contains(&self.coordinates[at].child))
            .map(|at| (at, contents[at].clone()))
            .collect();
        for (at, content) in &held {
            if let Some(node) = structure.nodes.get_mut(&self.coordinates[*at].child) {
                content.put_on(node);
            }
        }
        let children = held
            .iter()
            .map(|(at, _)| self.coordinates[*at].child)
            .collect();
        Some(World {
            structure: Cow::Owned(structure),
            view: Cow::Owned(view),
            ids: Cow::Owned(ids),
            children: Cow::Owned(children),
            held,
            outside,
        })
    }

    /// Try the source of `world` in which the coordinates of `part` hold
    /// `contents`.
    fn attempt(&self, world: &World<'_>, part: &[usize], contents: &[Content]) -> Attempt<'a> {
        let mut baseline = world.structure.as_ref().clone();
        self.place(part, contents, &mut baseline);
        let mut source = baseline.clone();
        let mut traces = HashMap::new();
        let mut error = None;
        let runs = world.outside.map_or_else(
            || TreeRuns::new(&baseline, self.plan),
            |outside| TreeRuns::with_outside(&baseline, outside.source, self.plan),
        );
        for &id in world.ids.iter() {
            let run = runs.run(id);
            #[cfg(test)]
            self.runs.set(self.runs.get() + 1);
            error = error.or(run.error);
            let trace = asymmetric::TransformTrace {
                operations: run.operations,
                fields: run.fields,
                value: run.value,
                columns: self.columns.get(&id).cloned().unwrap_or_default(),
            };
            if let Some(node) = source.nodes.get_mut(&id) {
                asymmetric::restore_traced_fields(
                    node,
                    &world.view.nodes[&id],
                    &trace,
                    self.complement.original_extra_fields.contains_key(&id)
                        || self.complement.identity.is_some(),
                );
            }
            traces.insert(id, trace);
        }
        asymmetric::invert_computations_on_child_scalars(
            &world.view,
            &traces,
            &world.children,
            &mut source.nodes,
        );
        let restored: Vec<Content> = part
            .iter()
            .map(|&at| Content::of(&source.nodes[&self.coordinates[at].child]))
            .collect();
        for (at, content) in &world.held {
            if let Some(node) = source.nodes.get_mut(&self.coordinates[*at].child) {
                content.put_on(node);
            }
        }
        self.place(part, contents, &mut source);
        let mut outcomes = Vec::with_capacity(part.len());
        let runs = world.outside.map_or_else(
            || TreeRuns::new(&source, self.plan),
            |outside| TreeRuns::with_outside(&source, outside.restored, self.plan),
        );
        let mut of_parent: Option<(u32, NodeRun<'a>)> = None;
        for (&at, restored) in part.iter().zip(restored) {
            let coordinate = &self.coordinates[at];
            let run = match of_parent.take() {
                Some((parent, run)) if parent == coordinate.parent => run,
                _ => {
                    #[cfg(test)]
                    self.runs.set(self.runs.get() + 1);
                    runs.run(coordinate.parent)
                }
            };
            let child = &source.nodes[&coordinate.child];
            outcomes.push(outcome(coordinate, &run, &runs, child, restored));
            of_parent = Some((coordinate.parent, run));
        }
        drop(runs);
        Attempt {
            source,
            traces,
            outcomes,
            error,
        }
    }

    /// Place `contents` on the children of the coordinates of `part` in
    /// `tree`.
    fn place(&self, part: &[usize], contents: &[Content], tree: &mut WInstance) {
        for (&at, content) in part.iter().zip(contents) {
            if let Some(node) = tree.nodes.get_mut(&self.coordinates[at].child) {
                content.put_on(node);
            }
        }
    }

    /// Whether get of a tried source, holding `content` at coordinate `at`,
    /// shows there what the view shows, `outcome` being what it makes of
    /// the coordinate.
    ///
    /// A field left among the parent's fields does not determine the child
    /// it shadows when the child is the source's, nothing of it is recorded,
    /// and the field was not made of the child's value or the child holds a
    /// record as its fields, which may have had a discriminator besides.
    fn reproduced(
        &self,
        at: usize,
        outcome: &Outcome<'_>,
        content: &Content,
        exactly: bool,
    ) -> bool {
        let coordinate = &self.coordinates[at];
        let undetermined = outcome.on_parent
            && coordinate.held
            && coordinate.recorded.is_none()
            && (outcome.rewrites.is_empty() || content.value.is_none());
        !undetermined
            && outcome.value.as_ref().is_some_and(|value| {
                same(value, &coordinate.shown)
                    || (!exactly && asymmetric::value_equiv(value, &coordinate.shown))
            })
    }

    /// The candidates for coordinate `at` after an attempt that made
    /// `outcome` of it, in order:
    ///
    /// 1. the value the view shows, carried back through the inverses of the
    ///    rewrites that ran;
    /// 2. the content the view holds;
    /// 3. the value the view shows carried back through the inverse of one
    ///    operation that ran on the key alone, the last first.
    ///
    /// A child whose own transforms write its value, and whose value the
    /// parent did not write, takes the value their rule restores in place of
    /// the first. Candidates equal to an earlier one are left out.
    fn candidates(&self, at: usize, outcome: &Outcome<'_>) -> Vec<Content> {
        let coordinate = &self.coordinates[at];
        let mut candidates: Vec<Content> = Vec::new();
        let mut offer = |content: Content| {
            if !candidates.iter().any(|known| known.same(&content)) {
                candidates.push(content);
            }
        };
        if coordinate.own && !outcome.written {
            offer(outcome.restored.clone());
            offer(coordinate.on_child.clone());
            return candidates;
        }
        let fielded = coordinate.recorded.as_ref().map_or_else(
            || coordinate.on_child.value.is_none(),
            |recorded| recorded.value.is_none(),
        );
        let content = |value: Value| {
            if same(&value, &coordinate.shown) {
                coordinate.on_child.clone()
            } else {
                Content::presenting(value, fielded)
            }
        };
        let beside = shown_fields(self.view, &self.arcs, coordinate.parent);
        let at = (&self.structure, coordinate.parent);
        let (carried, _) = carried_back(
            &outcome.rewrites,
            &coordinate.key,
            &coordinate.shown,
            beside.clone(),
            at,
        );
        offer(content(carried));
        offer(coordinate.on_child.clone());
        for rewrite in outcome.inverted.iter().rev() {
            let (alone, evaluated) = carried_back(
                std::slice::from_ref(rewrite),
                &coordinate.key,
                &coordinate.shown,
                beside.clone(),
                at,
            );
            if evaluated {
                offer(content(alone));
            }
        }
        candidates
    }

    /// The candidate after `holding` among those of coordinate `at`: the
    /// first when it holds none of them or the last.
    fn next_candidate(&self, at: usize, outcome: &Outcome<'_>, holding: &Content) -> Content {
        let candidates = self.candidates(at, outcome);
        let next = candidates
            .iter()
            .position(|candidate| candidate.same(holding))
            .map_or(0, |held| held + 1);
        candidates
            .get(next)
            .or_else(|| candidates.first())
            .cloned()
            .unwrap_or_else(|| self.coordinates[at].on_child.clone())
    }

    /// The first candidate of each coordinate of `edited` after `base`,
    /// with the contents of `base` elsewhere in `part`.
    fn first_candidates(
        &self,
        part: &[usize],
        base: &Tried<'_>,
        edited: &BTreeSet<usize>,
    ) -> Vec<Content> {
        part.iter()
            .map(|&at| {
                if edited.contains(&at) {
                    self.candidates(at, &base.attempt.outcomes[at])[0].clone()
                } else {
                    base.contents[at].clone()
                }
            })
            .collect()
    }

    /// The put-domain violations of a source tried for every coordinate.
    fn violations(&self, tried: &Tried<'a>) -> Vec<PutDomainError> {
        let mut replay = Replay::default();
        for (at, coordinate) in self.coordinates.iter().enumerate() {
            let outcome = &tried.attempt.outcomes[at];
            let reproduced = self.reproduced(at, outcome, &tried.contents[at], tried.exactly);
            if coordinate.collapses {
                replay
                    .on_children
                    .entry(coordinate.parent)
                    .or_default()
                    .insert(coordinate.key.clone(), reproduced);
            }
            if !reproduced && !outcome.on_parent {
                replay.refused.insert(coordinate.child);
            }
        }
        asymmetric::value_violations(
            self.lens,
            self.view,
            self.complement,
            self.plan,
            &tried.attempt.source,
            &tried.attempt.traces,
            &replay,
        )
    }

    /// The coordinates of `part` that get of the tried source does not
    /// reproduce.
    fn missed(&self, part: &[usize], tried: &Tried<'a>) -> BTreeSet<usize> {
        part.iter()
            .zip(&tried.attempt.outcomes)
            .zip(&tried.contents)
            .filter(|((at, outcome), content)| {
                !self.reproduced(**at, outcome, content, tried.exactly)
            })
            .map(|((at, _), _)| *at)
            .collect()
    }

    /// The refusal of the view: the violations of the source in which the
    /// edited coordinates hold their first candidates, where its transforms
    /// evaluate, and of `base` otherwise.
    fn refusal(&self, base: &Tried<'a>, edited: &BTreeSet<usize>) -> Vec<PutDomainError> {
        let all: Vec<usize> = (0..self.coordinates.len()).collect();
        let first = self.tried(
            &self.whole(),
            &all,
            self.first_candidates(&all, base, edited),
        );
        let evaluates = first.attempt.error.is_none()
            && first.attempt.outcomes.iter().all(|o| o.value.is_some());
        let found = self.violations(if evaluates { &first } else { base });
        if !found.is_empty() {
            return found;
        }
        // Neither source names a violation of the clauses: name the first
        // coordinate the first of them does not reproduce.
        let missed = self.missed(&all, &first);
        let at = missed.first().copied().unwrap_or(0);
        vec![PutDomainError::TransformNotInvertible {
            elem: panproto_inst::ViewRef::Node(self.coordinates[at].child),
            field: self.coordinates[at].key.clone(),
        }]
    }

    /// The source of the view.
    ///
    /// The first source tried holds each coordinate at its recorded content,
    /// or at what the view shows where there is no record. A coordinate is
    /// edited when it has no record or get of that source does not reproduce
    /// it. With none edited, that source is the only one tried.
    ///
    /// Otherwise, with more than one part ([`Self::partition`]), each part
    /// with an edited coordinate is searched alone ([`Self::part_source`]),
    /// in the subtree of its parent where it has one parent, the other
    /// coordinates holding their first contents, and a source is accepted
    /// when the part's coordinates are reproduced. The view is refused when
    /// a part accepts nothing. The source in which every part holds what its
    /// search accepted is tried whole, and returned when it is admitted.
    /// Where the parts cannot be cut apart or that source is not admitted,
    /// and with one part, the coordinates are searched together, and the
    /// view is refused when that search admits nothing.
    ///
    /// # Errors
    ///
    /// The violations of the first source in which the edited coordinates
    /// hold their first candidates, or of the first source tried where the
    /// transforms do not evaluate on that one.
    fn source(&self) -> Result<WInstance, Vec<PutDomainError>> {
        let all: Vec<usize> = (0..self.coordinates.len()).collect();
        let contents: Vec<Content> = self
            .coordinates
            .iter()
            .map(|c| c.recorded.as_ref().unwrap_or(&c.on_child).clone())
            .collect();
        let mut base = Tried {
            attempt: self.attempt(&self.whole(), &all, &contents),
            contents,
            exactly: true,
        };
        if let Some(error) = base.attempt.error.take() {
            return Err(asymmetric::put_refusal_from_restrict(
                self.lens, self.view, error,
            ));
        }
        let missed = self.missed(&all, &base);
        let edited: BTreeSet<usize> = all
            .iter()
            .copied()
            .filter(|at| self.coordinates[*at].recorded.is_none() || missed.contains(at))
            .collect();
        if edited.is_empty() {
            let found = self.violations(&base);
            return if found.is_empty() {
                Ok(base.attempt.source)
            } else {
                Err(found)
            };
        }
        // Where every edited coordinate's first candidate is the content it
        // holds in the first source, the first round of every search tries
        // that source; where it is admitted, every search returns it.
        let unmoved = self
            .first_candidates(&all, &base, &edited)
            .iter()
            .zip(&base.contents)
            .all(|(first, held)| first.same(held));
        if unmoved && missed.is_empty() && self.violations(&base).is_empty() {
            return Ok(base.attempt.source);
        }
        let parts = self.partition();
        #[cfg(test)]
        let apart = !self.together.get();
        #[cfg(not(test))]
        let apart = true;
        if apart && parts.len() > 1 {
            match self.source_by_parts(&parts, &base, &edited) {
                ByParts::Admitted(found) => return Ok(*found),
                ByParts::Refused => return Err(self.refusal(&base, &edited)),
                ByParts::Together => {}
            }
        }
        let admits = |tried: &Tried<'a>| self.violations(tried).is_empty();
        let whole = self.whole();
        let scope = Scope {
            world: &whole,
            part: &all,
            base: &base,
            admits: &admits,
        };
        match self.part_source(&scope, &edited) {
            Some(found) => Ok(found.attempt.source),
            None => Err(self.refusal(&base, &edited)),
        }
    }

    /// The search by parts: the source every part accepted where it is
    /// admitted whole, a refusal where a part accepts nothing.
    fn source_by_parts(
        &self,
        parts: &[Vec<usize>],
        base: &Tried<'a>,
        edited: &BTreeSet<usize>,
    ) -> ByParts {
        let all: Vec<usize> = (0..self.coordinates.len()).collect();
        let whole = self.whole();
        let reads = self.by_id();
        let at_base = reads.all.any.then(|| {
            let mut tree = self.structure.clone();
            self.place(&all, &base.contents, &mut tree);
            tree
        });
        let source_outside = at_base.as_ref().map(panproto_inst::OutsideTree::new);
        let restored_outside = reads
            .all
            .any
            .then(|| panproto_inst::OutsideTree::new(&base.attempt.source));
        let outside = source_outside
            .as_ref()
            .zip(restored_outside.as_ref())
            .map(|(source, restored)| Outside { source, restored });

        let mut worlds: HashMap<u32, World<'_>> = HashMap::new();
        let mut contents = base.contents.clone();
        let accepts = |_: &Tried<'a>| true;
        let missed = self.missed(&all, base);
        for part in parts {
            let edited_here: BTreeSet<usize> = part
                .iter()
                .copied()
                .filter(|at| edited.contains(at))
                .collect();
            if edited_here.is_empty() {
                continue;
            }
            // A part whose coordinates the first source reproduces, each
            // edited one at its first candidate, is accepted by the first
            // round of its search, which tries that source.
            let unmoved = part.iter().all(|at| !missed.contains(at))
                && self
                    .first_candidates(part, base, &edited_here)
                    .iter()
                    .zip(part)
                    .all(|(first, &at)| first.same(&base.contents[at]));
            if unmoved {
                continue;
            }
            let parent = self.coordinates[part[0]].parent;
            let alone = part.iter().all(|&at| self.coordinates[at].parent == parent)
                && !self.reads_around(parent, &reads, part.iter().any(|&at| self.visible(at)));
            let world = if alone {
                match worlds.entry(parent) {
                    std::collections::hash_map::Entry::Occupied(entry) => &*entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let Some(world) = self.world_below(parent, &base.contents, outside) else {
                            return ByParts::Together;
                        };
                        &*entry.insert(world)
                    }
                }
            } else {
                &whole
            };
            let scope = Scope {
                world,
                part,
                base,
                admits: &accepts,
            };
            let Some(found) = self.part_source(&scope, &edited_here) else {
                return ByParts::Refused;
            };
            for (&at, content) in part.iter().zip(found.contents) {
                contents[at] = content;
            }
        }
        let tried = self.tried(&whole, &all, contents);
        let admitted = tried.attempt.error.is_none()
            && self.missed(&all, &tried).is_empty()
            && self.violations(&tried).is_empty();
        if admitted {
            ByParts::Admitted(Box::new(tried.attempt.source))
        } else {
            ByParts::Together
        }
    }

    /// The source of the coordinates of the part of `scope` that it admits,
    /// found with the coordinates of `edited` counted as edited.
    ///
    /// Every edited coordinate takes its first candidate
    /// ([`Self::candidates`]). Then, in rounds, each edited coordinate that
    /// get of the last source does not reproduce takes its candidate under
    /// the rewrites that ran in that round after the one it holds (the first
    /// after the last); when get reproduces them all and the source is not
    /// admitted, they all do. A search ends with the first source admitted,
    /// when a round would try a source the search has tried, or after
    /// `(m + 2) e + 2` sources, the first among them, for `e` edited
    /// coordinates and at most `m` operations with an inverse writing one
    /// key. A search that admits nothing is followed by one that moves one
    /// coordinate a round, and tries at most `(m + 2) e (e + 1) + 2`.
    /// Coordinates that a tried source did not reproduce and that were not
    /// counted as edited are then counted so, and the searches start again,
    /// until there are none; then, once, with every coordinate of the part
    /// counted as edited.
    fn part_source(&self, scope: &Scope<'_, 'a>, edited: &BTreeSet<usize>) -> Option<Tried<'a>> {
        let mut edited = edited.clone();
        loop {
            let mut others = BTreeSet::new();
            for one_at_a_time in [false, true] {
                let found = self.search(scope, &edited, one_at_a_time, &mut others);
                if found.is_some() {
                    return found;
                }
            }
            if others.is_empty() {
                // Nothing was missed and nothing admitted: the coordinates
                // whose values the view shows as get gives them are tried
                // too, once.
                if edited.len() == scope.part.len() {
                    return None;
                }
                others.extend(scope.part.iter().copied());
            }
            edited.extend(others);
        }
    }

    /// One search over the candidates of `edited`, from the first source of
    /// `scope`: the source admitted, if there is one. With `one_at_a_time`, a
    /// round moves only the first coordinate that would move, in the order
    /// of the coordinates (ascending parent and key), and the search may try
    /// more sources ([`Self::most_sources`]). The search
    /// ends when a round would try a source it has tried: the next source is
    /// a function of the last, so it would try only sources it has tried.
    /// `others` takes the
    /// coordinates outside `edited` that a tried source did not reproduce.
    fn search(
        &self,
        scope: &Scope<'_, 'a>,
        edited: &BTreeSet<usize>,
        one_at_a_time: bool,
        others: &mut BTreeSet<usize>,
    ) -> Option<Tried<'a>> {
        #[cfg(test)]
        let before = self.sources.get();
        let found = self.rounds(scope, edited, one_at_a_time, others);
        #[cfg(test)]
        self.searches.borrow_mut().push((
            self.sources.get() - before,
            self.most_sources(edited, one_at_a_time),
        ));
        found
    }

    /// The most sources a search over the candidates of `edited` tries:
    /// `(m + 2) e + 2` (definition 7.3), and `(m + 2) e (e + 1) + 2` when it
    /// moves one coordinate a round (definition 7.4), for `e` edited
    /// coordinates whose keys at most `m` operations with an inverse write.
    fn most_sources(&self, edited: &BTreeSet<usize>, one_at_a_time: bool) -> usize {
        #[cfg(test)]
        if let Some(most) = self.most.get() {
            return most;
        }
        let widest = edited
            .iter()
            .map(|&at| self.coordinates[at].candidates_at_most)
            .max()
            .unwrap_or(2);
        let rounds = if one_at_a_time { edited.len() + 1 } else { 1 };
        widest * edited.len() * rounds + 2
    }

    /// The rounds of [`Self::search`]: each tries one source, the first the
    /// first source of the search, and checks it, until one is admitted, a
    /// round would try a source tried before, or the search has tried
    /// [`Self::most_sources`].
    fn rounds(
        &self,
        scope: &Scope<'_, 'a>,
        edited: &BTreeSet<usize>,
        one_at_a_time: bool,
        others: &mut BTreeSet<usize>,
    ) -> Option<Tried<'a>> {
        let Scope {
            world,
            part,
            base,
            admits,
        } = *scope;
        let mut last = self.tried(world, part, self.first_candidates(part, base, edited));
        let mut seen: HashMap<u64, Vec<Vec<Content>>> = HashMap::new();
        seen.entry(digest(&last.contents))
            .or_default()
            .push(last.contents.clone());
        let most = self.most_sources(edited, one_at_a_time);
        let mut tried = 1;
        loop {
            let missed = self.missed(part, &last);
            if missed.is_empty() && last.attempt.error.is_none() && admits(&last) {
                return Some(last);
            }
            if tried == most {
                return None;
            }
            others.extend(missed.difference(edited));
            let mut moving: BTreeSet<usize> = missed.intersection(edited).copied().collect();
            if moving.is_empty() {
                moving.clone_from(edited);
            }
            if one_at_a_time {
                moving = moving.into_iter().take(1).collect();
            }
            let next: Vec<Content> = part
                .iter()
                .enumerate()
                .map(|(index, &at)| {
                    if moving.contains(&at) {
                        self.next_candidate(
                            at,
                            &last.attempt.outcomes[index],
                            &last.contents[index],
                        )
                    } else {
                        last.contents[index].clone()
                    }
                })
                .collect();
            let tried_before = seen.entry(digest(&next)).or_default();
            if tried_before
                .iter()
                .any(|contents| same_contents(contents, &next))
            {
                return None;
            }
            tried_before.push(next.clone());
            last = self.tried(world, part, next);
            tried += 1;
        }
    }

    fn tried(&self, world: &World<'_>, part: &[usize], contents: Vec<Content>) -> Tried<'a> {
        #[cfg(test)]
        self.sources.set(self.sources.get() + 1);
        Tried {
            attempt: self.attempt(world, part, &contents),
            contents,
            exactly: false,
        }
    }
}

/// What the replay of a tried source gives at the coordinates of a view.
#[derive(Default)]
pub struct Replay {
    /// For each parent, the keys a serialized view may hold on a child, and
    /// whether get shows there what the view shows.
    pub on_children: HashMap<u32, BTreeMap<String, bool>>,
    /// The children that show what get does not give them.
    pub refused: BTreeSet<u32>,
}

/// The source of `view`, or every reason its values have none.
///
/// # Errors
///
/// The violations, in discovery order.
pub fn solve(
    lens: &Lens,
    view: &WInstance,
    complement: &Complement,
    plan: &RestrictPlan,
) -> Result<WInstance, Vec<PutDomainError>> {
    match Search::new(lens, view, complement, plan) {
        Ok(search) => search.source(),
        Err(LensError::PutDomain(error)) => Err(vec![*error]),
        Err(LensError::Restrict(error)) => {
            Err(asymmetric::put_refusal_from_restrict(lens, view, error))
        }
        Err(error) => Err(vec![PutDomainError::SurvivalPredicateRefused {
            elem: panproto_inst::ViewRef::Node(view.root),
            refusal: panproto_inst::PredicateRefusal::EvaluationFailed {
                message: error.to_string(),
            },
        }]),
    }
}

#[cfg(test)]
mod tests;
