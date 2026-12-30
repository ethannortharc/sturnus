//! The deck: what Sturnus does, as plugins of the kernel (see `docs/design/porting.md`, "The deck as plugins").
//!
//! Each module here takes over a part of the Python program's `sturnus`, named in its own first lines.

pub mod access;
pub mod accounts;
pub mod api;
pub mod begin;
pub mod bot;
pub mod builtins;
pub mod catalog;
pub mod check;
pub mod config;
pub mod deck_said;
pub mod fetch;
pub mod files;
pub mod kept;
pub mod know;
pub mod material;
pub mod matters;
pub mod mind;
pub mod models;
pub mod package;
pub mod pages;
pub mod part;
pub mod phone;
pub mod plans;
pub mod plugins;
pub mod prefs;
pub mod projects;
pub mod queue;
pub mod sessions;
pub mod spaces;
pub mod summaries;
pub mod tailnet;
pub mod tasks;
mod told;
pub mod util;
pub mod web;

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The folder the program's own files are in (the page under `web/`, the skills under `teams/`): `STURNUS_APP` when
/// set; else the folder of the program itself when the page is beside it (as installed); else, for the program a
/// macOS service runs, which stands above the versions (`app_from`); else the nearest folder above it that holds the
/// page (a build in the source tree).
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
    app_from(&here, VERSION)
}

/// `app_dir` for a program in the folder HERE that was built as VERSION.
///
/// On macOS the service's program is a copy that stands at one place for every version (`<share>/sturnus`: macOS
/// keeps what the person allowed a program by the place it is at, see `setup::install`), so the page is not beside
/// it. Its files are its own version's (`versions/<VERSION>`): while a newer version is being put in, `current`
/// already leads to that one, and the program still running is the older. Where its own version's folder is gone,
/// the current one's.
pub fn app_from(here: &std::path::Path, version: &str) -> std::path::PathBuf {
    let holds = |d: &std::path::Path| d.join("web/index.html").is_file();
    if holds(here) {
        return here.to_path_buf();
    }
    for d in [here.join("versions").join(version), here.join("current")] {
        if holds(&d) {
            return d.canonicalize().unwrap_or(d);
        }
    }
    here.ancestors()
        .find(|d| holds(d))
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| here.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::app_from;

    fn page(dir: &std::path::Path) {
        std::fs::create_dir_all(dir.join("web")).unwrap();
        std::fs::write(dir.join("web/index.html"), "<!doctype html>").unwrap();
    }

    /// Where a program finds its own files: beside it as installed in a version's folder; for the copy a macOS
    /// service runs, which stands above the versions, in its own version's folder, and in the current one's only
    /// where its own is gone; in a source tree, the nearest folder above that holds the page.
    #[test]
    fn a_program_finds_its_page_from_where_it_stands() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        // (as installed: the page beside the program)
        let version = root.join("share/versions/1.2.3");
        page(&version);
        assert_eq!(app_from(&version, "1.2.3"), version);
        // (the service's copy, above the versions: its own version's folder, whatever `current` leads to)
        let (share, newer) = (root.join("share"), root.join("share/versions/1.3.0"));
        page(&newer);
        std::os::unix::fs::symlink(&newer, share.join("current")).unwrap();
        assert_eq!(app_from(&share, "1.2.3"), version);
        assert_eq!(app_from(&share, "1.3.0"), newer);
        // (its own version's folder gone: the current one's, made real)
        assert_eq!(app_from(&share, "0.9.0"), newer);
        // (a build in the source tree: the nearest folder above it with the page)
        let tree = root.join("tree");
        page(&tree);
        let built = tree.join("target/release");
        std::fs::create_dir_all(&built).unwrap();
        assert_eq!(app_from(&built, "1.2.3"), tree);
        // (nothing anywhere: the folder itself)
        let bare = root.join("bare/bin");
        std::fs::create_dir_all(&bare).unwrap();
        assert_eq!(app_from(&bare, "1.2.3"), bare);
    }
}
