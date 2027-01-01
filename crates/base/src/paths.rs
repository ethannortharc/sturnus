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

/// The folders of the settings and of the cache are this user's alone (0700): they hold the titles of what is worked
/// on, summaries, the names of projects. Set as the service begins, whoever made them. Only a folder of the program's
/// own name is touched: the environment may name a place that holds other things too.
pub fn close_to_others() {
    // (the cache is made by whoever writes into it first: here, so that it is closed from its first day)
    let _ = std::fs::create_dir_all(cache());
    let conf = conf().parent().map(|p| p.to_path_buf());
    for dir in conf.into_iter().chain([cache()]) {
        close(&dir);
    }
}

/// The folder DIR 0700, where it is one (no link) of the name `sturnus` that others may look into.
fn close(dir: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    if dir.file_name().is_some_and(|n| n == "sturnus")
        && std::fs::symlink_metadata(dir)
            .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o077 != 0)
    {
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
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
///
/// That usual place has a name anybody can foretell, in a folder every user of the machine writes to: on a machine
/// with other users, one of them could make it first, and would then read this user's mail and put mail of their own
/// before the sessions. So where it is there and is no folder of this user's (another's, a link, a file), it is not
/// used and nothing is read from it: the mail is then under the person's own folder (`mail_home_apart`), where a
/// sandbox may not let a session write. Every program of this user comes to the same place by the same look, each
/// time it asks: when the other's folder goes, they come back to the usual place (what was put apart stays there,
/// as a mail home is empty after the machine starts), and a deck that runs starts anew (`serve`).
pub fn mail_home() -> PathBuf {
    mail_home_of(env("AMAIL_HOME").as_deref())
}

/// The mailbox of a program whose environment names NAMED (`AMAIL_HOME`; None: it names none). The deck asks this
/// for the programs in its windows, with what their environment says, and so comes to the place they come to.
pub fn mail_home_of(named: Option<&str>) -> PathBuf {
    place(
        named.filter(|n| !n.is_empty()).map(std::path::Path::new),
        &usual_mail_home(),
        &mail_home_apart(),
    )
}

/// `mail_home_of`, the usual place and the one apart given: NAMED where it names another place than the usual one;
/// else USUAL where that is this user's or not there yet; else APART. (The usual place named outright is the usual
/// place, with its rule: a program that says `AMAIL_HOME=/tmp/amail-<uid>` reads another's folder no more than
/// one that says nothing.)
pub fn place(
    named: Option<&std::path::Path>,
    usual: &std::path::Path,
    apart: &std::path::Path,
) -> PathBuf {
    match named {
        Some(named) if !same_place(named, usual) => named.to_path_buf(),
        _ if ours_or_absent(usual) => usual.to_path_buf(),
        _ => apart.to_path_buf(),
    }
}

/// Whether A names the place B does, by itself or by a link on the way from it: the same path; the same name in
/// the same folder by another of that folder's names (`/tmp` is `/private/tmp` on macOS; neither need be there
/// yet); or the thing at B by another spelling of its name (a disk that takes no notice of case). Where A is a
/// link, what it names is asked the same, and so on. What a link at B leads to is not asked: a folder named
/// outright is the place the person named, whoever left a link to it at B.
fn same_place(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let folder = |p: &std::path::Path| p.parent().and_then(|d| d.canonicalize().ok());
    // (the thing a path names, itself: a link is not followed)
    let own = |p: &std::path::Path| {
        std::fs::symlink_metadata(p)
            .ok()
            .map(|m| (m.dev(), m.ino()))
    };
    let there = own(b);
    let mut at = a.to_path_buf();
    // (as many links as a path is followed through)
    for _ in 0..40 {
        if at.as_path() == b
            || (at.file_name() == b.file_name()
                && folder(&at).is_some()
                && folder(&at) == folder(b))
            || (there.is_some() && own(&at) == there)
        {
            return true;
        }
        // (a link: on to what it names, from the folder it is in)
        let Ok(to) = std::fs::read_link(&at) else {
            return false;
        };
        at = match at.parent() {
            Some(d) => d.join(&to),
            None => to,
        };
    }
    // (links without end are no place at all: held to be the usual one, whose rule is the careful one)
    true
}

/// The mailbox when nothing names another: `/tmp/amail-<uid>` (a sandbox lets a session write there).
pub fn usual_mail_home() -> PathBuf {
    // SAFETY: getuid cannot fail.
    PathBuf::from(format!("/tmp/amail-{}", unsafe { libc::getuid() }))
}

/// Where the mail is when the usual place is another's (`mail_home`).
pub fn mail_home_apart() -> PathBuf {
    user(".local/state/sturnus/amail")
}

/// Whether the usual mailbox is in another's hands (see `mail_home`): for the deck to say so.
pub fn mail_home_taken() -> bool {
    !ours_or_absent(&usual_mail_home()) && mail_home() == mail_home_apart()
}

/// Whether AT may be this user's mailbox: nothing is there yet, or a folder of this user's (the thing itself is
/// looked at: a link is not a folder, whatever it leads to).
pub fn ours_or_absent(at: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(at) {
        // SAFETY: geteuid cannot fail.
        Ok(m) => m.is_dir() && m.uid() == unsafe { libc::geteuid() },
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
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
    shuts() && leads_into(p, &is_shut)
}

/// Whether P, followed link by link from the root, comes to a place that is INTO. Each step is asked of before anything
/// is read at it.
pub fn leads_into(p: &str, into: &dyn Fn(&str) -> bool) -> bool {
    if p.is_empty() {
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
        if into(&next) {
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
    fn the_usual_mailbox_is_used_only_where_it_is_this_user_s_folder_or_not_there_yet() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        assert!(super::ours_or_absent(&p("absent")));
        std::fs::create_dir(p("mine")).unwrap();
        assert!(super::ours_or_absent(&p("mine")));
        // (a file, and a link, also one that leads to a folder of this user's: somebody else may have put it there)
        std::fs::write(p("file"), "").unwrap();
        assert!(!super::ours_or_absent(&p("file")));
        std::os::unix::fs::symlink(p("mine"), p("link")).unwrap();
        assert!(!super::ours_or_absent(&p("link")));
        // (another user's folder: the root's own, unless this runs as root)
        // SAFETY: geteuid cannot fail.
        if unsafe { libc::geteuid() } != 0 {
            assert!(!super::ours_or_absent(std::path::Path::new("/")));
        }
    }

    #[test]
    fn the_program_s_own_folders_are_closed_to_others_and_no_other_folder_is() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let made = |n: &str| {
            let p = d.path().join(n);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let (own, other, aim) = (made("a/sturnus"), made("a/zq"), made("aim"));
        let (link, none) = (d.path().join("b/sturnus"), d.path().join("c/sturnus"));
        std::fs::create_dir(d.path().join("b")).unwrap();
        std::os::unix::fs::symlink(&aim, &link).unwrap();
        for p in [&own, &other, &link, &none] {
            super::close(p);
        }
        assert_eq!(
            (mode(&own), mode(&other), mode(&aim)),
            (0o700, 0o755, 0o755)
        );
        assert!(!none.exists());
    }

    #[test]
    fn the_mail_is_where_it_is_named_else_in_the_usual_place_else_apart() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        let (usual, apart, other) = (p("tmp/amail-7"), p("state/amail"), p("trial/mail"));
        std::fs::create_dir(p("tmp")).unwrap();
        let at = |named: Option<&std::path::Path>| super::place(named, &usual, &apart);
        // nothing there yet, then this user's: the usual place, and a place that is named
        assert_eq!(at(None), usual);
        std::fs::create_dir(&usual).unwrap();
        assert_eq!(at(None), usual);
        assert_eq!(at(Some(&other)), other);
        assert_eq!(at(Some(&usual)), usual);
        // the usual place is not a folder of this user's (here a link, as another could leave one): apart, also for
        // a program that names the usual place outright, by this name of its folder or by another
        std::fs::remove_dir(&usual).unwrap();
        std::fs::create_dir(p("theirs")).unwrap();
        std::os::unix::fs::symlink(p("theirs"), &usual).unwrap();
        assert_eq!(at(None), apart);
        assert_eq!(at(Some(&usual)), apart);
        std::os::unix::fs::symlink(p("tmp"), p("private-tmp")).unwrap();
        assert_eq!(at(Some(&p("private-tmp/amail-7"))), apart);
        assert_eq!(at(Some(&p("tmp/amail-7/"))), apart);
        // (by another spelling of its name, where the disk takes no notice of case)
        if p("TMP").exists() {
            assert_eq!(at(Some(&p("tmp/AMAIL-7"))), apart);
        }
        // a place that is named is the person's choice, whatever the usual one is: also the folder of this
        // user's own that the other's link leads to (another user's link does not move the mail)
        assert_eq!(at(Some(&other)), other);
        assert_eq!(at(Some(&p("theirs"))), p("theirs"));
        // a link of this user's own to the usual place is the usual place, wherever the link there leads (to a
        // folder of this user's own as well: the other can make it lead elsewhere at any time), also a link to
        // such a link, and one that says where from the folder it is in
        std::os::unix::fs::symlink(&usual, p("my-link")).unwrap();
        std::os::unix::fs::symlink(p("my-link"), p("my-link-2")).unwrap();
        std::os::unix::fs::symlink("tmp/amail-7", p("my-link-3")).unwrap();
        for link in ["my-link", "my-link-2", "my-link-3"] {
            assert_eq!(at(Some(&p(link))), apart, "{link}");
        }
        // (links without end: the usual place, by its rule)
        std::os::unix::fs::symlink(p("round-2"), p("round-1")).unwrap();
        std::os::unix::fs::symlink(p("round-1"), p("round-2")).unwrap();
        assert_eq!(at(Some(&p("round-1"))), apart);
        // and when the other's has gone: the usual place again, also by a link to it, before it is there (what
        // somebody makes there in the moment after is then judged as the usual place is) and once it is
        std::fs::remove_file(&usual).unwrap();
        assert_eq!(at(None), usual);
        assert_eq!(at(Some(&p("my-link"))), usual);
        std::fs::create_dir(&usual).unwrap();
        assert_eq!(at(Some(&p("my-link-2"))), usual);
    }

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
