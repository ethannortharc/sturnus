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

pub mod answered;
pub mod board;
pub mod channels;
pub mod cli;
pub mod git;
pub mod guard;
pub mod help;
pub mod hooks;
pub mod install;
pub mod locks;
pub mod mailbox;
pub mod selftest;
pub mod statusline;
pub mod stops;
pub mod tasks;
pub mod waking;
pub mod who;
pub mod zone;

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
    sturnus_base::paths::usual_mail_home()
}

/// The mailbox (`AMAIL_HOME`, else `/tmp/amail-<uid>`: writable from Codex's and Cursor's sandboxes; where that is
/// another user's, a folder apart under the person's own: `paths::mail_home`).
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

/// The mail home HOME made if need be, and made the person's alone before anything is put into it: a folder no
/// other user of the machine can enter (0700). Every version up to 0.45.2 left it open to be read (it was made as
/// the folder above another, the way folders are made by default), with the mail and the deck's view of the
/// sessions in it: one this user owns is closed here, whenever something is next written.
///
/// Closing the folder keeps out whoever comes after. Somebody who had a folder inside it open before goes on
/// reading under that one: so the first time, every folder and file in it is closed too (`close_within`), and a
/// file `.closed` says that all of this was done (a home whose own mode somebody set right by hand is still gone
/// through once).
///
/// One that is another user's is left as it is where the person named it (`AMAIL_HOME`: a folder shared into a
/// container, say). In the usual place (USUAL) another's folder is never written into: `paths::mail_home` turns
/// away from one that is there, and one made in the moment since is refused here.
pub fn own_home(home: &Path, usual: bool) -> std::io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if std::fs::symlink_metadata(home).is_err() {
        makedirs(home, 0o700)?;
    }
    if usual && !sturnus_base::paths::ours_or_absent(home) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "the mail home {} is not a folder of this user's",
                home.display()
            ),
        ));
    }
    let m = std::fs::metadata(home)?;
    // SAFETY: geteuid cannot fail.
    let me = unsafe { libc::geteuid() };
    if !m.is_dir() || m.uid() != me {
        return Ok(());
    }
    if m.mode() & 0o077 != 0 {
        std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
    }
    let done = home.join(".closed");
    // (an empty file of this user's own, by this name alone: what another left under the name says nothing)
    let said = std::fs::symlink_metadata(&done)
        .is_ok_and(|d| d.is_file() && d.uid() == me && d.nlink() == 1 && d.len() == 0);
    if !said {
        let whole = std::fs::File::open(home).is_ok_and(|top| {
            // (the folder that was just judged, closed by now: what is in it is gone through on that footing)
            top.metadata().is_ok_and(|t| {
                (t.dev(), t.ino()) == (m.dev(), m.ino()) && t.uid() == me && t.mode() & 0o077 == 0
            }) && close_within(&top, me, 0)
        });
        // (where not all of it could be closed, or the file cannot be left, all is gone through again the next
        // time)
        if whole {
            use std::os::unix::fs::OpenOptionsExt;
            let _ = std::fs::remove_file(&done);
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&done);
        }
    }
    Ok(())
}

/// Every folder and file of this user's in the folder DIR is open at made the person's alone (a folder 0700, a
/// file what its owner had of it), and whether all of it was. Links, pipes and sockets are left as they are, and
/// what is on another disk than DIR.
///
/// DIR is this user's and closed when this is called, so nobody else changes what a name in it stands for from
/// then on. Before that, in a folder made under an umask that let others write to it, a name could be made to
/// stand for a link to the person's own files elsewhere: so each thing is looked at without following a link,
/// opened under DIR without following one, and judged and changed as what was opened; and a folder is gone into
/// only once it is closed itself. (A file somebody linked to under a second name is closed like any other: that
/// is how one kept from an open mail home stops being read.)
// (`mode_t` is 16 bits on macOS and 32 on Linux; `dev_t` is signed on macOS)
#[allow(clippy::unnecessary_cast)]
fn close_within(dir: &std::fs::File, me: u32, depth: usize) -> bool {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (Some(names), Ok(here)) = (names_in(dir), dir.metadata()) else {
        return false;
    };
    // (without following a link, and without waiting should it be a pipe by now; why not, when not)
    let open = |name: &std::ffi::CStr| {
        // SAFETY: DIR is open and NAME ends in a NUL.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_NOCTTY
                    | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            Err(std::io::Error::last_os_error().raw_os_error())
        } else {
            Ok(fd)
        }
    };
    let mut whole = true;
    for name in names {
        // (looked at by name first, to open nothing but a folder, or a file that is open to others)
        // SAFETY: a `stat` of zeroes is a value of its type, which fstatat fills or leaves.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: DIR is open, NAME ends in a NUL, and ST is a `stat` to write into.
        let looked = unsafe {
            libc::fstatat(
                dir.as_raw_fd(),
                name.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if looked != 0 {
            continue; // (gone since it was listed)
        }
        let kind = st.st_mode as u32 & libc::S_IFMT as u32;
        let folder = kind == libc::S_IFDIR as u32;
        let open_file = kind == libc::S_IFREG as u32 && st.st_mode as u32 & 0o077 != 0;
        if st.st_uid != me || st.st_dev as u64 != here.dev() || !(folder || open_file) {
            continue;
        }
        let mut opened = open(name.as_c_str());
        if opened == Err(Some(libc::EACCES)) {
            // (its owner may not read it, and others may: closed by its name, which stands for what was looked
            // at; a folder is then opened like any other)
            let want = if folder {
                0o700
            } else {
                st.st_mode as u32 & 0o700
            };
            // SAFETY: as above.
            let closed =
                unsafe { libc::fchmodat(dir.as_raw_fd(), name.as_ptr(), want as libc::mode_t, 0) };
            if closed != 0 {
                whole = false;
                continue;
            }
            if !folder {
                continue;
            }
            opened = open(name.as_c_str());
        }
        let fd = match opened {
            Ok(fd) => fd,
            Err(why) => {
                // (a link by now, or gone: nothing of this user's to close. Anything else was not closed)
                whole &= matches!(why, Some(libc::ELOOP) | Some(libc::ENOENT));
                continue;
            }
        };
        // SAFETY: a descriptor just opened, which nothing else holds: the File closes it.
        let f = unsafe { std::fs::File::from_raw_fd(fd) };
        let Ok(m) = f.metadata() else {
            whole = false;
            continue;
        };
        if m.uid() != me || !(m.is_dir() || m.is_file()) {
            continue; // (no longer what was looked at)
        }
        let want = if m.is_dir() { 0o700 } else { m.mode() & 0o700 };
        if m.mode() & 0o7777 != want
            && f.set_permissions(std::fs::Permissions::from_mode(want))
                .is_err()
        {
            whole = false;
            continue; // (a folder that is not closed is not gone into)
        }
        if m.is_dir() {
            whole &= depth < 16 && close_within(&f, me, depth + 1);
        }
    }
    whole
}

/// The names in the folder DIR is open at, read through a descriptor of its own onto that same folder. (A fault
/// while reading is taken for the end: the disk of `/tmp` does not give one.)
fn names_in(dir: &std::fs::File) -> Option<Vec<std::ffi::CString>> {
    use std::os::fd::AsRawFd;
    // SAFETY: `.` under an open folder is that folder. The stream owns the new descriptor from fdopendir on and
    // closedir closes it; each name is copied before the next is read.
    unsafe {
        let fd = libc::openat(
            dir.as_raw_fd(),
            c".".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        );
        if fd < 0 {
            return None;
        }
        let stream = libc::fdopendir(fd);
        if stream.is_null() {
            libc::close(fd);
            return None;
        }
        let mut names = vec![];
        loop {
            let e = libc::readdir(stream);
            if e.is_null() {
                break;
            }
            let name = std::ffi::CStr::from_ptr((*e).d_name.as_ptr());
            if !matches!(name.to_bytes(), b"." | b"..") {
                names.push(name.to_owned());
            }
        }
        libc::closedir(stream);
        Some(names)
    }
}

/// HOME/p…, its folder made (mode 0700) if need be.
pub fn path(p: &[&str]) -> std::io::Result<PathBuf> {
    let home = home();
    own_home(&home, home == usual_home())?;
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
    fn the_mail_home_is_the_person_s_alone() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let open = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap()
        };
        // a new one is made closed, whatever the folders above it are made as
        let new = d.path().join("above/home");
        own_home(&new, false).unwrap();
        assert_eq!(mode(&new), 0o700);
        // one that an earlier version left open to be read, with what is in it: closed, and what is in it with it
        let old = d.path().join("old");
        std::fs::create_dir_all(old.join("mail/someone")).unwrap();
        std::fs::write(old.join("deck.json"), "{}").unwrap();
        for p in [old.clone(), old.join("mail"), old.join("mail/someone")] {
            open(&p, 0o755);
        }
        std::fs::write(old.join("mail/someone/1.json"), "{}").unwrap();
        std::fs::write(d.path().join("outside"), "").unwrap();
        std::os::unix::fs::symlink(d.path().join("outside"), old.join("mail/link")).unwrap();
        own_home(&old, true).unwrap();
        assert_eq!(mode(&old), 0o700);
        // (who had `mail/` open before goes on reading under it unless it is closed itself: every folder and file)
        for p in ["mail", "mail/someone"] {
            assert_eq!(mode(&old.join(p)), 0o700, "{p}");
        }
        for p in ["deck.json", "mail/someone/1.json", ".closed"] {
            assert_eq!(mode(&old.join(p)), 0o600, "{p}");
        }
        assert_eq!(
            mode(&d.path().join("outside")),
            0o644,
            "a link was followed"
        );
        // (done once: what the person opens by hand afterwards is theirs to open)
        open(&old.join("mail"), 0o755);
        own_home(&old, true).unwrap();
        assert_eq!(mode(&old.join("mail")), 0o755);
        // (a home whose own mode was set right by hand, with what is in it still open: gone through once too.
        // A link to a folder is not gone into, and a pipe is not opened: nobody waits at its other end)
        let by_hand = d.path().join("by-hand");
        std::fs::create_dir_all(by_hand.join("mail/a/b/c")).unwrap();
        for p in ["mail", "mail/a", "mail/a/b", "mail/a/b/c"] {
            open(&by_hand.join(p), 0o755);
        }
        std::fs::write(by_hand.join("mail/a/b/c/deep.json"), "{}").unwrap();
        // (what its owner may not read and others may: a file, and a folder with a file in it)
        std::fs::write(by_hand.join("mail/odd.json"), "{}").unwrap();
        std::fs::create_dir(by_hand.join("mail/odd")).unwrap();
        std::fs::write(by_hand.join("mail/odd/in.json"), "{}").unwrap();
        open(&by_hand.join("mail/odd.json"), 0o044);
        open(&by_hand.join("mail/odd"), 0o055);
        let elsewhere = d.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("kept"), "").unwrap();
        open(&elsewhere, 0o755);
        std::os::unix::fs::symlink(&elsewhere, by_hand.join("mail/a/way-out")).unwrap();
        let pipe = std::ffi::CString::new(by_hand.join("mail/pipe").to_str().unwrap()).unwrap();
        // SAFETY: mkfifo only reads the path given.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o644) }, 0);
        open(&by_hand, 0o700);
        own_home(&by_hand, true).unwrap();
        for p in ["mail", "mail/a", "mail/a/b", "mail/a/b/c"] {
            assert_eq!(mode(&by_hand.join(p)), 0o700, "{p}");
        }
        assert_eq!(mode(&by_hand.join("mail/a/b/c/deep.json")), 0o600);
        assert_eq!(mode(&elsewhere), 0o755, "a link to a folder was gone into");
        assert_eq!(mode(&elsewhere.join("kept")), 0o644);
        assert_eq!(mode(&by_hand.join("mail/pipe")), 0o644);
        assert_eq!(mode(&by_hand.join("mail/odd.json")), 0);
        assert_eq!(mode(&by_hand.join("mail/odd")), 0o700);
        assert_eq!(mode(&by_hand.join("mail/odd/in.json")), 0o600);
        assert!(by_hand.join(".closed").is_file());
        // (a mark that is not a file of the person's own says nothing: a folder under that name, and all is gone
        // through again each time)
        let marked = d.path().join("marked");
        std::fs::create_dir_all(marked.join(".closed")).unwrap();
        std::fs::create_dir(marked.join("mail")).unwrap();
        open(&marked.join("mail"), 0o755);
        open(&marked, 0o700);
        own_home(&marked, true).unwrap();
        assert_eq!(mode(&marked.join("mail")), 0o700);
        open(&marked.join("mail"), 0o755);
        own_home(&marked, true).unwrap();
        assert_eq!(mode(&marked.join("mail")), 0o700);
        // (nor does a second name of another file of the person's: all is gone through, and the mark is then a
        // file by this name alone)
        let second = d.path().join("second");
        std::fs::create_dir_all(second.join("mail")).unwrap();
        open(&second.join("mail"), 0o755);
        std::fs::write(d.path().join("empty"), "").unwrap();
        std::fs::hard_link(d.path().join("empty"), second.join(".closed")).unwrap();
        open(&second, 0o700);
        own_home(&second, true).unwrap();
        assert_eq!(mode(&second.join("mail")), 0o700);
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                std::fs::metadata(second.join(".closed")).unwrap().nlink(),
                1
            );
            assert_eq!(
                std::fs::metadata(d.path().join("empty")).unwrap().nlink(),
                1
            );
        }
        // the usual place when it is not a folder of this user's: nothing is put into it
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&old, &link).unwrap();
        open(&old, 0o755);
        let e = own_home(&link, true).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(mode(&old), 0o755, "a folder a link led to was changed");
        std::fs::write(d.path().join("file"), "").unwrap();
        assert!(own_home(&d.path().join("file"), true).is_err());
        // a place the person named may be a link of theirs: what it leads to is closed
        own_home(&link, false).unwrap();
        assert_eq!(mode(&old), 0o700);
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
