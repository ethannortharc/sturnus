//! Where things are kept. Each place can be named by the environment, so that a second deck can run beside the
//! person's own (a trial, a test): the names are those the Python program reads.

use std::path::PathBuf;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn home() -> PathBuf {
    PathBuf::from(env("HOME").unwrap_or_else(|| "/".into()))
}

/// `~/…` under the home folder.
pub fn user(rest: &str) -> PathBuf {
    home().join(rest)
}

/// The settings file (`STURNUS_CONF`).
pub fn conf() -> PathBuf {
    env("STURNUS_CONF")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".config/sturnus/config.json"))
}

/// What may be thrown away and made again (`STURNUS_CACHE`).
pub fn cache() -> PathBuf {
    env("STURNUS_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".cache/sturnus"))
}

static CACHE_WAS: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// From here on `cache()` names a copy of the cache at LIVE (`sturnus check` works on copies:
/// `sturnus_deck::check::aside`). What lies in the deck's own cache is still to be known for the deck's (a model
/// run of its own, by the folder it works in): who asks that asks of both.
pub fn cache_stands_for(live: &str) {
    *CACHE_WAS.write().unwrap_or_else(|e| e.into_inner()) = Some(live.to_string());
}

/// The cache that `cache()` is a copy of, where it is one (`cache_stands_for`). None in a deck that runs.
pub fn cache_was() -> Option<String> {
    CACHE_WAS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

static MAIL_WAS: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// From here on `mail_home()` names a copy of the mailbox at LIVE (`sturnus check`, as with the cache). A mailbox's
/// path is also what tells a deck's own windows from another deck's: the programs in them name it in their
/// environment (`mail_named`).
pub fn mail_stands_for(live: &str) {
    *MAIL_WAS.write().unwrap_or_else(|e| e.into_inner()) = Some(live.to_string());
}

/// The mailbox that the programs of this deck's world name in their environment: `mail_home()`, and where that is
/// a copy (`mail_stands_for`), the mailbox it is a copy of.
pub fn mail_named() -> PathBuf {
    MAIL_WAS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(mail_home)
}

/// The tasks' database (`STURNUS_TASKS`); the sessions' record lies beside it unless `STURNUS_SESSIONS` names it.
pub fn tasks_db() -> PathBuf {
    env("STURNUS_TASKS")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".local/state/sturnus/tasks.db"))
}

pub fn sessions_db() -> PathBuf {
    env("STURNUS_SESSIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| tasks_db().with_file_name("sessions.db"))
}

/// The mailbox (`AMAIL_HOME`): `/tmp/amail-<uid>` when nothing names another.
pub fn mail_home() -> PathBuf {
    // SAFETY: getuid cannot fail.
    env("AMAIL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/amail-{}", unsafe { libc::getuid() })))
}

/// Claude Code's own list of its sessions (`AMAIL_CLAUDE_SESSIONS`).
pub fn claude_sessions() -> PathBuf {
    env("AMAIL_CLAUDE_SESSIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".claude/sessions"))
}

/// The folders macOS asks the person about before a program may read in them (Privacy & Security, "Files and
/// Folders"): their Documents, Desktop and Downloads, what a cloud drive keeps on this machine, and the volumes plugged
/// in or reached over a network. The first time a program reads there, macOS puts a window on this machine's screen
/// and the reading waits for the answer, however long that takes: with nobody at the screen, for ever. It keeps the
/// answer by the place the program is at and by who signed it, so a program at a new place is asked about anew.
/// None on another system.
pub fn asked() -> Vec<String> {
    if cfg!(target_os = "macos") {
        asked_under(&home().to_string_lossy())
    } else {
        Vec::new()
    }
}

/// `asked` for the home folder HOME, on any system.
pub fn asked_under(home: &str) -> Vec<String> {
    let home = home.trim_end_matches('/');
    [
        "Documents",
        "Desktop",
        "Downloads",
        "Library/Mobile Documents",
        "Library/CloudStorage",
    ]
    .iter()
    .map(|d| format!("{home}/{d}"))
    .chain(std::iter::once("/Volumes".to_string()))
    .collect()
}

static SHUT: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());
static SHUT_ANY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// From now on, in this process, nothing is looked at in FOLDERS or below them (each as it is named and as it really
/// lies): the folders that are shut are these and no others. Whoever is about to look into a folder asks `is_shut`
/// first, and takes one that is shut for a folder that is not there.
///
/// For `sturnus check`, with the folders macOS asks the person about (`asked`): an install runs the check before
/// the version becomes the current one, as a program at a place macOS has not seen, and its question on a screen
/// nobody sat at held the check until the install gave up (2026-12-07). A deck that runs shuts nothing: it is the
/// program the person allowed, once.
pub fn shut(folders: &[String]) {
    let mut all: Vec<String> = Vec::new();
    for f in folders.iter().filter(|f| !f.is_empty()) {
        for f in [compared(f), compared(&crate::py::realpath(f))] {
            if !all.contains(&f) {
                all.push(f);
            }
        }
    }
    let mut shut = SHUT.write().unwrap_or_else(|e| e.into_inner());
    SHUT_ANY.store(!all.is_empty(), std::sync::atomic::Ordering::Relaxed);
    *shut = all;
}

/// Whether any folder is shut (`shut`).
pub fn shuts() -> bool {
    SHUT_ANY.load(std::sync::atomic::Ordering::Relaxed)
}

/// A path as `shut` keeps it and `is_shut` holds one against it: whole (no `..`, no slash at its end; one that does
/// not begin at the root, from the folder the process stands in), and on macOS in small letters: its file system
/// takes `~/documents` for `~/Documents`.
fn compared(p: &str) -> String {
    let mut p = crate::py::abspath(p);
    // (two slashes at the front are left by `normpath`, as POSIX lets them mean another root: here they do not)
    if p.starts_with("//") {
        p = format!("/{}", p.trim_start_matches('/'));
    }
    if cfg!(target_os = "macos") {
        p.to_lowercase()
    } else {
        p
    }
}

/// Whether P is a folder that is shut, or lies below one. No link in P is followed: who has it made real asks of
/// that too (`is_shut_real`).
pub fn is_shut(p: &str) -> bool {
    if !shuts() || p.is_empty() {
        return false;
    }
    let p = compared(p);
    SHUT.read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|f| p == *f || p.starts_with(&format!("{f}/")))
}

/// Whether P, followed link by link from the root, comes into a folder that is shut: P as it is written and as it
/// really lies. Each step is asked of before anything is read at it, so that nothing in a shut folder is looked at,
/// not a name: `realpath` would read every step of the way, the last of them inside the folder.
pub fn is_shut_real(p: &str) -> bool {
    if !shuts() || p.is_empty() {
        return false;
    }
    // (the steps still to be taken, the next one last)
    let steps = |p: &str| -> Vec<String> {
        p.split('/')
            .filter(|c| !c.is_empty() && *c != ".")
            .rev()
            .map(String::from)
            .collect()
    };
    // (as it is written, from the root: a `..` is taken where it stands, after the links before it, as the system
    // takes it. Folded away first, `link/../x` would name another folder than the one that is opened)
    let whole = if p.starts_with('/') {
        p.to_string()
    } else {
        format!(
            "{}/{p}",
            std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default()
        )
    };
    let mut rest = steps(&whole);
    let (mut at, mut links) = (String::from("/"), 0);
    while let Some(c) = rest.pop() {
        if c == ".." {
            at = crate::py::dirname(&at);
            continue;
        }
        let next = format!("{}/{c}", at.trim_end_matches('/'));
        if is_shut(&next) {
            return true;
        }
        let to = std::fs::symlink_metadata(&next)
            .is_ok_and(|m| m.file_type().is_symlink())
            .then(|| std::fs::read_link(&next).ok())
            .flatten();
        match to {
            // (a link: where it leads, from here or from the root; a ring of links is given up on, as not shut)
            Some(to) if links < 40 => {
                links += 1;
                let to = to.to_string_lossy().into_owned();
                if to.starts_with('/') {
                    at = "/".into();
                }
                rest.extend(steps(&to));
            }
            _ => at = next,
        }
    }
    false
}

/// A deck to try things on (`STURNUS_DRY`): it types into no pane, queues into no Codex thread and ends no process.
pub fn dry() -> bool {
    env("STURNUS_DRY").is_some()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_folders_macos_asks_about_are_the_person_s_own_and_the_volumes() {
        assert_eq!(
            super::asked_under("/Users/someone/"),
            [
                "/Users/someone/Documents",
                "/Users/someone/Desktop",
                "/Users/someone/Downloads",
                "/Users/someone/Library/Mobile Documents",
                "/Users/someone/Library/CloudStorage",
                "/Volumes"
            ]
        );
        // (only macOS asks)
        assert_eq!(super::asked().is_empty(), !cfg!(target_os = "macos"));
    }

    /// A folder that is shut, and what lies below it, as it is named and as it really lies; nothing beside it; and
    /// none once the folders shut are none. (The one test in this crate that shuts anything: the folders are its
    /// own.)
    #[test]
    fn a_folder_is_shut_with_all_below_it_and_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(real.join("kept/in")).unwrap();
        std::os::unix::fs::symlink(real.join("kept"), real.join("named")).unwrap();
        let s = |rest: &str| format!("{}/{rest}", real.display());
        assert!(!super::shuts() && !super::is_shut(&s("named/in")));
        super::shut(&[format!("{}/", s("named"))]);
        assert!(super::shuts());
        for p in ["named", "named/in", "named/in/gone", "kept", "kept/in"] {
            assert!(super::is_shut(&s(p)), "{p}");
        }
        for p in ["named-too", "kep", "", "other/named"] {
            assert!(!super::is_shut(&s(p)), "{p}");
        }
        assert!(!super::is_shut(&real.display().to_string()) && !super::is_shut("/"));
        // (however it is written: with a slash at its end, by way of `..`, out of a shut folder and back into one)
        for p in ["named/", "named/in/", "other/../named/in", "named/../kept"] {
            assert!(super::is_shut(&s(p)), "{p}");
        }
        for p in ["named/..", "named/../other", "kept/../named-too"] {
            assert!(!super::is_shut(&s(p)), "{p}");
        }
        // (macOS's file system takes one case for the other)
        assert_eq!(super::is_shut(&s("NAMED/In")), cfg!(target_os = "macos"));
        // (a link that leads there, for who asks of the folder as it really lies)
        std::os::unix::fs::symlink(real.join("kept/in"), real.join("way")).unwrap();
        assert!(!super::is_shut(&s("way")) && super::is_shut_real(&s("way")));
        assert!(!super::is_shut_real(&s("other")) && !super::is_shut_real(""));
        // (a link to a link, one that leads there by `..`, one of a ring; and what lies beyond a link)
        std::fs::create_dir_all(real.join("open/deep")).unwrap();
        std::os::unix::fs::symlink("../way", real.join("open/twice")).unwrap();
        std::os::unix::fs::symlink("../../kept/in/../in", real.join("open/deep/back")).unwrap();
        std::os::unix::fs::symlink("ring", real.join("open/ring")).unwrap();
        std::os::unix::fs::symlink(real.join("open"), real.join("aside")).unwrap();
        for p in [
            "open/twice",
            "open/twice/gone/below",
            "open/deep/back",
            "aside/twice",
        ] {
            assert!(super::is_shut_real(&s(p)), "{p}");
        }
        for p in [
            "open",
            "open/deep",
            "open/ring",
            "open/ring/x",
            "aside/deep",
            "open/gone/named",
        ] {
            assert!(!super::is_shut_real(&s(p)), "{p}");
        }
        // (a `..` after a link is taken where the link leads, not folded away as it is written)
        std::os::unix::fs::symlink(real.join("kept/in/deep"), real.join("open/far")).unwrap();
        assert!(super::is_shut_real(&s("open/far/../x")));
        assert!(!super::is_shut_real(&s("open/deep/../x")));
        // (two slashes at the front name the same root)
        assert!(super::is_shut(&format!("/{}", s("named/in"))));
        super::shut(&[]);
        assert!(!super::shuts() && !super::is_shut(&s("named/in")));
    }
}
