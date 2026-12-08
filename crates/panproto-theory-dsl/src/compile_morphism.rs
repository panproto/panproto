//! Compile a [`MorphismSpec`] into a [`TheoryMorphism`].
//!
//! Resolves domain and codomain theories, constructs the morphism,
//! and validates it via [`panproto_gat::check_morphism`].

use std::collections::HashMap;
use std::sync::Arc;

use panproto_gat::{OpAssignment, Theory, TheoryMorphism};

use crate::document::{ImageSpec, MorphismSpec};
use crate::error::TheoryDslError;
use crate::path::DocumentPath;

/// The assignment an operation image denotes: a rename for a name, a
/// derived term for a term.
///
/// # Errors
///
/// Returns [`TheoryDslError::TermParse`] when a term does not parse.
pub fn op_assignment(image: &ImageSpec, context: &str) -> Result<OpAssignment, TheoryDslError> {
    match image {
        ImageSpec::Name(name) => Ok(OpAssignment::op(name.as_str())),
        ImageSpec::Term { term } => crate::compile_theory::parse_term(term)
            .map(OpAssignment::Term)
            .map_err(|message| TheoryDslError::TermParse {
                context: context.to_owned(),
                message,
            }),
    }
}

/// Compile a [`MorphismSpec`] into a validated [`TheoryMorphism`].
///
/// The `resolver` callback looks up theories by name (both from the
/// local document and from external/built-in registries).
///
/// # Errors
///
/// Returns [`TheoryDslError::TheoryNotFound`] if domain or codomain
/// cannot be resolved, [`TheoryDslError::UnknownMapKey`] for the least
/// key (sort map before operation map) that names no symbol of the domain,
/// or [`TheoryDslError::MorphismCheck`] if the morphism fails validation,
/// located at the map entry refused (see the book's theory DSL semantics).
pub fn compile_morphism(
    spec: &MorphismSpec,
    resolver: &dyn Fn(&str) -> Option<Theory>,
) -> Result<TheoryMorphism, TheoryDslError> {
    let root = DocumentPath::root();
    let domain = resolver(&spec.domain).ok_or_else(|| {
        TheoryDslError::TheoryNotFound {
            name: spec.domain.clone(),
            context: format!("morphism '{}' domain", spec.morphism),
        }
        .within(&root.key("domain"))
    })?;

    let codomain = resolver(&spec.codomain).ok_or_else(|| {
        TheoryDslError::TheoryNotFound {
            name: spec.codomain.clone(),
            context: format!("morphism '{}' codomain", spec.morphism),
        }
        .within(&root.key("codomain"))
    })?;

    let unknown = |field: &str, kind: &str, keys: Vec<&String>, declared: &dyn Fn(&str) -> bool| {
        let mut keys = keys;
        keys.sort();
        keys.into_iter().find(|key| !declared(key)).map(|key| {
            TheoryDslError::UnknownMapKey {
                morphism: spec.morphism.clone(),
                kind: kind.to_owned(),
                name: key.clone(),
            }
            .within(&root.key(field).key(key))
        })
    };
    if let Some(error) = unknown("sort_map", "sort", spec.sort_map.keys().collect(), &|key| {
        domain.sorts.iter().any(|s| &*s.name == key)
    }) {
        return Err(error);
    }
    if let Some(error) = unknown("op_map", "op", spec.op_map.keys().collect(), &|key| {
        domain.ops.iter().any(|o| &*o.name == key)
    }) {
        return Err(error);
    }

    let sort_map: HashMap<Arc<str>, Arc<str>> = spec
        .sort_map
        .iter()
        .map(|(k, v)| (Arc::from(k.as_str()), Arc::from(v.as_str())))
        .collect();

    let mut op_keys: Vec<&String> = spec.op_map.keys().collect();
    op_keys.sort();
    let op_map: HashMap<Arc<str>, OpAssignment> = op_keys
        .into_iter()
        .map(|k| {
            op_assignment(
                &spec.op_map[k],
                &format!("morphism '{}' image of '{k}'", spec.morphism),
            )
            .map(|a| (Arc::from(k.as_str()), a))
            .map_err(|e| e.within(&root.key("op_map").key(k)))
        })
        .collect::<Result<_, _>>()?;

    let morphism = TheoryMorphism::new(
        spec.morphism.as_str(),
        spec.domain.as_str(),
        spec.codomain.as_str(),
        sort_map,
        op_map,
    );

    panproto_gat::check_morphism(&morphism, &domain, &codomain).map_err(|e| {
        let at = refused_entry(&e, spec, &domain);
        TheoryDslError::MorphismCheck {
            morphism: spec.morphism.clone(),
            error: e,
        }
        .within(&at)
    })?;

    Ok(morphism)
}

/// The first of `names` whose image under `image_of` is `target`.
fn first_mapped_to<'s>(
    names: Vec<&str>,
    image_of: impl Fn(&str) -> Option<&'s str>,
    target: &str,
) -> Option<String> {
    names
        .into_iter()
        .find(|name| image_of(name) == Some(target))
        .map(str::to_owned)
}

/// The path, relative to the spec, of the map entry a morphism check
/// refuses.
///
/// [`panproto_gat::check_morphism`] checks the domain's sorts in order and
/// then its operations in order, so a refusal that names a target symbol
/// belongs to the first domain symbol mapped to it. A missing entry is
/// located at the map that lacks it, an entry refused for the symbol it
/// maps at that entry, and a refusal of an equation, which no entry of the
/// spec states, at the spec itself. An operation whose image is a derived
/// term names no single target, so a refusal of a symbol inside a term is
/// also located at the spec.
pub(crate) fn refused_entry(
    error: &panproto_gat::GatError,
    spec: &MorphismSpec,
    domain: &Theory,
) -> DocumentPath {
    use panproto_gat::GatError;
    let root = DocumentPath::root();
    let entry = match error {
        GatError::MissingSortMapping(_) => return root.key("sort_map"),
        GatError::MissingOpMapping(_) => return root.key("op_map"),
        GatError::SortArityMismatch { sort, .. }
        | GatError::SortKindMismatch { sort, .. }
        | GatError::SortParamMismatch { sort, .. }
        | GatError::MorphismClosureMismatch { sort, .. } => Some(("sort_map", sort.clone())),
        GatError::SortNotFound(target) => first_mapped_to(
            domain.sorts.iter().map(|s| &*s.name).collect(),
            |name| spec.sort_map.get(name).map(String::as_str),
            target,
        )
        .map(|name| ("sort_map", name)),
        GatError::OpNotFound(target) => first_mapped_to(
            domain.ops.iter().map(|o| &*o.name).collect(),
            |name| match spec.op_map.get(name) {
                Some(ImageSpec::Name(image)) => Some(image.as_str()),
                Some(ImageSpec::Term { .. }) | None => None,
            },
            target,
        )
        .map(|name| ("op_map", name)),
        GatError::OpTypeMismatch { op, .. }
        | GatError::TermAssignmentUnboundVar { op, .. }
        | GatError::TermAssignmentSortMismatch { op, .. }
        | GatError::TermAssignmentIllTyped { op, .. } => Some(("op_map", op.clone())),
        _ => None,
    };
    entry.map_or(root, |(map, name)| DocumentPath::root().key(map).key(&name))
}
