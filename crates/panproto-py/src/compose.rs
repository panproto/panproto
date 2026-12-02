//! Python bindings for composing theories along a diagram.
//!
//! Wraps [`panproto_core::gat::compose`]: a [`TheoryDiagram`] of labeled
//! theories related by theory morphisms, its colimit as a [`Composition`]
//! with the inclusion of every node, the [`Provenance`] of every source
//! element, and the [`CompositionReport`] of every check that ran. A refused
//! composition raises `CompositionError` with the structured obstruction.

use std::sync::Arc;

use pyo3::prelude::*;

use panproto_core::gat::{
    ClashPolicy, ComposeOptions, Composition, CompositionMode, CompositionReport, DiagramEdge,
    DiagramNode, Provenance, SymKind, SymRef, TheoryDiagram, compose as gat_compose,
};

use crate::convert;
use crate::error::{CompositionError, GatError, structured_err};
use crate::gat::PyTheory;
use crate::hom::PyTheoryMorphism;

/// Parse a `snake_case` enum value through its serde form.
fn parse_enum<T: serde::de::DeserializeOwned>(
    value: &str,
    what: &str,
    allowed: &str,
) -> PyResult<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).map_err(|_| {
        pyo3::exceptions::PyValueError::new_err(format!(
            "unknown {what} {value:?}; expected one of {allowed}"
        ))
    })
}

fn sym_kind(kind: &str) -> PyResult<SymKind> {
    parse_enum(
        kind,
        "symbol kind",
        "\"sort\", \"op\", \"eq\", \"directed_eq\", \"policy\"",
    )
}

fn composition_err(py: Python<'_>, e: &panproto_core::gat::CompositionError) -> PyErr {
    structured_err(
        py,
        &py.get_type::<CompositionError>(),
        format!("composition failed: {e}"),
        e,
    )
}

// ---------------------------------------------------------------------------
// TheoryDiagram
// ---------------------------------------------------------------------------

/// A diagram of theories: labeled nodes related by theory morphisms.
///
/// Endpoints of edges are named by label, so a diagram means the same thing
/// whatever the order of its nodes and edges. A label is non-empty and
/// contains neither ``.`` nor ``#``.
#[pyclass(
    from_py_object,
    name = "TheoryDiagram",
    frozen,
    module = "panproto._native"
)]
#[derive(Clone)]
pub struct PyTheoryDiagram {
    pub(crate) inner: Arc<TheoryDiagram>,
}

impl PyTheoryDiagram {
    fn wrap(inner: TheoryDiagram) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }
}

/// Read a mapping of labels to theories in its iteration order.
fn labeled_theories(nodes: &Bound<'_, PyAny>) -> PyResult<Vec<DiagramNode>> {
    let items = nodes.call_method0("items")?;
    let mut out = Vec::new();
    for item in items.try_iter()? {
        let (label, theory): (String, PyTheory) = item?.extract()?;
        out.push(DiagramNode {
            label: Arc::from(label.as_str()),
            theory: theory.inner.as_ref().clone(),
        });
    }
    Ok(out)
}

#[pymethods]
impl PyTheoryDiagram {
    /// Build a diagram from a mapping of labels to theories and a sequence
    /// of ``(source label, target label, morphism)`` edges.
    #[new]
    #[pyo3(signature = (nodes, edges=Vec::new()))]
    fn new(
        nodes: &Bound<'_, PyAny>,
        edges: Vec<(String, String, PyTheoryMorphism)>,
    ) -> PyResult<Self> {
        Ok(Self::wrap(TheoryDiagram {
            nodes: labeled_theories(nodes)?,
            edges: edges
                .into_iter()
                .map(|(src, tgt, m)| DiagramEdge {
                    src: Arc::from(src.as_str()),
                    tgt: Arc::from(tgt.as_str()),
                    morphism: m.inner,
                })
                .collect(),
        }))
    }

    /// The span ``left <- shared -> right`` with legs ``i1`` and ``i2``,
    /// whose colimit is the pushout of the two legs. Each node is a
    /// ``(label, theory)`` pair.
    #[staticmethod]
    fn span(
        shared: (String, PyTheory),
        left: (String, PyTheory),
        right: (String, PyTheory),
        i1: PyTheoryMorphism,
        i2: PyTheoryMorphism,
    ) -> Self {
        Self::wrap(TheoryDiagram::span(
            (shared.0, shared.1.inner.as_ref().clone()),
            (left.0, left.1.inner.as_ref().clone()),
            (right.0, right.1.inner.as_ref().clone()),
            i1.inner,
            i2.inner,
        ))
    }

    /// The span ``left <- shared -> right`` whose legs send every sort and
    /// operation of ``shared`` to the same-name sort and operation of each
    /// side.
    ///
    /// Raises
    /// ------
    /// `MorphismError`
    ///     When a sort or operation of ``shared`` is absent from a side.
    #[staticmethod]
    fn by_name(
        py: Python<'_>,
        shared: (String, PyTheory),
        left: (String, PyTheory),
        right: (String, PyTheory),
    ) -> PyResult<Self> {
        TheoryDiagram::by_name(
            (shared.0, shared.1.inner.as_ref().clone()),
            (left.0, left.1.inner.as_ref().clone()),
            (right.0, right.1.inner.as_ref().clone()),
        )
        .map(Self::wrap)
        .map_err(|e| {
            crate::error::gat_err(
                py,
                &py.get_type::<crate::error::MorphismError>(),
                "span by name failed",
                &e,
            )
        })
    }

    /// Nodes without edges, whose colimit is their coproduct.
    #[staticmethod]
    fn discrete(nodes: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self::wrap(TheoryDiagram {
            nodes: labeled_theories(nodes)?,
            edges: Vec::new(),
        }))
    }

    /// Two parallel morphisms ``f, g : src -> tgt``, whose colimit is their
    /// coequalizer.
    #[staticmethod]
    fn parallel(
        src: (String, PyTheory),
        tgt: (String, PyTheory),
        f: PyTheoryMorphism,
        g: PyTheoryMorphism,
    ) -> Self {
        Self::wrap(TheoryDiagram::parallel(
            (src.0, src.1.inner.as_ref().clone()),
            (tgt.0, tgt.1.inner.as_ref().clone()),
            f.inner,
            g.inner,
        ))
    }

    /// The node labels, in node order.
    #[getter]
    fn labels(&self) -> Vec<String> {
        self.inner
            .nodes
            .iter()
            .map(|n| n.label.to_string())
            .collect()
    }

    /// The theory at ``label``.
    ///
    /// Raises
    /// ------
    /// `KeyError`
    ///     When no node has that label.
    fn node(&self, label: &str) -> PyResult<PyTheory> {
        self.inner
            .nodes
            .iter()
            .find(|n| n.label.as_ref() == label)
            .map(|n| PyTheory {
                inner: Arc::new(n.theory.clone()),
            })
            .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(label.to_owned()))
    }

    /// The edges as ``(source label, target label, morphism)`` triples.
    #[getter]
    fn edges(&self) -> Vec<(String, String, PyTheoryMorphism)> {
        self.inner
            .edges
            .iter()
            .map(|e| {
                (
                    e.src.to_string(),
                    e.tgt.to_string(),
                    PyTheoryMorphism {
                        inner: e.morphism.clone(),
                    },
                )
            })
            .collect()
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    fn __repr__(&self) -> String {
        format!(
            "TheoryDiagram(nodes={:?}, edges={})",
            self.labels(),
            self.inner.edges.len()
        )
    }
}

// ---------------------------------------------------------------------------
// Composition, Provenance, CompositionReport
// ---------------------------------------------------------------------------

/// The colimit of a diagram: the theory, the inclusion of every node, the
/// provenance of every source element, and the report of every check.
#[pyclass(name = "Composition", frozen, module = "panproto._native")]
pub struct PyComposition {
    inner: Arc<Composition>,
    labels: Vec<Arc<str>>,
}

#[pymethods]
impl PyComposition {
    /// The result theory.
    #[getter]
    fn theory(&self) -> PyTheory {
        PyTheory {
            inner: Arc::new(self.inner.theory.clone()),
        }
    }

    /// One inclusion per diagram node, in node order.
    #[getter]
    fn inclusions(&self) -> Vec<PyTheoryMorphism> {
        self.inner
            .inclusions
            .iter()
            .map(|m| PyTheoryMorphism { inner: m.clone() })
            .collect()
    }

    /// The inclusion of the node labeled ``label``.
    ///
    /// Raises
    /// ------
    /// `KeyError`
    ///     When the diagram has no node with that label.
    fn inclusion(&self, label: &str) -> PyResult<PyTheoryMorphism> {
        self.labels
            .iter()
            .position(|l| l.as_ref() == label)
            .and_then(|i| self.inner.inclusions.get(i))
            .map(|m| PyTheoryMorphism { inner: m.clone() })
            .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(label.to_owned()))
    }

    /// Where every source element went.
    #[getter]
    fn provenance(&self) -> PyProvenance {
        PyProvenance {
            inner: Arc::new(self.inner.provenance.clone()),
        }
    }

    /// Every check that ran and its outcome.
    #[getter]
    fn report(&self) -> PyCompositionReport {
        PyCompositionReport {
            inner: Arc::new(self.inner.report.clone()),
        }
    }

    /// Verify the universal property against another cocone.
    ///
    /// ``legs`` holds one morphism per node of ``diagram`` (the diagram this
    /// composition was built from), in node order, into ``target``. Returns
    /// the mediating morphism from the composed theory to ``target`` and
    /// the report of the checks it ran.
    ///
    /// Raises
    /// ------
    /// `CompositionError`
    ///     With ``kind == "not_a_cocone"`` when the legs send the members of
    ///     one class to different images, or do not match the diagram.
    #[pyo3(signature = (diagram, target, legs, budget=panproto_core::gat::DEFAULT_VERIFY_BUDGET))]
    fn verify_universal(
        &self,
        py: Python<'_>,
        diagram: &PyTheoryDiagram,
        target: &PyTheory,
        legs: Vec<PyTheoryMorphism>,
        budget: u32,
    ) -> PyResult<(PyTheoryMorphism, PyCompositionReport)> {
        let legs: Vec<_> = legs.into_iter().map(|l| l.inner).collect();
        let (mediator, report) = self
            .inner
            .verify_universal_within(&diagram.inner, &target.inner, &legs, budget)
            .map_err(|e| composition_err(py, &e))?;
        Ok((
            PyTheoryMorphism { inner: mediator },
            PyCompositionReport {
                inner: Arc::new(report),
            },
        ))
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    /// The composition's serde form as a JSON string.
    fn to_json(&self) -> PyResult<String> {
        serde_json::to_string(self.inner.as_ref())
            .map_err(|e| GatError::new_err(format!("composition to_json failed: {e}")))
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "Composition({:?}, nodes={}, status={})",
            self.inner.theory.name,
            self.inner.inclusions.len(),
            enum_name(&self.inner.report.status)?
        ))
    }
}

/// Where every source element of a composition went.
///
/// ``kind`` is one of ``"sort"``, ``"op"``, ``"eq"``, ``"directed_eq"``,
/// ``"policy"``.
#[pyclass(name = "Provenance", frozen, module = "panproto._native")]
pub struct PyProvenance {
    inner: Arc<Provenance>,
}

#[pymethods]
impl PyProvenance {
    /// The name of the image of the element ``name`` of node ``node``, or
    /// ``None`` when the node has no such element.
    fn image(&self, kind: &str, node: &str, name: &str) -> PyResult<Option<String>> {
        Ok(self
            .inner
            .image(sym_kind(kind)?, &SymRef::new(node, name))
            .map(ToString::to_string))
    }

    /// Every ``(node, name)`` whose image is ``result_name``, ascending.
    fn members(&self, kind: &str, result_name: &str) -> PyResult<Vec<(String, String)>> {
        Ok(self
            .inner
            .members(sym_kind(kind)?, result_name)
            .into_iter()
            .map(|r| (r.node.to_string(), r.name.to_string()))
            .collect())
    }

    /// Every ``(node, name, image)`` of one kind, ascending.
    fn entries(&self, kind: &str) -> PyResult<Vec<(String, String, String)>> {
        Ok(self
            .inner
            .map(sym_kind(kind)?)
            .iter()
            .map(|(r, image)| (r.node.to_string(), r.name.to_string(), image.to_string()))
            .collect())
    }

    /// The equations the composition added to identify an operation with
    /// the derived term an edge sends it to: result equation name to
    /// ``(edge position, node, operation)``.
    #[getter]
    fn added_equations(&self) -> std::collections::BTreeMap<String, (usize, String, String)> {
        self.inner
            .added_eqs
            .iter()
            .map(|(name, added)| {
                (
                    name.to_string(),
                    (
                        added.edge,
                        added.op.node.to_string(),
                        added.op.name.to_string(),
                    ),
                )
            })
            .collect()
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    fn __repr__(&self) -> String {
        format!(
            "Provenance(sorts={}, ops={}, eqs={})",
            self.inner.sorts.len(),
            self.inner.ops.len(),
            self.inner.eqs.len()
        )
    }
}

/// Every check a composition ran, and the verdict they add up to.
#[pyclass(name = "CompositionReport", frozen, module = "panproto._native")]
pub struct PyCompositionReport {
    inner: Arc<CompositionReport>,
}

#[pymethods]
impl PyCompositionReport {
    /// ``"amalgamate"`` or ``"explicit_identity"``.
    #[getter]
    fn mode(&self) -> PyResult<String> {
        enum_name(&self.inner.mode)
    }

    /// ``"passed"``, ``"failed"``, or ``"incomplete"``.
    #[getter]
    fn status(&self) -> PyResult<String> {
        enum_name(&self.inner.status)
    }

    /// Whether no two nodes share a same-kind name the morphisms do not
    /// relate.
    #[getter]
    fn name_clash_free(&self) -> bool {
        self.inner.name_clash_free
    }

    /// The records, sorted by ``(check, subject)``, in their serde form.
    #[getter]
    fn checks(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.checks)
    }

    /// Every renaming the freshen clash policy made, in serde form.
    #[getter]
    fn freshened(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.freshened)
    }

    /// The records of one check (for instance ``"cocone_commutes"``).
    fn records(&self, py: Python<'_>, check: &str) -> PyResult<Py<PyAny>> {
        let kind = parse_enum(check, "composition check", "a composition check name")?;
        let records: Vec<_> = self.inner.records(kind).cloned().collect();
        convert::to_python(py, &records)
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "CompositionReport(status={}, checks={})",
            enum_name(&self.inner.status)?,
            self.inner.checks.len()
        ))
    }
}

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

/// Compute the colimit of a diagram of theories.
///
/// Parameters
/// ----------
/// diagram : `TheoryDiagram`
///     The diagram.
/// `result_name` : str
///     The name of the composed theory.
/// mode : str
///     ``"explicit_identity"`` (identify exactly what the morphisms relate)
///     or ``"amalgamate"`` (also identify same-kind symbols with one name).
/// clash : str
///     ``"reject"`` or ``"freshen"``: what to do, in explicit-identity
///     mode, when two classes would get one name.
/// `rewrite_budget` : int
///     The budget a verification gives the decision of one equality: law
///     instances in a round, and distinct terms, before it is undecided.
///
/// Returns
/// -------
/// Composition
///
/// Raises
/// ------
/// `CompositionError`
///     Naming the first obstruction, with its structured ``detail``.
#[pyfunction]
#[pyo3(signature = (diagram, *, result_name, mode="explicit_identity", clash="reject", rewrite_budget=panproto_core::gat::DEFAULT_VERIFY_BUDGET))]
pub fn compose(
    py: Python<'_>,
    diagram: &PyTheoryDiagram,
    result_name: &str,
    mode: &str,
    clash: &str,
    rewrite_budget: u32,
) -> PyResult<PyComposition> {
    let opts = ComposeOptions {
        mode: parse_enum::<CompositionMode>(
            mode,
            "composition mode",
            "\"explicit_identity\", \"amalgamate\"",
        )?,
        result_name: Arc::from(result_name),
        clash: parse_enum::<ClashPolicy>(clash, "clash policy", "\"reject\", \"freshen\"")?,
        rewrite_budget,
    };
    let diagram_ref = Arc::clone(&diagram.inner);
    let composition = py
        .detach(|| gat_compose(&diagram_ref, &opts))
        .map_err(|e| composition_err(py, &e))?;
    Ok(PyComposition {
        inner: Arc::new(composition),
        labels: diagram
            .inner
            .nodes
            .iter()
            .map(|n| Arc::clone(&n.label))
            .collect(),
    })
}

/// Register composition types and functions on the parent module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyTheoryDiagram>()?;
    parent.add_class::<PyComposition>()?;
    parent.add_class::<PyProvenance>()?;
    parent.add_class::<PyCompositionReport>()?;
    parent.add_function(wrap_pyfunction!(compose, parent)?)?;
    Ok(())
}
