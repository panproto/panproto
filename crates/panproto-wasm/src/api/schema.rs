//! Schema construction, migration compilation, classification, and validation.
//!
//! Split out of the monolithic api.rs into a domain module.

use panproto_core::{
    check,
    inst::{self, WInstance},
    lens::{self},
    mig::{self, Migration},
    protocols,
    schema::{self, SchemaBuilder},
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::error::WasmError;
use crate::slab::{self, Resource};

use super::BuildOp;
use super::helpers::{
    SchemaDiff, SerializableValidationError, build_theory_registry, compose_compiled, compute_diff,
    extract_migration_owned, extract_migration_ref,
};

/// Register a protocol specification and return a handle.
///
/// The `spec` bytes are MessagePack-encoded `Protocol` data.
///
/// # Errors
///
/// Returns `JsError` if deserialization fails.
#[wasm_bindgen]
pub fn define_protocol(spec: &[u8]) -> Result<u32, JsError> {
    let protocol: panproto_core::schema::Protocol =
        rmp_serde::from_slice(spec).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;
    Ok(slab::alloc(Resource::Protocol(protocol)))
}

/// Build a schema from a protocol handle and `MessagePack`-encoded
/// builder operations.
///
/// The `ops` bytes are a `MessagePack`-encoded `Vec<BuildOp>`.
///
/// # Errors
///
/// Returns `JsError` if the protocol handle is invalid, ops cannot
/// be deserialized, or schema building fails.
#[wasm_bindgen]
pub fn build_schema(proto: u32, ops: &[u8]) -> Result<u32, JsError> {
    let protocol = slab::with_resource(proto, |r| Ok(slab::as_protocol(r)?.clone()))?;

    let operations: Vec<BuildOp> =
        rmp_serde::from_slice(ops).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let mut builder = SchemaBuilder::new(&protocol);
    super::helpers::record_built_protocol(&protocol);

    for op in operations {
        match op {
            BuildOp::Vertex { id, kind, nsid } => {
                builder = builder.vertex(&id, &kind, nsid.as_deref()).map_err(|e| {
                    WasmError::SchemaBuildFailed {
                        reason: e.to_string(),
                    }
                })?;
            }
            BuildOp::Edge {
                src,
                tgt,
                kind,
                name,
            } => {
                builder = builder
                    .edge(&src, &tgt, &kind, name.as_deref())
                    .map_err(|e| WasmError::SchemaBuildFailed {
                        reason: e.to_string(),
                    })?;
            }
            BuildOp::Constraint {
                vertex,
                sort,
                value,
            } => {
                builder = builder.constraint(&vertex, &sort, &value);
            }
            BuildOp::HyperEdge {
                id,
                kind,
                signature,
                parent,
            } => {
                builder = builder
                    .hyper_edge(&id, &kind, signature, &parent)
                    .map_err(|e| WasmError::SchemaBuildFailed {
                        reason: e.to_string(),
                    })?;
            }
            BuildOp::Required { vertex, edges } => {
                builder = builder.required(&vertex, edges);
            }
        }
    }

    let schema = builder.build().map_err(|e| WasmError::SchemaBuildFailed {
        reason: e.to_string(),
    })?;

    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(schema))))
}

/// Parse an `ATProto` lexicon JSON document into a schema.
///
/// Takes the raw JSON bytes of a lexicon file (e.g., `app.bsky.feed.post`
/// or `pub.layers.annotation.annotationLayer`) and returns a schema handle.
/// This is the generic entry point for any `ATProto`-compatible lexicon;
/// works for `Bluesky`, `RelationalText`, Layers, and any custom lexicon.
///
/// # Errors
///
/// Returns `JsError` if the JSON cannot be parsed or the lexicon is
/// not a valid `ATProto` Lexicon document.
#[wasm_bindgen]
pub fn parse_atproto_lexicon(json_bytes: &[u8]) -> Result<u32, JsError> {
    let json: serde_json::Value =
        serde_json::from_slice(json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;
    let schema =
        protocols::atproto::parse_lexicon(&json).map_err(|e| WasmError::SchemaBuildFailed {
            reason: e.to_string(),
        })?;
    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(schema))))
}

/// Parse a bundle of schema documents into one schema, resolving
/// cross-document references across the whole bundle.
///
/// `docs_bytes` is the raw JSON bytes of an *array* of documents, in
/// whatever document format `protocol` names. A reference from one
/// document into another resolves to that definition's real, typed
/// vertex rather than to an opaque placeholder, so a lens or migration
/// can bind to the cross-document structure. A reference whose target is
/// in no document of the bundle stays a placeholder, which is what marks
/// it as genuinely external.
///
/// Dispatch lives in the protocol layer, so a protocol gains bundle
/// support without changing this signature. Query the supported set with
/// [`list_bundle_parser_protocols`].
///
/// # Errors
///
/// Returns `JsError` if the JSON cannot be parsed, is not an array, no
/// bundle parser is registered for `protocol`, or the documents are not
/// a well-formed bundle for that protocol.
#[wasm_bindgen]
pub fn parse_schema_bundle(protocol: &str, docs_bytes: &[u8]) -> Result<u32, JsError> {
    let docs: Vec<serde_json::Value> =
        serde_json::from_slice(docs_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("expected a JSON array of schema documents: {e}"),
        })?;

    let schema = protocols::parse_schema_bundle(protocol, &docs).map_err(|e| {
        WasmError::SchemaBuildFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(schema))))
}

/// List the protocols for which [`parse_schema_bundle`] can resolve
/// cross-document references.
///
/// Returns `MessagePack`-encoded `Vec<String>`.
///
/// # Errors
///
/// Returns `JsError` if serialization fails.
#[wasm_bindgen]
pub fn list_bundle_parser_protocols() -> Result<Vec<u8>, JsError> {
    let names: Vec<String> = protocols::bundle_parser_protocols()
        .iter()
        .map(|s| (*s).to_owned())
        .collect();

    rmp_serde::to_vec_named(&names).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Parse a single JSON schema *document* into a schema, dispatching on
/// protocol name.
///
/// `doc_bytes` is the raw JSON bytes of one schema document in whatever
/// document format `protocol` names. This is the generic single-document
/// loader: it reaches every JSON-document protocol parser through one
/// call, with dispatch living in the protocol layer so this signature
/// names no protocol. Protocols whose source is text rather than a JSON
/// document are parsed with [`parse_schema_source`]. Query the supported
/// set with [`list_document_parser_protocols`].
///
/// # Errors
///
/// Returns `JsError` if the JSON cannot be parsed, no document parser is
/// registered for `protocol`, or the document is not well-formed for it.
#[wasm_bindgen]
pub fn parse_schema_document(protocol: &str, doc_bytes: &[u8]) -> Result<u32, JsError> {
    let doc: serde_json::Value =
        serde_json::from_slice(doc_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("expected a JSON schema document: {e}"),
        })?;

    let schema = protocols::parse_schema_document(protocol, &doc).map_err(|e| {
        WasmError::SchemaBuildFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(schema))))
}

/// Parse a *text/source* schema (an IDL or DDL string) into a schema,
/// dispatching on protocol name.
///
/// The text counterpart to [`parse_schema_document`], for protocols
/// whose source is a language rather than a JSON document. Dispatch
/// lives in the protocol layer, so this signature names no protocol.
/// Query the supported set with [`list_source_parser_protocols`].
///
/// # Errors
///
/// Returns `JsError` if no text-source parser is registered for
/// `protocol`, or the source is not well-formed for it.
#[wasm_bindgen]
pub fn parse_schema_source(protocol: &str, source: &str) -> Result<u32, JsError> {
    let schema = protocols::parse_schema_source(protocol, source).map_err(|e| {
        WasmError::SchemaBuildFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(schema))))
}

/// List the protocols [`parse_schema_document`] accepts.
///
/// Returns `MessagePack`-encoded `Vec<String>`.
///
/// # Errors
///
/// Returns `JsError` if serialization fails.
#[wasm_bindgen]
pub fn list_document_parser_protocols() -> Result<Vec<u8>, JsError> {
    let names: Vec<String> = protocols::document_parser_protocols()
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    rmp_serde::to_vec_named(&names).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// List the protocols [`parse_schema_source`] accepts.
///
/// Returns `MessagePack`-encoded `Vec<String>`.
///
/// # Errors
///
/// Returns `JsError` if serialization fails.
#[wasm_bindgen]
pub fn list_source_parser_protocols() -> Result<Vec<u8>, JsError> {
    let names: Vec<String> = protocols::source_parser_protocols()
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    rmp_serde::to_vec_named(&names).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

#[derive(serde::Serialize)]
struct SchemaMeta {
    protocol: String,
    vertices: Vec<VertexMeta>,
    edges: Vec<EdgeMeta>,
}
#[derive(serde::Serialize)]
struct VertexMeta {
    id: String,
    kind: String,
    nsid: Option<String>,
}
#[derive(serde::Serialize)]
struct EdgeMeta {
    src: String,
    tgt: String,
    kind: String,
    name: Option<String>,
}

/// Extract schema metadata from a schema handle.
///
/// Returns `MessagePack`-encoded schema data including protocol name,
/// vertex IDs and kinds (in id order), edge sources/targets/kinds/names
/// (in edge order), and constraint information. Used by the TypeScript SDK to populate
/// `SchemaData` for schemas built on the Rust side (e.g., via
/// [`parse_atproto_lexicon`]).
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid.
#[wasm_bindgen]
pub fn schema_metadata(schema_handle: u32) -> Result<Vec<u8>, JsError> {
    slab::with_resource(schema_handle, |r| {
        let schema = slab::as_schema(r)?;

        // Vertices by id and edges in edge order: the schema's tables are
        // hash maps, and their own enumeration order is the hash keys', not
        // the schema's.
        let mut ordered_vertices: Vec<_> = schema.vertices.values().collect();
        ordered_vertices.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        let mut ordered_edges: Vec<_> = schema.edges.keys().collect();
        ordered_edges.sort_unstable();

        let vertices: Vec<VertexMeta> = ordered_vertices
            .into_iter()
            .map(|v| VertexMeta {
                id: v.id.to_string(),
                kind: v.kind.to_string(),
                nsid: v.nsid.as_deref().map(str::to_owned),
            })
            .collect();

        let edges: Vec<EdgeMeta> = ordered_edges
            .into_iter()
            .map(|e| EdgeMeta {
                src: e.src.to_string(),
                tgt: e.tgt.to_string(),
                kind: e.kind.to_string(),
                name: e.name.as_deref().map(str::to_owned),
            })
            .collect();

        let meta = SchemaMeta {
            protocol: schema.protocol.clone(),
            vertices,
            edges,
        };

        rmp_serde::to_vec_named(&meta).map_err(|e| WasmError::SerializationFailed {
            reason: e.to_string(),
        })
    })
}

/// Check existence conditions for a migration mapping between two schemas.
///
/// `proto` is the handle to the protocol (obtained from
/// [`define_protocol`]).  `src` and `tgt` are schema handles.
/// Returns `MessagePack`-encoded
/// [`ExistenceReport`](panproto_core::mig::ExistenceReport).
/// The `mapping` bytes are a `MessagePack`-encoded [`Migration`].
///
/// Note: this function always returns `Vec<u8>` (never errors at the
/// boundary) because the report itself encodes validity.
#[must_use]
#[wasm_bindgen]
pub fn check_existence(proto: u32, src: u32, tgt: u32, mapping: &[u8]) -> Vec<u8> {
    check_existence_inner(proto, src, tgt, mapping).unwrap_or_else(|msg| {
        let report = mig::ExistenceReport {
            valid: false,
            errors: vec![mig::ExistenceError::WellFormedness { message: msg }],
        };
        rmp_serde::to_vec_named(&report).unwrap_or_default()
    })
}

/// Inner implementation for `check_existence` that can return errors.
fn check_existence_inner(
    proto: u32,
    src: u32,
    tgt: u32,
    mapping: &[u8],
) -> Result<Vec<u8>, String> {
    let protocol = slab::with_resource(proto, |r| Ok(slab::as_protocol(r)?.clone()))
        .map_err(|_| "invalid protocol handle".to_string())?;

    let (src_schema, tgt_schema) = slab::with_two_resources(src, tgt, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })
    .map_err(|_| "invalid schema handle".to_string())?;

    let migration: Migration =
        rmp_serde::from_slice(mapping).map_err(|e| format!("deserialization failed: {e}"))?;

    // Build the theory registry from the protocol's registered theories.
    let theory_registry = build_theory_registry(&protocol.name)?;
    let report = mig::check_existence(
        &protocol,
        &src_schema,
        &tgt_schema,
        &migration,
        &theory_registry,
    );

    rmp_serde::to_vec_named(&report).map_err(|e| format!("serialization failed: {e}"))
}

/// Compile a migration for fast per-record application.
///
/// The `mapping` bytes are a `MessagePack`-encoded [`Migration`].
/// Returns a handle to the compiled migration.
///
/// # Errors
///
/// Returns `JsError` if handles are invalid, deserialization fails,
/// or compilation detects well-formedness violations.
#[wasm_bindgen]
pub fn compile_migration(src: u32, tgt: u32, mapping: &[u8]) -> Result<u32, JsError> {
    let (src_schema, tgt_schema) = slab::with_two_resources(src, tgt, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })?;

    let migration: Migration =
        rmp_serde::from_slice(mapping).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let compiled = mig::compile(&src_schema, &tgt_schema, &migration).map_err(|e| {
        WasmError::MigrationFailed {
            reason: e.to_string(),
        }
    })?;

    Ok(slab::alloc(Resource::MigrationWithSchemas {
        compiled,
        src_schema: std::sync::Arc::new(src_schema),
        tgt_schema: std::sync::Arc::new(tgt_schema),
    }))
}

/// Apply a compiled migration to a W-type record.
///
/// The `record` bytes are a `MessagePack`-encoded [`WInstance`].
/// Returns `MessagePack`-encoded migrated instance.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid, deserialization fails,
/// or the lift operation fails.
#[wasm_bindgen]
pub fn lift_record(migration: u32, record: &[u8]) -> Result<Vec<u8>, JsError> {
    let instance: WInstance =
        rmp_serde::from_slice(record).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_ref(r)?;
        let (src_protocol, tgt_protocol) = (
            super::helpers::protocol_of(&src_schema),
            super::helpers::protocol_of(&tgt_schema),
        );
        let protocols = inst::BoundaryProtocols {
            src: &src_protocol,
            tgt: &tgt_protocol,
        };
        mig::lift_wtype(compiled, &src_schema, &tgt_schema, &instance, protocols).map_err(|e| {
            WasmError::LiftFailed {
                reason: e.to_string(),
            }
        })
    })?;

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Bidirectional get: extract a view and complement from a record.
///
/// The `record` bytes are a `MessagePack`-encoded [`WInstance`].
/// Returns `MessagePack`-encoded `{ view: WInstance, complement: Vec<u8> }`
/// where `complement` is the serialized [`Complement`](lens::Complement) needed by `put_record`.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid, deserialization fails,
/// or the lens get operation fails.
#[wasm_bindgen]
pub fn get_record(migration: u32, record: &[u8]) -> Result<Vec<u8>, JsError> {
    #[derive(Serialize)]
    struct GetResult {
        view: WInstance,
        complement: Vec<u8>,
    }

    let instance: WInstance =
        rmp_serde::from_slice(record).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let (view, complement) = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;

        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };

        lens::get(&lens_obj, &instance).map_err(|e| WasmError::LiftFailed {
            reason: e.to_string(),
        })
    })?;

    let complement_bytes = rmp_serde::to_vec_named(&complement).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: format!("complement: {e}"),
        }
        .into()
    })?;

    let result = GetResult {
        view,
        complement: complement_bytes,
    };

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Restore a record from a view and complement (lens put direction).
///
/// The `view` and `complement` bytes are `MessagePack`-encoded
/// [`WInstance`] and [`Complement`](lens::Complement) respectively.
///
/// # Errors
///
/// Returns `JsError` if the handle is invalid, deserialization fails,
/// or the put operation fails.
#[wasm_bindgen]
pub fn put_record(migration: u32, view: &[u8], complement: &[u8]) -> Result<Vec<u8>, JsError> {
    let view_instance: WInstance =
        rmp_serde::from_slice(view).map_err(|e| WasmError::DeserializationFailed {
            reason: format!("view: {e}"),
        })?;

    let comp = super::helpers::decode_complement(complement, "complement")?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;

        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };

        lens::put(&lens_obj, &view_instance, &comp).map_err(|e| WasmError::PutFailed {
            reason: e.to_string(),
        })
    })?;

    rmp_serde::to_vec_named(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Lift a JSON record through a compiled migration, returning JSON.
///
/// `root_vertex` specifies which schema vertex the JSON object maps to.
/// If empty, auto-detects (first "object" kind vertex).
///
/// # Errors
///
/// Returns `JsError` if parsing, lifting, or serialization fails.
#[wasm_bindgen]
pub fn lift_json(migration: u32, json_bytes: &[u8], root_vertex: &str) -> Result<Vec<u8>, JsError> {
    let json_value: serde_json::Value =
        serde_json::from_slice(json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_ref(r)?;

        let src_root = find_root(root_vertex, &src_schema)?;
        let instance = inst::parse_json(
            &src_schema,
            &super::helpers::protocol_of(&src_schema),
            &src_root,
            &json_value,
        )
        .map_err(|e| WasmError::ParseFailed {
            reason: e.to_string(),
        })?;

        let (src_protocol, tgt_protocol) = (
            super::helpers::protocol_of(&src_schema),
            super::helpers::protocol_of(&tgt_schema),
        );
        let protocols = inst::BoundaryProtocols {
            src: &src_protocol,
            tgt: &tgt_protocol,
        };
        let lifted = mig::lift_wtype(compiled, &src_schema, &tgt_schema, &instance, protocols)
            .map_err(|e| WasmError::LiftFailed {
                reason: e.to_string(),
            })?;

        inst::to_json(&tgt_schema, &lifted).map_err(|e| WasmError::SerializationFailed {
            reason: e.to_string(),
        })
    })?;

    serde_json::to_vec(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Bidirectional get on a JSON record, returning JSON view + complement.
///
/// # Errors
///
/// Returns `JsError` if parsing, get, or serialization fails.
#[wasm_bindgen]
pub fn get_json(migration: u32, json_bytes: &[u8], root_vertex: &str) -> Result<Vec<u8>, JsError> {
    get_json_engine(migration, json_bytes, root_vertex).map_err(Into::into)
}

/// Host-testable implementation of [`get_json`].
pub(super) fn get_json_engine(
    migration: u32,
    json_bytes: &[u8],
    root_vertex: &str,
) -> Result<Vec<u8>, WasmError> {
    #[derive(Serialize)]
    struct GetJsonResult {
        view: serde_json::Value,
        complement: Vec<u8>,
    }

    let json_value: serde_json::Value =
        serde_json::from_slice(json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let (compiled, src_schema, tgt_schema) = slab::try_get(migration, extract_migration_owned)?;

    let src_root = find_root(root_vertex, &src_schema)?;
    let instance = inst::parse_json(
        &src_schema,
        &super::helpers::protocol_of(&src_schema),
        &src_root,
        &json_value,
    )
    .map_err(|e| WasmError::ParseFailed {
        reason: e.to_string(),
    })?;

    let lens_obj = lens::Lens {
        compiled,
        src_schema,
        tgt_schema: tgt_schema.clone(),
    };

    let (view, complement) =
        lens::get(&lens_obj, &instance).map_err(|e| WasmError::LiftFailed {
            reason: e.to_string(),
        })?;

    let view_json =
        inst::to_json(&tgt_schema, &view).map_err(|e| WasmError::SerializationFailed {
            reason: e.to_string(),
        })?;
    let complement_bytes =
        rmp_serde::to_vec_named(&complement).map_err(|e| WasmError::SerializationFailed {
            reason: format!("complement: {e}"),
        })?;

    let result = GetJsonResult {
        view: view_json,
        complement: complement_bytes,
    };

    rmp_serde::to_vec_named(&result).map_err(|e| WasmError::SerializationFailed {
        reason: e.to_string(),
    })
}

/// Bidirectional put: restore from a JSON view + complement.
///
/// The view is read under the target schema, which numbers its nodes
/// afresh. It is then aligned to the complement with
/// [`align_view_to_complement`](lens::align_view_to_complement), so that
/// every node at a position [`get_json`] produced takes the id `get` gave
/// it and a node the view adds takes a fresh one, and passed through
/// [`fold_computed_children_into_fields`](lens::fold_computed_children_into_fields),
/// so that a computed field [`get_json`] wrote is read back as that field,
/// before `put`. A view that cannot be aligned is refused.
///
/// # Errors
///
/// Returns `JsError` if parsing, put, or serialization fails.
#[wasm_bindgen]
pub fn put_json(
    migration: u32,
    view_json_bytes: &[u8],
    complement: &[u8],
    root_vertex: &str,
) -> Result<Vec<u8>, JsError> {
    put_json_engine(migration, view_json_bytes, complement, root_vertex).map_err(Into::into)
}

/// Host-testable implementation of [`put_json`].
pub(super) fn put_json_engine(
    migration: u32,
    view_json_bytes: &[u8],
    complement: &[u8],
    root_vertex: &str,
) -> Result<Vec<u8>, WasmError> {
    let view_json: serde_json::Value =
        serde_json::from_slice(view_json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let comp = super::helpers::decode_complement(complement, "complement")?;

    let result = slab::try_get(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
        find_root(root_vertex, &tgt_schema)?;
        let source_protocol = super::helpers::protocol_of(&src_schema);
        let target_protocol = super::helpers::protocol_of(&tgt_schema);
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        lens::gate::put_serialized(
            &lens_obj,
            &source_protocol,
            &target_protocol,
            &view_json,
            &comp,
        )
        .map_err(|e| match e {
            lens::gate::SerializedPutError::Read(reason) => WasmError::ParseFailed { reason },
            lens::gate::SerializedPutError::Write(reason) => {
                WasmError::SerializationFailed { reason }
            }
            other => WasmError::PutFailed {
                reason: other.to_string(),
            },
        })
    })?;

    serde_json::to_vec(&result).map_err(|e| WasmError::SerializationFailed {
        reason: e.to_string(),
    })
}

/// Reconstruct a source record from a view alone, with no complement.
///
/// A lens with complement decomposes its source as `S ≅ V × C`, so a view
/// determines its source exactly when `C ≅ 1`, which is to say exactly when
/// the lens is an isomorphism. That is the case this covers, and it is the
/// only case in which a section of the forward direction exists: otherwise
/// distinct sources share the view and there is nothing to return.
///
/// This is the path for a *stored* view, which by definition has no
/// in-process `get_json` behind it and so no complement to pass to
/// [`put_json`]. Use [`lens_isomorphism_obstruction`] to decide in advance
/// whether a given lens supports it.
///
/// # Errors
///
/// Returns `JsError` when the lens is not an isomorphism, naming which
/// condition fails, or when parsing or serialization fails.
#[wasm_bindgen]
pub fn put_json_without_complement(
    migration: u32,
    view_json_bytes: &[u8],
    root_vertex: &str,
) -> Result<Vec<u8>, JsError> {
    let view_json: serde_json::Value =
        serde_json::from_slice(view_json_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;

    let result = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;

        let tgt_root = find_root(root_vertex, &tgt_schema)?;
        let source_protocol = super::helpers::protocol_of(&src_schema);
        let target_protocol = super::helpers::protocol_of(&tgt_schema);
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        lens::gate::put_serialized_without_complement(
            &lens_obj,
            &source_protocol,
            &target_protocol,
            &tgt_root,
            &view_json,
        )
        .map_err(|e| match e {
            lens::gate::SerializedPutError::Read(reason) => WasmError::ParseFailed { reason },
            lens::gate::SerializedPutError::Write(reason) => {
                WasmError::SerializationFailed { reason }
            }
            other => WasmError::PutFailed {
                reason: other.to_string(),
            },
        })
    })?;

    serde_json::to_vec(&result).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Why this lens is not an isomorphism, or an empty string when it is one.
///
/// A caller can use this to decide statically whether
/// [`put_json_without_complement`] is available for a lens, rather than
/// discovering it from a thrown error. The condition is a property of the
/// lens rather than of any record, so one check answers for every view it
/// will ever produce.
///
/// # Errors
///
/// Returns `JsError` if the handle is not a migration.
#[wasm_bindgen]
pub fn lens_isomorphism_obstruction(migration: u32) -> Result<String, JsError> {
    let obstruction = slab::with_resource(migration, |r| {
        let (compiled, src_schema, tgt_schema) = extract_migration_owned(r)?;
        let lens_obj = lens::Lens {
            compiled,
            src_schema,
            tgt_schema,
        };
        Ok(lens_obj.obstruction_to_isomorphism().unwrap_or_default())
    })?;
    Ok(obstruction)
}

/// Find a root vertex in the schema, preferring object-kind vertices.
fn find_root(
    root_vertex: &str,
    schema: &panproto_core::schema::Schema,
) -> Result<String, WasmError> {
    if !root_vertex.is_empty() && schema.has_vertex(root_vertex) {
        return Ok(root_vertex.to_string());
    }
    schema
        .vertices
        .iter()
        .find(|(_, v)| v.kind.as_ref() == "object")
        .or_else(|| {
            schema
                .vertices
                .iter()
                .find(|(_, v)| v.kind.as_ref() == "record")
        })
        .map(|(id, _)| id.to_string())
        .ok_or_else(|| WasmError::ParseFailed {
            reason: "no suitable root vertex found".to_string(),
        })
}

/// Compose two compiled migrations into a single migration.
///
/// The composed migration takes its source schema from `m1` and its target
/// schema from `m2`, so boundary validation in `lift_json` and `get_json`
/// checks records against the schemas the caller composed. The schema
/// between them (the target of `m1` and the source of `m2`) is not checked.
///
/// Returns a handle to the composed migration, a `MigrationWithSchemas`.
///
/// # Errors
///
/// Returns `JsError` if either handle is invalid or composition fails.
#[wasm_bindgen]
pub fn compose_migrations(m1: u32, m2: u32) -> Result<u32, JsError> {
    let ((compiled1, src_schema, _), (compiled2, _, tgt_schema)) =
        slab::with_two_resources(m1, m2, |r1, r2| {
            Ok((extract_migration_owned(r1)?, extract_migration_owned(r2)?))
        })?;

    let composed = compose_compiled(&compiled1, &compiled2);
    Ok(slab::alloc(Resource::MigrationWithSchemas {
        compiled: composed,
        src_schema: std::sync::Arc::new(src_schema),
        tgt_schema: std::sync::Arc::new(tgt_schema),
    }))
}

/// Diff two schemas, returning a `MessagePack`-encoded diff report.
///
/// The result encodes vertex additions, removals, and edge changes
/// between the two schemas.
#[must_use]
#[wasm_bindgen]
pub fn diff_schemas(s1: u32, s2: u32) -> Vec<u8> {
    diff_schemas_inner(s1, s2)
        .unwrap_or_else(|_| rmp_serde::to_vec_named(&SchemaDiff::default()).unwrap_or_default())
}

/// Inner implementation for `diff_schemas` that can return errors.
fn diff_schemas_inner(s1: u32, s2: u32) -> Result<Vec<u8>, String> {
    let (schema1, schema2) = slab::with_two_resources(s1, s2, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })
    .map_err(|_| "invalid schema handle".to_string())?;

    let diff = compute_diff(&schema1, &schema2);

    rmp_serde::to_vec_named(&diff).map_err(|e| format!("serialization failed: {e}"))
}

/// Diff two schemas using the full `panproto-check` diff engine.
///
/// Returns `MessagePack`-encoded [`SchemaDiff`](panproto_core::check::SchemaDiff)
/// with 20+ change categories including constraints, hyper-edges, variants,
/// recursion points, usage modes, spans, and nominal identity changes.
#[must_use]
#[wasm_bindgen]
pub fn diff_schemas_full(s1: u32, s2: u32) -> Vec<u8> {
    diff_schemas_full_inner(s1, s2).unwrap_or_else(|_| {
        rmp_serde::to_vec_named(&check::SchemaDiff::default()).unwrap_or_default()
    })
}

/// Inner implementation for `diff_schemas_full`.
fn diff_schemas_full_inner(s1: u32, s2: u32) -> Result<Vec<u8>, String> {
    let (schema1, schema2) = slab::with_two_resources(s1, s2, |r1, r2| {
        let s1 = slab::as_schema(r1)?;
        let s2 = slab::as_schema(r2)?;
        Ok((s1.clone(), s2.clone()))
    })
    .map_err(|_| "invalid schema handle".to_string())?;

    let diff = check::diff(&schema1, &schema2);
    rmp_serde::to_vec_named(&diff).map_err(|e| format!("serialization failed: {e}"))
}

/// Classify a schema diff against a protocol, producing a compatibility report.
///
/// The `diff_bytes` are `MessagePack`-encoded `SchemaDiff`.
/// Returns `MessagePack`-encoded [`CompatReport`](panproto_core::check::CompatReport)
/// with breaking and non-breaking change lists.
#[must_use]
#[wasm_bindgen]
pub fn classify_diff(proto: u32, diff_bytes: &[u8]) -> Vec<u8> {
    classify_diff_inner(proto, diff_bytes).unwrap_or_else(|_| {
        let empty = check::CompatReport {
            breaking: Vec::new(),
            non_breaking: Vec::new(),
            compatible: true,
            classification: check::Classification::FullyCompatible,
        };
        rmp_serde::to_vec_named(&empty).unwrap_or_default()
    })
}

/// Inner implementation for `classify_diff`.
fn classify_diff_inner(proto: u32, diff_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let protocol = slab::with_resource(proto, |r| Ok(slab::as_protocol(r)?.clone()))
        .map_err(|_| "invalid protocol handle".to_string())?;

    let diff: check::SchemaDiff =
        rmp_serde::from_slice(diff_bytes).map_err(|e| format!("deserialization failed: {e}"))?;

    let report = check::classify(&diff, &protocol);
    rmp_serde::to_vec_named(&report).map_err(|e| format!("serialization failed: {e}"))
}

/// Render a compatibility report as human-readable text.
///
/// The `report_bytes` are `MessagePack`-encoded `CompatReport`.
///
/// # Errors
///
/// Returns `JsError` if deserialization fails.
#[wasm_bindgen]
pub fn report_text(report_bytes: &[u8]) -> Result<String, JsError> {
    let report: check::CompatReport =
        rmp_serde::from_slice(report_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;
    Ok(check::report_text(&report))
}

/// Render a compatibility report as a JSON string.
///
/// The `report_bytes` are `MessagePack`-encoded `CompatReport`.
///
/// # Errors
///
/// Returns `JsError` if deserialization fails.
#[wasm_bindgen]
pub fn report_json(report_bytes: &[u8]) -> Result<String, JsError> {
    let report: check::CompatReport =
        rmp_serde::from_slice(report_bytes).map_err(|e| WasmError::DeserializationFailed {
            reason: e.to_string(),
        })?;
    let json = check::report_json(&report);
    serde_json::to_string(&json).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

/// Normalize a schema by collapsing reference chains.
///
/// Returns a handle to the normalized schema.
///
/// # Errors
///
/// Returns `JsError` if the schema handle is invalid.
#[wasm_bindgen]
pub fn normalize_schema(schema_handle: u32) -> Result<u32, JsError> {
    let original = slab::with_resource(schema_handle, |r| Ok(slab::as_schema(r)?.clone()))?;
    let normalized = schema::normalize(&original);
    Ok(slab::alloc(Resource::Schema(std::sync::Arc::new(
        normalized,
    ))))
}

/// Validate a schema against a protocol's rules.
///
/// Returns `MessagePack`-encoded `Vec<SerializableValidationError>`.
/// An empty vector means the schema is valid.
///
/// # Errors
///
/// Returns `JsError` if either handle is invalid.
#[wasm_bindgen]
pub fn validate_schema(schema_handle: u32, proto: u32) -> Result<Vec<u8>, JsError> {
    let (schema_val, protocol) = slab::with_two_resources(schema_handle, proto, |r1, r2| {
        let s = slab::as_schema(r1)?;
        let p = slab::as_protocol(r2)?;
        Ok((s.clone(), p.clone()))
    })?;

    let errors = schema::validate(&schema_val, &protocol);
    let serializable: Vec<SerializableValidationError> =
        errors.into_iter().map(Into::into).collect();

    rmp_serde::to_vec_named(&serializable).map_err(|e| -> JsError {
        WasmError::SerializationFailed {
            reason: e.to_string(),
        }
        .into()
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::api::test_support;
    use crate::slab::{self, Resource};

    #[test]
    fn classify_diff_serializes_classification_key() {
        let protocol = panproto_core::schema::Protocol {
            name: "test".into(),
            schema_theory: "ThTest".into(),
            instance_theory: "ThWType".into(),
            ..Default::default()
        };
        let proto_h = slab::alloc(Resource::Protocol(protocol));

        // Adding a vertex is a backward-compatible change.
        let diff = check::SchemaDiff {
            added_vertices: vec!["x".into()],
            ..Default::default()
        };
        let diff_bytes = rmp_serde::to_vec_named(&diff).unwrap();

        let out = classify_diff(proto_h, &diff_bytes);
        let value: serde_json::Value = rmp_serde::from_slice(&out).unwrap();
        assert!(
            value.get("classification").is_some(),
            "serialized CompatReport must carry a classification key: {value}"
        );
        assert_eq!(value["classification"], "backward-compatible");
    }

    #[test]
    fn define_protocol_build_schema_and_metadata() {
        let proto_h = define_protocol(&test_support::protocol_msgpack()).unwrap();
        let schema_h = build_schema(proto_h, &test_support::build_ops_msgpack()).unwrap();
        let meta = schema_metadata(schema_h).unwrap();
        let value: serde_json::Value = rmp_serde::from_slice(&meta).unwrap();
        assert_eq!(
            value.get("protocol").and_then(serde_json::Value::as_str),
            Some("test")
        );
    }

    /// A bundle resolves a ref from one document into a sibling
    /// document's def, so the target's own properties reach the schema.
    /// Parsing only the referring document leaves that target opaque.
    #[test]
    fn parse_schema_bundle_resolves_cross_document_refs() {
        let docs = serde_json::json!([
            {
                "lexicon": 1,
                "id": "pub.layers.annotation.annotationLayer",
                "defs": {
                    "main": {
                        "type": "record",
                        "record": {
                            "type": "object",
                            "required": ["anchor"],
                            "properties": {
                                "anchor": {"type": "ref", "ref": "pub.layers.defs#boundingBox"}
                            }
                        }
                    }
                }
            },
            {
                "lexicon": 1,
                "id": "pub.layers.defs",
                "defs": {
                    "boundingBox": {
                        "type": "object",
                        "required": ["x"],
                        "properties": {"x": {"type": "integer"}}
                    }
                }
            }
        ])
        .to_string();

        let handle = parse_schema_bundle("atproto", docs.as_bytes()).unwrap();
        let meta = schema_metadata(handle).unwrap();
        let value: serde_json::Value = rmp_serde::from_slice(&meta).unwrap();

        let vertices = value["vertices"].as_array().unwrap();
        let kind_of = |id: &str| {
            vertices
                .iter()
                .find(|v| v["id"] == id)
                .map(|v| v["kind"].as_str().unwrap().to_owned())
        };

        assert_eq!(
            kind_of("pub.layers.defs#boundingBox").as_deref(),
            Some("object"),
            "the cross-document ref target must resolve to its typed def"
        );
        assert!(
            kind_of("pub.layers.defs#boundingBox.x").is_some(),
            "the resolved def's own properties must be present"
        );
    }

    #[test]
    fn diff_normalize_and_validate_built_schemas() {
        let s1 = test_support::schema_handle(&test_support::source_schema());
        let s2 = test_support::schema_handle(&test_support::target_schema());
        let diff = diff_schemas(s1, s2);
        assert!(!diff.is_empty(), "diff must encode a result");
        let _normalized = normalize_schema(s1).unwrap();
        let proto_h = test_support::protocol_handle();
        let report = validate_schema(s1, proto_h).unwrap();
        assert_ne!(report, Vec::<u8>::new());
    }

    /// The payloads built from two freshly parsed lexicons, so from schemas
    /// whose tables have hash keys of their own: the post schema's metadata,
    /// the lightweight and the full diff of post against profile, and the
    /// full diff's classification under `ATProto`.
    fn freshly_hashed_payloads() -> Vec<Vec<u8>> {
        let read = |name: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/atproto/lexicons")
                .join(name);
            std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
        };
        let post = parse_atproto_lexicon(&read("app.bsky.feed.post.json")).unwrap();
        let profile = parse_atproto_lexicon(&read("app.bsky.actor.profile.json")).unwrap();
        let spec = rmp_serde::to_vec_named(&panproto_core::protocols::atproto::protocol()).unwrap();
        let proto = define_protocol(&spec).unwrap();
        let full = diff_schemas_full(post, profile);
        let payloads = vec![
            schema_metadata(post).unwrap(),
            diff_schemas(post, profile),
            classify_diff(proto, &full),
            full,
        ];
        for handle in [post, profile, proto] {
            slab::free(handle);
        }
        payloads
    }

    /// The child half of the cross-process test below: one process's
    /// payloads, printed.
    #[test]
    fn one_process_payloads() {
        if std::env::var_os("PP_WASM_PAYLOAD_DUMP").is_none() {
            return;
        }
        print!("<<<{:?}>>>", freshly_hashed_payloads());
    }

    /// Every payload is byte-identical however the schemas' hash keys fall:
    /// on every rebuild in this process, on other threads and in other
    /// processes.
    #[test]
    fn payloads_do_not_depend_on_the_hash_keys() {
        if std::env::var_os("PP_WASM_PAYLOAD_DUMP").is_some() {
            return;
        }
        let expected = freshly_hashed_payloads();
        for _ in 0..16 {
            assert_eq!(
                freshly_hashed_payloads(),
                expected,
                "a rebuild in this process"
            );
        }
        std::thread::scope(|scope| {
            let mut workers = Vec::new();
            for _ in 0..4 {
                workers.push(scope.spawn(freshly_hashed_payloads));
            }
            for worker in workers {
                assert_eq!(
                    worker.join().unwrap(),
                    expected,
                    "a rebuild on another thread"
                );
            }
        });
        let exe = std::env::current_exe().unwrap();
        let printed = format!("<<<{expected:?}>>>");
        for _ in 0..8 {
            let output = std::process::Command::new(&exe)
                .args([
                    "api::schema::tests::one_process_payloads",
                    "--exact",
                    "--nocapture",
                ])
                .env("PP_WASM_PAYLOAD_DUMP", "1")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                text.contains(&printed),
                "another process wrote different payloads: {text}"
            );
        }
    }

    /// The protocol the nested record schemas are built under.
    fn nested_protocol_handle() -> u32 {
        let protocol = panproto_core::schema::Protocol {
            name: "demo-nested-drop".into(),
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
            obj_kinds: ["rec", "rec:body", "object", "string"]
                .into_iter()
                .map(Into::into)
                .collect(),
            ..Default::default()
        };
        define_protocol(&rmp_serde::to_vec_named(&protocol).unwrap()).unwrap()
    }

    /// `rec:body { text, obj { k, d } }`, or without `obj.d`, built under
    /// `protocol` with the edges out of `rec:body` in the order given.
    fn nested_schema(protocol: u32, with_d: bool, body_edges: [&str; 2]) -> u32 {
        let mut ops = vec![
            serde_json::json!({ "op": "vertex", "id": "rec", "kind": "rec", "nsid": null }),
            serde_json::json!({ "op": "vertex", "id": "rec:body", "kind": "rec:body", "nsid": null }),
            serde_json::json!({ "op": "vertex", "id": "rec:body.text", "kind": "string", "nsid": null }),
            serde_json::json!({ "op": "vertex", "id": "rec:body.obj", "kind": "object", "nsid": null }),
            serde_json::json!({ "op": "vertex", "id": "rec:body.obj.k", "kind": "string", "nsid": null }),
            serde_json::json!({ "op": "edge", "src": "rec", "tgt": "rec:body", "kind": "record-schema", "name": null }),
        ];
        if with_d {
            ops.push(serde_json::json!({ "op": "vertex", "id": "rec:body.obj.d", "kind": "string", "nsid": null }));
        }
        for name in body_edges {
            ops.push(serde_json::json!({
                "op": "edge", "src": "rec:body", "tgt": format!("rec:body.{name}"), "kind": "prop", "name": name
            }));
        }
        ops.push(serde_json::json!({ "op": "edge", "src": "rec:body.obj", "tgt": "rec:body.obj.k", "kind": "prop", "name": "k" }));
        if with_d {
            ops.push(serde_json::json!({ "op": "edge", "src": "rec:body.obj", "tgt": "rec:body.obj.d", "kind": "prop", "name": "d" }));
        }
        build_schema(protocol, &rmp_serde::to_vec_named(&ops).unwrap()).unwrap()
    }

    /// `put_json` aligns the view it parses to the complement before `put`:
    /// a lens that drops `obj.d` and whose target schema declares `obj`
    /// before `text` gets the view back with ids `parse_json` numbers
    /// differently from `get`, and putting it back, unedited or edited,
    /// restores `d`.
    #[test]
    fn json_round_trip_restores_a_nested_dropped_field() {
        let protocol_handle = nested_protocol_handle();
        let src_handle = nested_schema(protocol_handle, true, ["text", "obj"]);
        let tgt_handle = nested_schema(protocol_handle, false, ["obj", "text"]);
        let (src_schema, tgt_schema) = slab::try_get_two(src_handle, tgt_handle, |r1, r2| {
            Ok((slab::as_schema(r1)?.clone(), slab::as_schema(r2)?.clone()))
        })
        .unwrap();
        let compiled = panproto_core::inst::CompiledMigration {
            surviving_verts: tgt_schema.vertices.keys().cloned().collect(),
            surviving_edges: tgt_schema.edges.keys().cloned().collect(),
            ..Default::default()
        };
        let migration = slab::alloc(Resource::MigrationWithSchemas {
            compiled,
            src_schema: std::sync::Arc::new(src_schema),
            tgt_schema: std::sync::Arc::new(tgt_schema),
        });

        let source = serde_json::json!({ "text": "hello", "obj": { "k": "1", "d": "2" } });
        let got = get_json_engine(migration, source.to_string().as_bytes(), "rec:body").unwrap();
        let got: serde_json::Value = rmp_serde::from_slice(&got).unwrap();
        assert_eq!(
            got["view"],
            serde_json::json!({ "text": "hello", "obj": { "k": "1" } })
        );
        let complement: Vec<u8> = got["complement"]
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
            .collect();

        for (shown, expected) in [
            (got["view"].clone(), source),
            (
                serde_json::json!({ "text": "bye", "obj": { "k": "9" } }),
                serde_json::json!({ "text": "bye", "obj": { "k": "9", "d": "2" } }),
            ),
        ] {
            let restored = put_json_engine(
                migration,
                shown.to_string().as_bytes(),
                &complement,
                "rec:body",
            )
            .unwrap();
            let restored: serde_json::Value = serde_json::from_slice(&restored).unwrap();
            assert_eq!(restored, expected, "put of {shown}");
        }

        for handle in [migration, tgt_handle, src_handle, protocol_handle] {
            slab::free(handle);
        }
    }

    /// `compose_migrations` gives the composed migration the source schema
    /// of its first argument and the target schema of its second, so
    /// `lift_json` and `get_json` validate records against those schemas.
    /// Composing two identities must therefore accept a record and return
    /// it unchanged, where a composed migration with no schemas refused it.
    #[test]
    fn compose_migrations_keeps_boundary_schemas() {
        let protocol_handle = nested_protocol_handle();
        let src_handle = nested_schema(protocol_handle, true, ["text", "obj"]);
        let tgt_handle = nested_schema(protocol_handle, true, ["text", "obj"]);
        let identity = |schema: u32| {
            let schema = slab::try_get(schema, |r| Ok(slab::as_schema(r)?.clone())).unwrap();
            let compiled = panproto_core::inst::CompiledMigration {
                surviving_verts: schema.vertices.keys().cloned().collect(),
                surviving_edges: schema.edges.keys().cloned().collect(),
                ..Default::default()
            };
            slab::alloc(Resource::MigrationWithSchemas {
                compiled,
                src_schema: std::sync::Arc::new(schema.clone()),
                tgt_schema: std::sync::Arc::new(schema),
            })
        };
        let m1 = identity(src_handle);
        let m2 = identity(tgt_handle);
        let composed = compose_migrations(m1, m2).unwrap();

        let source = serde_json::json!({ "text": "hello", "obj": { "k": "1", "d": "2" } });
        let lifted = lift_json(composed, source.to_string().as_bytes(), "rec:body").unwrap();
        let lifted: serde_json::Value = serde_json::from_slice(&lifted).unwrap();
        assert_eq!(lifted, source, "lift_json through the composed migration");

        let got = get_json_engine(composed, source.to_string().as_bytes(), "rec:body").unwrap();
        let got: serde_json::Value = rmp_serde::from_slice(&got).unwrap();
        assert_eq!(got["view"], source, "get_json through the composed migration");

        for handle in [composed, m1, m2, src_handle, tgt_handle, protocol_handle] {
            slab::free(handle);
        }
    }
}
