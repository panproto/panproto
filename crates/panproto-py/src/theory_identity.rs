//! Python bindings for the identity of theories and the classification of
//! changes to them.
//!
//! Wraps [`panproto_core::vcs::hash::hash_theory`] (the object address),
//! [`panproto_core::vcs::hash::hash_theory_content`] (the content hash),
//! and [`panproto_core::check::classify_theory_change`].

use std::sync::Arc;

use pyo3::prelude::*;

use panproto_core::check::{TheoryCompatReport, classify_theory_change as classify};
use panproto_core::vcs::hash;

use crate::convert;
use crate::error::GatError;
use crate::gat::PyTheory;

/// The serde name of a unit enum value.
fn enum_name<T: serde::Serialize>(value: &T) -> PyResult<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => Ok(name),
        Ok(other) => Err(GatError::new_err(format!(
            "expected a unit variant, got {other}"
        ))),
        Err(e) => Err(GatError::new_err(e.to_string())),
    }
}

/// The object address of a theory, in hex: the hash of its serialized
/// bytes, as the version-control store files it.
///
/// Raises
/// ------
/// `GatError`
///     When the theory cannot be serialized.
#[pyfunction]
pub fn hash_theory(theory: &PyTheory) -> PyResult<String> {
    hash::hash_theory(&theory.inner)
        .map(|id| id.to_string())
        .map_err(|e| GatError::new_err(format!("hash_theory failed: {e}")))
}

/// The content hash of a theory, in hex.
///
/// Invariant under the order of declarations, repeated declarations, the
/// names of every bound variable (equation variables, sort parameters,
/// operation inputs, ``let`` and ``case`` binders), the orientation of an
/// undirected equation, and the names of the theory, its equations and its
/// holes; sensitive to everything else.
///
/// Raises
/// ------
/// `GatError`
///     When the theory cannot be serialized.
#[pyfunction]
pub fn hash_theory_content(theory: &PyTheory) -> PyResult<String> {
    hash::hash_theory_content(&theory.inner)
        .map(|id| id.to_string())
        .map_err(|e| GatError::new_err(format!("hash_theory_content failed: {e}")))
}

/// The classification of a change from one theory to another.
///
/// ``clients`` says whether the old theory includes into the new one (every
/// old sort and operation kept with its signature and every old law
/// entailed), ``models`` whether the new one includes into the old one
/// (every old model is a new model); each is ``"passed"``, ``"failed"``,
/// or ``"incomplete"``. ``classification`` is ``"fully-compatible"`` when
/// both pass, ``"backward-compatible"`` when only ``clients`` does, and
/// ``"breaking"`` otherwise.
#[pyclass(name = "TheoryCompatReport", frozen, module = "panproto._native")]
pub struct PyTheoryCompatReport {
    inner: Arc<TheoryCompatReport>,
}

#[pymethods]
impl PyTheoryCompatReport {
    /// The verdict.
    #[getter]
    fn classification(&self) -> PyResult<String> {
        enum_name(&self.inner.classification)
    }

    /// Whether the old theory includes into the new one.
    #[getter]
    fn clients(&self) -> PyResult<String> {
        enum_name(&self.inner.clients)
    }

    /// Whether the new theory includes into the old one.
    #[getter]
    fn models(&self) -> PyResult<String> {
        enum_name(&self.inner.models)
    }

    /// Why the client inclusion failed or was undecided.
    #[getter]
    fn client_error(&self) -> Option<String> {
        self.inner.client_error.clone()
    }

    /// Why the model inclusion failed or was undecided.
    #[getter]
    fn model_error(&self) -> Option<String> {
        self.inner.model_error.clone()
    }

    /// The declaration-level changes, each a dict with ``kind``, ``name``,
    /// ``breaks_clients`` and ``breaks_models``.
    #[getter]
    fn changes(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.changes)
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "TheoryCompatReport({}, changes={})",
            enum_name(&self.inner.classification)?,
            self.inner.changes.len()
        ))
    }
}

/// Classify the change from ``old`` to ``new``.
#[pyfunction]
pub fn classify_theory_change(old: &PyTheory, new: &PyTheory) -> PyTheoryCompatReport {
    PyTheoryCompatReport {
        inner: Arc::new(classify(&old.inner, &new.inner)),
    }
}

/// Register theory identity and classification on the parent module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyTheoryCompatReport>()?;
    parent.add_function(wrap_pyfunction!(hash_theory, parent)?)?;
    parent.add_function(wrap_pyfunction!(hash_theory_content, parent)?)?;
    parent.add_function(wrap_pyfunction!(classify_theory_change, parent)?)?;
    Ok(())
}
