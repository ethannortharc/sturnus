//! A program run as the Python's `run()` runs one: in `sturnus_base::run`, for every crate.

pub use sturnus_base::run::{
    Env, Failed, Ran, Run, os_error_text, run, text_of, timeout_text, which,
};
