//! The gate every route of tree put ends with.
//!
//! Put draws candidate sources from a generator (restoration of the view as
//! it is held, and of the view with the source children a serialization
//! hides given back), and returns one only once `get` of it, run as the
//! route hands the source back, shows the view the route was given:
//!
//! * a route that puts a tree compares the two views node by node;
//! * a route that puts JSON writes the source as JSON, reads it back as a
//!   caller would, and compares the JSON `get` of it shows with the view's
//!   JSON, both written by the target schema's writer.
//!
//! That is `PutGet` on every route of tree put and of JSON put, whatever
//! the generator proposes; graph put ends with its own check of the same
//! view equality, and table put and `EditLens::put_edit` end with neither. A
//! candidate whose `get` also gives back the complement put was given
//! reproduces the view and complement, and put returns such a candidate
//! before any other. Where the view was taken by `get` of a source that the
//! generator proposes and that no other source shares view and complement
//! with, put thus returns that source (`GetPut`); a view whose source the
//! generator never proposes is put as an edited one.

use std::collections::BTreeSet;

use panproto_inst::value::{FieldPresence, Value};
use panproto_inst::{PutDomainError, ViewRef, WInstance};
use panproto_schema::Protocol;

use crate::Lens;
use crate::asymmetric::Complement;
use crate::error::LensError;

/// How a route hands a source back and reads the view `get` shows of it.
pub(crate) enum Route<'a> {
    /// The tree put was given.
    Tree(&'a WInstance),
    /// The JSON put was given, read at the vertex `root` and written back
    /// by the target schema's writer; a candidate source is read back from
    /// its JSON under `source_protocol`, the protocol of the source schema.
    Json {
        source_protocol: &'a Protocol,
        root: &'a str,
        view: serde_json::Value,
    },
}

/// What the gate makes of a candidate.
struct Verdict {
    /// Why `get` of the candidate, as the route hands it back, does not show
    /// the view, or `None` where it does.
    put_get: Option<LensError>,
    /// Whether `get` of the candidate also gives back the complement.
    reproduces: bool,
}

/// The first candidate of `candidates` the gate admits on `route`, or why
/// none is.
///
/// A candidate that reproduces the view and complement comes first; then
/// the first whose `get` shows the view.
/// Where none passes, the refusal is `refused`, why the view as it is held
/// restores no source, where it does not, and otherwise why the last
/// candidate, that restoration, fails the gate.
pub(crate) fn admit(
    lens: &Lens,
    complement: &Complement,
    route: &Route<'_>,
    candidates: Vec<WInstance>,
    refused: Option<LensError>,
) -> Result<WInstance, LensError> {
    let mut shows_view: Option<WInstance> = None;
    let restored_none = refused.is_some();
    let mut refusal = refused;
    for candidate in candidates {
        let candidate = corrupted(candidate);
        let verdict = verdict(lens, complement, route, &candidate);
        match verdict.put_get {
            None if verdict.reproduces => return Ok(candidate),
            None => {
                if shows_view.is_none() {
                    shows_view = Some(candidate);
                }
            }
            Some(error) => {
                if !restored_none {
                    refusal = Some(error);
                }
            }
        }
    }
    shows_view.ok_or_else(|| {
        refusal.unwrap_or_else(|| LensError::ComplementMismatch {
            detail: "put proposed no source for the view".to_owned(),
        })
    })
}

/// `get` of `candidate` as `route` hands it back, against the view and
/// `complement`.
fn verdict(
    lens: &Lens,
    complement: &Complement,
    route: &Route<'_>,
    candidate: &WInstance,
) -> Verdict {
    let refused = |error: LensError| Verdict {
        put_get: Some(error),
        reproduces: false,
    };
    let (again, taken) = match crate::asymmetric::get(lens, candidate) {
        Ok(got) => got,
        Err(error) => return refused(error),
    };
    let put_get = match route {
        Route::Tree(view) => {
            use crate::lens_shape::{LensShape, TreeShape};
            let view_index = TreeShape::synth_index(view, complement);
            let again_index = TreeShape::synth_index(&again, &taken);
            tree_divergence(view, &view_index, &again, &again_index).map(|(id, field)| {
                crate::asymmetric::put_domain(PutDomainError::TransformNotInvertible {
                    elem: ViewRef::Node(id),
                    field,
                })
            })
        }
        Route::Json {
            source_protocol,
            root,
            view,
        } => json_divergence(lens, source_protocol, root, view, candidate),
    };
    let reproduces = put_get.is_none() && same_complement(complement, &taken);
    Verdict {
        put_get,
        reproduces,
    }
}

/// The first node of `view`, and field of it, at which `again` shows
/// something else, or `None`: the two views are equal as definition 10 of
/// the lens chapter of the book states it.
///
/// The nodes `get` synthesized are matched by their synthesis keys
/// (`view_index` and `again_index`), since each `get` numbers them afresh;
/// every other node by its id. Matched, the two views hold the same nodes,
/// but for a childless child that one holds where the other, and not the
/// one, holds a field of its parent under the child's column, and that
/// carries nothing beyond its value and shows the field's
/// ([`crate::child_fields::put_get_divergence`]); the same root and schema
/// root;
/// each node the same anchor, discriminator, position, shape and
/// annotations; each parent the same children in the same order, each under
/// the same column, but for those childless children; and the same fans.
/// Their values and fields are those
/// [`crate::child_fields::put_get_divergence`] finds no difference in, a
/// null value held as null and as the null value alike, and a record value
/// held as the node's value and as its fields alike.
fn tree_divergence(
    view: &WInstance,
    view_index: &panproto_inst::SynthIndex,
    again: &WInstance,
    again_index: &panproto_inst::SynthIndex,
) -> Option<(u32, String)> {
    let (view, again) = (presented_alike(view), presented_alike(again));
    let Some((view, again)) =
        crate::lens_shape::tree_normalized(&view, view_index, &again, again_index)
    else {
        return Some((view.root, "__synthesized__".to_owned()));
    };
    if let Some(found) = crate::child_fields::put_get_divergence(&view, &again, &BTreeSet::new()) {
        return Some(found);
    }
    if view.root != again.root {
        return Some((view.root, "__root__".to_owned()));
    }
    if view.schema_root != again.schema_root {
        return Some((view.root, "__schema_root__".to_owned()));
    }
    let column = |edge: &panproto_schema::Edge| {
        edge.name
            .as_deref()
            .unwrap_or_else(|| edge.tgt.as_str())
            .to_owned()
    };
    // A childless child of `tree` whose parent holds in `other` the field
    // the child shows, and in `tree` does not: one field, held by the child
    // in the one view and by its parent in the other.
    let folded = |tree: &WInstance, other: &WInstance, id: u32| -> bool {
        let leaf = !tree.arcs.iter().any(|(parent, _, _)| *parent == id);
        let holds = |within: &WInstance, parent: &u32, key: &str| {
            within
                .nodes
                .get(parent)
                .is_some_and(|node| node.extra_fields.contains_key(key))
        };
        leaf && tree.arcs.iter().any(|(parent, child, edge)| {
            *child == id
                && holds(other, parent, &column(edge))
                && !holds(tree, parent, &column(edge))
        })
    };
    let mut ids: Vec<u32> = view
        .nodes
        .keys()
        .chain(again.nodes.keys())
        .copied()
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut set_aside = BTreeSet::new();
    for &id in &ids {
        match (view.nodes.get(&id), again.nodes.get(&id)) {
            (Some(_), None) if folded(&view, &again, id) => {
                set_aside.insert(id);
            }
            (None, Some(_)) if folded(&again, &view, id) => {
                set_aside.insert(id);
            }
            (Some(put), Some(got)) => {
                if let Some(part) = node_parts_differ(put, got) {
                    return Some((id, part.to_owned()));
                }
            }
            _ => return Some((id, "__node__".to_owned())),
        }
    }
    let children = |tree: &WInstance| {
        let mut by_parent: std::collections::BTreeMap<u32, Vec<(u32, String)>> =
            std::collections::BTreeMap::new();
        for (parent, child, edge) in &tree.arcs {
            if !set_aside.contains(child) {
                by_parent
                    .entry(*parent)
                    .or_default()
                    .push((*child, column(edge)));
            }
        }
        by_parent
    };
    let (put_children, got_children) = (children(&view), children(&again));
    if let Some(parent) = put_children
        .keys()
        .chain(got_children.keys())
        .find(|parent| put_children.get(parent) != got_children.get(parent))
    {
        return Some((*parent, "__children__".to_owned()));
    }
    (view.fans != again.fans).then(|| (view.root, "__fans__".to_owned()))
}

/// The first part of a node, other than its value and fields, that two
/// views hold otherwise: its anchor, discriminator, position, shape or
/// annotations.
pub(crate) fn node_parts_differ(
    put: &panproto_inst::Node,
    got: &panproto_inst::Node,
) -> Option<&'static str> {
    if put.anchor != got.anchor {
        Some("__anchor__")
    } else if put.discriminator != got.discriminator {
        Some("__discriminator__")
    } else if put.position != got.position {
        Some("__position__")
    } else if put.shape != got.shape {
        Some("__shape__")
    } else if !crate::asymmetric::extra_fields_equiv(&put.annotations, &got.annotations) {
        Some("__annotations__")
    } else {
        None
    }
}

/// `tree` with every value present as the null value held as null, and
/// every record value of a node that holds no fields held as its fields, as
/// a view read from JSON holds it.
fn presented_alike(tree: &WInstance) -> WInstance {
    let mut tree = tree.clone();
    for node in tree.nodes.values_mut() {
        match &node.value {
            Some(FieldPresence::Present(Value::Null)) => node.value = Some(FieldPresence::Null),
            Some(FieldPresence::Present(Value::Unknown(fields)))
                if node.extra_fields.is_empty() =>
            {
                node.extra_fields = fields.clone();
                node.value = None;
            }
            _ => {}
        }
    }
    tree
}

/// Why `candidate`, written as JSON and read back under `protocol`, the
/// protocol of the source schema, at the candidate's schema root, is not
/// a source whose `get` is rooted at `root`, the vertex the view was read
/// at, and, written as JSON, is `view`, or `None` where it is.
fn json_divergence(
    lens: &Lens,
    protocol: &Protocol,
    root: &str,
    view: &serde_json::Value,
    candidate: &WInstance,
) -> Option<LensError> {
    let unwritable = |what: &str, error: String| LensError::ComplementMismatch {
        detail: format!("the source put restores {what}: {error}"),
    };
    let written = match panproto_inst::to_json(&lens.src_schema, candidate) {
        Ok(written) => written,
        Err(error) => return Some(unwritable("cannot be written as JSON", error.to_string())),
    };
    if !candidate.nodes.contains_key(&candidate.root) {
        return Some(unwritable("has no root", String::new()));
    }
    let read = match panproto_inst::parse_json(
        &lens.src_schema,
        protocol,
        &candidate.schema_root,
        &written,
    ) {
        Ok(read) => read,
        Err(error) => {
            return Some(unwritable(
                "does not read back from its JSON",
                error.to_string(),
            ));
        }
    };
    let again = match crate::asymmetric::get(lens, &read) {
        Ok((again, _)) => again,
        Err(error) => {
            return Some(unwritable(
                "read back from its JSON has no view",
                error.to_string(),
            ));
        }
    };
    if again.schema_root.as_str() != root {
        return Some(crate::asymmetric::put_domain(
            PutDomainError::TransformNotInvertible {
                elem: ViewRef::Node(read.root),
                field: "__schema_root__".to_owned(),
            },
        ));
    }
    let shown = match panproto_inst::to_json(&lens.tgt_schema, &again) {
        Ok(shown) => shown,
        Err(error) => {
            return Some(unwritable(
                "read back from its JSON has no view",
                error.to_string(),
            ));
        }
    };
    first_difference(view, &shown, String::new()).map(|at| {
        crate::asymmetric::put_domain(PutDomainError::TransformNotInvertible {
            elem: ViewRef::Node(read.root),
            field: at,
        })
    })
}

/// The path of the first place `shown` differs from `view`, or `None`.
fn first_difference(
    view: &serde_json::Value,
    shown: &serde_json::Value,
    at: String,
) -> Option<String> {
    use serde_json::Value as Json;
    match (view, shown) {
        (Json::Object(view), Json::Object(shown)) => {
            let keys: BTreeSet<&String> = view.keys().chain(shown.keys()).collect();
            keys.into_iter()
                .find_map(|key| match (view.get(key), shown.get(key)) {
                    (Some(view), Some(shown)) => {
                        first_difference(view, shown, format!("{at}/{key}"))
                    }
                    _ => Some(format!("{at}/{key}")),
                })
        }
        (Json::Array(view), Json::Array(shown)) if view.len() == shown.len() => view
            .iter()
            .zip(shown)
            .enumerate()
            .find_map(|(index, (view, shown))| {
                first_difference(view, shown, format!("{at}/{index}"))
            }),
        _ if view == shown => None,
        _ => Some(if at.is_empty() { "/".to_owned() } else { at }),
    }
}

/// Whether the complement `get` took of a candidate, `taken`, is
/// `complement`.
///
/// The two are compared as their serializations, every map in a fixed
/// order, field by field, leaving out the lens's identity envelope, which
/// put verified, and the legacy fingerprint of the source schema.
pub(crate) fn same_complement(complement: &Complement, taken: &Complement) -> bool {
    comparable(complement) == comparable(taken)
}

/// `complement` as compared: its serialization without the identity
/// envelope and the legacy fingerprint.
fn comparable(complement: &Complement) -> serde_json::Value {
    let mut value = serde_json::to_value(complement).unwrap_or(serde_json::Value::Null);
    if let Some(fields) = value.as_object_mut() {
        fields.remove("identity");
        fields.remove("source_fingerprint");
    }
    value
}

/// `candidate`, or, under fault injection, what the injected fault makes
/// of it.
fn corrupted(candidate: WInstance) -> WInstance {
    #[cfg(any(test, feature = "fault-injection"))]
    {
        crate::fault::apply(candidate)
    }
    #[cfg(not(any(test, feature = "fault-injection")))]
    {
        candidate
    }
}

/// The source put restores from `view` and `complement` reading the view
/// as it holds its fields, with no source child given back.
///
/// This is the candidate the restoration lemma is about. Where `view` and
/// `complement` are those `get` took of a source that satisfies its
/// schema's key, required-cell and fan declarations, `get` of this source
/// gives back both, which
/// is what the complement's records are for and what makes `GetPut` hold
/// wherever no other source shares the view and complement.
///
/// # Errors
///
/// The first put-domain violation of the view.
pub fn restore_as_held(
    lens: &Lens,
    view: &WInstance,
    complement: &Complement,
) -> Result<WInstance, LensError> {
    crate::asymmetric::restored_source(lens, view, complement).map_err(|found| {
        found.into_iter().next().map_or_else(
            || LensError::ComplementMismatch {
                detail: "the put domain refuses the view and names no violation".to_owned(),
            },
            crate::asymmetric::put_domain,
        )
    })
}

/// Whether `get`, taking `taken`, gives back `complement`, as the gate
/// compares them: field by field leaving out the identity envelope and the
/// legacy schema fingerprint.
#[must_use]
pub fn gives_back(complement: &Complement, taken: &Complement) -> bool {
    same_complement(complement, taken)
}

/// An error reading or writing a JSON view or source in [`put_serialized`].
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SerializedPutError {
    /// The view is not a JSON view the target schema reads, or the
    /// complement records no root to read it at.
    #[error("{0}")]
    Read(String),
    /// Aligning the view to the complement failed, or put refused it.
    #[error(transparent)]
    Lens(#[from] LensError),
    /// The source put restored cannot be written as JSON.
    #[error("{0}")]
    Write(String),
}

/// Put a view given as JSON, returning the restored source as JSON.
///
/// The view is read under the lens's target schema and `target_protocol`,
/// the protocol of the target schema, at the vertex the complement records
/// the root of the view `get` returned at; aligned to the complement
/// ([`align_view_to_complement`](crate::align_view_to_complement)); its
/// computed fields folded among their nodes' fields
/// ([`fold_computed_children_into_fields`](crate::fold_computed_children_into_fields));
/// and put. The source returned is one whose JSON, read back under the
/// source schema and `source_protocol`, the protocol of the source schema,
/// has a `get` whose JSON is the view's JSON as the target schema writes it:
/// this is the check every JSON put entry point of the bindings makes, since
/// each calls this function with the protocols its lens's two schemas name.
/// A lens may read its source and its view under different protocols.
///
/// # Errors
///
/// [`SerializedPutError::Read`] where the view does not read under the
/// target schema, [`SerializedPutError::Lens`] where the complement records
/// no root position, alignment fails or put refuses the view, and
/// [`SerializedPutError::Write`] where the source cannot be written as
/// JSON.
pub fn put_serialized(
    lens: &Lens,
    source_protocol: &Protocol,
    target_protocol: &Protocol,
    view: &serde_json::Value,
    complement: &Complement,
) -> Result<serde_json::Value, SerializedPutError> {
    let root = complement
        .view_positions
        .values()
        .find_map(|position| match position {
            panproto_inst::ViewPosition::Root { anchor } => Some(anchor.clone()),
            panproto_inst::ViewPosition::Child { .. } => None,
        })
        .ok_or(LensError::ViewAlignment(
            crate::view_alignment::ViewAlignmentError::PositionsNotRecorded,
        ))?;
    let parsed = panproto_inst::parse_json(&lens.tgt_schema, target_protocol, &root, view)
        .map_err(|error| SerializedPutError::Read(format!("parse failed: {error}")))?;
    let written = panproto_inst::to_json(&lens.tgt_schema, &parsed).map_err(|error| {
        SerializedPutError::Read(format!("the view cannot be written: {error}"))
    })?;
    let aligned = crate::align_view_to_complement(lens, &parsed, complement)?;
    let folded = crate::fold_computed_children_into_fields(lens, &aligned, complement);
    let (source, _) = crate::asymmetric::put_with_identity_on(
        lens,
        &folded,
        complement,
        &lens.identity(panproto_inst::identity::ComplementShape::WType),
        panproto_inst::identity::IdentityPolicy::AllowLegacy,
        &Route::Json {
            source_protocol,
            root: &root,
            view: written,
        },
    )?;
    panproto_inst::to_json(&lens.src_schema, &source)
        .map_err(|error| SerializedPutError::Write(format!("to_json failed: {error}")))
}

/// Put a view given as JSON through a lens that is an isomorphism, with no
/// complement, returning the source as JSON.
///
/// The view is read under `target_protocol` at `root`, and the source is
/// returned once `get` of it, read back from its JSON under
/// `source_protocol`, shows the view's JSON.
///
/// # Errors
///
/// As [`put_serialized`], with [`crate::put_without_complement`]'s
/// refusals.
pub fn put_serialized_without_complement(
    lens: &Lens,
    source_protocol: &Protocol,
    target_protocol: &Protocol,
    root: &str,
    view: &serde_json::Value,
) -> Result<serde_json::Value, SerializedPutError> {
    let parsed = panproto_inst::parse_json(&lens.tgt_schema, target_protocol, root, view)
        .map_err(|error| SerializedPutError::Read(format!("parse failed: {error}")))?;
    let written = panproto_inst::to_json(&lens.tgt_schema, &parsed).map_err(|error| {
        SerializedPutError::Read(format!("the view cannot be written: {error}"))
    })?;
    let source = crate::asymmetric::put_without_complement(lens, &parsed)?;
    let source = corrupted(source);
    if let Some(error) = json_divergence(lens, source_protocol, root, &written, &source) {
        return Err(error.into());
    }
    panproto_inst::to_json(&lens.src_schema, &source)
        .map_err(|error| SerializedPutError::Write(format!("to_json failed: {error}")))
}
