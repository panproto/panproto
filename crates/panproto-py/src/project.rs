//! Python bindings for multi-file project assembly.

use std::collections::HashMap;

use pyo3::prelude::*;

use panproto_project::ProjectBuilder;
use panproto_project::resolve::{ResolveRule, default_rules};

use crate::schema::PySchema;

/// A rule matching import vertices to export vertices of one protocol.
///
/// An import vertex of kind ``import_vertex_kind`` in a file of
/// ``protocol`` whose source path (the value of its descendant constraint
/// ``source_constraint_sort``) names another file is linked to that file's
/// vertices of kind ``export_vertex_kind`` by an edge of kind
/// ``resolved_edge_kind``.
#[pyclass(
    from_py_object,
    name = "ResolveRule",
    frozen,
    eq,
    module = "panproto._native"
)]
#[derive(Clone, PartialEq, Eq)]
pub struct PyResolveRule {
    inner: ResolveRule,
}

#[pymethods]
impl PyResolveRule {
    #[new]
    const fn new(
        protocol: String,
        import_vertex_kind: String,
        export_vertex_kind: String,
        source_constraint_sort: String,
        resolved_edge_kind: String,
    ) -> Self {
        Self {
            inner: ResolveRule {
                protocol,
                import_vertex_kind,
                export_vertex_kind,
                source_constraint_sort,
                resolved_edge_kind,
            },
        }
    }

    /// The protocol the rule applies to.
    #[getter]
    fn protocol(&self) -> &str {
        &self.inner.protocol
    }

    /// The vertex kind of an import.
    #[getter]
    fn import_vertex_kind(&self) -> &str {
        &self.inner.import_vertex_kind
    }

    /// The vertex kind of an export.
    #[getter]
    fn export_vertex_kind(&self) -> &str {
        &self.inner.export_vertex_kind
    }

    /// The constraint sort that holds an import's source path.
    #[getter]
    fn source_constraint_sort(&self) -> &str {
        &self.inner.source_constraint_sort
    }

    /// The edge kind a resolved import gets.
    #[getter]
    fn resolved_edge_kind(&self) -> &str {
        &self.inner.resolved_edge_kind
    }

    fn __repr__(&self) -> String {
        format!(
            "ResolveRule({:?}, {:?} -> {:?} as {:?})",
            self.inner.protocol,
            self.inner.import_vertex_kind,
            self.inner.export_vertex_kind,
            self.inner.resolved_edge_kind
        )
    }
}

/// The built-in import-resolution rules.
#[pyfunction]
fn default_resolve_rules() -> Vec<PyResolveRule> {
    default_rules()
        .into_iter()
        .map(|inner| PyResolveRule { inner })
        .collect()
}

/// Builder for assembling a multi-file project into a unified schema.
///
/// Files are added one at a time (or by scanning a directory), then assembled
/// into a [`PyProjectSchema`] via coproduct construction.
#[pyclass(name = "ProjectBuilder", module = "panproto._native")]
pub struct PyProjectBuilder {
    inner: ProjectBuilder,
}

#[pymethods]
impl PyProjectBuilder {
    /// Start a project. ``resolve_rules`` replaces the built-in
    /// import-resolution rules; an empty list resolves no imports.
    #[new]
    #[pyo3(signature = (resolve_rules=None))]
    fn new(resolve_rules: Option<Vec<PyResolveRule>>) -> Self {
        let mut inner = ProjectBuilder::new();
        if let Some(rules) = resolve_rules {
            inner.set_resolve_rules(rules.into_iter().map(|r| r.inner).collect());
        }
        Self { inner }
    }

    /// The rules that resolve cross-file imports.
    #[getter]
    fn resolve_rules(&self) -> Vec<PyResolveRule> {
        self.inner
            .resolve_rules()
            .iter()
            .map(|r| PyResolveRule { inner: r.clone() })
            .collect()
    }

    /// Resolve cross-file imports by ``rules`` in place of the current ones.
    fn set_resolve_rules(&mut self, rules: Vec<PyResolveRule>) {
        self.inner
            .set_resolve_rules(rules.into_iter().map(|r| r.inner).collect());
    }

    /// Add a file to the project.
    ///
    /// Parses the file, so it runs with the GIL released.
    fn add_file(&mut self, py: Python<'_>, path: &str, content: &[u8]) -> PyResult<()> {
        py.detach(|| self.inner.add_file(std::path::Path::new(path), content))
            .map_err(|e| crate::error::PanprotoError::new_err(e.to_string()))
    }

    /// Add all files in a directory recursively.
    ///
    /// Walks and parses the tree, so it runs with the GIL released.
    fn add_directory(&mut self, py: Python<'_>, path: &str) -> PyResult<()> {
        py.detach(|| self.inner.add_directory(std::path::Path::new(path)))
            .map_err(|e| crate::error::PanprotoError::new_err(e.to_string()))
    }

    /// Get the number of files added.
    fn file_count(&self) -> usize {
        self.inner.file_count()
    }

    fn __repr__(&self) -> String {
        format!("ProjectBuilder({} files)", self.inner.file_count())
    }
}

/// A parsed project containing a unified schema and per-file metadata.
#[pyclass(name = "ProjectSchema", module = "panproto._native")]
pub struct PyProjectSchema {
    inner: panproto_project::ProjectSchema,
}

#[pymethods]
impl PyProjectSchema {
    /// Get the unified schema.
    #[getter]
    fn schema(&self) -> PySchema {
        PySchema::unbound(std::sync::Arc::new(self.inner.schema.clone()))
    }

    /// Get the file -> protocol mapping as a dict.
    fn protocol_map(&self) -> HashMap<String, String> {
        self.inner
            .protocol_map
            .iter()
            .map(|(k, v)| (k.display().to_string(), v.clone()))
            .collect()
    }

    /// The cross-file imports the build resolved, each a dict with
    /// ``import_vertex``, ``export_vertex``, ``source_file`` and
    /// ``target_file``.
    #[getter]
    fn resolved_imports(&self) -> Vec<HashMap<&'static str, String>> {
        self.inner
            .resolved_imports
            .iter()
            .map(|r| {
                HashMap::from([
                    ("import_vertex", r.import_vertex.to_string()),
                    ("export_vertex", r.export_vertex.to_string()),
                    ("source_file", r.source_file.display().to_string()),
                    ("target_file", r.target_file.display().to_string()),
                ])
            })
            .collect()
    }

    /// Get the list of file paths.
    fn file_paths(&self) -> Vec<String> {
        self.inner
            .file_map
            .keys()
            .map(|p| p.display().to_string())
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "ProjectSchema({} files, {} vertices)",
            self.inner.file_map.len(),
            self.inner.schema.vertices.len()
        )
    }
}

/// Build a `ProjectSchema` from a `ProjectBuilder`.
///
/// Assembles the coproduct over every file, so it runs with the GIL
/// released.
#[pyfunction]
fn build_project(py: Python<'_>, builder: &mut PyProjectBuilder) -> PyResult<PyProjectSchema> {
    // We need to take ownership, so swap with a fresh builder.
    let owned = std::mem::replace(&mut builder.inner, ProjectBuilder::new());
    let project = py
        .detach(|| owned.build())
        .map_err(|e| crate::error::PanprotoError::new_err(e.to_string()))?;
    Ok(PyProjectSchema { inner: project })
}

/// Parse a directory into a `ProjectSchema` (convenience function).
///
/// Walks, parses, and assembles the tree with the GIL released.
#[pyfunction]
fn parse_project(py: Python<'_>, directory: &str) -> PyResult<PyProjectSchema> {
    let project = py
        .detach(|| {
            let mut builder = ProjectBuilder::new();
            builder.add_directory(std::path::Path::new(directory))?;
            builder.build()
        })
        .map_err(|e| crate::error::PanprotoError::new_err(e.to_string()))?;
    Ok(PyProjectSchema { inner: project })
}

/// Register project types on the parent module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyProjectBuilder>()?;
    parent.add_class::<PyResolveRule>()?;
    parent.add_function(wrap_pyfunction!(default_resolve_rules, parent)?)?;
    parent.add_class::<PyProjectSchema>()?;
    parent.add_function(wrap_pyfunction!(build_project, parent)?)?;
    parent.add_function(wrap_pyfunction!(parse_project, parent)?)?;
    Ok(())
}
