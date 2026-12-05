//! The deck: what Sturnus does, as plugins of the kernel (see `docs/design/porting.md`, "The deck as plugins").
//!
//! Each module here takes over a part of the Python program's `sturnus`, named in its own first lines.

pub mod access;
pub mod accounts;
pub mod api;
pub mod begin;
pub mod bot;
pub mod check;
pub mod config;
pub mod fetch;
pub mod kept;
pub mod matters;
pub mod mind;
pub mod models;
pub mod pages;
pub mod part;
pub mod phone;
pub mod plans;
pub mod plugins;
pub mod projects;
pub mod queue;
pub mod sessions;
pub mod spaces;
pub mod summaries;
pub mod tailnet;
pub mod tasks;
pub mod util;
pub mod web;

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The folder the program's own files are in (the page under `web/`, the skills under `teams/`): `STURNUS_APP` when
/// set; else the folder of the program itself when the page is beside it (as installed); else the nearest folder
/// above it that holds the page (a build in the source tree).
pub fn app_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("STURNUS_APP").filter(|d| !d.is_empty()) {
        return dir.into();
    }
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    let here = exe
        .as_deref()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    here.ancestors()
        .find(|d| d.join("web/index.html").is_file())
        .map(std::path::Path::to_path_buf)
        .unwrap_or(here)
}
