//! Python's ways are `sturnus_base::py`'s, given on from here. What is this crate's own: the home folder the agents'
//! files are read under (another than `HOME` names, for a test or a trial), a lock that a panic elsewhere does not
//! poison, and JSON as the deck and the tests take it from here (`dumps` with `json.dumps`'s defaults, `loads` that
//! gives None where Python raises).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;

pub use sturnus_base::py::*;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `json.dumps(v)` with its defaults: ASCII only, ", " and ": " between items.
pub fn dumps(v: &Value) -> String {
    sturnus_base::py::dumps(v, true)
}

/// `json.loads(s)` of text: None where Python raises.
pub fn loads(s: &str) -> Option<Value> {
    sturnus_base::py::loads(s).ok()
}

/// `json.loads(b)` of bytes (a UTF-8 byte order mark passed over): None where Python raises.
pub fn loads_bytes(b: &[u8]) -> Option<Value> {
    sturnus_base::py::loads_bytes(b).ok()
}

thread_local! {
    static HOME: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// `f` done with the agents' files read under another home folder than `HOME` names (a test, a trial), on this
/// thread; what was set before is put back after.
pub fn with_home<T>(home: &Path, f: impl FnOnce() -> T) -> T {
    let was = HOME.with(|h| h.replace(Some(home.to_path_buf())));
    struct Back(Option<PathBuf>);
    impl Drop for Back {
        fn drop(&mut self) {
            HOME.with(|h| *h.borrow_mut() = self.0.take());
        }
    }
    let _back = Back(was);
    f()
}

/// `os.path.expanduser('~/' + rest)`, under the home folder `with_home` names when it names one.
pub(crate) fn under_home(rest: &str) -> String {
    match HOME.with(|h| h.borrow().clone()) {
        Some(home) => format!("{}/{rest}", home.to_string_lossy().trim_end_matches('/')),
        None => expanduser(&format!("~/{rest}")),
    }
}
