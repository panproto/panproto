//! Fault injection into the candidates put proposes.
//!
//! Tests use it to check that the gate every route of put ends with is the
//! last step: with every candidate corrupted, a route returns only a source
//! `get` of which shows the view it was given, or refuses.
//!
//! Compiled in tests of this crate and under the `fault-injection` feature,
//! which a crate's tests enable to inject faults into the routes it builds
//! on `put`.

use std::cell::RefCell;

use panproto_inst::{GInstance, WInstance};

/// A corruption of a candidate tree source.
pub type Fault = fn(WInstance) -> WInstance;

/// A corruption of a candidate graph source.
pub type GraphFault = fn(GInstance) -> GInstance;

thread_local! {
    static FAULT: RefCell<Option<Fault>> = const { RefCell::new(None) };
    static GRAPH_FAULT: RefCell<Option<GraphFault>> = const { RefCell::new(None) };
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
