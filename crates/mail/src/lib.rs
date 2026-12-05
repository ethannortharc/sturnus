//! amail: mail and a status board for the Claude Code, Codex and Cursor sessions on this machine, a port of the Python
//! program `amail` (at the top of the repository), which stays its specification.
//!
//! Mail is between two; a channel is a project's (or a workspace's) room: what is posted there reaches every session
//! on it at its next turn, calls (@NAME) and discussions it takes part in also mid-work. Tasks outlast the sessions
//! that work on them. A push lock keeps a branch to one session. The agents' hooks hand all of it over.
//!
//! Every file is where the Python program keeps it, written as it writes it, so that the two can be used in turn on
//! one `AMAIL_HOME`. The functions keep their Python names; records are JSON values (`serde_json::Value`), as the
//! Python's are dicts. What the Python read from module globals (HOME, TASKS, CLAUDE_SESSIONS) is read from
//! `sturnus_base::paths` when it is needed.

pub mod board;
pub mod channels;
pub mod cli;
pub mod git;
pub mod hooks;
pub mod install;
pub mod locks;
pub mod mailbox;
pub mod selftest;
pub mod statusline;
pub mod tasks;
pub mod waking;
pub mod who;

/// What the Python does without saying (`sturnus_base::py`), and JSON as Python's `json.dumps` writes it: the files
/// amail leaves are read by the Python program too, and its hooks' answers are read by the agents, so both are
/// written to the character as the Python wrote them.
pub use sturnus_base::py::{self, json as pyjson};

pub use board::*;
pub use channels::*;
pub use hooks::*;
pub use install::*;
pub use locks::*;
pub use mailbox::*;
pub use tasks::*;
pub use waking::*;
pub use who::*;

use serde_json::{Map, Value};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub use sturnus_base::procs::{
    BOOT, MAC, TICK, agent_pid, alive, ancestors, codex_shared, env_pane, headless, is_agent, pids,
    proc, proc_args, proc_cwd, proc_env, proc_exe, proc_files, proc_nfiles, proc_nofile,
};

pub type Obj = Map<String, Value>;

// ---------- errors: what the Python raised, by its kind, for those who catch one kind and not another ----------

/// The Python's `ValueError`: something asked that cannot be done, said in words for the one who asked.
#[derive(Debug)]
pub struct ValueError(pub String);

impl std::fmt::Display for ValueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ValueError {}

pub fn value_error(msg: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(ValueError(msg.into()))
}

/// The Python's `sys.exit(…)`: the command ends here, with this code, after these words on stderr.
#[derive(Debug)]
pub struct Exit {
    pub code: i32,
    pub msg: Option<String>,
}

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.msg.as_deref().unwrap_or(""))
    }
}

impl std::error::Error for Exit {}

/// `sys.exit(msg)`: code 1, the message on stderr.
pub fn exit(msg: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Exit {
        code: 1,
        msg: Some(msg.into()),
    })
}

pub fn is_value_error(e: &anyhow::Error) -> bool {
    e.downcast_ref::<ValueError>().is_some()
}

// ---------- where things are ----------

/// Where the mail is when nothing names another place.
pub fn usual_home() -> PathBuf {
    // SAFETY: getuid cannot fail.
    PathBuf::from(format!("/tmp/amail-{}", unsafe { libc::getuid() }))
}

/// The mailbox (`AMAIL_HOME`, else `/tmp/amail-<uid>`: writable from Codex's and Cursor's sandboxes).
pub fn home() -> PathBuf {
    sturnus_base::paths::mail_home()
}

/// Cursor's chats.
pub fn cursor_chats() -> PathBuf {
    sturnus_base::paths::user(".cursor/chats")
}

/// The stable path hooks and the git hook name: an upgrade moves the program, and Codex trusts a hook by its command.
pub fn stable() -> PathBuf {
    sturnus_base::paths::user(".local/bin/amail")
}

/// `os.makedirs(d, mode, exist_ok=True)`: the folders above made as a folder is by default, the last one with MODE.
pub fn makedirs(d: &Path, mode: u32) -> std::io::Result<()> {
    if d.is_dir() {
        return Ok(());
    }
    if let Some(parent) = d.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        match makedirs(parent, 0o777) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    match std::fs::DirBuilder::new().mode(mode).create(d) {
        Err(_) if d.is_dir() => Ok(()),
        r => r,
    }
}

/// HOME/p…, its folder made (mode 0700) if need be.
pub fn path(p: &[&str]) -> std::io::Result<PathBuf> {
    let home = home();
    let mut d = home.clone();
    for x in &p[..p.len().saturating_sub(1)] {
        d.push(x);
    }
    makedirs(&d, 0o700)?;
    Ok(match p.last() {
        Some(last) if p.len() > 1 => d.join(last),
        Some(last) => home.join(last),
        None => home,
    })
}

/// The folder HOME/p… (made if need be).
pub fn dir(p: &[&str]) -> std::io::Result<PathBuf> {
    let mut v = p.to_vec();
    v.push("x");
    Ok(path(&v)?
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(home))
}

/// HOME/p…, nothing made.
pub fn at(p: &[&str]) -> PathBuf {
    let mut d = home();
    for x in p {
        d.push(x);
    }
    d
}

/// A JSON file written whole or not at all, as the Python writes it (`ensure_ascii=False`; INDENT for the agents'
/// settings files).
pub fn put(file: &Path, obj: &Value, indent: Option<usize>) -> std::io::Result<()> {
    let style = if indent.is_some() {
        pyjson::Style {
            indent,
            ..pyjson::INDENT2
        }
    } else {
        pyjson::TEXT
    };
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    std::fs::write(&tmp, pyjson::dumps(obj, style))?;
    std::fs::rename(&tmp, file)
}

/// A JSON file read: None when it is not there or is no JSON.
pub fn get(file: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

/// A JSON file read as an object, when it is one.
pub fn get_obj(file: &Path) -> Option<Obj> {
    match get(file)? {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

/// The names in a folder (none when it cannot be read), in the order the system gives them, as `os.listdir`.
pub fn listdir(d: &Path) -> std::io::Result<Vec<String>> {
    Ok(std::fs::read_dir(d)?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect())
}

pub fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ---------- ids and time ----------

/// `uuid.uuid4().hex[:n]`.
pub fn uid(n: usize) -> String {
    let u = uuid4().replace('-', "");
    u[..n.min(32)].to_string()
}

/// `str(uuid.uuid4())`.
pub fn uuid4() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // (no randomness to be had: the clock and the process, which the Python would not have needed)
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        b = (t ^ ((std::process::id() as u128) << 64)).to_le_bytes();
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

pub fn now() -> f64 {
    sturnus_base::now()
}

/// `time.time_ns()`.
pub fn now_ns() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// `time.strftime(fmt, time.localtime(t))`, in the C locale, as Python's is for these.
pub fn strftime(fmt: &str, t: f64) -> String {
    // (as the C library counts seconds, `time_t`: not named, see `sturnus_base::py::time`)
    let secs = t.floor() as i64 as _;
    // SAFETY: localtime_r fills the struct it is given; strftime writes at most the buffer's size.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return String::new();
        }
        let f = std::ffi::CString::new(fmt).unwrap_or_default();
        let mut buf = [0u8; 256];
        let n = libc::strftime(
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
            f.as_ptr(),
            &tm,
        );
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// `time.strftime('%H:%M', time.localtime(t))`.
pub fn hhmm(t: f64) -> String {
    strftime("%H:%M", t)
}

/// `time.ctime()`.
pub fn ctime() -> String {
    strftime("%a %b %e %H:%M:%S %Y", now())
}

/// A line in HOME/hook-errors.log (whatever goes wrong with that, nothing more is done).
pub fn log_error(what: &str, e: &dyn std::fmt::Display) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(&["hook-errors.log"])?)?;
    writeln!(f, "{} {what}: {e}", ctime())
}

// ---------- a dict's ways, for the records ----------

/// What the Python does with a dict's fields, on a JSON object.
pub trait Fields {
    fn s(&self, k: &str) -> Option<&str>;
    fn t(&self, k: &str) -> bool;
    fn f(&self, k: &str) -> Option<f64>;
    fn str_or(&self, k: &str, d: &str) -> String;
}

impl Fields for Obj {
    /// `d.get(k)` when it is a string.
    fn s(&self, k: &str) -> Option<&str> {
        self.get(k).and_then(Value::as_str)
    }
    /// `if d.get(k):`
    fn t(&self, k: &str) -> bool {
        py::truthy_opt(self.get(k))
    }
    /// `d.get(k)` when it is a number.
    fn f(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(py::num)
    }
    /// `str(d.get(k, default))`, as an f-string shows it.
    fn str_or(&self, k: &str, d: &str) -> String {
        self.get(k).map(py::py_str).unwrap_or_else(|| d.to_string())
    }
}

/// A value as an object, when it is one.
pub fn obj(v: &Value) -> Option<&Obj> {
    v.as_object()
}

/// `(x or {})` of a value: an object, or an empty one for anything false. Something true that is no object is an error,
/// as `.get` on it was in the Python.
pub fn obj_or_empty(v: Option<&Value>) -> anyhow::Result<Obj> {
    match v {
        Some(Value::Object(o)) => Ok(o.clone()),
        Some(x) if py::truthy(x) => {
            anyhow::bail!("'{}' object has no attribute 'get'", type_name(x))
        }
        _ => Ok(Obj::new()),
    }
}

pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_hex_and_uuids_are_version_4() {
        let u = uuid4();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!("89ab".contains(&u[19..20]));
        let a = uid(10);
        assert!(
            a.len() == 10
                && a.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_ne!(uid(12), uid(12));
    }

    #[test]
    fn time_is_shown_as_python_shows_it() {
        assert_eq!(hhmm(0.0).len(), 5);
        let c = ctime();
        assert_eq!(c.len(), 24, "{c}");
        let py = std::process::Command::new("python3")
            .args([
                "-c",
                "import time; print(time.strftime('%H:%M', time.localtime(1764812345.9)))",
            ])
            .output();
        if let Ok(py) = py {
            assert_eq!(
                String::from_utf8_lossy(&py.stdout).trim(),
                hhmm(1764812345.9)
            );
        }
    }

    #[test]
    fn folders_are_made_as_python_s_makedirs_makes_them() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let leaf = d.path().join("a/b/c");
        makedirs(&leaf, 0o700).unwrap();
        makedirs(&leaf, 0o700).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&leaf), 0o700);
        std::fs::write(d.path().join("f"), "").unwrap();
        assert!(makedirs(&d.path().join("f/x"), 0o700).is_err());
    }
}
