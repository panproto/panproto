//! Python bindings for panproto GAT (generalized algebraic theory) operations.
//!
//! Wraps `panproto-gat`: theories, morphisms, models, colimits.
//! Note that `Model` contains function pointers (`Arc<dyn Fn>`) and
//! thus cannot be serialized or cloned. We expose it as an opaque
//! handle with limited introspection.

use std::path::Path;
use std::sync::Arc;

use pyo3::prelude::*;

use panproto_core::gat::{
    self, CriticalPair, DirectedEquation, EqWitness, Equation, FreeModelConfig, Model, ModelValue,
    Operation, RewriteSystemReport, RuleViolation, Sort, SortExpr, Theory, TheoryMorphism,
    WitnessJustification,
};
use panproto_core::theory_dsl::{
    TheoryBody, TheoryDocument,
    compile_class::compile_class,
    compile_inductive::compile_inductive,
    compile_theory::{compile_theory_with_resolver, parse_term},
    eval::{eval_json, eval_nickel, eval_yaml},
};

use crate::convert;
use crate::error::{ModelError, MorphismError};
use crate::hom::PyTheoryMorphism;

/// A generalized algebraic theory.
#[pyclass(from_py_object, name = "Theory", frozen, module = "panproto._native")]
#[derive(Clone)]
pub struct PyTheory {
    pub(crate) inner: Arc<Theory>,
}

#[pymethods]
impl PyTheory {
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    /// Number of sorts in the theory.
    #[getter]
    fn sort_count(&self) -> usize {
        self.inner.sorts.len()
    }

    /// Number of operations in the theory.
    #[getter]
    fn op_count(&self) -> usize {
        self.inner.ops.len()
    }

    /// Number of equations in the theory.
    #[getter]
    fn eq_count(&self) -> usize {
        self.inner.eqs.len()
    }

    /// Sorts as a list of dicts.
    #[getter]
    fn sorts(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.sorts)
    }

    /// Operations as a list of dicts.
    #[getter]
    fn ops(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.ops)
    }

    /// Equations as a list of dicts.
    #[getter]
    fn eqs(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.eqs)
    }

    /// Number of directed equations (rewrite rules) in the theory.
    #[getter]
    fn directed_eq_count(&self) -> usize {
        self.inner.directed_eqs.len()
    }

    /// Directed equations (rewrite rules) as a list of dicts.
    #[getter]
    fn directed_eqs(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner.directed_eqs)
    }

    /// The names of the theories this theory extends.
    #[getter]
    fn extends(&self) -> Vec<String> {
        self.inner.extends.iter().map(ToString::to_string).collect()
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, self.inner.as_ref())
    }

    /// Serialize this theory to a JSON string.
    ///
    /// The output is the flat ``panproto_gat::Theory`` serde shape (the
    /// same shape ``Theory.to_dict()`` returns, just rendered as a JSON
    /// document). Round-trips with :func:`Theory.from_dict_json`.
    fn to_json(&self) -> PyResult<String> {
        serde_json::to_string_pretty(self.inner.as_ref())
            .map_err(|e| crate::error::GatError::new_err(format!("theory to_json failed: {e}")))
    }

    /// Serialize this theory to a YAML string.
    ///
    /// The output is the flat ``panproto_gat::Theory`` serde shape
    /// (same as :meth:`to_json`, rendered as YAML). Round-trips with
    /// :meth:`from_dict_yaml`.
    fn to_yaml(&self) -> PyResult<String> {
        yaml_serde::to_string(self.inner.as_ref())
            .map_err(|e| crate::error::GatError::new_err(format!("theory to_yaml failed: {e}")))
    }

    /// Construct a theory from the YAML-rendered ``panproto_gat::Theory``
    /// shape. Inverse of :meth:`to_yaml`.
    ///
    /// To compile a DSL document (the YAML lens-DSL surface), use
    /// :meth:`from_yaml` instead.
    #[classmethod]
    fn from_dict_yaml(_cls: &Bound<'_, pyo3::types::PyType>, payload: &str) -> PyResult<Self> {
        let theory: Theory = yaml_serde::from_str(payload).map_err(|e| {
            crate::error::GatError::new_err(format!("theory from_dict_yaml failed: {e}"))
        })?;
        Ok(Self {
            inner: Arc::new(theory),
        })
    }

    /// Construct a theory from the serialized ``panproto_gat::Theory`` shape.
    ///
    /// Inverse of :meth:`to_json`. The expected payload is a flat
    /// theory record with ``name``, ``sorts``, ``ops``, and ``eqs``
    /// keys; this is the round-trip path for a theory that was
    /// previously emitted with :meth:`to_json`.
    ///
    /// To compile a *DSL document* (the JSON / YAML / Nickel surface
    /// from ``panproto-theory-dsl``), use :meth:`from_json`,
    /// :meth:`from_yaml`, or :meth:`from_nickel` instead.
    #[classmethod]
    fn from_dict_json(_cls: &Bound<'_, pyo3::types::PyType>, payload: &str) -> PyResult<Self> {
        let theory: Theory = serde_json::from_str(payload).map_err(|e| {
            crate::error::GatError::new_err(format!("theory from_dict_json failed: {e}"))
        })?;
        Ok(Self {
            inner: Arc::new(theory),
        })
    }

    /// Compile a JSON DSL document into a theory.
    ///
    /// Accepts the JSON surface of ``panproto-theory-dsl``: a top-level
    /// document with ``id`` and ``description`` plus exactly one body
    /// variant of ``theory``, ``class``, or ``inductive``. The
    /// dependent-sort surface (``Tm(arrow(a, b))`` etc.) is supported on
    /// the same footing as the Rust ``class!`` / ``inductive!`` macros.
    ///
    /// Other body variants (``morphism``, ``compose``, ``protocol``,
    /// ``bundle``, ``instance``) cannot collapse to a single
    /// ``Theory`` and raise ``GatError``; use the DSL crate directly
    /// (or :meth:`Protocol.from_theories`) for those.
    #[classmethod]
    fn from_json(_cls: &Bound<'_, pyo3::types::PyType>, source: &str) -> PyResult<Self> {
        compile_dsl_to_theory(eval_json(source).map_err(|e| dsl_err(&e))?)
    }

    /// Compile a YAML DSL document into a theory.
    ///
    /// Same body-variant rules as :meth:`from_json`.
    #[classmethod]
    fn from_yaml(_cls: &Bound<'_, pyo3::types::PyType>, source: &str) -> PyResult<Self> {
        compile_dsl_to_theory(eval_yaml(source).map_err(|e| dsl_err(&e))?)
    }

    /// Compile a Nickel DSL document into a theory.
    ///
    /// Same body-variant rules as :meth:`from_json`. ``import_paths``
    /// (default empty) extends Nickel's import-resolution lookup so
    /// user-defined modules can be referenced from ``source``. The
    /// bundled ``panproto/theory.ncl`` contracts are always available
    /// without configuring an import path.
    #[classmethod]
    #[pyo3(signature = (source, import_paths=None))]
    fn from_nickel(
        _cls: &Bound<'_, pyo3::types::PyType>,
        source: &str,
        import_paths: Option<Vec<std::path::PathBuf>>,
    ) -> PyResult<Self> {
        let paths = import_paths.unwrap_or_default();
        compile_dsl_to_theory(eval_nickel(source, &paths).map_err(|e| dsl_err(&e))?)
    }

    /// Compile a DSL document from a path, dispatching on file
    /// extension (``.ncl`` → Nickel, ``.json`` → JSON, ``.yaml`` /
    /// ``.yml`` → YAML).
    #[classmethod]
    #[allow(clippy::needless_pass_by_value)] // pyo3 #[classmethod] requires an owned argument here.
    fn from_path(
        _cls: &Bound<'_, pyo3::types::PyType>,
        path: std::path::PathBuf,
    ) -> PyResult<Self> {
        let source = std::fs::read_to_string(&path).map_err(|e| {
            crate::error::GatError::new_err(format!("could not read {}: {e}", path.display()))
        })?;
        let ext = path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("");
        // Note: this match is case-sensitive. A file named
        // `theory.JSON` (uppercase extension) would fall through to
        // the unsupported-extension branch. Real-world theory files
        // virtually always use lowercase extensions; lowercasing
        // here would mask user mistakes more than it would help, so
        // we leave the strict match in place.
        let doc = match ext {
            "json" => eval_json(&source).map_err(|e| dsl_err(&e))?,
            "yaml" | "yml" => eval_yaml(&source).map_err(|e| dsl_err(&e))?,
            "ncl" => {
                let parent = path
                    .parent()
                    .map(Path::to_path_buf)
                    .into_iter()
                    .collect::<Vec<_>>();
                eval_nickel(&source, &parent).map_err(|e| dsl_err(&e))?
            }
            other => {
                return Err(crate::error::GatError::new_err(format!(
                    "unsupported theory file extension: {other:?}; expected .json, .yaml, .yml, or .ncl"
                )));
            }
        };
        compile_dsl_to_theory(doc)
    }

    fn __repr__(&self) -> String {
        format!(
            "Theory({:?}, sorts={}, ops={}, eqs={})",
            self.inner.name,
            self.inner.sorts.len(),
            self.inner.ops.len(),
            self.inner.eqs.len()
        )
    }
}

/// A constructor-tagged model value: a constructor of a closed sort, or a
/// term-built element of a constructed model, applied to argument values.
#[pyclass(
    skip_from_py_object,
    name = "Constructor",
    frozen,
    eq,
    hash,
    module = "panproto._native"
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyConstructor {
    tag: String,
    args: Vec<HashableValue>,
}

/// A model value with the structural equality and hash Python needs to
/// key a dict or a set by it.
#[derive(Clone, Debug, PartialEq)]
struct HashableValue(ModelValue);

impl Eq for HashableValue {}

impl std::hash::Hash for HashableValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        hash_value(&self.0, state);
    }
}

fn hash_value<H: std::hash::Hasher>(value: &ModelValue, state: &mut H) {
    use std::hash::Hash;
    match value {
        ModelValue::Str(s) => (0u8, s).hash(state),
        ModelValue::Int(i) => (1u8, i).hash(state),
        ModelValue::Bool(b) => (2u8, b).hash(state),
        ModelValue::Null => 3u8.hash(state),
        ModelValue::List(items) => {
            4u8.hash(state);
            items.len().hash(state);
            for item in items {
                hash_value(item, state);
            }
        }
        ModelValue::Map(entries) => {
            5u8.hash(state);
            let mut keys: Vec<&String> = entries.keys().collect();
            keys.sort();
            for key in keys {
                key.hash(state);
                if let Some(v) = entries.get(key) {
                    hash_value(v, state);
                }
            }
        }
        ModelValue::Constructor { tag, args } => {
            (6u8, tag).hash(state);
            for arg in args {
                hash_value(arg, state);
            }
        }
        other => format!("{other:?}").hash(state),
    }
}

#[pymethods]
impl PyConstructor {
    #[new]
    fn new(tag: String, args: Vec<Bound<'_, PyAny>>) -> PyResult<Self> {
        Ok(Self {
            tag,
            args: args
                .into_iter()
                .map(|a| value_from_py(&a).map(HashableValue))
                .collect::<PyResult<_>>()?,
        })
    }

    /// The constructor's name.
    #[getter]
    fn tag(&self) -> &str {
        &self.tag
    }

    /// The argument values.
    #[getter]
    fn args(&self, py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
        self.args.iter().map(|a| value_to_py(py, &a.0)).collect()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let args = self
            .args
            .iter()
            .map(|a| value_to_py(py, &a.0).and_then(|v| v.bind(py).repr().map(|r| r.to_string())))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(format!(
            "Constructor({:?}, [{}])",
            self.tag,
            args.join(", ")
        ))
    }
}

/// Convert a Python value to a model value: ``bool``, ``int``, ``str``,
/// ``None``, ``list``, ``dict`` with ``str`` keys, or ``Constructor``.
pub fn value_from_py(obj: &Bound<'_, PyAny>) -> PyResult<ModelValue> {
    if let Ok(c) = obj.cast::<PyConstructor>() {
        let c = c.get();
        return Ok(ModelValue::Constructor {
            tag: c.tag.clone(),
            args: c.args.iter().map(|a| a.0.clone()).collect(),
        });
    }
    if obj.is_none() {
        return Ok(ModelValue::Null);
    }
    if let Ok(b) = obj.cast::<pyo3::types::PyBool>() {
        return Ok(ModelValue::Bool(b.is_true()));
    }
    if obj.is_instance_of::<pyo3::types::PyInt>() {
        return Ok(ModelValue::Int(obj.extract::<i64>()?));
    }
    if let Ok(text) = obj.cast::<pyo3::types::PyString>() {
        return Ok(ModelValue::Str(text.to_str()?.to_owned()));
    }
    if let Ok(items) = obj.cast::<pyo3::types::PyList>() {
        return Ok(ModelValue::List(
            items
                .iter()
                .map(|i| value_from_py(&i))
                .collect::<PyResult<_>>()?,
        ));
    }
    if let Ok(entries) = obj.cast::<pyo3::types::PyDict>() {
        let mut map = rustc_hash::FxHashMap::default();
        for (k, v) in entries.iter() {
            map.insert(k.extract::<String>()?, value_from_py(&v)?);
        }
        return Ok(ModelValue::Map(map));
    }
    Err(pyo3::exceptions::PyTypeError::new_err(format!(
        "{} is not a model value; expected bool, int, str, None, list, dict, or Constructor",
        obj.repr()?
    )))
}

/// Convert a model value to Python, the inverse of [`value_from_py`].
pub fn value_to_py(py: Python<'_>, value: &ModelValue) -> PyResult<Py<PyAny>> {
    use pyo3::IntoPyObjectExt;
    match value {
        ModelValue::Str(s) => s.clone().into_py_any(py),
        ModelValue::Int(i) => i.into_py_any(py),
        ModelValue::Bool(b) => b.into_py_any(py),
        ModelValue::Null => Ok(py.None()),
        ModelValue::List(items) => {
            let converted = items
                .iter()
                .map(|i| value_to_py(py, i))
                .collect::<PyResult<Vec<_>>>()?;
            pyo3::types::PyList::new(py, converted)?.into_py_any(py)
        }
        ModelValue::Map(entries) => {
            let dict = pyo3::types::PyDict::new(py);
            let mut keys: Vec<&String> = entries.keys().collect();
            keys.sort();
            for key in keys {
                if let Some(v) = entries.get(key) {
                    dict.set_item(key, value_to_py(py, v)?)?;
                }
            }
            dict.into_py_any(py)
        }
        ModelValue::Constructor { tag, args } => PyConstructor {
            tag: tag.clone(),
            args: args.iter().cloned().map(HashableValue).collect(),
        }
        .into_py_any(py),
        other => Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "model value {other:?} has no Python form"
        ))),
    }
}

/// A Python operation interpretation as a model operation.
fn python_op(
    op: String,
    f: Py<PyAny>,
) -> impl Fn(&[ModelValue]) -> Result<ModelValue, gat::GatError> + Send + Sync + 'static {
    move |args: &[ModelValue]| {
        Python::attach(|py| {
            let converted = args
                .iter()
                .map(|a| value_to_py(py, a))
                .collect::<PyResult<Vec<_>>>()
                .and_then(|items| pyo3::types::PyTuple::new(py, items))
                .and_then(|tuple| f.call1(py, tuple))
                .and_then(|result| value_from_py(result.bind(py)));
            converted
                .map_err(|e| gat::GatError::ModelError(format!("operation '{op}' raised: {e}")))
        })
    }
}

/// A finite operation table as a model operation.
fn table_op(
    op: String,
    table: Vec<(Vec<ModelValue>, ModelValue)>,
) -> impl Fn(&[ModelValue]) -> Result<ModelValue, gat::GatError> + Send + Sync + 'static {
    move |args: &[ModelValue]| {
        table
            .iter()
            .find(|(key, _)| key.as_slice() == args)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| {
                gat::GatError::ModelError(format!(
                    "operation '{op}' has no table entry for {args:?}"
                ))
            })
    }
}

/// An operation's table in Python form: argument tuples paired with values.
type TableRows = Vec<(Py<pyo3::types::PyTuple>, Py<PyAny>)>;

/// A model (interpretation) of a theory in sets: a carrier per sort and an
/// interpretation per operation.
///
/// Parameters
/// ----------
/// theory : str
///     The name of the theory the model interprets.
/// carriers : Mapping[str, Sequence]
///     Each sort's carrier, as model values.
/// ops : Mapping[str, Callable | Mapping[tuple, value]]
///     Each operation's interpretation: a callable taking the arguments
///     positionally, or a finite table keyed by argument tuples (``()`` for
///     a constant).
///
/// Model values are ``bool``, ``int``, ``str``, ``None``, ``list``, ``dict``
/// with ``str`` keys, and ``Constructor``.
#[pyclass(name = "Model", module = "panproto._native")]
pub struct PyModel {
    pub(crate) inner: Model,
}

#[pymethods]
impl PyModel {
    #[new]
    #[pyo3(signature = (theory, carriers, ops=None))]
    fn new(
        theory: &str,
        carriers: &Bound<'_, PyAny>,
        ops: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let mut model = Model::new(theory);
        for item in carriers.call_method0("items")?.try_iter()? {
            let (sort, values): (String, Bound<'_, PyAny>) = item?.extract()?;
            let carrier = values
                .try_iter()?
                .map(|v| value_from_py(&v?))
                .collect::<PyResult<Vec<_>>>()?;
            model.add_sort(sort, carrier);
        }
        if let Some(ops) = ops {
            for item in ops.call_method0("items")?.try_iter()? {
                let (op, interp): (String, Bound<'_, PyAny>) = item?.extract()?;
                if interp.is_callable() {
                    model.add_op(op.clone(), python_op(op, interp.unbind()));
                } else {
                    let mut table = Vec::new();
                    for entry in interp.call_method0("items")?.try_iter()? {
                        let (key, value): (Bound<'_, pyo3::types::PyTuple>, Bound<'_, PyAny>) =
                            entry?.extract()?;
                        let args = key
                            .iter()
                            .map(|a| value_from_py(&a))
                            .collect::<PyResult<Vec<_>>>()?;
                        table.push((args, value_from_py(&value)?));
                    }
                    model.add_op(op.clone(), table_op(op, table));
                }
            }
        }
        Ok(Self { inner: model })
    }

    /// The name of the theory this model interprets.
    #[getter]
    fn theory_name(&self) -> &str {
        &self.inner.theory
    }

    /// The sort names that have carrier sets in this model.
    #[getter]
    fn sort_interp_keys(&self) -> Vec<String> {
        self.inner.sort_interp.keys().cloned().collect()
    }

    /// Every carrier, by sort.
    #[getter]
    fn carriers(
        &self,
        py: Python<'_>,
    ) -> PyResult<std::collections::BTreeMap<String, Vec<Py<PyAny>>>> {
        self.inner
            .sort_interp
            .iter()
            .map(|(sort, values)| {
                values
                    .iter()
                    .map(|v| value_to_py(py, v))
                    .collect::<PyResult<Vec<_>>>()
                    .map(|vs| (sort.clone(), vs))
            })
            .collect()
    }

    /// The carrier of ``sort``.
    ///
    /// Raises
    /// ------
    /// `KeyError`
    ///     When the model has no carrier for ``sort``.
    fn carrier(&self, py: Python<'_>, sort: &str) -> PyResult<Vec<Py<PyAny>>> {
        self.inner
            .sort_interp
            .get(sort)
            .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(sort.to_owned()))?
            .iter()
            .map(|v| value_to_py(py, v))
            .collect()
    }

    /// The operations this model interprets, sorted.
    #[getter]
    fn op_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.inner.op_interp.keys().cloned().collect();
        names.sort();
        names
    }

    /// Evaluate the operation ``op`` on ``args``.
    ///
    /// Raises
    /// ------
    /// `ModelError`
    ///     When the model does not interpret ``op`` or its interpretation
    ///     fails.
    fn eval(&self, py: Python<'_>, op: &str, args: Vec<Bound<'_, PyAny>>) -> PyResult<Py<PyAny>> {
        let values = args
            .into_iter()
            .map(|a| value_from_py(&a))
            .collect::<PyResult<Vec<_>>>()?;
        let result = self
            .inner
            .eval(op, &values)
            .map_err(|e| model_err(py, "model evaluation failed", &e))?;
        value_to_py(py, &result)
    }

    /// The table of ``op`` over the carriers of its input sorts, read from
    /// ``theory``'s declaration of ``op``, as ``(arguments, value)`` pairs in
    /// the order of the carriers. A list rather than a dict, since model
    /// values such as maps and lists are not hashable.
    ///
    /// Raises
    /// ------
    /// `ModelError`
    ///     When ``theory`` does not declare ``op``, a carrier is missing, or
    ///     an evaluation fails.
    fn table(&self, py: Python<'_>, op: &str, theory: &PyTheory) -> PyResult<TableRows> {
        let declared = theory.inner.find_op(op).ok_or_else(|| {
            model_err(
                py,
                "model table failed",
                &gat::GatError::OpNotFound(op.to_owned()),
            )
        })?;
        let carriers: Vec<&Vec<ModelValue>> = declared
            .inputs
            .iter()
            .map(|(_, sort, _)| {
                self.inner
                    .sort_interp
                    .get(sort.head().as_ref())
                    .ok_or_else(|| {
                        model_err(
                            py,
                            "model table failed",
                            &gat::GatError::ModelError(format!(
                                "sort interpretation for '{}' not found in model",
                                sort.head()
                            )),
                        )
                    })
            })
            .collect::<PyResult<_>>()?;
        let mut rows: TableRows = Vec::new();
        let mut indices = vec![0usize; carriers.len()];
        if carriers.iter().any(|c| c.is_empty()) {
            return Ok(rows);
        }
        loop {
            let args: Vec<ModelValue> = indices
                .iter()
                .zip(&carriers)
                .map(|(i, c)| c[*i].clone())
                .collect();
            let result = self
                .inner
                .eval(op, &args)
                .map_err(|e| model_err(py, "model table failed", &e))?;
            let key = pyo3::types::PyTuple::new(
                py,
                args.iter()
                    .map(|a| value_to_py(py, a))
                    .collect::<PyResult<Vec<_>>>()?,
            )?;
            rows.push((key.unbind(), value_to_py(py, &result)?));
            let mut position = carriers.len();
            loop {
                if position == 0 {
                    return Ok(rows);
                }
                position -= 1;
                indices[position] += 1;
                if indices[position] < carriers[position].len() {
                    break;
                }
                indices[position] = 0;
            }
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "Model(theory={:?}, sorts={}, ops={})",
            self.inner.theory,
            self.inner.sort_interp.len(),
            self.inner.op_interp.len()
        )
    }
}

/// One equation refuted by a model: the assignment that refutes it and the
/// values of its two sides.
#[pyclass(name = "EquationViolation", frozen, module = "panproto._native")]
pub struct PyEquationViolation {
    equation: String,
    assignment: Vec<(String, ModelValue)>,
    lhs_value: ModelValue,
    rhs_value: ModelValue,
}

#[pymethods]
impl PyEquationViolation {
    /// The refuted equation.
    #[getter]
    fn equation(&self) -> &str {
        &self.equation
    }

    /// The variable assignment that refutes it.
    #[getter]
    fn assignment(
        &self,
        py: Python<'_>,
    ) -> PyResult<std::collections::BTreeMap<String, Py<PyAny>>> {
        self.assignment
            .iter()
            .map(|(k, v)| value_to_py(py, v).map(|v| (k.clone(), v)))
            .collect()
    }

    /// The left-hand side's value.
    #[getter]
    fn lhs_value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        value_to_py(py, &self.lhs_value)
    }

    /// The right-hand side's value.
    #[getter]
    fn rhs_value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        value_to_py(py, &self.rhs_value)
    }

    fn __repr__(&self) -> String {
        format!(
            "EquationViolation({}, {:?} != {:?})",
            self.equation, self.lhs_value, self.rhs_value
        )
    }
}

/// One way a model's interpretation fails to be a total function from
/// its input carriers into its output carrier.
#[pyclass(name = "InterpretationDefect", frozen, module = "panproto._native")]
pub struct PyInterpretationDefect {
    inner: gat::InterpretationDefect,
}

#[pymethods]
impl PyInterpretationDefect {
    /// ``"missing_carrier"``, ``"missing_operation"``, ``"undefined"``
    /// (the interpretation raised on ``args``), or ``"outside_carrier"``
    /// (it returned ``value``, which the carrier of ``sort`` lacks).
    #[getter]
    const fn kind(&self) -> &'static str {
        match &self.inner {
            gat::InterpretationDefect::MissingCarrier { .. } => "missing_carrier",
            gat::InterpretationDefect::MissingOperation { .. } => "missing_operation",
            gat::InterpretationDefect::Undefined { .. } => "undefined",
            gat::InterpretationDefect::OutsideCarrier { .. } => "outside_carrier",
        }
    }

    /// The operation, or ``None`` for a missing carrier.
    #[getter]
    fn op(&self) -> Option<String> {
        match &self.inner {
            gat::InterpretationDefect::MissingCarrier { .. } => None,
            gat::InterpretationDefect::MissingOperation { op }
            | gat::InterpretationDefect::Undefined { op, .. }
            | gat::InterpretationDefect::OutsideCarrier { op, .. } => Some(op.to_string()),
        }
    }

    /// The sort whose carrier is missing, or which lacks the value
    /// returned; ``None`` otherwise.
    #[getter]
    fn sort(&self) -> Option<String> {
        match &self.inner {
            gat::InterpretationDefect::MissingCarrier { sort }
            | gat::InterpretationDefect::OutsideCarrier { sort, .. } => Some(sort.to_string()),
            gat::InterpretationDefect::MissingOperation { .. }
            | gat::InterpretationDefect::Undefined { .. } => None,
        }
    }

    /// The arguments the defect occurs at; empty for a missing carrier or
    /// operation.
    #[getter]
    fn args(&self, py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
        match &self.inner {
            gat::InterpretationDefect::Undefined { args, .. }
            | gat::InterpretationDefect::OutsideCarrier { args, .. } => {
                args.iter().map(|v| value_to_py(py, v)).collect()
            }
            gat::InterpretationDefect::MissingCarrier { .. }
            | gat::InterpretationDefect::MissingOperation { .. } => Ok(Vec::new()),
        }
    }

    /// The value returned outside the carrier, or ``None``.
    #[getter]
    fn value(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        match &self.inner {
            gat::InterpretationDefect::OutsideCarrier { value, .. } => {
                value_to_py(py, value).map(Some)
            }
            gat::InterpretationDefect::MissingCarrier { .. }
            | gat::InterpretationDefect::MissingOperation { .. }
            | gat::InterpretationDefect::Undefined { .. } => Ok(None),
        }
    }

    /// What the interpretation raised, or ``None``.
    #[getter]
    fn error(&self) -> Option<String> {
        match &self.inner {
            gat::InterpretationDefect::Undefined { error, .. } => Some(error.clone()),
            gat::InterpretationDefect::MissingCarrier { .. }
            | gat::InterpretationDefect::MissingOperation { .. }
            | gat::InterpretationDefect::OutsideCarrier { .. } => None,
        }
    }

    fn __repr__(&self) -> String {
        format!("InterpretationDefect({:?})", self.inner)
    }
}

/// What verifying a model against a theory established.
#[pyclass(name = "ModelVerification", frozen, module = "panproto._native")]
pub struct PyModelVerification {
    status: &'static str,
    interpretation: Vec<Py<PyInterpretationDefect>>,
    violations: Vec<Py<PyEquationViolation>>,
    incomplete: Option<String>,
}

#[pymethods]
impl PyModelVerification {
    /// ``"passed"``, ``"failed"``, or ``"incomplete"``.
    #[getter]
    const fn status(&self) -> &'static str {
        self.status
    }

    /// How the interpretation fails to be total into its carriers; when
    /// it is not empty, the equations were not checked.
    #[getter]
    fn interpretation(&self, py: Python<'_>) -> Vec<Py<PyInterpretationDefect>> {
        self.interpretation
            .iter()
            .map(|d| d.clone_ref(py))
            .collect()
    }

    /// The equations checked and refuted.
    #[getter]
    fn violations(&self, py: Python<'_>) -> Vec<Py<PyEquationViolation>> {
        self.violations.iter().map(|v| v.clone_ref(py)).collect()
    }

    /// Why the check did not complete, or ``None`` when it did.
    #[getter]
    fn incomplete(&self) -> Option<String> {
        self.incomplete.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "ModelVerification({}, interpretation={}, violations={})",
            self.status,
            self.interpretation.len(),
            self.violations.len()
        )
    }
}

/// Verify that a model is a model of a theory, reporting whether the
/// check completed.
///
/// The theory is typechecked first. Then the interpretation is checked:
/// every sort has a carrier, and every operation is interpreted, defined
/// on every tuple of its input carriers, and returns a value of its
/// output carrier; each failure is an ``InterpretationDefect`` in
/// ``interpretation``, the result is ``"failed"``, and the equations are
/// not checked. Otherwise every equation is checked over every assignment
/// of carrier elements to its variables. Each check enumerates at most
/// ``max_assignments`` tuples per operation or equation; a theory that
/// does not typecheck, or an operation or equation past the bound, makes
/// the result ``"incomplete"`` rather than passing.
#[pyfunction]
#[pyo3(signature = (model, theory, max_assignments=1_000_000))]
pub fn verify_model(
    py: Python<'_>,
    model: &PyModel,
    theory: &PyTheory,
    max_assignments: usize,
) -> PyResult<PyModelVerification> {
    let report = gat::verify_algebra(
        &model.inner,
        &theory.inner,
        &gat::CheckModelOptions { max_assignments },
    );
    let status = match report.status() {
        gat::VerificationStatus::Passed => "passed",
        gat::VerificationStatus::Failed => "failed",
        gat::VerificationStatus::Incomplete => "incomplete",
    };
    let violations = report
        .violations
        .into_iter()
        .map(|v| {
            let mut assignment: Vec<(String, ModelValue)> = v
                .assignment
                .into_iter()
                .map(|(k, val)| (k.to_string(), val))
                .collect();
            assignment.sort_by(|a, b| a.0.cmp(&b.0));
            Py::new(
                py,
                PyEquationViolation {
                    equation: v.equation.to_string(),
                    assignment,
                    lhs_value: v.lhs_value,
                    rhs_value: v.rhs_value,
                },
            )
        })
        .collect::<PyResult<Vec<_>>>()?;
    let interpretation = report
        .interpretation
        .into_iter()
        .map(|inner| Py::new(py, PyInterpretationDefect { inner }))
        .collect::<PyResult<Vec<_>>>()?;
    Ok(PyModelVerification {
        status,
        interpretation,
        violations,
        incomplete: report.incomplete.map(|i| i.to_string()),
    })
}

/// Map a `panproto-theory-dsl` error to a Python exception.
fn dsl_err(e: &panproto_core::theory_dsl::TheoryDslError) -> PyErr {
    crate::error::GatError::new_err(format!("theory DSL error: {e}"))
}

/// Compile a parsed DSL document into a single `Theory`, or raise.
///
/// Accepted body variants are `Theory`, `Class`, and `Inductive` —
/// the three that collapse to a single `panproto_gat::Theory`. Other
/// body variants describe morphisms, protocol bundles, or composition
/// graphs that cannot be returned as one `Theory`; they raise an error
/// pointing the caller at the DSL crate (or `Protocol.from_theories`)
/// for the multi-output cases.
fn compile_dsl_to_theory(doc: TheoryDocument) -> PyResult<PyTheory> {
    let theory = match doc.body {
        TheoryBody::Theory(spec) => {
            let resolver = panproto_core::theory_dsl::builtin_resolver();
            compile_theory_with_resolver(&spec, &resolver).map_err(|e| dsl_err(&e))?
        }
        TheoryBody::Class(spec) => compile_class(&spec).map_err(|e| dsl_err(&e))?,
        TheoryBody::Inductive(spec) => compile_inductive(&spec).map_err(|e| dsl_err(&e))?,
        TheoryBody::Morphism(_)
        | TheoryBody::Composition(_)
        | TheoryBody::Protocol(_)
        | TheoryBody::Bundle(_)
        | TheoryBody::Instance(_) => {
            return Err(crate::error::GatError::new_err(
                "DSL document does not produce a single Theory; \
                 only `theory`, `class`, and `inductive` bodies are \
                 supported by Theory.from_*. Use the panproto-theory-dsl \
                 crate directly for morphism / composition / protocol / \
                 bundle / instance documents.",
            ));
        }
    };
    Ok(PyTheory {
        inner: Arc::new(theory),
    })
}

// ---------------------------------------------------------------------------
// PyTheoryBuilder — fluent builder for incremental theory construction
// ---------------------------------------------------------------------------

/// Fluent builder for ``Theory`` values.
///
/// Mirrors :class:`SchemaBuilder` and :class:`MigrationBuilder`. Each
/// chainable method appends one element (sort, operation, equation) to
/// the in-progress theory; :meth:`build` produces the immutable
/// ``Theory`` ready to feed into :func:`colimit_theories`,
/// :func:`free_model`, the migration engine, etc.
///
/// Existing ``create_theory(dict)`` callers keep working unchanged;
/// this is purely an additional surface for theories that are easier
/// to read as a sequence of declarations than as one nested literal.
#[pyclass(name = "TheoryBuilder", module = "panproto._native")]
pub struct PyTheoryBuilder {
    name: String,
    sorts: Vec<Sort>,
    ops: Vec<Operation>,
    eqs: Vec<Equation>,
    directed_eqs: Vec<DirectedEquation>,
}

#[pymethods]
impl PyTheoryBuilder {
    /// Start a new builder for a theory of the given ``name``.
    #[new]
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            sorts: Vec::new(),
            ops: Vec::new(),
            eqs: Vec::new(),
            directed_eqs: Vec::new(),
        }
    }

    /// Append a simple sort.
    fn sort<'py>(slf: Bound<'py, Self>, name: &str) -> Bound<'py, Self> {
        slf.borrow_mut().sorts.push(Sort::simple(name));
        slf
    }

    /// Append an operation.
    ///
    /// Parameters
    /// ----------
    /// `name` : str
    ///     Operation name.
    /// `inputs` : Sequence[str]
    ///     Input sort names. Each ``"S"`` becomes a ``SortExpr::Name(S)``;
    ///     pass ``"Tm(arrow(a, b))"`` to denote a dependent input sort,
    ///     parsed by the panproto-theory-dsl term parser.
    /// `output` : str
    ///     Output sort, in the same surface form as ``inputs``.
    /// `input_names` : Sequence[str], optional
    ///     Parameter names paired with ``inputs``. Defaults to
    ///     ``["x0", "x1", ...]`` when omitted; useful when the caller
    ///     wants stable variable names for axioms that reference them.
    #[pyo3(signature = (name, inputs, output, input_names=None))]
    #[allow(clippy::needless_pass_by_value)] // pyo3 #[pymethods] take owned arguments here.
    fn op<'py>(
        slf: Bound<'py, Self>,
        name: &str,
        inputs: Vec<String>,
        output: &str,
        input_names: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, Self>> {
        let names =
            input_names.unwrap_or_else(|| (0..inputs.len()).map(|i| format!("x{i}")).collect());
        if names.len() != inputs.len() {
            return Err(crate::error::GatError::new_err(format!(
                "TheoryBuilder.op({name:?}): input_names has {} entries but inputs has {}",
                names.len(),
                inputs.len()
            )));
        }
        let inputs_se = inputs
            .iter()
            .zip(names.iter())
            .map(|(sort_src, var)| Ok((Arc::from(var.as_str()), sort_str_to_sort_expr(sort_src)?)))
            .collect::<PyResult<Vec<(Arc<str>, SortExpr)>>>()?;
        let out = sort_str_to_sort_expr(output)?;
        slf.borrow_mut()
            .ops
            .push(Operation::new(name, inputs_se, out));
        Ok(slf)
    }

    /// Append an equational axiom.
    ///
    /// ``lhs`` and ``rhs`` are parsed as terms by the panproto-theory-dsl
    /// term parser, so ``"transpose(p, 0)"`` and ``"p"`` work directly.
    fn eq<'py>(
        slf: Bound<'py, Self>,
        name: &str,
        lhs: &str,
        rhs: &str,
    ) -> PyResult<Bound<'py, Self>> {
        let lhs_t = parse_term(lhs).map_err(|e| {
            crate::error::GatError::new_err(format!(
                "TheoryBuilder.eq({name:?}): lhs parse error: {e}"
            ))
        })?;
        let rhs_t = parse_term(rhs).map_err(|e| {
            crate::error::GatError::new_err(format!(
                "TheoryBuilder.eq({name:?}): rhs parse error: {e}"
            ))
        })?;
        slf.borrow_mut().eqs.push(Equation::new(name, lhs_t, rhs_t));
        Ok(slf)
    }

    /// Append a directed equation (a rewrite rule ``lhs -> rhs``).
    ///
    /// ``lhs`` and ``rhs`` are terms in the theory-DSL term syntax;
    /// ``impl_expr`` is the rule's value-level implementation in the
    /// panproto expression language.
    fn directed_eq<'py>(
        slf: Bound<'py, Self>,
        name: &str,
        lhs: &str,
        rhs: &str,
        impl_expr: &str,
    ) -> PyResult<Bound<'py, Self>> {
        let lhs_t =
            crate::hom::parse_gat_term(lhs, &format!("TheoryBuilder.directed_eq({name:?}) lhs"))?;
        let rhs_t =
            crate::hom::parse_gat_term(rhs, &format!("TheoryBuilder.directed_eq({name:?}) rhs"))?;
        let tokens = panproto_core::expr_parser::tokenize(impl_expr).map_err(|e| {
            crate::error::GatError::new_err(format!(
                "TheoryBuilder.directed_eq({name:?}): impl_expr tokenization failed: {e}"
            ))
        })?;
        let implementation = panproto_core::expr_parser::parse(&tokens).map_err(|e| {
            crate::error::GatError::new_err(format!(
                "TheoryBuilder.directed_eq({name:?}): impl_expr parse failed: {e:?}"
            ))
        })?;
        slf.borrow_mut().directed_eqs.push(DirectedEquation::new(
            name,
            lhs_t,
            rhs_t,
            implementation,
        ));
        Ok(slf)
    }

    /// Finalize and return the constructed ``Theory``.
    fn build(&self) -> PyTheory {
        PyTheory {
            inner: Arc::new(Theory::full(
                self.name.as_str(),
                Vec::new(),
                self.sorts.clone(),
                self.ops.clone(),
                self.eqs.clone(),
                self.directed_eqs.clone(),
                Vec::new(),
            )),
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "TheoryBuilder({:?}, sorts={}, ops={}, eqs={}, directed_eqs={})",
            self.name,
            self.sorts.len(),
            self.ops.len(),
            self.eqs.len(),
            self.directed_eqs.len()
        )
    }
}

/// Parse a sort surface form (``"S"`` or ``"S(t1, t2)"``) into a
/// [`SortExpr`].
///
/// Bare identifiers produce [`SortExpr::Name`]; applied identifiers
/// produce [`SortExpr::App`] with [`Term`]-valued arguments. Reuses
/// the same term parser as the JSON / YAML / Nickel surface so the
/// fluent builder accepts the dependent-sort syntax (``"Tm(arrow(a,
/// b))"``) on the same footing as the macro and DSL paths.
fn sort_str_to_sort_expr(s: &str) -> PyResult<SortExpr> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(crate::error::GatError::new_err("empty sort expression"));
    }
    let term = parse_term(trimmed).map_err(|e| {
        crate::error::GatError::new_err(format!("sort expression {s:?} parse error: {e}"))
    })?;
    match term {
        panproto_core::gat::Term::Var(name) => Ok(SortExpr::Name(name)),
        panproto_core::gat::Term::App { op, args } => Ok(SortExpr::app(op, args)),
        other => Err(crate::error::GatError::new_err(format!(
            "sort expression {s:?} produced unsupported term shape: {other:?}"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Module-level functions
// ---------------------------------------------------------------------------

/// Create a theory from a dict specification.
#[pyfunction]
pub fn create_theory(spec: &Bound<'_, PyAny>) -> PyResult<PyTheory> {
    let theory: Theory = convert::from_python(spec)?;
    Ok(PyTheory {
        inner: Arc::new(theory),
    })
}

/// Compute the colimit (pushout) of two theories over a shared sub-theory.
///
/// Parameters
/// ----------
/// t1 : Theory
///     First theory.
/// t2 : Theory
///     Second theory.
/// shared : Theory
///     Shared sub-theory (the pushout apex).
#[pyfunction]
pub fn colimit_theories(t1: &PyTheory, t2: &PyTheory, shared: &PyTheory) -> PyResult<PyTheory> {
    let result = gat::colimit_by_name(&t1.inner, &t2.inner, &shared.inner)
        .map_err(|e| crate::error::GatError::new_err(format!("colimit failed: {e}")))?;
    Ok(PyTheory {
        inner: Arc::new(result),
    })
}

/// A morphism given as a ``TheoryMorphism`` or as its serde dict.
fn extract_morphism(morphism: &Bound<'_, PyAny>) -> PyResult<TheoryMorphism> {
    if let Ok(m) = morphism.extract::<PyTheoryMorphism>() {
        return Ok(m.inner);
    }
    convert::from_python(morphism)
}

fn morphism_err(py: Python<'_>, context: &str, e: &gat::GatError) -> PyErr {
    crate::error::gat_err(py, &py.get_type::<MorphismError>(), context, e)
}

fn model_err(py: Python<'_>, context: &str, e: &gat::GatError) -> PyErr {
    crate::error::gat_err(py, &py.get_type::<ModelError>(), context, e)
}

/// Check that a theory morphism is well-defined.
///
/// Parameters
/// ----------
/// morphism : `TheoryMorphism` or dict
///     The morphism, or its serde dict with ``name``, ``domain``,
///     ``codomain``, ``sort_map``, ``op_map``.
/// domain : Theory
///     The domain (source) theory.
/// codomain : Theory
///     The codomain (target) theory.
/// budget : int
///     How many distinct terms the decision of each equation image may add
///     to those of the image (see `decide_equation`); by default
///     ``EQUATION_DECISION_BUDGET``.
///
/// Raises
/// ------
/// `MorphismError`
///     Naming the first violation: ``kind`` is the failure and ``detail``
///     its fields. An equation image the codomain does not entail is
///     ``"equation_not_preserved"``; one whose entailment the bounded
///     decision leaves open is ``"equation_preservation_unknown"``, so the
///     call returns only when every equation is shown preserved.
#[pyfunction]
#[pyo3(signature = (morphism, domain, codomain, budget=gat::EQUATION_DECISION_BUDGET))]
pub fn check_morphism(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    domain: &PyTheory,
    codomain: &PyTheory,
    budget: usize,
) -> PyResult<()> {
    let morph = extract_morphism(morphism)?;
    gat::check_morphism_within(&morph, &domain.inner, &codomain.inner, budget)
        .map_err(|e| morphism_err(py, "morphism check failed", &e))
}

/// Decide whether a theory entails an equation, its variables
/// universally quantified, by a search bounded in memory and time.
///
/// Parameters
/// ----------
/// theory : Theory
///     The theory whose equations and directed equations are the laws.
/// lhs : str
///     The left side, in the theory-DSL term syntax.
/// rhs : str
///     The right side, in the theory-DSL term syntax.
/// budget : int
///     How many distinct terms the search may add to those of the two
///     sides; by default ``EQUATION_DECISION_BUDGET``.
///
/// Returns
/// -------
/// str
///     ``"derivable"`` when the laws derive the equation;
///     ``"not_derivable"`` when the search shows the theory does not
///     entail it (it saturated without joining the sides, or found a
///     finite model of the theory, every carrier of at most 3 elements,
///     in which they differ); ``"unknown"`` when it cannot
///     tell within the budget, which says nothing about whether the
///     equation holds.
///
/// Raises
/// ------
/// `GatError`
///     When a side does not parse.
#[pyfunction]
#[pyo3(signature = (theory, lhs, rhs, budget=gat::EQUATION_DECISION_BUDGET))]
pub fn decide_equation(
    theory: &PyTheory,
    lhs: &str,
    rhs: &str,
    budget: usize,
) -> PyResult<&'static str> {
    let lhs = crate::hom::parse_gat_term(lhs, "decide_equation lhs")?;
    let rhs = crate::hom::parse_gat_term(rhs, "decide_equation rhs")?;
    Ok(
        match gat::decide_equation(&lhs, &rhs, &theory.inner, budget) {
            gat::Derivability::Derivable => "derivable",
            gat::Derivability::NotDerivable => "not_derivable",
            gat::Derivability::Unknown => "unknown",
        },
    )
}

/// A witness that two terms are equal, with how the equality was
/// established.
///
/// ``kind`` is ``"reflexivity"``, ``"axiom"`` (``axiom`` names it),
/// ``"symmetry"``, ``"transitivity"``, ``"congruence"`` (``op`` names the
/// operation), or ``"runtime_checked"`` (``description`` says what was
/// trusted). ``premises`` are the witnesses it is built from.
#[pyclass(
    skip_from_py_object,
    name = "EqWitness",
    frozen,
    module = "panproto._native"
)]
#[derive(Clone)]
pub struct PyEqWitness {
    inner: EqWitness,
}

#[pymethods]
impl PyEqWitness {
    /// The left-hand side.
    #[getter]
    fn lhs(&self) -> String {
        self.inner.lhs.to_string()
    }

    /// The right-hand side.
    #[getter]
    fn rhs(&self) -> String {
        self.inner.rhs.to_string()
    }

    /// How the equality was established.
    #[getter]
    const fn kind(&self) -> &'static str {
        match &self.inner.justification {
            WitnessJustification::Reflexivity => "reflexivity",
            WitnessJustification::Axiom(_) => "axiom",
            WitnessJustification::Symmetry(_) => "symmetry",
            WitnessJustification::Transitivity(_, _) => "transitivity",
            WitnessJustification::Congruence { .. } => "congruence",
            WitnessJustification::RuntimeChecked { .. } => "runtime_checked",
        }
    }

    /// The axiom, for an ``axiom`` witness.
    #[getter]
    fn axiom(&self) -> Option<String> {
        match &self.inner.justification {
            WitnessJustification::Axiom(name) => Some(name.to_string()),
            _ => None,
        }
    }

    /// The operation, for a ``congruence`` witness.
    #[getter]
    fn op(&self) -> Option<String> {
        match &self.inner.justification {
            WitnessJustification::Congruence { op, .. } => Some(op.to_string()),
            _ => None,
        }
    }

    /// What was trusted, for a ``runtime_checked`` witness.
    #[getter]
    fn description(&self) -> Option<String> {
        match &self.inner.justification {
            WitnessJustification::RuntimeChecked { description } => Some(description.clone()),
            _ => None,
        }
    }

    /// The witnesses this one is built from.
    #[getter]
    fn premises(&self) -> Vec<Self> {
        match &self.inner.justification {
            WitnessJustification::Reflexivity
            | WitnessJustification::Axiom(_)
            | WitnessJustification::RuntimeChecked { .. } => Vec::new(),
            WitnessJustification::Symmetry(w) => vec![Self {
                inner: (**w).clone(),
            }],
            WitnessJustification::Transitivity(a, b) => vec![
                Self {
                    inner: (**a).clone(),
                },
                Self {
                    inner: (**b).clone(),
                },
            ],
            WitnessJustification::Congruence { arg_witnesses, .. } => arg_witnesses
                .iter()
                .map(|w| Self { inner: w.clone() })
                .collect(),
        }
    }

    /// Whether no step of the witness is trusted rather than derived.
    #[getter]
    fn is_certified(&self) -> bool {
        fn certified(w: &EqWitness) -> bool {
            match &w.justification {
                WitnessJustification::Reflexivity | WitnessJustification::Axiom(_) => true,
                WitnessJustification::RuntimeChecked { .. } => false,
                WitnessJustification::Symmetry(inner) => certified(inner),
                WitnessJustification::Transitivity(a, b) => certified(a) && certified(b),
                WitnessJustification::Congruence { arg_witnesses, .. } => {
                    arg_witnesses.iter().all(certified)
                }
            }
        }
        certified(&self.inner)
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        convert::to_python(py, &self.inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "EqWitness({} = {}, {})",
            self.inner.lhs,
            self.inner.rhs,
            self.kind()
        )
    }
}

/// Check a theory morphism and witness the preservation of each domain
/// equation.
///
/// Returns
/// -------
/// list[`EqWitness`]
///     One witness per domain equation, in declaration order.
///
/// Raises
/// ------
/// `MorphismError`
///     As :func:`check_morphism`; no witnesses are produced then.
#[pyfunction]
pub fn check_morphism_with_witnesses(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    domain: &PyTheory,
    codomain: &PyTheory,
) -> PyResult<Vec<PyEqWitness>> {
    let morph = extract_morphism(morphism)?;
    gat::check_morphism_with_witnesses(&morph, &domain.inner, &codomain.inner)
        .map(|ws| ws.into_iter().map(|inner| PyEqWitness { inner }).collect())
        .map_err(|e| morphism_err(py, "morphism check failed", &e))
}

// ---------------------------------------------------------------------------
// Rewriting
// ---------------------------------------------------------------------------

/// Normalize a term by a theory's directed equations.
///
/// Returns
/// -------
/// tuple[str, bool]
///     The normal form reached and whether the step budget ran out first,
///     in which case it is not a normal form.
#[pyfunction]
#[pyo3(signature = (theory, term, max_steps=512))]
pub fn normalize_term(theory: &PyTheory, term: &str, max_steps: usize) -> PyResult<(String, bool)> {
    let parsed = crate::hom::parse_gat_term(term, "normalize_term")?;
    let (nf, exhausted) =
        gat::normalize_with_status(&parsed, &theory.inner.directed_eqs, max_steps);
    Ok((nf.to_string(), exhausted))
}

/// Normalize a term and witness that it equals its normal form.
#[pyfunction]
#[pyo3(signature = (theory, term, max_steps=512))]
pub fn normalize_with_witness(
    theory: &PyTheory,
    term: &str,
    max_steps: usize,
) -> PyResult<(String, PyEqWitness)> {
    let parsed = crate::hom::parse_gat_term(term, "normalize_with_witness")?;
    let (nf, witness) = gat::normalize_with_witness(&parsed, &theory.inner.directed_eqs, max_steps);
    Ok((nf.to_string(), PyEqWitness { inner: witness }))
}

/// A critical pair between two directed equations.
#[pyclass(
    skip_from_py_object,
    name = "CriticalPair",
    frozen,
    module = "panproto._native"
)]
#[derive(Clone)]
pub struct PyCriticalPair {
    inner: CriticalPair,
}

#[pymethods]
impl PyCriticalPair {
    /// The outer rule.
    #[getter]
    fn rule_a(&self) -> String {
        self.inner.rule_a.to_string()
    }

    /// The inner rule.
    #[getter]
    fn rule_b(&self) -> String {
        self.inner.rule_b.to_string()
    }

    /// The reduct by the outer rule.
    #[getter]
    fn left(&self) -> String {
        self.inner.left.to_string()
    }

    /// The reduct by the inner rule.
    #[getter]
    fn right(&self) -> String {
        self.inner.right.to_string()
    }

    /// Whether both reducts normalize to one term within the budget.
    #[getter]
    const fn joins(&self) -> bool {
        self.inner.joins
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let value = serde_json::json!({
            "rule_a": self.rule_a(),
            "rule_b": self.rule_b(),
            "left": self.left(),
            "right": self.right(),
            "joins": self.inner.joins,
        });
        convert::to_python(py, &value)
    }

    fn __repr__(&self) -> String {
        format!(
            "CriticalPair({}, {}, joins={})",
            self.inner.rule_a, self.inner.rule_b, self.inner.joins
        )
    }
}

/// A rule whose left side is not greater than its right side in the
/// lexicographic path order.
#[pyclass(
    skip_from_py_object,
    name = "RuleViolation",
    frozen,
    module = "panproto._native"
)]
#[derive(Clone)]
pub struct PyRuleViolation {
    inner: RuleViolation,
}

#[pymethods]
impl PyRuleViolation {
    /// The rule.
    #[getter]
    fn rule(&self) -> String {
        self.inner.rule.to_string()
    }

    /// Why the comparison failed.
    #[getter]
    fn reason(&self) -> String {
        self.inner.reason.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "RuleViolation({}, {:?})",
            self.inner.rule, self.inner.reason
        )
    }
}

fn rewriting_err(e: &gat::GatError) -> PyErr {
    crate::error::GatError::new_err(format!("rewrite system check failed: {e}"))
}

/// Every critical pair of a theory's directed equations (Knuth-Bendix),
/// with whether each joins.
#[pyfunction]
#[pyo3(signature = (theory, normalize_depth=256))]
pub fn check_local_confluence(
    theory: &PyTheory,
    normalize_depth: usize,
) -> PyResult<Vec<PyCriticalPair>> {
    let report = gat::check_local_confluence(&theory.inner, normalize_depth)
        .map_err(|e| rewriting_err(&e))?;
    Ok(report
        .critical_pairs
        .into_iter()
        .map(|inner| PyCriticalPair { inner })
        .collect())
}

/// The directed equations that do not decrease in the lexicographic path
/// order given by ``precedence`` (operation names, ascending).
#[pyfunction]
pub fn check_termination_via_lpo(
    theory: &PyTheory,
    precedence: Vec<String>,
) -> PyResult<Vec<PyRuleViolation>> {
    let prec = gat::OpPrecedence::new(precedence);
    let report =
        gat::check_termination_via_lpo(&theory.inner, &prec).map_err(|e| rewriting_err(&e))?;
    Ok(report
        .violations
        .into_iter()
        .map(|inner| PyRuleViolation { inner })
        .collect())
}

/// Local confluence and LPO termination of a theory's rewrite system.
#[pyclass(name = "RewriteSystemReport", frozen, module = "panproto._native")]
pub struct PyRewriteSystemReport {
    inner: RewriteSystemReport,
}

#[pymethods]
impl PyRewriteSystemReport {
    /// Every critical pair found.
    #[getter]
    fn critical_pairs(&self) -> Vec<PyCriticalPair> {
        self.inner
            .confluence
            .critical_pairs
            .iter()
            .map(|p| PyCriticalPair { inner: p.clone() })
            .collect()
    }

    /// Every rule that fails the LPO comparison.
    #[getter]
    fn termination_violations(&self) -> Vec<PyRuleViolation> {
        self.inner
            .termination
            .violations
            .iter()
            .map(|v| PyRuleViolation { inner: v.clone() })
            .collect()
    }

    /// Whether every critical pair joins.
    #[getter]
    fn is_locally_confluent(&self) -> bool {
        self.inner.confluence.is_locally_confluent()
    }

    /// Whether every rule decreases in the LPO.
    #[getter]
    const fn is_lpo_terminating(&self) -> bool {
        self.inner.termination.is_lpo_terminating()
    }

    /// Whether the system is locally confluent and LPO terminating.
    #[getter]
    fn is_sound(&self) -> bool {
        self.inner.is_sound()
    }

    /// One description per non-joining pair and per LPO violation.
    #[getter]
    fn warnings(&self) -> Vec<String> {
        self.inner.warnings()
    }

    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let value = serde_json::json!({
            "critical_pairs": self.inner.confluence.critical_pairs.iter().map(|p| serde_json::json!({
                "rule_a": p.rule_a.to_string(),
                "rule_b": p.rule_b.to_string(),
                "left": p.left.to_string(),
                "right": p.right.to_string(),
                "joins": p.joins,
            })).collect::<Vec<_>>(),
            "termination_violations": self.inner.termination.violations.iter().map(|v| serde_json::json!({
                "rule": v.rule.to_string(),
                "reason": v.reason,
            })).collect::<Vec<_>>(),
            "is_sound": self.inner.is_sound(),
        });
        convert::to_python(py, &value)
    }

    fn __repr__(&self) -> String {
        format!("RewriteSystemReport(sound={})", self.inner.is_sound())
    }
}

/// Check a theory's directed equations for local confluence and LPO
/// termination, with the operation declaration order as the precedence.
#[pyfunction]
pub fn validate_rewrite_system(theory: &PyTheory) -> PyResult<PyRewriteSystemReport> {
    gat::validate_rewrite_system(&theory.inner)
        .map(|inner| PyRewriteSystemReport { inner })
        .map_err(|e| rewriting_err(&e))
}

/// Migrate a model along a theory morphism.
///
/// Without ``domain``, the morphism must rename every operation; with
/// ``domain`` (the morphism's domain theory) this is :func:`reduct_model`,
/// which also evaluates derived-term assignments.
///
/// Raises
/// ------
/// `ModelError`
///     With ``kind == "derived_term_needs_domain"`` when the morphism sends
///     an operation to a derived term and ``domain`` is not given, or when
///     the model lacks a carrier or interpretation.
#[pyfunction]
#[pyo3(signature = (morphism, model, domain=None))]
pub fn migrate_model(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    model: &PyModel,
    domain: Option<&PyTheory>,
) -> PyResult<PyModel> {
    let morph = extract_morphism(morphism)?;
    let migrated = domain
        .map_or_else(
            || gat::migrate_model(&morph, &model.inner),
            |theory| gat::reduct_model(&morph, &theory.inner, &model.inner),
        )
        .map_err(|e| model_err(py, "model migration failed", &e))?;
    Ok(PyModel { inner: migrated })
}

/// The reduct of a model of the morphism's codomain along the morphism.
///
/// Each domain sort is interpreted by the carrier of its image, and each
/// domain operation by its image's interpretation, a derived term being
/// evaluated with the operation's parameters (read from ``domain``) bound to
/// the arguments.
///
/// Raises
/// ------
/// `ModelError`
///     When the morphism is not total on ``domain`` or the model lacks a
///     carrier or interpretation.
#[pyfunction]
pub fn reduct_model(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    domain: &PyTheory,
    model: &PyModel,
) -> PyResult<PyModel> {
    let morph = extract_morphism(morphism)?;
    gat::reduct_model(&morph, &domain.inner, &model.inner)
        .map(|inner| PyModel { inner })
        .map_err(|e| model_err(py, "model reduct failed", &e))
}

/// The unit of a free extension in Python form: per domain sort, each
/// element paired with its image.
type UnitPairs = std::collections::BTreeMap<String, Vec<(Py<PyAny>, Py<PyAny>)>>;

/// The free extension of a model along a theory morphism, and its unit.
#[pyclass(name = "SigmaResult", frozen, module = "panproto._native")]
pub struct PySigmaResult {
    model: Py<PyModel>,
    unit: std::collections::BTreeMap<String, Vec<(ModelValue, ModelValue)>>,
}

#[pymethods]
impl PySigmaResult {
    /// The free extension, a model of the morphism's codomain.
    #[getter]
    fn model(&self, py: Python<'_>) -> Py<PyModel> {
        self.model.clone_ref(py)
    }

    /// The unit: for each domain sort, each element of the given model
    /// paired with its image in the free extension.
    #[getter]
    fn unit(&self, py: Python<'_>) -> PyResult<UnitPairs> {
        self.unit
            .iter()
            .map(|(sort, pairs)| {
                pairs
                    .iter()
                    .map(|(a, b)| Ok((value_to_py(py, a)?, value_to_py(py, b)?)))
                    .collect::<PyResult<Vec<_>>>()
                    .map(|ps| (sort.clone(), ps))
            })
            .collect()
    }

    fn __repr__(&self, py: Python<'_>) -> String {
        format!("SigmaResult({})", self.model.borrow(py).__repr__())
    }
}

/// The free extension (left adjoint of the reduct) of a model of
/// ``domain`` along ``morphism : domain -> codomain``.
///
/// Elements are ``Constructor`` values: ``Constructor("η[s]", [m])`` for the
/// generator of ``m`` at domain sort ``s``, and ``Constructor(op, args)``
/// for an application. The construction saturates until a fixed point, and
/// refuses rather than truncates.
///
/// Directed equations are refused, in either theory: the construction does
/// not apply rewrite rules, so its result could violate them. State such a
/// rule as an undirected equation instead.
///
/// Raises
/// ------
/// `ModelError`
///     With ``kind == "model_budget_exhausted"`` when saturation does not
///     close within the budget (the free extension may be infinite), or
///     ``"model_construction_unsupported"`` naming a sort with parameters,
///     an equation that is not first order, or a directed equation.
#[pyfunction]
#[pyo3(signature = (morphism, domain, codomain, model, max_elements=10_000, max_assignments=1_000_000))]
pub fn sigma_model(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    domain: &PyTheory,
    codomain: &PyTheory,
    model: &PyModel,
    max_elements: usize,
    max_assignments: usize,
) -> PyResult<PySigmaResult> {
    let morph = extract_morphism(morphism)?;
    let budget = gat::ModelBudget {
        max_elements,
        max_assignments,
    };
    let result = gat::sigma_model(
        &morph,
        &domain.inner,
        &codomain.inner,
        &model.inner,
        &budget,
    )
    .map_err(|e| model_err(py, "free extension failed", &e))?;
    Ok(PySigmaResult {
        model: Py::new(
            py,
            PyModel {
                inner: result.model,
            },
        )?,
        unit: result.unit,
    })
}

/// The right Kan extension (right adjoint of the reduct) of a model of
/// ``domain`` along ``morphism : domain -> codomain``, defined when every
/// operation of both theories is unary.
///
/// An element at codomain sort ``t`` is a ``dict`` from ``"s|path"`` (a
/// domain sort and a path from ``t`` written over ``x``) to an element of
/// the given model.
///
/// Directed equations are refused, in either theory, as for ``sigma_model``.
///
/// Raises
/// ------
/// `ModelError`
///     With ``kind == "model_construction_unsupported"`` naming an operation
///     that is not unary, an equation that is not between paths, or a
///     directed equation, or ``"model_budget_exhausted"``.
#[pyfunction]
#[pyo3(signature = (morphism, domain, codomain, model, max_elements=10_000, max_assignments=1_000_000))]
pub fn pi_model(
    py: Python<'_>,
    morphism: &Bound<'_, PyAny>,
    domain: &PyTheory,
    codomain: &PyTheory,
    model: &PyModel,
    max_elements: usize,
    max_assignments: usize,
) -> PyResult<PyModel> {
    let morph = extract_morphism(morphism)?;
    let budget = gat::ModelBudget {
        max_elements,
        max_assignments,
    };
    gat::pi_model(
        &morph,
        &domain.inner,
        &codomain.inner,
        &model.inner,
        &budget,
    )
    .map(|inner| PyModel { inner })
    .map_err(|e| model_err(py, "right Kan extension failed", &e))
}

/// Construct the free (initial) model of a theory.
///
/// Parameters
/// ----------
/// theory : Theory
///     The theory to construct the free model for.
/// `max_depth` : int
///     Maximum depth of term generation. Default 3.
/// `max_terms_per_sort` : int
///     Safety bound on terms per sort. Default 1000.
#[pyfunction]
#[pyo3(signature = (theory, max_depth=3, max_terms_per_sort=1000))]
pub fn free_model(
    theory: &PyTheory,
    max_depth: usize,
    max_terms_per_sort: usize,
) -> PyResult<PyModel> {
    let config = FreeModelConfig {
        max_depth,
        max_terms_per_sort,
    };
    let result = gat::free_model(&theory.inner, &config)
        .map_err(|e| crate::error::GatError::new_err(format!("free model failed: {e}")))?;
    Ok(PyModel {
        inner: result.model,
    })
}

/// Check a model against its theory, returning equation violations.
///
/// Returns
/// -------
/// list[str]
///     Equation violation descriptions. Empty if the model satisfies
///     all equations.
#[pyfunction]
pub fn check_model(model: &PyModel, theory: &PyTheory) -> PyResult<Vec<String>> {
    let violations = gat::check_model(&model.inner, &theory.inner)
        .map_err(|e| crate::error::GatError::new_err(format!("model check failed: {e}")))?;
    Ok(violations.into_iter().map(|v| format!("{v:?}")).collect())
}

/// Typecheck a theory, raising :exc:`GatError` on the first problem.
///
/// Complements :func:`create_theory`, which only deserialises the spec
/// and so accepts a theory whose declarations do not hang together. The
/// checks are:
///
/// - every closed sort's constructor list names ops that exist, whose
///   output head is that sort, and no op outside the list produces it;
/// - every operation's implicit parameters are inferrable, i.e. each
///   name occurs in an explicit input sort or the output sort;
/// - every equation typechecks, with both sides at the same sort.
///
/// Parameters
/// ----------
/// theory : Theory
///     The theory to check.
///
/// Raises
/// ------
/// GatError
///     On the first problem found. The message names the offending
///     sort, operation or equation.
///
/// Examples
/// --------
/// A sort closed against a constructor the theory never declares
/// deserialises fine and fails here:
///
/// >>> theory = create_theory(spec_closing_nat_over_zero_and_succ_with_no_ops)
/// >>> typecheck_theory(theory)
/// Traceback (most recent call last):
/// GatError: theory typecheck failed: ...
#[pyfunction]
pub fn typecheck_theory(theory: &PyTheory) -> PyResult<()> {
    gat::typecheck_theory(&theory.inner)
        .map_err(|e| crate::error::GatError::new_err(format!("theory typecheck failed: {e}")))
}

/// Register GAT types and functions on the parent module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyTheory>()?;
    parent.add_class::<PyTheoryBuilder>()?;
    parent.add_class::<PyModel>()?;
    parent.add_function(wrap_pyfunction!(create_theory, parent)?)?;
    parent.add_function(wrap_pyfunction!(colimit_theories, parent)?)?;
    parent.add_function(wrap_pyfunction!(check_morphism, parent)?)?;
    parent.add_function(wrap_pyfunction!(decide_equation, parent)?)?;
    parent.add("EQUATION_DECISION_BUDGET", gat::EQUATION_DECISION_BUDGET)?;
    parent.add_function(wrap_pyfunction!(migrate_model, parent)?)?;
    parent.add_function(wrap_pyfunction!(free_model, parent)?)?;
    parent.add_function(wrap_pyfunction!(check_model, parent)?)?;
    parent.add_function(wrap_pyfunction!(typecheck_theory, parent)?)?;
    parent.add_class::<PyConstructor>()?;
    parent.add_class::<PyEqWitness>()?;
    parent.add_class::<PyCriticalPair>()?;
    parent.add_class::<PyRuleViolation>()?;
    parent.add_class::<PyRewriteSystemReport>()?;
    parent.add_class::<PyEquationViolation>()?;
    parent.add_class::<PyInterpretationDefect>()?;
    parent.add_class::<PyModelVerification>()?;
    parent.add_function(wrap_pyfunction!(check_morphism_with_witnesses, parent)?)?;
    parent.add_function(wrap_pyfunction!(normalize_term, parent)?)?;
    parent.add_function(wrap_pyfunction!(normalize_with_witness, parent)?)?;
    parent.add_function(wrap_pyfunction!(check_local_confluence, parent)?)?;
    parent.add_function(wrap_pyfunction!(check_termination_via_lpo, parent)?)?;
    parent.add_function(wrap_pyfunction!(validate_rewrite_system, parent)?)?;
    parent.add_function(wrap_pyfunction!(verify_model, parent)?)?;
    parent.add_class::<PySigmaResult>()?;
    parent.add_function(wrap_pyfunction!(reduct_model, parent)?)?;
    parent.add_function(wrap_pyfunction!(sigma_model, parent)?)?;
    parent.add_function(wrap_pyfunction!(pi_model, parent)?)?;
    Ok(())
}
