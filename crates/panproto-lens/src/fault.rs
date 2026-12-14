//! Fault injection into the candidates put proposes.
//!
//! Tests use it to check that the gate tree put, graph put, table put and
//! JSON put end with is their last step: with every candidate corrupted, a
//! route returns only a source `get` of which shows the view it was given,
//! or refuses. An edit lens's `put_edit` is checked the same way, with the
//! source its translated edit gives corrupted.
//!
//! Compiled in tests of this crate and under the `fault-injection` feature,
//! which a crate's tests enable to inject faults into the routes it builds
//! on `put`.

use std::cell::RefCell;

use panproto_inst::{FInstance, GInstance, WInstance};

/// A corruption of a candidate tree source.
pub type Fault = fn(WInstance) -> WInstance;

/// A corruption of a candidate graph source.
pub type GraphFault = fn(GInstance) -> GInstance;

/// A corruption of a restored table source.
pub type TableFault = fn(FInstance) -> FInstance;

thread_local! {
    static FAULT: RefCell<Option<Fault>> = const { RefCell::new(None) };
    static GRAPH_FAULT: RefCell<Option<GraphFault>> = const { RefCell::new(None) };
    static TABLE_FAULT: RefCell<Option<TableFault>> = const { RefCell::new(None) };
    static EDIT_FAULT: RefCell<Option<Fault>> = const { RefCell::new(None) };
}

/// Run `body` with every source an edit lens's `put_edit` translates on
/// this thread passed through `fault` before its checks.
pub fn with_edit_fault<R>(fault: Fault, body: impl FnOnce() -> R) -> R {
    let previous = EDIT_FAULT.with(|slot| slot.borrow_mut().replace(fault));
    let result = body();
    EDIT_FAULT.with(|slot| *slot.borrow_mut() = previous);
    result
}

/// `source` passed through the edit fault injected on this thread.
pub(crate) fn apply_edit(source: WInstance) -> WInstance {
    match EDIT_FAULT.with(|slot| *slot.borrow()) {
        Some(fault) => fault(source),
        None => source,
    }
}

/// Run `body` with every source table put restores on this thread passed
/// through `fault` before its check.
pub fn with_table_fault<R>(fault: TableFault, body: impl FnOnce() -> R) -> R {
    let previous = TABLE_FAULT.with(|slot| slot.borrow_mut().replace(fault));
    let result = body();
    TABLE_FAULT.with(|slot| *slot.borrow_mut() = previous);
    result
}

/// `source` passed through the table fault injected on this thread.
pub(crate) fn apply_table(source: FInstance) -> FInstance {
    match TABLE_FAULT.with(|slot| *slot.borrow()) {
        Some(fault) => fault(source),
        None => source,
    }
}

/// Run `body` with every candidate source graph put proposes on this
/// thread passed through `fault` before its check.
pub fn with_graph_fault<R>(fault: GraphFault, body: impl FnOnce() -> R) -> R {
    let previous = GRAPH_FAULT.with(|slot| slot.borrow_mut().replace(fault));
    let result = body();
    GRAPH_FAULT.with(|slot| *slot.borrow_mut() = previous);
    result
}

/// `candidate` passed through the graph fault injected on this thread.
pub(crate) fn apply_graph(candidate: GInstance) -> GInstance {
    match GRAPH_FAULT.with(|slot| *slot.borrow()) {
        Some(fault) => fault(candidate),
        None => candidate,
    }
}

/// Run `body` with every candidate source put proposes on this thread
/// passed through `fault` before the gate sees it.
pub fn with_fault<R>(fault: Fault, body: impl FnOnce() -> R) -> R {
    let previous = FAULT.with(|slot| slot.borrow_mut().replace(fault));
    let result = body();
    FAULT.with(|slot| *slot.borrow_mut() = previous);
    result
}

/// `candidate` passed through the fault injected on this thread, if any.
pub(crate) fn apply(candidate: WInstance) -> WInstance {
    match FAULT.with(|slot| *slot.borrow()) {
        Some(fault) => fault(candidate),
        None => candidate,
    }
}

/// Faults the tests inject: each moves one part of a source.
pub mod faults {
    use panproto_inst::WInstance;
    use panproto_inst::value::{FieldPresence, Value};

    /// The lowest-numbered node holding an integer, its integer one more.
    #[must_use]
    pub fn moved_integer(mut source: WInstance) -> WInstance {
        let mut ids: Vec<u32> = source.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if let Some(node) = source.nodes.get_mut(&id)
                && let Some(FieldPresence::Present(Value::Int(n))) = &node.value
            {
                node.value = Some(FieldPresence::Present(Value::Int(n.wrapping_add(1))));
                break;
            }
        }
        source
    }

    /// The root holding a field of its own, `injected`, that no view shows.
    #[must_use]
    pub fn added_field(mut source: WInstance) -> WInstance {
        let root = source.root;
        if let Some(node) = source.nodes.get_mut(&root) {
            node.extra_fields.insert("injected".into(), Value::Int(1));
        }
        source
    }

    /// The lowest-numbered node of a graph holding an integer, its integer
    /// one more.
    #[must_use]
    pub fn moved_graph_integer(mut source: panproto_inst::GInstance) -> panproto_inst::GInstance {
        let mut ids: Vec<u32> = source.nodes().keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if let Some(node) = source.node_mut(id)
                && let Some(FieldPresence::Present(Value::Int(n))) = &node.value
            {
                node.value = Some(FieldPresence::Present(Value::Int(n.wrapping_add(1))));
                break;
            }
        }
        source
    }

    /// The first two children of one column of the lowest-numbered parent
    /// that has two, in each other's place in the parent's order.
    #[must_use]
    pub fn swapped_arcs(source: WInstance) -> WInstance {
        let column = |edge: &panproto_schema::Edge| {
            edge.name
                .as_deref()
                .unwrap_or_else(|| edge.tgt.as_str())
                .to_owned()
        };
        let mut seen: std::collections::BTreeMap<(u32, String), usize> =
            std::collections::BTreeMap::new();
        let mut pair: Option<(u32, usize, usize)> = None;
        for (at, (parent, _, edge)) in source.arcs.iter().enumerate() {
            if let Some(&first) = seen.get(&(*parent, column(edge))) {
                if pair.is_none_or(|(least, _, _)| *parent < least) {
                    pair = Some((*parent, first, at));
                }
            } else {
                seen.insert((*parent, column(edge)), at);
            }
        }
        let mut arcs = source.arcs;
        if let Some((_, first, second)) = pair {
            arcs.swap(first, second);
        }
        WInstance::new(
            source.nodes,
            arcs,
            source.fans,
            source.root,
            source.schema_root,
        )
    }

    /// The root holding a discriminator no view shows.
    #[must_use]
    pub fn forged_root_discriminator(mut source: WInstance) -> WInstance {
        let root = source.root;
        if let Some(node) = source.nodes.get_mut(&root) {
            node.discriminator = Some("forged".into());
        }
        source
    }

    /// The lowest-numbered item of a list of records (a node with children
    /// of its own whose parent holds two or more children of its column)
    /// holding a discriminator no view shows.
    #[must_use]
    pub fn forged_item_discriminator(mut source: WInstance) -> WInstance {
        let column = |edge: &panproto_schema::Edge| {
            edge.name
                .as_deref()
                .unwrap_or_else(|| edge.tgt.as_str())
                .to_owned()
        };
        let parents: std::collections::BTreeSet<u32> =
            source.arcs.iter().map(|(parent, _, _)| *parent).collect();
        let mut siblings: std::collections::BTreeMap<(u32, String), usize> =
            std::collections::BTreeMap::new();
        for (parent, _, edge) in &source.arcs {
            *siblings.entry((*parent, column(edge))).or_default() += 1;
        }
        let item = source
            .arcs
            .iter()
            .filter(|(parent, child, edge)| {
                parents.contains(child) && siblings[&(*parent, column(edge))] >= 2
            })
            .map(|(_, child, _)| *child)
            .min();
        if let Some(node) = item.and_then(|id| source.nodes.get_mut(&id)) {
            node.discriminator = Some("forged".into());
        }
        source
    }

    /// The highest-numbered node of a graph with no edges out of it and
    /// some into it, removed with the edges into it.
    #[must_use]
    pub fn dropped_graph_node(mut source: panproto_inst::GInstance) -> panproto_inst::GInstance {
        let mut ids: Vec<u32> = source.nodes().keys().copied().collect();
        ids.sort_unstable();
        let leaf = ids
            .into_iter()
            .rev()
            .find(|id| source.out_edges(*id).is_empty() && !source.in_edges(*id).is_empty());
        if let Some(leaf) = leaf {
            for edge in source.in_edges(leaf).to_vec() {
                let _ = source.remove_edge(edge);
            }
            let _ = source.remove_node(leaf);
        }
        source
    }

    /// The cell holding an integer of the lowest-numbered row that holds
    /// one, in ascending column, its integer one more.
    #[must_use]
    pub fn moved_table_integer(mut source: panproto_inst::FInstance) -> panproto_inst::FInstance {
        for id in source.row_ids() {
            let Some(row) = source.row_mut(id) else {
                continue;
            };
            let mut columns: Vec<&String> = row.keys().collect();
            columns.sort();
            let column = columns
                .into_iter()
                .find(|column| matches!(row[*column], Value::Int(_)))
                .cloned();
            if let Some(column) = column
                && let Some(Value::Int(n)) = row.get_mut(&column)
            {
                *n = n.wrapping_add(1);
                return source;
            }
        }
        source
    }

    /// The highest-numbered row of a table instance removed, with its
    /// pairs.
    #[must_use]
    pub fn dropped_row(mut source: panproto_inst::FInstance) -> panproto_inst::FInstance {
        if let Some(&id) = source.row_ids().last() {
            let _ = source.remove_row(id);
        }
        source
    }

    /// The highest-numbered edge of a graph removed.
    #[must_use]
    pub fn dropped_graph_edge(mut source: panproto_inst::GInstance) -> panproto_inst::GInstance {
        if let Some(edge) = source.edges_sorted().map(|(id, _)| id).last() {
            let _ = source.remove_edge(edge);
        }
        source
    }

    /// The lowest-numbered node of a graph holding a discriminator no view
    /// shows.
    #[must_use]
    pub fn forged_graph_discriminator(
        mut source: panproto_inst::GInstance,
    ) -> panproto_inst::GInstance {
        let least = source.nodes().keys().copied().min();
        if let Some(node) = least.and_then(|id| source.node_mut(id)) {
            node.discriminator = Some("forged".into());
        }
        source
    }

    /// The source with a schema root no view shows.
    #[must_use]
    pub fn forged_schema_root(mut source: WInstance) -> WInstance {
        source.schema_root = "forged".into();
        source
    }

    /// The source with a record's vertex below the root as its schema root.
    ///
    /// The vertex is that of the highest-numbered node other than the root
    /// with children of its own, one no view shows as its root.
    #[must_use]
    pub fn misplaced_schema_root(mut source: WInstance) -> WInstance {
        let root = source.root;
        let parents: std::collections::BTreeSet<u32> =
            source.arcs.iter().map(|(parent, _, _)| *parent).collect();
        let record = parents
            .iter()
            .rev()
            .find(|id| **id != root)
            .and_then(|id| source.nodes.get(id))
            .map(|node| node.anchor.clone());
        if let Some(anchor) = record {
            source.schema_root = anchor;
        }
        source
    }

    /// A leaf of the root folded into the root's field of its column.
    ///
    /// The leaf is the first childless child of the root, in arc order, that
    /// holds a value, is the only child of its column, and whose column the
    /// root holds no field under; it is removed with its arc, and the root
    /// holds its value as the field of that column.
    #[must_use]
    pub fn folded_leaf(mut source: WInstance) -> WInstance {
        let root = source.root;
        let Some((leaf, key, value)) = sole_leaves(&source, root)
            .into_iter()
            .filter(|(_, key)| {
                source
                    .nodes
                    .get(&root)
                    .is_some_and(|node| !node.extra_fields.contains_key(key))
            })
            .find_map(|(leaf, key)| {
                let value = match &source.nodes.get(&leaf)?.value {
                    Some(FieldPresence::Present(value)) => value.clone(),
                    Some(FieldPresence::Null) => Value::Null,
                    _ => return None,
                };
                Some((leaf, key, value))
            })
        else {
            return source;
        };
        source.nodes.remove(&leaf);
        source.arcs.retain(|(_, child, _)| *child != leaf);
        if let Some(node) = source.nodes.get_mut(&root) {
            node.extra_fields.insert(key, value);
        }
        WInstance::new(
            source.nodes,
            source.arcs,
            source.fans,
            source.root,
            source.schema_root,
        )
    }

    /// The root's field unfolded onto its leaf of that column.
    ///
    /// The field is that of the least column under which the root has one
    /// child, childless; it is removed, and the child holds its value as its
    /// own.
    #[must_use]
    pub fn unfolded_field(mut source: WInstance) -> WInstance {
        let root = source.root;
        let mut leaves = sole_leaves(&source, root);
        leaves.sort_by(|a, b| a.1.cmp(&b.1));
        let Some((leaf, value)) = leaves.into_iter().find_map(|(leaf, key)| {
            let value = source.nodes.get_mut(&root)?.extra_fields.remove(&key)?;
            Some((leaf, value))
        }) else {
            return source;
        };
        if let Some(node) = source.nodes.get_mut(&leaf) {
            node.value = Some(FieldPresence::Present(value));
        }
        source
    }

    /// The childless children of `parent` that are the only children of
    /// their column, in arc order, each with its column.
    fn sole_leaves(source: &WInstance, parent: u32) -> Vec<(u32, String)> {
        let column = |edge: &panproto_schema::Edge| {
            edge.name
                .as_deref()
                .unwrap_or_else(|| edge.tgt.as_str())
                .to_owned()
        };
        let parents: std::collections::BTreeSet<u32> =
            source.arcs.iter().map(|(parent, _, _)| *parent).collect();
        let mut by_column: std::collections::BTreeMap<String, Vec<u32>> =
            std::collections::BTreeMap::new();
        for (from, child, edge) in &source.arcs {
            if *from == parent {
                by_column.entry(column(edge)).or_default().push(*child);
            }
        }
        source
            .arcs
            .iter()
            .filter(|(from, child, _)| *from == parent && !parents.contains(child))
            .map(|(_, child, edge)| (*child, column(edge)))
            .filter(|(_, key)| {
                by_column
                    .get(key)
                    .is_some_and(|children| children.len() == 1)
            })
            .collect()
    }

    /// The highest-numbered childless node and the arc into it removed.
    #[must_use]
    pub fn dropped_child(mut source: WInstance) -> WInstance {
        let parents: std::collections::BTreeSet<u32> =
            source.arcs.iter().map(|(parent, _, _)| *parent).collect();
        let Some(&leaf) = source
            .arcs
            .iter()
            .map(|(_, child, _)| child)
            .filter(|child| !parents.contains(child))
            .max()
        else {
            return source;
        };
        source.nodes.remove(&leaf);
        source.arcs.retain(|(_, child, _)| *child != leaf);
        source
    }
}
