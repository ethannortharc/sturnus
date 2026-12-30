//! Small things many parts of the deck use. (`sturnus`: `run` (in `sturnus_base::run`), `boot_time`, `one_line`,
//! `needs_person`, `standing`, `ago_text`, `git`, `ws_name`, `at_menu`, `say_how`, `tilde`. `http_json` is
//! `crate::fetch`'s.)
//!
//! A session is an `Obj` (the Python's dict), read with `sturnus_base::py`.

use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::Mutex;
use sturnus_base::run::GIT_NAMES;
use sturnus_base::{now, paths, py};

pub type Obj = Map<String, Value>;

pub use sturnus_base::run::{Failed, Ran, Run};

/// Reserve one key across a slow operation without holding the mutex during I/O.
#[derive(Default)]
pub(crate) struct InFlight(Mutex<HashSet<String>>);

pub(crate) struct Reservation<'a>(&'a InFlight, &'a str);

impl InFlight {
    pub(crate) fn reserve<'a>(&'a self, key: &'a str) -> Option<Reservation<'a>> {
        let mut busy = self.0.lock().unwrap_or_else(|e| e.into_inner());
        busy.insert(key.to_owned()).then(|| Reservation(self, key))
    }

    pub(crate) fn contains(&self, key: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(key)
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.0
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(self.1);
    }
}

/// `run(argv)` with the usual ten seconds. (`sturnus` 111)
pub fn run<I: IntoIterator<Item = S>, S: Into<String>>(argv: I) -> Ran {
    Run::new(argv).go()
}

/// When this machine started: a terminal from before then ended with the restart. Asked of the system once for the
/// life of the process (the Python's is `functools.cache`d); an answer that could not be had (0) is asked again.
pub fn boot_time() -> f64 {
    static KNOWN: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    if let Some(t) = KNOWN.get() {
        return *t;
    }
    let t = boot_time_asked();
    if t > 0.0 {
        let _ = KNOWN.set(t);
    }
    t
}

fn boot_time_asked() -> f64 {
    if cfg!(target_os = "macos") {
        let said = run(["sysctl", "-n", "kern.boottime"]).stdout;
        return said
            .split("sec = ")
            .nth(1)
            .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0.0);
    }
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .and_then(|n| n.parse::<f64>().ok())
        })
        .map_or(0.0, |up| now() - up)
}

/// `re.sub(r'\s+', ' ', str(x or '')).strip()[:n]`
pub fn one_line(x: &Value, n: usize) -> String {
    let text = if py::truthy(x) {
        py::text(x)
    } else {
        String::new()
    };
    let joined = text
        .split(py::isspace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    sturnus_base::py_slice(&joined, 0, n).to_string()
}

/// (tools that put a choice to the person in the terminal)
pub const ASKS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// How long before Claude Code's own word that it is at work a question may have begun and still be of that stretch
/// of work (its word and the hook's are written by two programs: the phone's keys allow the same, `phone_keys_reach`).
pub const SAME_STRETCH: f64 = 5.0;

/// At a permission or choice prompt in its terminal: typed text would answer it. A question put by a tool of its own
/// (`ASKS`) counts while that tool has not ended and, where Claude Code's own registry says since when the session is
/// at work (`cc_since`), only when it was put in that stretch of work. A question the person turned down at the
/// terminal gets no end of its own (no PostToolUse, and no Stop after an interruption); when Claude Code later begins
/// a turn by itself (a command it left running ends, a wake-up it set), no hook says that either, and the row would
/// read as waiting on the person through that whole turn. (The Python has no such check: `docs/design/porting.md`.)
pub fn at_menu(s: &Obj) -> bool {
    let get = |k: &str| s.get(k).unwrap_or(&Value::Null);
    py::truthy(get("prompting"))
        || (get("tool").as_str().is_some_and(|t| ASKS.contains(&t))
            && get("state") == "working"
            && py::num0(get("tool_at")) > py::num0(get("tool_end"))
            && py::num0(get("tool_at")) >= py::num0(get("cc_since")) - SAME_STRETCH)
}

/// It waits on the person: its own program is stopped at a prompt only they can answer (a permission, a choice, a
/// plan to approve, a folder to trust), as the agent itself reports. Not what a model reads into its last words: half
/// of all sessions end on a line that reads like a request, and that reading stays after the person has moved on.
pub fn needs_person(s: &Obj) -> bool {
    s.get("state").is_some_and(|v| v == "waiting") || at_menu(s)
}

/// How a session stands, in a word and in words: as the page shows it. At work too while its turn is over and something
/// it started goes on (`busy_back`: a command, a sub-agent, a run of its own; `sessions::back`).
pub fn standing(s: &Obj) -> (&'static str, &'static str) {
    match turn_standing(s) {
        ("idle" | "quiet", _) if busy_back(s) => ("working", "working"),
        st => st,
    }
}

/// Its turn is over, and something it started goes on in the background.
pub fn busy_back(s: &Obj) -> bool {
    py::truthy(s.get("busy_back").unwrap_or(&Value::Null))
}

/// How a session stands by its own turn alone: what those go by who wait for it to stop (one that left a server running
/// would keep them for ever), and who hand it words.
pub fn turn_standing(s: &Obj) -> (&'static str, &'static str) {
    let state = s.get("state").and_then(Value::as_str).unwrap_or("");
    if state == "gone" {
        return ("gone", "exited");
    }
    if state == "ended" {
        return ("ended", "exited");
    }
    if py::truthy(s.get("stale").unwrap_or(&Value::Null)) {
        return ("quiet", "quiet for a day");
    }
    if needs_person(s) {
        return ("waiting", "waits on the person");
    }
    if state == "working" {
        ("working", "working")
    } else if busy_back(s) {
        (
            "idle",
            "idle, with something it started still running in the background",
        )
    } else {
        ("idle", "idle")
    }
}

/// How the person's words for a session get there: typed into its pane, at work or not (the agents' own command
/// lines take words in the middle of a turn, and hand them over at the next step); not at all while it sits at a
/// permission or choice prompt (they would answer it); by mail when it is in no pane.
pub fn say_how(s: &Obj) -> &'static str {
    let state = s.get("state").and_then(Value::as_str).unwrap_or("");
    if state == "gone" || state == "ended" {
        "gone"
    } else if at_menu(s) {
        "menu"
    } else if !py::truthy(s.get("loc").unwrap_or(&Value::Null)) {
        "mail"
    } else {
        "type"
    }
}

/// How long ago, in the page's words.
pub fn ago_text(t: f64) -> String {
    let s = now() - t;
    if s < 120.0 {
        "刚才".to_string()
    } else if s < 3600.0 {
        format!("{} 分钟前", (s / 60.0).floor() as i64)
    } else if s < 86400.0 {
        format!("{} 小时前", (s / 3600.0).floor() as i64)
    } else {
        format!("{} 天前", (s / 86400.0).floor() as i64)
    }
}

/// What a git command prints, trimmed; none when it failed. (`git(cwd, *args, timeout=6)`)
pub fn git(cwd: &str, args: &[&str]) -> Option<String> {
    git_within(cwd, args, 6.0)
}

/// `git`, and whether git itself said it: not where it did not get to its end (its time was up, it was stopped, there is
/// none).
pub(crate) fn git_own(cwd: &str, args: &[&str]) -> (Option<String>, bool) {
    match git_run(cwd, args, 6.0, &[]).try_go() {
        Ok(r) if r.returncode == 0 => (Some(py::strip(&r.stdout).to_string()), true),
        Ok(r) => (None, r.returncode > 0),
        Err(_) => (None, false),
    }
}

pub fn git_within(cwd: &str, args: &[&str], timeout: f64) -> Option<String> {
    git_with(cwd, args, timeout, &[])
}

/// `git_within`, with MORE set in git's environment over the deck's own.
pub fn git_with(cwd: &str, args: &[&str], timeout: f64, more: &[(&str, &str)]) -> Option<String> {
    let r = git_ran(cwd, args, timeout, more);
    (r.returncode == 0).then(|| py::strip(&r.stdout).to_string())
}

/// `git_with` for a `status` (ARGS), and whether git went through the whole of the worktree. A folder it may not open it
/// passes over with a line beside its answer, and ends well all the same: what is in there is then not known.
pub fn git_status(
    cwd: &str,
    args: &[&str],
    timeout: f64,
    more: &[(&str, &str)],
) -> Option<(String, bool)> {
    // (its line as it is written, in no translation)
    let more: Vec<(&str, &str)> = more.iter().copied().chain([("LC_ALL", "C")]).collect();
    let r = git_ran(cwd, args, timeout, &more);
    let whole = !r.stderr.contains("could not open directory");
    (r.returncode == 0).then(|| (py::strip(&r.stdout).to_string(), whole))
}

/// Whether nothing is at PATH now. What may not be looked at is not said to be gone.
pub fn gone(path: &str) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    std::fs::symlink_metadata(path).is_err_and(|e| matches!(e.kind(), NotFound | NotADirectory))
}

fn git_ran(cwd: &str, args: &[&str], timeout: f64, more: &[(&str, &str)]) -> Ran {
    git_run(cwd, args, timeout, more).go()
}

/// Git, to be asked about the folder CWD: by where that lies alone, whatever repository this program was started with, and
/// with MORE in its environment.
pub(crate) fn git_run(cwd: &str, args: &[&str], timeout: f64, more: &[(&str, &str)]) -> Run {
    let mut argv = vec!["git".to_string(), "-C".to_string(), cwd.to_string()];
    argv.extend(args.iter().map(|a| a.to_string()));
    let mut env = own_env();
    env.retain(|name, _| !GIT_NAMES.contains(&name.as_str()));
    // (a `status` holds the repository's lock while it looks, to write down what it found: a command of an agent's that
    // needs the lock in that moment fails. With this it does without)
    env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
    env.extend(more.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    Run::new(argv).timeout(timeout).env(env)
}

/// The deck's own environment, as far as it is text, to start a program with more in it, or less.
pub(crate) fn own_env() -> sturnus_base::run::Env {
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect()
}

const GENERIC: [&str; 10] = [
    "workspace",
    "workspaces",
    "projects",
    "project",
    "src",
    "code",
    "repos",
    "work",
    "dev",
    "git",
];

fn split_path(p: &str) -> (&str, &str) {
    // (`os.path.dirname` and `basename`: at the last slash; slashes at the end of what is before it are dropped,
    // unless that is all it is)
    match p.rfind('/') {
        Some(i) => {
            let up = p[..i].trim_end_matches('/');
            (if up.is_empty() { "/" } else { up }, &p[i + 1..])
        }
        None => ("", p),
    }
}

/// A workspace's name: its folder's, or the one above when that is a generic word (…/software/workspace: software).
pub fn ws_name(p: &str) -> String {
    let (up, b) = split_path(p);
    let home = paths::home();
    if GENERIC.contains(&b.to_lowercase().as_str()) && up != "/" && up != home.to_string_lossy() {
        split_path(up).1.to_string()
    } else {
        b.to_string()
    }
}

/// A folder as a person writes it: the home folder as ~.
pub fn tilde(p: &str) -> String {
    let home = paths::home();
    let h = home.to_string_lossy();
    if p == h || p.starts_with(&format!("{h}/")) {
        format!("~{}", &p[h.len()..])
    } else {
        p.to_string()
    }
}

// ---------- the conversation files, with what amail knows given to them ----------

/// amail's `codex_sub_thread(session, transcript)`, as the conversation files' readers take it (one that cannot be
/// told is none).
pub fn sub_thread(session: &str, transcript: &str) -> bool {
    sturnus_mail::codex_sub_thread(session, transcript).unwrap_or(false)
}

/// `transcript_of(s)`: the conversation file of a session.
pub fn transcript_of(s: &Obj) -> Option<String> {
    sturnus_transcripts::transcript_of(s, &sub_thread)
}

/// `codex_others_file(s)`.
pub fn codex_others_file(s: &Obj) -> bool {
    sturnus_transcripts::codex_others_file(s, &sub_thread)
}

/// `subagents_of(s)`, all of them.
pub fn subagents_all(s: &Obj) -> Vec<Obj> {
    sturnus_transcripts::subagents_all(s, &sub_thread)
}

// ---------- an error, as the Python's `except` clauses sort it ----------

/// `except (sqlite3.Error, OSError)`: whether an error is the record's or the system's, which the deck gets past
/// (the page still shows what runs), and not a fault of the program.
pub fn record_trouble(e: &anyhow::Error) -> bool {
    let name = sturnus_store::py::name_of(e);
    e.downcast_ref::<std::io::Error>().is_some()
        || e.downcast_ref::<rusqlite::Error>().is_some()
        || matches!(
            name.as_str(),
            "OperationalError"
                | "IntegrityError"
                | "DatabaseError"
                | "ProgrammingError"
                | "DataError"
                | "InterfaceError"
                | "InternalError"
                | "NotSupportedError"
                | "OSError"
                | "FileNotFoundError"
                | "PermissionError"
                | "FileExistsError"
                | "IsADirectoryError"
                | "NotADirectoryError"
                | "TimeoutError"
                | "ConnectionError"
                | "BrokenPipeError"
                | "ConnectionResetError"
                | "ConnectionRefusedError"
                | "BlockingIOError"
        )
}

/// `repr(e)` of an error, as far as it can be told: `Name('its words')`; an error of the system with its number,
/// `FileNotFoundError(2, 'No such file or directory')` (the file it was about is in `str()` and not in `repr()`).
pub fn repr_of(e: &anyhow::Error) -> String {
    if sturnus_mail::is_value_error(e) {
        return format!("ValueError({})", py::repr_str(&py::str_of(e)));
    }
    if let Some(n) = e
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error)
    {
        let io = std::io::Error::from_raw_os_error(n);
        return format!(
            "{}({n}, {})",
            py::os_error_kind(&io),
            py::repr_str(&py::strerror(n))
        );
    }
    let (name, words) = (sturnus_store::py::name_of(e), py::str_of(e));
    if name == "KeyError" {
        // (`str()` of a KeyError is its key's repr already: `KeyError('choices')`)
        return format!("{name}({words})");
    }
    // (one raised by its Python name with OSError's words, `[Errno 2] No such file or directory: 'x'`)
    if let Some(n) = words
        .strip_prefix("[Errno ")
        .and_then(|rest| rest.split_once("] "))
        .and_then(|(n, _)| n.parse::<i32>().ok())
        .filter(|_| name.ends_with("Error"))
    {
        return format!("{name}({n}, {})", py::repr_str(&py::strerror(n)));
    }
    format!("{name}({})", py::repr_str(&words))
}

/// A file read whole, when it is a plain file of its own of at most CAP bytes: for what any session may have left in
/// a folder the deck looks into. Opened once, without following a link and without waiting (a pipe would hold the
/// reader), and judged by what was opened, not by what a look at the path said a moment before; never more than CAP
/// bytes are taken, whatever the file grows to meanwhile. None for anything else.
pub fn read_own(path: &std::path::Path, cap: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > cap {
        return None;
    }
    let mut b = Vec::new();
    f.take(cap + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= cap).then_some(b)
}

#[cfg(test)]
mod read_own_tests {
    use super::read_own;

    #[test]
    fn only_a_plain_file_of_its_own_within_the_cap_is_read() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        std::fs::write(p("small"), b"twelve bytes").unwrap();
        assert_eq!(
            read_own(&p("small"), 12).as_deref(),
            Some(&b"twelve bytes"[..])
        );
        // (a byte more than may be; nothing there; a folder)
        assert_eq!(read_own(&p("small"), 11), None);
        assert_eq!(read_own(&p("none"), 100), None);
        std::fs::create_dir(p("dir")).unwrap();
        assert_eq!(read_own(&p("dir"), 100), None);
        // (by way of another name: not opened, though what it leads to could be)
        std::os::unix::fs::symlink(p("small"), p("link")).unwrap();
        assert_eq!(read_own(&p("link"), 100), None);
        // (a pipe nobody writes to: it is not waited for)
        let fifo = std::ffi::CString::new(p("pipe").to_string_lossy().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let began = std::time::Instant::now();
        assert_eq!(read_own(&p("pipe"), 100), None);
        assert!(began.elapsed().as_secs() < 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn git_takes_no_lock_it_can_do_without() {
        let d = tempfile::tempdir().unwrap();
        let asks = ["-c", "alias.asks=!printenv GIT_OPTIONAL_LOCKS", "asks"];
        let said = git(d.path().to_str().unwrap(), &asks);
        assert_eq!(said.as_deref(), Some("0"));
    }

    /// (each as Python 3.9 says `repr(e)` of the same error)
    #[test]
    fn an_error_s_repr_is_the_python_s() {
        let io = |n: i32| anyhow::Error::from(std::io::Error::from_raw_os_error(n));
        assert_eq!(
            repr_of(&io(libc::ENOENT)),
            "FileNotFoundError(2, 'No such file or directory')"
        );
        assert_eq!(
            repr_of(&io(libc::ENOTDIR)),
            "NotADirectoryError(20, 'Not a directory')"
        );
        assert_eq!(repr_of(&io(libc::EIO)), "OSError(5, 'Input/output error')");
        assert_eq!(
            repr_of(&io(libc::ESRCH)),
            "ProcessLookupError(3, 'No such process')"
        );
        // (raised by its name, with the file it was about: the file is not in the repr)
        let e = py::raise(
            "FileExistsError",
            "[Errno 17] File exists: '/made/up'".to_string(),
        );
        assert_eq!(repr_of(&e), "FileExistsError(17, 'File exists')");
        assert_eq!(
            repr_of(&py::raise("OSError", "plain words".to_string())),
            "OSError('plain words')"
        );
        assert_eq!(
            repr_of(&py::raise("KeyError", "'k'".to_string())),
            "KeyError('k')"
        );
        assert_eq!(
            repr_of(&py::raise("ValueError", "its \"q\"".to_string())),
            "ValueError('its \"q\"')"
        );
    }

    fn obj(v: Value) -> Obj {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn how_a_session_stands_is_what_its_own_program_says() {
        let idle = obj(json!({"state": "idle", "loc": {"pane": "1"}}));
        let asking = obj(
            json!({"state": "working", "tool": "AskUserQuestion", "tool_at": 5, "tool_end": 3, "loc": {"pane": "1"}}),
        );
        let answered = obj(
            json!({"state": "working", "tool": "AskUserQuestion", "tool_at": 5, "tool_end": 6}),
        );
        assert_eq!(
            (at_menu(&idle), at_menu(&asking), at_menu(&answered)),
            (false, true, false)
        );
        assert_eq!(
            (
                needs_person(&asking),
                needs_person(&obj(json!({"state": "waiting"})))
            ),
            (true, true)
        );
        assert_eq!(standing(&idle), ("idle", "idle"));
        // (its turn over and what it started going on: at work, and for those who wait for its turn, stopped)
        let back = obj(json!({"state": "idle", "busy_back": true}));
        assert_eq!(standing(&back), ("working", "working"));
        assert_eq!(turn_standing(&back).0, "idle");
        assert!(turn_standing(&back).1.contains("in the background"));
        // (a prompt goes before it)
        let mut asks = asking.clone();
        asks.insert("busy_back".into(), true.into());
        assert_eq!(standing(&asks).0, "waiting");
        assert_eq!(standing(&asking), ("waiting", "waits on the person"));
        assert_eq!(
            standing(&obj(json!({"state": "idle", "stale": true}))),
            ("quiet", "quiet for a day")
        );
        assert_eq!(
            standing(&obj(json!({"state": "ended"}))),
            ("ended", "exited")
        );
        assert_eq!(
            standing(&obj(json!({"state": "working"}))),
            ("working", "working")
        );
        assert_eq!(
            (
                say_how(&idle),
                say_how(&asking),
                say_how(&answered),
                say_how(&obj(json!({"state": "gone", "loc": 1})))
            ),
            ("type", "menu", "mail", "gone")
        );
    }

    #[test]
    fn names_and_lines_as_the_page_writes_them() {
        assert_eq!(one_line(&json!("  一\n二\u{1f}  三  "), 4), "一 二 ");
        assert_eq!(
            (
                one_line(&Value::Null, 5),
                one_line(&json!(0), 5),
                one_line(&json!(12), 5)
            ),
            ("".into(), "".into(), "12".into())
        );
        assert_eq!(ws_name("/home/someone/software/workspace"), "software");
        assert_eq!(ws_name("/home/someone/Projects/app"), "app");
        assert_eq!(ws_name("/src"), "src"); // (the one above is the root: its own name stands)
        let home = paths::home().to_string_lossy().into_owned();
        assert_eq!(ws_name(&format!("{home}/code")), "code"); // (the one above is the home folder)
        assert_eq!(
            (
                tilde(&home),
                tilde(&format!("{home}/a/b")),
                tilde(&format!("{home}x/a")),
                tilde("/etc")
            ),
            (
                "~".into(),
                "~/a/b".into(),
                format!("{home}x/a"),
                "/etc".into()
            )
        );
        assert_eq!(
            (
                ago_text(now() - 30.0),
                ago_text(now() - 600.0),
                ago_text(now() - 7300.0),
                ago_text(now() - 200000.0)
            ),
            (
                "刚才".into(),
                "10 分钟前".into(),
                "2 小时前".into(),
                "2 天前".into()
            )
        );
    }

    #[test]
    fn git_answers_or_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_string_lossy().into_owned();
        assert_eq!(git(&d, &["rev-parse", "--show-toplevel"]), None);
        assert_eq!(run(["git", "init", "-q", "-b", "main", &d]).returncode, 0);
        assert!(
            git(&d, &["rev-parse", "--show-toplevel"]).is_some_and(|top| top.ends_with(
                &dir.path()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            ))
        );
        assert!(boot_time() > 0.0 && boot_time() < now());
    }
}
