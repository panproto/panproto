//! Python bindings for moving protolens chains between theories and
//! schemas: lifting along a theory morphism, applying to a fleet of
//! schemas, and deriving a chain from a schema diff.
//!
//! Thin wrappers over [`panproto_core::lens::lift_chain`],
//! [`panproto_core::lens::apply_to_fleet`] and
//! [`panproto_core::lens::diff_to_protolens`].

use std::collections::BTreeMap;
use std::sync::Arc;

use pyo3::prelude::*;

use panproto_core::gat::Name;
use panproto_core::lens::{self, DiffSpec, KindChange};

use crate::error::LensError;
use crate::hom::PyTheoryMorphism;
use crate::lens::{PyLens, PyProtolensChain};
use crate::schema::{PyProtocol, PySchema};

/// Lift a protolens chain along a theory morphism.
///
/// Every step's schema transforms are rewritten by the morphism's sort and
/// operation maps; value-level field transforms, which are keyed by vertex
/// and read no theory symbol, are kept.
#[pyfunction]
pub fn lift_protolens(chain: &PyProtolensChain, morphism: &PyTheoryMorphism) -> PyProtolensChain {
    let stages = chain
        .stages
        .iter()
        .map(|stage| panproto_core::lens_dsl::steps::CompiledStage {
            chain: lens::lift_chain(&stage.chain, &morphism.inner),
            field_transforms: stage.field_transforms.clone(),
        })
        .collect();
    PyProtolensChain::from_stages(stages)
}

/// The outcome of applying a protolens chain to a fleet of schemas.
#[pyclass(name = "FleetResult", frozen, module = "panproto._native")]
pub struct PyFleetResult {
    applied: Vec<(String, Py<PyLens>)>,
    skipped: BTreeMap<String, Vec<String>>,
}

#[pymethods]
impl PyFleetResult {
    /// The lens the chain instantiates at each schema it applies to.
    #[getter]
    fn applied(&self, py: Python<'_>) -> BTreeMap<String, Py<PyLens>> {
        self.applied
            .iter()
            .map(|(name, lens)| (name.clone(), lens.clone_ref(py)))
            .collect()
    }

    /// Why the chain does not apply to each other schema.
    #[getter]
    fn skipped(&self) -> BTreeMap<String, Vec<String>> {
        self.skipped.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "FleetResult(applied={}, skipped={})",
            self.applied.len(),
            self.skipped.len()
        )
    }
}

/// Apply a protolens chain to every schema of a fleet.
///
/// Each schema whose every step applies (checked at the schema its
/// predecessor produces) gets the lens the chain instantiates there; the
/// others are reported with the failing step's reasons.
#[pyfunction]
pub fn apply_to_fleet(
    py: Python<'_>,
    chain: &PyProtolensChain,
    schemas: BTreeMap<String, PySchema>,
    protocol: &PyProtocol,
) -> PyResult<PyFleetResult> {
    let fleet: Vec<(Name, panproto_core::schema::Schema)> = schemas
        .into_iter()
        .map(|(name, schema)| (Name::from(name.as_str()), schema.inner.as_ref().clone()))
        .collect();
    let result = lens::apply_to_fleet(&chain.inner, &fleet, &protocol.inner);
    let applied = result
        .applied
        .into_iter()
        .map(|(name, lens)| {
            Py::new(
                py,
                PyLens {
                    inner: Arc::new(lens),
                },
            )
            .map(|l| (name.to_string(), l))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let skipped = result
        .skipped
        .into_iter()
        .map(|(name, reasons)| (name.to_string(), reasons))
        .collect();
    Ok(PyFleetResult { applied, skipped })
}

/// The protolens chain a schema diff induces: drops, then kind changes,
/// then additions, read from the structural part of the diff of ``old``
/// and ``new``.
///
/// Raises
/// ------
/// `LensError`
///     When a kind change has no registered coercion or the diff disagrees
///     with the schemas.
#[pyfunction]
pub fn diff_to_protolens(old: &PySchema, new: &PySchema) -> PyResult<PyProtolensChain> {
    let diff = panproto_core::check::diff(&old.inner, &new.inner);
    let spec = DiffSpec {
        added_vertices: diff.added_vertices,
        removed_vertices: diff.removed_vertices,
        kind_changes: diff
            .kind_changes
            .into_iter()
            .map(|k| KindChange {
                vertex_id: k.vertex_id,
                old_kind: k.old_kind,
                new_kind: k.new_kind,
            })
            .collect(),
        added_edges: diff.added_edges,
        removed_edges: diff.removed_edges,
    };
    lens::diff_to_protolens(&spec, &old.inner, &new.inner)
        .map(PyProtolensChain::from_chain)
        .map_err(|e| LensError::new_err(format!("diff_to_protolens failed: {e}")))
}

/// Register the fleet bindings on the parent module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyFleetResult>()?;
    parent.add_function(wrap_pyfunction!(lift_protolens, parent)?)?;
    parent.add_function(wrap_pyfunction!(apply_to_fleet, parent)?)?;
    parent.add_function(wrap_pyfunction!(diff_to_protolens, parent)?)?;
    Ok(())
}
