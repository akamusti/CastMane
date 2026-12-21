//! Python wrapper around the shared ScreenCast portal session.
use castmane_portal::PortalSession as Session;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;

#[pyclass]
pub struct PortalSession {
    session: Session,
}

#[pymethods]
impl PortalSession {
    #[new]
    fn new() -> PyResult<Self> {
        Session::new()
            .map(|session| Self { session })
            .map_err(PyRuntimeError::new_err)
    }

    fn start(
        &mut self,
        source_types: u32,
        cursor_mode: u32,
        timeout_secs: u64,
    ) -> PyResult<(i64, i32)> {
        self.session
            .start(source_types, cursor_mode, timeout_secs)
            .map_err(PyRuntimeError::new_err)
    }

    fn close(&mut self) {
        self.session.close();
    }
}
