//! The gate every route of tree put ends with.
//!
//! Put draws candidate sources from a generator (restoration of the view as
//! it is held, and of the view with the source children a serialization
//! hides given back), and returns one only once `get` of it, run as the
//! route hands the source back, shows the view the route was given:
//!
//! * a route that puts a tree compares the two views node by node
//!   ([`crate::child_fields::put_get_divergence`]);
//! * a route that puts JSON writes the source as JSON, reads it back as a
//!   caller would, and compares the JSON `get` of it shows with the view's
//!   JSON, both written by the target schema's writer.
//!
//! That is `PutGet` on every route, whatever the generator proposes. A
//! candidate whose `get` also gives back the complement put was given, or,
//! for a complement taken without the records of the clauses that record
//! source children (C2, C3, C4), the same complement with those records
//! left out, reproduces the view and complement; put returns such a
//! candidate before any other, unless another source differing from it in
//! one unrecorded child that a field may be written over reproduces them as
//! well, in which case no put can give both back and put refuses. Where the
//! view was taken by `get` of a source that the generator proposes and that
//! no other source shares view and complement with, put thus returns that
//! source (`GetPut`); a view whose source the generator never proposes is
//! put as an edited one.

use std::collections::{BTreeSet, HashMap};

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
    /// The JSON put was given, written back by the target schema's writer,
    /// read under `protocol`.
    Json {
        protocol: &'a Protocol,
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
/// A candidate that reproduces the view and complement comes first, unless
/// a second source does too; then the first whose `get` shows the view.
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
            None if verdict.reproduces => {
                if let Some((child, key)) = second_source(lens, complement, route, &candidate) {
                    return Err(LensError::ComplementMismatch {
                        detail: format!(
                            "another source, whose child {child} under `{key}` holds another \
                             value, has the same view and complement, so put cannot tell which \
                             one the view was taken of"
                        ),
                    });
                }
                return Ok(candidate);
            }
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
            let synthesized = |complement: &Complement| -> BTreeSet<u32> {
                complement.synthesized_nodes.iter().copied().collect()
            };
            tree_divergence(view, &again, &synthesized(complement), &synthesized(&taken)).map(
                |(id, field)| {
                    crate::asymmetric::put_domain(PutDomainError::TransformNotInvertible {
                        elem: ViewRef::Node(id),
                        field,
                    })
                },
            )
        }
        Route::Json { protocol, view } => json_divergence(lens, protocol, view, candidate),
    };
    let reproduces = put_get.is_none() && same_complement(complement, &again, &taken);
    Verdict {
        put_get,
        reproduces,
    }
}

/// The first node of `view`, and field of it, at which `again` shows
/// something else, or `None`: the two hold the same nodes, but for a child
/// one holds where the other holds a field of its parent under the child's
/// column, and the same arcs between them, and
/// [`crate::child_fields::put_get_divergence`] finds no field or value that
/// differs, a null value held as null and as the null value alike. The
/// nodes `get` synthesized, in the view (`synthesized`) and in the view it
/// shows again (`resynthesized`), are left out.
fn tree_divergence(
    view: &WInstance,
    again: &WInstance,
    synthesized: &BTreeSet<u32>,
    resynthesized: &BTreeSet<u32>,
) -> Option<(u32, String)> {
    let (view, again) = (null_values_alike(view), null_values_alike(again));
    let either: BTreeSet<u32> = synthesized.union(resynthesized).copied().collect();
    if let Some(found) = crate::child_fields::put_get_divergence(&view, &again, &either) {
        return Some(found);
    }
    let folded = |tree: &WInstance, other: &WInstance, id: u32| -> bool {
        let leaf = !tree.arcs.iter().any(|(parent, _, _)| *parent == id);
        leaf && tree.arcs.iter().any(|(parent, child, edge)| {
            *child == id
                && other.nodes.get(parent).is_some_and(|node| {
                    node.extra_fields
                        .contains_key(edge.name.as_deref().unwrap_or_else(|| edge.tgt.as_str()))
                })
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
    for id in ids {
        let missing = match (view.nodes.contains_key(&id), again.nodes.contains_key(&id)) {
            (true, false) => !synthesized.contains(&id) && !folded(&view, &again, id),
            (false, true) => !resynthesized.contains(&id) && !folded(&again, &view, id),
            _ => false,
        };
        if missing {
            return Some((id, "__node__".to_owned()));
        }
    }
    let arcs = |tree: &WInstance, other: &WInstance| -> BTreeSet<(u32, u32, String)> {
        tree.arcs
            .iter()
            .filter(|(parent, child, _)| {
                other.nodes.contains_key(parent)
                    && other.nodes.contains_key(child)
                    && !either.contains(child)
            })
            .map(|(parent, child, edge)| {
                (
                    *parent,
                    *child,
                    edge.name
                        .as_deref()
                        .unwrap_or_else(|| edge.tgt.as_str())
                        .to_owned(),
                )
            })
            .collect()
    };
    arcs(&view, &again)
        .symmetric_difference(&arcs(&again, &view))
        .next()
        .map(|(_, child, _)| (*child, "__arc__".to_owned()))
}

/// `tree` with every value present as the null value held as null.
fn null_values_alike(tree: &WInstance) -> WInstance {
    let mut tree = tree.clone();
    for node in tree.nodes.values_mut() {
        if matches!(node.value, Some(FieldPresence::Present(Value::Null))) {
            node.value = Some(FieldPresence::Null);
        }
    }
    tree
}

/// Why `candidate`, written as JSON and read back under `protocol`, is not
/// a source whose `get`, written as JSON, is `view`, or `None` where it is.
fn json_divergence(
    lens: &Lens,
    protocol: &Protocol,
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
    let Some(root) = candidate.nodes.get(&candidate.root) else {
        return Some(unwritable("has no root", String::new()));
    };
    let read = match panproto_inst::parse_json(&lens.src_schema, protocol, &root.anchor, &written) {
        Ok(read) => read,
        Err(error) => {
            return Some(unwritable(
                "does not read back from its JSON",
                error.to_string(),
            ));
        }
    };
    let shown = match crate::asymmetric::get(lens, &read)
        .map_err(|error| error.to_string())
        .and_then(|(again, _)| {
            panproto_inst::to_json(&lens.tgt_schema, &again).map_err(|error| error.to_string())
        }) {
        Ok(shown) => shown,
        Err(error) => return Some(unwritable("read back from its JSON has no view", error)),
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

/// Whether the complement `get` took of a candidate, `taken`, with the view
/// `again`, is `complement`, or is it once the records of the clauses that
/// record source children are left out of it.
///
/// The two are compared as their serializations, every map in a fixed
/// order, field by field, leaving out the lens's identity envelope, which
/// put verified, and the legacy fingerprint of the source schema.
pub(crate) fn same_complement(
    complement: &Complement,
    again: &WInstance,
    taken: &Complement,
) -> bool {
    let given = comparable(complement);
    given == comparable(taken) || given == comparable(&without_child_records(again, taken))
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

/// The complement `taken`, of a source whose view is `view`, as a release
/// that does not record source children took it: a node's value only where
/// the view shows another, its fields only where the view shows others, and
/// the edge of an arc only into a node with children.
#[must_use]
pub fn without_child_records(view: &WInstance, taken: &Complement) -> Complement {
    let canonical_value = |value: &Option<FieldPresence>| serde_json::to_value(value).ok();
    let canonical_fields = |fields: &HashMap<String, Value>| {
        fields
            .iter()
            .map(|(key, value)| (key.clone(), serde_json::to_value(value).ok()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let mut earlier = taken.clone();
    earlier.original_values.retain(|id, held| {
        view.nodes
            .get(id)
            .is_some_and(|node| canonical_value(&node.value) != canonical_value(held))
    });
    earlier.original_extra_fields.retain(|id, held| {
        view.nodes
            .get(id)
            .is_some_and(|node| canonical_fields(&node.extra_fields) != canonical_fields(held))
    });
    let parents: BTreeSet<u32> = view.arcs.iter().map(|(parent, _, _)| *parent).collect();
    earlier
        .arc_edges
        .retain(|(_, child), _| parents.contains(child));
    earlier
}

/// A child of `candidate` and its key such that `candidate` with that
/// child's value moved to another value of its kind also reproduces the
/// view and `complement` on `route`, or `None`.
///
/// The children moved are the childless ones holding a scalar whose content
/// the complement records nothing of, under a key the program of their
/// parent may write a field of by a computation, a default or a rename.
fn second_source(
    lens: &Lens,
    complement: &Complement,
    route: &Route<'_>,
    candidate: &WInstance,
) -> Option<(u32, String)> {
    let parents: BTreeSet<u32> = candidate
        .arcs
        .iter()
        .map(|(parent, _, _)| *parent)
        .collect();
    let mut arcs: Vec<&(u32, u32, panproto_schema::Edge)> = candidate.arcs.iter().collect();
    arcs.sort_by_key(|(parent, child, _)| (*parent, *child));
    let mut written: HashMap<u32, BTreeSet<String>> = HashMap::new();
    for (parent, child, edge) in arcs {
        if parents.contains(child)
            || complement.original_values.contains_key(child)
            || complement.original_extra_fields.contains_key(child)
        {
            continue;
        }
        let Some(node) = candidate.nodes.get(parent) else {
            continue;
        };
        let keys = written.entry(*parent).or_insert_with(|| {
            crate::asymmetric::written_over_keys(&lens.compiled.value_transforms(&node.anchor))
        });
        let key = edge.name.as_deref().unwrap_or_else(|| edge.tgt.as_str());
        if !keys.contains(key) {
            continue;
        }
        let Some(moved) = candidate
            .nodes
            .get(child)
            .and_then(|child| match &child.value {
                Some(FieldPresence::Present(value)) if child.extra_fields.is_empty() => {
                    moved_value(value)
                }
                _ => None,
            })
        else {
            continue;
        };
        let mut other = candidate.clone();
        if let Some(node) = other.nodes.get_mut(child) {
            node.value = Some(FieldPresence::Present(moved));
        }
        let verdict = verdict(lens, complement, route, &other);
        if verdict.put_get.is_none() && verdict.reproduces {
            return Some((*child, key.to_owned()));
        }
    }
    None
}

/// Another value of the kind of `value`: an integer or a float one more, a
/// string with one more character, the other boolean. `None` for any other
/// kind.
fn moved_value(value: &Value) -> Option<Value> {
    match value {
        Value::Int(n) => Some(Value::Int(n.checked_add(1).unwrap_or(n - 1))),
        Value::Float(x) => Some(Value::Float(x + 1.0)),
        Value::Str(text) => Some(Value::Str(format!("{text}_"))),
        Value::Bool(holds) => Some(Value::Bool(!holds)),
        _ => None,
    }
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
/// as it holds its fields, with no source child given back: the candidate
/// that the restoration lemma is about. Where `view` and `complement` are
/// those `get` took of a source, `get` of this source gives back both, which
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

/// Whether `get`, taking `taken` with the view `again`, gives back
/// `complement`, as the gate compares them: field by field leaving out the
/// identity envelope and the legacy schema fingerprint, or once the records
/// of the clauses that record source children are left out of `taken`.
#[must_use]
pub fn gives_back(complement: &Complement, again: &WInstance, taken: &Complement) -> bool {
    same_complement(complement, again, taken)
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
/// The view is read under the lens's target schema and `protocol`, at the
/// vertex the complement records the root of the view `get` returned at;
/// aligned to the complement
/// ([`align_view_to_complement`](crate::align_view_to_complement)); its
/// computed fields folded among their nodes' fields
/// ([`fold_computed_children_into_fields`](crate::fold_computed_children_into_fields));
/// and put. The source returned is one whose JSON, read back under
/// `protocol`, has a `get` whose JSON is the view's JSON as the target
/// schema writes it: this is the check every JSON put entry point of the
/// bindings makes, since each calls this function.
///
/// # Errors
///
/// [`SerializedPutError::Read`] where the view does not read under the
/// target schema, [`SerializedPutError::Lens`] where the complement records
/// no root position, alignment fails or put refuses the view, and [`SerializedPutError::Write`] where the source cannot be
/// written as JSON.
pub fn put_serialized(
    lens: &Lens,
    protocol: &Protocol,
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
    let parsed = panproto_inst::parse_json(&lens.tgt_schema, protocol, &root, view)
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
            protocol,
            view: written,
        },
    )?;
    panproto_inst::to_json(&lens.src_schema, &source)
        .map_err(|error| SerializedPutError::Write(format!("to_json failed: {error}")))
}

/// Put a view given as JSON through a lens that is an isomorphism, with no
/// complement, returning the source as JSON, once `get` of the source read
/// back from that JSON shows the view's JSON.
///
/// # Errors
///
/// As [`put_serialized`], with [`crate::put_without_complement`]'s
/// refusals.
pub fn put_serialized_without_complement(
    lens: &Lens,
    protocol: &Protocol,
    root: &str,
    view: &serde_json::Value,
) -> Result<serde_json::Value, SerializedPutError> {
    let parsed = panproto_inst::parse_json(&lens.tgt_schema, protocol, root, view)
        .map_err(|error| SerializedPutError::Read(format!("parse failed: {error}")))?;
    let written = panproto_inst::to_json(&lens.tgt_schema, &parsed).map_err(|error| {
        SerializedPutError::Read(format!("the view cannot be written: {error}"))
    })?;
    let source = crate::asymmetric::put_without_complement(lens, &parsed)?;
    let source = corrupted(source);
    if let Some(error) = json_divergence(lens, protocol, &written, &source) {
        return Err(error.into());
    }
    panproto_inst::to_json(&lens.src_schema, &source)
        .map_err(|error| SerializedPutError::Write(format!("to_json failed: {error}")))
}
