//! What the Python does without saying is `sturnus_base::py`'s (the names of SQLite's errors `sturnus_store::py`'s),
//! given on from here; `raise` under the name this crate's port has called it by.

pub use sturnus_store::py::raise as raised;
pub use sturnus_store::py::*;
