//! Python exception hierarchy for panproto.
//!
//! Maps each panproto sub-crate's error type to a Python exception class.
//! The hierarchy mirrors the existing Python SDK's exception hierarchy so
//! that `except panproto.SchemaValidationError` continues to work.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

// -- Exception hierarchy --

create_exception!(
    panproto._native,
    PanprotoError,
    PyException,
    "Base exception for all panproto errors."
);
create_exception!(
    panproto._native,
    SchemaValidationError,
    PanprotoError,
    "Schema construction or validation failed."
);
create_exception!(
    panproto._native,
    MigrationError,
    PanprotoError,
    "Migration compilation or application failed."
);
create_exception!(
    panproto._native,
    ExistenceCheckError,
    PanprotoError,
    "Existence checking found undefined references."
);
create_exception!(
    panproto._native,
    LensError,
    PanprotoError,
    "Lens construction, get/put, or law check failed."
);
create_exception!(
    panproto._native,
    VcsError,
    PanprotoError,
    "Version control operation failed."
);
create_exception!(
    panproto._native,
    IoError,
    PanprotoError,
    "Instance parse or emit failed."
);
create_exception!(
    panproto._native,
    ExprError,
    PanprotoError,
    "Expression parse or evaluation failed."
);
create_exception!(
    panproto._native,
    GatError,
    PanprotoError,
    "GAT theory operation failed."
);
create_exception!(
    panproto._native,
    CompositionError,
    GatError,
    "A diagram of theories has no colimit the engine can build. ``kind`` names the obstruction and ``detail`` holds its fields."
);

create_exception!(
    panproto._native,
    MorphismError,
    GatError,
    "A theory morphism is not well defined or does not preserve an equation. ``kind`` names the failure and ``detail`` holds its fields."
);

create_exception!(
    panproto._native,
    ModelError,
    GatError,
    "A model could not be built, evaluated, or transported. ``kind`` names the failure and ``detail`` holds its fields."
);

create_exception!(
    panproto._native,
    CheckError,
    PanprotoError,
    "Diff or compatibility classification failed."
);
create_exception!(
    panproto._native,
    ParseError,
    PanprotoError,
    "Full-AST parsing or emission failed."
);
create_exception!(
    panproto._native,
    ProjectError,
    PanprotoError,
    "Project assembly failed."
);
create_exception!(
    panproto._native,
    GitBridgeError,
    PanprotoError,
    "Git bridge operation failed."
);

// -- Structured errors --

/// Raise `exception` with the rendered `message` and the externally tagged
/// serde form of the failure split into ``kind`` (the variant) and
/// ``detail`` (its payload, ``None`` for a unit variant).
///
/// A failure whose serde form is not a variant tag is a defect of its
/// type and raises `ValueError` naming the form.
pub fn structured_err<E: serde::Serialize>(
    py: Python<'_>,
    exception: &Bound<'_, pyo3::types::PyType>,
    message: String,
    failure: &E,
) -> PyErr {
    let tagged = match serde_json::to_value(failure) {
        Ok(value) => value,
        Err(e) => {
            return pyo3::exceptions::PyValueError::new_err(format!(
                "could not serialize the failure: {e}"
            ));
        }
    };
    let (kind, detail) = match tagged {
        serde_json::Value::String(kind) => (kind, serde_json::Value::Null),
        serde_json::Value::Object(map) => {
            match <[(String, serde_json::Value); 1]>::try_from(map.into_iter().collect::<Vec<_>>())
            {
                Ok([entry]) => entry,
                Err(entries) => {
                    return pyo3::exceptions::PyValueError::new_err(format!(
                        "a failure must serialize to one variant tag, got {} keys",
                        entries.len()
                    ));
                }
            }
        }
        other => {
            return pyo3::exceptions::PyValueError::new_err(format!(
                "a failure must serialize to a variant tag, got {other}"
            ));
        }
    };
    let err = PyErr::from_type(exception.clone(), message);
    let value = err.value(py);
    let attached = value.setattr("kind", kind).and_then(|()| {
        crate::convert::to_python(py, &detail).and_then(|d| value.setattr("detail", d))
    });
    match attached {
        Ok(()) => err,
        Err(e) => e,
    }
}

/// A [`GatError`](panproto_core::gat::GatError) as a structured `exception`.
pub fn gat_err(
    py: Python<'_>,
    exception: &Bound<'_, pyo3::types::PyType>,
    context: &str,
    e: &panproto_core::gat::GatError,
) -> PyErr {
    structured_err(py, exception, format!("{context}: {e}"), e)
}

// -- Conversion helpers --
//
// We cannot implement `From<ForeignError> for PyErr` due to the orphan
// rule. Instead, provide helper functions and a trait.

use panproto_core::schema::SchemaError;

/// Extension trait to convert panproto errors into Python exceptions.
pub trait IntoPyErr {
    /// Convert this error into a `PyErr`.
    fn into_py_err(self) -> PyErr;
}

impl IntoPyErr for SchemaError {
    fn into_py_err(self) -> PyErr {
        SchemaValidationError::new_err(self.to_string())
    }
}

/// Extension trait on `Result` for ergonomic `?` usage.
pub trait MapPyErr<T> {
    /// Map the error to a `PyErr` using `IntoPyErr`.
    fn map_py_err(self) -> PyResult<T>;
}

impl<T, E: IntoPyErr> MapPyErr<T> for Result<T, E> {
    fn map_py_err(self) -> PyResult<T> {
        self.map_err(IntoPyErr::into_py_err)
    }
}

/// Register all exception classes on the given module.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add("PanprotoError", parent.py().get_type::<PanprotoError>())?;
    parent.add(
        "SchemaValidationError",
        parent.py().get_type::<SchemaValidationError>(),
    )?;
    let migration_error = parent.py().get_type::<MigrationError>();
    // A lift whose boundary does not validate sets both on the raised
    // instance; every other `MigrationError` reads these class defaults.
    migration_error.setattr("side", parent.py().None())?;
    migration_error.setattr("report", parent.py().None())?;
    parent.add("MigrationError", migration_error)?;
    parent.add(
        "ExistenceCheckError",
        parent.py().get_type::<ExistenceCheckError>(),
    )?;
    parent.add("LensError", parent.py().get_type::<LensError>())?;
    parent.add("VcsError", parent.py().get_type::<VcsError>())?;
    parent.add("IoError", parent.py().get_type::<IoError>())?;
    parent.add("ExprError", parent.py().get_type::<ExprError>())?;
    parent.add("GatError", parent.py().get_type::<GatError>())?;
    for structured in [
        parent.py().get_type::<CompositionError>(),
        parent.py().get_type::<MorphismError>(),
        parent.py().get_type::<ModelError>(),
    ] {
        // Every raised instance sets both; the class defaults document them.
        structured.setattr("kind", parent.py().None())?;
        structured.setattr("detail", parent.py().None())?;
        parent.add(structured.name()?, structured)?;
    }
    parent.add("CheckError", parent.py().get_type::<CheckError>())?;
    parent.add("ParseError", parent.py().get_type::<ParseError>())?;
    parent.add("ProjectError", parent.py().get_type::<ProjectError>())?;
    parent.add("GitBridgeError", parent.py().get_type::<GitBridgeError>())?;
    Ok(())
}
