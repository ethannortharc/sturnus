//! Workspaces, projects, work items. (`sturnus` 2946 to 3290: `USER_HOME`, `TOUCH`, `CD`, `PATCH`, `lasting`, `web_url`,
//! `WS_FOLDER` and the class `Projects`; `GENERIC`, `git` and `ws_name` are `util`'s.)
//!
//! A workspace is a folder of projects (config "workspaces", else the folder above each git repository the sessions work
//! in); a project is a git repository (all its worktrees one project) or a plain folder in a workspace; a work item is one
//! of its worktrees and that worktree's branch. A session belongs to the project of the folder it is in now; one at the
//! workspace's top by the files it works on; else to the workspace itself. The person can say otherwise.
//!
//! `Projects` is the sessions' part's own (`Sessions::projects`): the collect calls `attribute` and `settle` on each
//! session, and reads `wpaths`, `known`, `ever` and the git facts (`facts_loop`, a step for `part::looping`). What the
//! Python keeps in the object's dicts is kept here behind one lock, held only around each read or write: never while
//! git runs, nor across a call into another part.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use regex::{Captures, Regex};
use serde_json::{Value, json};
use sturnus_base::py::{self, Obj, truthy};
use sturnus_base::{now, py_len, py_slice};

use crate::api;
use crate::config::Config;
use crate::told::{Told, commit};
use crate::util::{git, git_status, gone, ws_name};

/// How much a tool call that worked on a file says of where a session works. (Claude Code's tools)
pub const TOUCH: [(&str, i64); 7] = [
    ("Edit", 3),
    ("Write", 3),
    ("MultiEdit", 3),
    ("NotebookEdit", 3),
    ("Read", 1),
    ("Grep", 1),
    ("Glob", 1),
];

/// (a folder of this name is a workspace as soon as an agent runs in it, or anywhere below it)
pub const WS_FOLDER: &str = "workspace";

/// Where a command goes: `cd X`, `pushd X`, `git -C X`. (Python's `\s` is `[\s\x1c-\x1f]` here; its `\b` before `git`
/// is asked of the character before the match, as `cd_findall` does.)
static CD: LazyLock<Regex> = LazyLock::new(|| {
    let s = py::S;
    Regex::new(&format!(
        r#"(?:^|[;&|(][{s}]*)(?:cd|pushd)[{s}]+("[^"]+"|'[^']+'|[^{s};&|)]+)|git[{s}]+-C[{s}]+("[^"]+"|'[^']+'|[^{s};&|)]+)"#
    ))
    .expect("a valid pattern")
});

/// The files a patch of Codex's works on.
static PATCH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\*\*\* (?:Update|Add|Delete) File: (.+)$").expect("a valid pattern")
});

/// A character of Python's `\w`.
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^[{}]$", py::W)).expect("a valid pattern"));

/// `CD.findall(text)`: each place a command goes, as (what `cd` or `pushd` names, what `git -C` names), one of the
/// two empty.
pub fn cd_findall(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut pos = 0;
    while pos <= text.len() {
        let Some(c) = CD.captures_at(text, pos) else {
            break;
        };
        let m = c.get(0).expect("the whole match");
        let before = text[..m.start()].chars().next_back();
        if c.get(2).is_some() && before.is_some_and(|b| WORD.is_match(b.encode_utf8(&mut [0; 4]))) {
            // (no word's edge before "git": Python's `\b` refuses this place, and looks on from the next character)
            pos = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        let g = |c: &Captures, i| c.get(i).map_or(String::new(), |g| g.as_str().to_string());
        out.push((g(&c, 1), g(&c, 2)));
        pos = if m.end() > m.start() {
            m.end()
        } else {
            m.end() + 1
        };
    }
    out
}

/// What may be thrown away and made again (`CACHE`: `STURNUS_CACHE`, else ~/.cache/sturnus).
pub fn cache_dir() -> String {
    match std::env::var("STURNUS_CACHE") {
        Ok(c) if !c.is_empty() => c,
        _ => py::expanduser("~/.cache/sturnus"),
    }
}

/// `tempfile.gettempdir()`: the first of TMPDIR, TEMP, TMP, /tmp, /var/tmp, /usr/tmp and the folder the program runs
/// in that is a folder it may write in (Python makes a file there to see), read once.
fn gettempdir() -> &'static str {
    static TMP: LazyLock<String> = LazyLock::new(|| {
        let mut dirs: Vec<String> = ["TMPDIR", "TEMP", "TMP"]
            .iter()
            .filter_map(|v| std::env::var(v).ok().filter(|d| !d.is_empty()))
            .collect();
        dirs.extend(["/tmp", "/var/tmp", "/usr/tmp"].map(String::from));
        let cwd = std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".".into());
        dirs.push(cwd);
        let writable = |d: &str| {
            let Ok(c) = std::ffi::CString::new(d) else {
                return false;
            };
            // SAFETY: access only reads the path given.
            py::isdir(d) && unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) } == 0
        };
        dirs.into_iter()
            .map(|d| py::abspath(&d))
            .find(|d| writable(d))
            .unwrap_or_else(|| "/tmp".into())
    });
    &TMP
}

/// Whether a folder may be a workspace without the person's word: still there, not the deck's own, and under no
/// temporary folder.
pub fn lasting(w: &str) -> bool {
    let mut tmp: Vec<String> = vec![];
    for t in ["/tmp", "/var/folders", gettempdir()] {
        let t = format!("{}/", py::realpath(t).trim_end_matches('/'));
        if !tmp.contains(&t) {
            tmp.push(t);
        }
    }
    let real = format!("{}/", py::realpath(w));
    py::isdir(w)
        && !tmp.iter().any(|t| real.starts_with(t))
        && !w.starts_with(&cache_dir())
        && !sturnus_base::paths::cache_was().is_some_and(|c| w.starts_with(&c))
}

/// (`$` of a Python pattern: the end, or a line's end that ends it)
static SSH_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:ssh://)?[^@/]+@([^:/]+)(?::\d+)?[:/](.+?)(?:\.git)?/?\n?\z")
        .expect("a valid pattern")
});
static WEB_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https?://(?:[^@/]+@)?([^/]+)/(.+?)(?:\.git)?/?\n?\z").expect("a valid pattern")
});

/// A remote's page: git@host:o/r.git or ssh://git@host/o/r and https ones, as https://host/o/r.
pub fn web_url(remote: Option<&str>) -> Option<String> {
    let remote = remote.filter(|r| !r.is_empty())?;
    let m = SSH_URL
        .captures(remote)
        .or_else(|| WEB_URL.captures(remote))?;
    Some(format!("https://{}/{}", &m[1], &m[2]))
}

/// A JSON file read as amail's `get` reads one: None when it is not there, not UTF-8, or no JSON.
fn get(file: &str) -> Option<Value> {
    py::read_text(file).ok().and_then(|s| py::loads(&s).ok())
}

/// `{'project': None, 'workspace': None, 'work': None, 'branch': None}`.
fn nowhere() -> Obj {
    let mut o = Obj::new();
    for k in ["project", "workspace", "work", "branch"] {
        o.insert(k.into(), Value::Null);
    }
    o
}

fn at<'a>(o: &'a Obj, k: &str) -> &'a Value {
    o.get(k).unwrap_or(&Value::Null)
}

/// The text of a value that is to be one ('' for any other).
fn s_of(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The first of ITEMS with the largest KEY (`max(items, key=…)`: the first of those that tie).
fn first_max<T, K: PartialOrd>(
    items: impl IntoIterator<Item = T>,
    key: impl Fn(&T) -> K,
) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for x in items {
        let k = key(&x);
        if best.as_ref().is_none_or(|(_, b)| k > *b) {
            best = Some((x, k));
        }
    }
    best.map(|(x, _)| x)
}

/// A project as `known` keeps it: `{key, name, path, git, workspace}`.
fn project(key: String, root: &str, git: bool, workspace: Value) -> Obj {
    let mut o = Obj::new();
    o.insert("key".into(), json!(key));
    o.insert("name".into(), json!(py::basename(root)));
    o.insert("path".into(), json!(root));
    o.insert("git".into(), json!(git));
    o.insert("workspace".into(), workspace);
    o
}

/// Whether a folder's entry is a folder, a link to one followed (`DirEntry.is_dir()`).
fn entry_is_dir(e: &std::fs::DirEntry) -> bool {
    match e.file_type() {
        Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
        Ok(t) => t.is_dir(),
        Err(_) => false,
    }
}

/// The folders right in P that do not begin with a dot, as `os.scandir` lists them; None when it cannot be listed.
/// (A name that is no UTF-8 is passed over.)
fn subfolders(p: &str) -> Option<Vec<String>> {
    let mut out = vec![];
    for e in std::fs::read_dir(if p.is_empty() {
        Path::new("")
    } else {
        Path::new(p)
    })
    .ok()?
    {
        let e = e.ok()?;
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        // (a link is followed to see whether it leads to a folder: not one that leads into a folder that is shut)
        if e.file_type().is_ok_and(|t| t.is_symlink())
            && sturnus_base::paths::is_shut_real(&py::pjoin(p, &name))
        {
            continue;
        }
        if entry_is_dir(&e) && !name.starts_with('.') {
            out.push(py::pjoin(p, &name));
        }
    }
    Some(out)
}

/// The repository a folder is, by its `.git`: a folder of its own, or for a worktree the repository its `.git` file
/// names (git's common folder of it, one for all its worktrees). None when it has no `.git`. A `.git` file that names
/// nothing git can read stands for a repository of its own.
fn repository_of(d: &str) -> Option<String> {
    let dotgit = py::pjoin(d, ".git");
    if py::isdir(&dotgit) {
        return Some(py::realpath(&dotgit));
    }
    if !py::exists(&dotgit) {
        return None;
    }
    Some(sturnus_mail::git_common(d).unwrap_or_else(|| py::realpath(&dotgit)))
}

/// Whether a folder holds two git repositories or more, right in it: worktrees of one repository are one.
pub fn holds_projects(p: &str) -> bool {
    holds_but(p, &|_| false)
}

/// `holds_projects`, the folders in it that SKIP names passed over.
fn holds_but(p: &str, skip: &dyn Fn(&str) -> bool) -> bool {
    let Some(mut subs) = subfolders(p) else {
        return false;
    };
    subs.truncate(80);
    let repos: HashSet<String> = subs
        .iter()
        .filter(|d| !skip(d))
        .filter_map(|d| repository_of(d))
        .collect();
    repos.len() >= 2
}

/// Where git reads when it is asked about the folder D, by D's own `.git` and nothing more: the `.git` itself; for a
/// `.git` file (a worktree's) the folder it names, taken from D as git takes it, and the folder that one's
/// `commondir` names (the worktree's repository, wherever the worktree lies). Nothing is read in a folder that is
/// shut: a place there is named and that is all. Empty where D has no `.git`.
fn git_dirs_at(d: &str) -> Vec<String> {
    let dotgit = py::pjoin(d, ".git");
    if !py::lexists(&dotgit) {
        return vec![];
    }
    let mut all = vec![dotgit.clone()];
    if sturnus_base::paths::is_shut_real(&dotgit) || !py::isfile(&dotgit) {
        return all;
    }
    let Some(named) = py::read_text(&dotgit).ok().and_then(|t| {
        t.lines()
            .next()
            .and_then(|l| l.strip_prefix("gitdir:"))
            .map(|g| g.trim().to_string())
    }) else {
        return all;
    };
    // (as they are written, a `..` in them taken where it stands: so git takes them, and so they are asked about)
    let gitdir = py::pjoin(d, &named);
    all.push(gitdir.clone());
    let common = py::pjoin(&gitdir, "commondir");
    if sturnus_base::paths::is_shut_real(&common) {
        // (the file itself lies there, by a link: git would read it)
        all.push(common);
    } else if let Ok(named) = py::read_text(&common) {
        all.push(py::pjoin(&gitdir, named.trim()));
    }
    all
}

/// `git_dirs_at`, of the nearest `.git` at P or above it. Empty where no `.git` is found.
fn git_dirs_named(p: &str) -> Vec<String> {
    let mut d = p.to_string();
    loop {
        let all = git_dirs_at(&d);
        if !all.is_empty() {
            return all;
        }
        let up = py::dirname(&d);
        if up == d {
            return vec![];
        }
        d = up;
    }
}

/// A project as amail's channel (its key is the project's).
pub fn channel(p: Option<&Obj>) -> Option<Obj> {
    let p = p?;
    let mut o = Obj::new();
    for k in ["key", "name", "path"] {
        o.insert(k.into(), at(p, k).clone());
    }
    o.insert("kind".into(), json!("project"));
    Some(o)
}

/// What the Python's `Projects` keeps in its fields.
#[derive(Default)]
pub struct State {
    /// folder -> (when, where it is)
    pub places: HashMap<String, (f64, Obj)>,
    /// project key -> its git facts (refreshed by facts_loop)
    pub facts: Obj,
    /// project key -> {key, name, path, git, workspace}
    pub known: Obj,
    /// transcript -> (size, when, {project key: weight, work path: weight})
    pub touches: HashMap<String, (u64, f64, Obj)>,
    /// workspace -> (when, its projects)
    pub kids: HashMap<String, (f64, Vec<Obj>)>,
    /// workspace key -> its folder
    pub wpaths: Obj,
    /// (every workspace a session has worked in: listed even when quiet)
    pub ever: BTreeSet<String>,
    /// session id -> project key, or 'w:' + workspace key (the person's word)
    pub manual: Obj,
}

/// The workspaces and projects sessions work in. (`class Projects`, 2989)
pub struct Projects {
    cfg: Arc<Config>,
    /// (`USER_HOME`)
    user_home: String,
    efile: String,
    mfile: String,
    st: Mutex<State>,
    /// a repository's folder -> what git said of it
    told: Mutex<HashMap<String, Told>>,
    /// (one writer of the two files at a time: each is written through a file of this process's own beside it)
    writing: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Projects {
    /// The settings' workspaces read as they are when asked; what was remembered read from the cache folder
    /// (`STURNUS_CACHE`) and the home folder (`HOME`) as they are now.
    pub fn new(cfg: Arc<Config>) -> Projects {
        let cache = cache_dir();
        let efile = py::pjoin(&cache, "workspaces.json");
        let mfile = py::pjoin(&cache, "attrib.json");
        // (the list it writes; a file of another shape is nothing kept, where the Python took a text's letters, a
        // dict's keys: fixed in 0.45.1)
        let ever = match get(&efile) {
            Some(Value::Array(a)) => a
                .into_iter()
                .filter_map(|w| w.as_str().map(String::from))
                .collect(),
            _ => BTreeSet::new(),
        };
        let manual = match get(&mfile) {
            Some(Value::Object(m)) => m,
            _ => Obj::new(),
        };
        Projects {
            cfg,
            user_home: py::expanduser("~"),
            efile,
            mfile,
            st: Mutex::new(State {
                ever,
                manual,
                ..State::default()
            }),
            told: Mutex::default(),
            writing: Mutex::new(()),
        }
    }

    /// Whether P is a folder that is shut, or lies below one (`paths::shut`: in a check, the folders macOS asks the
    /// person about): no git is run there, no folder listed, no file read; a place there is nowhere, as a folder
    /// that is not there. (P as it is written: a caller that has it made real asks of that too.)
    fn closed(&self, p: &str) -> bool {
        sturnus_base::paths::is_shut(p)
    }

    /// Whether any folder is shut.
    fn shuts(&self) -> bool {
        sturnus_base::paths::shuts()
    }

    /// `closed`, of P as it is written and as it really lies.
    fn closed_real(&self, p: &str) -> bool {
        sturnus_base::paths::is_shut_real(p)
    }

    /// Whether git may be asked about the folder P: not when what it would read (`git_dirs_named`: the checkout's
    /// `.git`, a worktree's repository) lies in a folder that is shut. Asked before every question put to git, and
    /// before amail's own reading of a `.git` (`git_common`), while folders are shut.
    fn git_open(&self, p: &str) -> bool {
        !self.shuts() || !git_dirs_named(p).iter().any(|g| self.closed_real(g))
    }

    /// `holds_projects`, of a folder that may be looked into, the folders in it that may not passed over: one that
    /// lies in a folder that is shut, and a checkout whose repository does (a worktree is read in its repository).
    pub fn holds(&self, p: &str) -> bool {
        if !self.shuts() {
            return holds_projects(p);
        }
        !self.closed_real(p)
            && holds_but(p, &|d| {
                self.closed_real(d) || git_dirs_at(d).iter().any(|g| self.closed_real(g))
            })
    }

    /// What it keeps, for a moment (the collect reads `wpaths`, `known`, `ever` and `facts` so).
    pub fn st(&self) -> MutexGuard<'_, State> {
        lock(&self.st)
    }

    /// The folder of a workspace by its key (`self.wpaths.get(wkey)`).
    pub fn wpath(&self, wkey: &str) -> Option<String> {
        self.st()
            .wpaths
            .get(wkey)
            .and_then(Value::as_str)
            .map(String::from)
    }

    /// Every workspace a session has worked in (`self.ever`), in order.
    pub fn ever(&self) -> Vec<String> {
        self.st().ever.iter().cloned().collect()
    }

    /// The git facts of each repository known (`self.facts`).
    pub fn facts(&self) -> Obj {
        self.st().facts.clone()
    }

    pub fn configured(&self) -> Vec<String> {
        let ws = self.cfg.get("workspaces");
        if !truthy(&ws) {
            return vec![];
        }
        py::iterate(&ws)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .map(|p| py::realpath(&py::expanduser(p)))
            .collect()
    }

    /// Not a folder nothing is looked for at or above: the home folder, the root, or a temporary folder of the system's
    /// (`/tmp`, `/var/folders`, `tempfile.gettempdir()`, as the system names them). A repository right in one is in no
    /// workspace, and none of them is a folder of projects.
    fn not_top(&self, p: &str) -> bool {
        static TEMP: LazyLock<Vec<String>> = LazyLock::new(|| {
            ["/tmp", "/var/folders", gettempdir()]
                .iter()
                .map(|t| py::realpath(t))
                .collect()
        });
        p != self.user_home && p != "/" && !TEMP.iter().any(|t| t == p)
    }

    /// The workspace a project's folder is in: a configured one around it, else the nearest folder called "workspace"
    /// above it, else the folder above it (not the home folder or the root: a repository right in there is in no
    /// workspace).
    pub fn ws_of(&self, root: &str) -> Option<String> {
        let inside = self
            .configured()
            .into_iter()
            .filter(|w| root == w || root.starts_with(&format!("{w}/")));
        if let Some(w) = first_max(inside, |w| py_len(w)) {
            return Some(w);
        }
        let up = py::dirname(root);
        self.named_ws(&up)
            .or_else(|| self.not_top(&up).then_some(up))
    }

    /// The nearest folder called "workspace" at P or above it; none when that folder is itself a git repository, or in
    /// one.
    pub fn named_ws(&self, p: &str) -> Option<String> {
        let mut p = p.to_string();
        while self.not_top(&p) {
            if self.closed(&p) {
                return None;
            }
            if py::basename(&p) == WS_FOLDER {
                // (a checkout whose repository is shut is in a repository, and that is all that is asked here)
                return if !self.git_open(&p) || sturnus_mail::git_common(&p).is_some() {
                    None
                } else {
                    Some(p)
                };
            }
            let up = py::dirname(&p);
            if up == p {
                return None; // (a path that is not absolute: the Python would go round for ever)
            }
            p = up;
        }
        None
    }

    /// A folder of projects: configured, above a project seen, or holding two git repositories or more.
    pub fn is_ws(&self, p: &str) -> bool {
        if self.configured().iter().any(|w| w == p) {
            return true;
        }
        if !self.not_top(p) {
            return false;
        }
        if self
            .st()
            .known
            .values()
            .any(|x| x.get("workspace").and_then(Value::as_str) == Some(p))
        {
            return true;
        }
        self.holds(p)
    }

    /// Where a folder is: {project: {key, name, path, git, workspace} | None, work: worktree path, branch, workspace}.
    pub fn r#where(&self, p: &str) -> Obj {
        if p.is_empty() {
            let mut o = Obj::new();
            o.insert("project".into(), Value::Null);
            o.insert("workspace".into(), Value::Null);
            return o;
        }
        // (a folder that was shut is nowhere: asked of the name before anything is read of it, and of where it
        // really lies)
        let named = py::expanduser(p);
        if self.closed_real(&named) {
            return nowhere();
        }
        let mut p = py::realpath(&named);
        // (a folder since removed, a worktree merged: where it was)
        while !py::isdir(&p) && p != "/" && p != self.user_home {
            p = py::dirname(&p);
        }
        // (a worktree that lies elsewhere, of a repository in a folder that was shut: git would read there)
        if !self.git_open(&p) {
            return nowhere();
        }
        {
            let mut st = self.st();
            if let Some((when, out)) = st.places.get(&p)
                && now() - when < 600.0
            {
                return out.clone();
            }
            if st.places.len() > 3000 {
                st.places.retain(|_, v| now() - v.0 < 600.0);
            }
        }
        let mut out = nowhere();
        let rows: Vec<String> = if py::isdir(&p) {
            git(
                &p,
                &[
                    "rev-parse",
                    "--path-format=absolute",
                    "--git-common-dir",
                    "--show-toplevel",
                ],
            )
            .map(|o| py::splitlines(&o).into_iter().map(String::from).collect())
            .unwrap_or_default()
        } else {
            vec![]
        };
        if rows.len() == 2 {
            let (common, top) = (py::realpath(&rows[0]), py::realpath(&rows[1]));
            let root = if common.ends_with("/.git") {
                py::dirname(&common)
            } else {
                common.clone()
            };
            let key = sturnus_mail::key_of("p", &common);
            let proj = project(key, &root, true, json!(self.ws_of(&root)));
            self.st().known.insert(
                s_of(at(&proj, "key")).to_string(),
                Value::Object(proj.clone()),
            );
            let branch = git(&top, &["symbolic-ref", "--short", "-q", "HEAD"]).unwrap_or_default();
            out.insert("workspace".into(), at(&proj, "workspace").clone());
            out.insert("project".into(), Value::Object(proj));
            out.insert("work".into(), json!(top));
            out.insert("branch".into(), json!(branch));
        } else {
            let mut configured = self.configured();
            configured.sort_by_key(|w| std::cmp::Reverse(py_len(w)));
            let mut ws = configured
                .into_iter()
                .find(|w| p.starts_with(&format!("{w}/")))
                .or_else(|| self.named_ws(&p));
            let mut up = p.clone();
            while ws.is_none() && self.not_top(&up) && up.matches('/').count() > 2 {
                if self.is_ws(&up) {
                    ws = Some(up.clone());
                }
                up = py::dirname(&up);
            }
            if let Some(ws) = ws.filter(|w| !w.is_empty()) {
                out.insert("workspace".into(), json!(ws));
                if p != ws {
                    // (a plain folder in a workspace: its first level is the project)
                    let rel = py::relpath(&p, &ws);
                    let root = py::pjoin(&ws, rel.split('/').next().unwrap_or(""));
                    let proj = project(sturnus_mail::key_of("d", &root), &root, false, json!(ws));
                    self.st().known.insert(
                        s_of(at(&proj, "key")).to_string(),
                        Value::Object(proj.clone()),
                    );
                    out.insert("project".into(), Value::Object(proj));
                    out.insert("work".into(), json!(root));
                }
            }
        }
        self.st().places.insert(p, (now(), out.clone()));
        out
    }

    /// `where(v)` of a value that is to be a folder: none for one that is no text.
    fn where_v(&self, v: &Value) -> Obj {
        self.r#where(s_of(v))
    }

    /// The projects (and worktrees) a session's recent tool calls worked in, weighted: edits 3, cd and git -C 2, reads 1.
    pub fn touched(&self, s: &Obj) -> Obj {
        let sub_thread = |session: &str, transcript: &str| {
            // (a first line amail cannot read as a thread's: taken for another's, as one not written yet is)
            sturnus_mail::codex_sub_thread(session, transcript).unwrap_or(true)
        };
        let Some(path) = sturnus_transcripts::transcript_of(s, &sub_thread) else {
            return Obj::new();
        };
        if path.is_empty() {
            return Obj::new();
        }
        let Ok(size) = std::fs::metadata(&path).map(|m| m.len()) else {
            return Obj::new();
        };
        if let Some((sz, when, w)) = self.st().touches.get(&path)
            && (*sz == size || now() - when < 60.0)
        {
            return w.clone();
        }
        let cwd = match at(s, "cwd") {
            Value::String(c) if !c.is_empty() => c.clone(),
            _ => self.user_home.clone(),
        };
        let mut weights = Obj::new();
        let mut add = |p: &Value, w: i64| {
            // (what is no text names no folder: the Python would fail here)
            let Some(p) = p.as_str().filter(|p| !p.is_empty()) else {
                return;
            };
            let p = p.trim_matches(|c| c == '"' || c == '\'');
            let p = py::normpath(&py::pjoin(&cwd, &py::expanduser(p)));
            if self.closed_real(&p) {
                return;
            }
            let d = if py::isdir(&p) { p } else { py::dirname(&p) };
            let at = self.r#where(&d);
            if let Some(Value::Object(proj)) = at.get("project") {
                for k in [
                    s_of(proj.get("key").unwrap_or(&Value::Null)),
                    s_of(at.get("work").unwrap_or(&Value::Null)),
                ] {
                    let n = weights.get(k).and_then(Value::as_i64).unwrap_or(0);
                    weights.insert(k.to_string(), json!(n + w));
                }
            }
        };
        let mut calls = 0;
        let lines = sturnus_transcripts::tail_lines(
            &path,
            900_000,
            sturnus_transcripts::FURTHEST,
            sturnus_transcripts::LONGEST,
        );
        for line in lines.iter().rev() {
            if calls >= 200 {
                break;
            }
            if !line.contains("tool_use")
                && !line.contains("function_call")
                && !line.contains("custom_tool_call")
            {
                continue;
            }
            // (a line that is no JSON is passed over; one that is no object too, where the Python would fail)
            let Ok(Value::Object(d)) = py::loads(line) else {
                continue;
            };
            let items = match d.get("message") {
                Some(Value::Object(m)) => m.get("content").cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            };
            if let Value::Array(items) = items {
                for x in &items {
                    let Value::Object(x) = x else { continue };
                    if x.get("type").and_then(Value::as_str) != Some("tool_use") {
                        continue;
                    }
                    calls += 1;
                    let empty = Obj::new();
                    let i = match x.get("input") {
                        Some(Value::Object(i)) => i,
                        _ => &empty,
                    };
                    let name = x.get("name").and_then(Value::as_str).unwrap_or("");
                    if let Some((_, w)) = TOUCH.iter().find(|(t, _)| *t == name) {
                        let p = ["file_path", "notebook_path", "path"]
                            .iter()
                            .map(|k| at(i, k))
                            .find(|v| truthy(v))
                            .unwrap_or(&Value::Null);
                        add(p, *w);
                    } else if name == "Bash" {
                        for (a, b) in cd_findall(&py::text(at(i, "command"))) {
                            add(&json!(if a.is_empty() { b } else { a }), 2);
                        }
                    }
                }
            }
            let empty = Obj::new();
            let p = match d.get("payload") {
                Some(Value::Object(p)) => p,
                _ => &empty,
            };
            match p.get("type").and_then(Value::as_str) {
                Some("function_call") => {
                    calls += 1;
                    // (arguments that are no text are taken for none, where the Python would fail)
                    let args = match p.get("arguments") {
                        Some(Value::String(a)) if !a.is_empty() => {
                            py::loads(a).unwrap_or_else(|_| json!({}))
                        }
                        _ => json!({}),
                    };
                    if let Value::Object(args) = args {
                        let wd = if truthy(at(&args, "workdir")) {
                            at(&args, "workdir")
                        } else {
                            at(&args, "cwd")
                        };
                        add(wd, 2);
                        let cmd = at(&args, "command");
                        let said = match cmd {
                            Value::Array(_) => py::join(" ", cmd).ok(),
                            _ => Some(py::text(cmd)),
                        };
                        for (a, b) in cd_findall(&said.unwrap_or_default()) {
                            add(&json!(if a.is_empty() { b } else { a }), 2);
                        }
                    }
                }
                Some("custom_tool_call") => {
                    calls += 1;
                    let input = py::text(at(p, "input"));
                    for c in PATCH.captures_iter(&input) {
                        add(&json!(&c[1]), 3);
                    }
                }
                _ => {}
            }
        }
        self.st()
            .touches
            .insert(path, (size, now(), weights.clone()));
        weights
    }

    /// A session's project, work item and workspace, and how that was found: the person's word, the folder it was
    /// opened in, its folder now, its files. It stays in the workspace it was opened in, and on the project it was opened
    /// in, whatever folders it works in later; its work item follows it within that project. One opened in a
    /// workspace's own folder takes the project it works on there. True when the person's word or its opening folder
    /// placed it.
    pub fn attribute(&self, s: &mut Obj) -> bool {
        let cwd = at(s, "cwd").clone();
        let here = self.where_v(&cwd);
        let mut at_ = here.clone();
        let mut how = "cwd";
        let home = at(s, "home").clone();
        let start = if truthy(&home) && !py::eq(&home, &cwd) {
            self.where_v(&home)
        } else {
            here.clone()
        };
        let key_in = |o: &Obj| match o.get("project") {
            Some(Value::Object(p)) => p.get("key").cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        if truthy(at(&start, "project")) {
            if !py::eq(&key_in(&at_), &key_in(&start)) {
                (at_, how) = (start.clone(), "home");
            }
        } else if truthy(at(&start, "workspace"))
            && !py::eq(at(&at_, "workspace"), at(&start, "workspace"))
        {
            let mut o = nowhere();
            o.insert("workspace".into(), at(&start, "workspace").clone());
            (at_, how) = (o, "home");
        }
        // (a word of the person's that is no text is taken for none, where the Python would fail)
        let m = match at(s, "id") {
            Value::String(id) => self
                .st()
                .manual
                .get(id)
                .and_then(Value::as_str)
                .map(String::from),
            _ => None,
        }
        .filter(|m| !m.is_empty());
        if let Some(m) = &m {
            how = "manual";
            if let Some(wkey) = m.strip_prefix("w:") {
                let ws = self
                    .workspace_paths()
                    .into_iter()
                    .find(|w| sturnus_mail::key_of("w", w) == wkey)
                    .map_or_else(|| at(&at_, "workspace").clone(), Value::String);
                let mut o = nowhere();
                o.insert("workspace".into(), ws);
                at_ = o;
            } else if let Some(Value::Object(p)) = self.st().known.get(m).cloned() {
                let same = truthy(at(&here, "project")) && key_in(&here) == json!(m);
                let mut o = nowhere();
                o.insert("project".into(), Value::Object(p.clone()));
                o.insert("workspace".into(), at(&p, "workspace").clone());
                if same {
                    o.insert("work".into(), at(&here, "work").clone());
                    o.insert("branch".into(), at(&here, "branch").clone());
                }
                at_ = o;
            }
        } else if !truthy(at(&at_, "project")) {
            let w = self.touched(s);
            let ws = at(&start, "workspace").clone(); // (one opened in a workspace: only its projects)
            let known = self.st().known.clone();
            let best = first_max(
                w.keys().filter(|k| {
                    known.get(*k).is_some_and(|p| {
                        !truthy(&ws) || py::eq(p.get("workspace").unwrap_or(&Value::Null), &ws)
                    })
                }),
                |k| w[*k].as_i64().unwrap_or(0),
            );
            if let Some(best) = best {
                let p = known[best].clone();
                how = "files";
                let work = first_max(
                    w.keys()
                        .filter(|k| k.starts_with('/') && key_in(&self.r#where(k)) == json!(best)),
                    |k| w[*k].as_i64().unwrap_or(0),
                );
                let mut o = nowhere();
                o.insert(
                    "workspace".into(),
                    p.get("workspace").cloned().unwrap_or(Value::Null),
                );
                o.insert("project".into(), p);
                if let Some(work) = work {
                    o.insert("work".into(), json!(work));
                    o.insert(
                        "branch".into(),
                        self.r#where(work)
                            .get("branch")
                            .cloned()
                            .unwrap_or(Value::Null),
                    );
                }
                at_ = o;
            } else {
                how = if truthy(at(&at_, "workspace")) {
                    "workspace"
                } else {
                    ""
                };
            }
        }
        let p = at(&at_, "project");
        let project = match p {
            Value::Object(p) => p.get("key").cloned().unwrap_or(Value::Null),
            other => other.clone(),
        };
        s.insert("project".into(), project);
        let ws = at(&at_, "workspace").clone();
        let wkey = if truthy(&ws) {
            json!(sturnus_mail::key_of("w", s_of(&ws)))
        } else {
            ws.clone()
        };
        s.insert("workspace".into(), wkey.clone());
        if truthy(&wkey) {
            let mut st = self.st();
            st.wpaths.insert(s_of(&wkey).to_string(), ws.clone());
            let w = s_of(&ws).to_string();
            if !st.ever.contains(&w) && !truthy(at(s, "unknown")) {
                st.ever.insert(w);
                let all = json!(st.ever.iter().collect::<Vec<_>>());
                drop(st);
                self.write(&self.efile, &all);
            }
        }
        s.insert("work".into(), at(&at_, "work").clone());
        s.insert("branch".into(), py::or(at(&at_, "branch"), ""));
        s.insert("attrib".into(), json!(how));
        m.is_some() || truthy(at(&start, "project")) || truthy(at(&start, "workspace"))
    }

    /// A file of the cache written as amail writes one. (The Python fails when it cannot be written; this goes on.)
    fn write(&self, file: &str, v: &Value) {
        let _one = lock(&self.writing);
        let _ = sturnus_mail::put(Path::new(file), v, None);
    }

    /// One opened outside any workspace, put in workspace WS (a folder) instead: its project kept if it is there.
    pub fn settle(&self, s: &mut Obj, ws: &str, how: &str) {
        let p = match at(s, "project") {
            Value::String(k) => self.st().known.get(k).cloned(),
            _ => None,
        };
        if p.is_none_or(|p| p.get("workspace").and_then(Value::as_str) != Some(ws)) {
            s.insert("project".into(), Value::Null);
            s.insert("work".into(), Value::Null);
            s.insert("branch".into(), json!(""));
        }
        let wkey = sturnus_mail::key_of("w", ws);
        s.insert("workspace".into(), json!(wkey));
        s.insert("attrib".into(), json!(how));
        self.st().wpaths.insert(wkey, json!(ws));
    }

    /// The person's word on a session's project (a project's key, 'w:' and a workspace's, '' to take it back).
    pub fn set_manual(&self, sid: &str, value: &str) {
        let all = {
            let mut st = self.st();
            if value.is_empty() {
                st.manual.shift_remove(sid);
            } else {
                st.manual.insert(sid.into(), json!(value));
            }
            Value::Object(st.manual.clone())
        };
        self.write(&self.mfile, &all);
    }

    /// The workspaces: the configured ones, those of the projects known, those found, and (after a restart) the
    /// remembered ones that are still there.
    pub fn workspace_paths(&self) -> Vec<String> {
        let mut all = self.configured();
        {
            let st = self.st();
            all.extend(
                st.known
                    .values()
                    .filter_map(|p| p.get("workspace").and_then(Value::as_str).map(String::from)),
            );
            all.extend(
                st.wpaths
                    .values()
                    .filter_map(Value::as_str)
                    .map(String::from),
            );
            all.extend(
                st.ever
                    .iter()
                    .filter(|w| !self.closed_real(w) && py::isdir(w))
                    .cloned(),
            );
        }
        let mut seen = HashSet::new();
        all.retain(|w| !w.is_empty() && seen.insert(w.clone()));
        all
    }

    pub fn ws_channel(&self, wkey: &str) -> Option<Obj> {
        let w = self.wpath(wkey).filter(|w| !w.is_empty()).or_else(|| {
            self.workspace_paths()
                .into_iter()
                .find(|x| sturnus_mail::key_of("w", x) == wkey)
        })?;
        let mut o = Obj::new();
        o.insert("key".into(), json!(wkey));
        o.insert("name".into(), json!(ws_name(&w)));
        o.insert("path".into(), json!(w));
        o.insert("kind".into(), json!("workspace"));
        Some(o)
    }

    /// A workspace's projects: its git repositories (not worktrees of another) and plain folders, cached 5 min.
    pub fn projects_in(&self, ws: &str) -> Vec<Obj> {
        if let Some((when, out)) = self.st().kids.get(ws)
            && now() - when < 300.0
        {
            return out.clone();
        }
        if self.closed_real(ws) {
            return vec![];
        }
        let mut subs = subfolders(ws).unwrap_or_default();
        subs.sort();
        subs.truncate(120);
        let mut out = vec![];
        for d in subs {
            if self.closed_real(&d) {
                continue;
            }
            let d = py::realpath(&d);
            if py::isdir(&py::pjoin(&d, ".git")) {
                if let Some(Value::Object(p)) = self.r#where(&d).get("project") {
                    out.push(p.clone());
                }
            } else if !py::exists(&py::pjoin(&d, ".git")) {
                // (a plain folder; a worktree has a .git file and is its repository's)
                let proj = project(sturnus_mail::key_of("d", &d), &d, false, json!(ws));
                self.st()
                    .known
                    .entry(s_of(at(&proj, "key")))
                    .or_insert_with(|| Value::Object(proj.clone()));
                out.push(proj);
            }
        }
        self.st().kids.insert(ws.into(), (now(), out.clone()));
        out
    }

    /// A repository now: its main branch and worktrees (branch, ahead of / behind main, uncommitted files, last commit),
    /// upstream, last tag, remote page. A worktree is counted by the commit it is at, on a branch or not, and the main
    /// branch asked for by its whole name: a tag may have the same short one. What git could not say is null; a worktree
    /// it could not go through in full is `unsure`, and one whose folder is not there `gone`: neither is said to be
    /// clean. Err: what the Python raises (git's numbers that are no numbers).
    pub fn git_facts(&self, p: &Obj) -> anyhow::Result<Option<Obj>> {
        let root = s_of(at(p, "path"));
        if self.closed_real(root) || !self.git_open(root) {
            return Ok(None);
        }
        // (what git said of it before stands while nothing of the repository's has changed: only the files of its
        // worktrees are gone through each time)
        let mut told = lock(&self.told).remove(root).unwrap_or_default();
        told.begin(root, now());
        let mut facts = self.git_facts_of(root, &mut told);
        // (something was done in it meanwhile: it is read again in a few seconds)
        if let Ok(Some(f)) = &mut facts
            && !told.still(root)
        {
            f.insert("at".into(), json!(now() - 25.0));
        }
        lock(&self.told).insert(root.into(), told);
        facts
    }

    fn git_facts_of(&self, root: &str, told: &mut Told) -> anyhow::Result<Option<Obj>> {
        let rows = (told.git(root, &["worktree", "list", "--porcelain"])).unwrap_or_default();
        let mut works: Vec<Obj> = vec![];
        let mut stands: Vec<String> = vec![]; // (the commit each is at)
        for line in py::splitlines(&rows) {
            if let Some(path) = line.strip_prefix("worktree ") {
                let mut w = Obj::new();
                w.insert("path".into(), json!(py::realpath(path)));
                w.insert("branch".into(), json!(""));
                works.push(w);
                stands.push(String::new());
            } else if let (Some(cur), Some(stand)) = (works.last_mut(), stands.last_mut()) {
                if let Some(b) = line.strip_prefix("branch ") {
                    let b = b.strip_prefix("refs/heads/").unwrap_or(b);
                    cur.insert("branch".into(), json!(b));
                } else if let Some(commit) = line.strip_prefix("HEAD ") {
                    *stand = commit.to_string();
                }
            }
        }
        if works.is_empty() {
            return Ok(None);
        }
        let first = s_of(at(&works[0], "path")).to_string();
        let (main, whole) = match s_of(at(&works[0], "branch")) {
            "" => ("HEAD".to_string(), "HEAD".to_string()),
            b => (b.to_string(), format!("refs/heads/{b}")),
        };
        // (the main branch by the commit it is at, where git has said which)
        let trunk = (commit(&stands[0])).then(|| stands[0].clone());
        for (w, stand) in works.iter_mut().zip(&stands) {
            let path = s_of(at(w, "path")).to_string();
            let is_main = path == first;
            w.insert("main".into(), json!(is_main));
            // (one in a folder that is shut is not looked at, not even whether it is there)
            let shut = self.closed_real(&path);
            let there = !shut && py::isdir(&path);
            let status = (there.then(|| git_status(&path, &["status", "--porcelain"], 6.0, &[])))
                .flatten()
                .map(|(said, all)| (py::splitlines(&said).len(), all));
            w.insert("dirty".into(), json!(status.map(|s| s.0)));
            if !shut && gone(&path) {
                w.insert("gone".into(), json!(true));
            } else if !status.is_some_and(|s| s.1) {
                w.insert("unsure".into(), json!(true));
            }
            // (git's line cut at NUL, which a commit's message cannot hold and white space taken off its ends is not)
            let last = if there {
                let said = ["log", "-1", "--format=%ct%x00%h%x00%s"];
                (if commit(stand) {
                    told.git_of(root, &[said[0], said[1], said[2], stand, "--"])
                } else {
                    git(&path, &said)
                })
                .unwrap_or_default()
                .splitn(3, '\0')
                .map(String::from)
                .collect()
            } else {
                vec![]
            };
            let (when, head, subject) = if last.len() == 3 {
                (
                    json!(py::float(&json!(last[0]))?),
                    json!(last[1]),
                    json!(py_slice(&last[2], 0, 160)),
                )
            } else {
                (json!(0), json!(""), json!(""))
            };
            w.insert("at".into(), when);
            w.insert("head".into(), head);
            w.insert("subject".into(), subject);
            if !is_main && !stand.is_empty() {
                let count = ["rev-list", "--left-right", "--count"];
                let said = match trunk.as_ref().filter(|_| commit(stand)) {
                    Some(trunk) => {
                        let both = format!("{trunk}...{stand}");
                        told.git_of(root, &[count[0], count[1], count[2], &both, "--"])
                    }
                    None => {
                        let both = format!("{whole}...{stand}");
                        git(root, &[count[0], count[1], count[2], &both])
                    }
                }
                .unwrap_or_default();
                let n = py::split(&said);
                let (behind, ahead) = if n.len() == 2 {
                    (json!(py::int_str(n[0])?), json!(py::int_str(n[1])?))
                } else {
                    (Value::Null, Value::Null)
                };
                w.insert("behind".into(), behind);
                w.insert("ahead".into(), ahead);
            }
        }
        // (the branch it follows, by its whole name too; none for a commit with no branch)
        let follows = (whole != "HEAD")
            .then(|| told.git(root, &["for-each-ref", "--format=%(upstream)", &whole]))
            .flatten()
            .filter(|u| !u.is_empty());
        let said = follows
            .and_then(|u| {
                let both = format!("{whole}...{u}");
                told.git(root, &["rev-list", "--left-right", "--count", &both])
            })
            .unwrap_or_default();
        let up = py::split(&said);
        let (ahead, behind) = if up.len() == 2 {
            (json!(py::int_str(up[0])?), json!(py::int_str(up[1])?))
        } else {
            (Value::Null, Value::Null)
        };
        let tag =
            (told.git(root, &["describe", "--tags", "--abbrev=0", &whole])).unwrap_or_default();
        let url = web_url(told.git(root, &["remote", "get-url", "origin"]).as_deref());
        let mut out = Obj::new();
        out.insert("main".into(), json!(main));
        out.insert("works".into(), json!(works));
        out.insert("ahead".into(), ahead);
        out.insert("behind".into(), behind);
        out.insert("tag".into(), json!(tag));
        out.insert("url".into(), json!(url));
        out.insert("at".into(), json!(now()));
        Ok(Some(out))
    }

    /// Git facts, the projects with sessions first, every half minute (one with nothing going on, every ten). One pass
    /// of the Python's loop: ALL the sessions of the last collect (`deck.all`), SHOWN the projects the page shows
    /// (`deck.projects_shown`, None before the first layout), NOTE the deck's line for the page's events. The seconds
    /// to rest before the next.
    pub fn facts_loop(
        &self,
        all: &[Obj],
        shown: Option<&HashSet<String>>,
        note: &dyn Fn(&str, bool),
    ) -> f64 {
        let busy: HashSet<String> = all
            .iter()
            .filter_map(|s| s.get("project").and_then(Value::as_str).map(String::from))
            .collect();
        let shown = shown.unwrap_or(&busy);
        let known: Vec<Value> = self.st().known.values().cloned().collect();
        for p in known {
            let Value::Object(p) = p else { continue };
            let key = s_of(at(&p, "key")).to_string();
            let f = self.st().facts.get(&key).cloned();
            let fresh = f.as_ref().is_some_and(|f| {
                truthy(f)
                    && now() - py::num0(&f["at"]) < if busy.contains(&key) { 30.0 } else { 600.0 }
            });
            if !truthy(at(&p, "git")) || !shown.contains(&key) || fresh {
                continue;
            }
            match self.git_facts(&p) {
                Ok(got) => {
                    let got = got
                        .map(Value::Object)
                        .unwrap_or_else(|| json!({"at": now(), "works": [], "none": true}));
                    self.st().facts.insert(key, got);
                }
                Err(e) => {
                    let kind = e
                        .downcast_ref::<py::Raised>()
                        .map_or("Exception", |r| r.kind.as_str())
                        .to_string();
                    let e = format!("{kind}({})", py::repr_str(&e.to_string()));
                    note(
                        sturnus_base::tx(
                            &format!("读 git 出错：{e}"),
                            &format!("git read failed: {e}"),
                        ),
                        false,
                    );
                    break;
                }
            }
        }
        5.0
    }
}

impl api::Projects for Projects {
    fn known(&self) -> Obj {
        self.st().known.clone()
    }

    fn known_of(&self, key: &str) -> Option<Obj> {
        match self.st().known.get(key) {
            Some(Value::Object(p)) => Some(p.clone()),
            _ => None,
        }
    }

    fn ws_channel(&self, wkey: &str) -> Option<Obj> {
        Projects::ws_channel(self, wkey)
    }

    fn r#where(&self, p: &str) -> Obj {
        Projects::r#where(self, p)
    }

    fn attribute(&self, s: &mut Obj) -> bool {
        Projects::attribute(self, s)
    }

    fn workspace_paths(&self) -> Vec<String> {
        Projects::workspace_paths(self)
    }

    fn holds_projects(&self, p: &str) -> bool {
        self.holds(p)
    }

    fn places_clear(&self) {
        self.st().places.clear();
    }

    fn settle(&self, s: &mut Obj, ws: &str, how: &str) {
        Projects::settle(self, s, ws, how)
    }

    fn wpath(&self, wkey: &str) -> Option<String> {
        Projects::wpath(self, wkey)
    }

    fn facts_of(&self, key: &str) -> Value {
        self.st().facts.get(key).cloned().unwrap_or(Value::Null)
    }

    fn configured(&self) -> Vec<String> {
        Projects::configured(self)
    }

    fn ever_has(&self, ws: &str) -> bool {
        self.st().ever.contains(ws)
    }

    fn projects_in(&self, ws: &str) -> Vec<Obj> {
        Projects::projects_in(self, ws)
    }

    fn set_manual(&self, sid: &str, value: &str) {
        Projects::set_manual(self, sid, value)
    }

    fn facts_loop(
        &self,
        all: &[Obj],
        shown: Option<&HashSet<String>>,
        note: &dyn Fn(&str, bool),
    ) -> f64 {
        Projects::facts_loop(self, all, shown, note)
    }
}
