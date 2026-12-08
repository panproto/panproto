//! Lens auto-generation, law checking, get/put, composition, and the
//! full protolens chain surface (instantiate, complement spec, diff,
//! compose, JSON I/O, fuse, symmetric lenses, DSL compilation).
//!
//! Ported from `panproto_wasm::api::lens` (see
//! `crates/panproto-wasm/src/api/lens.rs`), with the WASM `WasmError` /
//! `JsError` pair replaced by [`FfiError`], `rmp_serde` replaced by
//! [`crate::canonical`] (CBOR via `ciborium`), and the WASM slab
//! replaced by [`crate::handle`]. Schemas, protolens chains, symmetric
//! lenses, and compiled lenses cross the boundary as slab handles; test
//! instances, complements, diff specs, and complement specs cross as
//! CBOR payloads.

use std::sync::Arc;

use ciborium::value::Value as CborValue;
use panproto_core::{
    inst::WInstance,
    lens::{self, Stringency},
};
use safer_ffi::prelude::*;

use crate::api::helpers::{
    LawCheckResult, ProtolensStepInfo, extract_migration_owned, protocol_for_schema,
};
use crate::canonical;
use crate::error::{FfiError, PpStatus};
use crate::handle::{self, Resource};
use crate::panic::guard;

/// Parse a UTF-8 stringency tier name into the engine [`Stringency`].
///
/// Accepts `strict` / `balanced` / `lenient` / `exploratory`
/// (case-insensitive) or an empty slice (the engine default, `None`).
///
/// # Errors
///
/// Returns [`FfiError::Operation`] for an unrecognized tier name or
/// non-UTF-8 bytes.
fn parse_stringency(raw: &[u8]) -> Result<Option<Stringency>, FfiError> {
    let text = std::str::from_utf8(raw)
        .map_err(|e| FfiError::Operation(format!("invalid stringency UTF-8: {e}")))?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "strict" => Ok(Some(Stringency::Strict)),
        "balanced" => Ok(Some(Stringency::Balanced)),
        "lenient" => Ok(Some(Stringency::Lenient)),
        "exploratory" => Ok(Some(Stringency::Exploratory)),
        other => Err(FfiError::Operation(format!(
            "unknown stringency '{other}'; expected strict, balanced, lenient, or exploratory"
        ))),
    }
}

/// Allocate a directional compiled-document resource after ruling out the
/// symmetric body shape, whose two legs cannot be represented by this handle.
fn alloc_directional_compiled_lens(
    compiled: panproto_core::lens_dsl::CompiledLens,
) -> Result<u32, FfiError> {
    if compiled.symmetric.is_some() {
        return Err(FfiError::Operation(
            "lens DSL compile: symmetric lens documents are not accepted by the directional lens-document compile boundary (pp_lens_compile_document or pp_lens_compile_document_with_refs); use pp_lens_symmetric_from_schemas and pp_lens_symmetric_sync"
                .to_owned(),
        ));
    }
    Ok(handle::alloc(Resource::CompiledLensDoc(Box::new(compiled))))
}

/// Build the CBOR payload returned by [`pp_lens_get_record`]: a two-key
/// map `{ "view": bytes, "complement": bytes }` whose values are CBOR
/// byte strings each holding a self-contained CBOR item (the projected
/// `WInstance` and the `Complement`).
///
/// Framing the inner items as byte strings (rather than nested maps)
/// lets the host decode the outer map and then run its existing
/// whole-blob `decodeInstance` / `decodeComplement` codecs on each
/// field, mirroring how the Haskell `lensGet` reads them back.
///
/// # Errors
///
/// Returns [`FfiError::Serialization`] if either inner item fails to
/// encode.
fn encode_get_record(
    view: &WInstance,
    complement: &[lens::Complement],
) -> Result<Vec<u8>, FfiError> {
    let view_bytes = canonical::encode(view)?;
    let comp_bytes = encode_staged_complement(complement)?;
    let payload = CborValue::Map(vec![
        (
            CborValue::Text("view".to_owned()),
            CborValue::Bytes(view_bytes),
        ),
        (
            CborValue::Text("complement".to_owned()),
            CborValue::Bytes(comp_bytes),
        ),
    ]);
    canonical::encode(&payload)
}

/// The [`lens::Complement`] fields keyed by a `(u32, u32)` tuple.
/// `panproto-inst` serializes both as CBOR *lists of `[ [k0, k1], edge ]`
/// pairs*, which is the shape the Haskell `Panproto.Instance` complement
/// codec models them with (its `decodePairMap` / `encodePairMap`), so the
/// two sides agree and nothing is rewritten on the way out. A CBOR *map*
/// (array key, value) is `ciborium`'s default for a tuple-keyed
/// `HashMap` and is what an older encoding of a complement carries, so
/// these are the fields [`decode_complement_from_host`] normalizes when
/// it meets one. The other map fields are `u32`-keyed and agree on both
/// conventions.
const COMPLEMENT_PAIR_MAP_FIELDS: [&str; 2] = ["contraction_choices", "arc_edges"];

/// Encode a [`lens::Complement`] in the CBOR shape the Haskell host
/// decodes.
///
/// # Errors
///
/// Returns [`FfiError::Serialization`] if serialization fails.
fn encode_complement_for_host(complement: &lens::Complement) -> Result<Vec<u8>, FfiError> {
    canonical::encode(complement)
}

/// Decode a [`lens::Complement`] from the CBOR shape the Haskell host
/// encodes: the inverse of [`encode_complement_for_host`].
///
/// Tolerates a complement whose [`COMPLEMENT_PAIR_MAP_FIELDS`] carry the
/// CBOR map shape, which is what an encoding written before those fields
/// became lists of pairs holds, so both conventions decode.
///
/// # Errors
///
/// Returns [`FfiError::Serialization`] if (de)serialization fails. Bytes
/// that fail to decode in either shape report the failure against the
/// bytes as they were given. A complement whose envelope names another
/// format or layout is [`FfiError::Operation`], as
/// [`canonical::decode_complement`] reports it.
fn decode_complement_from_host(bytes: &[u8]) -> Result<lens::Complement, FfiError> {
    match canonical::decode_complement(bytes) {
        Ok(complement) => Ok(complement),
        // Only bytes that are not a complement as given can be an older
        // encoding; a complement refused for its format or envelope is
        // refused whatever its maps look like.
        Err(err @ FfiError::Serialization(_)) => {
            let Ok(mut value) = canonical::decode::<CborValue>(bytes) else {
                return Err(err);
            };
            if !normalize_complement_pair_maps(&mut value) {
                return Err(err);
            }
            let normalized = canonical::encode(&value)?;
            match canonical::decode_complement(&normalized) {
                Ok(complement) => Ok(complement),
                Err(FfiError::Serialization(_)) => Err(err),
                Err(refused) => Err(refused),
            }
        }
        Err(err) => Err(err),
    }
}

/// Rewrite any of the [`COMPLEMENT_PAIR_MAP_FIELDS`] of a CBOR-`Map`
/// complement that carries the map shape `{ [k0,k1]: edge, … }` into the
/// list shape `[ [[k0,k1], edge], … ]` the field deserializes from.
///
/// Returns whether anything was rewritten, so a caller can tell a
/// wrong-shaped complement from one that simply does not decode.
fn normalize_complement_pair_maps(value: &mut CborValue) -> bool {
    let CborValue::Map(entries) = value else {
        return false;
    };
    let mut rewrote = false;
    for (key, field) in entries.iter_mut() {
        let CborValue::Text(name) = key else { continue };
        if !COMPLEMENT_PAIR_MAP_FIELDS.contains(&name.as_str()) {
            continue;
        }
        if let CborValue::Map(pairs) = field {
            let list = pairs
                .drain(..)
                .map(|(k, v)| CborValue::Array(vec![k, v]))
                .collect();
            *field = CborValue::Array(list);
            rewrote = true;
        }
    }
    rewrote
}

/// Auto-generate a protolens chain between two schemas.
///
/// `schema1` and `schema2` are
/// [`Resource::Schema`](crate::handle::Resource) handles; `stringency`
/// is the UTF-8 tier name (`strict`/`balanced`/`lenient`/`exploratory`,
/// empty for default). On success, `out_handle` receives a fresh
/// [`Resource::ProtolensChain`](crate::handle::Resource) handle. Calls
/// `lens::auto_generate`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_auto_generate_protolens(
    schema1: u32,
    schema2: u32,
    stringency: c_slice::Ref<'_, u8>,
    out_handle: &mut u32,
) -> i32 {
    guard(|| {
        let tier = parse_stringency(stringency.as_slice())?;
        let (src, tgt) = handle::with_two_resources(schema1, schema2, |r1, r2| {
            Ok((r1.as_schema_arc()?, r2.as_schema_arc()?))
        })?;
        let protocol = protocol_for_schema(&src);

        let mut config = lens::AutoLensConfig::default();
        if let Some(s) = tier {
            config.stringency = s;
        }
        let result = lens::auto_generate(&src, &tgt, &protocol, &config)
            .map_err(|e| FfiError::Operation(format!("auto_generate: {e}")))?;

        *out_handle = handle::alloc(Resource::ProtolensChain(Box::new(result.chain)));
        Ok(PpStatus::Ok)
    })
}

/// Auto-generate up to `top_n` ranked candidate lenses.
///
/// `schema1` and `schema2` are schema handles; `stringency` is the
/// UTF-8 tier name. On success, `out` receives a CBOR-encoded
/// `{ candidates, coerce_proposals }` record. Calls
/// `lens::auto_generate_candidates`.
///
/// Each candidate entry carries its instantiable `chain`: the candidate's
/// `ProtolensChain` serialized in the same JSON shape
/// `ProtolensChain::to_json` emits, so the host can feed it back through
/// `pp_protolens_from_json` and `pp_protolens_instantiate` to obtain a
/// runnable lens. The score, coverage, quality, strategies, and per-step
/// explanations travel alongside it.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_auto_generate_candidates(
    schema1: u32,
    schema2: u32,
    top_n: u32,
    stringency: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let tier = parse_stringency(stringency.as_slice())?;
        let (src, tgt) = handle::with_two_resources(schema1, schema2, |r1, r2| {
            Ok((r1.as_schema_arc()?, r2.as_schema_arc()?))
        })?;
        let protocol = protocol_for_schema(&src);

        let mut config = lens::AutoLensConfig::default();
        if let Some(s) = tier {
            config.stringency = s;
        }
        let candidates =
            lens::auto_generate_candidates(&src, &tgt, &protocol, &config, top_n as usize)
                .map_err(|e| FfiError::Operation(format!("auto_generate_candidates: {e}")))?;

        // Exploratory-tier coerce proposals are a property of the run,
        // not of any individual candidate; surface them by running a
        // single alignment at the same config. If candidates were found
        // but that alignment errors, the engine is inconsistent, so the
        // error is surfaced rather than swallowed.
        let coerce_proposals = if candidates.is_empty() {
            Vec::new()
        } else {
            let result = lens::auto_generate(&src, &tgt, &protocol, &config).map_err(|e| {
                FfiError::Operation(format!(
                    "candidates were found but coerce-proposal alignment failed: {e}"
                ))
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
                // Embed each candidate's chain in the same serde shape
                // `ProtolensChain::to_json` emits, so the host can
                // round-trip it through `pp_protolens_from_json`.
                let chain = serde_json::to_value(&c.chain).map_err(|e| {
                    FfiError::Serialization(format!("candidate chain serialize: {e}"))
                })?;
                Ok(serde_json::json!({
                    "quality": c.quality,
                    "coverage": c.coverage,
                    "score": c.score(),
                    "strategies_used": c.strategies_used,
                    "chain": chain,
                    "steps": c.steps.iter().map(|s| serde_json::json!({
                        "kind": s.kind,
                        "explanation": s.explanation,
                        "confidence": s.confidence,
                        "strategy": s.strategy,
                    })).collect::<Vec<_>>(),
                }))
            })
            .collect::<Result<Vec<_>, FfiError>>()?;

        let wrapper = serde_json::json!({
            "candidates": candidates_payload,
            "coerce_proposals": coerce_proposals,
        });

        *out = canonical::encode(&wrapper)?.into();
        Ok(PpStatus::Ok)
    })
}

/// The lens a resource holds: a compiled migration with its schemas is a lens
/// of one stage.
fn staged_lens(r: &Resource) -> Result<lens::StagedLens, FfiError> {
    if let Resource::StagedLens(staged) = r {
        return Ok((**staged).clone());
    }
    let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
    Ok(lens::Lens {
        compiled,
        src_schema,
        tgt_schema,
    }
    .into())
}

/// The lens of a migration/lens handle.
fn lens_from_handle(migration: u32) -> Result<lens::StagedLens, FfiError> {
    handle::with_resource(migration, staged_lens)
}

/// A handle to `staged`, a compiled migration with its schemas where it has one
/// stage.
fn alloc_staged_lens(staged: lens::StagedLens) -> u32 {
    let Some(only) = staged.single() else {
        return handle::alloc(Resource::StagedLens(Box::new(staged)));
    };
    handle::alloc(Resource::MigrationWithSchemas {
        compiled: Box::new(only.compiled.clone()),
        src_schema: Arc::new(only.src_schema.clone()),
        tgt_schema: Arc::new(only.tgt_schema.clone()),
    })
}

/// The bytes of a complement: those of its one part, or, for a lens of several
/// stages, the CBOR map `{ stages: [bytes, …] }` of the bytes of each part.
fn encode_staged_complement(complement: &[lens::Complement]) -> Result<Vec<u8>, FfiError> {
    if let [only] = complement {
        return encode_complement_for_host(only);
    }
    let parts = complement
        .iter()
        .map(|part| encode_complement_for_host(part).map(CborValue::Bytes))
        .collect::<Result<_, _>>()?;
    canonical::encode(&CborValue::Map(vec![(
        CborValue::Text("stages".to_owned()),
        CborValue::Array(parts),
    )]))
}

/// Decode the complement of a lens of `stage_count` stages: the inverse of
/// [`encode_staged_complement`], with the checks of
/// [`decode_complement_from_host`] on each part.
fn decode_staged_complement(
    bytes: &[u8],
    stage_count: usize,
) -> Result<Vec<lens::Complement>, FfiError> {
    if stage_count == 1 {
        return Ok(vec![decode_complement_from_host(bytes)?]);
    }
    let malformed = || {
        FfiError::Serialization(format!(
            "the complement of a lens of {stage_count} stages is a map of its stages"
        ))
    };
    let CborValue::Map(entries) = canonical::decode(bytes)? else {
        return Err(malformed());
    };
    let Some((_, CborValue::Array(parts))) = entries
        .into_iter()
        .find(|(key, _)| *key == CborValue::Text("stages".to_owned()))
    else {
        return Err(malformed());
    };
    parts
        .iter()
        .map(|part| match part {
            CborValue::Bytes(bytes) => decode_complement_from_host(bytes),
            _ => Err(malformed()),
        })
        .collect()
}

/// Encode a law-check outcome as a [`LawCheckResult`].
fn law_result(outcome: Result<(), lens::LawViolation>) -> LawCheckResult {
    match outcome {
        Ok(()) => LawCheckResult {
            holds: true,
            violation: None,
        },
        Err(e) => LawCheckResult {
            holds: false,
            violation: Some(e.to_string()),
        },
    }
}

/// Run the five strict lens gates on a test instance.
///
/// `migration` is a migration/lens handle; `instance` is a CBOR-encoded
/// `WInstance`. On success, `out` receives a CBOR-encoded
/// [`LawCheckResult`]. The gates run in order: `GetPut`, `PutGet`, totality
/// over the finite single-step basis, `PutTwice`, and congruence. Calls
/// `lens::check_laws`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_check_laws(
    migration: u32,
    instance: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let inst: WInstance = canonical::decode(instance.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let result = law_result(lens_obj.check_stages(&inst, lens::check_laws));
        *out = canonical::encode(&result)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Check the `GetPut` lens law on a test instance.
///
/// Arguments and payload match [`pp_lens_check_laws`]. Calls
/// `lens::check_get_put`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_check_get_put(
    migration: u32,
    instance: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let inst: WInstance = canonical::decode(instance.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let result = law_result(lens_obj.check_stages(&inst, lens::check_get_put));
        *out = canonical::encode(&result)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Check the `PutGet` lens law on a test instance.
///
/// Arguments and payload match [`pp_lens_check_laws`]. Calls
/// `lens::check_put_get`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_check_put_get(
    migration: u32,
    instance: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let inst: WInstance = canonical::decode(instance.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let result = law_result(lens_obj.check_stages(&inst, lens::check_put_get));
        *out = canonical::encode(&result)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Bidirectional get: extract a view and complement from a record.
///
/// `migration` is a migration/lens handle; `record` is a CBOR-encoded
/// `WInstance`. On success, `out` receives a CBOR-encoded
/// `{ view: WInstance, complement: Complement }`. Calls `lens::get`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_get_record(
    migration: u32,
    record: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let source: WInstance = canonical::decode(record.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let (view, complement) = lens_obj
            .get(&source)
            .map_err(|e| FfiError::Operation(format!("get: {e}")))?;
        *out = encode_get_record(&view, &complement)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Bidirectional put: restore a record from a view and complement.
///
/// `migration` is a migration/lens handle; `view` and `complement` are
/// CBOR-encoded `WInstance` and `Complement`. On success, `out`
/// receives the CBOR-encoded restored `WInstance`. Calls `lens::put`.
///
/// `view` must carry the node ids `get` gave it, which the complement
/// keys its residue by. A view read from JSON (`pp_inst_json_to_instance`)
/// is numbered afresh, and putting it here can lose a dropped field while
/// reporting success: put a JSON view with [`pp_lens_put_json`], or pass a
/// view parsed some other way through [`pp_lens_align_view`] first.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_put_record(
    migration: u32,
    view: c_slice::Ref<'_, u8>,
    complement: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let view_inst: WInstance = canonical::decode(view.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let comp = decode_staged_complement(complement.as_slice(), lens_obj.stage_count())?;
        let restored = lens_obj
            .put(&view_inst, &comp)
            .map_err(|e| FfiError::Operation(format!("put: {e}")))?;
        *out = canonical::encode(&restored)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Bidirectional put from a JSON view: restore a record from a view
/// that went through JSON and the complement `get` returned with it.
///
/// `migration` is a migration/lens handle; `view_json` is raw JSON bytes
/// (not CBOR), as `pp_inst_to_json` writes the view; `complement` is the
/// CBOR-encoded `Complement` from [`pp_lens_get_record`]. The view is read
/// under the lens's target schema, rooted at the vertex the complement
/// records for the root of the view `get` returned and put with
/// `lens::StagedLens::put_serialized`, which aligns it to the complement,
/// folds its computed fields back among their nodes' fields, puts it, and
/// returns the source only once the source's JSON, read back, has a `get`
/// whose JSON is the view's. On success, `out` receives the restored
/// record as JSON bytes.
///
/// A complement that records no view positions, a view that does not
/// parse under the target schema, and a put that refuses the view are
/// [`FfiError::Operation`]; bytes that are not JSON are
/// [`FfiError::Serialization`].
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_put_json(
    migration: u32,
    view_json: c_slice::Ref<'_, u8>,
    complement: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let json: serde_json::Value = serde_json::from_slice(view_json.as_slice())
            .map_err(|e| FfiError::Serialization(e.to_string()))?;
        let lens_obj = lens_from_handle(migration)?;
        let comp = decode_staged_complement(complement.as_slice(), lens_obj.stage_count())?;
        let restored_json = lens_obj
            .put_serialized(&protocol_for_schema, &json, &comp)
            .map_err(|e| FfiError::Operation(format!("put: {e}")))?;
        *out = serde_json::to_vec(&restored_json)
            .map_err(|e| FfiError::Serialization(e.to_string()))?
            .into();
        Ok(PpStatus::Ok)
    })
}

/// Align a view read from a serialization to its complement, ready for
/// [`pp_lens_put_record`].
///
/// `migration` is a migration/lens handle; `view` is the CBOR-encoded
/// `WInstance` a reader that keeps no node ids returned (such as
/// `pp_inst_json_to_instance`); `complement` is the CBOR-encoded
/// `Complement` from the `get` that produced the view. Each node at a
/// position `get` produced takes the id `get` gave it and a node the view
/// adds takes a fresh one (`lens::align_view_to_complement`), then each
/// computed field the reader read as a child moves back among its node's
/// fields (`lens::fold_computed_children_into_fields`). On success, `out`
/// receives the CBOR-encoded aligned `WInstance`.
///
/// A complement that records no view positions, a view rooted at another
/// vertex than the view `get` returned, and exhausted fresh ids are
/// [`FfiError::Operation`].
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_align_view(
    migration: u32,
    view: c_slice::Ref<'_, u8>,
    complement: c_slice::Ref<'_, u8>,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let view_inst: WInstance = canonical::decode(view.as_slice())?;
        let lens_obj = lens_from_handle(migration)?;
        let comp = decode_staged_complement(complement.as_slice(), lens_obj.stage_count())?;
        let aligned = lens_obj
            .align_view(&view_inst, &comp)
            .map_err(|e| FfiError::Operation(format!("align_view: {e}")))?;
        *out = canonical::encode(&aligned)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Compose two lenses sequentially.
///
/// `l1` and `l2` are migration/lens handles. On success, `out_handle`
/// receives a fresh lens handle:
/// [`Resource::MigrationWithSchemas`](crate::handle::Resource) where one
/// migration composes the two, and a lens of several stages otherwise.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_compose(l1: u32, l2: u32, out_handle: &mut u32) -> i32 {
    guard(|| {
        let (lens1, lens2) =
            handle::with_two_resources(l1, l2, |r1, r2| Ok((staged_lens(r1)?, staged_lens(r2)?)))?;
        let composed = lens1
            .compose(&lens2)
            .map_err(|e| FfiError::Operation(format!("compose: {e}")))?;
        *out_handle = alloc_staged_lens(composed);
        Ok(PpStatus::Ok)
    })
}

/// Instantiate a protolens chain at a specific schema.
///
/// `chain` is a [`Resource::ProtolensChain`](crate::handle::Resource) or
/// compiled lens-document handle; `schema` is a
/// [`Resource::Schema`](crate::handle::Resource) handle. On success,
/// `out_handle` receives a fresh lens handle:
/// [`Resource::MigrationWithSchemas`](crate::handle::Resource) where one
/// migration composes the steps, and a lens of several stages otherwise.
/// Compiled documents retain value transforms at their stage positions.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_instantiate(chain: u32, schema: u32, out_handle: &mut u32) -> i32 {
    guard(|| {
        let (chain_val, compiled_doc, schema_val) =
            handle::with_two_resources(chain, schema, |r1, r2| {
                let (chain_val, compiled_doc) = match r1 {
                    Resource::CompiledLensDoc(compiled) => (None, Some((**compiled).clone())),
                    _ => (Some(r1.as_protolens_chain()?.clone()), None),
                };
                Ok((chain_val, compiled_doc, r2.as_schema_arc()?))
            })?;
        let protocol = protocol_for_schema(&schema_val);

        let staged = if let Some(compiled) = compiled_doc {
            compiled.instantiate_staged(&schema_val, &protocol)
        } else {
            let chain = chain_val
                .ok_or_else(|| FfiError::Operation("missing protolens chain".to_owned()))?;
            chain.instantiate_staged(&schema_val, &protocol)
        }
        .map_err(|e| FfiError::Operation(format!("instantiate: {e}")))?;
        *out_handle = alloc_staged_lens(staged);
        Ok(PpStatus::Ok)
    })
}

/// Get the complement spec for a protolens chain at a schema.
///
/// `chain` is a `ProtolensChain` or chain-compatible `CompiledLensDoc` handle;
/// `schema` is a schema handle. A compiled document is inspected through its
/// compatibility-chain projection, which omits ordered stage boundaries and
/// value transforms. On success, `out` receives a CBOR-encoded
/// `panproto_core::lens::ComplementSpec`. Calls
/// `lens::chain_complement_spec`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_complement_spec(chain: u32, schema: u32, out: &mut repr_c::Vec<u8>) -> i32 {
    guard(|| {
        let (chain_val, schema_val) = handle::with_two_resources(chain, schema, |r1, r2| {
            Ok((r1.as_protolens_chain()?.clone(), r2.as_schema_arc()?))
        })?;
        let protocol = protocol_for_schema(&schema_val);

        let spec = lens::chain_complement_spec(&chain_val, &schema_val, &protocol);
        *out = canonical::encode(&spec)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Build a protolens chain from a diff spec.
///
/// `diff` is a CBOR-encoded `panproto_core::lens::DiffSpec`; `schema1`
/// and `schema2` are schema handles. On success, `out_handle` receives
/// a fresh [`Resource::ProtolensChain`](crate::handle::Resource)
/// handle. Calls `lens::diff_to_protolens`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_from_diff(
    diff: c_slice::Ref<'_, u8>,
    schema1: u32,
    schema2: u32,
    out_handle: &mut u32,
) -> i32 {
    guard(|| {
        let diff_spec: lens::DiffSpec = canonical::decode(diff.as_slice())?;
        let (src, tgt) = handle::with_two_resources(schema1, schema2, |r1, r2| {
            Ok((r1.as_schema_arc()?, r2.as_schema_arc()?))
        })?;

        let chain = lens::diff_to_protolens(&diff_spec, &src, &tgt)
            .map_err(|e| FfiError::Operation(format!("diff_to_protolens: {e}")))?;

        *out_handle = handle::alloc(Resource::ProtolensChain(Box::new(chain)));
        Ok(PpStatus::Ok)
    })
}

/// Compose two protolens chains.
///
/// `chain1` and `chain2` are `ProtolensChain` or chain-compatible
/// `CompiledLensDoc` handles. Compiled documents contribute only their
/// compatibility-chain projections, so the result does not retain ordered
/// stage boundaries or value transforms. On success,
/// `out_handle` receives a fresh
/// [`Resource::ProtolensChain`](crate::handle::Resource) handle holding
/// the concatenated steps.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_compose(chain1: u32, chain2: u32, out_handle: &mut u32) -> i32 {
    guard(|| {
        let (c1, c2) = handle::with_two_resources(chain1, chain2, |r1, r2| {
            Ok((
                r1.as_protolens_chain()?.clone(),
                r2.as_protolens_chain()?.clone(),
            ))
        })?;

        let mut combined_steps = c1.steps;
        combined_steps.extend(c2.steps);

        *out_handle = handle::alloc(Resource::ProtolensChain(Box::new(
            lens::ProtolensChain::new(combined_steps),
        )));
        Ok(PpStatus::Ok)
    })
}

/// Serialize a protolens chain to JSON.
///
/// `chain` is a `ProtolensChain` or chain-compatible `CompiledLensDoc` handle.
/// A compiled document is summarized through its compatibility-chain
/// projection, so ordered stage boundaries and value transforms are absent.
/// On success, `out` receives JSON bytes describing each projected step
/// (name, endofunctors, lossless flag) per [`ProtolensStepInfo`]. This is a
/// lossy inspection summary, not the serialized `ProtolensChain` shape
/// accepted by [`pp_protolens_from_json`].
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_chain_to_json(chain: u32, out: &mut repr_c::Vec<u8>) -> i32 {
    guard(|| {
        let steps = handle::with_resource(chain, |r| {
            let chain_val = r.as_protolens_chain()?;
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

        let bytes =
            serde_json::to_vec(&steps).map_err(|e| FfiError::Serialization(e.to_string()))?;
        *out = bytes.into();
        Ok(PpStatus::Ok)
    })
}

/// Deserialize a protolens chain from JSON.
///
/// `json` is raw JSON bytes. On success, `out_handle` receives a fresh
/// [`Resource::ProtolensChain`](crate::handle::Resource) handle. Calls
/// `ProtolensChain::from_json`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_from_json(json: c_slice::Ref<'_, u8>, out_handle: &mut u32) -> i32 {
    guard(|| {
        let json_str = std::str::from_utf8(json.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid JSON UTF-8: {e}")))?;
        let chain = lens::ProtolensChain::from_json(json_str)
            .map_err(|e| FfiError::Operation(format!("from_json: {e}")))?;
        *out_handle = handle::alloc(Resource::ProtolensChain(Box::new(chain)));
        Ok(PpStatus::Ok)
    })
}

/// Fuse a protolens chain into a single composite step.
///
/// `chain` is a `ProtolensChain` or chain-compatible `CompiledLensDoc` handle.
/// A compiled document contributes only its compatibility-chain projection,
/// so the result does not retain ordered stage boundaries or value transforms.
/// On success, `out_handle` receives a fresh
/// [`Resource::ProtolensChain`](crate::handle::Resource) handle holding
/// the fused step. Calls `ProtolensChain::fuse`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_protolens_fuse(chain: u32, out_handle: &mut u32) -> i32 {
    guard(|| {
        let chain_obj = handle::with_resource(chain, |r| Ok(r.as_protolens_chain()?.clone()))?;
        let fused = chain_obj
            .fuse()
            .map_err(|e| FfiError::Operation(format!("fuse: {e}")))?;
        *out_handle = handle::alloc(Resource::ProtolensChain(Box::new(
            lens::ProtolensChain::new(vec![fused]),
        )));
        Ok(PpStatus::Ok)
    })
}

/// Auto-generate a symmetric lens from two schemas.
///
/// `schema1` and `schema2` are
/// [`Resource::Schema`](crate::handle::Resource) handles. On success,
/// `out_handle` receives a fresh
/// [`Resource::SymmetricLensHandle`](crate::handle::Resource) handle.
/// Calls `SymmetricLens::auto_symmetric`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_symmetric_from_schemas(schema1: u32, schema2: u32, out_handle: &mut u32) -> i32 {
    guard(|| {
        let (left, right) = handle::with_two_resources(schema1, schema2, |r1, r2| {
            Ok((r1.as_schema_arc()?, r2.as_schema_arc()?))
        })?;
        let protocol = protocol_for_schema(&left);
        let config = lens::AutoLensConfig::default();

        let sym = lens::SymmetricLens::auto_symmetric(&left, &right, &protocol, &config)
            .map_err(|e| FfiError::Operation(format!("auto_symmetric: {e}")))?;

        *out_handle = handle::alloc(Resource::SymmetricLensHandle(Box::new(sym)));
        Ok(PpStatus::Ok)
    })
}

/// Sync data through a symmetric lens.
///
/// `sym_lens` is a symmetric-lens handle; `view` and `complement` are
/// CBOR-encoded `WInstance` and `Complement`; `direction` is `0`
/// (left-to-right) or `1` (right-to-left). On success, `out` receives
/// the CBOR-encoded synced `WInstance`. Calls
/// `SymmetricLens::sync_left_to_right` / `sync_right_to_left`.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_symmetric_sync(
    sym_lens: u32,
    view: c_slice::Ref<'_, u8>,
    complement: c_slice::Ref<'_, u8>,
    direction: u8,
    out: &mut repr_c::Vec<u8>,
) -> i32 {
    guard(|| {
        let view_instance: WInstance = canonical::decode(view.as_slice())?;
        let comp = decode_complement_from_host(complement.as_slice())?;

        let (result_view, _result_complement) = handle::with_resource(sym_lens, |r| {
            let sym = r.as_symmetric_lens()?;
            match direction {
                0 => sym
                    .sync_left_to_right(&view_instance, &comp)
                    .map_err(|e| FfiError::Operation(format!("sync_left_to_right: {e}"))),
                1 => sym
                    .sync_right_to_left(&view_instance, &comp)
                    .map_err(|e| FfiError::Operation(format!("sync_right_to_left: {e}"))),
                other => Err(FfiError::Operation(format!(
                    "invalid direction: {other}, expected 0 or 1"
                ))),
            }
        })?;

        *out = canonical::encode(&result_view)?.into();
        Ok(PpStatus::Ok)
    })
}

/// Compile a lens DSL document into a chain-compatible document handle.
///
/// `source` is UTF-8 DSL source; `format` is the UTF-8 format name
/// (`json` or `yaml`); `body_vertex` is the UTF-8 parent vertex id for
/// field-level steps. On success, `out_handle` receives a fresh
/// [`Resource::CompiledLensDoc`](crate::handle::Resource) handle. Calls
/// `panproto_core::lens_dsl::{eval, compile}`.
/// This directional entry point rejects a `symmetric` body; use
/// [`pp_lens_symmetric_from_schemas`] and [`pp_lens_symmetric_sync`] for the
/// symmetric boundary. An accepted handle retains the directional document's
/// ordered structural and value-transform stages. [`pp_protolens_instantiate`]
/// accepts it only when normalization yields one concrete lens group.
///
/// Nickel (`ncl`) is intentionally unsupported here, matching the WASM
/// boundary: Nickel evaluation requires a filesystem for its contract
/// imports, so callers precompile Nickel to JSON on the host.
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_compile_document(
    source: c_slice::Ref<'_, u8>,
    format: c_slice::Ref<'_, u8>,
    body_vertex: c_slice::Ref<'_, u8>,
    out_handle: &mut u32,
) -> i32 {
    guard(|| {
        let source_str = std::str::from_utf8(source.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid source UTF-8: {e}")))?;
        let format_str = std::str::from_utf8(format.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid format UTF-8: {e}")))?;
        let body = std::str::from_utf8(body_vertex.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid body_vertex UTF-8: {e}")))?;

        let doc = match format_str {
            "json" => panproto_core::lens_dsl::eval::eval_json(source_str),
            "yaml" | "yml" => panproto_core::lens_dsl::eval::eval_yaml(source_str),
            other => {
                return Err(FfiError::Operation(format!(
                    "unsupported lens DSL format '{other}'; expected 'json' or 'yaml'"
                )));
            }
        }
        .map_err(|e| FfiError::Operation(format!("lens DSL eval: {e}")))?;

        let compiled = panproto_core::lens_dsl::compile(&doc, body, &|_| None)
            .map_err(|e| FfiError::Operation(format!("lens DSL compile: {e}")))?;

        *out_handle = alloc_directional_compiled_lens(compiled)?;
        Ok(PpStatus::Ok)
    })
}

/// Compile a lens DSL document, resolving `compose` named references
/// against a bundle of sibling documents.
///
/// `source`, `format`, and `body_vertex` match
/// [`pp_lens_compile_document`]. `refs` is a CBOR-encoded
/// `map<string, string>` from each referenced lens `id` to its document
/// source (in the same `format`); a `compose` body's `ref` entries are
/// resolved against this map. On success, `out_handle` receives a fresh
/// [`Resource::CompiledLensDoc`](crate::handle::Resource) handle. Calls
/// `panproto_core::lens_dsl::compile_with_refs`.
/// This is the same directional boundary as [`pp_lens_compile_document`]: a
/// root document with a `symmetric` body is rejected before allocation. A
/// directed `compose` body is also rejected if any referenced document is
/// symmetric, because selecting one leg would discard the referenced span.
///
/// Nickel (`ncl`) is intentionally unsupported, matching
/// [`pp_lens_compile_document`].
#[must_use = "FFI status codes should not be discarded"]
#[ffi_export]
pub fn pp_lens_compile_document_with_refs(
    source: c_slice::Ref<'_, u8>,
    format: c_slice::Ref<'_, u8>,
    body_vertex: c_slice::Ref<'_, u8>,
    refs: c_slice::Ref<'_, u8>,
    out_handle: &mut u32,
) -> i32 {
    guard(|| {
        let format_str = std::str::from_utf8(format.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid format UTF-8: {e}")))?;
        let body = std::str::from_utf8(body_vertex.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid body_vertex UTF-8: {e}")))?;

        let parse = |text: &str| -> Result<panproto_core::lens_dsl::LensDocument, FfiError> {
            match format_str {
                "json" => panproto_core::lens_dsl::eval::eval_json(text),
                "yaml" | "yml" => panproto_core::lens_dsl::eval::eval_yaml(text),
                other => {
                    return Err(FfiError::Operation(format!(
                        "unsupported lens DSL format '{other}'; expected 'json' or 'yaml'"
                    )));
                }
            }
            .map_err(|e| FfiError::Operation(format!("lens DSL eval: {e}")))
        };

        let source_str = std::str::from_utf8(source.as_slice())
            .map_err(|e| FfiError::Operation(format!("invalid source UTF-8: {e}")))?;
        let doc = parse(source_str)?;

        let ref_sources: std::collections::HashMap<String, String> =
            canonical::decode(refs.as_slice())?;
        let mut docs_by_id = std::collections::HashMap::new();
        for (id, ref_source) in &ref_sources {
            docs_by_id.insert(id.clone(), parse(ref_source)?);
        }

        let compiled = panproto_core::lens_dsl::compile_with_refs(&doc, body, &docs_by_id)
            .map_err(|e| FfiError::Operation(format!("lens DSL compile: {e}")))?;

        *out_handle = alloc_directional_compiled_lens(compiled)?;
        Ok(PpStatus::Ok)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::sync::Arc;

    use panproto_core::schema::{Schema, SchemaBuilder};

    use super::*;
    use crate::api::{pp_buf_free, pp_handle_free};

    fn slice(bytes: &[u8]) -> c_slice::Box<u8> {
        bytes.to_vec().into_boxed_slice().into()
    }

    /// Decode the `{ "view": bytes, "complement": bytes }` payload
    /// [`encode_get_record`] produces, returning the inner view CBOR and
    /// the inner complement CBOR (the latter still in the host
    /// list-of-pairs shape, the form `put_record` expects back).
    fn split_get_record(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let payload: ciborium::value::Value = canonical::decode(bytes).unwrap();
        let map = payload.as_map().expect("get_record payload is a map");
        let mut view_bytes = None;
        let mut comp_bytes = None;
        for (k, v) in map {
            match k.as_text() {
                Some("view") => view_bytes = Some(v.as_bytes().expect("view is bytes").clone()),
                Some("complement") => {
                    comp_bytes = Some(v.as_bytes().expect("complement is bytes").clone());
                }
                _ => {}
            }
        }
        (
            view_bytes.expect("view present"),
            comp_bytes.expect("complement present"),
        )
    }

    /// A `post` record carrying `text` and `subtitle` string properties,
    /// the source of a drop-bearing morphism. The FFI auto-generation
    /// path derives its protocol from the schema's `protocol` field
    /// (here `"test"`, which falls back to
    /// [`default_protocol`](crate::api::helpers::default_protocol), whose
    /// object kinds are `object` / `string` / `record`), so the fixtures
    /// use only `record` and `string` vertex kinds.
    fn source_schema() -> Schema {
        let proto = crate::api::helpers::default_protocol("test");
        SchemaBuilder::new(&proto)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.subtitle", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.subtitle", "prop", Some("subtitle"))
            .unwrap()
            .build()
            .unwrap()
    }

    /// The target schema: a `post` record with only the `text` property,
    /// so the morphism from [`source_schema`] drops `subtitle`.
    fn target_schema() -> Schema {
        let proto = crate::api::helpers::default_protocol("test");
        SchemaBuilder::new(&proto)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .build()
            .unwrap()
    }

    /// A `post` record with a `text` field that also declares `derived`,
    /// the attribute the ordered document's `compute_field` writes.
    fn ordered_value_schema() -> Schema {
        let proto = crate::api::helpers::default_protocol("test");
        SchemaBuilder::new(&proto)
            .entry("post")
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.derived", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap()
            .edge("post", "post.derived", "prop", Some("derived"))
            .unwrap()
            .build()
            .unwrap()
    }

    fn schema_handle(s: &Schema) -> u32 {
        handle::alloc(Resource::Schema(Arc::new(s.clone())))
    }

    /// Auto-generate a chain between two schema handles, returning its
    /// chain handle.
    fn auto_chain(src_h: u32, tgt_h: u32) -> u32 {
        let mut out: u32 = u32::MAX;
        let status =
            pp_lens_auto_generate_protolens(src_h, tgt_h, slice(b"balanced").as_ref(), &mut out);
        assert_eq!(
            status,
            PpStatus::Ok as i32,
            "auto_generate_protolens failed"
        );
        out
    }

    #[test]
    fn auto_generate_emits_step_summary_json() {
        let src_h = schema_handle(&source_schema());
        let tgt_h = schema_handle(&target_schema());
        let chain_h = auto_chain(src_h, tgt_h);

        // chain_to_json emits a JSON array of ProtolensStepInfo summary
        // objects (name / source_endofunctor / target_endofunctor /
        // lossless), distinct from the full serde ProtolensChain shape
        // pp_protolens_from_json parses. Verify the summary shape.
        let mut json_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_protolens_chain_to_json(chain_h, &mut json_out),
            PpStatus::Ok as i32
        );
        let value: serde_json::Value = serde_json::from_slice(&json_out).unwrap();
        let arr = value.as_array().expect("expected JSON array");
        // The chain may be empty (the morphism is realized without
        // elementary steps); when steps are present each carries the
        // ProtolensStepInfo summary keys.
        for step in arr {
            assert!(step.get("name").is_some(), "step missing name: {step:?}");
            assert!(
                step.get("source_endofunctor").is_some(),
                "step missing source_endofunctor: {step:?}"
            );
            assert!(
                step.get("lossless").is_some(),
                "step missing lossless: {step:?}"
            );
        }
        pp_buf_free(json_out);

        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(tgt_h), PpStatus::Ok as i32);
    }

    #[test]
    fn instantiate_get_put_round_trip() {
        use crate::api::instance::pp_inst_json_to_instance;

        let src_h = schema_handle(&source_schema());
        let tgt_h = schema_handle(&target_schema());
        let chain_h = auto_chain(src_h, tgt_h);

        // Instantiate the chain at the source schema, producing a lens.
        let mut lens_h: u32 = u32::MAX;
        assert_eq!(
            pp_protolens_instantiate(chain_h, src_h, &mut lens_h),
            PpStatus::Ok as i32
        );

        // Parse a small source instance.
        let json = br#"{"text": "hello", "subtitle": "world"}"#;
        let mut inst_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_inst_json_to_instance(
                src_h,
                slice(json).as_ref(),
                slice(b"post").as_ref(),
                &mut inst_out
            ),
            PpStatus::Ok as i32
        );
        let source_cbor = inst_out.to_vec();
        pp_buf_free(inst_out);

        // get: project the source through the lens.
        let mut get_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_get_record(lens_h, slice(&source_cbor).as_ref(), &mut get_out),
            PpStatus::Ok as i32,
            "get_record failed"
        );
        // Split the { view, complement } payload. The view is a plain
        // WInstance CBOR; the complement is in the host list-of-pairs
        // shape, which is exactly what put_record expects back.
        let (view_cbor, comp_cbor) = split_get_record(&get_out);
        pp_buf_free(get_out);

        // put: reconstruct the source from the unchanged view and
        // complement. GetPut law: put(get(s)) == s.
        let mut put_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_put_record(
                lens_h,
                slice(&view_cbor).as_ref(),
                slice(&comp_cbor).as_ref(),
                &mut put_out
            ),
            PpStatus::Ok as i32,
            "put_record failed"
        );
        let restored: WInstance = canonical::decode(&put_out).unwrap();
        pp_buf_free(put_out);

        let original: WInstance = canonical::decode(&source_cbor).unwrap();
        assert_eq!(
            restored.node_count(),
            original.node_count(),
            "get-put round trip lost nodes"
        );

        // check_get_put on the original instance should hold.
        let mut law_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_check_get_put(lens_h, slice(&source_cbor).as_ref(), &mut law_out),
            PpStatus::Ok as i32
        );
        let law: LawCheckResult = canonical::decode(&law_out).unwrap();
        assert!(law.holds, "GetPut violation: {:?}", law.violation);
        pp_buf_free(law_out);

        assert_eq!(pp_handle_free(lens_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(tgt_h), PpStatus::Ok as i32);
    }

    #[test]
    fn a_compiled_document_with_multiple_groups_is_a_lens_of_stages() {
        let schema = ordered_value_schema();
        let schema_h = schema_handle(&schema);
        let doc = br#"{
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
        }"#;

        let mut chain_h = u32::MAX;
        assert_eq!(
            pp_lens_compile_document(
                slice(doc).as_ref(),
                slice(b"json").as_ref(),
                slice(b"post").as_ref(),
                &mut chain_h,
            ),
            PpStatus::Ok as i32,
        );

        let mut lens_h = u32::MAX;
        assert_eq!(
            pp_protolens_instantiate(chain_h, schema_h, &mut lens_h),
            PpStatus::Ok as i32,
        );

        // A compiled migration is required to lift, and this lens has two.
        let source: WInstance = panproto_core::inst::parse_json(
            &schema,
            &protocol_for_schema(&schema),
            "post",
            &serde_json::json!({ "text": "t" }),
        )
        .unwrap();
        let source_cbor = canonical::encode(&source).unwrap();
        let mut out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            crate::api::mig::pp_mig_lift_record(lens_h, slice(&source_cbor).as_ref(), &mut out),
            PpStatus::NotSingleStage as i32,
        );
        let error = crate::error::take_last_error().expect("lift error");
        assert_eq!(error.tag, "not_single_stage");
        pp_buf_free(out);

        // Its get, its put with the one complement get returned, and its laws.
        let mut get_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_get_record(lens_h, slice(&source_cbor).as_ref(), &mut get_out),
            PpStatus::Ok as i32,
        );
        let (view_cbor, complement_cbor) = split_get_record(&get_out);
        pp_buf_free(get_out);
        let view: WInstance = canonical::decode(&view_cbor).unwrap();
        assert!(
            view.nodes
                .values()
                .any(|node| node.extra_fields.contains_key("derived")),
            "{view:?}"
        );
        let mut put_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_put_record(
                lens_h,
                slice(&view_cbor).as_ref(),
                slice(&complement_cbor).as_ref(),
                &mut put_out,
            ),
            PpStatus::Ok as i32,
        );
        let restored: WInstance = canonical::decode(&put_out).unwrap();
        pp_buf_free(put_out);
        assert_eq!(
            panproto_core::inst::to_json(&schema, &restored).unwrap(),
            serde_json::json!({ "text": "t" }),
        );
        let mut law_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_lens_check_laws(lens_h, slice(&source_cbor).as_ref(), &mut law_out),
            PpStatus::Ok as i32,
        );
        let law: LawCheckResult = canonical::decode(&law_out).unwrap();
        pp_buf_free(law_out);
        assert!(law.holds, "{:?}", law.violation);

        assert_eq!(pp_handle_free(lens_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(schema_h), PpStatus::Ok as i32);
    }

    /// Build a deterministically non-empty two-step chain: drop the
    /// `subtitle` and `byline` sorts. Independent of auto-generation,
    /// which may legitimately realize a morphism with an empty chain.
    fn drop_chain_handle() -> u32 {
        use panproto_core::gat::Name;
        use panproto_core::lens::ProtolensChain;
        use panproto_core::lens::protolens::elementary::drop_sort;
        let chain = ProtolensChain::new(vec![
            drop_sort(Name::from("post.subtitle")),
            drop_sort(Name::from("post.byline")),
        ]);
        handle::alloc(Resource::ProtolensChain(Box::new(chain)))
    }

    #[test]
    fn complement_spec_and_fuse() {
        let src_h = schema_handle(&source_schema());
        let chain_h = drop_chain_handle();

        // complement_spec yields a CBOR ComplementSpec.
        let mut spec_out: repr_c::Vec<u8> = Vec::new().into();
        assert_eq!(
            pp_protolens_complement_spec(chain_h, src_h, &mut spec_out),
            PpStatus::Ok as i32
        );
        let spec: lens::ComplementSpec = canonical::decode(&spec_out).unwrap();
        let _ = spec.kind;
        pp_buf_free(spec_out);

        // fuse collapses the two-step chain to a single step.
        let mut fused_h: u32 = u32::MAX;
        assert_eq!(
            pp_protolens_fuse(chain_h, &mut fused_h),
            PpStatus::Ok as i32
        );
        let step_count =
            handle::with_resource(fused_h, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();
        assert_eq!(step_count, 1, "fuse should yield a single step");

        assert_eq!(pp_handle_free(fused_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
    }

    #[test]
    fn compose_chain_concatenates_steps() {
        let chain_h = drop_chain_handle();
        let len1 =
            handle::with_resource(chain_h, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();

        let chain_h2 = drop_chain_handle();
        let len2 =
            handle::with_resource(chain_h2, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();

        // Composition concatenates the step lists.
        let mut composed_h: u32 = u32::MAX;
        assert_eq!(
            pp_protolens_compose(chain_h, chain_h2, &mut composed_h),
            PpStatus::Ok as i32
        );
        let composed_len =
            handle::with_resource(composed_h, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();
        assert_eq!(composed_len, len1 + len2);
        assert_eq!(
            composed_len, 4,
            "two two-step chains should compose to four"
        );

        assert_eq!(pp_handle_free(composed_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h2), PpStatus::Ok as i32);
    }

    #[test]
    fn auto_generate_candidates_each_carries_a_chain() {
        // Each ranked candidate must carry an instantiable `chain` (the
        // serialized ProtolensChain) alongside its score, so the host can
        // run any candidate, not just the top one.
        let src_h = schema_handle(&source_schema());
        let tgt_h = schema_handle(&target_schema());

        let mut out: repr_c::Vec<u8> = Vec::new().into();
        // Exploratory tier surfaces spans as multiple candidates.
        let status = pp_lens_auto_generate_candidates(
            src_h,
            tgt_h,
            5,
            slice(b"exploratory").as_ref(),
            &mut out,
        );
        assert_eq!(status, PpStatus::Ok as i32);

        let value: serde_json::Value = canonical::decode(&out).unwrap();
        pp_buf_free(out);
        let candidates = value
            .get("candidates")
            .and_then(serde_json::Value::as_array)
            .expect("candidates array present");
        assert!(
            !candidates.is_empty(),
            "expected at least one candidate, got {value:?}"
        );

        // Every candidate carries a `chain` whose JSON round-trips
        // through pp_protolens_from_json (the engine's own chain codec).
        for cand in candidates {
            let chain = cand.get("chain").expect("candidate carries a chain");
            assert!(cand.get("score").is_some(), "candidate carries a score");
            let chain_json = serde_json::to_string(chain).unwrap();
            let mut chain_h: u32 = u32::MAX;
            assert_eq!(
                pp_protolens_from_json(slice(chain_json.as_bytes()).as_ref(), &mut chain_h),
                PpStatus::Ok as i32,
                "candidate chain {chain_json} should parse via from_json"
            );
            // And it instantiates against the source schema, yielding a
            // runnable lens handle.
            let mut lens_h: u32 = u32::MAX;
            assert_eq!(
                pp_protolens_instantiate(chain_h, src_h, &mut lens_h),
                PpStatus::Ok as i32,
                "candidate chain should instantiate at the source schema"
            );
            assert_eq!(pp_handle_free(lens_h), PpStatus::Ok as i32);
            assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        }

        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(tgt_h), PpStatus::Ok as i32);
    }

    #[test]
    fn unknown_stringency_is_rejected() {
        let src_h = schema_handle(&source_schema());
        let tgt_h = schema_handle(&target_schema());
        let mut out: u32 = u32::MAX;
        let status =
            pp_lens_auto_generate_protolens(src_h, tgt_h, slice(b"loose").as_ref(), &mut out);
        assert_eq!(status, PpStatus::Operation as i32);
        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(tgt_h), PpStatus::Ok as i32);
    }

    /// The host-shape complement codec must round-trip: encoding a
    /// complement for the host and decoding it back yields an equivalent
    /// complement. Exercises a complement with populated
    /// `contraction_choices` and `arc_edges`, the two tuple-keyed fields,
    /// and the map shape an older encoding of them carries.
    #[test]
    fn complement_host_shape_round_trips() {
        use panproto_core::gat::Name;
        use panproto_core::schema::Edge;

        let edge = Edge {
            src: Name::from("a"),
            tgt: Name::from("b"),
            kind: Name::from("prop"),
            name: Some(Name::from("x")),
        };
        let mut comp = lens::Complement::empty();
        comp.contraction_choices.insert((1, 2), edge.clone());
        comp.arc_edges.insert((3, 4), edge.clone());
        comp.original_parent.insert(2, 1);
        comp.source_fingerprint = 99;

        let host_bytes = encode_complement_for_host(&comp).unwrap();

        // The host-shaped bytes must decode under the Haskell convention:
        // the tuple-keyed fields are CBOR lists, not maps.
        let host_value: ciborium::value::Value = canonical::decode(&host_bytes).unwrap();
        for (k, v) in host_value.as_map().unwrap() {
            if matches!(k.as_text(), Some("contraction_choices" | "arc_edges")) {
                assert!(
                    v.is_array(),
                    "tuple-keyed field {k:?} must be a list for the host"
                );
            }
        }

        // And the inverse recovers the complement.
        let restored = decode_complement_from_host(&host_bytes).unwrap();
        assert_eq!(restored.contraction_choices.get(&(1, 2)), Some(&edge));
        assert_eq!(restored.arc_edges.get(&(3, 4)), Some(&edge));
        assert_eq!(restored.original_parent.get(&2), Some(&1));
        assert_eq!(restored.source_fingerprint, 99);

        // An older encoding spells the two tuple-keyed fields as CBOR
        // maps. Build that shape from the host bytes and check it still
        // decodes, since that is the whole point of the fallback.
        let mut legacy: ciborium::value::Value = canonical::decode(&host_bytes).unwrap();
        let ciborium::value::Value::Map(entries) = &mut legacy else {
            panic!("a complement encodes as a CBOR map");
        };
        let mut rewrote = 0;
        for (key, field) in entries.iter_mut() {
            if !matches!(key.as_text(), Some("contraction_choices" | "arc_edges")) {
                continue;
            }
            let ciborium::value::Value::Array(items) = field else {
                panic!("the tuple-keyed fields encode as lists of pairs");
            };
            let pairs = items
                .drain(..)
                .map(|item| {
                    let ciborium::value::Value::Array(kv) = item else {
                        panic!("each entry is a [key, value] pair");
                    };
                    let mut it = kv.into_iter();
                    (it.next().unwrap(), it.next().unwrap())
                })
                .collect();
            *field = ciborium::value::Value::Map(pairs);
            rewrote += 1;
        }
        assert_eq!(rewrote, 2, "both tuple-keyed fields must be rewritten");

        let legacy_bytes = canonical::encode(&legacy).unwrap();
        let from_map = decode_complement_from_host(&legacy_bytes).unwrap();
        assert_eq!(from_map.contraction_choices.get(&(1, 2)), Some(&edge));
        assert_eq!(from_map.arc_edges.get(&(3, 4)), Some(&edge));

        // Bytes that decode in neither shape are still an error.
        assert!(decode_complement_from_host(b"\xa1\x00\x00").is_err());
    }

    #[test]
    fn a_host_complement_naming_another_format_is_refused() {
        use panproto_core::inst::ComplementShape;
        let schema = SchemaBuilder::new(&crate::api::helpers::default_protocol("test"))
            .vertex("post", "record", None)
            .unwrap()
            .build()
            .unwrap();
        let the_lens = lens::auto_generate(
            &schema,
            &schema,
            &protocol_for_schema(&schema),
            &lens::AutoLensConfig::default(),
        )
        .unwrap()
        .lens;
        let mut envelope = the_lens.identity(ComplementShape::WType);
        envelope.complement_format = ComplementShape::Graph.current_format();
        let mut comp = lens::Complement::empty();
        comp.identity = Some(envelope);

        let bytes = encode_complement_for_host(&comp).unwrap();
        match decode_complement_from_host(&bytes) {
            Err(FfiError::Operation(detail)) => {
                assert!(detail.contains("graph/1"), "{detail}");
            }
            other => panic!("a graph-format complement decoded as a tree one: {other:?}"),
        }
    }

    #[test]
    fn parse_stringency_accepts_tiers() {
        assert!(matches!(parse_stringency(b""), Ok(None)));
        assert!(matches!(
            parse_stringency(b"Strict"),
            Ok(Some(Stringency::Strict))
        ));
        assert!(matches!(
            parse_stringency(b"EXPLORATORY"),
            Ok(Some(Stringency::Exploratory))
        ));
        assert!(parse_stringency(b"nonsense").is_err());
    }

    /// `pp_protolens_from_json` parses the full serde `ProtolensChain`
    /// shape that `ProtolensChain::to_json` emits (the endofunctor
    /// structure plus complement constructors), which is distinct from
    /// the lightweight step-summary array `pp_protolens_chain_to_json`
    /// produces. Feed the engine its own serialized chain and confirm
    /// the step count round-trips.
    #[test]
    fn from_json_parses_full_serde_chain() {
        let src_h = schema_handle(&source_schema());
        let tgt_h = schema_handle(&target_schema());
        let chain_h = auto_chain(src_h, tgt_h);

        // Serialize the chain through the engine's full serde codec.
        let json = handle::with_resource(chain_h, |r| {
            let chain = r.as_protolens_chain()?;
            chain
                .to_json()
                .map_err(|e| FfiError::Serialization(e.to_string()))
        })
        .unwrap();
        let expected_len =
            handle::with_resource(chain_h, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();

        let mut rebuilt_h: u32 = u32::MAX;
        assert_eq!(
            pp_protolens_from_json(slice(json.as_bytes()).as_ref(), &mut rebuilt_h),
            PpStatus::Ok as i32,
            "from_json rejected the engine's own ProtolensChain JSON"
        );
        let rebuilt_len =
            handle::with_resource(rebuilt_h, |r| Ok(r.as_protolens_chain()?.steps.len())).unwrap();
        assert_eq!(rebuilt_len, expected_len, "from_json lost steps");

        assert_eq!(pp_handle_free(rebuilt_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(chain_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(src_h), PpStatus::Ok as i32);
        assert_eq!(pp_handle_free(tgt_h), PpStatus::Ok as i32);
    }

    /// `post { text, obj { k, d } }`, or without `obj.d`, with the edges
    /// out of `post` declared in the order given.
    fn nested_schema(with_d: bool, post_edges: [&str; 2]) -> Schema {
        let proto = crate::api::helpers::default_protocol("test");
        let mut builder = SchemaBuilder::new(&proto)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .vertex("post.obj", "object", None::<&str>)
            .unwrap()
            .vertex("post.obj.k", "string", None::<&str>)
            .unwrap();
        if with_d {
            builder = builder
                .vertex("post.obj.d", "string", None::<&str>)
                .unwrap();
        }
        for name in post_edges {
            builder = builder
                .edge("post", &format!("post.{name}"), "prop", Some(name))
                .unwrap();
        }
        builder = builder
            .edge("post.obj", "post.obj.k", "prop", Some("k"))
            .unwrap();
        if with_d {
            builder = builder
                .edge("post.obj", "post.obj.d", "prop", Some("d"))
                .unwrap();
        }
        builder.build().unwrap()
    }

    /// Handles to the lens that drops `obj.d`, its source schema and its
    /// target schema. The target declares `obj` before `text`, so
    /// `pp_inst_json_to_instance` numbers a view differently from `get`.
    fn nested_drop_lens() -> (u32, u32, u32) {
        let src = nested_schema(true, ["text", "obj"]);
        let tgt = nested_schema(false, ["obj", "text"]);
        let compiled = panproto_core::inst::CompiledMigration {
            surviving_verts: tgt.vertices.keys().cloned().collect(),
            surviving_edges: tgt.edges.keys().cloned().collect(),
            ..panproto_core::inst::CompiledMigration::default()
        };
        let src_h = schema_handle(&src);
        let tgt_h = schema_handle(&tgt);
        let lens_h = handle::alloc(Resource::MigrationWithSchemas {
            compiled: Box::new(compiled),
            src_schema: Arc::new(src),
            tgt_schema: Arc::new(tgt),
        });
        (lens_h, src_h, tgt_h)
    }

    /// Run `call`, which writes into an out-buffer, and return the bytes,
    /// or the status when it is not `Ok`.
    fn out_bytes(call: impl FnOnce(&mut repr_c::Vec<u8>) -> i32) -> Result<Vec<u8>, i32> {
        let mut out: repr_c::Vec<u8> = Vec::new().into();
        let status = call(&mut out);
        let bytes = out.to_vec();
        pp_buf_free(out);
        if status == PpStatus::Ok as i32 {
            Ok(bytes)
        } else {
            Err(status)
        }
    }

    /// Get `source` through the nested-drop lens, returning the view as
    /// JSON and the complement as the host CBOR `get_record` frames it.
    fn get_nested(
        lens_h: u32,
        src_h: u32,
        tgt_h: u32,
        source: &serde_json::Value,
    ) -> (serde_json::Value, Vec<u8>) {
        use crate::api::instance::{pp_inst_json_to_instance, pp_inst_to_json};
        let json = source.to_string();
        let source_cbor = out_bytes(|out| {
            pp_inst_json_to_instance(
                src_h,
                slice(json.as_bytes()).as_ref(),
                slice(b"post").as_ref(),
                out,
            )
        })
        .unwrap();
        let record =
            out_bytes(|out| pp_lens_get_record(lens_h, slice(&source_cbor).as_ref(), out)).unwrap();
        let (view_cbor, comp_cbor) = split_get_record(&record);
        let view_json =
            out_bytes(|out| pp_inst_to_json(tgt_h, slice(&view_cbor).as_ref(), out)).unwrap();
        (serde_json::from_slice(&view_json).unwrap(), comp_cbor)
    }

    /// A schema under `protocol` holding `text` and, with `record`, a
    /// record `g` whose field `a` is at a union vertex.
    fn cross_protocol_schema(protocol: &panproto_core::schema::Protocol, record: bool) -> Schema {
        let mut builder = SchemaBuilder::new(protocol)
            .vertex("post", "record", None::<&str>)
            .unwrap()
            .vertex("post.text", "string", None::<&str>)
            .unwrap()
            .edge("post", "post.text", "prop", Some("text"))
            .unwrap();
        if record {
            builder = builder
                .vertex("post.g", "object", None::<&str>)
                .unwrap()
                .edge("post", "post.g", "prop", Some("g"))
                .unwrap()
                .vertex("post.g.a", "union", None::<&str>)
                .unwrap()
                .edge("post.g", "post.g.a", "prop", Some("a"))
                .unwrap()
                .vertex("post.g.a.x", "string", None::<&str>)
                .unwrap()
                .variant("post.g.a", "post.g.a.x", Some("x"));
        }
        builder.entry("post").build().unwrap()
    }

    /// `pp_lens_put_json` of a lens whose source schema is read under a
    /// protocol that holds the record `g` whole and whose target schema is
    /// read under one that does not: the source put restores is read back
    /// under the source schema's protocol, so the unedited view puts back.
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
            ..crate::api::helpers::default_protocol(name)
        };
        let source_protocol = protocol("c-cross-source", true);
        let target_protocol = protocol("c-cross-target", false);
        crate::api::helpers::record_built_protocol(&source_protocol);
        crate::api::helpers::record_built_protocol(&target_protocol);
        let src = cross_protocol_schema(&source_protocol, true);
        let tgt = cross_protocol_schema(&target_protocol, false);
        let compiled = panproto_core::inst::CompiledMigration {
            surviving_verts: tgt.vertices.keys().cloned().collect(),
            surviving_edges: tgt.edges.keys().cloned().collect(),
            ..panproto_core::inst::CompiledMigration::default()
        };
        let src_h = schema_handle(&src);
        let tgt_h = schema_handle(&tgt);
        let lens_h = handle::alloc(Resource::MigrationWithSchemas {
            compiled: Box::new(compiled),
            src_schema: Arc::new(src),
            tgt_schema: Arc::new(tgt),
        });
        let source = serde_json::json!({ "text": "hello", "g": { "a": "kept" } });
        let (view, complement) = get_nested(lens_h, src_h, tgt_h, &source);
        assert_eq!(view, serde_json::json!({ "text": "hello" }));
        let restored = out_bytes(|out| {
            pp_lens_put_json(
                lens_h,
                slice(view.to_string().as_bytes()).as_ref(),
                slice(&complement).as_ref(),
                out,
            )
        })
        .unwrap_or_else(|status| panic!("put_json refused with status {status}"));
        let restored: serde_json::Value = serde_json::from_slice(&restored).unwrap();
        assert_eq!(restored, source);
        for h in [lens_h, src_h, tgt_h] {
            assert_eq!(pp_handle_free(h), PpStatus::Ok as i32);
        }
    }

    /// `pp_lens_put_json` reads a view that went through JSON, aligns it
    /// to the complement and puts it, so the field the lens dropped from
    /// `obj` comes back: unedited, with a kept field edited, and with a
    /// sibling the view inserts.
    #[test]
    fn put_json_restores_a_nested_dropped_field() {
        let (lens_h, src_h, tgt_h) = nested_drop_lens();
        let source = serde_json::json!({ "text": "hello", "obj": { "k": "1", "d": "2" } });
        let (view, complement) = get_nested(lens_h, src_h, tgt_h, &source);
        assert_eq!(
            view,
            serde_json::json!({ "text": "hello", "obj": { "k": "1" } })
        );
        let without_text = serde_json::json!({ "obj": { "k": "1", "d": "2" } });
        let (bare_view, bare_complement) = get_nested(lens_h, src_h, tgt_h, &without_text);
        assert_eq!(bare_view, serde_json::json!({ "obj": { "k": "1" } }));

        for (shown, comp, expected) in [
            (view, &complement, source),
            (
                serde_json::json!({ "text": "bye", "obj": { "k": "9" } }),
                &complement,
                serde_json::json!({ "text": "bye", "obj": { "k": "9", "d": "2" } }),
            ),
            (
                serde_json::json!({ "text": "new", "obj": { "k": "1" } }),
                &bare_complement,
                serde_json::json!({ "text": "new", "obj": { "k": "1", "d": "2" } }),
            ),
        ] {
            let shown_bytes = shown.to_string();
            let restored = out_bytes(|out| {
                pp_lens_put_json(
                    lens_h,
                    slice(shown_bytes.as_bytes()).as_ref(),
                    slice(comp).as_ref(),
                    out,
                )
            })
            .unwrap_or_else(|status| panic!("put_json of {shown} failed with {status}"));
            let restored: serde_json::Value = serde_json::from_slice(&restored).unwrap();
            assert_eq!(restored, expected, "put_json of {shown}");
        }

        for h in [lens_h, src_h, tgt_h] {
            assert_eq!(pp_handle_free(h), PpStatus::Ok as i32);
        }
    }

    /// `pp_lens_put_json` ends with put's gate: with every candidate
    /// source put proposes corrupted, it returns only a source whose JSON,
    /// read back and got, shows the view it was given, or refuses.
    #[test]
    fn put_json_ends_with_the_gate_under_injected_faults() {
        use panproto_core::lens::fault::{Fault, faults, with_fault};
        let (lens_h, src_h, tgt_h) = nested_drop_lens();
        let source = serde_json::json!({ "text": "hello", "obj": { "k": "1", "d": "2" } });
        let (view, complement) = get_nested(lens_h, src_h, tgt_h, &source);
        let shown = view.to_string();
        let injected: [Fault; 3] = [
            faults::moved_integer,
            faults::added_field,
            faults::dropped_child,
        ];
        for fault in injected {
            let found = with_fault(fault, || {
                out_bytes(|out| {
                    pp_lens_put_json(
                        lens_h,
                        slice(shown.as_bytes()).as_ref(),
                        slice(&complement).as_ref(),
                        out,
                    )
                })
            });
            if let Ok(found) = found {
                let found: serde_json::Value = serde_json::from_slice(&found).unwrap();
                let (again, _) = get_nested(lens_h, src_h, tgt_h, &found);
                assert_eq!(again, view, "put_json returned {found}");
            }
        }
        for h in [lens_h, src_h, tgt_h] {
            assert_eq!(pp_handle_free(h), PpStatus::Ok as i32);
        }
    }

    /// A view parsed with `pp_inst_json_to_instance` and passed through
    /// `pp_lens_align_view` puts back through `pp_lens_put_record` with
    /// the dropped field restored; a view rooted at another vertex is
    /// refused.
    #[test]
    fn align_view_readies_a_parsed_view_for_put_record() {
        use crate::api::instance::{pp_inst_json_to_instance, pp_inst_to_json};
        let (lens_h, src_h, tgt_h) = nested_drop_lens();
        let source = serde_json::json!({ "text": "hello", "obj": { "k": "1", "d": "2" } });
        let (view, complement) = get_nested(lens_h, src_h, tgt_h, &source);
        let view_bytes = view.to_string();
        let parsed = out_bytes(|out| {
            pp_inst_json_to_instance(
                tgt_h,
                slice(view_bytes.as_bytes()).as_ref(),
                slice(b"post").as_ref(),
                out,
            )
        })
        .unwrap();
        let aligned = out_bytes(|out| {
            pp_lens_align_view(
                lens_h,
                slice(&parsed).as_ref(),
                slice(&complement).as_ref(),
                out,
            )
        })
        .unwrap();
        let restored = out_bytes(|out| {
            pp_lens_put_record(
                lens_h,
                slice(&aligned).as_ref(),
                slice(&complement).as_ref(),
                out,
            )
        })
        .unwrap();
        let restored_json =
            out_bytes(|out| pp_inst_to_json(src_h, slice(&restored).as_ref(), out)).unwrap();
        let restored_json: serde_json::Value = serde_json::from_slice(&restored_json).unwrap();
        assert_eq!(restored_json, source);

        let elsewhere = out_bytes(|out| {
            pp_inst_json_to_instance(
                tgt_h,
                slice(br#"{"k":"1"}"#).as_ref(),
                slice(b"post.obj").as_ref(),
                out,
            )
        })
        .unwrap();
        let refused = out_bytes(|out| {
            pp_lens_align_view(
                lens_h,
                slice(&elsewhere).as_ref(),
                slice(&complement).as_ref(),
                out,
            )
        });
        assert_eq!(refused, Err(PpStatus::Operation as i32));

        for h in [lens_h, src_h, tgt_h] {
            assert_eq!(pp_handle_free(h), PpStatus::Ok as i32);
        }
    }
}
