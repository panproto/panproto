//! # panproto-py
//!
//! Native Python bindings for panproto via `PyO3`.
//!
//! This crate compiles to a `cdylib` that maturin packages as
//! `panproto._native`. The pure-Python layer in `bindings/python/src/panproto/`
//! re-exports these types under the `panproto` namespace.
//!
//! ## Architecture
//!
//! Unlike the WASM bindings (`panproto-wasm`), which use a thread-local
//! slab allocator with opaque `u32` handles and `MessagePack` IPC, the `PyO3`
//! bindings use `#[pyclass]` structs that own (or `Arc`-share) the
//! underlying Rust data directly. Python's garbage collector manages
//! lifetimes; no explicit `free_handle()` is needed.
//!
//! Data crosses the boundary via `pythonize` (serde ↔ Python dicts)
//! instead of `MessagePack`, eliminating the encode/decode overhead.

mod check;
mod compose;
mod convert;
mod error;
mod expr;
mod gat;
mod git;
// The one module in this crate permitted to write `unsafe`. Every
// native grammar crosses into the process through it, so confining the
// permission here is what lets the rest of the crate stay under the
// workspace's `unsafe_code = "deny"` rather than carrying an `allow`
// at each site that happens to need one.
#[allow(unsafe_code, reason = "the audited native grammar boundary")]
mod grammar_boundary;
mod hom;
mod inst;
mod io;
mod lens;
mod lexicon;
mod mig;
mod parse;
mod project;
mod protocols;
mod protolens_fleet;
mod schema;
mod theory_identity;
mod vcs;

use pyo3::prelude::*;

/// The native extension module for panproto.
///
/// Registered as `panproto._native` by maturin.
#[pymodule]
#[pyo3(name = "_native")]
fn native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // Exception hierarchy
    error::register(m)?;

    // Schema types: Protocol, Schema, SchemaBuilder, Vertex, Edge, etc.
    schema::register(m)?;

    // Protocol registry: list_builtin_protocols, get_builtin_protocol, define_protocol
    protocols::register(m)?;

    // Migration: Migration, MigrationBuilder, CompiledMigration, compile, check_existence
    mig::register(m)?;

    // Hom search + cascade: TheoryMorphism, SchemaMorphism, FoundMorphism, find_morphisms, etc.
    hom::register(m)?;

    // Check: SchemaDiff, CompatReport, diff_schemas, diff_and_classify
    check::register(m)?;

    // Instance: Instance (W-type)
    inst::register(m)?;

    // I/O: IoRegistry (50 protocol codecs)
    io::register(m)?;

    // Lens: Lens, auto_generate_lens, classify_transform
    lens::register(m)?;

    // GAT: Theory, Model, create_theory, colimit, check_morphism, migrate_model
    gat::register(m)?;

    // Theory composition: TheoryDiagram, Composition, Provenance, compose
    compose::register(m)?;

    // Theory identity and change classification: hash_theory,
    // hash_theory_content, classify_theory_change
    theory_identity::register(m)?;

    // Protolens chains across theories and schemas: lift_protolens,
    // apply_to_fleet, diff_to_protolens
    protolens_fleet::register(m)?;

    // Lexicon parsing + schema-to-theory: parse_atproto_lexicon,
    // parse_schema_document, parse_schema_bundle, theory_of
    lexicon::register(m)?;

    // Expressions: Expr, parse_expr, eval_with_instance
    expr::register(m)?;

    // VCS: VcsRepository
    vcs::register(m)?;

    // Parse: AstParserRegistry, parse_source_file
    parse::register(m)?;

    // Project: ProjectBuilder, ProjectSchema, build_project, parse_project
    project::register(m)?;

    // Git: GitImportResult, git_import
    git::register(m)?;

    Ok(())
}
