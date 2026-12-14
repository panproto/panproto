//! The node-link JSON protocol.
//!
//! A node-link JSON document is the node-link form of a graph instance: a
//! JSON object listing the graph's nodes and its edges, each by id (see
//! `panproto_inst::to_node_link_json`). It is read straight into a graph,
//! which it stays. Like the other generic text formats it carries data and
//! no schema of its own: a document is read under a schema built in code,
//! whose vertices its nodes are anchored to and whose edges its edges
//! instantiate, so the protocol constrains no vertex or edge kind. The
//! schema theory is the constrained multigraph and the instance theory
//! `ThGraphInstance`.

use std::collections::HashMap;
use std::hash::BuildHasher;

use panproto_gat::Theory;
use panproto_schema::Protocol;

use crate::theories;

/// Returns the node-link JSON protocol definition.
#[must_use]
pub fn protocol() -> Protocol {
    let mut protocol = Protocol {
        name: "nodelink".into(),
        schema_theory: "ThNodeLinkSchema".into(),
        instance_theory: "ThNodeLinkInstance".into(),
        ..Default::default()
    };
    crate::semantics::attach(&mut protocol);
    protocol
}

/// Register the component GATs for node-link JSON with a theory registry.
pub fn register_theories<S: BuildHasher>(registry: &mut HashMap<String, Theory, S>) {
    theories::register_constrained_graph_instance(
        registry,
        "ThNodeLinkSchema",
        "ThNodeLinkInstance",
    );
}
