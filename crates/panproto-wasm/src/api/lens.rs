//! Lens composition, laws, and protolens chain operations.
//!
//! Split out of the monolithic api.rs into a domain module.

use panproto_core::{
    gat::{self},
    inst::{self, WInstance},
    lens::{self, Stringency},
    mig::{self, Migration},
};

use wasm_bindgen::prelude::*;

use crate::error::WasmError;
use crate::slab::{self, Resource};

use super::helpers::{
    FactorizationStepInfo, LawCheckResult, ProtolensStepInfo, ProtolensStepSpec,
    build_chain_from_step_spec, extract_migration_owned,
};

/// Map a JS-side stringency string into the engine [`Stringency`].
///
/// Accepts `"strict" | "balanced" | "lenient" | "exploratory"`
/// (case-insensitive) or empty/unset (returns the default).
fn parse_stringency(raw: Option<&str>) -> Result<Option<Stringency>, JsError> {
    let trimmed = raw.map(str::trim).filter(|s| !s.is_empty());
    match trimmed.map(str::to_ascii_lowercase).as_deref() {
        None => Ok(None),
        Some("strict") => Ok(Some(Stringency::Strict)),
        Some("balanced") => Ok(Some(Stringency::Balanced)),
        Some("lenient") => Ok(Some(Stringency::Lenient)),
        Some("exploratory") => Ok(Some(Stringency::Exploratory)),
        Some(other) => Err(JsError::new(&format!(
            "unknown stringency '{other}'; expected strict, balanced, lenient, or exploratory"
        ))),
    }
}

/// Build a compiled-document resource for chain operations that combine
/// legacy chains with ordered lens-document handles.
fn compiled_lens_doc_resource(
    chain: lens::ProtolensChain,
    field_transforms: std::collections::HashMap<
        panproto_core::gat::Name,
        Vec<panproto_core::inst::FieldTransform>,
    >,
    stages: Vec<panproto_core::lens_dsl::steps::CompiledStage>,
) -> Resource {
    Resource::CompiledLensDoc(Box::new(panproto_core::lens_dsl::CompiledLens {
        id: String::new(),
        description: String::new(),
        source: String::new(),
        target: String::new(),
        chain,
        field_transforms,
        stages,
        extensions: std::collections::HashMap::new(),
        auto_spec: None,
        symmetric: None,
        invertible: None,
    }))
}

/// Allocate a directional compiled-document resource after ruling out the
/// symmetric body shape, whose two legs cannot be represented by this handle.
fn alloc_directional_compiled_lens(
    compiled: panproto_core::lens_dsl::CompiledLens,
) -> Result<u32, WasmError> {
    if compiled.symmetric.is_some() {
        return Err(WasmError::LensConstructionFailed {
            reason: "symmetric lens documents are not accepted by the directional lens-document compile boundary (compile_lens_document or compile_lens_document_with_refs); use symmetric_lens_from_schemas and symmetric_lens_sync"
                .to_owned(),
        });
    }
    Ok(slab::alloc(Resource::CompiledLensDoc(Box::new(compiled))))
}

// ---------------------------------------------------------------------------
// Lens & migration enhancements
// ---------------------------------------------------------------------------

/// Auto-generate up to `top_n` ranked candidate lenses with per-step
/// explanations.
///
/// Returns `MessagePack`-encoded object with two fields:
/// `candidates` (array of `{ quality, coverage, score, strategies_used,
/// steps }`) and `coerce_proposals` (array of `{ src, tgt,
/// witness_name, witness_class, confidence, explanation }` surfaced at
/// the Exploratory tier). The TS SDK decodes this via the
/// `CandidateResponse` type.
///
/// # Errors
///
/// Returns `JsError` if schema handles are invalid, no morphism is
/// found, or serialization fails.
#[wasm_bindgen]
#[allow(clippy::needless_pass_by_value)]
pub fn auto_generate_candidates(
    schema1: u32,
    schema2: u32,
    top_n: u32,
    stringency: Option<String>,
) -> Result<Vec<u8>, JsError> {
    let src = slab::with_resource(schema1, |r| Ok(slab::as_schema(r)?.clone()))?;
    let tgt = slab::with_resource(schema2, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&src);

    let mut config = lens::AutoLensConfig::default();
    if let Some(s) = parse_stringency(stringency.as_deref())? {
        config.stringency = s;
    }
    let candidates = lens::auto_generate_candidates(&src, &tgt, &protocol, &config, top_n as usize)
        .map_err(|e| WasmError::LensConstructionFailed {
            reason: e.to_string(),
        })?;

    // Exploratory-tier coerce proposals are a property of the run, not
    // of any individual candidate; run a top-1 alignment at the same
    // config to surface them alongside the candidate list.
    //
    // Invariant: if `auto_generate_candidates` produced any candidate,
    // `auto_generate` under the same config must also succeed (both
    // consult the same CSP). If the second call errors while the first
    // returned candidates, that's a bug in the engine, not a caller
    // concern — surface it rather than silently swallowing it so
    // callers see a consistent story.
    let coerce_proposals = if candidates.is_empty() {
        Vec::new()
    } else {
        let result = lens::auto_generate(&src, &tgt, &protocol, &config).map_err(|e| {
            WasmError::LensConstructionFailed {
                reason: format!("candidates were found but coerce-proposal alignment failed: {e}"),
            }
        })?;
        result
            .coerce_proposals
            .iter()
            .map(|p| {
                serde_json::json!({
                    "src": p.anchor.src.as_str(),
                    "tgt": p.anchor.tgt.as_str(),
                    "witness_name": p.witness_name,
                    "witness_class": p.witness_class,
                    "confidence": p.anchor.confidence,
                    "explanation": p.anchor.explanation,
                })
            })
            .collect::<Vec<_>>()
    };

    let candidates_payload: Vec<serde_json::Value> = candidates
        .iter()
        .map(|c| {
            serde_json::json!({
                "quality": c.quality,
                "coverage": c.coverage,
                "score": c.score(),
                "strategies_used": c.strategies_used,
                "steps": c.steps.iter().map(|s| serde_json::json!({
                    "kind": s.kind,
                    "explanation": s.explanation,
                    "confidence": s.confidence,
                    "strategy": s.strategy,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let wrapper = serde_json::json!({
        "candidates": candidates_payload,
        "coerce_proposals": coerce_proposals,
    });

    rmp_serde::to_vec_named(&wrapper).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Auto-generate a protolens chain between two schemas.
///
/// `stringency` selects which alignment strategies run (one of
/// `"strict" | "balanced" | "lenient" | "exploratory"`; empty/unset
/// uses the default).
///
/// Returns a handle to the `ProtolensChain` resource.
///
/// # Errors
///
/// Returns `JsError` if schema handles are invalid, no morphism is
/// found, or protolens generation fails.
#[wasm_bindgen]
#[allow(clippy::needless_pass_by_value)]
pub fn auto_generate_protolens(
    schema1: u32,
    schema2: u32,
    stringency: Option<String>,
) -> Result<u32, JsError> {
    let src = slab::with_resource(schema1, |r| Ok(slab::as_schema(r)?.clone()))?;
    let tgt = slab::with_resource(schema2, |r| Ok(slab::as_schema(r)?.clone()))?;

    // Extract protocol from schema name and look it up
    let protocol = super::helpers::protocol_of(&src);

    let mut config = lens::AutoLensConfig::default();
    if let Some(s) = parse_stringency(stringency.as_deref())? {
        config.stringency = s;
    }
    let result = lens::auto_generate(&src, &tgt, &protocol, &config).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::ProtolensChain(Box::new(
        result.chain,
    ))))
}

/// The optimal span between two schemas.
///
/// Unlike [`auto_generate_protolens`], this never refuses for want of a match:
/// the assignment leaving every source vertex out is always feasible, so two
/// schemas with nothing in common come back with an empty apex rather than as
/// an error. Read `apex_coverage` to tell the two apart.
///
/// `hints_bytes`, when present, is a `MessagePack`-encoded
/// `Record<string, string>` of source-to-target vertex mappings the caller
/// *knows*; the search may not reconsider them.
///
/// Returns a `MessagePack`-encoded object the TS SDK decodes as
/// `SpanResponse`:
///
/// ```text
/// {
///   apex_vertices,    // the apex's vertex identifiers, sorted
///   apex_edges,       // the apex's edges, sorted
///   vertex_map,       // the right leg, source vertex -> target vertex
///   quality,          // how well the covered part matches, in [0, 1]
///   quality_bounds,   // [lower, upper] bracketing `quality`
///   apex_coverage,    // |apex vertices| / |source vertices|
///   proven_optimal,   // whether the search proved its answer optimal
///   is_total,         // whether the span is a total morphism
///   apex_digest,      // the apex's content digest, lower-case hex
/// }
/// ```
///
/// The apex goes out as its vertex and edge sets rather than as a slab
/// handle. It is the sub-schema of the source *induced* on those vertices, so
/// the two lists determine it against a source the caller already holds, and
/// no handle means no ownership for the caller to track and no leak when it
/// only wanted the metrics.
///
/// # Errors
///
/// Returns `JsError` if a schema handle is invalid, if the hint bytes are not
/// a `MessagePack` string map, if the search network could not be posed, or if
/// the induced apex is not a well-formed schema. None of those means "no
/// morphism exists".
#[wasm_bindgen]
pub fn auto_generate_span(
    schema1: u32,
    schema2: u32,
    hints_bytes: Option<Vec<u8>>,
) -> Result<Vec<u8>, JsError> {
    let hints: std::collections::HashMap<String, String> = match hints_bytes {
        Some(bytes) if !bytes.is_empty() => {
            rmp_serde::from_slice(&bytes).map_err(|e| WasmError::DeserializationFailed {
                reason: e.to_string(),
            })?
        }
        _ => std::collections::HashMap::new(),
    };

    let src = slab::with_resource(schema1, |r| Ok(slab::as_schema(r)?.clone()))?;
    let tgt = slab::with_resource(schema2, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&src);

    let opts = mig::hom_search::SearchOptions {
        hard_pins: hints
            .iter()
            .map(|(s, t)| (gat::Name::from(s.as_str()), gat::Name::from(t.as_str())))
            .collect(),
        ..Default::default()
    };

    let span = mig::hom_search::find_span(&src, &tgt, &protocol, &opts).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: format!("span search failed: {e}"),
        }
    })?;

    let mut apex_vertices: Vec<String> = span
        .apex
        .vertices
        .keys()
        .map(std::string::ToString::to_string)
        .collect();
    apex_vertices.sort_unstable();

    let mut apex_edges: Vec<&panproto_core::schema::Edge> = span.apex.edges.keys().collect();
    apex_edges.sort_unstable();

    let vertex_map: std::collections::HashMap<String, String> = span
        .right
        .vertex_map
        .iter()
        .map(|(s, t)| (s.to_string(), t.to_string()))
        .collect();

    let payload = serde_json::json!({
        "apex_vertices": apex_vertices,
        "apex_edges": apex_edges,
        "vertex_map": vertex_map,
        "quality": span.quality,
        "quality_bounds": [span.quality_bounds.0, span.quality_bounds.1],
        "apex_coverage": span.apex_coverage,
        "proven_optimal": span.certificate.proven_optimal,
        "is_total": span.is_total(),
        "apex_digest": span.apex_digest_hex(),
    });

    rmp_serde::to_vec_named(&payload).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Run the five strict lens gates on a test instance.
///
/// The `instance` bytes are `MessagePack`-encoded `WInstance`.
/// Returns `MessagePack`-encoded result: `{ "holds": bool, "violation": string | null }`.
/// The gates run in order: `GetPut`, `PutGet`, totality over the finite
/// single-step basis, `PutTwice`, and congruence.
///
/// # Errors
///
/// Returns `JsError` if handles are invalid or deserialization fails.
#[wasm_bindgen]
pub fn check_lens_laws(migration: u32, instance_bytes: &[u8]) -> Result<Vec<u8>, JsError> {
    let instance: WInstance =
        rmp_serde::from_slice(instance_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        match lens::check_laws(&lens_obj, &instance) {
            Ok(()) => Ok(LawCheckResult {
                holds: true,
                violation: None,
            }),
            Err(e) => Ok(LawCheckResult {
                holds: false,
                violation: Some(e.to_string()),
            }),
        }
    })?;

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Check the `GetPut` lens law on a test instance.
///
/// # Errors
///
/// Returns `JsError` if handles are invalid or deserialization fails.
#[wasm_bindgen]
pub fn check_get_put(migration: u32, instance_bytes: &[u8]) -> Result<Vec<u8>, JsError> {
    let instance: WInstance =
        rmp_serde::from_slice(instance_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        match lens::check_get_put(&lens_obj, &instance) {
            Ok(()) => Ok(LawCheckResult {
                holds: true,
                violation: None,
            }),
            Err(e) => Ok(LawCheckResult {
                holds: false,
                violation: Some(e.to_string()),
            }),
        }
    })?;

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Check the `PutGet` lens law on a test instance.
///
/// The `instance` bytes are `MessagePack`-encoded `WInstance`.
/// Internally calls get to obtain a view/complement, then verifies `PutGet`.
///
/// # Errors
///
/// Returns `JsError` if handles are invalid or deserialization fails.
#[wasm_bindgen]
pub fn check_put_get(migration: u32, instance_bytes: &[u8]) -> Result<Vec<u8>, JsError> {
    let instance: WInstance =
        rmp_serde::from_slice(instance_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        match lens::check_put_get(&lens_obj, &instance) {
            Ok(()) => Ok(LawCheckResult {
                holds: true,
                violation: None,
            }),
            Err(e) => Ok(LawCheckResult {
                holds: false,
                violation: Some(e.to_string()),
            }),
        }
    })?;

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Invert a bijective migration.
///
/// The `mapping` bytes are `MessagePack`-encoded `Migration`.
/// Returns `MessagePack`-encoded `Migration` (the inverse) on success,
/// or a `JsError` if the migration is not bijective.
///
/// # Errors
///
/// Returns `JsError` if the migration is not invertible.
#[wasm_bindgen]
pub fn invert_migration(mapping: &[u8], src: u32, tgt: u32) -> Result<Vec<u8>, JsError> {
    let migration: Migration =
        rmp_serde::from_slice(mapping).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let (src_schema, tgt_schema) = slab::with_two_resources(src, tgt, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })?;

    let inverse =
        mig::invert(&migration, &src_schema, &tgt_schema).map_err(|e| WasmError::InvertFailed {
            reason: e.to_string(),
        })?;

    rmp_serde::to_vec_named(&inverse).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Compose two lenses sequentially.
///
/// Returns a handle to the composed lens.
///
/// # Errors
///
/// Returns `JsError` if either handle is invalid or composition fails.
#[wasm_bindgen]
pub fn compose_lenses(l1: u32, l2: u32) -> Result<u32, JsError> {
    let (lens1, lens2) = slab::with_two_resources(l1, l2, |r1, r2| {
        let (c1, s1_src, s1_tgt) = extract_migration_owned(r1)?;
        let (c2, s2_src, s2_tgt) = extract_migration_owned(r2)?;
        Ok((
            lens::Lens {
                compiled: c1,
                src_schema: s1_src,
                tgt_schema: s1_tgt,
            },
            lens::Lens {
                compiled: c2,
                src_schema: s2_src,
                tgt_schema: s2_tgt,
            },
        ))
    })?;

    let composed = lens::compose(&lens1, &lens2)
        .and_then(lens::LensPath::into_single)
        .map_err(|e| WasmError::ComposeFailed {
            reason: e.to_string(),
        })?;

    Ok(slab::alloc(Resource::MigrationWithSchemas {
        compiled: composed.compiled,
        src_schema: std::sync::Arc::new(composed.src_schema),
        tgt_schema: std::sync::Arc::new(composed.tgt_schema),
    }))
}

// ---------------------------------------------------------------------------
// Protolens operations
// ---------------------------------------------------------------------------

/// Instantiate a protolens chain at a specific schema.
///
/// When `chain` is a handle from [`compile_lens_document`] (a directional
/// `CompiledLensDoc`), this uses the accepted document's authoritative ordered
/// stages, instantiates each stage at its running schema, and normalizes the
/// resulting lens path. This single-lens API accepts the result only when
/// normalization produces one group; callers that need multiple ordered
/// groups must retain the compiled document until a path-aware API is used.
/// A plain `ProtolensChain` instantiates unchanged.
///
/// Returns a handle to the resulting compiled lens (stored as
/// `MigrationWithSchemas`).
///
/// # Errors
///
/// Returns `JsError` if handles are invalid or instantiation fails.
#[wasm_bindgen]
pub fn instantiate_protolens(chain: u32, schema: u32) -> Result<u32, JsError> {
    instantiate_protolens_engine(chain, schema).map_err(Into::into)
}

fn instantiate_protolens_engine(chain: u32, schema: u32) -> Result<u32, WasmError> {
    let (chain_val, compiled_doc) = slab::try_get(chain, |r| match r {
        Resource::CompiledLensDoc(compiled) => Ok((None, Some((**compiled).clone()))),
        _ => Ok((Some(slab::as_protolens_chain(r)?.clone()), None)),
    })?;
    let schema_val = slab::try_get(schema, |r| Ok(slab::as_schema(r)?.clone()))?;

    let protocol = super::helpers::protocol_of(&schema_val);

    let lens_obj = if let Some(compiled) = compiled_doc {
        compiled
            .instantiate(&schema_val, &protocol)
            .and_then(lens::LensPath::into_single)
    } else {
        chain_val
            .ok_or_else(|| WasmError::LensConstructionFailed {
                reason: "missing protolens chain".to_owned(),
            })?
            .instantiate(&schema_val, &protocol)
    }
    .map_err(|e| WasmError::LensConstructionFailed {
        reason: e.to_string(),
    })?;

    Ok(slab::alloc(Resource::MigrationWithSchemas {
        compiled: lens_obj.compiled,
        src_schema: std::sync::Arc::new(lens_obj.src_schema),
        tgt_schema: std::sync::Arc::new(lens_obj.tgt_schema),
    }))
}

/// Get the complement spec for a protolens chain at a schema.
///
/// A `CompiledLensDoc` is accepted through its structural compatibility
/// chain. Value-level transforms and their position among structural stages
/// do not contribute to this result.
///
/// Returns `MessagePack`-encoded [`ComplementSpec`](panproto_core::lens::ComplementSpec).
///
/// # Errors
///
/// Returns `JsError` if handles are invalid or serialization fails.
#[wasm_bindgen]
pub fn protolens_complement_spec(chain: u32, schema: u32) -> Result<Vec<u8>, JsError> {
    let (chain_val, schema_val) = slab::with_two_resources(chain, schema, |r1, r2| {
        let chain_val = slab::as_protolens_chain(r1)?.clone();
        let schema_val = slab::as_schema(r2)?.clone();
        Ok((chain_val, schema_val))
    })?;

    let protocol = super::helpers::protocol_of(&schema_val);

    let result = lens::chain_complement_spec(&chain_val, &schema_val, &protocol);

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Build a protolens chain from a diff spec.
///
/// The `diff_bytes` are `MessagePack`-encoded [`DiffSpec`](panproto_core::lens::DiffSpec).
/// Returns a handle to the `ProtolensChain` resource.
///
/// # Errors
///
/// Returns `JsError` if deserialization fails, handles are invalid,
/// or diff-to-protolens conversion fails.
#[wasm_bindgen]
pub fn protolens_from_diff(diff_bytes: &[u8], schema1: u32, schema2: u32) -> Result<u32, JsError> {
    let diff: lens::DiffSpec =
        rmp_serde::from_slice(diff_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let (src, tgt) = slab::with_two_resources(schema1, schema2, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })?;

    let chain = lens::diff_to_protolens(&diff, &src, &tgt).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::ProtolensChain(Box::new(chain))))
}

/// Compose two chain-shaped lens resources.
///
/// The operands' structural compatibility chains are concatenated. Ordered
/// stages and value-level field transforms are also preserved in the
/// `CompiledLensDoc` result, with `chain1`'s stages before `chain2`'s and
/// `chain1`'s transforms before `chain2`'s at a shared vertex. Original
/// document metadata is not retained.
///
/// Returns a handle to the composed `CompiledLensDoc`.
///
/// # Errors
///
/// Returns `JsError` if either handle is invalid.
#[wasm_bindgen]
pub fn protolens_compose(chain1: u32, chain2: u32) -> Result<u32, JsError> {
    let (c1, c2, ft1, ft2, stages1, stages2) =
        slab::with_two_resources(chain1, chain2, |r1, r2| {
            let ch1 = slab::as_protolens_chain(r1)?.clone();
            let ch2 = slab::as_protolens_chain(r2)?.clone();
            Ok((
                ch1,
                ch2,
                slab::as_field_transforms(r1)?,
                slab::as_field_transforms(r2)?,
                slab::as_compiled_stages(r1)?,
                slab::as_compiled_stages(r2)?,
            ))
        })?;

    let mut combined_steps = c1.steps;
    combined_steps.extend(c2.steps);

    let mut field_transforms = ft1;
    for (anchor, transforms) in ft2 {
        field_transforms
            .entry(anchor)
            .or_default()
            .extend(transforms);
    }

    let chain = lens::ProtolensChain::new(combined_steps);
    let mut stages = stages1;
    stages.extend(stages2);
    Ok(slab::alloc(compiled_lens_doc_resource(
        chain,
        field_transforms,
        stages,
    )))
}

/// List the value-level field transforms a compiled lens document
/// carries, keyed by the parent vertex they attach to.
///
/// A lens DSL document's `apply_expr` and `compute_field` steps compile to
/// field transforms rather than structural chain steps, so they do not appear in
/// [`protolens_chain_to_json`]. This export is how a caller confirms
/// such a step survived compilation. The map is an aggregate compatibility
/// view and does not represent the transforms' order among structural stages.
///
/// Returns `MessagePack`-encoded `HashMap<String, Vec<FieldTransform>>`.
/// A plain `ProtolensChain` handle yields an empty map.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid or does not hold a chain,
/// or if serialization fails.
#[wasm_bindgen]
pub fn protolens_field_transforms(chain: u32) -> Result<Vec<u8>, JsError> {
    let field_transforms = slab::with_resource(chain, slab::as_field_transforms)?;

    let by_name: std::collections::HashMap<String, _> = field_transforms
        .into_iter()
        .map(|(anchor, transforms)| (anchor.to_string(), transforms))
        .collect();

    rmp_serde::to_vec_named(&by_name).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Serialize a protolens chain to JSON.
///
/// A `CompiledLensDoc` is accepted through its structural compatibility
/// chain. Its value-level transforms and ordered stage boundaries are omitted.
/// Use [`protolens_field_transforms`] to inspect the aggregate transforms.
///
/// Returns JSON bytes describing each step's name, source and target
/// endofunctor names, and lossless flag. This is a lossy inspection summary,
/// not the serialized `ProtolensChain` shape accepted by
/// [`protolens_from_json`].
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid or serialization fails.
#[wasm_bindgen]
pub fn protolens_chain_to_json(chain: u32) -> Result<Vec<u8>, JsError> {
    let steps = slab::with_resource(chain, |r| {
        let chain_val = slab::as_protolens_chain(r)?;
        Ok(chain_val
            .steps
            .iter()
            .map(|step| ProtolensStepInfo {
                name: step.name.to_string(),
                source_endofunctor: step.source.name.to_string(),
                target_endofunctor: step.target.name.to_string(),
                lossless: step.is_lossless(),
            })
            .collect::<Vec<_>>())
    })?;

    serde_json::to_vec(&steps).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Factorize a theory morphism into elementary endofunctors.
///
/// The `morphism_bytes` are `MessagePack`-encoded [`TheoryMorphism`](panproto_core::gat::TheoryMorphism).
/// `theory1` and `theory2` are handles to the domain and codomain theories.
///
/// Returns `MessagePack`-encoded result with the factorization steps
/// (each step's name and transform description).
///
/// # Errors
///
/// Returns `JsError` if deserialization fails, handles are invalid,
/// or factorization fails.
#[wasm_bindgen]
pub fn factorize_morphism(
    morphism_bytes: &[u8],
    theory1: u32,
    theory2: u32,
) -> Result<Vec<u8>, JsError> {
    let morphism: gat::TheoryMorphism =
        rmp_serde::from_slice(morphism_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let (domain, codomain) = slab::with_two_resources(theory1, theory2, |r1, r2| {
        let t1 = slab::as_theory(r1)?;
        let t2 = slab::as_theory(r2)?;
        Ok((t1.clone(), t2.clone()))
    })?;

    let factorization =
        gat::factorize(&morphism, &domain, &codomain).map_err(|e| WasmError::TheoryError {
            reason: e.to_string(),
        })?;

    let steps: Vec<FactorizationStepInfo> = factorization
        .steps
        .iter()
        .map(|ef| FactorizationStepInfo {
            name: ef.name.to_string(),
            transform: format!("{:?}", ef.transform),
        })
        .collect();

    rmp_serde::to_vec_named(&steps).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Auto-generate a symmetric lens from two schemas.
///
/// Returns a handle to the `SymmetricLens` resource.
///
/// # Errors
///
/// Returns `JsError` if schema handles are invalid or symmetric lens
/// generation fails.
#[wasm_bindgen]
pub fn symmetric_lens_from_schemas(schema1: u32, schema2: u32) -> Result<u32, JsError> {
    let (left, right) = slab::with_two_resources(schema1, schema2, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })?;

    let protocol = super::helpers::protocol_of(&left);
    let config = lens::AutoLensConfig::default();

    let sym =
        lens::SymmetricLens::auto_symmetric(&left, &right, &protocol, &config).map_err(|e| {
            WasmError::LensConstructionFailed {
                reason: e.to_string(),
            }
        })?;

    Ok(slab::alloc(Resource::SymmetricLensHandle(Box::new(sym))))
}

/// Sync data through a symmetric lens.
///
/// The `view` and `complement` bytes are `MessagePack`-encoded
/// [`WInstance`] and [`Complement`](panproto_core::lens::Complement) respectively.
/// `direction` is `0` for left-to-right, `1` for right-to-left.
///
/// Returns `MessagePack`-encoded synced `WInstance`.
///
/// # Errors
///
/// Returns `JsError` if handles are invalid, deserialization fails,
/// or synchronization fails.
#[wasm_bindgen]
pub fn symmetric_lens_sync(
    sym_lens: u32,
    view: &[u8],
    complement: &[u8],
    direction: u8,
) -> Result<Vec<u8>, JsError> {
    let view_instance: inst::WInstance =
        rmp_serde::from_slice(view).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("view: {e}"),
        })?;

    let comp = super::helpers::decode_complement(complement, "complement")?;

    let (result_view, _result_complement) = slab::with_resource(sym_lens, |r| {
        let sym = slab::as_symmetric_lens(r)?;
        match direction {
            0 => sym.sync_left_to_right(&view_instance, &comp).map_err(|e| {
                WasmError::LensConstructionFailed {
                    reason: e.to_string(),
                }
            }),
            1 => sym.sync_right_to_left(&view_instance, &comp).map_err(|e| {
                WasmError::LensConstructionFailed {
                    reason: e.to_string(),
                }
            }),
            _ => Err(WasmError::LensConstructionFailed {
                reason: format!("invalid direction: {direction}, expected 0 or 1"),
            }),
        }
    })?;

    rmp_serde::to_vec_named(&result_view).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Apply a single protolens step to a schema.
///
/// The `protolens_bytes` are `MessagePack`-encoded protolens step
/// description with fields `name`, `source`, `target`, and
/// `complement_constructor`.
///
/// Returns a handle to the resulting compiled lens (stored as
/// `MigrationWithSchemas`).
///
/// # Errors
///
/// Returns `JsError` if deserialization fails, the schema handle is
/// invalid, or instantiation fails.
#[wasm_bindgen]
pub fn apply_protolens_step(protolens_bytes: &[u8], schema: u32) -> Result<u32, JsError> {
    // Deserialize a single-step protolens chain spec.
    let chain: lens::ProtolensChain = {
        let step: ProtolensStepSpec = rmp_serde::from_slice(protolens_bytes).map_err(|e| {
            WasmError::DeserializationFailed {
                reason: e.to_string(),
            }
        })?;
        build_chain_from_step_spec(&step)?
    };

    let schema_val = slab::with_resource(schema, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&schema_val);

    let lens_obj = chain.instantiate(&schema_val, &protocol).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::MigrationWithSchemas {
        compiled: lens_obj.compiled,
        src_schema: std::sync::Arc::new(lens_obj.src_schema),
        tgt_schema: std::sync::Arc::new(lens_obj.tgt_schema),
    }))
}

/// Compile a lens DSL document (JSON or YAML source) into a
/// `CompiledLensDoc` resource.
///
/// `source_bytes` is UTF-8 DSL source in the specified `format`:
/// `"json"` or `"yaml"`. Nickel (`"ncl"`) is not supported in the WASM
/// binding because Nickel evaluation requires a filesystem for its
/// contract imports; precompile Nickel → JSON on the host instead.
///
/// `body_vertex` is the parent vertex id under which field-level steps
/// (e.g. `rename_field`, `add_field`) attach; typically the record's
/// `:body` object, such as `"com.example.thing:body"`.
///
/// This directional boundary accepts one directed body and rejects the DSL's
/// `symmetric` body. Use [`symmetric_lens_from_schemas`] and
/// [`symmetric_lens_sync`] for the existing symmetric-lens boundary.
///
/// An accepted resource retains the directional document's authoritative
/// ordered structural and value-level stages. It also supplies a structural
/// `ProtolensChain` and an aggregate field-transform map as compatibility
/// summaries for chain-shaped exports. [`instantiate_protolens`] observes all
/// ordered stages of that accepted directional document; exports documented as
/// compatibility-chain operations do not.
///
/// Returns a chain-compatible handle to the compiled lens document.
///
/// # Errors
///
/// Returns `JsError` if `format` is unknown, the source fails to parse,
/// compilation fails (e.g. references an unknown sort or has inconsistent
/// step metadata), or the document has a `symmetric` body.
#[wasm_bindgen]
pub fn compile_lens_document(
    source_bytes: &[u8],
    format: &str,
    body_vertex: &str,
) -> Result<u32, JsError> {
    compile_lens_document_engine(source_bytes, format, body_vertex).map_err(Into::into)
}

/// Host-testable implementation of [`compile_lens_document`].
fn compile_lens_document_engine(
    source_bytes: &[u8],
    format: &str,
    body_vertex: &str,
) -> Result<u32, WasmError> {
    let source =
        std::str::from_utf8(source_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("invalid UTF-8: {e}"),
        })?;

    let doc = match format {
        "json" => panproto_core::lens_dsl::eval::eval_json(source),
        "yaml" | "yml" => panproto_core::lens_dsl::eval::eval_yaml(source),
        other => {
            return Err(WasmError::DeserializationFailed {
                reason: format!("unsupported lens DSL format '{other}'; expected 'json' or 'yaml'"),
            });
        }
    }
    .map_err(|e| WasmError::DeserializationFailed {
        reason: e.to_string(),
    })?;

    let compiled = panproto_core::lens_dsl::compile(&doc, body_vertex, &|_| None).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: e.to_string(),
        }
    })?;

    alloc_directional_compiled_lens(compiled)
}

/// Compile a lens DSL document, resolving `compose` named references
/// against a bundle of sibling documents.
///
/// `source_bytes` is the UTF-8 DSL source; `format` is `"json"` or
/// `"yaml"`; `body_vertex` is the field-attach parent vertex.
/// `refs_bytes` is `MessagePack`-encoded `HashMap<String, String>`
/// mapping each referenced lens `id` to its document source (in the same
/// `format`). A `compose` body's `ref` entries are resolved against this
/// map, so named-reference composition works without a filesystem.
///
/// As with [`compile_lens_document`], this directional boundary rejects a
/// `symmetric` body. A directed `compose` also rejects a referenced symmetric
/// document rather than discarding one of its two legs. An accepted
/// `CompiledLensDoc` retains the directional document's authoritative ordered
/// structural and value-level stages while exposing a structural chain as a
/// compatibility summary.
///
/// Returns a chain-compatible handle to the compiled lens document.
///
/// # Errors
///
/// Returns `JsError` if `format` is unknown, any source fails to parse,
/// a reference is unresolved or symmetric, compilation fails, or the root
/// document has a `symmetric` body.
#[wasm_bindgen]
pub fn compile_lens_document_with_refs(
    source_bytes: &[u8],
    format: &str,
    body_vertex: &str,
    refs_bytes: &[u8],
) -> Result<u32, JsError> {
    compile_lens_document_with_refs_engine(source_bytes, format, body_vertex, refs_bytes)
        .map_err(Into::into)
}

/// Host-testable implementation of [`compile_lens_document_with_refs`].
fn compile_lens_document_with_refs_engine(
    source_bytes: &[u8],
    format: &str,
    body_vertex: &str,
    refs_bytes: &[u8],
) -> Result<u32, WasmError> {
    let parse = |bytes: &[u8]| -> Result<panproto_core::lens_dsl::LensDocument, WasmError> {
        let text = std::str::from_utf8(bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("invalid UTF-8: {e}"),
        })?;
        let doc = match format {
            "json" => panproto_core::lens_dsl::eval::eval_json(text),
            "yaml" | "yml" => panproto_core::lens_dsl::eval::eval_yaml(text),
            other => {
                return Err(WasmError::DeserializationFailed {
                    reason: format!(
                        "unsupported lens DSL format '{other}'; expected 'json' or 'yaml'"
                    ),
                });
            }
        };
        doc.map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })
    };

    let doc = parse(source_bytes)?;

    let refs: std::collections::HashMap<String, String> = rmp_serde::from_slice(refs_bytes)
        .map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let mut docs_by_id = std::collections::HashMap::new();
    for (id, ref_source) in &refs {
        docs_by_id.insert(id.clone(), parse(ref_source.as_bytes())?);
    }

    let compiled = panproto_core::lens_dsl::compile_with_refs(&doc, body_vertex, &docs_by_id)
        .map_err(|e| WasmError::LensConstructionFailed {
            reason: e.to_string(),
        })?;

    alloc_directional_compiled_lens(compiled)
}

/// Deserialize a protolens chain from JSON bytes.
///
/// Returns a handle to the `ProtolensChain` resource.
///
/// # Errors
///
/// Returns `JsError` if the JSON is invalid.
#[wasm_bindgen]
pub fn protolens_from_json(json_bytes: &[u8]) -> Result<u32, JsError> {
    let json_str =
        std::str::from_utf8(json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("invalid UTF-8: {e}"),
        })?;
    let chain = lens::ProtolensChain::from_json(json_str).map_err(|e| {
        WasmError::DeserializationFailed {
            reason: e.to_string(),
        }
    })?;
    Ok(slab::alloc(Resource::ProtolensChain(Box::new(chain))))
}

/// Fuse a protolens chain into a single protolens.
///
/// Composes all steps into a single step with a composite complement.
/// A `CompiledLensDoc` is fused through its structural compatibility chain;
/// document-carried value-level transforms and ordered stage boundaries are
/// discarded. Returns a handle to a new plain `ProtolensChain` containing the
/// fused step.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid or the chain is empty.
#[wasm_bindgen]
pub fn protolens_fuse(chain: u32) -> Result<u32, JsError> {
    let chain_obj = slab::with_resource(chain, |r| Ok(slab::as_protolens_chain(r)?.clone()))?;
    let fused = chain_obj
        .fuse()
        .map_err(|e| WasmError::LensConstructionFailed {
            reason: e.to_string(),
        })?;
    Ok(slab::alloc(Resource::ProtolensChain(Box::new(
        lens::ProtolensChain::new(vec![fused]),
    ))))
}

/// Lift a protolens chain along a theory morphism.
///
/// Given a chain and a `MessagePack`-encoded `TheoryMorphism`, produces
/// a new chain that operates on schemas of the codomain theory. A
/// `CompiledLensDoc` is lifted through its structural compatibility chain;
/// document-carried value-level transforms and ordered stage boundaries are
/// discarded from the returned plain `ProtolensChain`.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid or deserialization fails.
#[wasm_bindgen]
pub fn protolens_lift(chain: u32, morphism_bytes: &[u8]) -> Result<u32, JsError> {
    let chain_obj = slab::with_resource(chain, |r| Ok(slab::as_protolens_chain(r)?.clone()))?;
    let morphism: gat::TheoryMorphism =
        rmp_serde::from_slice(morphism_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;
    let lifted = lens::lift_chain(&chain_obj, &morphism);
    Ok(slab::alloc(Resource::ProtolensChain(Box::new(lifted))))
}

/// Check applicability of a protolens chain against a schema.
///
/// Every structural step is checked against the running schema produced by the
/// preceding step. A directional `CompiledLensDoc` is checked through its
/// structural compatibility chain. Success does not establish that all
/// ordered stages of the accepted document normalize to one group; call
/// [`instantiate_protolens`] for that stronger check.
///
/// Returns `MessagePack`-encoded JSON: `{ "applicable": bool, "reasons": string[] }`.
///
/// # Errors
///
/// Returns `JsError` if either handle is invalid or serialization fails.
#[wasm_bindgen]
pub fn protolens_check_applicability(chain: u32, schema: u32) -> Result<Vec<u8>, JsError> {
    let chain_obj = slab::with_resource(chain, |r| Ok(slab::as_protolens_chain(r)?.clone()))?;
    let schema_obj = slab::with_resource(schema, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&schema_obj);
    let result = chain_obj.check_applicability_with(&schema_obj, &protocol);
    let response = match result {
        Ok(()) => serde_json::json!({ "applicable": true, "reasons": Vec::<String>::new() }),
        Err(reasons) => serde_json::json!({ "applicable": false, "reasons": reasons }),
    };
    rmp_serde::to_vec_named(&response).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Apply a protolens chain to a fleet of schemas.
///
/// A `CompiledLensDoc` is applied through its structural compatibility chain;
/// document-carried value-level transforms and ordered stage boundaries are
/// not executed.
///
/// The `schema_handles` are slab handles to `Schema` resources. Results use
/// the synthetic positional identifiers `schema_0`, `schema_1`, and so on,
/// matching the input order.
///
/// Returns `MessagePack`-encoded fleet result:
/// `{ "applied": [name, ...], "skipped": [[name, [reasons]], ...] }`.
///
/// # Errors
///
/// Returns `JsError` if any handle is invalid or serialization fails.
#[wasm_bindgen]
pub fn protolens_fleet(chain: u32, schema_handles: &[u32]) -> Result<Vec<u8>, JsError> {
    let chain_obj = slab::with_resource(chain, |r| Ok(slab::as_protolens_chain(r)?.clone()))?;

    // Load all schemas from handles.
    let mut schemas: Vec<(panproto_core::gat::Name, panproto_core::schema::Schema)> = Vec::new();
    for (i, &handle) in schema_handles.iter().enumerate() {
        let schema = slab::with_resource(handle, |r| Ok(slab::as_schema(r)?.clone()))?;
        let name = panproto_core::gat::Name::from(format!("schema_{i}"));
        schemas.push((name, schema));
    }

    // Determine protocol from first schema.
    let protocol = if let Some((_, first)) = schemas.first() {
        super::helpers::protocol_of(first)
    } else {
        return rmp_serde::to_vec_named(&serde_json::json!({
            "applied": Vec::<String>::new(),
            "skipped": Vec::<String>::new(),
        }))
        .map_err(|e| JsError::new(&e.to_string()));
    };

    let result = lens::apply_to_fleet(&chain_obj, &schemas, &protocol);

    let applied: Vec<String> = result.applied.iter().map(|(n, _)| n.to_string()).collect();
    let skipped: Vec<(String, Vec<String>)> = result
        .skipped
        .iter()
        .map(|(n, reasons)| (n.to_string(), reasons.clone()))
        .collect();

    let response = serde_json::json!({
        "applied": applied,
        "skipped": skipped,
    });

    rmp_serde::to_vec_named(&response).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Build a protolens chain from a pipeline of step specs.
///
/// Takes `MessagePack`-encoded array of `ProtolensStepSpec` objects.
/// Returns a handle to the composed `ProtolensChain`.
///
/// # Errors
///
/// Returns `JsError` if deserialization or chain construction fails.
#[wasm_bindgen]
pub fn protolens_pipeline(steps_bytes: &[u8]) -> Result<u32, JsError> {
    let specs: Vec<ProtolensStepSpec> =
        rmp_serde::from_slice(steps_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let mut chains = Vec::with_capacity(specs.len());
    for spec in &specs {
        chains.push(build_chain_from_step_spec(spec)?);
    }

    let combined = lens::combinators::pipeline(chains);
    Ok(slab::alloc(Resource::ProtolensChain(Box::new(combined))))
}

/// Auto-generate a protolens with initial morphism hints.
///
/// The `hints_bytes` are `MessagePack`-encoded `HashMap<String, String>`
/// mapping source vertex names to target vertex names. These are used
/// as seed correspondences for the morphism search, enabling alignment
/// across schemas with different NSID namespaces.
///
/// Returns a handle to the generated `ProtolensChain`.
///
/// # Errors
///
/// Returns `JsError` if no morphism is found even with hints.
#[wasm_bindgen]
#[allow(clippy::needless_pass_by_value)]
pub fn auto_generate_protolens_with_hints(
    schema1: u32,
    schema2: u32,
    hints_bytes: &[u8],
    stringency: Option<String>,
) -> Result<u32, JsError> {
    let hints: std::collections::HashMap<String, String> = rmp_serde::from_slice(hints_bytes)
        .map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let s1 = slab::with_resource(schema1, |r| Ok(slab::as_schema(r)?.clone()))?;
    let s2 = slab::with_resource(schema2, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&s1);

    let mut hard_pins = std::collections::HashMap::new();
    for (src, tgt) in &hints {
        hard_pins.insert(gat::Name::from(src.as_str()), gat::Name::from(tgt.as_str()));
    }
    let mut config = lens::auto_lens::AutoLensConfig {
        try_overlap: true,
        search_opts: panproto_core::mig::hom_search::SearchOptions {
            hard_pins,
            ..Default::default()
        },
        ..Default::default()
    };
    if let Some(s) = parse_stringency(stringency.as_deref())? {
        config.stringency = s;
    }

    let result = lens::auto_lens::auto_generate(&s1, &s2, &protocol, &config).map_err(|e| {
        WasmError::LensConstructionFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::ProtolensChain(Box::new(
        result.chain,
    ))))
}

/// Auto-generate a protolens chain with a full hint specification.
///
/// Accepts `MessagePack`-encoded [`panproto_core::lens_dsl::HintSpec`]:
/// `{ anchors: { src: tgt, ... }, constraints: [...] }`.
///
/// Runs forward-chaining anchor derivation and constrained morphism search.
///
/// Returns a handle to the generated [`ProtolensChain`].
#[wasm_bindgen]
pub fn auto_generate_protolens_with_hint_spec(
    schema1: u32,
    schema2: u32,
    hint_spec_bytes: &[u8],
) -> Result<u32, JsError> {
    let hint_spec: panproto_core::lens_dsl::HintSpec = rmp_serde::from_slice(hint_spec_bytes)
        .map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let s1 = slab::with_resource(schema1, |r| Ok(slab::as_schema(r)?.clone()))?;
    let s2 = slab::with_resource(schema2, |r| Ok(slab::as_schema(r)?.clone()))?;
    let protocol = super::helpers::protocol_of(&s1);

    let parts = lens::hint::HintParts {
        anchors: hint_spec.anchors.clone(),
        scope_pairs: hint_spec.scope_pairs(),
        excluded_targets: hint_spec.excluded_target_names(),
        excluded_sources: hint_spec.excluded_source_names(),
        scoring_weights: hint_spec.scoring_weights(),
    };
    let (derived, domain_constraints) = lens::hint::resolve_hints(&parts, &s1, &s2);

    let mut config = lens::auto_lens::AutoLensConfig {
        try_overlap: true,
        ..Default::default()
    };
    if let Some(s) = hint_spec.stringency {
        config.stringency = match s {
            panproto_core::lens_dsl::HintStringency::Strict => Stringency::Strict,
            panproto_core::lens_dsl::HintStringency::Balanced => Stringency::Balanced,
            panproto_core::lens_dsl::HintStringency::Lenient => Stringency::Lenient,
            panproto_core::lens_dsl::HintStringency::Exploratory => Stringency::Exploratory,
        };
    }
    for cluster in &hint_spec.alias_clusters {
        config.alias_dict.add_cluster(cluster);
    }

    let result = lens::auto_lens::auto_generate_with_hints(
        &s1,
        &s2,
        &protocol,
        &config,
        &derived,
        &domain_constraints,
        None,
    )
    .map_err(|e| WasmError::LensConstructionFailed {
        reason: e.to_string(),
    })?;

    Ok(slab::alloc(Resource::ProtolensChain(Box::new(
        result.chain,
    ))))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::api::helpers::default_protocol;

    #[test]
    fn parse_stringency_accepts_tiers_case_insensitive() {
        assert!(matches!(parse_stringency(None), Ok(None)));
        assert!(matches!(parse_stringency(Some("")), Ok(None),));
        assert!(matches!(
            parse_stringency(Some("Strict")),
            Ok(Some(Stringency::Strict)),
        ));
        assert!(matches!(
            parse_stringency(Some("BALANCED")),
            Ok(Some(Stringency::Balanced)),
        ));
        assert!(matches!(
            parse_stringency(Some("lenient")),
            Ok(Some(Stringency::Lenient)),
        ));
        assert!(matches!(
            parse_stringency(Some("Exploratory")),
            Ok(Some(Stringency::Exploratory)),
        ));
    }

    // `parse_stringency` on the error path constructs a `JsError`, which
    // wasm-bindgen's runtime cannot instantiate on non-wasm hosts. We
    // therefore only exercise the error path under the wasm target; the
    // happy paths above are host-neutral because `Ok(None)` / `Ok(Some)`
    // don't touch wasm-bindgen runtime.
    #[cfg(target_arch = "wasm32")]
    #[test]
    fn parse_stringency_rejects_unknown_value() {
        let err = parse_stringency(Some("loose")).expect_err("expected an error");
        let _ = err;
    }

    /// Cross-language serde compatibility: the TS SDK serializes
    /// `HintSpec` via `packToWasm` (msgpack with named fields), and the
    /// Rust side deserializes via `rmp_serde::from_slice`. A silent
    /// field-name or variant-name drift between the two would cause
    /// `auto_generate_protolens_with_hint_spec` to either reject valid
    /// specs or silently drop fields. Lock the Rust side by round-tripping
    /// a fully populated `HintSpec`.
    #[test]
    fn hint_spec_msgpack_round_trip_preserves_every_field() {
        use panproto_core::lens_dsl::{Constraint, HintSpec, HintStringency, PreferencePredicate};
        use std::collections::HashMap;

        let mut anchors = HashMap::new();
        anchors.insert("src.a".to_owned(), "tgt.a".to_owned());

        let original = HintSpec {
            anchors,
            constraints: vec![
                Constraint::Scope {
                    under: "src.a".to_owned(),
                    targets: "tgt.a".to_owned(),
                },
                Constraint::ExcludeTargets {
                    vertices: vec!["tgt.z".to_owned()],
                },
                Constraint::Prefer {
                    predicate: PreferencePredicate::SimilarName { threshold: 0.75 },
                    weight: 1.5,
                },
            ],
            stringency: Some(HintStringency::Lenient),
            alias_clusters: vec![
                vec!["id".to_owned(), "identifier".to_owned()],
                vec!["text".to_owned(), "body".to_owned()],
            ],
        };

        // rmp_serde::to_vec_named matches `packToWasm`'s behavior of
        // emitting named fields (maps). The TS side uses
        // `@msgpack/msgpack.encode` which also emits named maps by
        // default. Using `to_vec_named` here therefore models the wire
        // format the SDK actually produces.
        let bytes =
            rmp_serde::to_vec_named(&original).expect("serialize HintSpec via msgpack-named");
        let decoded: HintSpec =
            rmp_serde::from_slice(&bytes).expect("deserialize HintSpec via msgpack");

        assert_eq!(decoded.anchors, original.anchors);
        assert_eq!(decoded.stringency, original.stringency);
        assert_eq!(decoded.alias_clusters, original.alias_clusters);
        assert_eq!(decoded.constraints.len(), original.constraints.len());
        // Stringency is an untagged string enum on the Rust side and a
        // union-of-string-literals on the TS side; the round trip must
        // preserve the exact tier.
        assert_eq!(decoded.stringency, Some(HintStringency::Lenient));
    }

    fn symmetric_document_source() -> String {
        serde_json::json!({
            "id": "symmetric-demo",
            "source": "left",
            "target": "right",
            "symmetric": {
                "left": [{ "remove_field": "left-only" }],
                "right": [{ "remove_field": "right-only" }]
            }
        })
        .to_string()
    }

    fn directional_compose_document_source() -> String {
        serde_json::json!({
            "id": "directional-root",
            "source": "left",
            "target": "right",
            "compose": {
                "mode": "vertical",
                "lenses": [{ "ref": "symmetric-demo" }]
            }
        })
        .to_string()
    }

    fn assert_directional_boundary_rejects_symmetric(error: &WasmError) {
        assert!(
            matches!(
                error,
                WasmError::LensConstructionFailed { reason }
                    if reason.contains("symmetric lens documents")
                        && reason.contains("symmetric_lens_from_schemas")
                        && reason.contains("symmetric_lens_sync")
            ),
            "{error}"
        );
    }

    fn assert_directional_compose_rejects_symmetric_reference(error: &WasmError) {
        assert!(
            matches!(
                error,
                WasmError::LensConstructionFailed { reason }
                    if reason.contains("symmetric-demo")
                        && reason.contains("symmetric body")
                        && reason.contains("directed compose")
            ),
            "{error}"
        );
    }

    #[test]
    fn directional_document_compile_rejects_a_symmetric_body_without_allocation() {
        let doc = symmetric_document_source();
        let live_before = slab::live_resource_count();
        let error = compile_lens_document_engine(doc.as_bytes(), "json", "record")
            .expect_err("a symmetric body has no directional document handle");

        assert_directional_boundary_rejects_symmetric(&error);
        assert_eq!(
            slab::live_resource_count(),
            live_before,
            "rejection must not allocate a document handle"
        );
    }

    #[test]
    fn directional_document_compile_with_refs_rejects_a_symmetric_reference_without_allocation() {
        let doc = directional_compose_document_source();
        let refs = rmp_serde::to_vec_named(&std::collections::HashMap::from([(
            "symmetric-demo".to_owned(),
            symmetric_document_source(),
        )]))
        .expect("symmetric reference bundle encodes");
        let live_before = slab::live_resource_count();
        let error = compile_lens_document_with_refs_engine(doc.as_bytes(), "json", "record", &refs)
            .expect_err("a directed compose cannot consume a symmetric reference");

        assert_directional_compose_rejects_symmetric_reference(&error);
        assert_eq!(
            slab::live_resource_count(),
            live_before,
            "rejection must not allocate a document handle"
        );
    }

    #[test]
    fn applicability_checks_later_steps_at_the_running_schema() {
        use panproto_core::lens::protolens::elementary::{drop_sort, rename_sort};

        let protocol = default_protocol("applicability-test");
        let schema = panproto_core::schema::SchemaBuilder::new(&protocol)
            .vertex("value", "string", None::<&str>)
            .expect("string vertex")
            .build()
            .expect("schema builds");
        let chain =
            lens::ProtolensChain::new(vec![drop_sort("string"), rename_sort("string", "text")]);
        assert!(
            chain.check_applicability(&schema).is_ok(),
            "the cheap first-step check demonstrates the old false positive"
        );

        let chain_handle = slab::alloc(Resource::ProtolensChain(Box::new(chain)));
        let schema_handle = slab::alloc(Resource::Schema(std::sync::Arc::new(schema)));
        let bytes = protolens_check_applicability(chain_handle, schema_handle)
            .expect("applicability response serializes");
        let response: serde_json::Value =
            rmp_serde::from_slice(&bytes).expect("applicability response decodes");

        assert_eq!(response["applicable"].as_bool(), Some(false));
        let reasons = response["reasons"]
            .as_array()
            .expect("failure reasons are an array");
        assert!(!reasons.is_empty(), "the later-step failure is reported");
        assert!(
            reasons
                .iter()
                .filter_map(serde_json::Value::as_str)
                .any(|reason| reason.contains("string")),
            "the rejected running-schema precondition is named: {reasons:?}"
        );

        slab::free(chain_handle);
        slab::free(schema_handle);
    }

    /// A lens document whose only substantive step is a `compute_field`
    /// compiles to an empty *structural* chain; its content lives in the
    /// value-level field transforms. The compiled handle must carry
    /// those, or a value-transform lens is unreachable from JS.
    #[test]
    fn compile_lens_document_keeps_compute_field_transform() {
        let doc = serde_json::json!({
            "id": "demo",
            "source": "v1",
            "target": "v2",
            "steps": [
                {
                    "compute_field": {
                        "target": "temporalSpan",
                        "expr": "\\r -> { start = 0, ending = 1000 }",
                        "inverse": "\\r -> {}"
                    }
                }
            ]
        })
        .to_string();

        let handle = compile_lens_document(doc.as_bytes(), "json", "rec:body")
            .expect("compile should succeed");

        let (steps, transforms) = slab::with_resource(handle, |r| {
            Ok((
                slab::as_protolens_chain(r)?.steps.len(),
                slab::as_field_transforms(r)?,
            ))
        })
        .expect("handle should hold a compiled lens document");

        assert_eq!(
            steps, 0,
            "a compute_field contributes no structural chain step"
        );
        assert!(
            transforms.values().any(|t| !t.is_empty()),
            "the compute_field must survive compilation as a field transform"
        );

        slab::free(handle);
    }

    /// A purely structural document still compiles, and reports no field
    /// transforms: the two halves are independent.
    #[test]
    fn compile_lens_document_reports_no_transforms_for_structural_doc() {
        let doc = serde_json::json!({
            "id": "structural",
            "source": "v1",
            "target": "v2",
            "steps": [
                { "rename_field": { "old": "before", "new": "after" } }
            ]
        })
        .to_string();

        let handle = compile_lens_document(doc.as_bytes(), "json", "rec:body")
            .expect("compile should succeed");

        let (steps, transforms) = slab::with_resource(handle, |r| {
            Ok((
                slab::as_protolens_chain(r)?.steps.len(),
                slab::as_field_transforms(r)?,
            ))
        })
        .expect("handle should hold a compiled lens document");

        assert_eq!(steps, 1, "a rename_field is a structural step");
        assert!(
            transforms.values().all(Vec::is_empty),
            "a structural-only document carries no field transforms"
        );

        slab::free(handle);
    }

    #[test]
    fn a_compiled_document_with_multiple_groups_is_not_a_single_lens() {
        let protocol = default_protocol("test");
        let schema = panproto_core::schema::SchemaBuilder::new(&protocol)
            .entry("post")
            .vertex("post", "record", None::<&str>)
            .expect("record vertex")
            .vertex("post.text", "string", None::<&str>)
            .expect("field vertex")
            .vertex("post.derived", "string", None::<&str>)
            .expect("computed field vertex")
            .edge("post", "post.text", "prop", Some("text"))
            .expect("field edge")
            .edge("post", "post.derived", "prop", Some("derived"))
            .expect("computed field edge")
            .build()
            .expect("schema builds");
        let schema_handle = slab::alloc(Resource::Schema(std::sync::Arc::new(schema)));
        // The schema declares `derived`, the attribute `compute_field`
        // writes, so instantiation reaches the group refusal.
        let doc = serde_json::json!({
            "id": "ordered",
            "source": "s",
            "target": "t",
            "steps": [
                { "rename_field": { "old": "text", "new": "amount" } },
                { "compute_field": {
                    "target": "derived",
                    "expr": "amount ++ \"!\""
                } }
            ]
        })
        .to_string();

        let chain_handle =
            compile_lens_document(doc.as_bytes(), "json", "post").expect("document compiles");
        let error = instantiate_protolens_engine(chain_handle, schema_handle)
            .expect_err("two normal-form groups are not one lens");
        assert!(
            matches!(
                error,
                WasmError::LensConstructionFailed { ref reason }
                    if reason.contains("lens path has 2 normal-form groups")
            ),
            "{error}"
        );

        slab::free(chain_handle);
        slab::free(schema_handle);
    }

    /// A schema under `protocol` holding `text` and, with `record`, a
    /// record `g` whose field `a` is at a union vertex.
    fn cross_protocol_schema(
        protocol: &panproto_core::schema::Protocol,
        record: bool,
    ) -> panproto_core::schema::Schema {
        let mut builder = panproto_core::schema::SchemaBuilder::new(protocol)
            .vertex("post", "record", None)
            .expect("vertex")
            .vertex("post.text", "string", None)
            .expect("vertex")
            .edge("post", "post.text", "prop", Some("text"))
            .expect("edge");
        if record {
            builder = builder
                .vertex("post.g", "object", None)
                .expect("vertex")
                .edge("post", "post.g", "prop", Some("g"))
                .expect("edge")
                .vertex("post.g.a", "union", None)
                .expect("vertex")
                .edge("post.g", "post.g.a", "prop", Some("a"))
                .expect("edge")
                .vertex("post.g.a.x", "string", None)
                .expect("vertex")
                .variant("post.g.a", "post.g.a.x", Some("x"));
        }
        builder.entry("post").build().expect("schema builds")
    }

    /// `put_json` of a lens whose source schema is read under a protocol
    /// that holds the record `g` whole and whose target schema is read under
    /// one that does not: the source put restores is read back under the
    /// source schema's protocol, so the unedited view puts back.
    #[test]
    fn put_json_reads_the_source_back_under_the_source_schemas_protocol() {
        let protocol = |name: &str, whole: bool| panproto_core::schema::Protocol {
            value_kinds: if whole {
                std::collections::BTreeMap::from([(
                    "object".to_owned(),
                    panproto_core::schema::ScalarKind::Any,
                )])
            } else {
                std::collections::BTreeMap::new()
            },
            obj_kinds: ["record", "string", "object", "union"]
                .into_iter()
                .map(Into::into)
                .collect(),
            ..super::super::helpers::default_protocol(name)
        };
        let source_protocol = protocol("wasm-cross-source", true);
        let target_protocol = protocol("wasm-cross-target", false);
        super::super::helpers::record_built_protocol(&source_protocol);
        super::super::helpers::record_built_protocol(&target_protocol);
        let src = cross_protocol_schema(&source_protocol, true);
        let tgt = cross_protocol_schema(&target_protocol, false);
        let compiled = panproto_core::inst::CompiledMigration {
            surviving_verts: tgt.vertices.keys().cloned().collect(),
            surviving_edges: tgt.edges.keys().cloned().collect(),
            ..panproto_core::inst::CompiledMigration::default()
        };
        let lens_handle = slab::alloc(slab::Resource::MigrationWithSchemas {
            compiled,
            src_schema: std::sync::Arc::new(src),
            tgt_schema: std::sync::Arc::new(tgt),
        });
        let source = serde_json::json!({ "text": "hello", "g": { "a": "kept" } });
        let got = super::super::schema::get_json_engine(
            lens_handle,
            source.to_string().as_bytes(),
            "post",
        )
        .expect("get succeeds");
        let got: serde_json::Value = rmp_serde::from_slice(&got).expect("get result decodes");
        assert_eq!(got["view"], serde_json::json!({ "text": "hello" }));
        let complement: Vec<u8> = got["complement"]
            .as_array()
            .expect("complement is bytes")
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().expect("byte")).expect("byte fits"))
            .collect();
        let restored = super::super::schema::put_json_engine(
            lens_handle,
            &serde_json::to_vec(&got["view"]).expect("view encodes"),
            &complement,
            "post",
        )
        .expect("putting back the unedited view succeeds");
        let restored: serde_json::Value =
            serde_json::from_slice(&restored).expect("restored record decodes");
        assert_eq!(restored, source);
        slab::free(lens_handle);
    }

    /// `put_json` ends with put's gate: with every candidate source put
    /// proposes corrupted, it returns only a source whose JSON, got again,
    /// shows the view it was given, or refuses.
    fn put_json_ends_with_the_gate(lens_handle: u32, view: &serde_json::Value, complement: &[u8]) {
        let injected: [panproto_core::lens::fault::Fault; 3] = [
            panproto_core::lens::fault::faults::moved_integer,
            panproto_core::lens::fault::faults::added_field,
            panproto_core::lens::fault::faults::dropped_child,
        ];
        for fault in injected {
            let found = panproto_core::lens::fault::with_fault(fault, || {
                super::super::schema::put_json_engine(
                    lens_handle,
                    &serde_json::to_vec(view).expect("view encodes"),
                    complement,
                    "rec:body",
                )
            });
            if let Ok(found) = found {
                let again = super::super::schema::get_json_engine(lens_handle, &found, "rec:body")
                    .expect("get of the returned source succeeds");
                let again: serde_json::Value =
                    rmp_serde::from_slice(&again).expect("get result decodes");
                assert_eq!(again["view"], *view);
            }
        }
    }

    /// A computed field whose value is a record round-trips through the
    /// JSON entry points: the view `get_json` writes is read back by
    /// `put_json` under the protocol its schema was built with, which
    /// classifies the field's `object` vertex as holding a value, so the
    /// record is the field's value rather than a subtree the lens never
    /// wrote.
    #[test]
    fn json_round_trip_keeps_a_record_valued_computed_field_a_value() {
        let protocol = panproto_core::schema::Protocol {
            name: "demo-record-value".into(),
            schema_theory: "ThConstrainedGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: ["record-schema", "prop"]
                .into_iter()
                .map(|kind| panproto_core::schema::EdgeRule {
                    edge_kind: kind.into(),
                    src_kinds: vec![],
                    tgt_kinds: vec![],
                })
                .collect(),
            obj_kinds: [
                "rec",
                "rec:body",
                "rec:body.text",
                "string",
                "record",
                "object",
            ]
            .into_iter()
            .map(Into::into)
            .collect(),
            value_kinds: std::collections::BTreeMap::from([(
                "object".to_owned(),
                panproto_core::schema::ScalarKind::Any,
            )]),
            ..Default::default()
        };
        let protocol_handle = super::super::schema::define_protocol(
            &rmp_serde::to_vec_named(&protocol).expect("protocol encodes"),
        )
        .expect("protocol registers");
        let ops = serde_json::json!([
            { "op": "vertex", "id": "rec", "kind": "rec", "nsid": null },
            { "op": "vertex", "id": "rec:body", "kind": "rec:body", "nsid": null },
            { "op": "vertex", "id": "rec:body.text", "kind": "rec:body.text", "nsid": null },
            { "op": "vertex", "id": "rec:body.g", "kind": "object", "nsid": null },
            { "op": "edge", "src": "rec", "tgt": "rec:body", "kind": "record-schema", "name": null },
            { "op": "edge", "src": "rec:body", "tgt": "rec:body.text", "kind": "prop", "name": "text" },
            { "op": "edge", "src": "rec:body", "tgt": "rec:body.g", "kind": "prop", "name": "g" },
        ]);
        let schema_handle = super::super::schema::build_schema(
            protocol_handle,
            &rmp_serde::to_vec_named(&ops).expect("ops encode"),
        )
        .expect("schema builds");
        let document = serde_json::json!({
            "id": "demo.compute-roundtrip",
            "source": "v1",
            "target": "v2",
            "steps": [{ "compute_field": { "target": "g", "expr": "{ a = text }" } }],
        })
        .to_string();
        let chain_handle = compile_lens_document_engine(document.as_bytes(), "json", "rec:body")
            .expect("document compiles");
        let lens_handle =
            instantiate_protolens_engine(chain_handle, schema_handle).expect("lens instantiates");

        let got =
            super::super::schema::get_json_engine(lens_handle, br#"{"text":"hello"}"#, "rec:body")
                .expect("get succeeds");
        let got: serde_json::Value = rmp_serde::from_slice(&got).expect("get result decodes");
        assert_eq!(
            got["view"],
            serde_json::json!({ "text": "hello", "g": { "a": "hello" } })
        );
        let complement: Vec<u8> = got["complement"]
            .as_array()
            .expect("complement is bytes")
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().expect("byte")).expect("byte fits"))
            .collect();

        let restored = super::super::schema::put_json_engine(
            lens_handle,
            &serde_json::to_vec(&got["view"]).expect("view encodes"),
            &complement,
            "rec:body",
        )
        .expect("putting back the unedited view succeeds");
        let restored: serde_json::Value =
            serde_json::from_slice(&restored).expect("restored record decodes");
        assert_eq!(restored, serde_json::json!({ "text": "hello" }));

        put_json_ends_with_the_gate(lens_handle, &got["view"], &complement);

        for handle in [lens_handle, chain_handle, schema_handle, protocol_handle] {
            slab::free(handle);
        }
    }

    /// A lens that renames `text` to `amount` and computes `g` in one stage
    /// round-trips through the JSON entry points. The rename moves `amount`
    /// after `g` in the target schema's edge order, so `put_json` reads the
    /// computed child `g` with the id the source child `text` holds in the
    /// complement; the fold still recognizes it as the computed field.
    /// Register the protocol `demo-rename-compute` and build over it the
    /// body schema `rec:body { text, g }` with string leaves; return the
    /// protocol and schema handles.
    fn rename_compute_schema() -> (u32, u32) {
        let protocol = panproto_core::schema::Protocol {
            name: "demo-rename-compute".into(),
            schema_theory: "ThConstrainedGraph".into(),
            instance_theory: "ThWType".into(),
            edge_rules: ["record-schema", "prop"]
                .into_iter()
                .map(|kind| panproto_core::schema::EdgeRule {
                    edge_kind: kind.into(),
                    src_kinds: vec![],
                    tgt_kinds: vec![],
                })
                .collect(),
            obj_kinds: ["rec", "rec:body", "string"]
                .into_iter()
                .map(Into::into)
                .collect(),
            ..Default::default()
        };
        let protocol_handle = super::super::schema::define_protocol(
            &rmp_serde::to_vec_named(&protocol).expect("protocol encodes"),
        )
        .expect("protocol registers");
        let ops = serde_json::json!([
            { "op": "vertex", "id": "rec", "kind": "rec", "nsid": null },
            { "op": "vertex", "id": "rec:body", "kind": "rec:body", "nsid": null },
            { "op": "vertex", "id": "rec:body.text", "kind": "string", "nsid": null },
            { "op": "vertex", "id": "rec:body.g", "kind": "string", "nsid": null },
            { "op": "edge", "src": "rec", "tgt": "rec:body", "kind": "record-schema", "name": null },
            { "op": "edge", "src": "rec:body", "tgt": "rec:body.text", "kind": "prop", "name": "text" },
            { "op": "edge", "src": "rec:body", "tgt": "rec:body.g", "kind": "prop", "name": "g" },
        ]);
        let schema_handle = super::super::schema::build_schema(
            protocol_handle,
            &rmp_serde::to_vec_named(&ops).expect("ops encode"),
        )
        .expect("schema builds");
        (protocol_handle, schema_handle)
    }

    #[test]
    fn json_round_trip_restores_a_renamed_field_beside_a_computed_field() {
        let (protocol_handle, schema_handle) = rename_compute_schema();
        let document = |steps: serde_json::Value| {
            serde_json::json!({ "id": "demo", "source": "v1", "target": "v2", "steps": steps })
                .to_string()
        };
        let rename = compile_lens_document_engine(
            document(serde_json::json!([
                { "rename_field": { "old": "text", "new": "amount" } }
            ]))
            .as_bytes(),
            "json",
            "rec:body",
        )
        .expect("the rename compiles");
        let compute = compile_lens_document_engine(
            document(serde_json::json!([
                { "compute_field": { "target": "g", "expr": "text ++ \"!\"" } }
            ]))
            .as_bytes(),
            "json",
            "rec:body",
        )
        .expect("the computed field compiles");
        let (chain, field_transforms) = slab::try_get_two(rename, compute, |r1, r2| {
            Ok((
                slab::as_protolens_chain(r1)?.clone(),
                slab::as_field_transforms(r2)?,
            ))
        })
        .expect("both documents are lens documents");
        let one_stage = slab::alloc(compiled_lens_doc_resource(
            chain.clone(),
            field_transforms.clone(),
            vec![panproto_core::lens_dsl::steps::CompiledStage {
                chain,
                field_transforms,
            }],
        ));
        let lens_handle =
            instantiate_protolens_engine(one_stage, schema_handle).expect("lens instantiates");

        let got =
            super::super::schema::get_json_engine(lens_handle, br#"{"text":"hello"}"#, "rec:body")
                .expect("get succeeds");
        let got: serde_json::Value = rmp_serde::from_slice(&got).expect("get result decodes");
        assert_eq!(
            got["view"],
            serde_json::json!({ "amount": "hello", "g": "hello!" })
        );
        let complement: Vec<u8> = got["complement"]
            .as_array()
            .expect("complement is bytes")
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().expect("byte")).expect("byte fits"))
            .collect();

        let restored = super::super::schema::put_json_engine(
            lens_handle,
            &serde_json::to_vec(&got["view"]).expect("view encodes"),
            &complement,
            "rec:body",
        )
        .expect("putting back the unedited view succeeds");
        let restored: serde_json::Value =
            serde_json::from_slice(&restored).expect("restored record decodes");
        assert_eq!(restored, serde_json::json!({ "text": "hello" }));

        for handle in [
            lens_handle,
            one_stage,
            compute,
            rename,
            schema_handle,
            protocol_handle,
        ] {
            slab::free(handle);
        }
    }
}
