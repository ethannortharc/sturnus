//! kept - the sessions that last, and the workspaces they are in (sturnus's own record: ~/.local/state/sturnus/sessions.db).
//!
//! A session here is the person's: one thing they are getting done with an agent. It outlasts the terminal it runs in and
//! the agent's own conversation. A terminal ends (its tab closed, the machine restarted) and another takes over; the agent's
//! conversation is cleared, or another agent takes the work on. So a kept session has, in order, its conversations (segs) and
//! its terminals (terms). What runs now is found by the deck, pass after pass, and bound to its session here (bind).
//!
//! A workspace is the person's too: a name and the folders it covers. A session is in the workspace whose folder it was
//! opened in, the nearest one, unless the person put it elsewhere; one opened in no workspace's folder is in none.
//!
//! Nothing here starts or reads a terminal or a conversation: that is terms.py's and the deck's. This file only remembers.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::Duration;

use anyhow::Result;
use regex::Regex;
use rusqlite::{Connection, OpenFlags, params, params_from_iter};
use serde_json::{Map, Value, json};
use sturnus_base::{now as time, py_len, py_slice};

use crate::py::{
    Arg, Row, at, dicts, dumps, eq, expanduser, get, int, isspace, localtime, makedirs, max,
    mktime, num0, one, or, realpath, strip, text, truthy,
};

/// (beside the tasks; a deck to try things on, with its own tasks, gets its own sessions with no more said)
pub static PATH: LazyLock<PathBuf> = LazyLock::new(sturnus_base::paths::sessions_db);
/// (seconds a session may be out of the deck's sight before its terminal counts as ended: a blip is not an end)
pub static QUIET: LazyLock<f64> = LazyLock::new(|| {
    std::env::var("STURNUS_QUIET")
        .ok()
        .filter(|v| !v.is_empty())
        .and_then(|v| strip(&v).parse().ok())
        .unwrap_or(20.0)
});
/// The agents a session can be started with, or gone on with. (An earlier version had Cursor too: its sessions stay in
/// the record as any other's, and new ones are not taken in.)
pub const AGENTS: [&str; 2] = ["claude", "codex"];
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS spaces (id TEXT PRIMARY KEY, name TEXT NOT NULL, grp TEXT NOT NULL DEFAULT '', made REAL NOT NULL,
    at REAL NOT NULL, archived REAL);
CREATE TABLE IF NOT EXISTS places (space TEXT NOT NULL, path TEXT NOT NULL, host TEXT NOT NULL DEFAULT '', main INTEGER NOT NULL DEFAULT 0,
    at REAL NOT NULL, PRIMARY KEY (path, host));
CREATE TABLE IF NOT EXISTS kept (id TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT '', titled INTEGER NOT NULL DEFAULT 0,
    space TEXT, spaced INTEGER NOT NULL DEFAULT 0, folder TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '', work TEXT NOT NULL DEFAULT '', made REAL NOT NULL, at REAL NOT NULL,
    pinned REAL, archived REAL, state TEXT NOT NULL DEFAULT 'stopped', note TEXT NOT NULL DEFAULT '',
    wt TEXT NOT NULL DEFAULT '', wt_branch TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS segs (kept TEXT NOT NULL, n INTEGER NOT NULL, kind TEXT NOT NULL, conv TEXT NOT NULL, path TEXT NOT NULL DEFAULT '',
    began REAL NOT NULL, ended REAL, how TEXT NOT NULL DEFAULT '', PRIMARY KEY (kept, n));
CREATE UNIQUE INDEX IF NOT EXISTS segs_conv ON segs (kind, conv);
CREATE TABLE IF NOT EXISTS terms (kept TEXT NOT NULL, n INTEGER NOT NULL, mux TEXT NOT NULL DEFAULT '', grp TEXT NOT NULL DEFAULT '',
    pane TEXT NOT NULL DEFAULT '', sock TEXT NOT NULL DEFAULT '', origin TEXT NOT NULL DEFAULT '', pid INTEGER, pid_at REAL,
    began REAL NOT NULL, ended REAL, why TEXT NOT NULL DEFAULT '', PRIMARY KEY (kept, n));
CREATE INDEX IF NOT EXISTS terms_open ON terms (ended);
CREATE INDEX IF NOT EXISTS terms_active ON terms(kept,n DESC) WHERE ended IS NULL;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS said (kept TEXT NOT NULL, seg INTEGER NOT NULL, n INTEGER NOT NULL, who TEXT NOT NULL, text TEXT NOT NULL, at REAL,
    pics TEXT NOT NULL DEFAULT '', PRIMARY KEY (kept, seg, n));
CREATE TABLE IF NOT EXISTS reads (path TEXT PRIMARY KEY, off INTEGER NOT NULL, kept TEXT NOT NULL, seg INTEGER NOT NULL, clipped INTEGER NOT NULL DEFAULT 0,
    v INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS reads_kept_clipped ON reads(kept, clipped);
CREATE TABLE IF NOT EXISTS plans (id TEXT PRIMARY KEY, title TEXT NOT NULL, prompt TEXT NOT NULL, kind TEXT NOT NULL, folder TEXT NOT NULL, space TEXT,
    every TEXT NOT NULL, live INTEGER NOT NULL DEFAULT 1, made REAL NOT NULL, last REAL, next REAL);
CREATE TABLE IF NOT EXISTS plan_runs (plan TEXT NOT NULL, kept TEXT NOT NULL, at REAL NOT NULL);
CREATE INDEX IF NOT EXISTS plan_runs_plan_at ON plan_runs(plan, at DESC);
CREATE TABLE IF NOT EXISTS starts (mark TEXT PRIMARY KEY, kept TEXT NOT NULL, at REAL NOT NULL, pid INTEGER, pid_at REAL);
CREATE TABLE IF NOT EXISTS dropped (kind TEXT NOT NULL, conv TEXT NOT NULL, at REAL NOT NULL, PRIMARY KEY (kind, conv));
CREATE TABLE IF NOT EXISTS reviews (span TEXT NOT NULL, key TEXT NOT NULL, made REAL NOT NULL, whole INTEGER NOT NULL DEFAULT 0,
    basis TEXT NOT NULL DEFAULT '', head TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', look TEXT NOT NULL DEFAULT '', looked REAL,
    PRIMARY KEY (span, key));
CREATE INDEX IF NOT EXISTS said_at ON said (at);
";
// starts: each terminal sturnus opens for a session carries a mark of its own (STURNUS_NEW) beside the session's id
// (STURNUS_SESSION). Both are inherited by whatever that process starts, so the session's id alone proves nothing: it
// counts only for the first process seen with the mark issued for it. dropped: the conversations of sessions the person
// deleted, so the look through the disk does not bring them back.
// said: what was said in a session, copied from the agents' own conversation files as they grow (reads: how far each file
// has been read), so a session's words outlast those files, read the same whichever agent wrote them, and can be searched.
// A copy says which reading made it (reads.v): one made by an older reading than SAID_V is made again from the file's start.
// 2: words sent while the agent was at work are the person's words too (Claude Code keeps them as its own kind of line).
// 3: the pictures that came with the words, and those a step showed the agent (said.pics, JSON: [{p, o, l, h, t, w, ht, k}]).
// A picture's data stays in the agent's file: p, o, l say where (path, offset, length of its base64), h is a digest of
// it, t what it is, w and ht its size. One the person sent is kept here too (k), in pics/<session>/<h>.<t> beside this
// file, so it outlasts the agent's file as the words do; what a step showed the agent (screenshots by the hundred) is not.
// 4: what the harness puts into a conversation in the person's place is not their words: the summary it makes for the
// agent when the conversation has grown long (one line where it was done), its notes to the agent, its marks around what
// was pasted.
// 5: the same once more: a copy the reading before 4 made was left as it was wherever 4 kept fewer items of the file.
// 6: a message whole (before, its first 4,000 characters, with nothing to say more was there). Made again are only the
// copies of reading 5 that hold a message of exactly 4,000 characters, which may have been cut there; the others are
// as reading 6 makes them, and counted so when the record is opened (`Book::open`).
// said.made (new after 0.66, and so not in `SCHEMA`, which is the Python's): what a step changed, a line for each — the
// files a file tool or a patch changed, and the folders its commands put work into a repository in (`sturnus_transcripts::
// made`). Told by the whole of what the tool was given, of which the step's words here are only the beginning. '': nothing;
// NULL: copied before this was kept. No copy is made again for it: who asks reads the beginning there is.
pub const SAID_V: i64 = 6;
pub const WORDS: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(text, kept UNINDEXED, seg UNINDEXED, n UNINDEXED, tokenize='trigram')";
// how a conversation came to be a session's: 'new' (started for it), 'found' (already running, or on disk, when first
// seen), 'clear' (the same terminal went on with a new conversation), 'handover' (another agent took the work on).
// why a terminal ended: 'restart' (the machine restarted), 'closed' (its pane is gone), 'exited' (the agent quit, the pane
// is still there), 'moved' (the session went on in another pane), 'stopped' (the person archived it), 'ended' (not known).

/// Something asked that cannot be: its first word says what (the deck puts it in the person's language) —
/// 'name', 'there', 'folder', 'taken' (path, the workspace that has it), 'space', 'place', 'session', 'archive'.
///
/// (Python's `No(ValueError)`: `args` are its arguments, `code()` the first. It travels in an `anyhow::Error`; a caller
/// that catches it as the Python does asks `e.downcast_ref::<No>()`.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub args: Vec<String>,
}

impl No {
    pub fn new<S: Into<String>>(args: impl IntoIterator<Item = S>) -> No {
        No {
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    pub fn code(&self) -> &str {
        self.args.first().map_or("", String::as_str)
    }
}

impl std::fmt::Display for No {
    /// `str(e)`: its one argument; more of them, as a tuple.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.args.len() {
            0 => Ok(()),
            1 => f.write_str(&self.args[0]),
            _ => write!(
                f,
                "({})",
                self.args
                    .iter()
                    .map(|a| crate::py::repr_str(a))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

impl std::error::Error for No {}

fn no<S: Into<String>>(args: impl IntoIterator<Item = S>) -> anyhow::Error {
    No::new(args).into()
}

/// A folder made whole (`os.path.realpath(os.path.expanduser(p))`); one that is shut (`paths::shut`: in a check, the
/// folders macOS asks the person about) with its home put in and its dots taken out, no link in it followed and
/// nothing of it looked at.
pub fn norm(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    let p = expanduser(p);
    // (asked of the path as it is written: a `..` in it is taken where it stands, as `realpath` takes it)
    if sturnus_base::paths::is_shut_real(&p) {
        return sturnus_base::py::normpath(&p);
    }
    realpath(&p)
}

/// One line of text, as it may be shown in a list or a terminal.
pub fn line(x: &str, n: usize) -> String {
    let kept: String = x
        .chars()
        .filter(|c| !matches!(*c as u32, 0x00..=0x08 | 0x0e..=0x1f | 0x7f..=0x9f))
        .collect();
    let one = kept
        .split(isspace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    py_slice(&one, 0, n).to_string()
}

/// The workspace a folder is in: the one with the nearest folder at or above it; None when none covers it.
pub fn nearest(spaces: &[Row], folder: &str) -> Option<String> {
    let folder = norm(folder);
    let mut best: (usize, Option<&Value>) = (0, None);
    for sp in if folder.is_empty() { &[][..] } else { spaces } {
        if truthy(at(sp, "archived")) {
            continue;
        }
        for pl in at(sp, "places").as_array().map_or(&[][..], Vec::as_slice) {
            let p = text(get(pl, "path"));
            if (folder == p || folder.starts_with(&format!("{}/", p.trim_end_matches('/'))))
                && py_len(&p) > best.0
            {
                best = (py_len(&p), Some(at(sp, "id")));
            }
        }
    }
    best.1.map(text)
}

static EVERY_DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(daily|weekdays) ([01]?\d|2[0-3]):([0-5]\d)\z").unwrap());
static EVERY_HOURS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(?:hours ([1-9]\d{0,2}))\z").unwrap());
static DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\d\z").unwrap());

/// `int()` of digits as Python's `\d` takes them, other scripts' too: the ten of each script are in a row, 0 first.
fn digits(s: &str) -> i64 {
    s.chars().fold(0, |n, c| {
        let d = c.to_digit(10).unwrap_or_else(|| {
            let mut z = c as u32;
            while char::from_u32(z.wrapping_sub(1))
                .is_some_and(|p| DIGIT.is_match(p.encode_utf8(&mut [0; 4])))
            {
                z -= 1;
            }
            (c as u32 - z) % 10
        });
        n * 10 + i64::from(d)
    })
}

/// When something set for EVERY comes round next after AFTER, by this machine's clock: 'daily HH:MM', 'weekdays HH:MM'
/// (Monday to Friday), 'hours N' (N hours on). None for anything else.
pub fn next_at(every: &str, after: f64) -> Option<f64> {
    let every = strip(every);
    if let Some(m) = EVERY_DAY.captures(every) {
        let t = localtime(after);
        let (h, mi) = (digits(&m[2]) as i32, digits(&m[3]) as i32);
        for day in 0..8 {
            let at = mktime(t.year, t.mon, t.mday + day, h, mi, 0)?;
            if at > after && (&m[1] == "daily" || localtime(at).wday < 5) {
                return Some(at);
            }
        }
    }
    EVERY_HOURS
        .captures(every)
        .map(|m| after + (digits(&m[1]) * 3600) as f64)
}

/// Whether an item of a conversation is kept: one that says something, or that pictures came with.
pub fn worth(it: &Value) -> bool {
    !strip(&text(get(it, "text"))).is_empty() || truthy(get(it, "pics"))
}

/// What a step changed, as it is written beside it: a line for each (none has a line's end in it); None for an item
/// that says nothing of it.
fn made_of(it: &Value) -> Option<String> {
    let made = get(it, "made").as_array()?;
    let lines: Vec<&str> = made.iter().filter_map(Value::as_str).collect();
    Some(lines.join("\n"))
}

/// The pictures of one kept item, as written beside it.
pub fn pics_in(text: &str) -> Vec<Value> {
    if text.is_empty() {
        return vec![];
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(got)) => got.into_iter().filter(Value::is_object).collect(),
        _ => vec![],
    }
}

/// A row of the deck that is a session of its own: an agent the person talks to, not one another session started, a
/// sub-agent's thread (with or without its starter in sight), a thread that keeps no conversation (both marked 'sub'),
/// a run with no window, or a card for something still starting.
pub fn bindable(s: &Value) -> bool {
    get(s, "kind").as_str().is_some_and(|k| AGENTS.contains(&k))
        && !matches!(get(s, "state").as_str(), Some("gone" | "ended"))
        && !truthy(get(s, "starting"))
        && !truthy(get(s, "parent"))
        && !truthy(get(s, "parent_id"))
        && !truthy(get(s, "from"))
        && !truthy(get(s, "sub"))
}

/// `prefix + uuid.uuid4().hex[:8]`: eight hex digits of four random bytes (the first four of a uuid4 are all random).
fn new_id(prefix: &str) -> Result<String> {
    let mut b = [0u8; 4];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no random bytes: {e}"))?;
    Ok(format!(
        "{prefix}{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// `x or time.time()`.
fn or_now(x: Option<f64>) -> f64 {
    x.filter(|x| *x != 0.0).unwrap_or_else(time)
}

fn opt(i: i64) -> Option<i64> {
    (i != 0).then_some(i)
}

/// A lock the thread holding it may take again (Python's `threading.RLock`).
struct RLock {
    state: Mutex<(Option<ThreadId>, usize)>,
    free: Condvar,
}

struct RGuard<'a>(&'a RLock);

impl RLock {
    fn new() -> RLock {
        RLock {
            state: Mutex::new((None, 0)),
            free: Condvar::new(),
        }
    }

    fn acquire(&self) -> RGuard<'_> {
        let me = std::thread::current().id();
        let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match s.0 {
                None => {
                    *s = (Some(me), 1);
                    break;
                }
                Some(t) if t == me => {
                    s.1 += 1;
                    break;
                }
                _ => s = self.free.wait(s).unwrap_or_else(PoisonError::into_inner),
            }
        }
        RGuard(self)
    }
}

impl Drop for RGuard<'_> {
    fn drop(&mut self) {
        let mut s = self.0.state.lock().unwrap_or_else(PoisonError::into_inner);
        s.1 -= 1;
        if s.1 == 0 {
            s.0 = None;
            self.0.free.notify_one();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a terminal's pane still exists (`bind`'s THERE): True, False, or None when that cannot be told.
pub type There<'a> = &'a dyn Fn(&Row) -> Option<bool>;

/// The record. It is `Send + Sync`: the deck's threads share one. Each change (`tx`) opens the file, does its work in
/// one transaction (BEGIN IMMEDIATE) and closes it again, one at a time in this process (the lock) and among the
/// processes that use the file (SQLite's own lock, waited on up to five seconds); each reading (`read`) opens the file
/// on its own, with no lock of this process.
pub struct Book {
    pub path: PathBuf,
    lock: RLock,
    /// (kept id -> when the deck first did not see it)
    pub missing: Mutex<HashMap<String, f64>>,
    /// (kept id -> (when the person stopped it, its process): what is still seen of that process for a moment is on its way out)
    pub stopping: Mutex<HashMap<String, (f64, Value)>>,
    /// (searching by any three characters in a row: where this SQLite has it; else a plain look through)
    pub fts: bool,
}

static PIC_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[0-9a-f]{8,64}\.(png|jpeg|gif|webp)\z").unwrap());
static PIC_KID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9_-]*\z").unwrap());

fn objects(rows: Vec<Row>) -> Value {
    Value::Array(rows.into_iter().map(Value::Object).collect())
}

/// Whether an error making the words' index says this SQLite cannot have it: no FTS5, or no trigram tokenizer
/// ("no such module: fts5", "no such tokenizer: trigram"), which SQLite says with its plain error, SQLITE_ERROR. A
/// lock waited for in vain, a disk full, a file that cannot be written are no such thing: errors, as they are of the
/// statements before it. (Fixed in 0.45.1: the Python's `except sqlite3.OperationalError` took "database is locked"
/// for it too, and a Book opened while another process held the file searched without the index and indexed no words
/// for its whole life.)
pub(crate) fn no_index(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.extended_code & 0xff == rusqlite::ffi::SQLITE_ERROR)
}

fn columns(c: &Connection, table: &str) -> Result<HashSet<String>> {
    Ok(dicts(c, &format!("PRAGMA table_info({table})"), [])?
        .iter()
        .map(|r| text(at(r, "name")))
        .collect())
}

impl Book {
    /// `Book(path)`: the record at PATH (None, or an empty path: the one the environment names), its tables made
    /// where they are not, and the columns added that a record made by an earlier version lacks.
    pub fn new(path: Option<&Path>) -> Result<Book> {
        let path = path
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| (*PATH).clone(), Path::to_path_buf);
        if let Some(d) = path.parent() {
            makedirs(d, 0o700)?;
        }
        let mut book = Book {
            path,
            lock: RLock::new(),
            missing: Mutex::new(HashMap::new()),
            stopping: Mutex::new(HashMap::new()),
            fts: false,
        };
        let c = book._open()?;
        c.execute_batch(SCHEMA)?;
        let have = columns(&c, "kept")?;
        for col in ["wt", "wt_branch", "meta"] {
            // (a record made before a session could have a worktree of its own, or before what model it runs on was kept)
            if !have.contains(col) {
                c.execute_batch(&format!(
                    "ALTER TABLE kept ADD COLUMN {col} TEXT NOT NULL DEFAULT ''"
                ))?;
            }
        }
        for col in ["replied", "seen"] {
            // (when its last turn ended, and when the person last looked at it: empty in a record from before, so nothing old counts as unread)
            if !have.contains(col) {
                c.execute_batch(&format!("ALTER TABLE kept ADD COLUMN {col} REAL"))?;
            }
        }
        if !columns(&c, "reads")?.contains("v") {
            // (copies made before a reading had a number: all of reading 0)
            c.execute_batch("ALTER TABLE reads ADD COLUMN v INTEGER NOT NULL DEFAULT 0")?;
        }
        if !columns(&c, "said")?.contains("pics") {
            // (a record from before pictures were kept)
            c.execute_batch("ALTER TABLE said ADD COLUMN pics TEXT NOT NULL DEFAULT ''")?;
        }
        if !columns(&c, "said")?.contains("made") {
            // (one from before a step's changes stood beside it, or a new one: `SCHEMA` is the Python's)
            c.execute_batch("ALTER TABLE said ADD COLUMN made TEXT")?;
        }
        // (reading 6 keeps a message whole: of reading 5's copies, those that hold no message of exactly 4,000
        // characters, where reading 5 cut one, are what reading 6 would make, and count as of it. Once: after it, no
        // copy is of reading 5)
        c.execute(
            "UPDATE reads SET v = ?1 WHERE v = ?1 - 1 AND NOT EXISTS (SELECT 1 FROM said s WHERE s.kept = reads.kept AND s.seg = reads.seg AND length(s.text) = 4000)",
            [SAID_V],
        )?;
        // (searching by any three characters in a row: where this SQLite has it; else a plain look through)
        book.fts = match c.execute_batch(WORDS) {
            Ok(()) => true,
            Err(e) if no_index(&e) => false,
            Err(e) => return Err(e.into()),
        };
        Ok(book)
    }

    fn _open(&self) -> Result<Connection> {
        // (no journal mode set: DELETE, readable from a sandbox)
        let c = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        c.busy_timeout(Duration::from_secs(5))?;
        Ok(c)
    }

    /// One change: what it reads and what it writes are one step, among the service and the command line.
    ///
    /// F is given the connection inside a transaction begun with BEGIN IMMEDIATE; what it returns is committed, an
    /// error it returns rolls it back and is returned. Nested in the same thread (as Python's RLock lets it be), the
    /// inner one waits for the outer one's SQLite lock as the Python's does.
    pub fn tx<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let _held = self.lock.acquire();
        let c = self._open()?;
        c.execute_batch("BEGIN IMMEDIATE")?;
        match f(&c) {
            Ok(v) => {
                c.execute_batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = c.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// A look at the record: F is given a connection of its own (no transaction begun, no lock of this process).
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let c = self._open()?;
        f(&c)
    }

    pub fn meta(&self, key: &str, value: Option<&str>) -> Result<Option<String>> {
        self.tx(|c| {
            if let Some(v) = value {
                c.execute(
                    "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![key, v],
                )?;
                return Ok(Some(v.to_string()));
            }
            let r = one(c, "SELECT value FROM meta WHERE key = ?", [key])?;
            Ok(r.and_then(|r| match at(&r, "value") {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                v => Some(text(v)),
            }))
        })
    }

    // ---------- workspaces ----------

    pub fn _spaces(c: &Connection) -> Result<Vec<Row>> {
        let mut out: Vec<Row> = Vec::new();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        for mut r in dicts(c, "SELECT * FROM spaces ORDER BY made", [])? {
            r.insert("places".into(), json!([]));
            let id = text(at(&r, "id"));
            match by_id.get(&id) {
                Some(&i) => out[i] = r,
                None => {
                    by_id.insert(id, out.len());
                    out.push(r);
                }
            }
        }
        for r in dicts(c, "SELECT * FROM places ORDER BY main DESC, at", [])? {
            if let Some(&i) = by_id.get(&text(at(&r, "space")))
                && let Some(Value::Array(places)) = out[i].get_mut("places")
            {
                places.push(json!({"path": at(&r, "path"), "host": at(&r, "host"), "main": truthy(at(&r, "main")), "at": at(&r, "at")}));
            }
        }
        Ok(out)
    }

    pub fn spaces(&self) -> Result<Vec<Row>> {
        self.read(Self::_spaces)
    }

    /// A new workspace with its folders; returns its id. A folder another workspace already has is refused.
    pub fn space_add(
        &self,
        name: &str,
        paths: &[impl AsRef<str>],
        sid: Option<&str>,
        grp: &str,
        at: Option<f64>,
    ) -> Result<String> {
        let (name, at) = (line(name, 60), or_now(at));
        if name.is_empty() {
            return Err(no(["name"]));
        }
        let sid = match sid.filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None => new_id("w-")?,
        };
        self.tx(|c| {
            if one(c, "SELECT 1 FROM spaces WHERE id = ?", [&sid])?.is_some() {
                return Err(no(["there", sid.as_str()]));
            }
            c.execute(
                "INSERT INTO spaces (id, name, grp, made, at) VALUES (?, ?, ?, ?, ?)",
                params![sid, name, grp, at, at],
            )?;
            let mut folders: Vec<String> = Vec::new();
            for p in paths.iter().map(AsRef::as_ref).filter(|p| !p.is_empty()) {
                let p = norm(p);
                if !folders.contains(&p) {
                    folders.push(p);
                }
            }
            for (i, p) in folders.iter().enumerate() {
                Self::_place(c, &sid, p, at, i == 0)?;
            }
            Ok(())
        })?;
        Ok(sid)
    }

    fn _place(c: &Connection, sid: &str, p: &str, at: f64, main: bool) -> Result<()> {
        if p.is_empty() || p == "/" {
            return Err(no(["folder", p]));
        }
        let other = one(
            c,
            "SELECT s.name FROM places p JOIN spaces s ON s.id = p.space WHERE p.path = ? AND p.host = ? AND p.space != ?",
            params![p, "", sid],
        )?;
        if let Some(other) = other {
            return Err(no([
                "taken".to_string(),
                p.to_string(),
                text(crate::py::at(&other, "name")),
            ]));
        }
        c.execute(
            "INSERT OR IGNORE INTO places (space, path, host, main, at) VALUES (?, ?, ?, ?, ?)",
            params![sid, p, "", i64::from(main), at],
        )?;
        Ok(())
    }

    pub fn space_set(
        &self,
        sid: &str,
        name: Option<&str>,
        grp: Option<&str>,
        archived: Option<bool>,
    ) -> Result<()> {
        self.tx(|c| {
            if one(c, "SELECT 1 FROM spaces WHERE id = ?", [sid])?.is_none() {
                return Err(no(["space"]));
            }
            if let Some(name) = name {
                if line(name, 60).is_empty() {
                    return Err(no(["name"]));
                }
                c.execute(
                    "UPDATE spaces SET name = ?, at = ? WHERE id = ?",
                    params![line(name, 60), time(), sid],
                )?;
            }
            if let Some(grp) = grp {
                c.execute("UPDATE spaces SET grp = ? WHERE id = ?", params![grp, sid])?;
            }
            if let Some(archived) = archived {
                c.execute(
                    "UPDATE spaces SET archived = ? WHERE id = ?",
                    params![archived.then(time), sid],
                )?;
            }
            Ok(())
        })
    }

    pub fn place_add(&self, sid: &str, path: &str) -> Result<String> {
        let p = norm(path);
        self.tx(|c| {
            if one(c, "SELECT 1 FROM spaces WHERE id = ?", [sid])?.is_none() {
                return Err(no(["space"]));
            }
            let first = one(c, "SELECT 1 FROM places WHERE space = ?", [sid])?.is_none();
            Self::_place(c, sid, &p, time(), first)
        })?;
        Ok(p)
    }

    /// A folder out of a workspace: nothing on disk is touched; the sessions opened in it are then in no workspace
    /// (unless another folder of one still covers them).
    pub fn place_drop(&self, sid: &str, path: &str) -> Result<()> {
        let p = norm(path);
        self.tx(|c| {
            let was = one(c, "SELECT main FROM places WHERE space = ? AND path = ?", params![sid, p])?;
            c.execute("DELETE FROM places WHERE space = ? AND path = ?", params![sid, p])?;
            if was.is_some_and(|w| truthy(at(&w, "main"))) {
                // (the default folder went: the oldest one left is it now)
                c.execute(
                    "UPDATE places SET main = 1 WHERE rowid = (SELECT rowid FROM places WHERE space = ? ORDER BY at LIMIT 1)",
                    [sid],
                )?;
            }
            Ok(())
        })
    }

    pub fn place_main(&self, sid: &str, path: &str) -> Result<()> {
        let p = norm(path);
        self.tx(|c| {
            if one(
                c,
                "SELECT 1 FROM places WHERE space = ? AND path = ?",
                params![sid, p],
            )?
            .is_none()
            {
                return Err(no(["place", p.as_str()]));
            }
            c.execute(
                "UPDATE places SET main = (path = ?) WHERE space = ?",
                params![p, sid],
            )?;
            Ok(())
        })
    }

    /// A workspace gone (the person's word): its folders stay on disk, its sessions are in no workspace.
    pub fn space_drop(&self, sid: &str) -> Result<()> {
        self.tx(|c| {
            c.execute("DELETE FROM places WHERE space = ?", [sid])?;
            c.execute("DELETE FROM spaces WHERE id = ?", [sid])?;
            c.execute(
                "UPDATE kept SET space = NULL, spaced = 0 WHERE space = ?",
                [sid],
            )?;
            Ok(())
        })
    }

    // ---------- sessions ----------

    /// A session the person starts from the page or the command line, before anything runs for it; returns its id.
    /// What is then started for it carries STURNUS_SESSION=<id>, and is bound to it when the deck sees it.
    pub fn add(
        &self,
        title: &str,
        folder: &str,
        kind: &str,
        space: Option<&str>,
        name: &str,
        at: Option<f64>,
    ) -> Result<String> {
        let (at, kid) = (or_now(at), new_id("s-")?);
        let space = space.filter(|s| !s.is_empty());
        self.tx(|c| {
            let sp = match space {
                Some(s) => Some(s.to_string()),
                None => nearest(&Self::_spaces(c)?, folder),
            };
            c.execute(
                "INSERT INTO kept (id, title, titled, space, spaced, folder, kind, name, made, at, state) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![kid, line(title, 120), i64::from(!title.is_empty()), sp, i64::from(space.is_some()), norm(folder), kind, name, at, at, "stopped"],
            )?;
            Ok(())
        })?;
        Ok(kid)
    }

    /// A terminal is about to be opened for a session, with this mark: the first process seen carrying it is the
    /// session's.
    pub fn start(&self, mark: &str, kid: &str, now: Option<f64>) -> Result<()> {
        let now = or_now(now);
        self.tx(|c| {
            c.execute("DELETE FROM starts WHERE at < ?", [now - 30.0 * 86400.0])?;
            c.execute(
                "INSERT OR REPLACE INTO starts (mark, kept, at) VALUES (?, ?, ?)",
                params![mark, kid, now],
            )?;
            Ok(())
        })
    }

    pub fn _full(c: &Connection, kid: &str) -> Result<Option<Row>> {
        let Some(mut k) = one(c, "SELECT * FROM kept WHERE id = ?", [kid])? else {
            return Ok(None);
        };
        k.insert(
            "segs".into(),
            objects(dicts(
                c,
                "SELECT * FROM segs WHERE kept = ? ORDER BY n",
                [kid],
            )?),
        );
        k.insert(
            "terms".into(),
            objects(dicts(
                c,
                "SELECT * FROM terms WHERE kept = ? ORDER BY n",
                [kid],
            )?),
        );
        Ok(Some(k))
    }

    pub fn get(&self, kid: &str) -> Result<Option<Row>> {
        self.read(|c| Self::_full(c, kid))
    }

    /// Every session with what it runs on now: its latest conversation (and the one before), its open terminal (if
    /// any), and how many of each it has had. The newest first.
    pub fn all(&self) -> Result<Vec<Row>> {
        let mut out = self.read(|c| {
            let mut out: Vec<Row> = Vec::new();
            let mut by_id: HashMap<String, usize> = HashMap::new();
            for mut r in dicts(c, "SELECT * FROM kept", [])? {
                for (f, v) in [
                    ("seg", Value::Null),
                    ("prev", Value::Null),
                    ("term", Value::Null),
                    ("nsegs", 0.into()),
                    ("nterms", 0.into()),
                ] {
                    r.insert(f.into(), v);
                }
                let id = text(at(&r, "id"));
                match by_id.get(&id) {
                    Some(&i) => out[i] = r,
                    None => {
                        by_id.insert(id, out.len());
                        out.push(r);
                    }
                }
            }
            for r in dicts(c, "SELECT * FROM segs ORDER BY n", [])? {
                if let Some(&i) = by_id.get(&text(at(&r, "kept"))) {
                    let k = &mut out[i];
                    let seg = k
                        .insert("seg".into(), Value::Object(r))
                        .unwrap_or(Value::Null);
                    k.insert("prev".into(), seg);
                    let n = int(at(k, "nsegs")) + 1;
                    k.insert("nsegs".into(), n.into());
                }
            }
            for r in dicts(c, "SELECT * FROM terms ORDER BY n", [])? {
                if let Some(&i) = by_id.get(&text(at(&r, "kept"))) {
                    let k = &mut out[i];
                    let n = int(at(k, "nterms")) + 1;
                    k.insert("nterms".into(), n.into());
                    if at(&r, "ended").is_null() {
                        k.insert("term".into(), Value::Object(r.clone()));
                    }
                    k.insert("last_term".into(), Value::Object(r));
                }
            }
            Ok(out)
        })?;
        out.sort_by(|a, b| num0(at(b, "at")).total_cmp(&num0(at(a, "at"))));
        Ok(out)
    }

    /// The deck polls for a summary of every session, including older and archived ones.
    /// Read only the latest segment, active terminal and last stop, with indexed counts.
    pub fn view_rows(&self) -> Result<Vec<Row>> {
        let mut out=self.read(|c| dicts(c, "SELECT k.*,
            (SELECT count(*) FROM segs WHERE kept=k.id) AS nsegs,
            (SELECT count(*) FROM terms WHERE kept=k.id) AS nterms,
            s.kind AS seg_kind, s.conv AS conv, s.path AS seg_path,
            t.n AS term_n, t.mux, t.grp, t.pane, t.origin, t.began, e.ended, e.why
            FROM kept k
            LEFT JOIN segs s ON s.rowid=(SELECT rowid FROM segs WHERE kept=k.id ORDER BY n DESC LIMIT 1)
            LEFT JOIN terms t ON t.rowid=(SELECT rowid FROM terms WHERE kept=k.id AND ended IS NULL ORDER BY n DESC LIMIT 1)
            LEFT JOIN terms e ON e.rowid=(SELECT rowid FROM terms WHERE kept=k.id ORDER BY n DESC LIMIT 1)
            ORDER BY k.at DESC, k.rowid", []))?;
        for row in &mut out {
            let mut take = |key: &str| row.shift_remove(key).unwrap_or(Value::Null);
            let kind = take("seg_kind");
            let conv = take("conv");
            let path = take("seg_path");
            let seg = if kind.is_null() {
                Value::Null
            } else {
                json!({"kind":kind,"conv":conv,"path":path})
            };
            let n = take("term_n");
            let term = if n.is_null() {
                Value::Null
            } else {
                json!({"n":n,"mux":take("mux"),"grp":take("grp"),"pane":take("pane"),"origin":take("origin"),"began":take("began")})
            };
            let ended = take("ended");
            let last = if ended.is_null() {
                Value::Null
            } else {
                json!({"ended":ended,"why":take("why")})
            };
            row.insert("seg".into(), seg);
            row.insert("term".into(), term);
            row.insert("last_term".into(), last);
        }
        Ok(out)
    }

    /// The background reader needs only the two newest segments of each session.
    // CROSS JOIN keeps sessions on the outside. The (kept, n) index supplies
    // at most two rowids per session, even for very long histories.
    pub fn recent_segments(&self) -> Result<Vec<Row>> {
        self.read(|c| {
            dicts(
                c,
                "SELECT s.* FROM kept k CROSS JOIN segs s
            ON s.rowid IN (SELECT rowid FROM segs WHERE kept=k.id ORDER BY n DESC LIMIT 2)
            ORDER BY k.at DESC, k.rowid, s.n",
                [],
            )
        })
    }

    /// The person's word on a session: its title, its workspace ('' takes it back to the one its folder is in),
    /// pinned, archived.
    ///
    /// F holds the fields given, as the Python's keyword arguments: title, space, pinned, seen, archived, kind, meta,
    /// wt (with wt_branch).
    pub fn set(&self, kid: &str, f: &Value) -> Result<()> {
        let empty = Map::new();
        let f = f.as_object().unwrap_or(&empty);
        self.tx(|c| {
            let Some(k) = one(c, "SELECT * FROM kept WHERE id = ?", [kid])? else {
                return Err(no(["session"]));
            };
            let now = time();
            if let Some(t) = f.get("title") {
                let t = line(&text(t), 120);
                c.execute(
                    "UPDATE kept SET title = ?, titled = ? WHERE id = ?",
                    params![t, i64::from(!t.is_empty()), kid],
                )?;
            }
            if let Some(sp) = f.get("space") {
                let sp = if truthy(sp) { sp.clone() } else { Value::Null };
                if truthy(&sp) && one(c, "SELECT 1 FROM spaces WHERE id = ?", [Arg(&sp)])?.is_none()
                {
                    return Err(no(["space"]));
                }
                let to = if truthy(&sp) {
                    sp.clone()
                } else {
                    nearest(&Self::_spaces(c)?, &text(at(&k, "folder")))
                        .map_or(Value::Null, Value::String)
                };
                c.execute(
                    "UPDATE kept SET space = ?, spaced = ? WHERE id = ?",
                    params![Arg(&to), i64::from(truthy(&sp)), kid],
                )?;
            }
            if let Some(p) = f.get("pinned") {
                c.execute(
                    "UPDATE kept SET pinned = ? WHERE id = ?",
                    params![truthy(p).then_some(now), kid],
                )?;
            }
            if f.contains_key("seen") {
                // (the person has it in front of them: what it said up to now is read)
                c.execute("UPDATE kept SET seen = ? WHERE id = ?", params![now, kid])?;
            }
            if let Some(a) = f.get("archived") {
                c.execute(
                    "UPDATE kept SET archived = ? WHERE id = ?",
                    params![truthy(a).then_some(now), kid],
                )?;
                if truthy(a) {
                    // (archived: out of the pinned ones too)
                    c.execute("UPDATE kept SET pinned = NULL WHERE id = ?", [kid])?;
                }
            }
            if let Some(kind) = f.get("kind") {
                c.execute(
                    "UPDATE kept SET kind = ? WHERE id = ?",
                    params![Arg(kind), kid],
                )?;
            }
            if let Some(m) = f.get("meta") {
                // (the model it last ran on, and how: kept so a stopped session still says)
                let m = if truthy(m) {
                    dumps(m, false)
                } else {
                    String::new()
                };
                c.execute("UPDATE kept SET meta = ? WHERE id = ?", params![m, kid])?;
            }
            if let Some(wt) = f.get("wt") {
                // (the worktree sturnus made for it, and its branch; '' once it is merged and gone)
                let branch = or(f.get("wt_branch").unwrap_or(&Value::Null), "");
                c.execute(
                    "UPDATE kept SET wt = ?, wt_branch = ? WHERE id = ?",
                    params![norm(&text(wt)), Arg(&branch), kid],
                )?;
            }
            Ok(())
        })
    }

    /// Every session read, as of now: the person's word that what is unread need not be opened one by one.
    pub fn seen_all(&self) -> Result<()> {
        self.tx(|c| {
            c.execute("UPDATE kept SET seen = ? WHERE replied IS NOT NULL AND replied > COALESCE(seen, 0)", [time()])?;
            Ok(())
        })
    }

    /// A session deleted for good: only an archived one (the conversations' own files are the agents', and stay).
    pub fn drop(&self, kid: &str) -> Result<()> {
        self.drop_how(kid, true)
    }

    /// `drop`, of one that seems to have been no session at all: its conversations are not marked, so that one with
    /// words in it after all (its file could not be read just then, or was away) becomes a session again.
    pub fn let_go(&self, kid: &str) -> Result<()> {
        self.drop_how(kid, false)
    }

    fn drop_how(&self, kid: &str, mark: bool) -> Result<()> {
        self.tx(|c| {
            let Some(k) = one(c, "SELECT archived FROM kept WHERE id = ?", [kid])? else {
                return Err(no(["session"]));
            };
            if !truthy(at(&k, "archived")) {
                return Err(no(["archive"]));
            }
            let convs = dicts(c, "SELECT kind, conv FROM segs WHERE kept = ?", [kid])?;
            for r in convs.iter().filter(|_| mark) {
                c.execute(
                    "INSERT OR REPLACE INTO dropped (kind, conv, at) VALUES (?, ?, ?)",
                    params![Arg(at(r, "kind")), Arg(at(r, "conv")), time()],
                )?;
            }
            let words: &[&str] = if self.fts { &["words"] } else { &[] };
            for t in ["segs", "terms", "said", "reads"].iter().chain(words) {
                c.execute(&format!("DELETE FROM {t} WHERE kept = ?"), [kid])?;
            }
            c.execute("DELETE FROM kept WHERE id = ?", [kid])?;
            Ok(())
        })?;
        if let Some(d) = self.pic_dir(kid) {
            let _ = std::fs::remove_dir_all(d); // (the pictures kept for it)
        }
        Ok(())
    }

    /// A conversation becomes a session's latest: the one before it is over.
    pub fn _seg(
        c: &Connection,
        kid: &str,
        kind: &str,
        conv: &str,
        path: &str,
        at: f64,
        how: &str,
    ) -> Result<()> {
        let m = one(c, "SELECT MAX(n) m FROM segs WHERE kept = ?", [kid])?.unwrap_or_default();
        let n = int(crate::py::at(&m, "m")) + 1;
        c.execute(
            "UPDATE segs SET ended = ? WHERE kept = ? AND ended IS NULL",
            params![at, kid],
        )?;
        c.execute(
            "INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![kid, n, kind, conv, path, at, how],
        )?;
        Ok(())
    }

    /// A conversation that goes from one session to another takes along what the record copied of it: what was said
    /// (and the index of its words), how far its file is read, and the pictures kept for those words (copied: the
    /// session it leaves may name them too; one not copied is read from the conversation's file, as before it was
    /// kept).
    fn _seg_moved(&self, c: &Connection, from: (&str, i64), to: (&str, i64)) -> Result<()> {
        let pics: Vec<String> = dicts(
            c,
            "SELECT pics FROM said WHERE kept = ? AND seg = ? AND pics != ''",
            params![from.0, from.1],
        )?
        .iter()
        .flat_map(|r| pics_in(&text(at(r, "pics"))))
        .filter(|p| truthy(get(p, "k")))
        .map(|p| format!("{}.{}", text(get(&p, "h")), text(get(&p, "t"))))
        .collect();
        let words: &[&str] = if self.fts { &["words"] } else { &[] };
        for t in ["said", "reads"].iter().chain(words) {
            c.execute(
                &format!("UPDATE {t} SET kept = ?, seg = ? WHERE kept = ? AND seg = ?"),
                params![to.0, to.1, from.0, from.1],
            )?;
        }
        if let (Some(a), Some(b)) = (self.pic_dir(from.0), self.pic_dir(to.0)) {
            for name in pics.iter().filter(|n| PIC_NAME.is_match(n)) {
                if a.join(name).is_file() && !b.join(name).exists() && makedirs(&b, 0o700).is_ok() {
                    let _ = std::fs::copy(a.join(name), b.join(name));
                }
            }
        }
        Ok(())
    }

    /// Conversations found on disk that no session has yet: each becomes a stopped session, as it was left. convs:
    /// [{kind, conv, path, folder, began, at, title, note}]. One written in the last ten minutes is left for now: it
    /// is running, and the deck binds it to the session it runs for. Returns how many were new.
    pub fn learn(&self, convs: &[Value], now: Option<f64>) -> Result<usize> {
        let now = or_now(now);
        self.tx(|c| {
            let mut n = 0;
            let spaces = Self::_spaces(c)?;
            let mut have: HashSet<(String, String)> = dicts(c, "SELECT kind, conv FROM segs UNION SELECT kind, conv FROM dropped", [])?
                .iter()
                .map(|r| (text(at(r, "kind")), text(at(r, "conv"))))
                .collect();
            for v in convs {
                let (kind, conv) = (get(v, "kind"), get(v, "conv"));
                let key = (text(kind), text(conv));
                if !truthy(conv)
                    || !kind.as_str().is_some_and(|k| AGENTS.contains(&k))
                    || have.contains(&key)
                    || num0(get(v, "at")) > now - 600.0
                {
                    continue;
                }
                have.insert(key);
                let (kid, at) = (new_id("s-")?, or(get(v, "at"), now));
                let began = or(get(v, "began"), at.clone());
                let folder = text(get(v, "folder"));
                c.execute(
                    "INSERT INTO kept (id, title, space, folder, kind, name, made, at, state, note) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        kid,
                        line(&text(get(v, "title")), 120),
                        nearest(&spaces, &folder),
                        norm(&folder),
                        Arg(kind),
                        Arg(&or(get(v, "name"), "")),
                        Arg(&began),
                        Arg(&at),
                        "stopped",
                        line(&text(get(v, "note")), 300)
                    ],
                )?;
                c.execute(
                    "INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, ?, ?, ?, ?, ?)",
                    params![kid, Arg(kind), Arg(conv), Arg(&or(get(v, "path"), "")), Arg(&began), "found"],
                )?;
                n += 1;
            }
            Ok(n)
        })
    }

    /// The deck's rows, bound to the sessions here; returns {row id: session id}. A row is the session whose
    /// conversation it shows; else the one whose terminal the same process is (it went on with a new conversation);
    /// else the one it was started for (the row's 'want', its STURNUS_SESSION, when its 'mark', its STURNUS_NEW, is the
    /// one issued for that session and no other process has shown up with it: both are inherited by what it starts);
    /// else a new session. Its terminal is noted when it moves into one, and closed when the row has been out of sight for a
    /// while: why, by BOOT (when the machine started) and THERE (whether a terminal's pane still exists: True, False,
    /// or None when that cannot be told).
    pub fn bind(
        &self,
        live: &[Value],
        now: Option<f64>,
        boot: f64,
        there: Option<There<'_>>,
    ) -> Result<HashMap<String, String>> {
        let now = or_now(now);
        let mut out = HashMap::new();
        self.tx(|c| {
            let mut order: Vec<String> = Vec::new();
            let mut kept: HashMap<String, Row> = HashMap::new();
            for r in dicts(c, "SELECT * FROM kept", [])? {
                let id = text(at(&r, "id"));
                if kept.insert(id.clone(), r).is_none() {
                    order.push(id);
                }
            }
            let mut by_conv: HashMap<(String, String), String> = dicts(c, "SELECT kind, conv, kept FROM segs", [])?
                .iter()
                .map(|r| ((text(at(r, "kind")), text(at(r, "conv"))), text(at(r, "kept"))))
                .collect();
            let mut nseg: HashMap<String, i64> = dicts(c, "SELECT kept, COUNT(*) n FROM segs GROUP BY kept", [])?
                .iter()
                .map(|r| (text(at(r, "kept")), int(at(r, "n"))))
                .collect();
            let mut opened_order: Vec<String> = Vec::new();
            let mut opened: HashMap<String, Row> = HashMap::new();
            for r in dicts(c, "SELECT * FROM terms WHERE ended IS NULL", [])? {
                let k = text(at(&r, "kept"));
                if opened.insert(k.clone(), r).is_none() {
                    opened_order.push(k);
                }
            }
            // ((pid, pid_at) -> kept id; a later one of the same key in place of an earlier, as in a dict)
            let by_pid: Vec<(Value, i64, String)> = opened_order
                .iter()
                .map(|k| (k, &opened[k]))
                .filter(|(_, t)| truthy(at(t, "pid")))
                .map(|(k, t)| (at(t, "pid").clone(), int(at(t, "pid_at")), k.clone()))
                .collect();
            let mut starts: HashMap<String, Row> =
                dicts(c, "SELECT * FROM starts", [])?.into_iter().map(|r| (text(at(&r, "mark")), r)).collect();
            let spaces = Self::_spaces(c)?;
            let mut seen: HashSet<String> = HashSet::new();
            let no_loc = Value::Object(Map::new());
            for s in live {
                if !bindable(s) {
                    continue;
                }
                let kind = get(s, "kind");
                let kind_s = text(kind);
                // (its process: the one the deck names as showing one conversation at a time, 'proc'; a row without that word, its own)
                let conv = text(get(s, "session"));
                let pid = if s.get("proc").is_some() { get(s, "proc").clone() } else { or(get(s, "window_pid"), get(s, "pid").clone()) };
                let pid_at = int(get(s, "pid_at"));
                let mut kid = if conv.is_empty() { None } else { by_conv.get(&(kind_s.clone(), conv.clone())).cloned() };
                let mut how = "";
                let again = |k: &str, kept: &HashMap<String, Row>, nseg: &HashMap<String, i64>| {
                    let n = nseg.get(k).copied().unwrap_or(0) != 0;
                    if n && kept.get(k).is_some_and(|r| eq(at(r, "kind"), kind)) {
                        "clear"
                    } else if n {
                        "handover"
                    } else {
                        "new"
                    }
                };
                if kid.is_none()
                    && truthy(&pid)
                    && let Some((_, _, k)) = by_pid.iter().rev().find(|(p, a, _)| eq(p, &pid) && *a == pid_at)
                {
                    how = again(k, &kept, &nseg);
                    kid = Some(k.clone());
                }
                // (a conversation filed under another session than the one its process was started for. Until
                // 0.49.0 two live Claude Code sessions of one name were one to the deck, and the first event of a
                // session just started could be read as the other's next conversation; the session the person had
                // started stayed empty, its start never claimed. The mark of a start no process has claimed, in
                // the environment of the process that shows the conversation, is the stronger word, where that
                // process is not the other session's own and the conversation was first seen after the mark was
                // issued (one older than the mark is another session's that this process took up, `/resume`: that
                // session going on, as ever): the conversation goes to the session it was started for, and the
                // other one's conversation before it stands open again)
                if let Some(j) = kid.clone()
                    && truthy(&pid)
                    && let Some(st) = starts.get(&text(get(s, "mark")))
                    && at(st, "pid").is_null()
                    && eq(at(st, "kept"), get(s, "want"))
                {
                    let k = text(at(st, "kept"));
                    // (the other session's own terminal, as the record has it. Where the process began once the mark
                    // was issued, the record is wrong there too: 0.49.0 took the rows of both sessions for the
                    // older one, and whichever came first in a pass became its terminal)
                    let theirs = by_pid.iter().any(|(p, a, o)| *o == j && eq(p, &pid) && *a == pid_at)
                        && !(pid_at != 0 && pid_at as f64 >= num0(at(st, "at")).floor());
                    let was = one(c, "SELECT n, began FROM segs WHERE kind = ? AND conv = ?", params![kind_s, conv])?.unwrap_or_default();
                    let since = truthy(at(&was, "began")) && num0(at(&was, "began")) >= num0(at(st, "at"));
                    // (also where the session it was started for is another row's already in this pass: a second
                    // terminal opened for it meanwhile and still open. The conversation is that session's all the
                    // same; which of the two processes is its terminal is the first row's, as for any session in two)
                    if k != j && kept.contains_key(&k) && !theirs && since {
                        let m = one(c, "SELECT MAX(n) m FROM segs WHERE kept = ?", [&k])?.unwrap_or_default();
                        let n = int(crate::py::at(&m, "m")) + 1;
                        c.execute("UPDATE segs SET ended = ? WHERE kept = ? AND ended IS NULL", params![now, k])?;
                        c.execute(
                            "UPDATE segs SET kept = ?, n = ?, how = ? WHERE kind = ? AND conv = ?",
                            params![k, n, again(&k, &kept, &nseg), kind_s, conv],
                        )?;
                        self._seg_moved(c, (&j, int(at(&was, "n"))), (&k, n))?;
                        // (the one before it in the other session was ended by it, at the very moment it began)
                        c.execute(
                            "UPDATE segs SET ended = NULL WHERE kept = ? AND ended = ? AND n = (SELECT MAX(n) FROM segs WHERE kept = ?)",
                            params![j, Arg(at(&was, "began")), j],
                        )?;
                        by_conv.insert((kind_s.clone(), conv.clone()), k.clone());
                        *nseg.entry(k.clone()).or_insert(0) += 1;
                        if let Some(n) = nseg.get_mut(&j) {
                            *n -= 1;
                        }
                        how = "";
                        kid = Some(k);
                    }
                }
                if let Some(k) = &kid
                    && truthy(&pid)
                    && let Some(st) = starts.get_mut(&text(get(s, "mark")))
                    && at(st, "pid").is_null()
                    && text(at(st, "kept")) == *k
                {
                    // (the mark issued for this start is this process's, however the row was known: by its
                    // conversation, when the session was started again to go on with the one it has. Until 0.49.0
                    // it stayed unclaimed then, and the next process seen with it took the session: a run this one
                    // started, which inherits the mark, and gave the session its own kind)
                    c.execute("UPDATE starts SET pid = ?, pid_at = ? WHERE mark = ?", params![Arg(&pid), opt(pid_at), Arg(at(st, "mark"))])?;
                    st.insert("pid".into(), pid.clone());
                    st.insert("pid_at".into(), pid_at.into());
                }
                if kid.is_none()
                    && let Some(st) = starts.get_mut(&text(get(s, "mark")))
                {
                    let st_kept = text(at(st, "kept"));
                    if eq(at(st, "kept"), get(s, "want"))
                        && kept.contains_key(&st_kept)
                        && truthy(&pid)
                        && (at(st, "pid").is_null() || (eq(at(st, "pid"), &pid) && int(at(st, "pid_at")) == pid_at))
                    {
                        how = again(&st_kept, &kept, &nseg);
                        if at(st, "pid").is_null() {
                            // (this process is the one it was started as: no other is, from here on)
                            c.execute("UPDATE starts SET pid = ?, pid_at = ? WHERE mark = ?", params![Arg(&pid), opt(pid_at), Arg(at(st, "mark"))])?;
                            st.insert("pid".into(), pid.clone());
                            st.insert("pid_at".into(), pid_at.into());
                        }
                        kid = Some(st_kept);
                    }
                }
                let kid = match kid {
                    Some(k) => k,
                    None => {
                        if conv.is_empty() {
                            continue; // (nothing to know it by yet: a window before its first word)
                        }
                        let k = new_id("s-")?;
                        how = "found";
                        let made = or(&or(get(s, "born"), get(s, "since").clone()), now);
                        c.execute(
                            "INSERT INTO kept (id, folder, kind, name, made, at, state) VALUES (?, ?, ?, ?, ?, ?, ?)",
                            params![
                                k,
                                norm(&text(&or(get(s, "home"), get(s, "cwd").clone()))),
                                Arg(kind),
                                Arg(&or(get(s, "name"), "")),
                                Arg(&made),
                                Arg(&or(get(s, "at"), now)),
                                Arg(get(s, "state"))
                            ],
                        )?;
                        let r = one(c, "SELECT * FROM kept WHERE id = ?", [&k])?.unwrap_or_default();
                        if kept.insert(k.clone(), r).is_none() {
                            order.push(k.clone());
                        }
                        k
                    }
                };
                if !kept.contains_key(&kid) {
                    // (a conversation or a terminal of a session that is no longer in the record: nothing to bind it to;
                    // the Python stops the whole pass on it, a KeyError, pass after pass)
                    continue;
                }
                let halt = lock(&self.stopping).get(&kid).cloned();
                let loc = if truthy(get(s, "loc")) { get(s, "loc") } else { &no_loc };
                // (a process just stopped is not the session running again; a terminal closed with no process to its name — the Codex app's — is not reopened by the same row, until it is in a pane)
                let halted = halt.is_some_and(|(when, p)| {
                    now - when < 30.0 && if truthy(&p) { eq(&p, &pid) } else { !truthy(get(loc, "mux")) }
                });
                if seen.contains(&kid) || halted {
                    // (two rows of one session: the first one seen is it; a process just stopped is not it running again)
                    out.insert(text(get(s, "id")), kid);
                    continue;
                }
                seen.insert(kid.clone());
                out.insert(text(get(s, "id")), kid.clone());
                let mut k = kept[&kid].clone();
                if !conv.is_empty() && !by_conv.contains_key(&(kind_s.clone(), conv.clone())) {
                    let transcript = text(get(s, "transcript"));
                    Self::_seg(c, &kid, &kind_s, &conv, &transcript, now, if how.is_empty() { "found" } else { how })?;
                    by_conv.insert((kind_s.clone(), conv.clone()), kid.clone());
                    *nseg.entry(kid.clone()).or_insert(0) += 1;
                } else if !conv.is_empty() && truthy(get(s, "transcript")) {
                    c.execute(
                        "UPDATE segs SET path = ? WHERE kind = ? AND conv = ? AND path = ''",
                        params![Arg(get(s, "transcript")), kind_s, conv],
                    )?;
                }
                // its terminal: the pane it is in now (or, in none, how it was started)
                let mut t = opened.get(&kid).cloned();
                let place = |t: &Row| (text(at(t, "mux")), text(at(t, "grp")), text(at(t, "pane")));
                let mut here = (text(get(loc, "mux")), text(get(loc, "session")), text(get(loc, "pane")));
                let same = t.as_ref().is_some_and(|t| {
                    !(truthy(&pid) && truthy(at(t, "pid")) && !(eq(at(t, "pid"), &pid) && int(at(t, "pid_at")) == pid_at))
                });
                if let Some(tt) = t.clone()
                    && same
                    && place(&tt) != here
                {
                    // (a window in that very pane that only looks at it, while another app runs it: it is known to be in no pane)
                    let lk = get(get(s, "looks"), "loc");
                    let looked = truthy(lk) && (text(get(lk, "mux")), text(get(lk, "session")), text(get(lk, "pane"))) == place(&tt);
                    if here.0.is_empty() && !looked {
                        // (its place not found this pass: it is where it was)
                        here = place(&tt);
                    } else if !truthy(at(&tt, "mux")) {
                        // (its place found only now: the same terminal, known better)
                        c.execute(
                            "UPDATE terms SET mux = ?, grp = ?, pane = ?, sock = ? WHERE kept = ? AND n = ?",
                            params![here.0, here.1, here.2, text(get(loc, "sock")), kid, Arg(at(&tt, "n"))],
                        )?;
                        let mut known = tt.clone();
                        known.insert("mux".into(), here.0.clone().into());
                        known.insert("grp".into(), here.1.clone().into());
                        known.insert("pane".into(), here.2.clone().into());
                        t = Some(known);
                    }
                }
                if let Some(tt) = &t
                    && (!same || place(tt) != here)
                {
                    c.execute("UPDATE terms SET ended = ?, why = ? WHERE kept = ? AND n = ?", params![now, "moved", kid, Arg(at(tt, "n"))])?;
                    t = None;
                }
                match &t {
                    None => {
                        let last = one(c, "SELECT MAX(n) m, MAX(COALESCE(ended, began)) e FROM terms WHERE kept = ?", [&kid])?.unwrap_or_default();
                        // (it began when its process did, not when the deck first saw it there: what was said in between is this terminal's)
                        let began: Value =
                            if pid_at != 0 && num0(at(&last, "e")) < pid_at as f64 && pid_at as f64 <= now { pid_at.into() } else { now.into() };
                        let origin = if truthy(loc) { String::new() } else { line(&text(get(s, "origin")), 80) };
                        c.execute(
                            "INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, pid, pid_at, began) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                            params![kid, int(at(&last, "m")) + 1, here.0, here.1, here.2, text(get(loc, "sock")), origin, Arg(&pid), opt(pid_at), Arg(&began)],
                        )?;
                    }
                    Some(tt) if !truthy(at(tt, "pid")) && truthy(&pid) => {
                        c.execute(
                            "UPDATE terms SET pid = ?, pid_at = ? WHERE kept = ? AND n = ?",
                            params![Arg(&pid), opt(pid_at), kid, Arg(at(tt, "n"))],
                        )?;
                    }
                    Some(_) => {}
                }
                // what the session is now
                let summary = line(&text(&or(get(s, "summary"), get(s, "said").clone())), 300);
                let archived = at(&k, "archived");
                let mut new: Vec<(&str, Value)> = vec![
                    ("kind", kind.clone()),
                    ("name", or(get(s, "name"), at(&k, "name").clone())),
                    ("state", get(s, "state").clone()),
                    ("at", max(at(&k, "at"), &or(get(s, "at"), 0))),
                    ("branch", or(get(s, "branch"), "")),
                    ("work", or(get(s, "work"), "")),
                    ("note", if summary.is_empty() { at(&k, "note").clone() } else { summary.into() }),
                    (
                        "folder",
                        if truthy(at(&k, "folder")) {
                            at(&k, "folder").clone()
                        } else {
                            norm(&text(&or(get(s, "home"), get(s, "cwd").clone()))).into()
                        },
                    ),
                    // (running again: out of the archive, unless it was archived a moment ago and is still stopping)
                    ("archived", if truthy(archived) && now - num0(archived) < 60.0 { archived.clone() } else { Value::Null }),
                ];
                if !truthy(at(&k, "titled")) && truthy(get(s, "title")) {
                    new.push(("title", line(&text(get(s, "title")), 120).into()));
                }
                if num0(get(s, "replied")) > num0(at(&k, "replied")) {
                    // (a turn of its own ended since: kept, so a session that has stopped still says it has words unread)
                    new.push(("replied", get(s, "replied").clone()));
                }
                let ch: Vec<(&str, Value)> = new.into_iter().filter(|(f, v)| !eq(at(&k, f), v)).collect();
                if !ch.is_empty() {
                    let sets = ch.iter().map(|(f, _)| format!("{f} = ?")).collect::<Vec<_>>().join(", ");
                    let mut vals: Vec<Value> = ch.iter().map(|(_, v)| v.clone()).collect();
                    vals.push(kid.clone().into());
                    c.execute(&format!("UPDATE kept SET {sets} WHERE id = ?"), params_from_iter(vals.iter().map(Arg)))?;
                    for (f, v) in ch {
                        k.insert(f.into(), v);
                    }
                    kept.insert(kid.clone(), k);
                }
                lock(&self.missing).remove(&kid);
            }
            for kid in &opened_order {
                // (a terminal whose session the deck no longer sees: over, after a while)
                if seen.contains(kid) {
                    continue;
                }
                let t = &opened[kid];
                let since = *lock(&self.missing).entry(kid.clone()).or_insert(now);
                let restarted = boot != 0.0 && boot > num0(at(t, "began"));
                if !restarted && now - since < *QUIET {
                    continue;
                }
                let ok = match there {
                    Some(there) if !restarted => there(t),
                    _ => None,
                };
                let why = if restarted {
                    "restart"
                } else if ok == Some(true) {
                    "exited"
                } else if ok == Some(false) {
                    "closed"
                } else {
                    "ended"
                };
                let ended = if restarted {
                    max(at(t, "began"), kept.get(kid).map_or(&Value::Null, |k| at(k, "at")))
                } else {
                    since.into()
                };
                c.execute("UPDATE terms SET ended = ?, why = ? WHERE kept = ? AND n = ?", params![Arg(&ended), why, kid, Arg(at(t, "n"))])?;
                lock(&self.missing).remove(kid);
            }
            let missing = lock(&self.missing);
            let live_now: HashSet<&String> = seen.iter().chain(opened_order.iter().filter(|k| !seen.contains(*k) && missing.contains_key(*k))).collect();
            drop(missing);
            for kid in &order {
                let k = &kept[kid];
                if !live_now.contains(kid) && !eq(at(k, "state"), &"stopped".into()) {
                    c.execute("UPDATE kept SET state = 'stopped' WHERE id = ?", [kid])?;
                }
                if !truthy(at(k, "spaced")) {
                    // (its workspace follows the folders: one added or taken away moves it)
                    let sp = nearest(&spaces, &text(at(k, "folder"))).map_or(Value::Null, Value::String);
                    if !eq(&sp, at(k, "space")) {
                        c.execute("UPDATE kept SET space = ? WHERE id = ?", params![Arg(&sp), kid])?;
                    }
                }
            }
            Ok(())
        })?;
        Ok(out)
    }

    /// A session's open terminal marked over — the person stopped it ('stopped'), it rested too long ('rested'), it is
    /// being moved into another ('moved') — without the deck waiting to see it gone.
    pub fn close(&self, kid: &str, why: &str, now: Option<f64>) -> Result<()> {
        self.close_of(kid, why, now, None)
    }

    /// `close`, of a session whose process PROC (its number, and when it began; 0 when that is not known) was told to
    /// end: while that one goes it is not the session running again, whether the record had seen it (a session stopped
    /// before it was one has no terminal here yet) or not. What runs it since, in a process begun later, is not closed.
    pub fn close_of(
        &self,
        kid: &str,
        why: &str,
        now: Option<f64>,
        proc: Option<(i64, f64)>,
    ) -> Result<()> {
        let now = or_now(now);
        // (the record has when a process began by whole seconds)
        let by = proc
            .filter(|p| p.1 > 0.0)
            .map_or(i64::MAX, |p| p.1 as i64 + 2);
        let closed = self.tx(|c| {
            let t = one(
                c,
                "SELECT pid FROM terms WHERE kept = ? AND ended IS NULL AND COALESCE(pid_at, 0) <= ?",
                params![kid, by],
            )?;
            c.execute(
                "UPDATE terms SET ended = ?, why = ? WHERE kept = ? AND ended IS NULL AND COALESCE(pid_at, 0) <= ?",
                params![now, why, kid, by],
            )?;
            let open = "SELECT n FROM terms WHERE kept = ? AND ended IS NULL";
            if one(c, open, [kid])?.is_some() {
                return Ok(None);
            }
            c.execute("UPDATE kept SET state = 'stopped' WHERE id = ?", [kid])?;
            Ok(Some(t))
        })?;
        let Some(t) = closed else { return Ok(()) };
        lock(&self.missing).remove(kid);
        let mut stopping = lock(&self.stopping);
        stopping.retain(|_, v| now - v.0 < 30.0);
        let had = t.map_or(Value::Null, |t| at(&t, "pid").clone());
        stopping.insert(
            kid.to_string(),
            (now, proc.map_or(had, |p| Value::from(p.0))),
        );
        Ok(())
    }

    // ---------- what was said: a session's own copy of its conversations ----------

    /// How far a conversation file has been read into the record: {off, kept, seg, clipped}, or None.
    pub fn reading(&self, path: &str) -> Result<Option<Row>> {
        self.read(|c| one(c, "SELECT * FROM reads WHERE path = ?", [path]))
    }

    /// How many times a person (or what started it) has spoken in a session, as far as its conversations are copied.
    pub fn asks(&self, kid: &str) -> Result<i64> {
        self.read(|c| {
            Ok(int(at(
                &one(
                    c,
                    "SELECT COUNT(*) n FROM said WHERE kept = ? AND who = 'user'",
                    [kid],
                )?
                .unwrap_or_default(),
                "n",
            )))
        })
    }

    pub fn readings(&self) -> Result<Map<String, Value>> {
        self.read(|c| {
            Ok(dicts(c, "SELECT * FROM reads", [])?
                .into_iter()
                .map(|r| (text(at(&r, "path")), Value::Object(r)))
                .collect())
        })
    }

    /// More of a conversation, read up to OFF of its file: items [{who, text, at, pics, made}] go after what the record
    /// has.
    /// With WHOLE the file was read again from its start (or, CLIPPED, from as far back as is read at all): the items
    /// are all of it, in place of what the record had.
    #[allow(clippy::too_many_arguments)]
    pub fn say(
        &self,
        kid: &str,
        seg: i64,
        path: &str,
        off: i64,
        items: &[Value],
        clipped: i64,
        whole: bool,
    ) -> Result<()> {
        self.say_for(None, kid, seg, path, off, items, clipped, whole)
    }

    /// `say` by one who read the record a moment ago and the file since (the copying of conversations runs on a
    /// thread of its own): OF is the conversation, (kind, id), that segment was when it looked. Where the session
    /// has no such segment any more (`bind` gave the conversation to the session its process was started for, the
    /// number is another conversation's by now, the session is gone), nothing is written, and how far the file is
    /// read stays as it is: the next pass reads on where the conversation is now.
    #[allow(clippy::too_many_arguments)]
    pub fn say_for(
        &self,
        of: Option<(&str, &str)>,
        kid: &str,
        seg: i64,
        path: &str,
        off: i64,
        items: &[Value],
        clipped: i64,
        whole: bool,
    ) -> Result<()> {
        self.tx(|c| {
            if let Some((kind, conv)) = of
                && one(c, "SELECT n FROM segs WHERE kept = ? AND n = ? AND kind = ? AND conv = ?", params![kid, seg, kind, conv])?.is_none()
            {
                return Ok(());
            }
            if whole {
                c.execute("DELETE FROM said WHERE kept = ? AND seg = ?", params![kid, seg])?;
                if self.fts {
                    c.execute("DELETE FROM words WHERE kept = ? AND seg = ?", params![kid, seg])?;
                }
            }
            let mut n = int(at(&one(c, "SELECT MAX(n) m FROM said WHERE kept = ? AND seg = ?", params![kid, seg])?.unwrap_or_default(), "m"));
            for it in items {
                let text = text(get(it, "text"));
                if !worth(it) {
                    continue;
                }
                n += 1;
                let pics = if truthy(get(it, "pics")) { dumps(get(it, "pics"), true) } else { String::new() };
                c.execute(
                    "INSERT INTO said (kept, seg, n, who, text, at, pics, made) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    params![kid, seg, n, Arg(&or(get(it, "who"), "")), text, Arg(get(it, "at")), pics, made_of(it)],
                )?;
                if self.fts && !strip(&text).is_empty() && matches!(get(it, "who").as_str(), Some("user" | "assistant")) {
                    c.execute("INSERT INTO words (text, kept, seg, n) VALUES (?, ?, ?, ?)", params![text, kid, seg, n])?;
                }
            }
            // (a file first met, or read whole, is of this reading; one only read further stays of the reading that began it)
            c.execute(
                &format!(
                    "INSERT INTO reads (path, off, kept, seg, clipped, v) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (path) DO UPDATE SET off = excluded.off, kept = excluded.kept, seg = excluded.seg{}",
                    if whole { ", clipped = excluded.clipped, v = excluded.v" } else { "" }
                ),
                params![path, off, kid, seg, clipped, SAID_V],
            )?;
            Ok(())
        })
    }

    /// How many items the record has of one of a session's conversations.
    pub fn said_in(&self, kid: &str, seg: i64) -> Result<i64> {
        self.read(|c| {
            Ok(int(at(
                &one(
                    c,
                    "SELECT COUNT(*) n FROM said WHERE kept = ? AND seg = ?",
                    params![kid, seg],
                )?
                .unwrap_or_default(),
                "n",
            )))
        })
    }

    /// How much of a session is in the record, and which of its conversations' files were first read from the middle
    /// (so there is more of them in the file than here; 2 in reads.clipped: read as far back as can be): (items, paths).
    pub fn said_n(&self, kid: &str) -> Result<(i64, Vec<String>)> {
        self.read(|c| {
            Ok((
                int(at(
                    &one(c, "SELECT COUNT(*) n FROM said WHERE kept = ?", [kid])?
                        .unwrap_or_default(),
                    "n",
                )),
                dicts(
                    c,
                    "SELECT path FROM reads WHERE kept = ? AND clipped = 1",
                    [kid],
                )?
                .iter()
                .map(|r| text(at(r, "path")))
                .collect(),
            ))
        })
    }

    /// The copies an older reading made: [{path, kept, seg, off, clipped, v}], to be made again.
    pub fn stale(&self) -> Result<Vec<Row>> {
        self.read(|c| dicts(c, "SELECT * FROM reads WHERE v < ?", [SAID_V]))
    }

    /// A file that cannot be read again (gone, or not a session's any more) keeps the copy it has: it counts as of
    /// this reading and as read as far back as it can be, so it is not tried each time.
    pub fn reread(&self, path: &str) -> Result<()> {
        self.tx(|c| {
            c.execute(
                "UPDATE reads SET v = ?, clipped = CASE WHEN clipped = 1 THEN 2 ELSE clipped END WHERE path = ?",
                params![SAID_V, path],
            )?;
            Ok(())
        })
    }

    /// The last of what was said in a session, across its conversations, oldest first: [{who, text, at, seg, kind}];
    /// with TALK, only the person's and the agent's words. One that pictures came with also says which it is in its
    /// conversation (n) and its pics as a page needs them: [{h, t, w, ht}] (where they lie stays here: pic).
    pub fn said(&self, kid: &str, limit: i64, talk: bool) -> Result<Vec<Row>> {
        self.said_window(kid, limit, talk, None, false)
    }

    /// Also return the sequence number of messages without pictures for stable pagination.
    pub fn said_before(
        &self,
        kid: &str,
        limit: i64,
        before: Option<(i64, i64)>,
    ) -> Result<Vec<Row>> {
        self.said_window(kid, limit, false, before, true)
    }

    fn said_window(
        &self,
        kid: &str,
        limit: i64,
        talk: bool,
        before: Option<(i64, i64)>,
        numbered: bool,
    ) -> Result<Vec<Row>> {
        let (seg, n) = before.unwrap_or((i64::MAX, i64::MAX));
        let (kinds, rows) = self.read(|c| {
            let kinds: HashMap<i64, Value> =
                dicts(c, "SELECT n, kind FROM segs WHERE kept = ?", [kid])?
                    .into_iter()
                    .map(|r| (int(at(&r, "n")), at(&r, "kind").clone()))
                    .collect();
            let rows = dicts(
                c,
                &format!(
                    "SELECT * FROM said WHERE kept = ? AND (seg,n) < (?,?) {} ORDER BY seg DESC, n DESC LIMIT ?",
                    if talk { "AND who != 'tool'" } else { "" }
                ),
                params![kid, seg, n, limit],
            )?;
            Ok((kinds, rows))
        })?;
        Ok(rows
            .into_iter()
            .rev()
            .map(|r| {
                let mut o = Map::new();
                for f in ["who", "text", "at", "seg"] {
                    o.insert(f.into(), at(&r, f).clone());
                }
                o.insert(
                    "kind".into(),
                    kinds
                        .get(&int(at(&r, "seg")))
                        .cloned()
                        .unwrap_or_else(|| "".into()),
                );
                if numbered || truthy(at(&r, "pics")) {
                    o.insert("n".into(), at(&r, "n").clone());
                }
                if truthy(at(&r, "pics")) {
                    let pics = pics_in(&text(at(&r, "pics")))
                        .iter()
                        .map(|p| {
                            Value::Object(
                                ["h", "t", "w", "ht"]
                                    .iter()
                                    .map(|f| (f.to_string(), get(p, f).clone()))
                                    .collect(),
                            )
                        })
                        .collect();
                    o.insert("pics".into(), Value::Array(pics));
                }
                o
            })
            .collect())
    }

    /// Visit messages up to the last saved turn at the start. Finish each SQL
    /// statement before file I/O so a slow export does not block other writers.
    /// The caller serializes rebuilds that could renumber this session.
    pub fn each_turn(
        &self,
        kid: &str,
        mut visit: impl FnMut(&Row, usize) -> Result<()>,
    ) -> Result<()> {
        self.read(|c| {
            let Some(end) = one(
                c,
                "SELECT seg,n FROM said WHERE kept=? ORDER BY seg DESC,n DESC LIMIT 1",
                [kid],
            )?
            else {
                return Ok(());
            };
            let last = (int(at(&end, "seg")), int(at(&end, "n")));
            let mut after = (i64::MIN, i64::MIN);
            loop {
                let batch = dicts(
                    c,
                    "SELECT s.seg,s.n,s.who,s.text,s.at,s.pics,COALESCE(g.kind,'') AS kind
                    FROM said s LEFT JOIN segs g ON g.kept=s.kept AND g.n=s.seg
                    WHERE s.kept=? AND (s.seg,s.n) > (?,?) AND (s.seg,s.n) <= (?,?)
                    AND s.who != 'tool' ORDER BY s.seg,s.n LIMIT 128",
                    params![kid, after.0, after.1, last.0, last.1],
                )?;
                let Some(row) = batch.last() else { break };
                after = (int(at(row, "seg")), int(at(row, "n")));
                for item in &batch {
                    visit(item, pics_in(&text(at(item, "pics"))).len())?;
                }
                if batch.len() < 128 || after == last {
                    break;
                }
            }
            Ok(())
        })
    }

    pub fn clipped_paths(&self, kid: &str, include_unavailable: bool) -> Result<Vec<String>> {
        self.read(|c| {
            Ok(dicts(
                c,
                "SELECT path FROM reads WHERE kept=? AND clipped BETWEEN 1 AND ?",
                params![kid, if include_unavailable { 2 } else { 1 }],
            )?
            .iter()
            .map(|r| text(at(r, "path")))
            .collect())
        })
    }

    /// One thing said, by where it is: item N of a session's conversation SEG, {who, text, at, nth}; nth: how many before
    /// it in that conversation are the same in all three.
    pub fn said_one(&self, kid: &str, seg: i64, n: i64) -> Result<Option<Row>> {
        self.read(|c| {
            one(
                c,
                "SELECT who, text, at, (SELECT count(*) FROM said b WHERE b.kept = a.kept AND b.seg = a.seg AND b.n < a.n \
                 AND b.at IS a.at AND b.who = a.who AND b.text = a.text) AS nth FROM said a WHERE kept = ? AND seg = ? AND n = ?",
                params![kid, seg, n],
            )
        })
    }

    /// One picture as the record keeps it ({p, o, l, h, t, w, ht, k}): the I-th of item N of a session's conversation SEG.
    pub fn pic(&self, kid: &str, seg: i64, n: i64, i: i64) -> Result<Option<Value>> {
        let r = self.read(|c| {
            one(
                c,
                "SELECT pics FROM said WHERE kept = ? AND seg = ? AND n = ?",
                params![kid, seg, n],
            )
        })?;
        let pics = r.map_or_else(Vec::new, |r| pics_in(&text(at(&r, "pics"))));
        Ok(usize::try_from(i).ok().and_then(|i| pics.get(i).cloned()))
    }

    /// Where the pictures kept for a session are; None for an id no folder is named by.
    pub fn pic_dir(&self, kid: &str) -> Option<PathBuf> {
        PIC_KID.is_match(kid).then(|| {
            self.path
                .parent()
                .unwrap_or(Path::new(""))
                .join("pics")
                .join(kid)
        })
    }

    /// A picture the person sent, kept with the record under NAME (<digest>.<type>): True once it is there.
    pub fn pic_keep(&self, kid: &str, name: &str, data: &[u8]) -> Result<bool> {
        let Some(d) = self.pic_dir(kid) else {
            return Ok(false);
        };
        if !PIC_NAME.is_match(name) {
            return Ok(false);
        }
        let f = d.join(name);
        if !f.exists() {
            makedirs(&d, 0o700)?;
            // SAFETY: pthread_self only names the calling thread (Python's threading.get_ident()).
            let ident = unsafe { libc::pthread_self() } as usize;
            let mut tmp = OsString::from(f.as_os_str());
            tmp.push(format!(".{}.{ident}.tmp", std::process::id()));
            std::fs::write(&tmp, data)?;
            std::fs::rename(&tmp, &f)?;
        }
        Ok(true)
    }

    pub fn pic_kept(&self, kid: &str, name: &str) -> Option<PathBuf> {
        let d = self.pic_dir(kid)?;
        let f = PIC_NAME.is_match(name).then(|| d.join(name))?;
        f.is_file().then_some(f)
    }

    /// Where something was said: [{kept, seg, n, who, text, at, pics}], the latest first. Three characters or more go by
    /// the index; fewer, or with no index, by a plain look through.
    pub fn find(&self, q: &str, limit: i64) -> Result<Vec<Row>> {
        let q = strip(q);
        if q.is_empty() {
            return Ok(vec![]);
        }
        self.read(|c| {
            if self.fts && py_len(q) >= 3 {
                let sql = "SELECT s.kept, s.seg, s.n, s.who, s.text, s.at, s.pics FROM words w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE words MATCH ? ORDER BY s.at DESC LIMIT ?";
                dicts(c, sql, params![format!("\"{}\"", q.replace('"', "\"\"")), limit])
            } else {
                let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
                dicts(
                    c,
                    "SELECT kept, seg, n, who, text, at, pics FROM said WHERE who IN ('user', 'assistant') AND text LIKE ? ESCAPE '\\' ORDER BY at DESC LIMIT ?",
                    params![like, limit],
                )
            }
        })
    }

    // ---------- what is set to be done again and again: each time, a new session ----------

    /// Everything set to run by the clock, each with its latest runs (the sessions it started), the newest first.
    pub fn plans(&self) -> Result<Vec<Row>> {
        self.read(|c| {
            let mut out = dicts(c, "SELECT * FROM plans ORDER BY made", [])?;
            for p in &mut out {
                let runs = dicts(
                    c,
                    "SELECT kept, at FROM plan_runs WHERE plan = ? ORDER BY at DESC LIMIT 8",
                    [Arg(at(p, "id"))],
                )?;
                p.insert("runs".into(), objects(runs));
            }
            Ok(out)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn plan_add(
        &self,
        title: &str,
        prompt: &str,
        kind: &str,
        folder: &str,
        every: &str,
        space: Option<&str>,
        now: Option<f64>,
    ) -> Result<String> {
        let now = or_now(now);
        if line(title, 80).is_empty() || strip(prompt).is_empty() {
            return Err(no(["plan"]));
        }
        if !AGENTS.contains(&kind) || next_at(every, now).is_none() {
            return Err(no(["every"]));
        }
        let pid = new_id("p-")?;
        self.tx(|c| {
            c.execute(
                "INSERT INTO plans (id, title, prompt, kind, folder, space, every, made, next) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    pid,
                    line(title, 80),
                    py_slice(strip(prompt), 0, 8000),
                    kind,
                    norm(folder),
                    space.filter(|s| !s.is_empty()),
                    strip(every),
                    now,
                    next_at(every, now)
                ],
            )?;
            Ok(())
        })?;
        Ok(pid)
    }

    /// Switched on or off: switched on, its next time counts from now.
    pub fn plan_set(&self, pid: &str, live: Option<bool>, now: Option<f64>) -> Result<()> {
        let now = or_now(now);
        self.tx(|c| {
            let Some(p) = one(c, "SELECT * FROM plans WHERE id = ?", [pid])? else {
                return Err(no(["plan"]));
            };
            if let Some(live) = live {
                c.execute(
                    "UPDATE plans SET live = ?, next = ? WHERE id = ?",
                    params![
                        i64::from(live),
                        if live {
                            next_at(&text(at(&p, "every")), now)
                        } else {
                            None
                        },
                        pid
                    ],
                )?;
            }
            Ok(())
        })
    }

    pub fn plan_drop(&self, pid: &str) -> Result<()> {
        self.tx(|c| {
            c.execute("DELETE FROM plans WHERE id = ?", [pid])?;
            c.execute("DELETE FROM plan_runs WHERE plan = ?", [pid])?;
            Ok(())
        })
    }

    /// Advance exactly the occurrence read by the scheduler before calling the external
    /// launcher. Disabled, removed, rescheduled or already claimed occurrences cannot run.
    pub fn plan_claim(&self, pid: &str, expected: f64, every: &str, now: f64) -> Result<bool> {
        let Some(next) = next_at(every, now) else {
            return Ok(false);
        };
        self.tx(|c| Ok(c.execute(
            "UPDATE plans SET next = ? WHERE id = ? AND live = 1 AND next = ? AND every = ? AND next <= ?",
            params![next, pid, expected, every, now],
        )? == 1))
    }

    /// A run noted (its session, when there is one); the next time set from now when it ran because it was due.
    pub fn plan_ran(
        &self,
        pid: &str,
        kid: Option<&str>,
        now: Option<f64>,
        due: bool,
    ) -> Result<()> {
        let now = or_now(now);
        self.tx(|c| {
            let Some(p) = one(c, "SELECT * FROM plans WHERE id = ?", [pid])? else {
                return Ok(());
            };
            if let Some(kid) = kid.filter(|k| !k.is_empty()) {
                c.execute("INSERT INTO plan_runs (plan, kept, at) VALUES (?, ?, ?)", params![pid, kid, now])?;
                c.execute(
                    "DELETE FROM plan_runs WHERE plan = ? AND rowid NOT IN (SELECT rowid FROM plan_runs WHERE plan = ? ORDER BY at DESC LIMIT 40)",
                    params![pid, pid],
                )?;
            }
            let next = if due && truthy(at(&p, "live")) {
                next_at(&text(at(&p, "every")), now).map_or(Value::Null, Value::from)
            } else {
                at(&p, "next").clone()
            };
            c.execute("UPDATE plans SET last = ?, next = ? WHERE id = ?", params![now, Arg(&next), pid])?;
            Ok(())
        })
    }

    // ---------- looking back: the reports of days, weeks, months and years (review.py), and what they are read from ----------

    /// The quarters of an hour anything was said in, by the person or an agent, each by when it begins.
    pub fn said_quarters(&self) -> Result<Vec<i64>> {
        self.read(|c| {
            let mut st = c.prepare("SELECT DISTINCT CAST(at / 900 AS INTEGER) FROM said WHERE who != 'tool' AND at > 0")?;
            let got = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(got.into_iter().map(|q| q * 900).collect())
        })
    }

    /// What the person and the agents said from SINCE up to UNTIL, each session's in its order: [{kept, who, text, at}].
    pub fn said_between(&self, since: f64, until: f64) -> Result<Vec<Row>> {
        self.read(|c| {
            dicts(
                c,
                "SELECT kept, who, text, at FROM said WHERE at >= ? AND at < ? AND who != 'tool' AND text != '' ORDER BY kept, seg, n",
                params![since, until],
            )
        })
    }

    /// How much was said from SINCE up to UNTIL, by session: {kept: {asks, says, steps}}.
    pub fn said_tally(&self, since: f64, until: f64) -> Result<Map<String, Value>> {
        self.read(|c| {
            Ok(dicts(
                c,
                "SELECT kept, SUM(who = 'user') a, SUM(who = 'assistant') s, SUM(who = 'tool') t FROM said WHERE at >= ? AND at < ? GROUP BY kept",
                params![since, until],
            )?
            .iter()
            .map(|r| {
                let n = |f| or(at(r, f), 0);
                (text(at(r, "kept")), json!({"asks": n("a"), "says": n("s"), "steps": n("t")}))
            })
            .collect())
        })
    }

    /// When the last word of a span was said (None for a span without any).
    pub fn said_last(&self, since: f64, until: f64) -> Result<Option<f64>> {
        self.read(|c| {
            let r = one(
                c,
                "SELECT MAX(at) m FROM said WHERE at >= ? AND at < ? AND who != 'tool'",
                params![since, until],
            )?
            .unwrap_or_default();
            Ok(crate::py::num(at(&r, "m")))
        })
    }

    pub fn review(&self, span: &str, key: &str) -> Result<Option<Row>> {
        self.read(|c| {
            one(
                c,
                "SELECT * FROM reviews WHERE span = ? AND key = ?",
                params![span, key],
            )
        })
    }

    /// Every report there is, without what it says: [{span, key, made, whole, head, looked}].
    pub fn reviews(&self) -> Result<Vec<Row>> {
        self.read(|c| {
            dicts(
                c,
                "SELECT span, key, made, whole, head, looked FROM reviews",
                [],
            )
        })
    }

    /// A report written, or more of one (its look outside): the fields given, the rest as they were.
    ///
    /// F holds the fields given, as the Python's keyword arguments; those not among made, whole, basis, head, body,
    /// look, looked are passed over.
    pub fn review_put(&self, span: &str, key: &str, f: &Value) -> Result<Row> {
        let f: Vec<(&String, &Value)> = f
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| {
                        ["made", "whole", "basis", "head", "body", "look", "looked"]
                            .contains(&k.as_str())
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.tx(|c| {
            let made = f.iter().find(|(k, _)| *k == "made").map_or(Value::Null, |(_, v)| (*v).clone());
            c.execute(
                "INSERT OR IGNORE INTO reviews (span, key, made) VALUES (?, ?, ?)",
                params![span, key, Arg(&or(&made, time()))],
            )?;
            if !f.is_empty() {
                let sets = f.iter().map(|(k, _)| format!("{k} = ?")).collect::<Vec<_>>().join(", ");
                let mut vals: Vec<Value> = f.iter().map(|(_, v)| (*v).clone()).collect();
                vals.push(span.into());
                vals.push(key.into());
                c.execute(&format!("UPDATE reviews SET {sets} WHERE span = ? AND key = ?"), params_from_iter(vals.iter().map(Arg)))?;
            }
            let r = one(c, "SELECT span, key, made, whole, head, looked FROM reviews WHERE span = ? AND key = ?", params![span, key])?;
            Ok(r.unwrap_or_default())
        })
    }

    /// The sessions the clock started since SINCE.
    pub fn plan_kept(&self, since: f64) -> Result<HashSet<String>> {
        self.read(|c| {
            Ok(
                dicts(c, "SELECT kept FROM plan_runs WHERE at > ?", [since])?
                    .iter()
                    .map(|r| text(at(r, "kept")))
                    .collect(),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_with_the_digits_python_reads() {
        // (Python's \d and int() take other scripts' digits too, where the pattern lets one in)
        let mon = mktime(2026, 11, 16, 8, 0, 0).unwrap();
        assert_eq!(
            next_at("daily \u{669}:3\u{660}", mon),
            next_at("daily 9:30", mon)
        );
        assert_eq!(
            next_at("daily 1\u{ff19}:00", mon),
            next_at("daily 19:00", mon)
        );
        assert_eq!(
            next_at(" weekdays 09:30\u{1c}", mon),
            next_at("weekdays 09:30", mon)
        );
        assert_eq!(next_at("hours \u{666}", mon), None);
        assert!(next_at("daily 19:00", mon).is_some());
    }

    #[test]
    fn a_conversation_of_a_session_no_longer_in_the_record_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let b = Book::new(Some(&dir.path().join("s.db"))).unwrap();
        let row = json!({"id": "claude:c1", "kind": "claude", "session": "c1", "name": "w", "state": "idle", "at": 100,
                         "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "pid": 500, "pid_at": 70});
        let kid = b
            .bind(std::slice::from_ref(&row), Some(200.0), 0.0, None)
            .unwrap()["claude:c1"]
            .clone();
        b.tx(|c| Ok(c.execute("DELETE FROM kept WHERE id = ?", [&kid])?))
            .unwrap();
        assert!(
            b.bind(std::slice::from_ref(&row), Some(210.0), 0.0, None)
                .unwrap()
                .is_empty()
        );
        assert!(b.bind(&[], Some(300.0), 250.0, None).unwrap().is_empty());
        let why = b
            .read(|c| crate::py::one(c, "SELECT why FROM terms WHERE kept = ?", [&kid]))
            .unwrap()
            .unwrap();
        assert_eq!(why["why"], "restart"); // (its terminal is still closed when the machine has restarted)
    }

    #[test]
    fn a_line_is_one_line_cut_by_characters() {
        assert_eq!(line("  a\tb\n\u{3000}c\u{7}\u{85}d  ", 120), "a b cd"); // (as Python: 0x85 is taken out with the other control characters)
        assert_eq!(line("把会话改成连续的", 3), "把会话");
        assert_eq!(line("", 5), "");
    }
}
