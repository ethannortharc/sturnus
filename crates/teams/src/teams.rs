//! Sturnus — a team on a matter: one goal, a head count, and the agents that do it between them.
//!
//! What Quelea does with processes of its own is done here with the deck's own sessions, so that every agent of a team
//! is a session the person can read, answer and take over like any other. A job goes the way a workflow file says
//! (teams/workflows/*.json), and each of its steps is done as a skill file says (teams/skills/*.md): both are text the
//! person can change, and what they keep beside their config (…/sturnus/teams/) comes before what is shipped.
//!
//! The way of the standard workflow:
//!
//! ```text
//!   plan     one session reads the repository and writes PLAN.json: the pieces, and which piece needs which
//!   work     as many sessions as the head count, each on one piece whose needs are merged, in a worktree and on a
//!            branch of its own made from the team's branch
//!   check    when a piece's session has said its turn is over, the commit it stands on is merged into the team's branch
//!            without a commit, the check command is run on the merged tree, and that tree — the one the check saw,
//!            and only if the check left it as it was — is committed. What does not pass (no commit, a conflict, a
//!            failing check) goes back to its session with the reason, so many times
//!   accept   when every piece is merged, one session tries the result against the goal and writes ACCEPT.json; what
//!            it finds missing becomes new pieces, for one more round
//!   done     the commit the team's branch was brought to stands, every merge on it checked. Bringing it into the
//!            branch the job began from is the person's, and only ever moves that branch forward.
//! ```
//!
//! What an agent writes is not believed further than it can be checked. A plan is taken only as ids, titles and briefs.
//! The team's branch is moved by this module alone, from the commit it last put there to the next (anything else that
//! moved it ends the job), and no session works on it: the planner and the one that accepts have worktrees of their own.
//! A folder is used as a worktree only when it is one this job made: its own top, of this repository, on the branch made
//! for it. One that merely stands at the expected path is never taken over, written in, or removed.
//!
//! Nothing here talks to a model. The deck hands in how a session is started, told something, and how it stands; this
//! module keeps the job (tables jobs, pieces, job_log beside the sessions) and moves it on at each tick.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use regex::Regex;
use rusqlite::{Connection, params};
use serde_json::{Map, Value};
use sturnus_base::{now as time, py_len, py_slice};
use sturnus_store::{Book, Row, dicts, one};

use crate::py::{
    Arg, at, described, dumps, int, int_or, int_str, makedirs, none_subscript, num, num0, os_error,
    py_str, raised, read_text, realpath, repr_str, split, strip, tail, text, truthy,
};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS jobs (id TEXT PRIMARY KEY, matter TEXT NOT NULL DEFAULT '', repo TEXT NOT NULL, goal TEXT NOT NULL, n INTEGER NOT NULL, kind TEXT NOT NULL,
    check_ TEXT NOT NULL, workflow TEXT NOT NULL, state TEXT NOT NULL, base TEXT NOT NULL DEFAULT '', onto TEXT NOT NULL DEFAULT '', tip TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '',
    made REAL NOT NULL, at REAL NOT NULL, note TEXT NOT NULL DEFAULT '', lead TEXT NOT NULL DEFAULT '', lead_at REAL, round INTEGER NOT NULL DEFAULT 0, asked INTEGER NOT NULL DEFAULT 0,
    merged TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS pieces (job TEXT NOT NULL, id TEXT NOT NULL, title TEXT NOT NULL, brief TEXT NOT NULL, deps TEXT NOT NULL DEFAULT '[]', state TEXT NOT NULL DEFAULT 'todo',
    by TEXT NOT NULL DEFAULT '', wt TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '', head TEXT NOT NULL DEFAULT '', tries INTEGER NOT NULL DEFAULT 0, note TEXT NOT NULL DEFAULT '', at REAL,
    round INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (job, id));
CREATE TABLE IF NOT EXISTS job_log (job TEXT NOT NULL, at REAL NOT NULL, what TEXT NOT NULL, text TEXT NOT NULL DEFAULT '');
";
// job: planning -> working -> accepting -> done | failed | stopped.  piece: todo -> doing -> checking -> (merging ->) merged | failed
// jobs.onto: the branch the job began from (the only one its work is ever brought into); jobs.tip: the commit this
// module last brought the team's branch to. pieces.head: the commit of a piece that is being checked.
pub const LIVE: [&str; 3] = ["planning", "working", "accepting"];
/// Beside the Python's tables (new in 0.45.2): what a job was given for its workflow's inputs when it was made, by
/// name; and what the job keeps of its workflow from then on (`flows::said`, as JSON: all its file said and the text
/// of each step's skill). A job the Python made has neither.
///
/// And (new in 0.49): the session that started a job, by the name it gave, when a session did (`amail team start`); a
/// job the person started has no row. Written with the job, in the same transaction. And the teams sessions asked for
/// with a workflow no session starts: each drafted for the person (`job_drafts`: `open` until the person starts it,
/// `started`, with the team, or drops it, `dropped`; or another draft for the matter takes its place, `replaced`).
/// Its layer (`from_`): a project's own, the person's own or what the program ships; and why no session starts it
/// (`why_`, words apart: `project`, `unseen` (not what the person let sessions use), `check` (a check unseen)), and the
/// sum of what it was drafted with (`sum_`, `flows::sum`). And what the person let sessions use (`flows_seen`: the
/// sum of a workflow's file and its skills' texts): what they started a team with from a session's draft that said
/// why it was one (`unseen`), as it was drafted, to the letter. Their own start on the form lets nothing: a card
/// there does not show its skills, nor where each is read from. A session starts a team with what is not all the
/// program's own only as one of these.
pub const SCHEMA_MORE: &str = "
CREATE TABLE IF NOT EXISTS job_inputs (job TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (job, name));
CREATE TABLE IF NOT EXISTS job_flow (job TEXT PRIMARY KEY, said TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS job_by (job TEXT PRIMARY KEY, who TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS job_drafts (id TEXT PRIMARY KEY, matter TEXT NOT NULL, who TEXT NOT NULL, at REAL NOT NULL, workflow TEXT NOT NULL,
    goal TEXT NOT NULL, n INTEGER NOT NULL, check_ TEXT NOT NULL, inputs TEXT NOT NULL DEFAULT '{}', state TEXT NOT NULL DEFAULT 'open',
    team TEXT NOT NULL DEFAULT '', done REAL, from_ TEXT NOT NULL DEFAULT 'project', why_ TEXT NOT NULL DEFAULT '',
    sum_ TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS flows_seen (sum TEXT PRIMARY KEY, at REAL NOT NULL);
";
/// The folder of the program: the workflows and skills it ships are in `teams/` beside it. (The Python's is the folder
/// of teams.py; here, that of the running program, made real. A `Teams` can be given another: `with_here`.)
pub static HERE: LazyLock<String> = LazyLock::new(|| {
    std::env::current_exe()
        .ok()
        .map(|p| dirname(&realpath(&p.to_string_lossy())))
        .unwrap_or_default()
});
pub const CHECK_SECONDS: u64 = 1800;
/// (seconds a session must have been at rest since it said its turn was over: a stop that is taken back comes sooner)
pub const SETTLE: u64 = 8;
/// (how long a step may be without its session before it has failed to start)
pub const START_SECONDS: f64 = 180.0;
/// (how long a session may sit at rest, told something and saying nothing, before it is taken for gone)
pub const IDLE_SECONDS: f64 = 900.0;
/// (how many times in a row merging and checking may fail in a job's own thread before the job has failed)
pub const VERIFY_TRIES: u32 = 3;
pub const GOAL_MAX: usize = 8000;
pub const CHECK_MAX: usize = 1000;
pub static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\Ap\d{1,3}\z").unwrap());
pub static SHA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9a-f]{40,64}\z").unwrap());
/// (the branches of a job, and so the folders of its worktrees: nothing else is ever made, written in or removed)
pub static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\Ateam-[0-9a-f]{8}(?:-(?:p\d{1,4}|plan|accept\d{1,2}))?\z").unwrap()
});
pub const WHO: [&str; 4] = [
    "-c",
    "user.name=Sturnus",
    "-c",
    "user.email=sturnus@localhost",
];
pub static CTRL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x00-\x08\x0b-\x1f\x7f]").unwrap());
static BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{(\w+)\}\}").unwrap());
// (a Makefile's targets: `^([A-Za-z][\w-]*)\s*:(?!=)`, the look-ahead done by hand; Python's \s takes 0x1c-0x1f too)
static TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^([A-Za-z][\w-]*)[\s\x1c-\x1f]*:").unwrap());

/// (the line of a job's log that says what was brought into one of its worktrees: kept in both languages)
pub const CARRIED: &str = "ignored files brought over";

/// What a line of a job's log X says in both languages, (Chinese, English), when it is kept so (the files brought into
/// a worktree, `_carry`); None for every other line, kept in English as it always was.
pub fn two_tongues(x: &Value) -> Option<(String, String)> {
    if x.get("what")?.as_str()? != CARRIED {
        return None;
    }
    let v: Value = serde_json::from_str(x.get("text")?.as_str()?).ok()?;
    Some((
        v.get("zh")?.as_str()?.to_string(),
        v.get("en")?.as_str()?.to_string(),
    ))
}

/// `clip(s, n)`: control characters and runs of white space made single spaces, and no more than N characters, the last
/// of them `…` when something was cut.
pub fn clip(s: &str, n: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if (c as u32) < 0x20 || c == '\x7f' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let s = split(&s).join(" ");
    if py_len(&s) <= n {
        s
    } else {
        format!("{}…", py_slice(&s, 0, n.saturating_sub(1)))
    }
}

/// `clip(v, n)` of any value (`str(v or '')`).
pub fn clip_v(v: &Value, n: usize) -> String {
    clip(&text(v), n)
}

/// `os.path.join(a, b)`.
fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

/// `os.path.dirname(p)`.
fn dirname(p: &str) -> String {
    let i = p.rfind('/').map_or(0, |i| i + 1);
    let head = &p[..i];
    if !head.is_empty() && head.chars().any(|c| c != '/') {
        head.trim_end_matches('/').to_string()
    } else {
        head.to_string()
    }
}

/// `os.path.lexists(p)`.
fn lexists(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// `os.path.islink(p)`.
fn islink(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// `os.path.isdir(p)`.
fn isdir(p: &str) -> bool {
    std::path::Path::new(p).is_dir()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The exit code as Python's `returncode` has it: a process ended by a signal is minus that signal.
fn code_of(st: ExitStatus) -> i32 {
    st.code().unwrap_or_else(|| -st.signal().unwrap_or(0))
}

/// What a process wrote to its pipes (each read in a thread of its own, to the end), and how it ended: None when that
/// did not all come about by the deadline (the process is then still the caller's to end). As Python's
/// `communicate(timeout=…)`: the pipes are read to their end, then the process is waited for.
fn drain(
    child: &mut Child,
    pipes: Vec<Box<dyn Read + Send>>,
    deadline: Instant,
) -> Option<(ExitStatus, Vec<Vec<u8>>)> {
    let (tx, rx) = mpsc::channel();
    let readers: Vec<JoinHandle<Vec<u8>>> = pipes
        .into_iter()
        .map(|mut r| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut b = Vec::new();
                let _ = r.read_to_end(&mut b);
                let _ = tx.send(());
                b
            })
        })
        .collect();
    drop(tx);
    for _ in 0..readers.len() {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?;
    }
    let outs = readers
        .into_iter()
        .map(|h| h.join().unwrap_or_default())
        .collect();
    let mut nap = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Some((st, outs)),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(nap);
                nap = (nap * 2).min(Duration::from_millis(50));
            }
            _ => return None,
        }
    }
}

/// `git(cwd, *args)`: (exit code, what it printed) of git in a folder.
pub fn git(cwd: &str, args: &[&str]) -> (i32, String) {
    git_timeout(cwd, args, 60)
}

/// `git(cwd, *args, timeout=…)`.
pub fn git_timeout(cwd: &str, args: &[&str], timeout: u64) -> (i32, String) {
    let mut argv = vec!["git", "-C", cwd];
    argv.extend_from_slice(args);
    if argv.iter().any(|a| a.contains('\0')) {
        return (1, "embedded null byte".into());
    }
    let mut cmd = Command::new("git");
    cmd.args(&argv[1..])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (1, os_error(&e, Some("git"))),
    };
    drop(cmd);
    let mut pipes: Vec<Box<dyn Read + Send>> = Vec::new();
    if let Some(o) = child.stdout.take() {
        pipes.push(Box::new(o));
    }
    if let Some(e) = child.stderr.take() {
        pipes.push(Box::new(e));
    }
    let deadline = Instant::now() + Duration::from_secs(timeout);
    match drain(&mut child, pipes, deadline) {
        Some((st, outs)) => {
            let bytes = outs.concat();
            (
                code_of(st),
                strip(&String::from_utf8_lossy(&bytes)).to_string(),
            )
        }
        None => {
            let _ = child.kill();
            let _ = child.wait();
            let cmd = argv.iter().map(|a| repr_str(a)).collect::<Vec<_>>();
            (
                1,
                format!(
                    "Command '[{}]' timed out after {timeout} seconds",
                    cmd.join(", ")
                ),
            )
        }
    }
}

/// The command a repository's own checks are run by, as far as its files tell: what a team's every merge is to pass,
/// offered for the person to change. '' when nothing says. Only names of files and what they declare are read; nothing
/// is run.
pub fn guess_check(repo: &str) -> String {
    let has = |p: &str| std::path::Path::new(&join(repo, p)).exists();
    for (f, cmd) in [
        ("scripts/check.js", "node scripts/check.js"),
        ("scripts/check.mjs", "node scripts/check.mjs"),
        ("scripts/check.py", "python3 scripts/check.py"),
        ("scripts/check.sh", "sh scripts/check.sh"),
        ("scripts/check-all.sh", "sh scripts/check-all.sh"),
        ("check.sh", "sh check.sh"),
    ] {
        if has(f) {
            return cmd.into();
        }
    }
    if let Ok(f) = std::fs::File::open(join(repo, "Makefile")) {
        // (the first 200,000 characters, as read as text: at most four bytes each)
        let mut bytes = Vec::new();
        if f.take(800_008).read_to_end(&mut bytes).is_ok() {
            let text = crate::py::newlines(&String::from_utf8_lossy(&bytes));
            let text = py_slice(&text, 0, 200_000);
            let targets: HashSet<&str> = TARGET
                .captures_iter(text)
                .filter(|m| !text[m.get(0).map_or(0, |m| m.end())..].starts_with('='))
                .filter_map(|m| m.get(1).map(|g| g.as_str()))
                .collect();
            for t in ["check", "test"] {
                if targets.contains(t) {
                    return format!("make {t}");
                }
            }
        }
    }
    if let Ok(bytes) = std::fs::read(join(repo, "package.json"))
        && let Ok(text) = std::str::from_utf8(&bytes)
        && let Ok(v) = crate::py::loads(text)
    {
        // ((json.load(f) or {}).get('scripts'): a file that is JSON but no object stops the Python here; here it says nothing)
        let scripts = match &v {
            Value::Object(o) => o.get("scripts").cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        if let Value::Object(s) = scripts {
            if s.get("check").is_some_and(Value::is_string) {
                return "npm run check".into();
            }
            if let Some(Value::String(t)) = s.get("test")
                && !t.contains("no test specified")
            {
                return "npm test".into();
            }
        }
    }
    if has("Cargo.toml") {
        return "cargo test".into();
    }
    if has("go.mod") {
        return "go test ./...".into();
    }
    if has("Package.swift") {
        return "swift test".into();
    }
    if has("pytest.ini") || has("conftest.py") {
        return "python3 -m pytest -q".into();
    }
    let tests = join(repo, "tests");
    if isdir(&tests)
        && std::fs::read_dir(&tests).is_ok_and(|d| {
            d.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with("test") && n.ends_with(".py"))
            })
        })
    {
        return "python3 -m unittest discover -s tests".into();
    }
    String::new()
}

/// The check command run in a folder: (whether it passed, the end of what it printed). The command is the person's
/// own, written when the job was made: it is run as written, by a shell, as a command of theirs would be; in a
/// group of its own, which is ended as a whole when it takes too long.
pub fn run_check(cwd: &str, command: &str, timeout: u64) -> (bool, String) {
    if cwd.contains('\0') || command.contains('\0') {
        return (false, "embedded null byte".into());
    }
    let (r, w) = match std::io::pipe() {
        Ok(p) => p,
        Err(e) => return (false, os_error(&e, Some(""))),
    };
    let w2 = match w.try_clone() {
        Ok(w2) => w2,
        Err(e) => return (false, os_error(&e, Some(""))),
    };
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(command)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(w)
        .stderr(w2)
        .env("AMAIL_SKIP", "1");
    // SAFETY: setsid is async-signal-safe; the closure touches nothing of the parent's.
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
            return (
                false,
                os_error(&e, Some(if isdir(cwd) { "/bin/sh" } else { cwd })),
            );
        }
    };
    drop(cmd); // (the parent's ends of the pipe closed: what the check writes is read to its end)
    let pid = child.id() as libc::pid_t;
    let killpg = || {
        // SAFETY: a signal to the process group the check was started in.
        unsafe { libc::killpg(pid, libc::SIGKILL) };
    };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    match drain(&mut child, vec![Box::new(r)], deadline) {
        Some((st, outs)) => {
            // (what it left running behind it is ended with it: nothing of one check is at work during the next)
            killpg();
            let out = String::from_utf8_lossy(&outs.concat()).into_owned();
            (st.code() == Some(0), tail(strip(&out), 3000).to_string())
        }
        None => {
            killpg();
            let grace = Instant::now() + Duration::from_secs(5);
            let mut nap = Duration::from_millis(1);
            loop {
                match child.try_wait() {
                    Ok(None) if Instant::now() < grace => {
                        std::thread::sleep(nap);
                        nap = (nap * 2).min(Duration::from_millis(50));
                    }
                    Ok(None) => {
                        std::thread::spawn(move || child.wait()); // (reaped when it ends at last)
                        break;
                    }
                    _ => break,
                }
            }
            (false, format!("no end after {timeout} seconds"))
        }
    }
}

/// START(kind, cwd, prompt, title) -> a session's id or None.
pub type StartFn = dyn Fn(&str, &str, &str, &str) -> Result<Option<String>> + Send + Sync;
/// START told how (kind, cwd, prompt, title, how): for a step whose workflow says how its agent is started
/// (`flows::how`: model, effort, mode, allow, deny). A workflow that says nothing of it goes through START.
pub type StartHowFn =
    dyn Fn(&str, &str, &str, &str, &Map<String, Value>) -> Result<Option<String>> + Send + Sync;
/// SAY(session, text) -> whether it got there.
pub type SayFn = dyn Fn(&str, &str) -> Result<bool> + Send + Sync;
/// STANDING(session) -> ('working' | 'prompt' | 'idle' | 'stopped' | 'gone', when it last said its turn was over, or 0).
pub type StandingFn = dyn Fn(&str) -> Result<(String, f64)> + Send + Sync;
/// STOP(session).
pub type StopFn = dyn Fn(&str) -> Result<()> + Send + Sync;
/// `git(cwd, *args)` -> (exit code, what it printed).
pub type GitFn = dyn Fn(&str, &[&str]) -> (i32, String) + Send + Sync;
/// `check(cwd, command)` -> (whether it passed, what it printed).
pub type CheckFn = dyn Fn(&str, &str) -> Result<(bool, String)> + Send + Sync;

/// A step's blanks and what fills them.
pub type Fill = HashMap<String, String>;

/// A piece as a plan file names it, as it may be taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub id: String,
    pub title: String,
    pub brief: String,
    pub deps: Vec<String>,
}

fn s<'a>(r: &'a Row, k: &str) -> &'a str {
    at(r, k).as_str().unwrap_or("")
}

fn pieces(j: &Row) -> Vec<&Row> {
    at(j, "pieces")
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

/// What the brief of a piece is kept as: no control characters but tab and line ends, no white space around it, 6,000
/// characters at most.
fn brief_of(v: &Value) -> String {
    let b = CTRL.replace_all(&py_str(v), " ").into_owned();
    py_slice(strip(&b), 0, 6000).to_string()
}

/// What `Teams::judge` found a job would be made with: its goal and check as kept, its head count, what it keeps of
/// its workflow (`flows::said`), and what it was given for its inputs.
#[derive(Debug, Clone)]
pub struct Judged {
    pub goal: String,
    pub check: String,
    pub n: i64,
    pub kept: Map<String, Value>,
    pub given: Vec<(String, String)>,
    /// The sum of what was shown to who asks, as it was found to be (`flows::sum` of `kept`); '' when none was said.
    pub shown: String,
}

/// A draft as it is given: its inputs an object, its check as `check`.
fn draft_said(mut r: Row) -> Row {
    let inputs = serde_json::from_str::<Value>(s(&r, "inputs"))
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()));
    r.insert("inputs".into(), inputs);
    let check = at(&r, "check_").clone();
    r.insert("check".into(), check);
    r.remove("check_");
    let from = match s(&r, "from_") {
        "own" => "own",
        "shipped" => "shipped",
        _ => "project",
    };
    r.insert("from".into(), Value::String(from.into()));
    r.remove("from_");
    let why = at(&r, "why_").clone();
    r.insert("why".into(), why);
    r.remove("why_");
    let sum = at(&r, "sum_").clone();
    r.insert("sum".into(), sum);
    r.remove("sum_");
    r
}

/// A job's row with `started_by` only when a session started it: a job the person started reads as it always did.
fn by_said(mut r: Row) -> Row {
    if r.get("started_by").is_none_or(Value::is_null) {
        r.remove("started_by");
    }
    r
}

pub struct Teams {
    pub book: Arc<Book>,
    start: Box<StartFn>,
    start_how: Option<Box<StartHowFn>>,
    say: Box<SayFn>,
    standing: Box<StandingFn>,
    stop_: Box<StopFn>,
    /// Where each job keeps its files (PLAN.json, ACCEPT.json).
    pub home: String,
    /// The person's own folder of workflows and skills, looked in first.
    pub own: String,
    git: Box<GitFn>,
    check: Box<CheckFn>,
    /// The program's folder: what it ships is in `teams/` under it.
    pub here: String,
    /// (job -> the thread that merges and checks for it: one merge at a time for a job)
    busy: Mutex<HashMap<String, JoinHandle<()>>>,
    /// (session -> when it was last seen at work: a turn said to be over and then taken up again is not over)
    worked: Mutex<HashMap<String, f64>>,
    /// (sessions seen up since this deck began: one never seen, a moment after its step began, is still coming)
    alive: Mutex<HashSet<String>>,
    /// (job -> how many times in a row merging and checking for it failed in its own thread: there while that is said
    /// on the job, as its note)
    unverified: Mutex<HashMap<String, u32>>,
    making: Mutex<()>,
    /// SETTLE for this deck's teams (a test does not wait to see that a stop is not taken back).
    pub settle: AtomicU64,
}

impl Teams {
    /// START(kind, cwd, prompt, title) -> a session's id or None; SAY(session, text) -> whether it got there;
    /// STANDING(session) -> ('working' | 'prompt' | 'idle' | 'paused' | 'stopped' | 'gone', when it last said its turn
    /// was over, or 0: 'paused' is a turn ended on a usage limit, which goes on once the limit resets: not over, and no
    /// try is used up while it waits); STOP(session). HOME: where each job keeps its files (PLAN.json, ACCEPT.json).
    /// OWN: the person's own folder of workflows and skills, looked in first. (The Python's `Teams(...)`; `git_` and
    /// `check` are given by `with_git` and `with_check`.)
    pub fn open(
        book: Arc<Book>,
        start: impl Fn(&str, &str, &str, &str) -> Result<Option<String>> + Send + Sync + 'static,
        say: impl Fn(&str, &str) -> Result<bool> + Send + Sync + 'static,
        standing: impl Fn(&str) -> Result<(String, f64)> + Send + Sync + 'static,
        stop: impl Fn(&str) -> Result<()> + Send + Sync + 'static,
        home: &str,
        own: &str,
    ) -> Result<Teams> {
        book.tx(|c| {
            for s in SCHEMA.split(';').chain(SCHEMA_MORE.split(';')) {
                if !strip(s).is_empty() {
                    c.execute(s, [])?;
                }
            }
            Ok(())
        })?;
        Ok(Teams {
            book,
            start: Box::new(start),
            start_how: None,
            say: Box::new(say),
            standing: Box::new(standing),
            stop_: Box::new(stop),
            home: home.into(),
            own: own.into(),
            git: Box::new(git),
            check: Box::new(|cwd: &str, command: &str| Ok(run_check(cwd, command, CHECK_SECONDS))),
            here: HERE.clone(),
            busy: Mutex::new(HashMap::new()),
            worked: Mutex::new(HashMap::new()),
            alive: Mutex::new(HashSet::new()),
            unverified: Mutex::new(HashMap::new()),
            making: Mutex::new(()),
            settle: AtomicU64::new(SETTLE),
        })
    }

    pub fn with_git(
        mut self,
        git: impl Fn(&str, &[&str]) -> (i32, String) + Send + Sync + 'static,
    ) -> Teams {
        self.git = Box::new(git);
        self
    }

    pub fn with_check(
        mut self,
        check: impl Fn(&str, &str) -> Result<(bool, String)> + Send + Sync + 'static,
    ) -> Teams {
        self.check = Box::new(check);
        self
    }

    pub fn with_here(mut self, here: &str) -> Teams {
        self.here = here.into();
        self
    }

    /// How a session is started for a step whose workflow says how (its model, its tools): see `StartHowFn`.
    pub fn with_start_how(
        mut self,
        start: impl Fn(&str, &str, &str, &str, &Map<String, Value>) -> Result<Option<String>>
        + Send
        + Sync
        + 'static,
    ) -> Teams {
        self.start_how = Some(Box::new(start));
        self
    }

    /// The session of a step started: told how where the job's workflow says how and the deck can be told.
    fn start_step(
        &self,
        j: &Row,
        w: &Map<String, Value>,
        step: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
    ) -> Result<Option<String>> {
        let mut how = crate::flows::how(w, step);
        if ["mode", "allow", "deny"]
            .iter()
            .any(|k| how.contains_key(*k))
        {
            // (told how it asks: the job's own folder, where a step writes its result, is its to write in as the
            // folder it works in is. Never from a file: `flows::how` passes on the five words a file may say.)
            how.insert(
                "dirs".into(),
                Value::Array(vec![Value::String(self.dir(s(j, "id")))]),
            );
        }
        if let Some(who) = j.get("started_by").filter(|w| truthy(w)) {
            // (a session's team, not the person's. The engine's word too, never a file's.)
            how.insert("by".into(), who.clone());
        }
        match &self.start_how {
            Some(start) if !how.is_empty() => start(s(j, "kind"), cwd, prompt, title, &how),
            _ => (self.start)(s(j, "kind"), cwd, prompt, title),
        }
    }

    fn git(&self, cwd: &str, args: &[&str]) -> (i32, String) {
        (self.git)(cwd, args)
    }

    // ---------- workflows and skills: files ----------

    pub fn _file(&self, kind: &str, name: &str) -> Option<String> {
        self._file_in(&[self.own.clone(), join(&self.here, "teams")], kind, name)
    }

    /// The files of workflows and skills, in their layers (`flows::Files`): the same for a job's engine and for who
    /// only reads them.
    pub fn files(&self) -> crate::flows::Files {
        crate::flows::Files {
            own: self.own.clone(),
            here: self.here.clone(),
        }
    }

    fn _file_in(&self, bases: &[String], kind: &str, name: &str) -> Option<String> {
        crate::flows::file_in(bases, kind, name)
    }

    /// The workflow NAME as who reads the files of REPO finds it first (`flows::Files::workflow_at`). A job is given
    /// one by `make`, from the layer it is asked for in.
    pub fn workflow_at(&self, repo: &str, name: &str) -> Option<Map<String, Value>> {
        self.files().workflow_at(repo, name)
    }

    /// Every workflow a job on REPO can be given (`flows::Files::workflows_at`).
    pub fn workflows_at(&self, repo: &str) -> Vec<Value> {
        self.files().workflows_at(repo)
    }

    fn skill_file(&self, w: &Map<String, Value>, step: &str) -> Option<String> {
        self.files().skill_file(w, step)
    }

    pub fn workflow(&self, name: &str) -> Option<Map<String, Value>> {
        let p = self._file("workflows", &format!("{name}.json"))?;
        let bytes = std::fs::read(p).ok()?;
        let w: Value = crate::py::loads(std::str::from_utf8(&bytes).ok()?).ok()?; // (as json.load reads it)
        match w {
            Value::Object(w) if w.get("skills").is_some_and(Value::is_object) => Some(w),
            _ => None,
        }
    }

    pub fn workflows(&self) -> Map<String, Value> {
        let mut out = Map::new();
        for base in [join(&self.here, "teams"), self.own.clone()] {
            let d = if base.is_empty() {
                String::new()
            } else {
                join(&base, "workflows")
            };
            let mut names: Vec<String> = if !d.is_empty() && isdir(&d) {
                std::fs::read_dir(&d)
                    .map(|r| {
                        r.flatten()
                            .filter_map(|e| e.file_name().to_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            names.sort();
            for f in names {
                let Some(name) = f.strip_suffix(".json") else {
                    continue;
                };
                if let Some(w) = self.workflow(name) {
                    let about: Map<String, Value> = ["name", "name_en", "about", "about_en"]
                        .iter()
                        .map(|k| (k.to_string(), w.get(*k).cloned().unwrap_or(Value::Null)))
                        .collect();
                    out.insert(name.to_string(), Value::Object(about));
                }
            }
        }
        out
    }

    /// A step's skill with its blanks filled: what the session for that step is told.
    pub fn skill(&self, w: &Map<String, Value>, step: &str, fill: &Fill) -> Result<String> {
        let none = || raised("OSError", format!("no skill file for the step {step}"));
        let mut text = match w.get(crate::flows::TEXTS) {
            // (a job that kept its workflow: the step's words as they were when it was made, and no file)
            Some(kept) => kept
                .get(step)
                .and_then(Value::as_str)
                .ok_or_else(none)?
                .to_string(),
            None => read_text(&self.skill_file(w, step).ok_or_else(none)?)?,
        };
        // (the workflow's rules, told to every session a step starts: where the skill has a place for them, else at
        // its end. `back` is said to a session that was told them when it began.)
        let rules = fill.get("rules").map(String::as_str).unwrap_or("");
        if !rules.is_empty() && step != "back" && !text.contains("{{rules}}") {
            text = format!("{}\n\n{{{{rules}}}}\n", text.trim_end());
        }
        Ok(BLANK
            .replace_all(&text, |m: &regex::Captures<'_>| {
                fill.get(&m[1]).cloned().unwrap_or_else(|| m[0].to_string())
            })
            .into_owned())
    }

    // ---------- the record of a job ----------

    pub fn log(&self, c: &Connection, job: &str, what: &str, text: &str) -> Result<()> {
        c.execute(
            "INSERT INTO job_log (job, at, what, text) VALUES (?, ?, ?, ?)",
            params![job, time(), what, clip(text, 2000)],
        )?;
        c.execute("DELETE FROM job_log WHERE job = ? AND rowid NOT IN (SELECT rowid FROM job_log WHERE job = ? ORDER BY at DESC, rowid DESC LIMIT 400)", params![job, job])?;
        Ok(())
    }

    pub fn job(&self, jid: &str) -> Result<Option<Row>> {
        let got = self.book.read(|c| {
            let Some(j) = one(
                c,
                "SELECT j.*, (SELECT b.who FROM job_by b WHERE b.job = j.id) started_by FROM jobs j WHERE j.id = ?",
                [jid],
            )?
            else {
                return Ok(None);
            };
            let ps = dicts(
                c,
                "SELECT * FROM pieces WHERE job = ? ORDER BY round, CAST(SUBSTR(id, 2) AS INTEGER)",
                [jid],
            )?;
            let log = dicts(
                c,
                "SELECT at, what, text FROM job_log WHERE job = ? ORDER BY at DESC, rowid DESC LIMIT 60",
                [jid],
            )?;
            Ok(Some((j, ps, log)))
        })?;
        let Some((j, mut ps, log)) = got else {
            return Ok(None);
        };
        let mut j = by_said(j);
        for p in &mut ps {
            let deps = match at(p, "deps") {
                v if truthy(v) => py_str(v),
                _ => "[]".into(),
            };
            let deps: Value = serde_json::from_str(&deps)
                .map_err(|e| raised("JSONDecodeError", e.to_string()))?;
            p.insert("deps".into(), deps);
        }
        let check = at(&j, "check_").clone();
        j.insert("check".into(), check);
        j.insert(
            "pieces".into(),
            Value::Array(ps.into_iter().map(Value::Object).collect()),
        );
        j.insert(
            "log".into(),
            Value::Array(log.into_iter().map(Value::Object).collect()),
        );
        j.insert("dir".into(), Value::String(self.dir(jid)));
        Ok(Some(j))
    }

    pub fn jobs(&self, matter: Option<&str>, repo: Option<&str>) -> Result<Vec<Row>> {
        let rows = self.book.read(|c| {
            dicts(
                c,
                "SELECT j.*, (SELECT COUNT(*) FROM pieces p WHERE p.job = j.id) np, (SELECT COUNT(*) FROM pieces p WHERE p.job = j.id AND p.state = ?) nm, (SELECT b.who FROM job_by b WHERE b.job = j.id) started_by FROM jobs j ORDER BY made DESC",
                ["merged"],
            )
        })?;
        Ok(rows
            .into_iter()
            .filter(|r| {
                matter.is_none_or(|m| at(r, "matter") == m)
                    && repo.is_none_or(|p| at(r, "repo") == p)
            })
            .map(by_said)
            .collect())
    }

    /// The session that started the job JID, by the name it gave: None for a job the person started.
    pub fn started_by(&self, jid: &str) -> Result<Option<String>> {
        let rows = self
            .book
            .read(|c| dicts(c, "SELECT who FROM job_by WHERE job = ?", [jid]))?;
        Ok(rows.first().map(|r| s(r, "who").to_string()))
    }

    pub fn dir(&self, jid: &str) -> String {
        join(&self.home, jid)
    }

    /// Every session that works or worked for a job: {session: what for}.
    pub fn sessions(&self, jid: &str) -> Result<Map<String, Value>> {
        let Some(j) = self.job(jid)? else {
            return Ok(Map::new());
        };
        let mut out = Map::new();
        for p in pieces(&j) {
            if truthy(at(p, "by")) {
                out.insert(s(p, "by").into(), at(p, "id").clone());
            }
        }
        if truthy(at(&j, "lead")) {
            let what = if ["planning", "working"].contains(&s(&j, "state")) {
                "plan"
            } else {
                "accept"
            };
            out.insert(s(&j, "lead").into(), what.into());
        }
        Ok(out)
    }

    // ---------- the folders of a job: only ever its own ----------

    pub fn _path(&self, j: &Row, name: &str) -> String {
        join(&join(&join(s(j, "repo"), ".claude"), "worktrees"), name)
    }

    /// Whether a folder is the worktree this job made for a branch: a worktree's own top (not some folder inside
    /// the person's checkout, which git would answer for from above), of this repository, on that branch.
    pub fn _mine(&self, j: &Row, path: &str, branch: &str) -> bool {
        if !NAME.is_match(branch)
            || !branch.starts_with(s(j, "branch"))
            || path.is_empty()
            || islink(path)
            || !isdir(path)
        {
            return false;
        }
        let (c1, top) = self.git(path, &["rev-parse", "--show-toplevel"]);
        let (c2, head) = self.git(path, &["symbolic-ref", "--short", "-q", "HEAD"]);
        let (c3, common) = self.git(
            path,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        );
        c1 == 0
            && c2 == 0
            && c3 == 0
            && realpath(&top) == realpath(path)
            && head == branch
            && realpath(&common) == realpath(&join(s(j, "repo"), ".git"))
    }

    /// A worktree of the job on a branch of the given name (made at a commit when it is new): (its folder, '') or
    /// (None, why not). A folder that is already there and is not that worktree is in the way: it is left alone.
    pub fn _make(&self, j: &Row, branch: &str, at: &str) -> (Option<String>, String) {
        let (path, why, _) = self._make_at(j, branch, at);
        (path, why)
    }

    /// `_make`, and whether the worktree was made just now (false: it was there from before).
    fn _make_at(&self, j: &Row, branch: &str, at: &str) -> (Option<String>, String, bool) {
        let path = self._path(j, branch);
        if lexists(&path) {
            return if self._mine(j, &path, branch) {
                (Some(path), String::new(), false)
            } else {
                let why = format!("{path} is in the way");
                (None, why, false)
            };
        }
        if !NAME.is_match(branch) || !SHA.is_match(at) {
            return (None, "not a name or a commit of the job".into(), false);
        }
        let repo = s(j, "repo");
        let (mut code, mut out) =
            self.git(repo, &["worktree", "add", "-q", "-b", branch, &path, at]);
        if code != 0 {
            // (the branch is there from before: a worktree on it)
            (code, out) = self.git(repo, &["worktree", "add", "-q", &path, branch]);
        }
        if code == 0 && self._mine(j, &path, branch) {
            (Some(path), String::new(), true)
        } else {
            let why = clip(&out, 200);
            (
                None,
                if why.is_empty() {
                    "the worktree could not be made".into()
                } else {
                    why
                },
                false,
            )
        }
    }

    /// Into the job's worktree PATH (on BRANCH), the files of the main checkout that its `.worktreeinclude` names and
    /// git ignores (`sturnus_base::carry`), as into every worktree Sturnus makes; said in the job's log when TELL. A
    /// worktree a session will be started in (SESSION: the pieces', the planner's and the acceptor's) is new until
    /// one is, and the deck runs the person's setup command for the repository in that session's terminal first; the
    /// tree the check runs on is never one (the check is the person's command, and prepares what it needs itself).
    fn _carry(&self, j: &Row, path: &str, branch: &str, tell: bool, session: bool) -> Result<()> {
        let carried = sturnus_base::carry::carry(s(j, "repo"), path);
        if session {
            sturnus_base::carry::made_new(path);
        }
        if let Some(c) = carried.filter(|_| tell) {
            // (in both languages: the page shows the one it is in, as it shows its own words for the other lines;
            // what agents read, `amail team show`, is the English, `two_tongues`)
            let (zh, en) = c.words();
            let line = serde_json::json!({"zh": clip(&format!("{branch}：{zh}"), 900),
                                          "en": clip(&format!("{branch}: {en}"), 900)});
            self.book
                .tx(|db| self.log(db, s(j, "id"), CARRIED, &line.to_string()))?;
        }
        Ok(())
    }

    /// A worktree of the job removed, and its branch when asked: only one that is this job's own.
    pub fn _drop(&self, j: &Row, path: &str, branch: &str, with_branch: bool) {
        if self._mine(j, path, branch) {
            self.git(s(j, "repo"), &["worktree", "remove", "--force", path]);
        }
        if with_branch
            && NAME.is_match(branch)
            && branch.starts_with(&format!("{}-", s(j, "branch")))
            && !lexists(&self._path(j, branch))
        {
            self.git(s(j, "repo"), &["branch", "-D", branch]);
        }
    }

    /// A file a session wrote into the job's folder, as it is: from the folder made for the job (not a link put in
    /// its place), a plain file, written since the step began (what an earlier step left is not this one's).
    pub fn _doc(&self, jid: &str, name: &str, since: Option<f64>) -> Option<Map<String, Value>> {
        let d = self.dir(jid);
        if islink(&d) || !isdir(&d) {
            return None;
        }
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(join(&d, name))
            .ok()?;
        let st = f.metadata().ok()?;
        let mtime = st.mtime() as f64 + st.mtime_nsec() as f64 * 1e-9;
        if !st.file_type().is_file() || st.size() > 400_000 || mtime < since.unwrap_or(0.0) {
            return None;
        }
        let mut buf = vec![0u8; 400_001];
        let n = f.read(&mut buf).ok()?; // (one read, as os.read)
        let v: Value = crate::py::loads(&String::from_utf8_lossy(&buf[..n])).ok()?; // (as json.loads reads it)
        match v {
            Value::Object(v) => Some(v),
            _ => None,
        }
    }

    // ---------- a job made ----------

    /// A job for a repository: (its id, '') or (None, why not). The repository's checkout must be on a branch with a
    /// commit: the team's branch is made from it, the job remembers which branch that was, and nothing is ever
    /// written to it by the job.
    #[allow(clippy::too_many_arguments, clippy::new_ret_no_self)] // (the Python's name: a job made, not a Teams)
    pub fn new(
        &self,
        repo: &str,
        goal: &Value,
        n: &Value,
        kind: &str,
        check: &Value,
        matter: &str,
        workflow: &str,
        now: Option<f64>,
    ) -> Result<(Option<String>, String)> {
        self.make(
            repo,
            goal,
            n,
            kind,
            check,
            matter,
            workflow,
            "",
            "",
            &Map::new(),
            now,
        )
    }

    /// `new`, with what the workflow asks for (INPUTS: name -> text; new in 0.45.2), from the layer FROM
    /// (`Files::workflow_in`: '' for the person's own before the shipped, as `new`; a project's only when asked for
    /// as the project's), and, when SUM is given, only if it is still what was shown with that sum (`flows::sum`).
    /// More reasons it may not be made: "workflow_bad: …" (what its file says is not right, or a skill of its
    /// steps: the first fault), "workflow_changed" (not what was shown any more), "n_max" (more heads than it
    /// takes), "input:NAME" (an input it needs is not given), "input_long:NAME".
    #[allow(clippy::too_many_arguments)]
    pub fn make(
        &self,
        repo: &str,
        goal: &Value,
        n: &Value,
        kind: &str,
        check: &Value,
        matter: &str,
        workflow: &str,
        from: &str,
        sum: &str,
        inputs: &Map<String, Value>,
        now: Option<f64>,
    ) -> Result<(Option<String>, String)> {
        self.make_by(
            repo, goal, n, kind, check, matter, workflow, from, sum, inputs, "", now,
        )
    }

    /// `make`, for the session BY (the name it gave; '' for the person): the job says who started it (`job_by`,
    /// written with the job). Everything else as `make`.
    #[allow(clippy::too_many_arguments)]
    pub fn make_by(
        &self,
        repo: &str,
        goal: &Value,
        n: &Value,
        kind: &str,
        check: &Value,
        matter: &str,
        workflow: &str,
        from: &str,
        sum: &str,
        inputs: &Map<String, Value>,
        by: &str,
        now: Option<f64>,
    ) -> Result<(Option<String>, String)> {
        let now = now.filter(|t| *t != 0.0).unwrap_or_else(time);
        let j = match self.judge(repo, goal, n, check, workflow, from, sum, inputs)? {
            Ok(j) => j,
            Err(why) => return Ok((None, why)),
        };
        self.make_judged(repo, kind, matter, workflow, j, by, now)
    }

    /// Whether a job could be made for REPO with these (as `make` asks them, in the same order, with the same reasons
    /// why not), short of what only making it can find (the repository's branch, submodules, a team at work there):
    /// what it would keep, or why not. Nothing is written. (What a draft of a team is checked with before the person
    /// is shown it.)
    #[allow(clippy::too_many_arguments)]
    pub fn judge(
        &self,
        repo: &str,
        goal: &Value,
        n: &Value,
        check: &Value,
        workflow: &str,
        from: &str,
        sum: &str,
        inputs: &Map<String, Value>,
    ) -> Result<std::result::Result<Judged, String>> {
        let no = |why: &str| Ok(Err(why.to_string()));
        let goal = strip(&text(goal)).to_string();
        let check = strip(&text(check)).to_string();
        if goal.is_empty() {
            return no("goal");
        }
        if check.is_empty() {
            return no("check");
        }
        if py_len(&goal) > GOAL_MAX || py_len(&check) > CHECK_MAX {
            // (not cut short: the end of a command may be what makes it fail)
            return no(if py_len(&goal) > GOAL_MAX {
                "goal_long"
            } else {
                "check_long"
            });
        }
        let n = match n {
            Value::Number(x) => x.as_i64().filter(|n| (1..=8).contains(n)),
            _ => None,
        };
        let Some(n) = n else {
            return no("n");
        };
        let files = self.files();
        let Some(w) = files.workflow_in(repo, from, workflow) else {
            return no("workflow");
        };
        let (texts, missing) = files.texts(&w);
        let mut faults = crate::flows::faults(&w);
        faults.extend(crate::flows::Files::text_faults(&texts, &missing));
        if let Some(fault) = faults.first() {
            return no(&format!("workflow_bad: {fault}"));
        }
        // (what the job keeps: read once, here; what was shown to who asks is this or the job is not made)
        let kept = crate::flows::said(&w, texts);
        if !sum.is_empty() && sum != crate::flows::sum(&kept) {
            return no("workflow_changed");
        }
        if w.get("n_max")
            .and_then(Value::as_i64)
            .is_some_and(|m| n > m)
        {
            return no("n_max");
        }
        let mut given: Vec<(String, String)> = vec![];
        for (name, default, required) in crate::flows::inputs(&w) {
            let v = inputs
                .get(&name)
                .and_then(Value::as_str)
                .map(|v| strip(v).to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or(default);
            if required && v.is_empty() {
                return no(&format!("input:{name}"));
            }
            if py_len(&v) > crate::flows::INPUT_MAX {
                return no(&format!("input_long:{name}"));
            }
            given.push((name, v));
        }
        Ok(Ok(Judged {
            goal,
            check,
            n,
            kept,
            given,
            shown: sum.to_string(),
        }))
    }

    /// A job made of what `judge` found (J), for the session BY ('' for the person).
    #[allow(clippy::too_many_arguments)]
    fn make_judged(
        &self,
        repo: &str,
        kind: &str,
        matter: &str,
        workflow: &str,
        j: Judged,
        by: &str,
        now: f64,
    ) -> Result<(Option<String>, String)> {
        let no = |why: &str| Ok((None, why.to_string()));
        let Judged {
            goal,
            check,
            n,
            kept,
            given,
            shown: _,
        } = j;
        if !isdir(&join(repo, ".git")) {
            return no("repo");
        }
        let jid = {
            let _one = lock(&self.making); // (one at a time: two askings at once do not both find the repository free)
            let (code, base) = self.git(repo, &["rev-parse", "--verify", "-q", "HEAD^{commit}"]);
            if code != 0 || !SHA.is_match(&base) {
                return no("repo");
            }
            let (code, onto) = self.git(repo, &["symbolic-ref", "--short", "-q", "HEAD"]);
            if code != 0 || onto.is_empty() {
                return no("detached");
            }
            if !strip(
                &self
                    .git(repo, &["ls-tree", "--name-only", &base, ".gitmodules"])
                    .1,
            )
            .is_empty()
            {
                // (their content would be neither there for the check nor checked)
                return no("submodules");
            }
            if self
                .jobs(None, Some(repo))?
                .iter()
                .any(|j| LIVE.contains(&s(j, "state")))
            {
                return no("busy");
            }
            let mut b = [0u8; 4];
            getrandom::fill(&mut b).map_err(|e| raised("OSError", e.to_string()))?;
            let jid = format!(
                "t-{}",
                b.iter().map(|x| format!("{x:02x}")).collect::<String>()
            );
            let branch = format!("team-{}", &jid[2..]);
            if lexists(&join(&join(&join(repo, ".claude"), "worktrees"), &branch))
                || self.git(repo, &["branch", &branch, &base]).0 != 0
            {
                return no("branch");
            }
            makedirs(std::path::Path::new(&self.dir(&jid)), 0o700)
                .map_err(|e| raised("OSError", os_error(&e, Some(&self.dir(&jid)))))?;
            self.book.tx(|c| {
                c.execute(
                    "INSERT INTO jobs (id, matter, repo, goal, n, kind, check_, workflow, state, base, onto, tip, branch, made, at, lead_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![jid, matter, repo, goal, n, kind, check, workflow, "planning", base, onto, base, branch, now, now, now],
                )?;
                for (name, v) in &given {
                    c.execute(
                        "INSERT INTO job_inputs (job, name, value) VALUES (?, ?, ?)",
                        params![jid, name, v],
                    )?;
                }
                c.execute(
                    "INSERT INTO job_flow (job, said) VALUES (?, ?)",
                    params![jid, Value::Object(kept.clone()).to_string()],
                )?;
                if !by.is_empty() {
                    c.execute(
                        "INSERT INTO job_by (job, who, at) VALUES (?, ?, ?)",
                        params![jid, by, now],
                    )?;
                }
                self.log(c, &jid, "made", &goal)
            })?;
            jid
        };
        self._lead(&jid, "plan")?;
        Ok((Some(jid), String::new()))
    }

    /// The workflow of the job J as the job has it: what it kept when it was made (`flows::said`), and no file. A
    /// job that kept nothing (made before jobs did, or by the Python) has its file as it is now, the person's own
    /// before the shipped, without what a file could not say then. `None`: there is nothing to go on with (what it
    /// kept cannot be read, which is not taken for having kept nothing; or the file of one that kept nothing is
    /// gone).
    pub fn flow_of(&self, j: &Row) -> Result<Option<Map<String, Value>>> {
        let rows = self
            .book
            .read(|c| dicts(c, "SELECT said FROM job_flow WHERE job = ?", [s(j, "id")]))?;
        let Some(row) = rows.first() else {
            return Ok(self.workflow(s(j, "workflow")).map(crate::flows::as_before));
        };
        Ok(match serde_json::from_str(s(row, "said")) {
            Ok(Value::Object(kept))
                if kept.get(crate::flows::TEXTS).is_some_and(Value::is_object) =>
            {
                Some(kept)
            }
            _ => None,
        })
    }

    /// Why `flow_of` has nothing for the job JID, as its end says it: the file of a job that kept nothing is gone
    /// (the Python's words), or what it kept cannot be read.
    fn flow_gone(&self, jid: &str) -> Result<&'static str> {
        let kept = self
            .book
            .read(|c| dicts(c, "SELECT 1 AS kept FROM job_flow WHERE job = ?", [jid]))?;
        Ok(if kept.is_empty() {
            "its workflow file is gone"
        } else {
            "what it kept of its workflow can no longer be read"
        })
    }

    /// What a job was given for its workflow's inputs, by name.
    pub fn inputs_of(&self, jid: &str) -> Result<Map<String, Value>> {
        let rows = self.book.read(|c| {
            dicts(
                c,
                "SELECT name, value FROM job_inputs WHERE job = ? ORDER BY name",
                [jid],
            )
        })?;
        Ok(rows
            .into_iter()
            .map(|r| (s(&r, "name").to_string(), at(&r, "value").clone()))
            .collect())
    }

    pub fn _fill(&self, j: &Row, more: &[(&str, String)]) -> Result<Fill> {
        let w = self.flow_of(j)?.unwrap_or_default();
        let mut f: Fill = [
            ("goal", s(j, "goal").to_string()),
            ("branch", s(j, "branch").to_string()),
            ("base", py_slice(s(j, "base"), 0, 12).to_string()),
            ("check", s(j, "check").to_string()),
            ("jobdir", self.dir(s(j, "id"))),
            ("max_pieces", int_or(w.get("max_pieces"), 12)?.to_string()),
            ("note", String::new()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        // (what the workflow says beyond its skills: its rules, and what the job was given for its inputs; a workflow
        // that says neither fills what it always filled)
        let rules = crate::flows::rules(&w);
        if !rules.is_empty() {
            f.insert("rules".into(), rules);
        }
        let declared = crate::flows::inputs(&w);
        if !declared.is_empty() {
            let given = self.inputs_of(s(j, "id"))?;
            for (name, default, _) in declared {
                let v = given
                    .get(&name)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or(default);
                f.insert(name, v);
            }
        }
        for (k, v) in more {
            f.insert(k.to_string(), v.clone());
        }
        Ok(f)
    }

    pub fn _lead_name(j: &Row, step: &str) -> String {
        let what = if step == "plan" {
            "plan".to_string()
        } else {
            format!("accept{}", int(at(j, "round")))
        };
        format!("{}-{what}", s(j, "branch"))
    }

    /// The one session of a step that is not a piece: the planner, or the one that accepts. In a worktree of its own
    /// at the commit the team's branch stands on: what it may commit there is never brought in.
    fn _lead(&self, jid: &str, step: &str) -> Result<()> {
        let j = self.job(jid)?.ok_or_else(none_subscript)?;
        let w = self.flow_of(&j)?;
        let name = Self::_lead_name(&j, step);
        let (path, why, new) = match &w {
            Some(_) => self._make_at(&j, &name, s(&j, "tip")),
            None => (None, self.flow_gone(jid)?.into(), false),
        };
        let (Some(path), Some(w)) = (path, w) else {
            return self._end(
                jid,
                "failed",
                &format!("no worktree for the step {step}: {why}"),
            );
        };
        if new {
            self._carry(&j, &path, &name, true, true)?;
        }
        let began = time();
        // (the step has begun: what is written from here on is this step's, and a session that ends before its id is known ended after it)
        self.book.tx(|c| {
            c.execute(
                "UPDATE jobs SET lead = '', lead_at = ?, asked = 0, at = ? WHERE id = ?",
                params![began, began, jid],
            )?;
            Ok(())
        })?;
        let list = pieces(&j)
            .iter()
            .map(|p| format!("- {}: {}", s(p, "id"), s(p, "title")))
            .collect::<Vec<_>>()
            .join("\n");
        let prompt = self.skill(&w, step, &self._fill(&j, &[("pieces", list)])?)?;
        let title = format!(
            "{} · {}",
            clip(s(&j, "goal"), 40),
            if step == "plan" { "规划" } else { "验收" }
        );
        let sid = self.start_step(&j, &w, step, &path, &prompt, &title)?;
        let Some(sid) = sid.filter(|x| !x.is_empty()) else {
            return self._end(
                jid,
                "failed",
                &format!("the session for the step {step} could not be started"),
            );
        };
        self.book.tx(|c| {
            c.execute("UPDATE jobs SET lead = ? WHERE id = ?", params![sid, jid])?;
            self.log(c, jid, step, &sid)
        })
    }

    /// A session whose step is over is ended: an agent with nothing more to do is not left open.
    fn _rest(&self, sid: &str) -> Result<()> {
        if !sid.is_empty()
            && ["working", "idle", "prompt"].contains(&(self.standing)(sid)?.0.as_str())
        {
            (self.stop_)(sid)?;
        }
        Ok(())
    }

    /// A job over: done, failed or stopped. Every session of it is ended, whichever way it went.
    fn _end(&self, jid: &str, state: &str, note: &str) -> Result<()> {
        self.book.tx(|c| {
            c.execute(
                "UPDATE jobs SET state = ?, note = ?, at = ? WHERE id = ? AND state IN (?, ?, ?)",
                params![
                    state,
                    clip(note, 600),
                    time(),
                    jid,
                    LIVE[0],
                    LIVE[1],
                    LIVE[2]
                ],
            )?;
            self.log(c, jid, state, note)
        })?;
        lock(&self.unverified).remove(jid);
        for sid in self.sessions(jid)?.keys() {
            self._rest(sid)?;
        }
        Ok(())
    }

    /// What came of `_verify` in the job's own thread (the deck ticks without waiting), said on the job: a failure is
    /// the job's note while it is tried again at the next ticks, and after VERIFY_TRIES in a row the job has failed, as
    /// a tick that waits would have failed it at once; one that goes through takes the note away. (fixed in 0.45.1:
    /// the Python prints what was raised there and loses it, and the job is tried again for ever, with nothing on the
    /// page to say why it does not move.) What cannot be written down (the record locked) is said on the deck's
    /// output, and written at the next.
    fn _verified(&self, jid: &str, got: Result<()>) {
        let live = |note: &str| {
            self.book.tx(|c| {
                c.execute(
                    "UPDATE jobs SET note = ? WHERE id = ? AND state IN (?, ?, ?)",
                    params![clip(note, 600), jid, LIVE[0], LIVE[1], LIVE[2]],
                )?;
                Ok(())
            })
        };
        match got {
            Ok(()) => {
                if lock(&self.unverified).remove(jid).is_none() {
                    return;
                }
                if let Err(e) = live("") {
                    lock(&self.unverified).insert(jid.into(), 0); // (taken away at the next that goes through)
                    eprintln!(
                        "teams: the note of {jid} could not be taken away: {}",
                        described(&e)
                    );
                }
            }
            Err(e) => {
                let n = {
                    let mut m = lock(&self.unverified);
                    let n = m.entry(jid.into()).or_insert(0);
                    *n += 1;
                    *n
                };
                let why = described(&e);
                let said = if n >= VERIFY_TRIES {
                    self._end(jid, "failed", &why)
                } else {
                    live(&format!(
                        "merging and checking failed ({n} of {VERIFY_TRIES} in a row; tried again at the next look): {why}"
                    ))
                };
                if let Err(e2) = said {
                    eprintln!(
                        "teams: merging and checking for {jid} failed: {why}; and then: {}",
                        described(&e2)
                    );
                }
            }
        }
    }

    // ---------- a job moved on ----------

    /// The pieces a plan file names, as they may be taken: (pieces, '') or (None, what is wrong with it).
    pub fn _plan(&self, j: &Row, w: &Map<String, Value>) -> Result<(Option<Vec<Planned>>, String)> {
        let no = |why: String| Ok((None, why));
        let v = self._doc(s(j, "id"), "PLAN.json", num(at(j, "lead_at")));
        let list = match v.as_ref().and_then(|v| v.get("pieces")) {
            Some(Value::Array(a)) if !a.is_empty() => a,
            _ => {
                return no(
                    "PLAN.json is not there, or is not {\"pieces\": [...]} with at least one piece"
                        .into(),
                );
            }
        };
        let cap = int_or(w.get("max_pieces"), 12)?;
        let mut out: Vec<Planned> = Vec::new();
        for p in list {
            let ok = p.as_object().filter(|p| {
                ID.is_match(&text(at(p, "id")))
                    && !clip_v(at(p, "title"), 120).is_empty()
                    && !clip_v(at(p, "brief"), 6000).is_empty()
            });
            let Some(p) = ok else {
                return no("every piece needs an id like p1, a title and a brief".into());
            };
            let deps = match at(p, "deps") {
                Value::Array(d) => d
                    .iter()
                    .filter_map(|d| d.as_str().map(str::to_string))
                    .collect(),
                _ => Vec::new(),
            };
            out.push(Planned {
                id: s(p, "id").to_string(),
                title: clip_v(at(p, "title"), 120),
                brief: brief_of(at(p, "brief")),
                deps,
            });
        }
        let ids: Vec<&str> = out.iter().map(|p| p.id.as_str()).collect();
        if ids.iter().collect::<HashSet<_>>().len() != ids.len() || ids.len() as i64 > cap {
            return no(format!(
                "piece ids must differ, and there may be {cap} pieces at most"
            ));
        }
        if out.iter().any(|p| {
            p.deps
                .iter()
                .any(|d| !ids.contains(&d.as_str()) || *d == p.id)
        }) {
            return no("a piece needs a piece that is not in the plan, or itself".into());
        }
        let mut done: HashSet<&str> = HashSet::new();
        let mut left: Vec<&Planned> = out.iter().collect();
        while !left.is_empty() {
            // (no ring of needs: some piece can always start)
            let ready: Vec<&str> = left
                .iter()
                .filter(|p| p.deps.iter().all(|d| done.contains(d.as_str())))
                .map(|p| p.id.as_str())
                .collect();
            if ready.is_empty() {
                return no("the pieces need each other in a ring".into());
            }
            done.extend(ready);
            left.retain(|p| !done.contains(p.id.as_str()));
        }
        Ok((Some(out), String::new()))
    }

    /// Every job that is under way moved on by what has happened since. WAIT: merges and checks are done before this
    /// returns (a test), else by a thread of the job's own.
    pub fn tick(self: &Arc<Self>, now: Option<f64>, wait: bool) -> Result<()> {
        let now = now.filter(|t| *t != 0.0).unwrap_or_else(time);
        for row in self.jobs(None, None)? {
            if LIVE.contains(&s(&row, "state")) {
                // (one job's trouble is its own)
                if let Err(e) = self._tick(s(&row, "id"), now, wait) {
                    self._end(s(&row, "id"), "failed", &described(&e))?;
                }
            }
        }
        Ok(())
    }

    /// How a session's turn stands against the time its step began: 'over' (it said its turn was over since, and has
    /// been at rest a while: a stop that is taken back comes within moments), 'lost' (it is gone and never said so),
    /// '' (not yet); and how it stands.
    pub fn _ended(&self, sid: &str, since: f64, now: f64) -> Result<(&'static str, String)> {
        let (st, at) = (self.standing)(sid)?;
        let said = at > since;
        if st == "working" {
            lock(&self.worked).insert(sid.to_string(), now);
        }
        if ["working", "idle", "prompt", "paused"].contains(&st.as_str()) {
            lock(&self.alive).insert(sid.to_string());
        }
        // (seen at work after it said its turn was over: it was pulled back to it)
        let again = lock(&self.worked).get(sid).copied().unwrap_or(0.0) > at;
        if st == "stopped" || st == "gone" {
            if !lock(&self.alive).contains(sid) && !said && now - since < START_SECONDS {
                return Ok(("", st)); // (its step began a moment ago and it was never seen up: still coming, as far as can be told)
            }
            return Ok((if said && !again { "over" } else { "lost" }, st));
        }
        if st == "idle" && !said && now - since > IDLE_SECONDS {
            return Ok(("lost", st)); // (at rest for a long while and it never said so: nothing more will come of it)
        }
        let settle = self.settle.load(Ordering::Relaxed) as f64;
        Ok((
            if st == "idle" && said && now - at >= settle {
                "over"
            } else {
                ""
            },
            st,
        ))
    }

    /// Whether a step's session is still to come: started a moment ago and not yet known by its id.
    fn _waits(&self, j: &Row, now: f64) -> Result<bool> {
        if truthy(at(j, "lead")) {
            return Ok(false);
        }
        if now - num0(at(j, "lead_at")) > START_SECONDS {
            self._end(
                s(j, "id"),
                "failed",
                "the session of this step never came up",
            )?;
        }
        Ok(true)
    }

    fn _tick(self: &Arc<Self>, jid: &str, now: f64, wait: bool) -> Result<()> {
        let mut j = self.job(jid)?.ok_or_else(none_subscript)?;
        let Some(w) = self.flow_of(&j)? else {
            return self._end(jid, "failed", self.flow_gone(jid)?);
        };
        let tries = int_or(w.get("tries"), 2)?;
        if s(&j, "state") == "planning" {
            if self._waits(&j, now)? {
                return Ok(());
            }
            let (how, st) = self._ended(s(&j, "lead"), num0(at(&j, "lead_at")), now)?;
            if how.is_empty() {
                return Ok(());
            }
            let (got, why) = self._plan(&j, &w)?;
            let Some(got) = got else {
                if truthy(at(&j, "asked"))
                    || how != "over"
                    || st != "idle"
                    || !(self.say)(
                        s(&j, "lead"),
                        &format!("{why}. Write it again as the first instructions say, then stop."),
                    )?
                {
                    return self._end(jid, "failed", &format!("no plan: {why}"));
                }
                self.book.tx(|c| {
                    c.execute(
                        "UPDATE jobs SET asked = 1, lead_at = ? WHERE id = ?",
                        params![time(), jid],
                    )?;
                    self.log(c, jid, "asked again", &why)
                })?;
                return Ok(());
            };
            self.book.tx(|c| {
                for p in &got {
                    c.execute(
                        "INSERT OR REPLACE INTO pieces (job, id, title, brief, deps, at, round) VALUES (?, ?, ?, ?, ?, ?, ?)",
                        params![jid, p.id, p.title, p.brief, dumps(&Value::from(p.deps.clone()), true), now, Arg(at(&j, "round"))],
                    )?;
                }
                c.execute(
                    "UPDATE jobs SET state = 'working', at = ? WHERE id = ?",
                    params![now, jid],
                )?;
                let planned = got
                    .iter()
                    .map(|p| format!("{} {}", p.id, p.title))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.log(c, jid, "planned", &planned)
            })?;
            self._rest(s(&j, "lead"))?;
            let name = Self::_lead_name(&j, "plan");
            self._drop(&j, &self._path(&j, &name), &name, true);
            j = self.job(jid)?.ok_or_else(none_subscript)?;
        }
        if s(&j, "state") == "working" {
            self._work(&j, &w, tries, now, wait)?;
            let j = self.job(jid)?.ok_or_else(none_subscript)?;
            let ps = pieces(&j);
            if s(&j, "state") == "working"
                && !ps.is_empty()
                && ps.iter().all(|p| s(p, "state") == "merged")
            {
                self.book.tx(|c| {
                    c.execute(
                        "UPDATE jobs SET state = 'accepting', at = ? WHERE id = ?",
                        params![now, jid],
                    )?;
                    Ok(())
                })?;
                self._lead(jid, "accept")?;
            }
            return Ok(());
        }
        if s(&j, "state") == "accepting" {
            if self._waits(&j, now)? {
                return Ok(());
            }
            let (how, st) = self._ended(s(&j, "lead"), num0(at(&j, "lead_at")), now)?;
            if how.is_empty() {
                return Ok(());
            }
            let v = self._doc(jid, "ACCEPT.json", num(at(&j, "lead_at")));
            let mut ok = v
                .as_ref()
                .and_then(|v| v.get("ok"))
                .and_then(Value::as_bool);
            if ok.is_none() {
                if !truthy(at(&j, "asked"))
                    && how == "over"
                    && st == "idle"
                    && (self.say)(
                        s(&j, "lead"),
                        "ACCEPT.json is not there, or is not {\"ok\": true|false, \"notes\": [...], \"pieces\": [...]}. Write it as the first instructions say, then stop.",
                    )?
                {
                    self.book.tx(|c| {
                        c.execute(
                            "UPDATE jobs SET asked = 1, lead_at = ? WHERE id = ?",
                            params![time(), jid],
                        )?;
                        Ok(())
                    })?;
                    return Ok(());
                }
                ok = None;
            }
            self._rest(s(&j, "lead"))?;
            let name = Self::_lead_name(&j, "accept");
            self._drop(&j, &self._path(&j, &name), &name, true);
            let Some(ok) = ok else {
                return self._end(
                    jid,
                    "done",
                    "all pieces are merged and checked; the acceptance gave no finding",
                );
            };
            let v = v.unwrap_or_default();
            let notes = match v.get("notes") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|x| clip(x, 200))
                    .collect::<Vec<_>>()
                    .join("; "),
                _ => String::new(),
            };
            let notes = py_slice(&notes, 0, 1500).to_string();
            let more: Vec<&Map<String, Value>> = match v.get("pieces") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_object)
                    .filter(|p| {
                        !clip_v(at(p, "title"), 120).is_empty()
                            && !clip_v(at(p, "brief"), 6000).is_empty()
                    })
                    .collect(),
                _ => Vec::new(),
            };
            if ok || more.is_empty() || int(at(&j, "round")) >= int_or(w.get("rounds"), 1)? {
                let said = if ok {
                    "accepted: "
                } else {
                    "not all of the goal is met: "
                };
                return self._end(jid, "done", &format!("{said}{notes}"));
            }
            self.book.tx(|c| {
                // (what is missing becomes pieces of one more round, numbered on from the highest there is)
                let mut top: Option<i64> = None;
                for p in pieces(&j) {
                    let id = s(p, "id");
                    let n = int_str(py_slice(id, 1, py_len(id)))?;
                    top = Some(top.map_or(n, |t| t.max(n)));
                }
                let top = top.ok_or_else(|| raised("ValueError", "max() arg is an empty sequence"))?;
                let round = int(at(&j, "round"));
                for (i, p) in more.iter().take(6).enumerate() {
                    c.execute(
                        "INSERT INTO pieces (job, id, title, brief, deps, at, round) VALUES (?, ?, ?, ?, ?, ?, ?)",
                        params![jid, format!("p{}", top + i as i64 + 1), clip_v(at(p, "title"), 120), brief_of(at(p, "brief")), "[]", now, round + 1],
                    )?;
                }
                c.execute(
                    "UPDATE jobs SET state = 'working', round = round + 1, at = ? WHERE id = ?",
                    params![now, jid],
                )?;
                self.log(c, jid, "another round", &notes)
            })?;
            let j = self.job(jid)?.ok_or_else(none_subscript)?;
            self._work(&j, &w, tries, now, wait)?;
        }
        Ok(())
    }

    fn _work(
        self: &Arc<Self>,
        j: &Row,
        w: &Map<String, Value>,
        tries: i64,
        now: f64,
        wait: bool,
    ) -> Result<()> {
        let jid = s(j, "id");
        let repo = s(j, "repo");
        for p in pieces(j) {
            if s(p, "state") != "doing" {
                continue;
            }
            let (how, st) = self._ended(s(p, "by"), num0(at(p, "at")), now)?;
            if how.is_empty() {
                continue;
            }
            if how == "lost" {
                // (gone without saying it was done: what it left is not taken for the piece)
                self._again(j, p, "its session ended before it said it was done", tries)?;
                continue;
            }
            if !self._mine(j, s(p, "wt"), s(p, "branch")) {
                let why = format!(
                    "your worktree is not on its branch {} any more: switch back to it",
                    s(p, "branch")
                );
                self._back(j, w, p, &why, "", tries, &st)?;
                continue;
            }
            let (code, head) = self.git(
                s(p, "wt"),
                &["rev-parse", "--verify", "-q", "HEAD^{commit}"],
            );
            if code != 0
                || !SHA.is_match(&head)
                || self
                    .git(repo, &["merge-base", "--is-ancestor", &head, s(j, "tip")])
                    .0
                    == 0
            {
                if code == 0 && truthy(at(p, "tries")) {
                    // (told once, and still nothing: there was nothing for it to do. What is missing the acceptance will say)
                    self.book.tx(|c| {
                        c.execute(
                            "UPDATE pieces SET state = 'merged', note = 'nothing was committed: taken as nothing to do', at = ? WHERE job = ? AND id = ? AND state = 'doing'",
                            params![now, jid, s(p, "id")],
                        )?;
                        self.log(c, jid, "nothing to do", s(p, "id"))
                    })?;
                    self._rest(s(p, "by"))?;
                    self._drop(j, s(p, "wt"), s(p, "branch"), false);
                } else {
                    self._back(
                        j,
                        w,
                        p,
                        "nothing was committed on your branch",
                        "",
                        tries,
                        &st,
                    )?;
                }
            } else if !strip(
                &self
                    .git(
                        s(p, "wt"),
                        &["status", "--porcelain", "--untracked-files=no"],
                    )
                    .1,
            )
            .is_empty()
            {
                self._back(
                    j,
                    w,
                    p,
                    "there are changes in your worktree that are not committed: commit everything",
                    "",
                    tries,
                    &st,
                )?;
            } else {
                // (the commit it stands on now is the piece: what it commits after is not)
                self.book.tx(|c| {
                    c.execute(
                        "UPDATE pieces SET state = 'checking', head = ?, at = ? WHERE job = ? AND id = ? AND state = 'doing'",
                        params![head, now, jid, s(p, "id")],
                    )?;
                    Ok(())
                })?;
            }
        }
        let mut j = self.job(jid)?.ok_or_else(none_subscript)?;
        if pieces(&j)
            .iter()
            .any(|p| ["checking", "merging"].contains(&s(p, "state")))
        {
            if wait {
                self._verify(jid)?;
            } else {
                let mut busy = lock(&self.busy);
                if busy.get(jid).is_none_or(|t| t.is_finished()) {
                    let me = Arc::clone(self);
                    let id = jid.to_string();
                    let t = std::thread::spawn(move || me._verified(&id, me._verify(&id)));
                    busy.insert(jid.to_string(), t);
                }
            }
            j = self.job(jid)?.ok_or_else(none_subscript)?;
        }
        if s(&j, "state") != "working" {
            return Ok(());
        }
        if let Some(bad) = pieces(&j).into_iter().find(|p| s(p, "state") == "failed") {
            return self._end(
                jid,
                "failed",
                &format!(
                    "piece {} ({}) could not be brought in: {}",
                    s(bad, "id"),
                    s(bad, "title"),
                    s(bad, "note")
                ),
            );
        }
        // (as they stand now: what was just merged frees what needed it)
        let by: HashMap<&str, &Row> = pieces(&j).into_iter().map(|p| (s(p, "id"), p)).collect();
        let mut at_work = pieces(&j)
            .iter()
            .filter(|p| ["doing", "checking", "merging"].contains(&s(p, "state")))
            .count() as i64;
        for p in pieces(&j) {
            // (a free hand takes a piece whose needs are merged)
            if at_work >= int(at(&j, "n")) {
                break;
            }
            let ready = at(p, "deps").as_array().is_none_or(|deps| {
                deps.iter().all(|d| {
                    d.as_str()
                        .and_then(|d| by.get(d))
                        .is_some_and(|q| s(q, "state") == "merged")
                })
            });
            if s(p, "state") != "todo" || !ready {
                continue;
            }
            let branch = format!("{}-{}", s(&j, "branch"), s(p, "id"));
            let (wt, why, new) = self._make_at(&j, &branch, s(&j, "tip"));
            if let Some(wt) = wt.as_ref().filter(|_| new) {
                self._carry(&j, wt, &branch, true, true)?;
            }
            let Some(wt) = wt else {
                self.book.tx(|c| {
                    c.execute(
                        "UPDATE pieces SET state = 'failed', note = ? WHERE job = ? AND id = ?",
                        params![clip(&format!("no worktree: {why}"), 300), jid, s(p, "id")],
                    )?;
                    Ok(())
                })?;
                continue;
            };
            let began = time();
            // (its folder and branch are known before anything is started in them)
            self.book.tx(|c| {
                c.execute(
                    "UPDATE pieces SET wt = ?, branch = ?, by = '', at = ? WHERE job = ? AND id = ?",
                    params![wt, branch, began, jid, s(p, "id")],
                )?;
                Ok(())
            })?;
            let note = if truthy(at(p, "tries")) {
                "An earlier session worked on this piece and ended before it was done: look first at what is committed on this branch."
            } else {
                ""
            };
            let fill = self._fill(
                &j,
                &[
                    ("id", s(p, "id").to_string()),
                    ("title", s(p, "title").to_string()),
                    ("brief", s(p, "brief").to_string()),
                    ("piece_branch", branch.clone()),
                    ("note", note.to_string()),
                ],
            )?;
            let prompt = self.skill(w, "piece", &fill)?;
            let title = format!(
                "{} · {} {}",
                clip(s(&j, "goal"), 30),
                s(p, "id"),
                clip(s(p, "title"), 30)
            );
            let sid = self.start_step(&j, w, "piece", &wt, &prompt, &title)?;
            let Some(sid) = sid.filter(|x| !x.is_empty()) else {
                // (no session came of it: tried again at the next look, so many times)
                self._again(&j, p, "no session could be started for it", tries + 2)?;
                continue;
            };
            at_work += 1;
            self.book.tx(|c| {
                c.execute(
                    "UPDATE pieces SET state = 'doing', by = ? WHERE job = ? AND id = ?",
                    params![sid, jid, s(p, "id")],
                )?;
                self.log(
                    c,
                    jid,
                    "started",
                    &format!("{} {}", s(p, "id"), s(p, "title")),
                )
            })?;
        }
        // (one that could not even be begun: the job ends here, not at the next look)
        let now_j = self.job(jid)?.ok_or_else(none_subscript)?;
        if let Some(bad) = pieces(&now_j)
            .into_iter()
            .find(|p| s(p, "state") == "failed")
        {
            self._end(
                jid,
                "failed",
                &format!(
                    "piece {} ({}) could not be brought in: {}",
                    s(bad, "id"),
                    s(bad, "title"),
                    s(bad, "note")
                ),
            )?;
        }
        Ok(())
    }

    /// A piece with nobody on it any more waits for a new session, so many times; then it has failed.
    fn _again(&self, j: &Row, p: &Row, why: &str, tries: i64) -> Result<()> {
        let n = int(at(p, "tries")) + 1;
        self._rest(s(p, "by"))?; // (should the one that was on it still be there, it is ended: two do not work in one folder)
        self.book.tx(|c| {
            c.execute(
                "UPDATE pieces SET state = ?, by = '', tries = ?, note = ?, at = ? WHERE job = ? AND id = ?",
                params![if n <= tries { "todo" } else { "failed" }, n, clip(why, 600), time(), s(j, "id"), s(p, "id")],
            )?;
            self.log(
                c,
                s(j, "id"),
                if n <= tries {
                    "to be taken up again"
                } else {
                    "piece failed"
                },
                &format!("{}: {why}", s(p, "id")),
            )
        })
    }

    /// A piece not brought in goes back to its session with the reason; out of tries, or with nobody there to tell,
    /// it has failed.
    #[allow(clippy::too_many_arguments)]
    fn _back(
        &self,
        j: &Row,
        w: &Map<String, Value>,
        p: &Row,
        why: &str,
        output: &str,
        tries: i64,
        st: &str,
    ) -> Result<()> {
        let with = if output.is_empty() {
            why.to_string()
        } else {
            format!("{why}: {}", tail(output, 300))
        };
        if st != "idle" {
            // (nobody is there to tell: the piece waits for a new session, which is told what is committed already)
            return self._again(j, p, &clip(&with, 600), tries);
        }
        let n = int(at(p, "tries")) + 1;
        let began = time();
        let told = n <= tries
            && st == "idle"
            && (self.say)(
                s(p, "by"),
                &self.skill(
                    w,
                    "back",
                    &self._fill(
                        j,
                        &[
                            ("id", s(p, "id").to_string()),
                            ("why", why.to_string()),
                            ("output", tail(output, 2500).to_string()),
                        ],
                    )?,
                )?,
            )?;
        self.book.tx(|c| {
            c.execute(
                "UPDATE pieces SET state = ?, tries = ?, note = ?, at = ? WHERE job = ? AND id = ?",
                params![
                    if told { "doing" } else { "failed" },
                    n,
                    clip(&with, 600),
                    began,
                    s(j, "id"),
                    s(p, "id")
                ],
            )?;
            self.log(
                c,
                s(j, "id"),
                if told { "sent back" } else { "piece failed" },
                &format!("{}: {why}", s(p, "id")),
            )
        })
    }

    /// The team's worktree put back to a commit, with nothing left over in it: whether it could be. It is looked at
    /// again first (what a check ran may have switched its branch or turned its `.git` elsewhere: then nothing is
    /// touched), and it is put back by reading the commit's tree into the index and the folder, which moves no
    /// branch, whatever HEAD has become.
    fn _clean(&self, j: &Row, trunk: &str, tip: &str) -> bool {
        if !self._mine(j, trunk, s(j, "branch")) {
            return false;
        }
        let (code, lock) = self.git(
            trunk,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "index.lock",
            ],
        );
        let worktrees = realpath(&join(&join(s(j, "repo"), ".git"), "worktrees")) + "/";
        if code == 0 && realpath(&lock).starts_with(&worktrees) && lexists(&lock) {
            // (left by a check that was ended while git ran in it: nothing of the job's is at work here now)
            let _ = std::fs::remove_file(&lock);
        }
        self.git(trunk, &["merge", "--abort"]);
        self.git(trunk, &["read-tree", "-u", "--reset", tip]).0 == 0
            && self.git(trunk, &["clean", "-qfdx"]).0 == 0
    }

    /// The team's branch and what is kept of it brought to agree, where they can be: a merge this module made and
    /// did not get to write down (the deck ended between the two) is written down now. Whether they agree.
    fn _heal(&self, j: &Row) -> Result<bool> {
        let jid = s(j, "id");
        let reff = self
            .git(
                s(j, "repo"),
                &[
                    "rev-parse",
                    "--verify",
                    "-q",
                    &format!("refs/heads/{}", s(j, "branch")),
                ],
            )
            .1;
        if reff == s(j, "tip") {
            // (taken in hand and the branch never moved: looked at again)
            self.book.tx(|c| {
                c.execute(
                    "UPDATE pieces SET state = 'checking' WHERE job = ? AND state = 'merging'",
                    [jid],
                )?;
                Ok(())
            })?;
            return Ok(true);
        }
        let line = self
            .git(s(j, "repo"), &["rev-list", "--parents", "-n", "1", &reff])
            .1;
        let row = split(&line);
        let p = if row.len() == 3 {
            pieces(j).into_iter().find(|p| {
                ["checking", "merging"].contains(&s(p, "state"))
                    && row[1] == s(j, "tip")
                    && row[2] == s(p, "head")
            })
        } else {
            None
        };
        let Some(p) = p else {
            return Ok(false);
        };
        self.book.tx(|c| {
            c.execute(
                "UPDATE pieces SET state = 'merged', note = '', at = ? WHERE job = ? AND id = ?",
                params![time(), jid, s(p, "id")],
            )?;
            c.execute("UPDATE jobs SET tip = ? WHERE id = ?", params![reff, jid])?;
            self.log(
                c,
                jid,
                "merged",
                &format!(
                    "{} {} (written down after the fact)",
                    s(p, "id"),
                    s(p, "title")
                ),
            )
        })?;
        Ok(true)
    }

    /// Each piece that waits to be brought in, one after another. Its commit is merged into the team's branch
    /// without a commit; the tree that makes is written down; the check is run on it; and that very tree is committed,
    /// if the check passed and left it as it was. The team's branch goes from the commit this module last put there
    /// to the new one, or not at all.
    pub fn _verify(&self, jid: &str) -> Result<()> {
        let moved = |j: &Row| {
            self._end(
                jid,
                "failed",
                &format!(
                    "the branch {} was moved by something other than this team: nothing more is brought in",
                    s(j, "branch")
                ),
            )
        };
        loop {
            let Some(j) = self.job(jid)? else {
                return Ok(());
            };
            if s(&j, "state") != "working" {
                return Ok(());
            }
            if !self._heal(&j)? {
                return moved(&j);
            }
            let j = self.job(jid)?.ok_or_else(none_subscript)?;
            let Some(p) = pieces(&j).into_iter().find(|p| s(p, "state") == "checking") else {
                return Ok(());
            };
            let w = self.flow_of(&j)?.unwrap_or_default();
            let tries = int_or(w.get("tries"), 2)?;
            let st = (self.standing)(s(p, "by"))?.0;
            let mut tip = s(&j, "tip").to_string();
            // (a piece that cannot be looked at has failed: it is not looked at again and again)
            match self._verify_one(jid, &j, p, &w, tries, &st, &mut tip) {
                Ok(true) => continue,
                Ok(false) => return Ok(()),
                Err(e) => {
                    self.book.tx(|c| {
                        c.execute(
                            "UPDATE pieces SET state = 'failed', note = ? WHERE job = ? AND id = ? AND state IN ('checking', 'merging')",
                            params![clip(&described(&e), 300), jid, s(p, "id")],
                        )?;
                        self.log(
                            c,
                            jid,
                            "piece failed",
                            &format!("{}: {}", s(p, "id"), crate::py::name_of(&e)),
                        )
                    })?;
                    let trunk = self._path(&j, s(&j, "branch"));
                    if lexists(&trunk) {
                        self._clean(&j, &trunk, &tip);
                    }
                }
            }
        }
    }

    /// One piece of `_verify`, what the Python does inside its `try`: whether to go on to the next (false: `_verify`
    /// is over). What it raises, `_verify` takes as the piece's failure.
    #[allow(clippy::too_many_arguments)]
    fn _verify_one(
        &self,
        jid: &str,
        j: &Row,
        p: &Row,
        w: &Map<String, Value>,
        tries: i64,
        st: &str,
        tip: &mut String,
    ) -> Result<bool> {
        let branch = s(j, "branch");
        let repo = s(j, "repo");
        let lost = || -> Result<bool> {
            self._end(jid, "failed", "the team's worktree is no longer its own (what the check ran switched its branch or its repository), or could not be put back: nothing is touched there")?;
            Ok(false)
        };
        let (trunk, why, new) = self._make_at(j, branch, tip);
        let Some(trunk) = trunk else {
            self._end(
                jid,
                "failed",
                &format!("the team's worktree could not be used: {why}"),
            )?;
            return Ok(false);
        };
        if !self._clean(j, &trunk, tip) {
            return lost();
        }
        // (what git ignores that `.worktreeinclude` names, brought in again before each check: putting the tree back
        // above took everything git does not track away. Said once, when the tree is made)
        self._carry(j, &trunk, branch, new, false)?;
        let head = s(p, "head");
        if self
            .git(repo, &["merge-base", "--is-ancestor", head, tip])
            .0
            == 0
        {
            self._back(
                j,
                w,
                p,
                "nothing was committed on your branch",
                "",
                tries,
                st,
            )?;
            return Ok(true);
        }
        let mut args: Vec<&str> = WHO.to_vec();
        args.extend(["merge", "--no-ff", "--no-commit", head]);
        let (code, out) = self.git(&trunk, &args);
        let tree = if code == 0 {
            self.git(&trunk, &["write-tree"])
        } else {
            (1, String::new())
        };
        if code != 0 || tree.0 != 0 || !SHA.is_match(&tree.1) {
            if !self._clean(j, &trunk, tip) {
                return lost();
            }
            self._back(
                j,
                w,
                p,
                &format!("it does not merge into {branch} as it is"),
                &out,
                tries,
                st,
            )?;
            return Ok(true);
        }
        let (ok, said) = (self.check)(&trunk, s(j, "check"))?;
        if !self._mine(j, &trunk, branch) {
            return lost(); // (looked at again: what the check ran is the pieces' own code)
        }
        // (what is committed is what the check saw: a check that passes only after changing the files, or that adds to what is staged, did not pass on this tree)
        let same = self.git(&trunk, &["write-tree"]).1 == tree.1
            && self.git(&trunk, &["diff", "--quiet"]).0 == 0;
        if !ok || !same {
            if !self._clean(j, &trunk, tip) {
                return lost();
            }
            let why = if !ok {
                format!("the check failed on the merged tree ({})", s(j, "check"))
            } else {
                format!(
                    "the check ({}) changed the files it checks, so it did not pass on the tree as it is",
                    s(j, "check")
                )
            };
            self._back(j, w, p, &why, &said, tries, st)?;
            return Ok(true);
        }
        let message = format!(
            "{}: {}\n\nMerged by Sturnus for the team {jid} after `{}` passed on the merged tree.",
            s(p, "id"),
            s(p, "title"),
            clip(s(j, "check"), 200)
        );
        let mut args: Vec<&str> = WHO.to_vec();
        args.extend([
            "commit-tree",
            &tree.1,
            "-p",
            tip,
            "-p",
            head,
            "-m",
            &message,
        ]);
        let (code, new) = self.git(repo, &args);
        if code != 0 || !SHA.is_match(&new) {
            if !self._clean(j, &trunk, tip) {
                return lost();
            }
            self._back(j, w, p, "the merge could not be committed", &new, tries, st)?;
            return Ok(true);
        }
        // (taken in hand only while the job is under way: stopped meanwhile, nothing more goes onto its branch)
        let took = self.book.tx(|c| {
            Ok(c.execute(
                "UPDATE pieces SET state = 'merging' WHERE job = ? AND id = ? AND state = 'checking' AND (SELECT state FROM jobs WHERE id = ?) = 'working'",
                params![jid, s(p, "id"), jid],
            )?)
        })?;
        if took == 0 {
            self._clean(j, &trunk, tip);
            return Ok(false);
        }
        if self
            .git(
                repo,
                &["update-ref", &format!("refs/heads/{branch}"), &new, tip],
            )
            .0
            != 0
        {
            // (only from the commit the tree was merged on)
            self.book.tx(|c| {
                c.execute(
                    "UPDATE pieces SET state = 'checking' WHERE job = ? AND id = ? AND state = 'merging'",
                    params![jid, s(p, "id")],
                )?;
                Ok(())
            })?;
            self._clean(j, &trunk, tip);
            self._end(
                jid,
                "failed",
                &format!(
                    "the branch {branch} was moved by something other than this team: nothing more is brought in"
                ),
            )?;
            return Ok(false);
        }
        *tip = new.clone(); // (from here on the branch stands on the new commit, whatever goes wrong after)
        self.book.tx(|c| {
            c.execute(
                "UPDATE pieces SET state = 'merged', note = '', at = ? WHERE job = ? AND id = ?",
                params![time(), jid, s(p, "id")],
            )?;
            c.execute("UPDATE jobs SET tip = ? WHERE id = ?", params![new, jid])?;
            self.log(
                c,
                jid,
                "merged",
                &format!("{} {}", s(p, "id"), s(p, "title")),
            )
        })?;
        self._rest(s(p, "by"))?;
        self._drop(j, s(p, "wt"), s(p, "branch"), false); // (its worktree is done with; its branch stays until the job is cleared)
        if !self._clean(j, &trunk, tip) {
            return lost();
        }
        Ok(true)
    }

    // ---------- the person's word on a job ----------

    /// A job ended by the person: its sessions are stopped, what is merged stays on the team's branch.
    pub fn stop(&self, jid: &str) -> Result<bool> {
        let Some(j) = self.job(jid)? else {
            return Ok(false);
        };
        if !LIVE.contains(&s(&j, "state")) {
            return Ok(false);
        }
        self._end(jid, "stopped", "stopped by the person")?;
        Ok(true)
    }

    // ---------- a team drafted for the person by a session (new in 0.49) ----------

    /// A team the session WHO asked for on the matter MATTER with the workflow WORKFLOW of the layer FROM (a project's
    /// own, or the person's own as the person never started a team with it: one no session starts), as `judge` found
    /// it would be made (J), drafted for the person at NOW: its id, and the draft it took the place of (the matter's
    /// open one, whoever asked for it), if there was one. A matter has one open draft at most.
    #[allow(clippy::too_many_arguments)]
    pub fn draft_put(
        &self,
        matter: &str,
        who: &str,
        workflow: &str,
        from: &str,
        why: &str,
        j: &Judged,
        now: f64,
    ) -> Result<(String, Option<Row>)> {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|e| raised("OSError", e.to_string()))?;
        let id = format!(
            "d-{}",
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        );
        let inputs: Map<String, Value> = j
            .given
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let was = self.book.tx(|c| {
            let was = one(
                c,
                "SELECT * FROM job_drafts WHERE matter = ? AND state = 'open' ORDER BY at DESC, rowid DESC LIMIT 1",
                [matter],
            )?;
            c.execute(
                "UPDATE job_drafts SET state = 'replaced', done = ? WHERE matter = ? AND state = 'open'",
                params![now, matter],
            )?;
            c.execute(
                "INSERT INTO job_drafts (id, matter, who, at, workflow, goal, n, check_, inputs, from_, why_, sum_) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id,
                    matter,
                    who,
                    now,
                    workflow,
                    j.goal,
                    j.n,
                    j.check,
                    Value::Object(inputs.clone()).to_string(),
                    match from {
                        "own" | "shipped" => from,
                        _ => "project",
                    },
                    why,
                    j.shown
                ],
            )?;
            Ok(was)
        })?;
        Ok((id, was.map(draft_said)))
    }

    /// The draft ID, as it is kept (its inputs an object, its check as `check`).
    pub fn draft(&self, id: &str) -> Result<Option<Row>> {
        let got = self
            .book
            .read(|c| one(c, "SELECT * FROM job_drafts WHERE id = ?", [id]))?;
        Ok(got.map(draft_said))
    }

    /// The open draft of the matter MATTER (the newest, should there be more), or None.
    pub fn draft_open(&self, matter: &str) -> Result<Option<Row>> {
        let got = self.book.read(|c| {
            one(
                c,
                "SELECT * FROM job_drafts WHERE matter = ? AND state = 'open' ORDER BY at DESC, rowid DESC LIMIT 1",
                [matter],
            )
        })?;
        Ok(got.map(draft_said))
    }

    /// The draft the team TEAM was started from, or None.
    pub fn drafted_for(&self, team: &str) -> Result<Option<Row>> {
        if team.is_empty() {
            return Ok(None);
        }
        let got = self
            .book
            .read(|c| one(c, "SELECT * FROM job_drafts WHERE team = ?", [team]))?;
        Ok(got.map(draft_said))
    }

    /// The open draft ID set to STATE (`started`, with the team TEAM; `dropped`) at NOW: whether it was open.
    pub fn draft_set(&self, id: &str, state: &str, team: &str, now: f64) -> Result<bool> {
        self.book.tx(|c| {
            Ok(c.execute(
                "UPDATE job_drafts SET state = ?, team = ?, done = ? WHERE id = ? AND state = 'open'",
                params![state, team, now, id],
            )? > 0)
        })
    }

    /// Whether the person let sessions use a workflow reading as what the sum SUM is of (`flows::sum`: the file and the
    /// text of its skills): started a team from a session's draft of it that said why it was one, as it was drafted
    /// (`flows_seen`, `seen_put`). Their own start on the form, or the bot's step, lets nothing; a team tidied away
    /// still counts. A session starts a team with what is not all the program's own only as so.
    pub fn person_started(&self, sum: &str) -> Result<bool> {
        if sum.is_empty() {
            return Ok(false);
        }
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM flows_seen WHERE sum = ?",
                [sum],
                |r| r.get::<_, i64>(0),
            )? > 0)
        })
    }

    /// The workflow of the sum SUM let to sessions at NOW (`person_started`): the person started a team from a session's
    /// draft of it, as it was drafted.
    pub fn seen_put(&self, sum: &str, now: f64) -> Result<()> {
        if sum.is_empty() {
            return Ok(());
        }
        self.book.tx(|c| {
            c.execute(
                "INSERT OR IGNORE INTO flows_seen (sum, at) VALUES (?, ?)",
                params![sum, now],
            )?;
            Ok(())
        })
    }

    /// Whether the person has put a team on the matter MATTER with the check CHECK (from their form, or the bot's step
    /// they sent: either showed it to them): a check is a command the deck runs itself, and a session's is run only
    /// as one the person gave there before.
    pub fn person_checked(&self, matter: &str, check: &str) -> Result<bool> {
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM jobs j WHERE j.matter = ? AND j.check_ = ? AND NOT EXISTS (SELECT 1 FROM job_by b WHERE b.job = j.id)",
                [matter, check],
                |r| r.get::<_, i64>(0),
            )? > 0)
        })
    }

    /// Teams sessions asked for since SINCE, started or drafted: by the session WHO, and by all of them together.
    pub fn asked_since(&self, who: &str, since: f64) -> Result<(i64, i64)> {
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT (SELECT COUNT(*) FROM job_by WHERE who = ?1 AND at > ?2) + (SELECT COUNT(*) FROM job_drafts WHERE who = ?1 AND at > ?2), \
                        (SELECT COUNT(*) FROM job_by WHERE at > ?2) + (SELECT COUNT(*) FROM job_drafts WHERE at > ?2)",
                params![who, since],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
    }

    /// A job a session started, ended by the session WHO (`amail team stop`): as `stop`, and its end says who. False
    /// when it is not at work, or no session started it (one the person started is the person's to stop).
    pub fn stop_by(&self, jid: &str, who: &str) -> Result<bool> {
        let Some(j) = self.job(jid)? else {
            return Ok(false);
        };
        if !LIVE.contains(&s(&j, "state")) || self.started_by(jid)?.is_none() {
            return Ok(false);
        }
        self._end(
            jid,
            "stopped",
            &format!("stopped by the session {}", clip(who, 64)),
        )?;
        Ok(true)
    }

    /// What a team did, brought into the branch the job began from, at the person's word: (True, '') or (False, why
    /// not). Only the commit this module brought the team's branch to (what was committed there afterwards is not
    /// checked work); only forward; only while the main checkout is on that branch, with nothing uncommitted; and
    /// never over a file of the person's that git ignores.
    pub fn merge(&self, jid: &str) -> Result<(bool, String)> {
        let no = |why: &str| Ok((false, why.to_string()));
        let Some(j) = self.job(jid)? else {
            return no("state");
        };
        if s(&j, "state") != "done" || truthy(at(&j, "merged")) {
            return no("state");
        }
        let repo = s(&j, "repo");
        let (code, cur) = self.git(repo, &["symbolic-ref", "--short", "-q", "HEAD"]);
        if code != 0 || cur != s(&j, "onto") {
            return no("branch");
        }
        if !strip(
            &self
                .git(repo, &["status", "--porcelain", "--untracked-files=no"])
                .1,
        )
        .is_empty()
        {
            return no("dirty");
        }
        if self
            .git(repo, &["merge-base", "--is-ancestor", "HEAD", s(&j, "tip")])
            .0
            != 0
        {
            return no("moved");
        }
        let (code, out) = self.git(
            repo,
            &["merge", "--ff-only", "--no-overwrite-ignore", s(&j, "tip")],
        );
        if code != 0 {
            return Ok((false, clip(&out, 300)));
        }
        self.book.tx(|c| {
            c.execute(
                "UPDATE jobs SET merged = ?, at = ? WHERE id = ?",
                params![cur, time(), jid],
            )?;
            self.log(c, jid, &format!("merged into {cur}"), "")
        })?;
        Ok((true, String::new()))
    }

    /// A job that is over tidied away: its sessions ended, its own worktrees removed, its pieces' branches deleted
    /// (the team's branch too once its work is in the branch it began from). Its record stays.
    pub fn clear(&self, jid: &str) -> Result<bool> {
        let Some(j) = self.job(jid)? else {
            return Ok(false);
        };
        if LIVE.contains(&s(&j, "state")) {
            return Ok(false);
        }
        for sid in self.sessions(jid)?.keys() {
            self._rest(sid)?;
        }
        for p in pieces(&j) {
            if truthy(at(p, "branch")) {
                self._drop(&j, s(p, "wt"), s(p, "branch"), true);
            }
        }
        let branch = s(&j, "branch");
        let mut names = vec![format!("{branch}-plan")];
        names.extend((0..=int(at(&j, "round"))).map(|r| format!("{branch}-accept{r}")));
        for name in names {
            self._drop(&j, &self._path(&j, &name), &name, true);
        }
        self._drop(&j, &self._path(&j, branch), branch, false);
        if truthy(at(&j, "merged")) && !lexists(&self._path(&j, branch)) {
            self.git(s(&j, "repo"), &["branch", "-d", branch]);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_runs_white_space_and_control_characters_together_and_cuts_by_characters() {
        assert_eq!(clip("a\x00 title\x1bwith  it", 100), "a title with it");
        assert_eq!(clip("一二三四五", 4), "一二三…");
        assert_eq!(clip_v(&serde_json::json!(["a"]), 10), "['a']");
        assert_eq!(clip_v(&serde_json::json!(null), 10), "");
    }

    #[test]
    fn the_names_of_a_job_are_its_own_and_nothing_else() {
        for ok in [
            "team-0123abcd",
            "team-0123abcd-p1",
            "team-0123abcd-plan",
            "team-0123abcd-accept12",
        ] {
            assert!(NAME.is_match(ok), "{ok}");
        }
        for bad in [
            "team-0123abcd\n",
            "team-0123ABCD",
            "team-0123abcd-p12345",
            "x-team-0123abcd",
            "team-0123abcd-accept",
        ] {
            assert!(!NAME.is_match(bad), "{bad}");
        }
        assert!(ID.is_match("p12") && !ID.is_match("p1234") && !ID.is_match("p1\n"));
    }

    #[test]
    fn os_path_join_and_dirname_are_python_s() {
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!(join("/a/", "b"), "/a/b");
        assert_eq!(join("/a", "/b"), "/b");
        assert_eq!(join("", "b"), "b");
        assert_eq!(dirname("/a/b/c"), "/a/b");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(dirname("a"), "");
    }
}
