//! terms - the terminals sessions run in: Zellij and tmux, and the ways a session gets one. (A port of terms.py.)
//!
//! Everything sturnus asks of a terminal goes through here, by a pane's place:
//!
//! ```text
//!     {'mux': 'zellij' | 'tmux', 'session': <group>, 'pane': <id>, 'sock': <tmux server socket>}
//! ```
//!
//! A group is a Zellij session (its name) or a tmux session ("tmux:<name>"). The deck finds where an agent runs
//! (place_of), types into it (type_in; type_seen where it types on its own, and presses Enter only once it has read
//! its words back), reads it (pane_screen), shows it in the page (term_argv), brings a terminal to
//! it (go_to, and enter for `sturnus open`), and asks whether it is still there (there).
//!
//! How a session GETS its terminal is one of the ways at the end of this file: a tab in a Zellij group, a window in a
//! tmux group, a tmux session of its own. A session outlasts its terminals (kept.py), so the way can be changed at any
//! time: the next terminal a session is given is opened the new way, and nothing is moved. Another way is one more
//! class here.
//!
//! The Python keeps what it was set up with (`setup(A, tx, config, CACHE, WASM, VERSION)`) and what it learns (tmux's
//! sockets, which Zellij servers are this deck's, what was let into a Zellij a moment ago) in module globals; here
//! they are one `Terms`, made by `setup()` and shared (`Arc<Terms>`). Its functions keep the Python's names.
//! The words shown go by `sturnus_base::tx`; what amail knows of processes (`A`) is `sturnus_base::procs`, behind
//! the `Procs` trait so that a test can put a table of its own in its place, as the Python's tests put theirs.

pub mod anew;
pub mod bridge;
pub mod echo;
pub mod run;
mod tmux;
mod ways;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::lang::{Lang, lang_now};
use sturnus_base::py::{self, expanduser, realpath, strip, truthy};
use sturnus_base::{now, py_slice};

pub use anew::{Line, Stands, input_line};
pub use echo::Echo;
pub use run::{Env, Ran, which};
pub use tmux::{Tmux, TmuxClient};
pub use ways::{TmuxOwn, TmuxWindow, WAYS, Way, ZellijTab, way, way_named};

/// What amail knows of processes (the Python's `A`): `sturnus_base::procs`, or a test's table in its place.
pub trait Procs: Send + Sync {
    fn pids(&self) -> Vec<i64>;
    /// (command name, parent pid, start time).
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)>;
    fn proc_args(&self, pid: i64) -> Option<Vec<String>>;
    fn proc_env(&self, pid: i64) -> HashMap<String, String>;
    fn proc_cwd(&self, pid: i64) -> Option<String>;
    fn proc_exe(&self, pid: i64) -> String;
    fn proc_nfiles(&self, pid: i64) -> Option<i64>;
    fn proc_nofile(&self, pid: i64) -> Option<i64>;
    /// (pid, command name) of each ancestor, nearest first.
    fn ancestors(&self, pid: Option<i64>) -> Vec<(i64, String)>;
    /// Whether what is typed in its terminal goes to it (`procs::in_front`); None: not known.
    fn in_front(&self, _pid: i64) -> Option<bool> {
        None
    }
    /// `A.MAC`.
    fn mac(&self) -> bool;
}

/// The processes of this machine, as amail reads them.
pub struct RealProcs;

impl Procs for RealProcs {
    fn pids(&self) -> Vec<i64> {
        sturnus_base::procs::pids()
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        sturnus_base::procs::proc(pid)
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        sturnus_base::procs::proc_args(pid)
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        sturnus_base::procs::proc_env(pid)
    }
    fn proc_cwd(&self, pid: i64) -> Option<String> {
        sturnus_base::procs::proc_cwd(pid)
    }
    fn proc_exe(&self, pid: i64) -> String {
        sturnus_base::procs::proc_exe(pid)
    }
    fn proc_nfiles(&self, pid: i64) -> Option<i64> {
        sturnus_base::procs::proc_nfiles(pid)
    }
    fn proc_nofile(&self, pid: i64) -> Option<i64> {
        sturnus_base::procs::proc_nofile(pid)
    }
    fn ancestors(&self, pid: Option<i64>) -> Vec<(i64, String)> {
        sturnus_base::procs::ancestors(pid)
    }
    fn in_front(&self, pid: i64) -> Option<bool> {
        sturnus_base::procs::in_front(pid)
    }
    fn mac(&self) -> bool {
        sturnus_base::procs::MAC
    }
}

/// How a program is run: `run()` (the Python's tests put their own in its place, and so do these).
pub type RunFn = dyn Fn(&[String], u64, Option<&Env>) -> Ran + Send + Sync;

/// The settings as they are now (the deck's `config()`).
pub type ConfigFn = dyn Fn() -> Value + Send + Sync;

/// What became of words the deck typed into a pane on its own (`Terms::type_seen`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    /// They stood alone on a line of it, and Enter was pressed after them.
    Sent,
    /// They went in beside something else (a draft, a search field), and as many backspaces took them out again
    /// (false: those could not be sent, or the screen read after them shows the words still). No Enter.
    Mixed(bool),
    /// They did not show (a menu or a notice took the keys): nothing more was sent.
    NotShown,
    /// Nothing was typed: the screen could not be read, or this terminal cannot do every step.
    Unseen,
    /// They stand alone on a line of it, and the Enter after them could not be sent: they stand there, unsent.
    Unsent,
    /// The words could not be sent.
    Failed,
}

/// How long the screen is read again after typing, at most, for the words to show (seconds); and how often.
pub const ECHO_WAIT: f64 = 2.0;
pub const ECHO_EVERY: f64 = 0.15;

/// A pane's place: `{'mux': 'zellij' | 'tmux', 'session': <group>, 'pane': <id>, 'sock': <tmux server socket>}`.
/// A pane of "" is none (the browser's terminal opened on a group, wherever it stands).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loc {
    pub mux: String,
    pub session: String,
    pub pane: String,
    pub sock: Option<String>,
}

impl Loc {
    pub fn zellij(session: &str, pane: &str) -> Loc {
        Loc {
            mux: "zellij".into(),
            session: session.into(),
            pane: pane.into(),
            sock: None,
        }
    }

    /// The place as the Python's dict: `sock` only where there is one.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("mux".into(), json!(self.mux));
        m.insert("session".into(), json!(self.session));
        m.insert("pane".into(), json!(self.pane));
        if let Some(s) = &self.sock {
            m.insert("sock".into(), json!(s));
        }
        Value::Object(m)
    }

    /// A place kept as a dict (`mux`, `session`, `pane`, `sock`); None for what is no dict.
    pub fn from_value(v: &Value) -> Option<Loc> {
        let o = v.as_object()?;
        let s = |k: &str| o.get(k).filter(|x| !x.is_null()).map(py::py_str);
        Some(Loc {
            mux: s("mux").unwrap_or_default(),
            session: s("session").unwrap_or_default(),
            pane: s("pane").unwrap_or_default(),
            sock: s("sock"),
        })
    }

    fn sock(&self) -> &str {
        self.sock.as_deref().unwrap_or("")
    }
}

/// A process of interest, as `procs()` lists them: `{'pid', 'comm', 'args', 'start'}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: i64,
    pub comm: String,
    pub args: Vec<String>,
    pub start: f64,
}

/// A terminal attached to a Zellij session: `{'pid', 'session', 'via', 'start'}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Client {
    pub pid: i64,
    pub session: String,
    pub via: String,
    pub start: f64,
}

/// Whether a Zellij has room for one more client or tab: `{'ok', 'held', 'limit', 'need'}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub ok: bool,
    pub held: i64,
    pub limit: Option<i64>,
    pub need: i64,
}

/// A tmux server's panes as read a moment ago: (when, pane -> session).
pub(crate) type PanesRead = (f64, HashMap<String, String>);

/// The module's state: what it was set up with, and what it keeps between calls.
pub struct Terms {
    /// `A`: what amail knows of processes.
    pub a: Arc<dyn Procs>,
    config: Arc<ConfigFn>,
    /// `CACHE`: the deck's cache folder.
    pub cache: PathBuf,
    /// `WASM`: the plugin's file.
    pub wasm: PathBuf,
    /// `VERSION`.
    pub version: String,
    runner: Arc<RunFn>,
    pub(crate) tmux_socks: Mutex<BTreeSet<String>>,
    pub(crate) tmux_cache: Mutex<HashMap<String, PanesRead>>,
    /// `_zj_ours`: (pid, when it started) of a Zellij server -> whether it is of this deck's Zellij: the same socket folder.
    zj_ours: Mutex<HashMap<(i64, u64), bool>>,
    /// `ROOM`, the lock, holding `ROOM_TAKEN`: session -> [(when, files)]: what was let in a moment ago, its plugins
    /// maybe not loaded yet.
    room: Mutex<HashMap<String, Vec<(f64, i64)>>>,
    plugin_v: OnceLock<String>,
    default_lang: OnceLock<String>,
}

/// `setup(amail, say, conf, cache, wasm, version)`: the module made ready with the deck's things. (`say` is
/// `sturnus_base::tx`, and amail's process helpers `sturnus_base::procs`.)
pub fn setup(
    config: Arc<ConfigFn>,
    cache: impl Into<PathBuf>,
    wasm: impl Into<PathBuf>,
    version: &str,
) -> Terms {
    Terms {
        a: Arc::new(RealProcs),
        config,
        cache: cache.into(),
        wasm: wasm.into(),
        version: version.into(),
        runner: Arc::new(run::run),
        tmux_socks: Mutex::new(BTreeSet::new()),
        tmux_cache: Mutex::new(HashMap::new()),
        zj_ours: Mutex::new(HashMap::new()),
        room: Mutex::new(HashMap::new()),
        plugin_v: OnceLock::new(),
        default_lang: OnceLock::new(),
    }
}

/// The words in the language of the request (`tx` with words made for the occasion).
fn tx(zh: String, en: String) -> String {
    if lang_now() == Lang::En { en } else { zh }
}

/// `os.environ.get(k)`.
fn env_get(k: &str) -> Option<String> {
    std::env::var_os(k).map(|v| v.to_string_lossy().into_owned())
}

/// `os.environ.get(k) or ''` as a truth: set and not empty.
fn env_set(k: &str) -> Option<String> {
    env_get(k).filter(|v| !v.is_empty())
}

/// `s.strip()[:n]`.
fn cut(s: &str, n: usize) -> String {
    py_slice(strip(s), 0, n).to_string()
}

fn uid() -> u32 {
    // SAFETY: getuid cannot fail.
    unsafe { libc::getuid() }
}

fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn sleep(s: f64) {
    std::thread::sleep(Duration::from_secs_f64(s));
}

/// `os.urandom(n).hex()`.
fn hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `os.path.join(a, b)`.
fn pjoin(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

/// `os.path.basename(p)`.
fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// `os.path.dirname(p)`.
fn dirname(p: &str) -> &str {
    match p.rfind('/') {
        None => "",
        Some(i) => {
            let head = &p[..=i];
            let t = head.trim_end_matches('/');
            if t.is_empty() { head } else { t }
        }
    }
}

// ---------- what a terminal gives the programs in it ----------

/// Where the deck itself runs, if in a terminal: not where a new one is.
pub const HERE_ONLY: [&str; 5] = [
    "ZELLIJ",
    "ZELLIJ_SESSION_NAME",
    "ZELLIJ_PANE_ID",
    "TMUX",
    "TMUX_PANE",
];
/// What a pane of Zellij is: an agent started in one is told so, whatever its session was made with.
pub const PANE_TERM: [&str; 2] = ["TERM=xterm-256color", "COLORTERM=truecolor"];

/// The browser's own tmux sessions, grouped with an agent's: not groups of their own.
pub const WEB_TMUX: &str = "deck-web-";

/// How many of the plugin's instances are asked in turn, by their client's number, where no terminal is attached to a
/// Zellij: it gives a new client the next number after the highest there, so these stay low; one that is not there
/// answers in some milliseconds.
const INSTANCES: u32 = 32;

/// Words after which a `zellij` process is a command, not a terminal: it does its thing and is gone.
pub const ZJ_COMMANDS: &[&str] = &[
    "action",
    "pipe",
    "run",
    "edit",
    "plugin",
    "kill-session",
    "k",
    "delete-session",
    "d",
    "kill-all-sessions",
    "ka",
    "delete-all-sessions",
    "da",
    "list-sessions",
    "ls",
    "list-aliases",
    "la",
    "setup",
    "web",
    "watch",
    "subscribe",
    "convert-config",
    "convert-layout",
    "convert-theme",
    "-h",
    "--help",
    "-V",
    "--version",
];

/// A group's or a session's name as Zellij and tmux take it.
pub static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[A-Za-z0-9][A-Za-z0-9_.-]{0,40})$").unwrap());

/// Programs a sandbox puts between an agent and the shell it runs a command in.
const SANDBOXES: &[&str] = &["bwrap", "sandbox-exec", "codex-linux-san"];

/// A command an agent has running (`Terms::commands_of`).
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub pid: i64,
    /// The agent's process it runs under.
    pub agent: i64,
    pub start: f64,
    /// As it was given, whole.
    pub cmd: String,
    /// The Codex thread it is of; '' under Claude Code, whose process has one session.
    pub thread: String,
}

static BG_CMD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\beval '((?:[^']|'\\'')*)'").unwrap());
static LOCALE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:([a-z]{2})(?:[-_][A-Za-z]+)*?_([A-Z]{2})(?:@.*)?)$").unwrap()
});
static CLIENT_PANE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\d+\s+terminal_(\d+)").unwrap());
static CLIENT_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(\d+)\s").unwrap());
static CLIENT_BOTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^(\d+)\s+terminal_(\d+)").unwrap());
static NOT_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Za-z0-9_.-]+").unwrap());

/// How terminal programs are named, by the command name of their process.
pub const TERMS: &[(&str, &str)] = &[
    ("gnome-terminal-server", "GNOME 终端"),
    ("kgx", "GNOME Console"),
    ("ptyxis-agent", "Ptyxis"),
    ("konsole", "Konsole"),
    ("xterm", "xterm"),
    ("alacritty", "Alacritty"),
    ("kitty", "kitty"),
    ("wezterm-gui", "WezTerm"),
    ("foot", "foot"),
    ("terminator", "Terminator"),
    ("tilix", "Tilix"),
    ("xfce4-terminal", "Xfce 终端"),
    ("mate-terminal", "MATE 终端"),
    ("urxvt", "urxvt"),
    ("st", "st"),
    ("ghostty", "Ghostty"),
    ("Terminal", "终端"),
    ("iTerm2", "iTerm2"),
    ("WezTerm", "WezTerm"),
    ("Alacritty", "Alacritty"),
    ("Warp", "Warp"),
];

fn terms_name(comm: &str) -> Option<&'static str> {
    TERMS.iter().find(|(k, _)| *k == comm).map(|(_, v)| *v)
}

/// `kdl(s)`: a string as KDL writes one.
pub fn kdl(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

/// A group's name from a workspace's: what Zellij and tmux take (letters, digits, _ . -).
pub fn slug(name: &str, fallback: &str) -> String {
    let s = NOT_NAME.replace_all(name, "-");
    let s = s.trim_matches(|c| c == '-' || c == '.' || c == '_');
    let s = py_slice(s, 0, 30);
    if !s.is_empty() && NAME.is_match(s) {
        s.to_string()
    } else {
        fallback.to_string()
    }
}

/// The Zellij session a `zellij` process (its words, A) is a terminal attached to, or None: `zellij a|attach [-c|-f]
/// NAME`, and `zellij -s|--session NAME` (the session made from a terminal, which stays attached to it: how the person
/// opens one in Ghostty). Not `attach --create-background` (made with nobody attached) nor `--session NAME action ...`
/// and the like (a command).
pub fn client_session(a: &[String]) -> Option<String> {
    if a.len() < 3 {
        return None;
    }
    let (name, others): (&String, Vec<&String>) = if a[1] == "a" || a[1] == "attach" {
        let rest = &a[2..];
        let i = rest.iter().position(|x| !x.starts_with('-'))?;
        if rest.iter().any(|x| x == "-b" || x == "--create-background") {
            return None;
        }
        (&rest[i], rest[..i].iter().chain(&rest[i + 1..]).collect())
    } else {
        let i = (1..a.len() - 1).find(|&k| a[k] == "-s" || a[k] == "--session")?;
        (&a[i + 1], a[1..i].iter().chain(&a[i + 2..]).collect())
    };
    // (a session may be called "web": only the other words say what it is)
    if others.iter().any(|x| ZJ_COMMANDS.contains(&x.as_str())) {
        None
    } else {
        Some(name.clone())
    }
}

/// The folders kept by Zellij for a session found by `zellij_saved`: `root/*/session_info/<group>`.
fn saved_under(root: &str, group: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !e.path().is_dir() {
            continue; // (glob's `*`: no hidden names, and only folders on the way)
        }
        let d = pjoin(&pjoin(&pjoin(root, &name), "session_info"), group);
        if Path::new(&d).is_dir() {
            out.push(d);
        }
    }
    out
}

/// `shutil.copytree(src, dst)`: DST made (it must not be there yet) and everything in SRC copied into it, links
/// followed; what could not be copied is an error, after the rest was.
fn copytree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst.parent().unwrap_or(Path::new("/")))?;
    std::fs::create_dir(dst)?;
    let mut first_err = None;
    for e in std::fs::read_dir(src)? {
        let r = (|| -> std::io::Result<()> {
            let e = e?;
            let from = e.path();
            let to = dst.join(e.file_name());
            if from.is_dir() {
                copytree(&from, &to)
            } else {
                std::fs::copy(&from, &to).map(|_| ())
            }
        })();
        if let Err(e) = r {
            first_err.get_or_insert(e);
        }
    }
    if let Ok(m) = std::fs::metadata(src) {
        let _ = std::fs::set_permissions(dst, m.permissions());
    }
    first_err.map_or(Ok(()), Err)
}

impl Terms {
    /// A stand-in for what amail knows of processes (tests).
    pub fn with_procs(mut self, a: Arc<dyn Procs>) -> Terms {
        self.a = a;
        self
    }

    /// A stand-in for `run()` (tests).
    pub fn with_run(mut self, f: Arc<RunFn>) -> Terms {
        self.runner = f;
        self
    }

    /// `config()`.
    pub fn config(&self) -> Value {
        (self.config)()
    }

    /// `run(argv, timeout=10, env=…)`.
    pub fn run(&self, argv: &[String], timeout: u64, env: Option<&Env>) -> Ran {
        (self.runner)(argv, timeout, env)
    }

    // ---------- what a terminal gives the programs in it ----------

    /// The locale a terminal window gives its programs, for a deck that runs with none: on a Mac, the system's own.
    pub fn default_lang(&self) -> String {
        self.default_lang
            .get_or_init(|| {
                if !cfg!(target_os = "macos") {
                    return "C.UTF-8".into();
                }
                let r = self.run(&sv(&["defaults", "read", "-g", "AppleLocale"]), 5, None);
                if let Some(m) = LOCALE.captures(strip(&r.stdout)) {
                    let l = format!("{}_{}.UTF-8", &m[1], &m[2]);
                    if Path::new(&format!("/usr/share/locale/{l}")).is_dir() {
                        return l;
                    }
                }
                "en_US.UTF-8".into()
            })
            .clone()
    }

    /// The environment of a terminal, as a terminal window gives it. The deck runs as a background service, with no
    /// TERM, COLORTERM or LANG; a Zellij session it made with that environment passed it on to every program in its
    /// panes, and they all took the terminal for one without colours (2026-12-03: `software`, made again by the deck
    /// after a crash, where Claude Code drew its words and its status line in no colour, while the sessions opened by
    /// hand in Ghostty were as always). A session the deck makes, and the browser's terminal, are given this. The
    /// deck's own socket folders (ZELLIJ_SOCKET_DIR, TMUX_TMPDIR) are kept: a terminal of a deck tried on its own
    /// folders reaches only them.
    pub fn term_env(&self, more: &[(&str, &str)]) -> Env {
        let mut env: Env = std::env::vars_os()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
            .filter(|(k, _)| !HERE_ONLY.contains(&k.as_str()))
            // (nor is a session that opens one, by `sturnus open`, what will run there. A server keeps for good what it
            // is started with, and gives it to every window of every group. Fixed after 0.62.0)
            .filter(|(k, _)| !sturnus_base::procs::MARKS.contains(&k.as_str()))
            .collect();
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        let has = |k: &str| env.get(k).is_some_and(|v| !v.is_empty());
        if !(has("LC_ALL") || has("LANG")) {
            env.insert("LANG".into(), self.default_lang());
        }
        for (k, v) in more {
            env.insert(k.to_string(), v.to_string());
        }
        env
    }

    /// Where Zellij keeps what it saves of its sessions, to bring one back that ended: its cache folder.
    pub fn zellij_cache_roots(&self) -> Vec<String> {
        let home = expanduser("~");
        if cfg!(target_os = "macos") {
            return vec![pjoin(
                &pjoin(&pjoin(&home, "Library"), "Caches"),
                "org.Zellij-Contributors.Zellij",
            )];
        }
        let base = env_set("XDG_CACHE_HOME").unwrap_or_else(|| pjoin(&home, ".cache"));
        vec![pjoin(&base, "zellij")]
    }

    /// The folders where Zellij keeps a session of this name that ended (its layout, to bring it back with).
    pub fn zellij_saved(&self, group: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .zellij_cache_roots()
            .iter()
            .flat_map(|r| saved_under(r, group))
            .collect();
        out.sort();
        out
    }

    /// Before the deck makes a group in the background: a Zellij session of that name that ended (a crash, a restart
    /// of the machine) is not brought back. `zellij attach --create-background` brings back its layout as last saved,
    /// every tab's command held until Enter is pressed in it: tabs with nothing running, while the agents that ran
    /// there are taken up by the deck in tabs of its own (2026-12-03: nine such tabs in `software`, each one empty in
    /// the browser's terminal). What Zellij saved is copied into the deck's cache first, then Zellij is told to forget
    /// it (`delete-session` with no --force: it refuses a session that runs). Returns where the copy is, or ''. A deck
    /// to try things on (STURNUS_DRY) forgets nothing; nor is anything forgotten that could not be copied.
    pub fn set_aside_saved(&self, group: &str) -> String {
        let found = if env_set("STURNUS_DRY").is_some() {
            vec![]
        } else {
            self.zellij_saved(group)
        };
        if found.is_empty() {
            return String::new();
        }
        let t = sturnus_base::py::localtime(now());
        let stamp = format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            t.year, t.mon, t.mday, t.hour, t.min, t.sec
        );
        let dest = self
            .cache
            .join("zellij-saved")
            .join(format!("{group}-{stamp}"));
        let dest = dest.to_string_lossy().into_owned();
        for (i, d) in found.iter().enumerate() {
            let to = if i == 0 {
                dest.clone()
            } else {
                format!("{dest}-{i}")
            };
            if copytree(Path::new(d), Path::new(&to)).is_err() {
                return String::new();
            }
        }
        let r = self.run(
            &sv(&["zellij", "delete-session", group]),
            10,
            Some(&self.term_env(&[])),
        );
        if r.returncode == 0 {
            dest
        } else {
            String::new()
        }
    }

    // ---------- processes and Zellij ----------

    pub fn procs(&self) -> Vec<Proc> {
        let mut out = Vec::new();
        for pid in self.a.pids() {
            let Some(p) = self.a.proc(pid) else { continue };
            if !["claude", "codex", "zellij"].contains(&p.0.as_str()) {
                continue;
            }
            if let Some(args) = self.a.proc_args(pid) {
                out.push(Proc {
                    pid,
                    comm: p.0,
                    args,
                    start: p.2,
                });
            }
        }
        out
    }

    /// What Claude Code sessions left running in the background (a command, a Monitor) once their turn was over: {its
    /// process: [the command as it was given, ...]}, for the processes PARENTS. Each is a shell of its own under the
    /// agent, started from one of Claude Code's shell snapshots; an MCP server it runs is not one of them. (In the order
    /// first met, as the Python's dict.)
    pub fn bg_shells(&self, parents: &[i64]) -> Vec<(i64, Vec<String>)> {
        let want: HashSet<i64> = parents.iter().copied().filter(|&p| p != 0).collect();
        let mut out: Vec<(i64, Vec<String>)> = Vec::new();
        if want.is_empty() {
            return out;
        }
        for pid in self.a.pids() {
            let Some(p) = self.a.proc(pid) else { continue };
            if !want.contains(&p.1) || !["zsh", "bash", "sh"].contains(&p.0.as_str()) {
                continue;
            }
            let args = self.a.proc_args(pid).unwrap_or_default();
            let line = args.join(" ");
            if !line.contains("/shell-snapshots/") {
                continue;
            }
            let raw = match BG_CMD.captures(&line) {
                Some(m) => m[1].replace("'\\''", "'"),
                None => args.last().cloned().unwrap_or_default(),
            };
            let cmd = py::split(&raw).join(" ");
            let cmd = py_slice(&cmd, 0, 200).to_string();
            match out.iter_mut().find(|(k, _)| *k == p.1) {
                Some((_, v)) => v.push(cmd),
                None => out.push((p.1, vec![cmd])),
            }
        }
        out
    }

    /// The commands agents have running: under each Claude Code process of CLAUDE the shells its Bash tool and its
    /// Monitors run in (as `bg_shells`, the command whole), and under each Codex process of CODEX what its threads run.
    /// Whether an agent waits for one or left it running is not to be seen here.
    ///
    /// Codex runs one program for several threads: a command is told to be a thread's by the `CODEX_THREAD_ID` Codex
    /// gives it (not to the MCP servers it runs). macOS lets the environment of a program of its own (`/bin/zsh`) not be
    /// read: there it is that of what the shell runs. One whose thread is not to be read is left out.
    pub fn commands_of(&self, claude: &[i64], codex: &[i64]) -> Vec<Command> {
        if claude.is_empty() && codex.is_empty() {
            return vec![];
        }
        let table: Vec<(i64, (String, i64, f64))> = self
            .a
            .pids()
            .into_iter()
            .filter_map(|pid| Some((pid, self.a.proc(pid)?)))
            .collect();
        let mut kids: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, (_, p)) in table.iter().enumerate() {
            kids.entry(p.1).or_default().push(i);
        }
        let of = |pid: i64| kids.get(&pid).map(Vec::as_slice).unwrap_or(&[]);
        let shell = |comm: &str| ["zsh", "bash", "sh"].contains(&comm);
        // (what stands directly under an agent, a sandbox's program looked through)
        let under = |agent: i64| -> Vec<usize> {
            let (mut out, mut look) = (vec![], of(agent).to_vec());
            for _ in 0..3 {
                let (walls, own): (Vec<usize>, Vec<usize>) = look
                    .into_iter()
                    .partition(|&i| SANDBOXES.contains(&table[i].1.0.as_str()));
                out.extend(own);
                look = walls
                    .iter()
                    .flat_map(|&i| of(table[i].0))
                    .copied()
                    .collect();
            }
            out
        };
        let mut out = vec![];
        for &agent in claude {
            for i in under(agent) {
                let (pid, (comm, _, start)) = &table[i];
                if !shell(comm) {
                    continue;
                }
                let args = self.a.proc_args(*pid).unwrap_or_default();
                let line = args.join(" ");
                if !line.contains("/shell-snapshots/") {
                    continue;
                }
                out.push(Command {
                    pid: *pid,
                    agent,
                    start: *start,
                    cmd: match BG_CMD.captures(&line) {
                        Some(m) => m[1].replace("'\\''", "'"),
                        None => args.last().cloned().unwrap_or_default(),
                    },
                    thread: String::new(),
                });
            }
        }
        let thread = |pid: i64| {
            self.environ(pid)
                .remove("CODEX_THREAD_ID")
                .filter(|t| !t.is_empty())
        };
        for &agent in codex {
            for i in under(agent) {
                let (pid, (comm, _, start)) = &table[i];
                let mut told = thread(*pid);
                let mut look = if shell(comm) { vec![*pid] } else { vec![] };
                for _ in 0..3 {
                    if told.is_some() {
                        break;
                    }
                    look = look
                        .iter()
                        .flat_map(|&p| of(p))
                        .map(|&i| table[i].0)
                        .collect();
                    told = look.iter().find_map(|&p| thread(p));
                }
                let Some(told) = told else { continue };
                let args = self.a.proc_args(*pid).unwrap_or_default();
                // (`zsh -lc COMMAND`; a shell gives a last command its own place, and then it is that program)
                let given = shell(comm)
                    && args
                        .iter()
                        .any(|a| a.starts_with('-') && !a.starts_with("--") && a.ends_with('c'));
                out.push(Command {
                    pid: *pid,
                    agent,
                    start: *start,
                    cmd: match args.last().filter(|_| given) {
                        Some(c) => c.clone(),
                        None => args.join(" "),
                    },
                    thread: told,
                });
            }
        }
        out
    }

    // A group is a Zellij session (its name) or a tmux session ("tmux:<name>"); an agent's place is a pane in it:
    // {'mux': 'zellij' | 'tmux', 'session': <group>, 'pane': <id>, 'sock': <tmux server socket>}.

    pub fn environ(&self, pid: i64) -> HashMap<String, String> {
        self.a.proc_env(pid)
    }

    /// Where a process runs: the innermost multiplexer's pane (tmux started in a Zellij pane is tmux's).
    pub fn place_of(&self, pid: i64) -> Option<Loc> {
        let env = self.environ(pid);
        let set = |k: &str| env.get(k).filter(|v| !v.is_empty());
        if let (Some(t), Some(p)) = (set("TMUX"), set("TMUX_PANE")) {
            return self.tmux().place(t.split(',').next().unwrap_or(""), p);
        }
        let pane = set("ZELLIJ_PANE_ID")?;
        Some(Loc::zellij(
            env.get("ZELLIJ_SESSION_NAME")
                .map(String::as_str)
                .unwrap_or(""),
            pane,
        ))
    }

    /// The place a hook recorded (amail's board): tmux by socket and pane, Zellij by session and pane.
    pub fn place_from(&self, e: &Value) -> Option<Loc> {
        let t = e.get("tmux").unwrap_or(&Value::Null);
        if truthy(t) {
            let s = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            return self.tmux().place(&s("sock"), &s("pane"));
        }
        let z = e.get("zellij").unwrap_or(&Value::Null);
        if !truthy(z) {
            return None;
        }
        let mut loc = Loc::from_value(z)?;
        if z.get("mux").is_none() {
            loc.mux = "zellij".into(); // ({'mux': 'zellij', **z}: a mux of its own would go over it)
        }
        Some(loc)
    }

    pub fn env_of(&self, pid: i64, key: &str) -> Option<String> {
        self.a.proc_env(pid).get(key).cloned()
    }

    /// Whether the agent whose process is PID runs under another agent: a process above it is one an agent starts
    /// things from, by its command name (`sturnus_base::procs::under_in`, asked of this part's processes).
    /// What such a run's environment names (the pane, the deck's marks for a session it started) is its starter's.
    pub fn under_agent(&self, pid: i64) -> bool {
        sturnus_base::procs::under_in(&self.a.ancestors(Some(pid)), pid)
    }

    pub fn cwd_of(&self, pid: i64) -> Option<String> {
        self.a.proc_cwd(pid)
    }

    /// The terminals attached to a Zellij session (see client_session; not the browser's, which the deck runs
    /// itself), newest first.
    pub fn zellij_clients(&self, ps: &[Proc]) -> Vec<Client> {
        let mut out = Vec::new();
        for p in ps {
            let name = if p.comm == "zellij" {
                client_session(&p.args)
            } else {
                None
            };
            let Some(name) = name else { continue };
            if self
                .environ(p.pid)
                .get("STURNUS_TERM")
                .is_some_and(|v| !v.is_empty())
            {
                continue;
            }
            let mut via = "local";
            for (_, pname) in self.a.ancestors(Some(p.pid)) {
                if pname == "sshd" || pname == "sshd-session" {
                    via = "ssh";
                    break;
                }
            }
            out.push(Client {
                pid: p.pid,
                session: name,
                via: via.into(),
                start: p.start,
            });
        }
        out.sort_by(|a, b| {
            b.start
                .partial_cmp(&a.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }

    /// The Zellij sessions that are running, the oldest first: read from the processes, not asked of Zellij. Each
    /// session has a server (`zellij --server <its socket>`, the socket named after the session); one whose server is
    /// gone is no session (one that only waits to be resurrected has none).
    /// Why not `zellij list-sessions`: it connects to every server to see whether it answers. That is a client of every
    /// session every two seconds, killed after five when the machine is slow, and then a list that comes back empty
    /// takes every group off the page for a round. (It was first thought to have ended a Zellij server on 2026-12-03;
    /// measured since, a client that is gone before it is taken does not do that: see docs/operations.md.)
    /// Only the servers of this deck's own Zellij count: those under the socket folder its environment names, or, when
    /// it names none, those that were started with none named either.
    pub fn zellij_sessions(&self, ps: Option<&[Proc]>) -> Vec<String> {
        let here = env_get("ZELLIJ_SOCKET_DIR").unwrap_or_default();
        let mut ps: Vec<Proc> = match ps {
            Some(ps) => ps.to_vec(),
            None => self.procs(),
        };
        ps.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut out: Vec<String> = Vec::new();
        for p in &ps {
            let a = &p.args;
            if p.comm != "zellij" || a.len() < 3 || a[1] != "--server" {
                continue;
            }
            let key = (p.pid, p.start.to_bits());
            let ours = {
                let mut known = self.zj_ours.lock().unwrap();
                if !known.contains_key(&key) {
                    if known.len() > 500 {
                        known.clear();
                    }
                    let v = if !here.is_empty() {
                        realpath(&a[2]).starts_with(&format!("{}/", realpath(&here)))
                    } else {
                        self.environ(p.pid)
                            .get("ZELLIJ_SOCKET_DIR")
                            .is_none_or(|v| v.is_empty())
                    };
                    known.insert(key, v);
                }
                known[&key]
            };
            let name = basename(&a[2]);
            if ours && !name.is_empty() && !out.iter().any(|x| x == name) {
                out.push(name.to_string());
            }
        }
        out
    }

    /// `zj(session, *args, timeout=5)`: a command to one Zellij session.
    pub fn zj(&self, session: &str, args: &[&str], timeout: u64) -> Ran {
        let mut argv = sv(&["zellij", "--session", session]);
        argv.extend(args.iter().map(|s| s.to_string()));
        self.run(&argv, timeout, None)
    }

    pub fn zellij_server(&self, session: &str) -> Option<i64> {
        for p in self.a.pids() {
            if self.a.proc(p).is_some_and(|r| r.0 == "zellij") {
                let a = self.a.proc_args(p).unwrap_or_default();
                if a.len() >= 3 && a[1] == "--server" && basename(&a[2]) == session {
                    return Some(p);
                }
            }
        }
        None
    }

    /// A Zellij server keeps the open-file limit of what starts it, and this service has the system's (macOS: 256),
    /// never a shell's ~/.zshenv. zellij_room() takes zellij_max_files at its word, so a server started from here must
    /// really have it. Read each time, as zellij_room() reads it: the setting can change under a running service. Only
    /// ever raises.
    pub fn raise_file_limit(&self) {
        let v = self
            .config()
            .get("zellij_max_files")
            .cloned()
            .unwrap_or(Value::Null);
        let want = if truthy(&v) {
            match py::int_of(&v) {
                Some(n) => n,
                None => {
                    let why = match &v {
                        Value::String(s) => format!(
                            "invalid literal for int() with base 10: {}",
                            sturnus_base::py::repr_str(s)
                        ),
                        Value::Number(_) => "cannot convert float NaN to integer".into(),
                        other => format!(
                            "int() argument must be a string, a bytes-like object or a number, not '{}'",
                            match other {
                                Value::Array(_) => "list",
                                Value::Object(_) => "dict",
                                _ => "NoneType",
                            }
                        ),
                    };
                    eprintln!("open-file limit left as it is: {why}");
                    return;
                }
            }
        } else {
            0
        };
        let mut lim = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit writes into the struct given.
        if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 {
            let e = std::io::Error::last_os_error();
            eprintln!(
                "open-file limit left as it is: {}",
                run::os_error_text(&e, "").trim_end_matches(": ''")
            );
            return;
        }
        let (soft, hard) = (lim.rlim_cur, lim.rlim_max);
        if want != 0 && soft != libc::RLIM_INFINITY && (soft as i128) < i128::from(want) {
            let want = want.max(0) as u64 as libc::rlim_t;
            let new = libc::rlimit {
                rlim_cur: if hard == libc::RLIM_INFINITY {
                    want
                } else {
                    want.min(hard)
                },
                rlim_max: hard,
            };
            // SAFETY: setrlimit only reads the struct given.
            if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &new) } != 0 {
                // (Python's resource module says EINVAL and EPERM in words of its own)
                let e = std::io::Error::last_os_error();
                let why = match e.raw_os_error() {
                    Some(libc::EINVAL) => "current limit exceeds maximum limit".to_string(),
                    Some(libc::EPERM) => "not allowed to raise maximum limit".to_string(),
                    _ => run::os_error_text(&e, "")
                        .trim_end_matches(": ''")
                        .to_string(),
                };
                eprintln!("open-file limit left as it is: {why}");
            }
        }
    }

    /// Whether a session's Zellij has room for one more client (or tab), as {'ok', 'held', 'limit', 'need'}; None
    /// when its server cannot be read. Every client gets its own copy of each tab's bar plugins, each copy holding a
    /// few files open; a server out of files dies, and every pane in it with it. Called holding ROOM: what it lets in
    /// counts as taken for a few seconds, so two pages opening at once are not both let in. (Here it takes ROOM itself,
    /// for the whole of it, as every caller of the Python's does around it.)
    pub fn zellij_room(&self, session: &str, what: &str) -> Option<Room> {
        let mut taken_all = self.room.lock().unwrap();
        let pid = self.zellij_server(session)?;
        let mut held = self.a.proc_nfiles(pid).filter(|&n| n != 0)?;
        // (Linux tells a process's limit and macOS does not: there it is the setting, else 256, what a server started
        // from a terminal gets, unless the server already holds more, which shows it was raised)
        let set = self
            .config()
            .get("zellij_max_files")
            .filter(|v| truthy(v))
            .and_then(py::int_of)
            .unwrap_or(0);
        let limit = self
            .a
            .proc_nofile(pid)
            .filter(|&n| n != 0)
            .or((set != 0).then_some(set))
            .or((held <= 256).then_some(256));
        let t = now();
        let taken = taken_all.entry(session.to_string()).or_default();
        taken.retain(|x| t - x.0 < 8.0);
        held += taken.iter().map(|x| x.1).sum::<i64>();
        let need = if what == "tab" {
            // (a tab: its bars once for every client)
            8 * (self.clients_of(session).len() as i64).max(1) + 8
        } else {
            // (measured: 58 more files per client of a 7-tab session with a tab bar and a status bar)
            let r = self.zj(session, &["action", "query-tab-names"], 5);
            let tabs = py::splitlines(&r.stdout)
                .iter()
                .filter(|l| !strip(l).is_empty())
                .count() as i64;
            8 * (if tabs == 0 { 1 } else { tabs }) + 8
        };
        let ok = limit.is_none_or(|l| held + need + 16 <= l);
        if ok {
            taken.push((t, need));
        }
        Some(Room {
            ok,
            held,
            limit,
            need,
        })
    }

    /// The pane of a session started with STURNUS_NEW=marker, as Zellij tells it (macOS hides the environment of the
    /// system's own programs, a login shell's among them, so marked() cannot find a shell there).
    pub fn zellij_marked(&self, session: &str, marker: &str) -> Option<Loc> {
        let want = format!("STURNUS_NEW={marker}");
        self.zellij_panes(session)?.iter().find_map(|p| {
            let cmd = p.get("terminal_command").and_then(Value::as_str)?;
            let id = p.get("id").filter(|_| cmd.contains(&want))?;
            Some(Loc::zellij(session, &py::py_str(id)))
        })
    }

    /// The terminals of a Zellij session, as its list tells them; None: it could not be read.
    pub(crate) fn zellij_panes(&self, session: &str) -> Option<Vec<Value>> {
        let r = self.zj(session, &["action", "list-panes", "--json", "--command"], 5);
        let panes: Value = serde_json::from_str(&r.stdout).ok()?;
        if r.returncode != 0 {
            return None;
        }
        let own = |p: &&Value| p.is_object() && !py::truthy(py::get(p, "is_plugin"));
        Some(panes.as_array()?.iter().filter(own).cloned().collect())
    }

    /// Where the session's first client stands: the one its command line moves.
    pub fn focused(&self, session: &str) -> HashSet<String> {
        let r = self.zj(session, &["action", "list-clients"], 5);
        CLIENT_PANE
            .captures_iter(&r.stdout)
            .take(1)
            .map(|m| m[1].to_string())
            .collect()
    }

    /// Bring a pane of a session forward in the terminals attached to it: the command line has no focus-by-id, so
    /// walk the tabs and their panes until the attached client stands on it. ponytail: a walk, O(panes) calls.
    pub fn focus_in(&self, session: &str, pane: &str) -> bool {
        if self.focused(session).contains(pane) {
            return true;
        }
        let r = self.zj(session, &["action", "query-tab-names"], 5);
        let tabs = py::splitlines(&r.stdout)
            .iter()
            .filter(|l| !strip(l).is_empty())
            .count();
        let tabs = if tabs == 0 { 1 } else { tabs };
        for t in 1..=tabs {
            self.zj(session, &["action", "go-to-tab", &t.to_string()], 5);
            let mut seen = HashSet::new();
            for _ in 0..24 {
                let f = self.focused(session);
                if f.contains(pane) {
                    return true;
                }
                let mut k: Vec<&String> = f.iter().collect();
                k.sort();
                let key = k.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");
                if !seen.insert(key) {
                    break;
                }
                self.zj(session, &["action", "focus-next-pane"], 5);
            }
        }
        false
    }

    /// The place of the process started with STURNUS_NEW=marker, once it runs.
    pub fn marked(&self, marker: &str) -> Option<Loc> {
        self.marked_as(marker, |_| true).map(|x| x.1)
    }

    /// `marked`, of a process that IS says is the one that was started, and that process: what that one starts itself
    /// has the mark too, and may go on without it.
    pub fn marked_as(&self, marker: &str, is: impl Fn(i64) -> bool) -> Option<(i64, Loc)> {
        let own = |p: &i64| self.env_of(*p, "STURNUS_NEW").as_deref() == Some(marker) && is(*p);
        let all = self.a.pids().into_iter().filter(own);
        all.filter_map(|p| Some((p, self.place_of(p)?))).next()
    }

    /// (a configuration per build, not per version: Zellij keeps a loaded plugin running, so a new build needs its own
    /// instance, and each new instance may ask for permission in the person's terminal)
    pub fn plugin_v(&self) -> String {
        self.plugin_v
            .get_or_init(|| match std::fs::read(&self.wasm) {
                Ok(b) => {
                    use sha2::Digest;
                    let h = sha2::Sha256::digest(&b);
                    h.iter().map(|x| format!("{x:02x}")).collect::<String>()[..10].to_string()
                }
                Err(_) => self.version.clone(),
            })
            .clone()
    }

    pub fn clients_of(&self, session: &str) -> Vec<String> {
        let r = self.zj(session, &["action", "list-clients"], 5);
        CLIENT_ID
            .captures_iter(&r.stdout)
            .map(|m| m[1].to_string())
            .collect()
    }

    /// (it may type into panes and share the session on the web, which the person allows once per Zellij server.
    /// Zellij runs the plugin once in every client, hands a pipe to each of these instances, and keeps those of the
    /// clients that left while another was there: so one is always named to do it, by default the first client's. With
    /// no client attached nobody says which are left, and they are asked by their numbers until one answers. Fixed
    /// after 0.75.0: none was named then, and each of them typed the words, once for every terminal that had been there
    /// at a time)
    pub fn plugin(&self, session: &str, text: &str, client: Option<&str>) -> Ran {
        let named = match client.filter(|c| !c.is_empty()) {
            Some(c) => Some(c.to_string()),
            None => self.clients_of(session).into_iter().next(),
        };
        // (an instance just launched may be another client's: by then each client has one, and it is asked once more)
        let whom: Vec<String> = match named {
            Some(c) => vec![c.clone(), c],
            None => (1..=INSTANCES).map(|c| c.to_string()).collect(),
        };
        let wasm = format!("file:{}", self.wasm.to_string_lossy());
        let v = format!("v={}", self.plugin_v());
        // (-s: a new instance compiles this build, not Zellij's cached copy of the same path)
        let ask = |c: &str| {
            let said = format!("@{c} {text}");
            let pipe = ["action", "pipe", "-s", "--plugin", &wasm];
            let with = ["--plugin-configuration", &v, "--", &said];
            self.zj(session, &[&pipe[..], &with[..]].concat(), 8)
        };
        // (after a failure, or no answer in time, it may have been done all the same: words are not typed again, which
        // would stand there twice; anything else is as it was when it is done twice, and is asked for once more)
        let twice = !text.starts_with("type ");
        let mut r = Ran::default();
        for c in whom {
            r = ask(&c);
            if r.returncode != 0 && twice {
                r = ask(&c);
            }
            // (the one that does it says so: where nothing was said and all went well, nobody did it)
            if r.returncode != 0 || !strip(&r.stdout).is_empty() {
                break;
            }
        }
        r
    }

    /// Whether the plugin says that it did what it was asked (`plugin`): where nobody answered, nobody did it.
    fn did(r: &Ran) -> bool {
        r.returncode == 0 && r.stdout.contains("ok")
    }

    /// Show the plugin in a session's terminal, so the person can allow it (Zellij's own prompt); the one already
    /// asking is brought forward rather than another opened. It hides itself once answered.
    pub fn ask_grant(&self, session: &str) -> Ran {
        let wasm = format!("file:{}", self.wasm.to_string_lossy());
        let v = format!("v={}", self.plugin_v());
        self.zj(
            session,
            &[
                "action",
                "launch-or-focus-plugin",
                "--floating",
                "--configuration",
                &v,
                &wasm,
            ],
            5,
        )
    }

    /// Whether a terminal (the person's, or the page's) shows this pane now.
    pub fn in_view(&self, loc: &Loc) -> bool {
        if loc.mux == "tmux" {
            let r = self
                .tmux()
                .tm(loc.sock(), &["list-clients", "-F", "#{pane_id}"], 5, None);
            return py::split(&r.stdout).contains(&loc.pane.as_str());
        }
        let r = self.zj(&loc.session, &["action", "list-clients"], 5);
        CLIENT_PANE
            .captures_iter(&r.stdout)
            .any(|m| m[1] == *loc.pane)
    }

    /// How a session outside Zellij and tmux was started, in words: what stands above its process.
    pub fn origin_of(&self, pid: i64) -> String {
        let chain: Vec<(i64, String)> = if pid != 0 {
            self.a.ancestors(Some(pid)).into_iter().skip(1).collect()
        } else {
            vec![]
        };
        for (p, comm) in &chain {
            let exe = self.a.proc_exe(*p).to_lowercase();
            let comm = comm.as_str();
            if comm == "sshd" || comm == "sshd-session" {
                return "ssh 登录的终端".into();
            }
            if terms_name(comm).is_some() || comm.starts_with("gnome-terminal") {
                return format!("终端窗口（{}）", terms_name(comm).unwrap_or(comm));
            }
            if comm.to_lowercase() == "screen" {
                return "screen 会话".into();
            }
            if comm == "code" || exe.ends_with("/code") || exe.contains("/visual studio code.app/")
            {
                return "VS Code 的终端".into();
            }
            if comm == "cursor"
                || (exe.ends_with("/cursor") && !exe.contains("cursor-agent"))
                || exe.contains("/cursor.app/")
            {
                return "Cursor 编辑器的终端".into();
            }
            if comm == "ChatGPT" || exe.contains("/chatgpt/") || exe.contains("/chatgpt.app/") {
                return "Codex 桌面应用".into();
            }
            if comm == "cron" {
                return "cron 定时任务".into();
            }
            if comm == "systemd" {
                return "后台服务（systemd）".into();
            }
        }
        let first = chain.iter().map(|(_, c)| c.as_str()).find(|c| {
            ![
                "bash", "zsh", "sh", "fish", "dash", "env", "sudo", "timeout", "nohup", "setsid",
                "login",
            ]
            .contains(c)
        });
        if first.is_none()
            && self.a.mac()
            && let Some(last) = chain.last()
            && self.a.proc(last.0).map(|p| p.1).unwrap_or(0) == 1
        {
            return "后台服务（launchd）".into(); // (macOS: only shells between it and launchd, as a LaunchAgent starts one)
        }
        match first {
            Some(f) => format!("由 {f} 启动"),
            None => "来源不明".into(),
        }
    }

    /// Bring a terminal to an agent's pane.
    pub fn go_to(&self, loc: Option<&Loc>, via: Option<i64>) -> (bool, String) {
        let Some(loc) = loc else {
            return (
                false,
                tx(
                    "这个会话不在 Zellij 或 tmux 里".into(),
                    "This session is not in Zellij or tmux".into(),
                ),
            );
        };
        if loc.mux == "tmux" {
            self.tmux().focus(loc, via)
        } else {
            self.jump(loc, via)
        }
    }

    /// (Zellij)
    pub fn jump(&self, loc: &Loc, via: Option<i64>) -> (bool, String) {
        let (target, pane) = (&loc.session, &loc.pane);
        let clients = self.zellij_clients(&self.procs());
        if clients.iter().any(|c| &c.session == target) {
            let ok = self.focus_in(target, pane);
            return (
                ok,
                if ok {
                    tx(
                        format!("已在 {target} 里切到这个窗格"),
                        format!("Switched to this pane in {target}"),
                    )
                } else {
                    tx(
                        format!("没在 {target} 里找到窗格 {pane}"),
                        format!("No pane {pane} found in {target}"),
                    )
                },
            );
        }
        if clients.is_empty() {
            return (
                false,
                tx(
                    format!("没有终端连着 Zellij。在终端里运行：zellij attach {target}"),
                    format!(
                        "No terminal is attached to Zellij. Run in a terminal: zellij attach {target}"
                    ),
                ),
            );
        }
        let src = clients
            .iter()
            .find(|c| Some(c.pid) == via)
            .unwrap_or(&clients[0]);
        let r = self.plugin(&src.session, &format!("switch {target} {pane}"), None);
        if r.returncode == 0 && r.stdout.contains("ok") {
            return (
                true,
                tx(
                    format!(
                        "已把连着 {} 的终端（{}）切到 {target}",
                        src.session, src.via
                    ),
                    format!(
                        "Switched the terminal attached to {} ({}) to {target}",
                        src.session, src.via
                    ),
                ),
            );
        }
        let why = cut(r.said(), 200);
        (
            false,
            tx(format!("切换失败：{why}"), format!("Switch failed: {why}")),
        )
    }

    /// What the browser's terminal runs: its own client of the agent's group, brought to the agent's pane.
    pub fn term_argv(&self, loc: &Loc) -> Vec<String> {
        if loc.mux == "tmux" {
            let (sock, pane) = (loc.sock(), &loc.pane);
            let name = format!("{WEB_TMUX}{}", hex(3));
            // (a session grouped with the agent's: the same windows, its own current one, gone once the browser leaves)
            let group = format!("={}", py_slice(&loc.session, 5, usize::MAX));
            // (`-u`: the page's terminal takes UTF-8, whatever locale this is run with; see `Tmux::tm`)
            let mut argv = sv(&[
                "tmux",
                "-u",
                "-S",
                sock,
                "new-session",
                "-t",
                &group,
                "-s",
                &name,
                ";",
                "set-option",
                "destroy-unattached",
                "on",
            ]);
            if !pane.is_empty() {
                let r = self.tmux().tm(
                    sock,
                    &["display", "-p", "-t", pane, "#{window_index}"],
                    5,
                    None,
                );
                let win = strip(&r.stdout);
                argv.extend(sv(&[
                    ";",
                    "select-window",
                    "-t",
                    &format!("={name}:{win}"),
                    ";",
                    "select-pane",
                    "-t",
                    pane,
                ]));
            }
            return argv;
        }
        sv(&["zellij", "attach", &loc.session])
    }

    /// (ok, what the pane shows now with its colours, its width or 0): read only, with no client attached, so a phone
    /// can look at an agent's pane without Zellij shrinking the desktop's layout to the phone, and sees that pane, not
    /// the tab the desktop happens to show.
    pub fn pane_screen(&self, loc: &Loc) -> (bool, String, i64) {
        if loc.mux == "tmux" {
            let r = self.tmux().tm(
                loc.sock(),
                &["capture-pane", "-p", "-e", "-t", &loc.pane],
                5,
                None,
            );
            let w = self.tmux().tm(
                loc.sock(),
                &["display", "-p", "-t", &loc.pane, "#{pane_width}"],
                5,
                None,
            );
            let w = strip(&w.stdout);
            let w = if !w.is_empty() && w.chars().all(|c| c.is_ascii_digit()) {
                w.parse().unwrap_or(0)
            } else {
                0
            };
            return (r.returncode == 0, r.stdout, w);
        }
        let r = self.zj(
            &loc.session,
            &["action", "dump-screen", "--pane-id", &loc.pane, "--ansi"],
            5,
        );
        (r.returncode == 0, r.stdout, 0)
    }

    pub fn zellij_bring(&self, loc: &Loc, before: &[String]) {
        for _ in 0..40 {
            let new: Vec<String> = self
                .clients_of(&loc.session)
                .into_iter()
                .filter(|c| !before.contains(c))
                .collect();
            if !new.is_empty() {
                // (max(new, key=int): the first of the largest)
                let mut best = &new[0];
                for c in &new[1..] {
                    if c.parse::<u128>().unwrap_or(0) > best.parse::<u128>().unwrap_or(0) {
                        best = c;
                    }
                }
                self.plugin(&loc.session, &format!("focus {}", loc.pane), Some(best));
                return;
            }
            sleep(0.15);
        }
    }

    // ---------- what a terminal can be asked, whichever multiplexer it is in ----------

    /// Whether a pane still exists (its command may have exited): True, False, or None when that cannot be told.
    pub fn there(&self, loc: Option<&Loc>) -> Option<bool> {
        let loc = loc?;
        if loc.mux == "tmux" {
            if loc.sock().is_empty() || !Path::new(loc.sock()).exists() {
                return Some(false);
            }
            let r = self.tmux().tm(
                loc.sock(),
                &["list-panes", "-a", "-F", "#{pane_id}"],
                5,
                None,
            );
            return Some(r.returncode == 0 && py::split(&r.stdout).contains(&loc.pane.as_str()));
        }
        which("zellij")?;
        if !self.zellij_sessions(None).contains(&loc.session) {
            return Some(false);
        }
        let r = self.zj(&loc.session, &["action", "list-panes", "--json"], 5);
        let text = if r.stdout.is_empty() {
            "null"
        } else {
            r.stdout.as_str()
        };
        let panes: Value = serde_json::from_str(text).ok()?;
        let panes = panes.as_array()?;
        Some(panes.iter().any(|p| {
            p.is_object()
                && !truthy(p.get("is_plugin").unwrap_or(&Value::Null))
                && py::py_str(p.get("id").unwrap_or(&Value::Null)) == loc.pane
        }))
    }

    /// A Zellij action on one pane by its id, from the command line (write-chars, write, rename-pane). Zellij does it
    /// in the server: no terminal needs to be attached to the session, and nothing needs the person's leave. The plugin
    /// did the same things (it calls the same functions), but a plugin runs in a client and is allowed once per Zellij
    /// server: words for a session in a group the deck had made in the background, with nobody attached, did not go in
    /// until the person opened that group in a terminal and said yes (2026-12-03). Returns the result, or None when
    /// this Zellij takes no --pane-id for the action (an older one): then the plugin is asked, as before.
    pub fn pane_action(&self, loc: &Loc, verb: &str, args: &[&str]) -> Option<Ran> {
        let mut a = vec!["action", verb, "--pane-id", &loc.pane, "--"];
        a.extend_from_slice(args);
        let r = self.zj(&loc.session, &a, 5);
        if r.returncode != 0 && r.stderr.contains("--pane-id") {
            return None;
        }
        Some(r)
    }

    /// Type into a pane as if at its keyboard (and press Enter). Returns (ok, why): '' when typed; 'failed' when it
    /// could not be. With an older Zellij (its plugin, see pane_action) also 'grant' when Zellij wants the person's
    /// leave first (asked for in their terminal just now) and 'detached' when no terminal is attached to that session.
    pub fn type_in(
        &self,
        loc: &Loc,
        text: &str,
        enter: bool,
        attached: bool,
    ) -> (bool, &'static str) {
        if loc.mux == "tmux" {
            return if self.tmux().r#type(loc, text, enter) {
                (true, "")
            } else {
                (false, "failed")
            };
        }
        if !text.is_empty() {
            match self.pane_action(loc, "write-chars", &[text]) {
                None => {
                    let r = self.plugin(&loc.session, &format!("type {} {text}", loc.pane), None);
                    if !Terms::did(&r) {
                        if attached {
                            self.ask_grant(&loc.session);
                            return (false, "grant");
                        }
                        return (false, "detached");
                    }
                }
                Some(r) if r.returncode != 0 => return (false, "failed"),
                Some(_) => {}
            }
        }
        if enter {
            sleep(0.15); // (a TUI takes pasted text, then the key)
            let went = match self.pane_action(loc, "write", &["13"]) {
                None => {
                    let r = self.plugin(&loc.session, &format!("enter {}", loc.pane), None);
                    Terms::did(&r)
                }
                Some(r) => r.returncode == 0,
            };
            if !went {
                return (false, "failed"); // (typed and not sent: it is not said to have gone)
            }
        }
        (true, "")
    }

    /// Type TEXT into the pane at LOC as if at its keyboard, and press Enter only once the words are read back
    /// standing alone on one line of it (`echo`): the screen read first (where it cannot be, nothing is typed); the
    /// words typed with no Enter; the screen read again every `ECHO_EVERY` seconds for `ECHO_WAIT` at most. Where they
    /// went in beside something else, as many backspaces as they have characters take them out again
    /// (`echo::strokes`), and the screen is read once more: they are out only where it says so. Where they did not
    /// show, nothing more is sent. A Zellij too old to be asked by pane (its plugin would be) has nothing typed:
    /// every step must be one this terminal can do. What became of them.
    pub fn type_seen(&self, loc: &Loc, text: &str) -> Typed {
        let screen = || {
            let (ok, s, _) = self.pane_screen(loc);
            ok.then_some(s)
        };
        let Some(before) = screen() else {
            return Typed::Unseen;
        };
        // (the words, and no Enter)
        if loc.mux == "tmux" {
            if !self.tmux().r#type(loc, text, false) {
                return Typed::Failed;
            }
        } else {
            match self.pane_action(loc, "write-chars", &[text]) {
                None => return Typed::Unseen,
                Some(r) if r.returncode != 0 => return Typed::Failed,
                Some(_) => {}
            }
        }
        let since = now();
        let mut seen = Echo::NotShown;
        loop {
            sleep(ECHO_EVERY);
            if let Some(after) = screen() {
                seen = echo::judge(&before, &after, text);
                if seen == Echo::Alone {
                    break;
                }
            }
            if now() - since >= ECHO_WAIT {
                break;
            }
        }
        match seen {
            Echo::Alone if self.press(loc, &["Enter"], &["13"]) => Typed::Sent,
            Echo::Alone => Typed::Unsent,
            Echo::Mixed => {
                let n = echo::strokes(text);
                if !self.press(loc, &vec!["BSpace"; n], &vec!["127"; n]) {
                    return Typed::Mixed(false);
                }
                // (read once more: they are out where no line holds them that did not before)
                let since = now();
                loop {
                    sleep(ECHO_EVERY);
                    if screen().is_some_and(|s| echo::judge(&before, &s, text) == Echo::NotShown) {
                        return Typed::Mixed(true);
                    }
                    if now() - since >= ECHO_WAIT {
                        return Typed::Mixed(false);
                    }
                }
            }
            Echo::NotShown => Typed::NotShown,
        }
    }

    /// Enter pressed in the pane at LOC: whether it went.
    pub fn press_enter(&self, loc: &Loc) -> bool {
        self.press(loc, &["Enter"], &["13"])
    }

    /// An arrow key pressed in the pane at LOC, down or up: whether it went.
    pub fn press_arrow(&self, loc: &Loc, down: bool) -> bool {
        let (name, last) = if down { ("Down", "66") } else { ("Up", "65") };
        self.press(loc, &[name], &["27", "91", last])
    }

    /// Keys pressed in the pane at LOC, by tmux's names of them (TMUX) or the bytes Zellij writes (ZELLIJ): whether
    /// they went. A Zellij too old to be asked by pane is not asked by its plugin either: nothing is pressed.
    fn press(&self, loc: &Loc, tmux: &[&str], zellij: &[&str]) -> bool {
        if loc.mux == "tmux" {
            let mut a = vec!["send-keys", "-t", loc.pane.as_str()];
            a.extend_from_slice(tmux);
            return self.tmux().tm(loc.sock(), &a, 5, None).returncode == 0;
        }
        self.pane_action(loc, "write", zellij)
            .is_some_and(|r| r.returncode == 0)
    }

    /// A Zellij pane's title (how the deck shows a session's state in it): by the command line, see pane_action.
    pub fn rename_pane(&self, loc: &Loc, title: &str) -> bool {
        match self.pane_action(loc, "rename-pane", &[title]) {
            None => {
                let r = self.plugin(&loc.session, &format!("rename {} {title}", loc.pane), None);
                Terms::did(&r)
            }
            Some(r) => r.returncode == 0,
        }
    }

    /// Take the terminal this process runs in to a pane (`sturnus open`). In the same multiplexer it switches there and
    /// returns (ok, words); from a plain terminal it becomes that multiplexer's client and does not return (an error
    /// when that program cannot be started). It forks to bring a new Zellij client onto the pane: call it only from a
    /// process with one thread, as the command line is.
    pub fn enter(&self, loc: &Loc) -> anyhow::Result<(bool, String)> {
        use std::os::unix::process::CommandExt;
        if loc.mux == "tmux" {
            let (sock, pane) = (loc.sock(), loc.pane.as_str());
            let tmux = env_get("TMUX").unwrap_or_default();
            let mine = tmux.split(',').next().unwrap_or("");
            if !mine.is_empty() && realpath(mine) != realpath(sock) {
                return Ok((
                    false,
                    tx(
                        "这个终端在另一个 tmux 服务里：换一个终端再打开".into(),
                        "This terminal is in another tmux server: open it from another terminal"
                            .into(),
                    ),
                ));
            }
            for a in [["select-window", "-t", pane], ["select-pane", "-t", pane]] {
                self.tmux().tm(sock, &a, 5, None);
            }
            if !mine.is_empty() {
                let r = self
                    .tmux()
                    .tm(sock, &["switch-client", "-t", pane], 5, None);
                return Ok((r.returncode == 0, cut(r.said(), 200)));
            }
            let _ = std::io::stdout().flush();
            let target = format!("={}", py_slice(&loc.session, 5, usize::MAX));
            // (`-u` here too: a terminal reached over SSH often has no locale set and takes UTF-8 all the same, and
            // without it tmux draws every letter that is not ASCII as `_`; see `Tmux::tm`)
            let e = std::process::Command::new("tmux")
                .args(["-u", "-S", sock, "attach", "-t", &target])
                .exec();
            return Err(anyhow::anyhow!(run::os_error_text(&e, "tmux")));
        }
        let (target, pane) = (loc.session.as_str(), loc.pane.as_str());
        let inside = env_get("ZELLIJ_SESSION_NAME");
        if inside.as_deref() == Some(target) {
            let r = self.zj(
                target,
                &["action", "focus-pane-id", &format!("terminal_{pane}")],
                5,
            );
            return Ok(if r.returncode == 0 {
                (true, String::new())
            } else {
                (self.focus_in(target, pane), cut(r.said(), 200))
            });
        }
        if let Some(inside) = inside.filter(|s| !s.is_empty()) {
            // (in another Zellij session: this terminal is switched over, by the plugin)
            let r = self.zj(&inside, &["action", "list-clients"], 5);
            let my_pane = env_get("ZELLIJ_PANE_ID");
            let me = CLIENT_BOTH
                .captures_iter(&r.stdout)
                .find(|m| Some(&m[2]) == my_pane.as_deref())
                .map(|m| m[1].to_string());
            let r = self.plugin(&inside, &format!("switch {target} {pane}"), me.as_deref());
            if r.returncode == 0 && r.stdout.contains("ok") {
                return Ok((true, String::new()));
            }
            return Ok((
                false,
                tx(
                    format!(
                        "切不过去：先在这个终端里退出 Zellij（Ctrl+o d），再运行一次；或者：zellij attach {target}"
                    ),
                    format!(
                        "Could not switch: detach from Zellij here (Ctrl+o d) and run it again; or: zellij attach {target}"
                    ),
                ),
            ));
        }
        let room = self.zellij_room(target, "client");
        if let Some(room) = room.filter(|r| !r.ok) {
            let limit = room
                .limit
                .map(|l| l.to_string())
                .unwrap_or_else(|| "None".into());
            return Ok((
                false,
                tx(
                    format!(
                        "没有打开：{target} 的 Zellij 已经开着 {} 个文件，上限 {limit}，再连一个终端它可能崩掉。先关掉一个连着它的终端，或者调高上限（见 README）。",
                        room.held
                    ),
                    format!(
                        "Not opened: Zellij for {target} already has {} files open, with a limit of {limit}; one more terminal may crash it. Close a terminal attached to it, or raise the limit (see the README).",
                        room.held
                    ),
                ),
            ));
        }
        let before = self.clients_of(target);
        // SAFETY: fork in a process of one thread (see above); the child only brings the client over and exits.
        if unsafe { libc::fork() } == 0 {
            // (Zellij puts a new client where its first client stands: a moment later, this one onto the pane)
            // SAFETY: setsid and close act on this process only.
            unsafe {
                libc::setsid();
                for fd in 0..3 {
                    libc::close(fd);
                }
            }
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.zellij_bring(loc, &before)
            }));
            // SAFETY: the child ends here, as os._exit(0).
            unsafe { libc::_exit(0) }
        }
        let _ = std::io::stdout().flush();
        let e = std::process::Command::new("zellij")
            .args(["attach", target])
            .exec();
        Err(anyhow::anyhow!(run::os_error_text(&e, "zellij")))
    }
}

/// A terminal as kept.py keeps it (mux, grp, pane, sock), as a place; None for one in no multiplexer.
pub fn loc_of(t: &Value) -> Option<Loc> {
    let get = |k: &str| t.get(k).unwrap_or(&Value::Null);
    if !truthy(t) || !truthy(get("mux")) || !truthy(get("pane")) {
        return None;
    }
    Some(Loc {
        mux: py::py_str(get("mux")),
        session: py::py_str(get("grp")),
        pane: py::py_str(get("pane")),
        sock: truthy(get("sock")).then(|| py::py_str(get("sock"))),
    })
}

/// What to type in a terminal on this machine to get to a pane's group.
pub fn attach_words(loc: &Loc) -> String {
    if loc.mux == "tmux" {
        format!("tmux attach -t {}", py_slice(&loc.session, 5, usize::MAX))
    } else {
        format!("zellij attach {}", loc.session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(w: &[&str]) -> Vec<String> {
        sv(w)
    }

    #[test]
    fn names_and_words() {
        assert_eq!(kdl("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(slug("Sturnus 椋鸟", "sturnus"), "Sturnus");
        assert_eq!(slug("  -.x y_z.- ", "f"), "x-y_z");
        assert_eq!(slug("椋鸟", "f"), "f");
        assert_eq!(slug("", ""), "");
        assert_eq!(slug(&"a".repeat(50), "f"), "a".repeat(30));
        assert!(
            NAME.is_match("a.b-c_1") && !NAME.is_match("-a") && !NAME.is_match(&"a".repeat(42))
        );
        assert_eq!(dirname("/a/b"), "/a");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(dirname("a"), "");
        assert_eq!(basename("/x/zj/contract_version_1/software"), "software");
    }

    #[test]
    fn a_client_s_session_from_its_words() {
        assert_eq!(
            client_session(&a(&["zellij", "attach", "-c", "g"])),
            Some("g".into())
        );
        assert_eq!(client_session(&a(&["zellij", "attach", "-c"])), None);
        assert_eq!(
            client_session(&a(&["zellij", "-l", "x", "-s", "g"])),
            Some("g".into())
        );
        assert_eq!(client_session(&a(&["zellij", "x", "-s"])), None);
    }

    #[test]
    fn a_kept_terminal_as_a_place() {
        assert_eq!(loc_of(&json!({"mux": "", "pane": "3"})), None);
        assert_eq!(loc_of(&json!({"mux": "zellij", "pane": ""})), None);
        assert_eq!(
            loc_of(&json!({"mux": "tmux", "grp": "tmux:g", "pane": "%3", "sock": "/s"}))
                .map(|l| l.to_value()),
            Some(json!({"mux": "tmux", "session": "tmux:g", "pane": "%3", "sock": "/s"}))
        );
        assert_eq!(
            loc_of(&json!({"mux": "zellij", "grp": "w", "pane": "3", "sock": ""}))
                .map(|l| l.to_value()),
            Some(json!({"mux": "zellij", "session": "w", "pane": "3"}))
        );
        assert_eq!(attach_words(&Loc::zellij("w", "3")), "zellij attach w");
    }

    fn nofile() -> (libc::rlim_t, libc::rlim_t) {
        let mut l = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit writes into the struct given.
        unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut l) };
        (l.rlim_cur, l.rlim_max)
    }

    fn with(cfg: Value) -> Terms {
        setup(
            Arc::new(move || cfg.clone()),
            "/nowhere/cache",
            "/nowhere/zellij-jump.wasm",
            "1.2.3",
        )
    }

    #[test]
    fn the_open_file_limit_is_only_ever_raised_and_to_the_setting() {
        let (soft, hard) = nofile();
        if soft == libc::RLIM_INFINITY || soft < 2 || soft + 1 > 10240 {
            return; // (nothing to raise here)
        }
        with(json!({})).raise_file_limit();
        with(json!({"zellij_max_files": soft as i64 - 1})).raise_file_limit();
        with(json!({"zellij_max_files": "many"})).raise_file_limit(); // (said on stderr, and left as it is)
        assert_eq!(nofile().0, soft);
        if hard == libc::RLIM_INFINITY || hard > soft {
            with(json!({"zellij_max_files": (soft + 1).to_string()})).raise_file_limit();
            assert_eq!(nofile(), (soft + 1, hard));
        }
    }

    #[test]
    fn the_plugin_s_configuration_is_its_build_or_else_the_version() {
        assert_eq!(with(json!({})).plugin_v(), "1.2.3");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("p.wasm"), b"abc").unwrap();
        let t = setup(
            Arc::new(|| json!({})),
            d.path(),
            d.path().join("p.wasm"),
            "1.2.3",
        );
        assert_eq!(t.plugin_v(), "ba7816bf8f"); // (sha256 of "abc")
        std::fs::write(d.path().join("p.wasm"), b"another build").unwrap();
        assert_eq!(t.plugin_v(), "ba7816bf8f"); // (read once, as the Python's functools.cache keeps it)
    }
}
