use super::*;

mod callbacks;
mod core;
mod default;
mod edits;
mod eval;
mod webserver;

pub struct PyEngine {
    globals: Py<PyDict>,
    cache: HashMap<String, Py<PyAny>>,
    namespaces: HashMap<String, Py<PyDict>>,
    pub startup_error: Option<String>,
    script_log: Vec<String>,
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
