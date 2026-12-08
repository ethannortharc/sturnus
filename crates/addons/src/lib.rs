//! addons - what other programs add to Sturnus (a port of addons.py).
//!
//! An add-on is a folder holding an addon.json and one program. Sturnus knows nothing of what an add-on is for; it gives
//! it four things, each asked for in addon.json:
//!
//!   events     it is told when a session starts, a turn ends, a session ends. amail's hooks leave a line in the mailbox
//!              and the service hands the lines over within seconds, several at once
//!   tasks      the service runs it every so many seconds, and shows that on the By the clock page
//!   settings   fields the person fills in under Settings -> Add-ons. The values go to the add-on; Sturnus keeps none
//!   state      what it shows there: a line on how it stands, a few rows, links
//!
//! The program runs as a process of its own (never loaded into the service) and puts nothing of its own into the page:
//!
//!   PROGRAM events      stdin {"events": [{"event", "agent", "session", "cwd", "transcript", "at"}, ...]}
//!   PROGRAM task ID     stdin {}
//!   PROGRAM set         stdin {"values": {ID: text, ...}}
//!   PROGRAM state       stdin {}
//!
//! It answers with one JSON object on stdout: {"ok": true|false, "note": text}, and for state {"ready", "status", "rows",
//! "links", "settings"}. docs/addons.md has all of it. An add-on is put in by the person at this machine's command line
//! (sturnus addon add DIR), never from the page: it is a program that runs as them.
//!
//! Each add-on has one piece of work going at a time (events, a task, or being given its settings), in a thread of its
//! own, so a slow one holds up no other; state may be asked for meanwhile. While one is off, Sturnus runs none of its
//! tasks and hands it no events: only state and set, which it needs before it can be switched on.
//!
//! What the Python module took from the deck at `setup` (amail's mailbox, `tx`, the settings read and saved, where the
//! add-ons live) is a `Setup` here, given to each function that needs it.

pub mod py;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Once, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::Result;
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sturnus_base::{Lang, now, py_slice};

use crate::py::{
    chmod, copytree, eq, get, makedirs, mtime_ns, or, os_error, pjoin, py_repr, py_str, realpath,
    relpath, repr_str, rmtree, splitlines, strerror, strip, temporary_file, text, truthy, walk,
};

pub const API: i64 = 1; // (the version of this arrangement: an add-on written for a later one is not loaded)
pub static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]{1,30}$").unwrap());
pub const EVENTS: [&str; 3] = ["session_start", "turn_end", "session_end"];
pub const KINDS: [&str; 3] = ["text", "url", "secret"];

/// Seconds one run of each verb has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    pub state: u64,
    pub set: u64,
    pub events: u64,
    pub task: u64,
}

pub const TIMES: Times = Times {
    state: 20,
    set: 60,
    events: 900,
    task: 900,
};

impl Times {
    pub fn of(&self, verb: &str) -> u64 {
        match verb {
            "state" => self.state,
            "set" => self.set,
            "events" => self.events,
            _ => self.task,
        }
    }
}

pub const ANSWER: usize = 1 << 20; // (an answer is at most this long)
/// (seconds between looks at what the hooks left and at the clock)
pub static TICK: LazyLock<f64> = LazyLock::new(|| {
    std::env::var("STURNUS_ADDON_TICK")
        .ok()
        .filter(|v| !v.is_empty())
        .and_then(|v| strip(&v).parse::<f64>().ok())
        .filter(|t| t.is_finite() && *t >= 0.0)
        .unwrap_or(5.0)
});
// (Python's `\s` is Unicode's white space and the separators 0x1c-0x1f; the regex crate's is the first only)
pub static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^https?://[^\s\x1C-\x1F<>"'`]{1,500}$"#).unwrap());
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^https?://[^\s\x1C-\x1F]+$").unwrap());
static RUNNING: Mutex<Vec<i32>> = Mutex::new(Vec::new()); // (the programs at work now: stopped when the service is)
static AT_EXIT: Once = Once::new();

static NULL: Value = Value::Null;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The words the page shows: Chinese or English, by the request's language (the deck's `tx`).
pub type Tx = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;
/// The settings as the deck reads them (`config()`).
pub type Config = Arc<dyn Fn() -> Value + Send + Sync>;
/// The settings changed by a patch of keys and saved (`save_config(patch)`).
pub type SaveConfig = Arc<dyn Fn(Map<String, Value>) -> Result<()> + Send + Sync>;

/// What the Python module was given by the deck at `setup`, and its module-wide values.
pub struct Setup {
    /// amail's mailbox (`A.HOME`): its hooks leave the events in `addons/ID/` there
    pub amail: PathBuf,
    pub tx: Tx,
    pub config: Config,
    pub save_config: SaveConfig,
    /// where the add-ons live (`HOME`)
    pub home: PathBuf,
    /// seconds one run of each verb has (`TIMES`)
    pub times: Mutex<Times>,
}

impl Setup {
    fn tx(&self, zh: &str, en: &str) -> String {
        (self.tx)(zh, en)
    }
}

pub fn setup(
    amail: impl Into<PathBuf>,
    tx_: Tx,
    config_: Config,
    save_config_: SaveConfig,
    share: &Path,
) -> Arc<Setup> {
    Arc::new(Setup {
        amail: amail.into(),
        tx: tx_,
        config: config_,
        save_config: save_config_,
        home: std::env::var_os("STURNUS_ADDONS")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| share.join("addons")), // (another one: a second deck to try things on)
        times: Mutex::new(TIMES),
    })
}

/// An exception as Python's `repr` writes it (`KeyError('scan')`), for what is said on the page as the Python says it.
#[derive(Debug)]
pub struct Raised(pub String);

impl std::fmt::Display for Raised {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Raised {}

/// The `OSError` Python raises for this error, as an error.
pub fn raise_io(e: std::io::Error) -> anyhow::Error {
    let Some(n) = e.raw_os_error() else {
        return Raised(format!("OSError({})", repr_str(&e.to_string()))).into();
    };
    let name = match n {
        libc::ENOENT => "FileNotFoundError",
        libc::EACCES | libc::EPERM => "PermissionError",
        libc::EEXIST => "FileExistsError",
        libc::ENOTDIR => "NotADirectoryError",
        libc::EISDIR => "IsADirectoryError",
        libc::EINTR => "InterruptedError",
        libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS => "BlockingIOError",
        libc::ECHILD => "ChildProcessError",
        libc::EPIPE | libc::ESHUTDOWN => "BrokenPipeError",
        libc::ECONNABORTED => "ConnectionAbortedError",
        libc::ECONNREFUSED => "ConnectionRefusedError",
        libc::ECONNRESET => "ConnectionResetError",
        libc::ESRCH => "ProcessLookupError",
        libc::ETIMEDOUT => "TimeoutError",
        _ => "OSError",
    };
    Raised(format!("{name}({n}, {})", repr_str(&strerror(n)))).into()
}

/// `repr(e)` of an error: as the Python would write the exception where it is one the Python raises, else the error's
/// words in the same shape.
pub fn err_repr(e: &anyhow::Error) -> String {
    match e.downcast_ref::<Raised>() {
        Some(r) => r.0.clone(),
        None => format!("Error({})", repr_str(&e.to_string())),
    }
}

fn panic_repr(p: &(dyn std::any::Any + Send)) -> String {
    let text = p
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    format!("panic({})", repr_str(&text))
}

extern "C" fn stop_running() {
    if let Ok(r) = RUNNING.try_lock() {
        for pid in r.iter() {
            // SAFETY: killpg sends a signal to the group a program of ours leads.
            unsafe {
                libc::killpg(*pid, libc::SIGKILL);
            }
        }
    }
}

/// A program and whatever it started (it runs in a group of its own) are stopped.
fn stop(pid: i32, waited: &Receiver<std::io::Result<ExitStatus>>) {
    // SAFETY: killpg sends a signal to the group the program leads.
    unsafe {
        libc::killpg(pid, libc::SIGKILL);
    }
    let _ = waited.recv_timeout(Duration::from_secs(5));
}

/// An add-on's turn, held: given back when this is dropped.
pub struct Held {
    pub got: bool,
    file: File,
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.got {
            // SAFETY: flock on a file this holds open.
            unsafe {
                libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}

/// An add-on's turn, across the service and the command line: its program at work, or its folder being changed, one
/// at a time. Gives `got: false` when it was not free within WAIT seconds (None: waits as long as it takes).
pub fn held(ad: &Setup, aid: &str, wait: Option<f64>) -> Result<Held> {
    makedirs(&ad.home, 0o700).map_err(raise_io)?;
    let file = File::create(ad.home.join(format!(".{aid}.lock"))).map_err(raise_io)?;
    let end = wait.map(|w| now() + w);
    let mut got = false;
    while !got {
        // SAFETY: flock on a file this holds open.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            got = true;
        } else {
            if end.is_some_and(|e| now() >= e) {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(Held { got, file })
}

/// A piece of text an add-on gives, in Chinese and English: {"zh", "en"} when it has both, else the one for both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Words {
    pub zh: String,
    pub en: String,
}

impl Words {
    /// `words[lang]`.
    pub fn of(&self, lang: &str) -> &str {
        if lang == "en" { &self.en } else { &self.zh }
    }
}

pub fn words(v: &Value, room: usize) -> Words {
    let (zh, en) = match v {
        Value::Object(o) => (o.get("zh").unwrap_or(&NULL), o.get("en").unwrap_or(&NULL)),
        other => (other, other),
    };
    let cut = |x: &Value| match x {
        Value::String(_) | Value::Number(_) => py_slice(&py_str(x), 0, room).to_string(),
        _ => String::new(),
    };
    let (zh, en) = (cut(zh), cut(en));
    Words {
        zh: if zh.is_empty() {
            en.clone()
        } else {
            zh.clone()
        },
        en: if en.is_empty() { zh } else { en },
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Task {
    pub id: String,
    pub every: i64,
    pub name: Words,
    pub about: Words,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    pub id: String,
    pub kind: String,
    pub name: Words,
    pub hint: Words,
}

/// What an addon.json says, checked.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Manifest {
    pub id: String,
    pub api: i64,
    pub version: String,
    pub name: Words,
    pub about: Words,
    pub run: String,
    pub events: Vec<String>,
    pub tasks: Vec<Task>,
    pub settings: Vec<Setting>,
}

/// `int` of JSON that is one (not a bool, not a float).
fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) if !n.is_f64() => n.as_i64(),
        _ => None,
    }
}

/// The words Python gives bytes that are not UTF-8 (`'utf-8' codec can't decode …`).
fn utf8_error(b: &[u8], e: std::str::Utf8Error) -> String {
    let pos = e.valid_up_to();
    let byte = b[pos];
    let why = match e.error_len() {
        None => "unexpected end of data",
        Some(_) if (0x80..0xc2).contains(&byte) || byte >= 0xf5 => "invalid start byte",
        Some(_) => "invalid continuation byte",
    };
    format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {pos}: {why}")
}

fn is_link(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// `os.access(p, os.X_OK)`.
fn runnable(p: &str) -> bool {
    std::ffi::CString::new(p).is_ok_and(|c| {
        // SAFETY: access reads the path given.
        unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
    })
}

/// What iterating a value gives, where it is a list (a value that is no list and not empty gives what is not an
/// object, so that it is refused as one).
fn items(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        v if truthy(v) => vec![Value::Null],
        _ => Vec::new(),
    }
}

/// An add-on's addon.json, checked: what it says, or what is wrong with it.
pub fn read(folder: &Path) -> std::result::Result<Manifest, String> {
    let folder = folder.to_string_lossy().into_owned();
    let file = pjoin(&folder, "addon.json");
    let m: Value = match fs::read(&file) {
        Err(e) => {
            return Err(format!(
                "its addon.json cannot be read: {}",
                os_error(&e, Some(&file))
            ));
        }
        Ok(b) => match std::str::from_utf8(&b) {
            Err(e) => {
                return Err(format!(
                    "its addon.json cannot be read: {}",
                    utf8_error(&b, e)
                ));
            }
            // (read as `json.load` reads it, and refused in its words)
            Ok(s) => match sturnus_base::py::loads(s) {
                Ok(v) => v,
                Err(e) => return Err(format!("its addon.json cannot be read: {e}")),
            },
        },
    };
    let Value::Object(m) = m else {
        return Err("its addon.json is not an object".into());
    };
    let g = |k: &str| m.get(k).unwrap_or(&NULL);
    let (aid, api, prog) = (g("id"), g("api"), g("run"));
    let Some(aid) = aid.as_str().filter(|a| ID.is_match(a)) else {
        return Err(
            "its id must be 2 to 31 lowercase letters, digits or dashes, a letter first".into(),
        );
    };
    let Some(api_n) = int_of(api).filter(|n| (1..=API).contains(n)) else {
        return Err(format!(
            "it is written for add-on arrangement {}; this Sturnus has {API}",
            py_repr(api)
        ));
    };
    let Some(prog) = prog.as_str().filter(|p| {
        !p.is_empty() && !p.starts_with('/') && !p.replace('\\', "/").split('/').any(|x| x == "..")
    }) else {
        return Err("its \"run\" must name a program inside its own folder".into());
    };
    let full = pjoin(&folder, prog);
    if is_link(&full) || !realpath(&full).starts_with(&(realpath(&folder) + "/")) {
        return Err("its \"run\" must name a program inside its own folder, not a link".into());
    }
    if !Path::new(&full).is_file() || !runnable(&full) {
        return Err(format!(
            "its program {prog} is not there, or may not be run"
        ));
    }
    let events = or(g("events"), json!([]));
    let events: Vec<String> = match &events {
        Value::Array(a)
            if a.iter()
                .all(|e| e.as_str().is_some_and(|e| EVENTS.contains(&e))) =>
        {
            a.iter()
                .filter_map(|e| e.as_str().map(String::from))
                .collect()
        }
        _ => {
            return Err(format!(
                "it asks for an event this Sturnus does not have (it has: {})",
                EVENTS.join(", ")
            ));
        }
    };
    let (mut tasks, mut settings) = (Vec::<Task>::new(), Vec::<Setting>::new());
    for t in items(g("tasks")) {
        let Some(id) = t
            .get("id")
            .and_then(Value::as_str)
            .filter(|i| t.is_object() && ID.is_match(i))
        else {
            return Err("each task needs an id of lowercase letters, digits or dashes".into());
        };
        let Some(every) = int_of(get(&t, "every")).filter(|e| (60..=7 * 86400).contains(e)) else {
            return Err(format!(
                "task {id}: \"every\" is in seconds, from 60 to a week"
            ));
        };
        tasks.push(Task {
            id: id.into(),
            every,
            name: words(&or(get(&t, "name"), id), 60),
            about: words(get(&t, "about"), 300),
        });
    }
    for s in items(g("settings")) {
        let kind = match s.get("kind") {
            None => Some("text"),
            Some(k) => k.as_str().filter(|k| KINDS.contains(k)),
        };
        let (Some(id), Some(kind)) = (
            s.get("id")
                .and_then(Value::as_str)
                .filter(|i| s.is_object() && ID.is_match(i)),
            kind,
        ) else {
            return Err(format!(
                "each setting needs an id and a kind ({})",
                KINDS.join(", ")
            ));
        };
        settings.push(Setting {
            id: id.into(),
            kind: kind.into(),
            name: words(&or(get(&s, "name"), id), 60),
            hint: words(get(&s, "hint"), 120),
        });
    }
    let distinct = |ids: Vec<&String>| ids.iter().collect::<HashSet<_>>().len() == ids.len();
    if tasks.len() > 6
        || settings.len() > 8
        || !distinct(tasks.iter().map(|t| &t.id).collect())
        || !distinct(settings.iter().map(|s| &s.id).collect())
    {
        return Err("at most 6 tasks and 8 settings, each id once".into());
    }
    let mut once = Vec::<String>::new();
    for e in events {
        if !once.contains(&e) {
            once.push(e);
        }
    }
    Ok(Manifest {
        id: aid.into(),
        api: api_n,
        version: py_slice(&text(g("version")), 0, 20).into(),
        name: words(&or(g("name"), aid), 40),
        about: words(g("about"), 500),
        run: prog.into(),
        events: once,
        tasks,
        settings,
    })
}

pub fn conf(ad: &Setup) -> Map<String, Value> {
    match (ad.config)().get("addons") {
        Some(Value::Object(c)) => c
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Map::new(),
    }
}

/// `list(v or [])`: a list as it is, a text's characters, a dict's keys.
fn list_of(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.clone()),
        Value::String(s) => s.chars().map(|c| Value::String(c.into())).collect(),
        Value::Object(o) => o.keys().map(|k| Value::String(k.clone())).collect(),
        _ => json!([]),
    }
}

/// What the settings keep of an add-on: whether it is on, and the events it wants (amail's hook reads just these).
pub fn keep(
    ad: &Setup,
    aid: &str,
    on: Option<bool>,
    events: Option<&[String]>,
    gone: bool,
) -> Result<Map<String, Value>> {
    let mut c = conf(ad);
    if gone {
        c.shift_remove(aid);
    } else {
        let was = c.get(aid).cloned().unwrap_or(json!({}));
        let on = on.unwrap_or_else(|| truthy(get(&was, "on")));
        let events = match events {
            None => list_of(get(&was, "events")),
            Some(e) => json!(e),
        };
        c.insert(aid.into(), json!({"on": on, "events": events}));
    }
    (ad.save_config)(Map::from_iter([(
        "addons".into(),
        Value::Object(c.clone()),
    )]))?;
    Ok(c)
}

/// `os.rename`'s error as Python words it, with both names.
fn rename(a: &str, b: &str) -> std::result::Result<(), String> {
    fs::rename(a, b).map_err(|e| match e.raw_os_error() {
        Some(n) => format!(
            "[Errno {n}] {}: {} -> {}",
            strerror(n),
            repr_str(a),
            repr_str(b)
        ),
        None => e.to_string(),
    })
}

/// What `ignore_patterns('__pycache__', '.git', '.DS_Store', '*.pyc')` leaves out of an add-on's copy.
fn ignored(name: &str) -> bool {
    matches!(name, "__pycache__" | ".git" | ".DS_Store") || name.ends_with(".pyc")
}

/// Put the add-on in folder SRC into Sturnus, or replace the one of its id; whether it is on stays as it was.
/// Its files are copied: later changes to SRC reach Sturnus when it is added again. -> what it says, or why not
pub fn add(ad: &Setup, src: &Path) -> Result<std::result::Result<Manifest, String>> {
    let src = realpath(&src.to_string_lossy());
    let m = match read(Path::new(&src)) {
        Ok(m) => m,
        Err(why) => return Ok(Err(why)),
    };
    let (mut files, mut size) = (0u64, 0u64);
    for w in walk(&src) {
        // (links are not followed, and none may be there: what is copied is what was counted)
        for (n, is_name) in w
            .dirs
            .iter()
            .map(|n| (n, false))
            .chain(w.names.iter().map(|n| (n, true)))
        {
            let f = pjoin(&w.dir, n);
            if is_link(&f) {
                return Ok(Err(format!(
                    "{} is a link; an add-on's folder holds its own files only",
                    relpath(&f, &src)
                )));
            }
            if is_name {
                files += 1;
                if let Ok(md) = fs::metadata(&f) {
                    size += md.len();
                }
            }
        }
    }
    if files > 300 || size > 20 << 20 {
        return Ok(Err(format!(
            "an add-on is a small folder of its own; this one holds {files} files, {} MB",
            size >> 20
        )));
    }
    let home = ad.home.to_string_lossy().into_owned();
    let (dest, new, old) = (
        pjoin(&home, &m.id),
        pjoin(&home, &format!(".{}.new", m.id)),
        pjoin(&home, &format!(".{}.old", m.id)),
    );
    {
        let free = held(ad, &m.id, Some(30.0))?;
        if !free.got {
            return Ok(Err("it is at work now; add it again when it is done".into()));
        }
        for d in [&new, &old] {
            rmtree(Path::new(d));
        }
        let copied = (|| -> std::result::Result<(), String> {
            copytree(&src, &new, &ignored).map_err(|e| e.to_string())?;
            chmod(&new, 0o700).map_err(|e| os_error(&e, Some(&new)))?;
            if Path::new(&dest).is_dir() {
                rename(&dest, &old)?;
            }
            rename(&new, &dest)
        })();
        if let Err(e) = copied {
            rmtree(Path::new(&new));
            if Path::new(&old).is_dir() && !Path::new(&dest).is_dir() {
                fs::rename(&old, &dest).map_err(raise_io)?; // (the one that was there is put back)
            }
            return Ok(Err(format!(
                "it could not be copied: {}",
                py_slice(&e, 0, 300)
            )));
        }
        rmtree(Path::new(&old));
    }
    keep(ad, &m.id, None, Some(&m.events), false)?;
    Ok(Ok(m))
}

/// Take an add-on out. -> '' when it is gone, else why not.
pub fn remove(ad: &Setup, aid: &str) -> Result<String> {
    if !ID.is_match(aid) || !ad.home.join(aid).is_dir() {
        return Ok(format!("no add-on {aid}"));
    }
    {
        let free = held(ad, aid, Some(30.0))?;
        if !free.got {
            return Ok("it is at work now; take it out when it is done".into());
        }
        rmtree(&ad.home.join(aid));
    }
    rmtree(&ad.amail.join("addons").join(aid));
    let _ = fs::remove_file(ad.home.join(format!(".{aid}.lock")));
    keep(ad, aid, None, None, true)?;
    Ok(String::new())
}

/// When an add-on's task is next due (0: not yet set) and how its last run went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    pub next: f64,
    pub last: Option<Value>,
}

/// What the service knows of one add-on: what it is doing ('', 'events', 'set', 'task ID'), what went wrong as last
/// said, its folder, when its addon.json changed, what it says (or why it cannot be read), how it says it stands, and
/// its tasks' clocks.
#[derive(Debug, Default)]
pub struct It {
    pub busy: String,
    pub said: Option<Words>,
    pub dir: PathBuf,
    pub at: i64,
    pub m: Option<Manifest>,
    pub error: Option<String>,
    pub state: Option<Value>,
    pub tasks: HashMap<String, Clock>,
}

/// One add-on of the service's: the same one as long as its folder is there, whatever its addon.json says meanwhile.
#[derive(Debug)]
pub struct Item {
    pub id: String,
    s: Mutex<It>,
}

impl Item {
    pub fn lock(&self) -> MutexGuard<'_, It> {
        lock(&self.s)
    }
}

/// What the page is told went wrong (text, whether all is well).
pub type Note = Arc<dyn Fn(&str, bool) + Send + Sync>;
/// The page shows how the add-ons stand at once, not at its next collect.
pub type Tell = Arc<dyn Fn() + Send + Sync>;
/// The language of the request being handled.
pub type LangOf = Arc<dyn Fn() -> Lang + Send + Sync>;

/// The add-ons on this machine: read from their folders, asked how they stand, told of events, run by the clock.
pub struct Addons {
    pub ad: Arc<Setup>,
    pub note: Note,
    pub tell: Tell,
    pub lang: LangOf,
    pub items: Mutex<BTreeMap<String, Arc<Item>>>,
    pub conf: Mutex<Map<String, Value>>,
    pub gone: Mutex<HashMap<String, f64>>,
    scanning: Mutex<()>,
}

/// `round(x, 1)`.
fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}

impl Addons {
    pub fn new(
        ad: Arc<Setup>,
        note: Option<Note>,
        tell: Option<Tell>,
        lang: Option<LangOf>,
    ) -> Result<Arc<Addons>> {
        let a = Arc::new(Addons {
            ad,
            note: note.unwrap_or_else(|| Arc::new(|_: &str, _: bool| {})),
            tell: tell.unwrap_or_else(|| Arc::new(|| {})),
            lang: lang.unwrap_or_else(|| Arc::new(|| Lang::Zh)),
            items: Mutex::new(BTreeMap::new()),
            conf: Mutex::new(Map::new()),
            gone: Mutex::new(HashMap::new()),
            scanning: Mutex::new(()),
        });
        a.scan()?;
        Ok(a)
    }

    fn tx(&self, zh: &str, en: &str) -> String {
        self.ad.tx(zh, en)
    }

    fn lang_name(&self) -> &'static str {
        if (self.lang)() == Lang::En {
            "en"
        } else {
            "zh"
        }
    }

    /// The add-ons as they are now, in the order of their names.
    pub fn snapshot(&self) -> Vec<Arc<Item>> {
        lock(&self.items).values().cloned().collect()
    }

    pub fn item(&self, aid: &str) -> Option<Arc<Item>> {
        lock(&self.items).get(aid).cloned()
    }

    /// The add-ons installed now; one whose addon.json changed is read again (it stays the same add-on: what it is
    /// doing, and when its tasks last ran, go on). True when the list changed.
    pub fn scan(&self) -> Result<bool> {
        let _one = lock(&self.scanning);
        let mut names: Vec<String> = fs::read_dir(&self.ad.home)
            .map(|rd| {
                rd.flatten()
                    .map(|e| String::from_utf8_lossy(e.file_name().as_bytes()).into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let was_items = lock(&self.items).clone();
        let (mut found, mut changed) = (BTreeMap::new(), false);
        for n in names {
            let d = self.ad.home.join(&n);
            if n.starts_with('.') {
                continue;
            }
            let Ok(md) = fs::metadata(d.join("addon.json")) else {
                continue;
            };
            let at = mtime_ns(&md);
            let it = was_items.get(&n);
            if let Some(it) = it
                && it.lock().at == at
            {
                found.insert(n, it.clone());
                continue;
            }
            let (m, why) = match read(&d) {
                Ok(m) if m.id != n => (None, Some("its folder is not named by its id".to_string())),
                Ok(m) => (Some(m), None),
                Err(why) => (None, Some(why)),
            };
            let it = it.cloned().unwrap_or_else(|| {
                Arc::new(Item {
                    id: n.clone(),
                    s: Mutex::new(It::default()),
                })
            });
            {
                let mut s = it.lock();
                let mut was = std::mem::take(&mut s.tasks);
                s.tasks = m
                    .iter()
                    .flat_map(|m| &m.tasks)
                    .map(|t| (t.id.clone(), was.remove(&t.id).unwrap_or_default()))
                    .collect();
                s.dir = d;
                s.at = at;
                s.m = m;
                s.error = why;
                s.state = None;
            }
            found.insert(n, it);
            changed = true;
        }
        changed = changed || !found.keys().eq(was_items.keys());
        *lock(&self.items) = found.clone();
        *lock(&self.conf) = conf(&self.ad);
        for (n, it) in &found {
            // (the hook reads the wanted events from the settings: kept as addon.json has them)
            let Some(events) = it.lock().m.as_ref().map(|m| m.events.clone()) else {
                continue;
            };
            let kept = lock(&self.conf)
                .get(n)
                .and_then(|c| c.get("events"))
                .cloned()
                .unwrap_or(Value::Null);
            if !eq(&kept, &json!(events)) {
                let c = keep(&self.ad, n, None, Some(&events), false)?;
                *lock(&self.conf) = c;
            }
        }
        let now = now();
        let names: Vec<String> = lock(&self.conf).keys().cloned().collect();
        for n in names {
            // (what the settings still hold of one that is gone for a minute goes too: the hook leaves it nothing more)
            if found.contains_key(&n) {
                lock(&self.gone).remove(&n);
            } else if now - *lock(&self.gone).entry(n.clone()).or_insert(now) > 60.0 {
                let c = keep(&self.ad, &n, None, None, true)?;
                *lock(&self.conf) = c;
                lock(&self.gone).remove(&n);
            }
        }
        Ok(changed)
    }

    pub fn on(&self, aid: &str) -> bool {
        let Some(it) = self.item(aid) else {
            return false;
        };
        if it.lock().m.is_none() {
            return false;
        }
        truthy(lock(&self.conf).get(aid).map_or(&NULL, |c| get(c, "on")))
    }

    /// An add-on's turn is taken for a piece of work, unless one is going.
    pub fn claim(&self, it: &Item, what: &str) -> bool {
        let mut s = it.lock();
        if !s.busy.is_empty() {
            return false;
        }
        s.busy = what.into();
        true
    }

    pub fn release(&self, it: &Item) {
        it.lock().busy = String::new();
    }

    /// One run of an add-on's program: what it answered, with "ok" always there and, when it failed, a "note" why.
    /// It runs in a process group of its own, so that when its time is up, or it is done, nothing of it stays behind;
    /// what it prints goes to a file, so a program that prints without end fills no memory here.
    pub fn call(
        &self,
        it: &Item,
        verb: &str,
        arg: Option<&str>,
        data: Option<&Value>,
    ) -> Result<Map<String, Value>> {
        let timeout = lock(&self.ad.times).of(verb);
        let (dir, run) = {
            let s = it.lock();
            (s.dir.clone(), s.m.as_ref().map(|m| m.run.clone()))
        };
        let Some(run) = run else {
            return Err(
                Raised("TypeError(\"'NoneType' object is not subscriptable\")".into()).into(),
            );
        };
        let dir_s = dir.to_string_lossy().into_owned();
        let prog = pjoin(&dir_s, &run);
        let mut args = vec![verb.to_string()];
        if let Some(a) = arg.filter(|a| !a.is_empty()) {
            args.push(a.into());
        }
        let (mut out, mut err) = (
            temporary_file().map_err(raise_io)?,
            temporary_file().map_err(raise_io)?,
        );
        let mut cmd = Command::new(&prog);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(out.try_clone().map_err(raise_io)?)
            .stderr(err.try_clone().map_err(raise_io)?)
            .current_dir(&dir)
            .env("STURNUS_ADDON", &it.id)
            .env("STURNUS_LANG", self.lang_name())
            .env("STURNUS_API", API.to_string());
        // SAFETY: setsid is async-signal-safe; the program gets a session and process group of its own, as
        // Popen(start_new_session=True) gives it.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let name = if dir.is_dir() { prog.clone() } else { dir_s };
                return Ok(Map::from_iter([
                    ("ok".into(), json!(false)),
                    (
                        "note".into(),
                        json!(py_slice(&os_error(&e, Some(&name)), 0, 300)),
                    ),
                ]));
            }
        };
        AT_EXIT.call_once(|| {
            // SAFETY: the function given only signals the groups of the programs still at work.
            unsafe {
                libc::atexit(stop_running);
            }
        });
        let pid = child.id() as i32;
        lock(&RUNNING).push(pid);
        let input = py::dumps(data.filter(|d| truthy(d)).unwrap_or(&json!({})), true).into_bytes();
        let stdin = child.stdin.take();
        std::thread::spawn(move || {
            if let Some(mut i) = stdin {
                let _ = i.write_all(&input);
            }
        });
        let (wtx, wrx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = wtx.send(child.wait());
        });
        let waited = wrx.recv_timeout(Duration::from_secs(timeout));
        stop(pid, &wrx);
        lock(&RUNNING).retain(|p| *p != pid);
        let status = match waited {
            Ok(s) => s.map_err(raise_io)?,
            Err(_) => {
                return Ok(Map::from_iter([
                    ("ok".into(), json!(false)),
                    (
                        "note".into(),
                        json!({"zh": format!("{timeout} 秒没做完，停掉了"), "en": format!("not done in {timeout} seconds; stopped")}),
                    ),
                ]));
            }
        };
        let code = status
            .code()
            .unwrap_or_else(|| -status.signal().unwrap_or(0));
        out.seek(SeekFrom::Start(0)).map_err(raise_io)?;
        let mut raw = Vec::new();
        (&mut out)
            .take(ANSWER as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(raise_io)?;
        let end = err.seek(SeekFrom::End(0)).map_err(raise_io)?;
        err.seek(SeekFrom::Start(end.saturating_sub(2000)))
            .map_err(raise_io)?;
        let mut tail = Vec::new();
        err.read_to_end(&mut tail).map_err(raise_io)?;
        let tail = String::from_utf8_lossy(&tail).into_owned();
        let said = splitlines(strip(&tail));
        let mut ans = None;
        if raw.len() <= ANSWER {
            let text = String::from_utf8_lossy(&raw);
            let text = strip(&text);
            // (read as json.loads reads it: a NaN, an Infinity, a lone surrogate's escape, nesting past 128 do not make
            // it no answer. fixed in 0.45.1: read with serde_json, such an answer was taken for none)
            if let Ok(Value::Object(m)) = py::loads(if text.is_empty() { "{}" } else { text }) {
                ans = Some(m);
            }
        }
        let mut ans = ans.unwrap_or_else(|| {
            Map::from_iter([
                ("ok".into(), json!(false)),
                (
                    "note".into(),
                    json!({"zh": "它的回答不是一个 JSON 对象（或超过 1 MB）", "en": "its answer is not a JSON object (or is over 1 MB)"}),
                ),
            ])
        });
        if code != 0 {
            ans.insert("ok".into(), json!(false));
        }
        let ok = !matches!(ans.get("ok"), Some(Value::Bool(false)));
        ans.insert("ok".into(), json!(ok));
        if !ok && !truthy(ans.get("note").unwrap_or(&NULL)) {
            let last = said
                .last()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("exit {code}"));
            ans.insert("note".into(), json!(py_slice(&last, 0, 300)));
        }
        Ok(ans)
    }

    /// How an add-on says it stands, kept for the page. A secret setting's value never comes back: only whether it is set.
    pub fn look(&self, it: &Item) -> Result<()> {
        let Some(m) = it.lock().m.clone() else {
            return Ok(());
        };
        let s = self.call(it, "state", None, None)?;
        let g = |k: &str| s.get(k).unwrap_or(&NULL);
        let ok = g("ok") == &json!(true);
        let vals = g("settings").as_object().cloned().unwrap_or_default();
        let rows: Vec<Value> = g("rows")
            .as_array()
            .map(|r| &r[..r.len().min(12)])
            .unwrap_or_default()
            .iter()
            .filter(|r| r.is_object())
            .map(|r| json!({"name": words(get(r, "name"), 40), "value": words(get(r, "value"), 300)}))
            .collect();
        let links: Vec<Value> = g("links")
            .as_array()
            .map(|l| &l[..l.len().min(4)])
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                let url = l.as_object()?.get("url")?.as_str()?;
                LINK.is_match(url)
                    .then(|| json!({"name": words(&or(get(l, "name"), url), 40), "url": url}))
            })
            .collect();
        let values: Map<String, Value> = m
            .settings
            .iter()
            .map(|x| {
                let v = vals.get(&x.id).unwrap_or(&NULL);
                let v = if x.kind == "secret" {
                    json!(truthy(v))
                } else {
                    json!(py_slice(&text(v), 0, 500))
                };
                (x.id.clone(), v)
            })
            .collect();
        let state = json!({
            "ready": ok && g("ready") != &json!(false),
            "status": words(if ok { g("status") } else { g("note") }, 300),
            "rows": rows,
            "links": links,
            "values": values,
        });
        it.lock().state = Some(state);
        Ok(())
    }

    /// What the page shows of the add-ons.
    pub fn view(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for it in self.snapshot() {
            let on = self.on(&it.id);
            let s = it.lock();
            let Some(m) = &s.m else {
                out.push(json!({"id": it.id, "error": s.error}));
                continue;
            };
            let st = s.state.clone().unwrap_or(json!({}));
            let values = get(&st, "values");
            let settings: Vec<Value> = m
                .settings
                .iter()
                .map(|x| {
                    let mut v = serde_json::to_value(x).unwrap_or_default();
                    let dflt = if x.kind == "secret" {
                        json!(false)
                    } else {
                        json!("")
                    };
                    v["value"] = values.get(&x.id).cloned().unwrap_or(dflt);
                    v
                })
                .collect();
            let tasks: Vec<Value> = m
                .tasks
                .iter()
                .map(|t| {
                    let c = s.tasks.get(&t.id).cloned().unwrap_or_default();
                    let mut v = serde_json::to_value(t).unwrap_or_default();
                    v["next"] = if on && c.next != 0.0 {
                        json!(c.next)
                    } else {
                        Value::Null
                    };
                    v["last"] = c.last.unwrap_or(Value::Null);
                    v["busy"] = json!(s.busy == format!("task {}", t.id));
                    v
                })
                .collect();
            out.push(json!({"id": m.id, "name": m.name, "about": m.about, "version": m.version, "on": on, "busy": s.busy, "looked": s.state.is_some(),
                            "ready": truthy(get(&st, "ready")), "status": or(get(&st, "status"), serde_json::to_value(words(&NULL, 80)).unwrap_or_default()),
                            "rows": or(get(&st, "rows"), json!([])), "links": or(get(&st, "links"), json!([])),
                            "settings": settings, "tasks": tasks}));
        }
        out
    }

    /// From the page or the command line: look again at how they all stand; switch one on or off; give one its
    /// settings; run one of its tasks now (only while it is on).
    pub fn act(self: &Arc<Self>, b: &Value) -> Result<(bool, String)> {
        self.scan()?;
        let lang = self.lang_name();
        if truthy(get(b, "look")) {
            for it in self.snapshot() {
                self.look(&it)?;
            }
            return Ok((true, String::new()));
        }
        let it = self.item(get(b, "addon").as_str().unwrap_or(""));
        let Some((it, m)) = it.and_then(|it| {
            let m = it.lock().m.clone()?;
            Some((it, m))
        }) else {
            return Ok((false, self.tx("没有这个插件", "No such add-on")));
        };
        let name = m.name.of(lang).to_string();
        if let Some(values) = b.get("values") {
            // (what the person filled in: handed to the add-on, which says whether it holds; Sturnus keeps none of it)
            let kinds: HashMap<&str, &str> = m
                .settings
                .iter()
                .map(|x| (x.id.as_str(), x.kind.as_str()))
                .collect();
            let mut give = Map::new();
            for (k, v) in values.as_object().into_iter().flatten() {
                let (Some(kind), Some(v)) = (kinds.get(k.as_str()), v.as_str()) else {
                    continue;
                };
                if strip(v).is_empty() && *kind == "secret" {
                    continue; // (a secret left empty: the one it has stays)
                }
                let v = py_slice(strip(v), 0, 2000).to_string();
                let bad = *kind == "url" && !v.is_empty() && !URL.is_match(&v);
                give.insert(k.clone(), json!(v));
                if bad {
                    return Ok((
                        false,
                        self.tx(
                            "地址要以 http:// 或 https:// 开头",
                            "An address starts with http:// or https://",
                        ),
                    ));
                }
            }
            if !self.claim(&it, "set") {
                return Ok((
                    false,
                    self.tx(
                        "它正在做事，等这一次做完再保存",
                        "It is at work; save again when it is done",
                    ),
                ));
            }
            let r = (|| {
                let _h = held(&self.ad, &it.id, None)?;
                self.call(&it, "set", None, Some(&json!({"values": give})))
            })();
            self.release(&it);
            let r = r?;
            self.look(&it)?;
            let ok = r.get("ok") == Some(&json!(true));
            let said = words(r.get("note").unwrap_or(&NULL), 300)
                .of(lang)
                .to_string();
            return Ok((
                ok,
                if !said.is_empty() {
                    said
                } else if ok {
                    self.tx("已保存", "Saved")
                } else {
                    self.tx("没有保存", "Not saved")
                },
            ));
        }
        if let Some(on) = b.get("on") {
            let on = truthy(on);
            if on {
                self.look(&it)?;
                let st = it.lock().state.clone().unwrap_or_default();
                if !truthy(get(&st, "ready")) {
                    let status = get(get(&st, "status"), lang)
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    return Ok((
                        false,
                        if status.is_empty() {
                            self.tx("先把它的设置填好", "Fill in its settings first")
                        } else {
                            status
                        },
                    ));
                }
            }
            let c = keep(&self.ad, &m.id, Some(on), Some(&m.events), false)?;
            *lock(&self.conf) = c;
            for t in it.lock().tasks.values_mut() {
                t.next = if on { now() + 10.0 } else { 0.0 }; // (its tasks' first run shortly after it is switched on)
            }
            return Ok((
                true,
                self.tx(
                    &format!("{name}：{}", if on { "已打开" } else { "已关掉" }),
                    &format!("{name}: {}", if on { "on" } else { "off" }),
                ),
            ));
        }
        if truthy(get(b, "task")) {
            let Some(t) = m.tasks.iter().find(|t| eq(&json!(t.id), get(b, "task"))) else {
                return Ok((false, self.tx("它没有这个任务", "It has no such task")));
            };
            if !self.on(&m.id) {
                return Ok((
                    false,
                    self.tx("它关着：先打开", "It is off: switch it on first"),
                ));
            }
            if !self.claim(&it, &format!("task {}", t.id)) {
                return Ok((true, self.tx("正在做", "It is at work")));
            }
            let (me, it2, t2) = (self.clone(), it.clone(), t.clone());
            std::thread::spawn(move || me.serve(&it2, vec![t2]));
            return Ok((true, self.tx("开始做", "Started")));
        }
        Ok((false, self.tx("不认识的操作", "Unknown action")))
    }

    /// What went wrong is said on the page once, not at every run.
    pub fn did(&self, it: &Item, r: &Map<String, Value>) -> Result<()> {
        let said = (r.get("ok") != Some(&json!(true)))
            .then(|| words(&or(r.get("note").unwrap_or(&NULL), "failed"), 300));
        let name = {
            let mut s = it.lock();
            let Some(name) = s.m.as_ref().map(|m| m.name.clone()) else {
                return Err(
                    Raised("TypeError(\"'NoneType' object is not subscriptable\")".into()).into(),
                );
            };
            let new = said.is_some() && said != s.said;
            s.said = said.clone();
            new.then_some(name)
        };
        if let (Some(name), Some(said)) = (name, said) {
            (self.note)(
                &self.tx(
                    &format!("插件「{}」：{}", name.zh, said.zh),
                    &format!("Add-on “{}”: {}", name.en, said.en),
                ),
                false,
            );
        }
        Ok(())
    }

    /// An add-on's turn, already claimed for it: the events left for it are handed over, then the given tasks run.
    pub fn serve(self: &Arc<Self>, it: &Arc<Item>, tasks: Vec<Task>) {
        let got = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
            let _h = held(&self.ad, &it.id, None)?;
            let events = if self.on(&it.id) {
                self.queue(&it.id)
            } else {
                Vec::new()
            };
            if !events.is_empty() {
                it.lock().busy = "events".into();
                let r = self.call(it, "events", None, Some(&json!({"events": events})))?;
                self.did(it, &r)?;
            }
            for t in &tasks {
                {
                    let s = it.lock();
                    if s.m.is_none() || !s.tasks.contains_key(&t.id) {
                        continue; // (replaced meanwhile by one without this task)
                    }
                }
                it.lock().busy = format!("task {}", t.id);
                (self.tell)();
                let began = now();
                let r = self.call(it, "task", Some(&t.id), None)?;
                let last = json!({"at": now(), "ok": r.get("ok").unwrap_or(&NULL), "note": words(r.get("note").unwrap_or(&NULL), 300),
                                  "took": round1(now() - began)});
                match it.lock().tasks.get_mut(&t.id) {
                    Some(k) => k.last = Some(last),
                    None => return Err(Raised(format!("KeyError({})", repr_str(&t.id))).into()),
                }
                self.did(it, &r)?;
            }
            if it.lock().m.is_some() {
                self.look(it)?;
            }
            Ok(())
        }));
        let failed = match got {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(err_repr(&e)),
            Err(p) => Some(panic_repr(&*p)),
        };
        if let Some(e) = failed {
            (self.note)(
                &self.tx(
                    &format!("插件「{}」出错：{e}", it.id),
                    &format!("Add-on “{}” failed: {e}", it.id),
                ),
                false,
            );
        }
        self.release(it);
        (self.tell)();
    }

    /// Run one task now and wait for it. False when the add-on is at work on something else.
    pub fn run_task(self: &Arc<Self>, it: &Arc<Item>, t: &Task) -> bool {
        if !self.claim(it, &format!("task {}", t.id)) {
            return false;
        }
        self.serve(it, vec![t.clone()]);
        true
    }

    pub fn _left(&self, aid: &str) -> (PathBuf, Vec<OsString>) {
        let d = self.ad.amail.join("addons").join(aid);
        let Ok(rd) = fs::read_dir(&d) else {
            return (d, Vec::new());
        };
        let mut names: Vec<OsString> = rd
            .flatten()
            .map(|e| e.file_name())
            .filter(|n| n.as_bytes().ends_with(b".json"))
            .collect();
        names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        names.truncate(500);
        (d, names)
    }

    /// What amail's hooks left for an add-on since the last look, taken out as it is read: handed over once, whether
    /// or not the add-on then takes it (its tasks are there to pick up what a failed call missed).
    pub fn queue(&self, aid: &str) -> Vec<Value> {
        let (d, names) = self._left(aid);
        let mut out: Vec<Value> = Vec::new();
        for n in names {
            let f = d.join(&n);
            let e = sturnus_base::get(&f); // (a file that is no event is only removed)
            let _ = fs::remove_file(&f);
            let wanted = self
                .item(aid)
                .and_then(|it| it.lock().m.as_ref().map(|m| m.events.clone()));
            if let (Some(Value::Object(e)), Some(wanted)) = (&e, wanted)
                && wanted.iter().any(|w| e.get("event") == Some(&json!(w)))
            {
                let e: Map<String, Value> =
                    ["event", "agent", "session", "cwd", "transcript", "at"]
                        .iter()
                        .map(|k| (k.to_string(), e.get(*k).cloned().unwrap_or(Value::Null)))
                        .collect();
                let e = Value::Object(e);
                if !out.iter().any(|x| eq(x, &e)) {
                    out.push(e);
                }
            }
        }
        out
    }

    /// One look: add-ons put in or taken out since the last; what was left for ones that are off or gone, dropped; for
    /// each one that is on with events waiting or a task whose time has come, a thread of its own to do them, unless it
    /// is still at work (then at a later look). -> the threads started
    pub fn step(self: &Arc<Self>) -> Result<Vec<JoinHandle<()>>> {
        if self.scan()? {
            (self.tell)();
        }
        let mut told = false;
        for it in self.snapshot() {
            let unlooked = {
                let s = it.lock();
                s.m.is_some() && s.state.is_none() && s.busy.is_empty()
            };
            if unlooked {
                self.look(&it)?;
                told = true;
            }
        }
        if told {
            (self.tell)();
        }
        let left: Vec<String> = fs::read_dir(self.ad.amail.join("addons"))
            .map(|rd| {
                rd.flatten()
                    .map(|e| String::from_utf8_lossy(e.file_name().as_bytes()).into_owned())
                    .collect()
            })
            .unwrap_or_default();
        for aid in left {
            if !self.on(&aid) {
                // (nothing piles up for one that is off or gone)
                let (d, names) = self._left(&aid);
                for n in names {
                    let _ = fs::remove_file(d.join(n));
                }
            }
        }
        let mut started = Vec::new();
        for it in self.snapshot() {
            if !self.on(&it.id) {
                continue;
            }
            let (now, mut due) = (now(), Vec::<Task>::new());
            {
                let mut s = it.lock();
                let Some(m) = s.m.clone() else { continue };
                for t in &m.tasks {
                    let k = s.tasks.entry(t.id.clone()).or_default();
                    if k.next == 0.0 {
                        k.next = now + 30.0; // (the service just started, or it was switched on at the command line)
                    } else if now >= k.next {
                        due.push(t.clone());
                    }
                }
            }
            if (!due.is_empty() || !self._left(&it.id).1.is_empty()) && self.claim(&it, "events") {
                {
                    let mut s = it.lock();
                    for t in &due {
                        if let Some(k) = s.tasks.get_mut(&t.id) {
                            k.next = now + t.every as f64;
                        }
                    }
                }
                let (me, it2) = (self.clone(), it.clone());
                started.push(std::thread::spawn(move || me.serve(&it2, due)));
            }
        }
        Ok(started)
    }

    pub fn r#loop(self: &Arc<Self>) {
        std::thread::sleep(Duration::from_secs(15));
        loop {
            let failed = match catch_unwind(AssertUnwindSafe(|| self.step())) {
                Ok(Ok(_)) => None,
                Ok(Err(e)) => Some(err_repr(&e)),
                Err(p) => Some(panic_repr(&*p)),
            };
            if let Some(e) = failed {
                (self.note)(
                    &self.tx(&format!("插件出错：{e}"), &format!("Add-ons failed: {e}")),
                    false,
                );
            }
            std::thread::sleep(Duration::from_secs_f64(*TICK));
        }
    }
}

/// sturnus addon [add DIR | remove ID | on ID | off ID]: the add-ons on this machine, from its command line.
pub fn command(
    ad: &Arc<Setup>,
    argv: &[String],
    say: &mut dyn FnMut(&str),
    lang: Option<LangOf>,
) -> Result<i32> {
    let c = argv.first().map_or("", String::as_str);
    let arg = argv.get(1).map_or("", String::as_str);
    if c == "add" && !arg.is_empty() {
        return Ok(match add(ad, Path::new(arg))? {
            Err(why) => {
                say(&format!("not added: {why}"));
                1
            }
            Ok(m) => {
                say(&format!(
                    "added {} {}: {}. Switch it on under Settings -> Add-ons, or: sturnus addon on {}",
                    m.id, m.version, m.name.en, m.id
                ));
                0
            }
        });
    }
    if c == "remove" && !arg.is_empty() {
        let why = remove(ad, arg)?;
        say(&if why.is_empty() {
            format!("removed {arg}")
        } else {
            why.clone()
        });
        return Ok(if why.is_empty() { 0 } else { 1 });
    }
    if (c == "on" || c == "off") && !arg.is_empty() {
        let (ok, msg) = Addons::new(ad.clone(), None, None, lang)?
            .act(&json!({"addon": arg, "on": c == "on"}))?;
        say(&msg);
        return Ok(if ok { 0 } else { 1 });
    }
    if !c.is_empty() {
        say("sturnus addon [add DIR | remove ID | on ID | off ID]");
        return Ok(1);
    }
    let a = Addons::new(ad.clone(), None, None, None)?;
    let items = a.snapshot();
    for it in &items {
        let on = a.on(&it.id);
        let s = it.lock();
        let rest = match &s.m {
            Some(m) => format!(
                "{:<4} {:<10} {}",
                if on { "on" } else { "off" },
                m.version,
                m.name.en
            ),
            None => format!("not loaded: {}", s.error.as_deref().unwrap_or("")),
        };
        say(&format!("{:<14} {rest}", it.id));
    }
    if items.is_empty() {
        say(&format!(
            "no add-ons (they live in {}; add one with: sturnus addon add DIR)",
            ad.home.display()
        ));
    }
    Ok(0)
}
