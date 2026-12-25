//! The agents Sturnus can hand a piece of work to, behind one way of asking (a port of agents.py).
//!
//! A piece of work (a Job) is a prompt, the tools the agent may use for it, a model and a time limit. A runner is one way
//! of getting an agent to do it: Claude Code's command line, Codex's, or a model behind an OpenAI-compatible address
//! driven here. Every runner is given the deck's tools and none of its own: no shell, no files, no web, none of the
//! person's settings, hooks, skills or MCP servers. Tools are the deck's to define and to carry out (a Tool: name, what it
//! is for, what it takes, and the function that answers it); a runner only hands them over, by MCP to an agent's command
//! line (`sturnus agent-mcp`, a small server that asks the deck for each call: `mcp_serve`) or as functions to a model it
//! drives.
//!
//! Another agent is added as another runner: a type with `run(job)`, put in RUNNERS. Nothing here knows what the deck's
//! tools are for, or what the work is.

pub mod py;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use serde_json::{Map, Value, json};
use sturnus_base::{now, py_len, py_slice};

use crate::py::{
    dumps, isspace, newlines, or, os_error, py_repr, py_str, py_type, repr_str, secs, splitlines,
    strip, text, truthy,
};

pub const OUT_MAX: usize = 12000; // (characters of one tool's answer)

static NULL: Value = Value::Null;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a tool does with what it was asked (its arguments): the text it answers with.
pub type RunFn = Arc<dyn Fn(&Map<String, Value>) -> Result<String> + Send + Sync>;

/// One thing an agent may ask the deck: NAME, what it is for (ABOUT, as the agent is told), what it takes (PARAMS: a
/// JSON Schema's properties; REQUIRED: the names it cannot do without), and RUN(args) -> text.
#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub about: String,
    pub params: Value,
    pub required: Vec<String>,
    pub run: Option<RunFn>,
}

impl std::fmt::Debug for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tool")
            .field("name", &self.name)
            .field("about", &self.about)
            .field("params", &self.params)
            .field("required", &self.required)
            .finish_non_exhaustive()
    }
}

impl Tool {
    pub fn new(
        name: &str,
        about: &str,
        params: Value,
        required: &[&str],
        run: impl Fn(&Map<String, Value>) -> Result<String> + Send + Sync + 'static,
    ) -> Tool {
        Tool {
            name: name.into(),
            about: about.into(),
            params: or(&params, json!({})),
            required: required.iter().map(|s| s.to_string()).collect(),
            run: Some(Arc::new(run)),
        }
    }

    pub fn schema(&self) -> Value {
        let mut s =
            json!({"type": "object", "properties": self.params, "additionalProperties": false});
        if !self.required.is_empty() {
            s["required"] = json!(self.required);
        }
        s
    }

    pub fn spec(&self) -> Value {
        json!({"name": self.name, "description": self.about, "inputSchema": self.schema()})
    }
}

/// A piece of work for an agent: PROMPT; TOOLS (a list of Tool); MODEL (the runner's own name for it, or '' for its
/// default); TIMEOUT in seconds; STEPS, the most tool calls it may make; KEY and URL for a model behind an address.
#[derive(Clone, Debug)]
pub struct Job {
    pub prompt: String,
    pub tools: Vec<Tool>,
    pub model: String,
    pub timeout: f64,
    pub steps: i64,
    pub key: String,
    pub url: String,
}

impl Job {
    /// A job with the Python's defaults: no model of its own, 150 seconds, 10 calls, no key, no address.
    pub fn new(prompt: &str, tools: Vec<Tool>) -> Job {
        Job {
            prompt: prompt.into(),
            tools,
            model: String::new(),
            timeout: 150.0,
            steps: 10,
            key: String::new(),
            url: String::new(),
        }
    }
}

/// One call a job's agent made: the tool, what it was asked, when, and what it answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub tool: String,
    pub args: Map<String, Value>,
    pub at: f64,
    pub out: String,
}

impl Step {
    /// As the Python keeps it: `{"tool", "args", "at", "out"}`.
    pub fn to_value(&self) -> Value {
        json!({"tool": self.tool, "args": self.args, "at": self.at, "out": self.out})
    }
}

/// A job under way: when it was opened, its tools (by name, the last of one name in the first one's place), the most
/// calls it may make, and the calls made.
pub struct Opened {
    pub at: f64,
    pub tools: Vec<Tool>,
    pub most: i64,
    pub steps: Vec<Arc<Mutex<Step>>>,
}

/// The jobs under way: a token each, which lets that job's tools, and no others, be asked of the deck while it runs;
/// and every call made, with what it was asked and what it answered. A token is good for one job and a few minutes.
pub struct Runs {
    pub life: f64,
    pub runs: Mutex<HashMap<String, Opened>>,
}

impl Default for Runs {
    fn default() -> Self {
        Runs::new(300.0)
    }
}

/// The words of a panic, as far as it gave any.
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

/// `type(e).__name__` of a tool's failure, as far as it can be told (the agent is told `failed: NAME: words`): the
/// class the tool said the Python would have raised (`py::raise`; a tool of the deck's names an error of its record
/// so), an error of the system the OSError its number makes it, JSON that could not be read a JSONDecodeError;
/// anything else Exception.
fn kind_of(e: &anyhow::Error) -> String {
    use sturnus_base::py;
    if let Some(r) = e.chain().find_map(|c| c.downcast_ref::<py::Raised>()) {
        return r.kind.clone();
    }
    if let Some(io) = e.chain().find_map(|c| c.downcast_ref::<std::io::Error>()) {
        return py::os_error_kind(io).into();
    }
    if e.downcast_ref::<serde_json::Error>().is_some() {
        return "JSONDecodeError".into();
    }
    "Exception".into()
}

impl Runs {
    pub fn new(life: f64) -> Runs {
        Runs {
            life,
            runs: Mutex::new(HashMap::new()),
        }
    }

    pub fn open(&self, job: &Job) -> Result<String> {
        let mut b = [0u8; 18];
        getrandom::fill(&mut b).map_err(|e| anyhow!("no random bytes: {e}"))?;
        let tok: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let mut runs = lock(&self.runs);
        let now = now();
        runs.retain(|_, v| now - v.at <= self.life);
        let mut tools: Vec<Tool> = Vec::new();
        for t in &job.tools {
            match tools.iter_mut().find(|x| x.name == t.name) {
                Some(x) => *x = t.clone(),
                None => tools.push(t.clone()),
            }
        }
        runs.insert(
            tok.clone(),
            Opened {
                at: now,
                tools,
                most: job.steps,
                steps: Vec::new(),
            },
        );
        Ok(tok)
    }

    pub fn tools(&self, tok: &str) -> Option<Vec<Tool>> {
        let runs = lock(&self.runs);
        let r = runs.get(tok)?;
        (now() - r.at <= self.life).then(|| r.tools.clone())
    }

    /// A call of a job's tool: (whether it was its to make, the answer). Past the job's most, it is refused. NAME and
    /// ARGS as they came (the deck passes on what the agent sent).
    pub fn call(&self, tok: &str, name: &Value, args: &Value) -> (bool, String) {
        let (t, step) = {
            let mut runs = lock(&self.runs);
            let Some(r) = runs.get_mut(tok).filter(|r| now() - r.at <= self.life) else {
                return (false, "this job is over".into());
            };
            let key = text(name);
            let Some(t) = r.tools.iter().find(|t| t.name == key).cloned() else {
                return (false, format!("no tool {} here", py_repr(name)));
            };
            if r.steps.len() as i64 >= r.most {
                return (false, "no more calls: answer with what you have".into());
            }
            let step = Arc::new(Mutex::new(Step {
                tool: t.name.clone(),
                args: args.as_object().cloned().unwrap_or_default(),
                at: now(),
                out: String::new(),
            }));
            r.steps.push(step.clone());
            (t, step)
        };
        let args = lock(&step).args.clone();
        let got = catch_unwind(AssertUnwindSafe(|| match &t.run {
            Some(f) => f(&args),
            None => Err(anyhow!("'NoneType' object is not callable")),
        }));
        // (a tool that failed says so to the agent, which may try another way)
        let out = match got {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                let kind = if t.run.is_none() {
                    "TypeError".to_string()
                } else {
                    kind_of(&e)
                };
                let said = sturnus_base::py::str_of(&e);
                py_slice(&format!("failed: {kind}: {said}"), 0, 300).to_string()
            }
            Err(p) => py_slice(&format!("failed: panic: {}", panic_text(&*p)), 0, 300).to_string(),
        };
        let out = py_slice(&out, 0, OUT_MAX).to_string();
        lock(&step).out = out.clone();
        (true, out)
    }

    pub fn close(&self, tok: &str) -> Vec<Step> {
        let r = lock(&self.runs).remove(tok);
        r.map(|r| r.steps.iter().map(|s| lock(s).clone()).collect())
            .unwrap_or_default()
    }
}

/// The environment an agent's command line is started with: this one, less what would bill it to a key or let
/// amail's hooks take it for a session.
pub fn plain_env(more: Option<&[(String, String)]>) -> Vec<(OsString, OsString)> {
    const OFF: [&str; 4] = [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_BASE_URL",
        "OPENAI_API_KEY",
        "OPENAI_BASE_URL",
    ];
    let mut env: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| !OFF.iter().any(|o| k == o))
        .collect();
    let mut set = |k: &str, v: &str| match env.iter_mut().find(|(a, _)| a == k) {
        Some(x) => x.1 = v.into(),
        None => env.push((k.into(), v.into())),
    };
    set("AMAIL_SKIP", "1");
    for (k, v) in more.unwrap_or_default() {
        set(k, v);
    }
    env
}

/// The environment Claude Code is started with to use the connections of the person's account: `plain_env`, signed in
/// as the person's own sessions are. (A sign-in handed on in the environment is no account's: it has no connections.
/// And what a session of the person's tells the programs it starts is not for this one.)
pub fn account_env(more: Option<&[(String, String)]>) -> Vec<(OsString, OsString)> {
    let more = more.unwrap_or_default();
    let mut env = plain_env(None);
    env.retain(|(k, _)| {
        let k = k.to_string_lossy();
        let session = k == "CLAUDECODE" || k.starts_with("CLAUDE_CODE_");
        !(session || k == "ANTHROPIC_AUTH_TOKEN" || more.iter().any(|(m, _)| *m == k))
    });
    env.extend(more.iter().map(|(k, v)| (k.into(), v.into())));
    env
}

/// When TIMEOUT seconds from now will be (None: never, for a time too long to count).
fn deadline(timeout: f64) -> Option<Instant> {
    Duration::try_from_secs_f64(timeout.max(0.0))
        .ok()
        .and_then(|d| Instant::now().checked_add(d))
}

fn left(end: Option<Instant>) -> Duration {
    end.map_or(Duration::MAX, |e| {
        e.saturating_duration_since(Instant::now())
    })
}

/// How long a program past its time is given to stop once asked (SIGTERM), before it and its group are ended for good
/// (SIGKILL); and how long its end is then waited for.
pub const STOP_GRACE: Duration = Duration::from_secs(5);
pub const KILL_GRACE: Duration = Duration::from_secs(2);

/// A program's exit as Python's `returncode` has it: its code, or minus the signal that ended it.
pub fn returncode(s: std::process::ExitStatus) -> i32 {
    s.code().unwrap_or_else(|| -s.signal().unwrap_or(0))
}

thread_local! {
    /// For tests: the runs begun on this thread go as on a system that refuses to watch a program's end without
    /// taking its exit.
    #[doc(hidden)]
    pub static NO_WATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Waits until the program PID, a child of this process, has ended, and leaves its exit to be taken (`waitid` with
/// `WNOWAIT`). While its exit is not taken the system gives its number to no other program, and to no other group:
/// a signal to its group reaches nothing that is not its own. Whether it was seen to end: where the system refuses
/// the watching (REFUSED stands for that in tests), it was not, and nothing is known of it.
fn ended_not_taken(pid: i32, refused: bool) -> bool {
    if refused {
        return false;
    }
    loop {
        // SAFETY: waitid writes what it found into INFO, which is this frame's and zeroed; PID is a child of this
        // process, and nothing of it is taken.
        let r = unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        if r == 0 {
            return true;
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return false;
        }
    }
}

/// The exit of a program whose end cannot be watched, asked for every few moments until END: none when END came
/// first. (Its exit is taken by this thread alone, so that until then its number is its own.)
fn asked_until(
    child: &mut std::process::Child,
    end: Option<Instant>,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let rest = left(end);
        if rest.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(rest.min(Duration::from_millis(20)));
    }
}

/// An agent's command line run to its end, the prompt on its input: its output lines, also where it failed and said
/// something. One that takes longer than TIMEOUT is stopped, with all it started.
pub fn run_cli(
    argv: &[String],
    text: &str,
    env: &[(OsString, OsString)],
    cwd: &Path,
    timeout: f64,
) -> Result<Vec<String>> {
    let (code, out, err) = run_to_end(argv, text, env, cwd, timeout)?;
    if code != 0 && strip(&out).is_empty() {
        bail!(why_ended(code, &err));
    }
    Ok(splitlines(&out).into_iter().map(String::from).collect())
}

/// As `run_cli`, for a program whose exit alone says whether it did what it was started for.
pub fn run_well(
    argv: &[String],
    env: &[(OsString, OsString)],
    cwd: &Path,
    timeout: f64,
) -> Result<()> {
    let (code, _, err) = run_to_end(argv, "", env, cwd, timeout)?;
    if code != 0 {
        bail!(why_ended(code, &err));
    }
    Ok(())
}

/// Why a program that ended with CODE did, by the end of its error output ERR.
fn why_ended(code: i32, err: &str) -> String {
    let words = err
        .split(isspace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let n = py_len(&words);
    let tail = py_slice(&words, n.saturating_sub(240), n);
    if tail.is_empty() {
        format!("exit {code}")
    } else {
        tail.to_string()
    }
}

/// A program run to its end, TEXT on its input: how it ended (`returncode`), its output, its error output.
fn run_to_end(
    argv: &[String],
    text: &str,
    env: &[(OsString, OsString)],
    cwd: &Path,
    timeout: f64,
) -> Result<(i32, String, String)> {
    let Some(prog) = argv.first() else {
        bail!("no program to run");
    };
    let mut cmd = Command::new(prog);
    cmd.args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)));
    // SAFETY: setsid is async-signal-safe; it puts the program in a session and process group of its own, as
    // Popen(start_new_session=True) does, so that all it starts can be stopped with it.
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
            let name = if cwd.is_dir() {
                prog.clone()
            } else {
                cwd.to_string_lossy().into_owned()
            };
            bail!(os_error(&e, Some(&name)));
        }
    };
    let pid = child.id() as i32;
    let input = text.as_bytes().to_vec();
    let stdin = child.stdin.take();
    std::thread::spawn(move || {
        if let Some(mut i) = stdin {
            let _ = i.write_all(&input); // (one that ends without reading it all: what it read is what it got)
        }
    });
    let (tx, rx) = mpsc::channel::<(u8, Vec<u8>)>();
    for (which, pipe) in [
        (
            1u8,
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        ),
        (
            2u8,
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        ),
    ] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut b);
            }
            let _ = tx.send((which, b));
        });
    }
    drop(tx);
    // (its end is watched for by a thread, and its exit taken here, after the last signal to its group has gone: see
    // `ended_not_taken`. Fixed in 0.45.1, found by the review of the fix round: the thread took the exit at once.
    // What the thread sends: whether it saw the end. Where the system refuses the watching it says no at once, and
    // the exit is asked for from here, every few moments: no signal goes to a number that may no longer be the
    // program's, and this thread waits no longer than its time)
    let (wtx, wrx) = mpsc::channel::<bool>();
    let refused = NO_WATCH.with(std::cell::Cell::get);
    std::thread::spawn(move || {
        let _ = wtx.send(ended_not_taken(pid, refused));
    });
    let end = deadline(timeout);
    let (mut out, mut err) = (None, None);
    let mut late = false;
    while out.is_none() || err.is_none() {
        match rx.recv_timeout(left(end)) {
            Ok((1, b)) => out = Some(b),
            Ok((_, b)) => err = Some(b),
            Err(RecvTimeoutError::Timeout) => {
                late = true;
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = if late {
        None
    } else {
        match wrx.recv_timeout(left(end)) {
            Ok(true) => Some(child.wait()),
            Ok(false) => match asked_until(&mut child, end) {
                Ok(Some(status)) => Some(Ok(status)),
                Ok(None) => {
                    late = true;
                    None
                }
                Err(e) => Some(Err(e)),
            },
            Err(_) => {
                late = true;
                None
            }
        }
    };
    if late {
        // (asked to stop, the program and all it started in its group; given a few seconds; then ended for good,
        // whatever of the group is left. The wait always ends: what left the group and holds its output open cannot be
        // reached from here, and is not waited for past the last few seconds. fixed in 0.45.1: the Python waits
        // with no limit after asking, so one that ignored the request held the deck's thread for good)
        let mut ended = false;
        // (whether all of it is over: the program waited for, and both of its outputs read to their ends)
        let mut wait_until = |end: Instant| -> bool {
            while out.is_none() || err.is_none() {
                match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok((1, b)) => out = Some(b),
                    Ok((_, b)) => err = Some(b),
                    Err(RecvTimeoutError::Timeout) => return false,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            if !ended {
                // (seen to end. One whose end cannot be watched is not known to have ended: it is given its whole
                // time, and its exit is taken after, by a thread of its own)
                ended = matches!(
                    wrx.recv_timeout(end.saturating_duration_since(Instant::now())),
                    Ok(true)
                );
            }
            ended && out.is_some() && err.is_some()
        };
        // SAFETY: killpg sends a signal to the group the program leads; nothing of this process is touched.
        unsafe {
            libc::killpg(pid, libc::SIGTERM);
        }
        // (once all of it is over nothing more is sent. Until its exit is taken, below, its number is its own, and
        // so is its group's: whatever of the group is left is what it started)
        if !wait_until(Instant::now() + STOP_GRACE) {
            // SAFETY: as above.
            unsafe {
                libc::killpg(pid, libc::SIGKILL);
            }
            wait_until(Instant::now() + KILL_GRACE);
        }
        // (its exit taken, now that no signal is still to go; one that has still not ended is waited for by a thread
        // of its own, so that nothing of it stays on the system's table)
        if ended {
            let _ = child.wait();
        } else {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        bail!("took longer than {} s", secs(timeout));
    }
    let code = returncode(status.ok_or_else(|| anyhow!("it was not waited for"))??);
    let out = newlines(&String::from_utf8_lossy(&out.unwrap_or_default()));
    let err = newlines(&String::from_utf8_lossy(&err.unwrap_or_default()));
    Ok((code, out, err))
}

/// The lines that are JSON objects, as objects; the rest passed over. (Read as json.loads reads them: a NaN in one is
/// None, not a reason to pass the line over.)
pub fn events(lines: &[String]) -> impl Iterator<Item = Map<String, Value>> + '_ {
    lines
        .iter()
        .filter_map(|line| match crate::py::loads(line) {
            Ok(Value::Object(e)) => Some(e),
            _ => None,
        })
}

/// How a runner is given the job's tools: the MCP server an agent's command line starts ({command, args, env}), or
/// the function that answers a call (name, arguments) for a model driven here.
pub enum Given<'a> {
    Mcp(&'a Value),
    Functions(&'a (dyn Fn(&str, &Map<String, Value>) -> String + 'a)),
}

/// One way of getting an agent to do a job. ID is what the settings keep; NAME is shown; VIA says how it is given
/// tools ('mcp' or 'functions').
pub trait Runner: Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn via(&self) -> &'static str {
        "mcp"
    }

    /// The agent's last answer, as text. GIVEN: the server that hands it the job's tools, or the function that answers
    /// them; ENV and CWD: what its command line is started with. Errs when it did not answer, or did something it was
    /// not given.
    fn run(
        &self,
        job: &Job,
        given: Given<'_>,
        env: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Result<String>;
}

pub struct ClaudeCode;

impl ClaudeCode {
    pub fn argv(&self, job: &Job, mcp: &Value) -> Vec<String> {
        let allowed = job
            .tools
            .iter()
            .map(|t| format!("mcp__sturnus__{}", t.name))
            .collect::<Vec<_>>()
            .join(",");
        let model = if job.model.is_empty() {
            "sonnet"
        } else {
            &job.model
        };
        let config = dumps(&json!({"mcpServers": {"sturnus": mcp}}), true);
        let allowed = if allowed.is_empty() { "none" } else { &allowed };
        let steps = (job.steps + 2).to_string();
        [
            "claude",
            "-p",
            "--model",
            model,
            "--no-session-persistence",
            "--mcp-config",
            &config,
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--disable-slash-commands",
            "--tools=",
            "--allowedTools",
            allowed,
            "--max-turns",
            &steps,
            "--output-format",
            "stream-json",
            "--verbose",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }

    /// The answer at the end of its stream, and the first tool it used that was not the deck's: (text, that or None).
    pub fn result(lines: &[String]) -> (String, Option<String>) {
        let (mut text, mut strayed) = (String::new(), None::<String>);
        for e in events(lines) {
            let ty = e.get("type").unwrap_or(&NULL);
            if ty == "assistant" {
                let content = match e.get("message") {
                    Some(Value::Object(m)) => m.get("content"),
                    _ => None,
                };
                for c in content.and_then(Value::as_array).into_iter().flatten() {
                    if let Value::Object(c) = c {
                        let name = c.get("name").unwrap_or(&NULL);
                        if c.get("type").is_some_and(|t| t == "tool_use")
                            && !crate::py::text(name).starts_with("mcp__sturnus__")
                            && strayed.as_deref().is_none_or(str::is_empty)
                        {
                            strayed = Some(py_str(name));
                        }
                    }
                }
            }
            if ty == "result" {
                text = e
                    .get("result")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            }
        }
        (text, strayed)
    }
}

impl Runner for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude"
    }
    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn run(
        &self,
        job: &Job,
        given: Given<'_>,
        env: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Result<String> {
        let Given::Mcp(mcp) = given else {
            bail!("Claude Code is given its tools by MCP");
        };
        let (text, strayed) = Self::result(&run_cli(
            &self.argv(job, mcp),
            &job.prompt,
            env,
            cwd,
            job.timeout,
        )?);
        // (a stray is one even when its name is empty. fixed in 0.45.1: the Python's `if strayed:` let that one by)
        if let Some(s) = strayed {
            bail!("it used a tool of its own ({s}): its answer was not taken");
        }
        if strip(&text).is_empty() {
            bail!("no answer");
        }
        Ok(text)
    }
}

pub struct Codex;

impl Codex {
    /// (its own tools, as `codex features list` names them)
    pub const OFF: [&str; 7] = [
        "shell_tool",
        "apps",
        "plugins",
        "hooks",
        "browser_use",
        "computer_use",
        "skill_search",
    ];

    pub fn argv(&self, job: &Job, mcp: &Value, out: &str) -> Vec<String> {
        let toml = |v: &Value| dumps(v, false); // (a JSON string, or list of strings, is a TOML one too)
        let env = format!(
            "{{{}}}",
            mcp.get("env")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(k, v)| format!("{k} = {}", toml(v)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut argv: Vec<String> = [
            "codex",
            "exec",
            "--ephemeral",
            "--skip-git-repo-check",
            "-s",
            "read-only",
            "--ignore-user-config",
            "--ignore-rules",
            "--color",
            "never",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        for f in Self::OFF {
            argv.extend(["--disable".into(), f.into()]);
        }
        argv.extend([
            "-c".into(),
            format!(
                "mcp_servers.sturnus.command={}",
                toml(mcp.get("command").unwrap_or(&NULL))
            ),
            "-c".into(),
            format!(
                "mcp_servers.sturnus.args={}",
                toml(mcp.get("args").unwrap_or(&NULL))
            ),
            "-c".into(),
            format!("mcp_servers.sturnus.env={env}"),
            "--json".into(),
            "-o".into(),
            out.into(),
        ]);
        if !job.model.is_empty() {
            argv.extend(["-m".into(), job.model.clone()]);
        }
        argv.push("-".into());
        argv
    }

    /// The first thing it did that was not thinking, talking or calling the deck's tools, or None.
    pub fn strayed(lines: &[String]) -> Option<String> {
        for e in events(lines) {
            let Some(Value::Object(item)) = e.get("item") else {
                continue;
            };
            let ty = item.get("type").unwrap_or(&NULL);
            let fine = ty.is_null()
                || ty.as_str().is_some_and(|t| {
                    [
                        "agent_message",
                        "reasoning",
                        "error",
                        "mcp_tool_call",
                        "todo_list",
                    ]
                    .contains(&t)
                });
            if !fine {
                return Some(py_str(ty));
            }
            let server = item.get("server").unwrap_or(&NULL);
            if ty == "mcp_tool_call" && !(server.is_null() || server == "sturnus") {
                return Some(format!("mcp:{}", py_str(server)));
            }
        }
        None
    }
}

/// `threading.get_ident()`: this thread's pthread handle as a number.
fn thread_ident() -> u64 {
    // SAFETY: pthread_self cannot fail.
    (unsafe { libc::pthread_self() }) as usize as u64
}

impl Runner for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }
    fn name(&self) -> &'static str {
        "Codex"
    }

    fn run(
        &self,
        job: &Job,
        given: Given<'_>,
        env: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Result<String> {
        let Given::Mcp(mcp) = given else {
            bail!("Codex is given its tools by MCP");
        };
        let out = cwd.join(format!(
            "codex-{}-{}.txt",
            std::process::id(),
            thread_ident()
        ));
        let got = (|| -> Result<String> {
            let lines = run_cli(
                &self.argv(job, mcp, &out.to_string_lossy()),
                &job.prompt,
                env,
                cwd,
                job.timeout,
            )?;
            // (an item of an empty type too. fixed in 0.45.1: the Python's `if strayed:` let that one by)
            if let Some(s) = Self::strayed(&lines) {
                bail!("it did something of its own ({s}): its answer was not taken");
            }
            Ok(match std::fs::read(&out) {
                Ok(b) => newlines(&String::from_utf8_lossy(&b)),
                Err(_) => String::new(),
            })
        })();
        let _ = std::fs::remove_file(&out);
        let text = got?;
        if strip(&text).is_empty() {
            bail!("no answer");
        }
        Ok(text)
    }
}

/// A call to an address that did not answer as asked: the name of the error Python's urllib raises for it, and its
/// words.
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub kind: &'static str,
    pub text: String,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Failed {}

fn failed(kind: &'static str, text: impl Into<String>) -> Failed {
    Failed {
        kind,
        text: text.into(),
    }
}

fn url_error(why: &str) -> Failed {
    failed("URLError", format!("<urlopen error {why}>"))
}

/// What urllib would have raised where ureq gives this.
fn failure(url: &str, e: ureq::Error) -> Failed {
    use std::io::ErrorKind as K;
    use ureq::Error as E;
    match e {
        E::StatusCode(c) => failed(
            "HTTPError",
            format!(
                "HTTP Error {c}: {}",
                ureq::http::StatusCode::from_u16(c)
                    .ok()
                    .and_then(|s| s.canonical_reason())
                    .unwrap_or("")
            ),
        ),
        E::Http(_) | E::BadUri(_) => {
            failed("ValueError", format!("unknown url type: {}", repr_str(url)))
        }
        E::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => url_error("timed out"),
        E::Timeout(_) => failed("TimeoutError", "timed out"),
        E::Io(io) => match io.kind() {
            K::ConnectionRefused
            | K::NotFound
            | K::AddrNotAvailable
            | K::NetworkUnreachable
            | K::HostUnreachable
            | K::PermissionDenied
            | K::AddrInUse => url_error(&os_error(&io, None)),
            K::TimedOut | K::WouldBlock => failed("TimeoutError", "timed out"),
            K::ConnectionReset => failed("ConnectionResetError", os_error(&io, None)),
            K::ConnectionAborted => failed("ConnectionAbortedError", os_error(&io, None)),
            K::BrokenPipe => failed("BrokenPipeError", os_error(&io, None)),
            K::UnexpectedEof => failed(
                "RemoteDisconnected",
                "Remote end closed connection without response",
            ),
            _ => failed("OSError", os_error(&io, None)),
        },
        E::HostNotFound => url_error("[Errno 8] nodename nor servname provided, or not known"),
        E::ConnectionFailed => url_error("[Errno 61] Connection refused"),
        E::Protocol(_) => failed(
            "RemoteDisconnected",
            "Remote end closed connection without response",
        ),
        other => url_error(&other.to_string()),
    }
}

/// Whom an outgoing https connection trusts: the authorities this machine trusts (the keychain's on macOS; on Linux
/// the system's certificate files, or `SSL_CERT_FILE` where it is set), as the Python trusted what its `ssl` found on
/// the machine. Not a list compiled into the program: where a network puts an authority of its own in the way (a
/// company's), the machine has been told to trust it, and a compiled list would refuse every address.
pub fn trust() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

/// A POST of BODY to URL with HEADERS, given TIMEOUT seconds for each part of it (connecting, sending, the answer's
/// head, its body): what came back. As urllib does, an answer of 400 or more is an error, and the body is read whole.
pub fn post(
    url: &str,
    body: &str,
    headers: &[(&str, &str)],
    timeout: f64,
) -> std::result::Result<Vec<u8>, Failed> {
    let t = Some(Duration::try_from_secs_f64(timeout.max(0.0)).unwrap_or(Duration::MAX));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(t)
        .timeout_send_request(t)
        .timeout_send_body(t)
        .timeout_recv_response(t)
        .timeout_recv_body(t)
        .http_status_as_error(true)
        .tls_config(trust())
        .build()
        .into();
    let mut req = agent.post(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut r = req.send(body).map_err(|e| failure(url, e))?;
    r.body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()
        .map_err(|e| failure(url, e))
}

/// `v[key]` as Python reads it, with Python's words when it cannot.
fn at<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
    match v {
        Value::Object(o) => o.get(key).ok_or_else(|| anyhow!(repr_str(key))),
        Value::Array(_) => bail!("list indices must be integers or slices, not str"),
        Value::String(_) => bail!("string indices must be integers"),
        other => bail!("'{}' object is not subscriptable", py_type(other)),
    }
}

/// `v[0]` as Python reads it.
fn first(v: &Value) -> Result<&Value> {
    match v {
        Value::Array(a) => a.first().ok_or_else(|| anyhow!("list index out of range")),
        Value::Object(_) => bail!("0"),
        Value::String(s) if s.is_empty() => bail!("string index out of range"),
        Value::String(_) => bail!("string indices must be integers"),
        other => bail!("'{}' object is not subscriptable", py_type(other)),
    }
}

/// `v.get(...)` asked of what is no dict.
fn no_get(v: &Value) -> anyhow::Error {
    anyhow!("'{}' object has no attribute 'get'", py_type(v))
}

/// A model behind an OpenAI-compatible address, driven here: given the job's tools as functions, each call it makes
/// is answered by the deck, until it answers in words or its calls run out.
pub struct OpenAICompatible;

impl Runner for OpenAICompatible {
    fn id(&self) -> &'static str {
        "api"
    }
    fn name(&self) -> &'static str {
        "API"
    }
    fn via(&self) -> &'static str {
        "functions"
    }

    fn run(
        &self,
        job: &Job,
        given: Given<'_>,
        _env: &[(OsString, OsString)],
        _cwd: &Path,
    ) -> Result<String> {
        let Given::Functions(call) = given else {
            bail!("a model behind an address is given its tools as functions");
        };
        let url = format!("{}/chat/completions", job.url.trim_end_matches('/'));
        let fns: Vec<Value> = job.tools.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.about, "parameters": t.schema()}})).collect();
        let (mut msgs, end) = (
            vec![json!({"role": "user", "content": job.prompt})],
            now() + job.timeout,
        );
        let auth = format!("Bearer {}", job.key);
        for i in 0..job.steps.saturating_add(1).max(0) {
            let mut body = json!({"model": job.model, "messages": msgs, "temperature": 0.2});
            if !fns.is_empty() && i < job.steps {
                body["tools"] = json!(fns);
                body["tool_choice"] = json!("auto");
            }
            let mut headers = vec![("Content-Type", "application/json")];
            if !job.key.is_empty() {
                headers.push(("Authorization", auth.as_str()));
            }
            let raw = post(&url, &dumps(&body, true), &headers, (end - now()).max(5.0))?;
            let got: Value = crate::py::loads_bytes(&raw)?; // (read as json.loads reads it: a NaN is None)
            let msg = at(first(at(&got, "choices")?)?, "message")?;
            let Value::Object(m) = msg else {
                return Err(no_get(msg));
            };
            let calls = m.get("tool_calls").unwrap_or(&NULL);
            if !truthy(calls) {
                return Ok(text(m.get("content").unwrap_or(&NULL)));
            }
            let Value::Array(list) = calls else {
                return Err(match calls {
                    Value::Object(_) | Value::String(_) => no_get(&json!("")),
                    other => anyhow!("'{}' object is not iterable", py_type(other)),
                });
            };
            msgs.push(json!({"role": "assistant", "content": or(m.get("content").unwrap_or(&NULL), ""), "tool_calls": calls}));
            for c in list {
                let Value::Object(c) = c else {
                    return Err(no_get(c));
                };
                let f = or(c.get("function").unwrap_or(&NULL), json!({}));
                let Value::Object(f) = &f else {
                    return Err(no_get(&f));
                };
                let raw = or(f.get("arguments").unwrap_or(&NULL), "{}");
                let args = match raw {
                    Value::String(s) => crate::py::loads(&s).unwrap_or(json!({})),
                    // (fixed in 0.45.1: arguments a model gives as an object already are taken as they are; the
                    // Python reads only text, and failed the job)
                    Value::Object(o) => Value::Object(o),
                    other => bail!(
                        "the JSON object must be str, bytes or bytearray, not {}",
                        py_type(&other)
                    ),
                };
                let args = args.as_object().cloned().unwrap_or_default();
                let out = call(&text(f.get("name").unwrap_or(&NULL)), &args);
                msgs.push(json!({"role": "tool", "tool_call_id": c.get("id").unwrap_or(&NULL), "content": out}));
            }
            if now() > end {
                break;
            }
        }
        bail!("no answer after its calls")
    }
}

pub static RUNNERS: [&dyn Runner; 3] = [&ClaudeCode, &Codex, &OpenAICompatible];

/// The runner of ID, as `RUNNERS.get(id)`.
pub fn runner_of(id: &str) -> Option<&'static dyn Runner> {
    RUNNERS.iter().copied().find(|r| r.id() == id)
}

/// The job's token, given back when the job ends however it ends.
struct Open<'a> {
    runs: &'a Runs,
    tok: String,
    open: bool,
}

impl Open<'_> {
    fn close(mut self) -> Vec<Step> {
        self.open = false;
        self.runs.close(&self.tok)
    }
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        if self.open {
            self.runs.close(&self.tok);
        }
    }
}

/// A job's token in a file that only this account reads, for as long as the job runs. An agent's command line
/// carries what its MCP server is started with, and a command line is read by every account of the machine (`ps`,
/// `/proc/<pid>/cmdline`): with the token there, as the Python has it, another account could ask the deck for the
/// job's tools while the job ran. So the command line names this file and the server reads it. Gone with the job.
struct Handed(PathBuf);

impl Handed {
    /// TOK in a file of its own in DIR (the folder the agent runs in, which is the deck's own).
    fn new(dir: &Path, tok: &str) -> Result<Handed> {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| anyhow!("no random bytes: {e}"))?;
        let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let path = dir.join(format!("job-{name}.token"));
        let path = std::path::absolute(&path).unwrap_or(path); // (the server is started in the agent's folder)
        // (made anew: never a file that was there, nor through a link set in its place; its mode from the start)
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| {
                anyhow!(
                    "the job's token could not be handed over: {}",
                    os_error(&e, Some(&path.to_string_lossy()))
                )
            })?;
        let kept = Handed(path);
        f.write_all(tok.as_bytes())
            .map_err(|e| anyhow!("the job's token could not be handed over: {e}"))?;
        Ok(kept)
    }
}

impl Drop for Handed {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// JOB done by the agent RUNNER ('claude', 'codex', 'api'): (its answer, the calls it made). Its tools are asked of
/// the deck at URL (an agent's command line) or of RUNS directly (a model driven here); HERE is the command line of
/// the MCP server an agent's command line starts (the program first: the deck gives `[its own path, "agent-mcp"]`).
/// CWD: the folder an agent's command line runs in, where the job's token is handed over (`Handed`).
pub fn run(
    runner: &str,
    job: &Job,
    runs: &Runs,
    url: &str,
    here: &[&str],
    cwd: &Path,
    env_more: Option<&[(String, String)]>,
) -> Result<(String, Vec<Step>)> {
    let Some(r) = runner_of(runner) else {
        bail!("no agent {}", repr_str(runner));
    };
    let tok = runs.open(job)?;
    let open = Open {
        runs,
        tok: tok.clone(),
        open: true,
    };
    let text = if r.via() == "functions" {
        let call = |name: &str, args: &Map<String, Value>| {
            runs.call(&tok, &json!(name), &Value::Object(args.clone()))
                .1
        };
        r.run(job, Given::Functions(&call), &[], cwd)
    } else {
        let handed = Handed::new(cwd, &tok)?;
        let mcp = json!({"command": here.first().copied().unwrap_or(""), "args": here.get(1..).unwrap_or_default(),
                         "env": {"STURNUS_AGENT_URL": url, "STURNUS_AGENT_TOKEN_FILE": handed.0.to_string_lossy()}});
        r.run(job, Given::Mcp(&mcp), &plain_env(env_more), cwd)
    };
    let steps = open.close();
    Ok((text?, steps))
}

// ---------- the MCP server an agent's command line starts: the job's tools, each call asked of the deck ----------

pub fn ask_deck(
    url: &str,
    token: &str,
    what: &str,
    body: &Value,
) -> std::result::Result<Value, Failed> {
    let raw = post(
        &format!("{}/api/agent/{what}", url.trim_end_matches('/')),
        &dumps(body, true),
        &[
            ("Content-Type", "application/json"),
            ("X-Deck", "1"),
            ("X-Sturnus-Agent", token),
        ],
        90.0,
    )?;
    serde_json::from_slice(&raw).map_err(|e| failed("JSONDecodeError", e.to_string()))
}

/// `sturnus agent-mcp` (the Python: `python3 agents.py mcp`): `mcp_serve` on this program's standard input and
/// output, asking the deck at STURNUS_AGENT_URL with the job's token: what the file STURNUS_AGENT_TOKEN_FILE names
/// holds (how the deck hands it over, `Handed`), else STURNUS_AGENT_TOKEN itself (the Python's way). What the
/// program exits with.
pub fn mcp_main() -> i32 {
    let url = std::env::var("STURNUS_AGENT_URL").unwrap_or_default();
    let token = match std::env::var_os("STURNUS_AGENT_TOKEN_FILE").filter(|p| !p.is_empty()) {
        // (a file that is gone: the job is over, and the deck says so to a token of no job)
        Some(p) => std::fs::read_to_string(p)
            .map(|t| t.trim().to_string())
            .unwrap_or_default(),
        None => std::env::var("STURNUS_AGENT_TOKEN").unwrap_or_default(),
    };
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    match mcp_serve(&url, &token, stdin.lock(), stdout.lock()) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// A job's tools, to an agent that speaks MCP over its standard input and output: which they are and each call are
/// asked of the deck at URL with the job's TOKEN. Ends with its input.
pub fn mcp_serve(
    url: &str,
    token: &str,
    rd: impl BufRead,
    mut wr: impl Write,
) -> std::io::Result<()> {
    let mut send = |o: Value| -> std::io::Result<()> {
        wr.write_all((dumps(&o, false) + "\n").as_bytes())?;
        wr.flush()
    };
    for line in rd.split(b'\n') {
        let line = line?;
        // (read as json.loads reads it)
        let Ok(Value::Object(m)) = crate::py::loads(&String::from_utf8_lossy(&line)) else {
            continue;
        };
        let Some(mid) = m.get("id").cloned() else {
            continue; // (a notice: nothing to answer)
        };
        let params = match m.get("params") {
            Some(Value::Object(p)) => p.clone(),
            _ => Map::new(),
        };
        let p = |k: &str| params.get(k).unwrap_or(&NULL);
        match m.get("method").and_then(Value::as_str) {
            Some("initialize") => send(
                json!({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": or(p("protocolVersion"), "2025-06-18"), "capabilities": {"tools": {}},
                                                                "serverInfo": {"name": "sturnus", "version": "1"}}}),
            )?,
            Some("ping") => send(json!({"jsonrpc": "2.0", "id": mid, "result": {}}))?,
            Some("tools/list") => {
                let tools = match ask_deck(url, token, "tools", &json!({})) {
                    Ok(Value::Object(j)) => or(j.get("tools").unwrap_or(&NULL), json!([])),
                    _ => json!([]),
                };
                send(json!({"jsonrpc": "2.0", "id": mid, "result": {"tools": tools}}))?
            }
            Some("tools/call") => {
                let name = text(p("name"));
                let args = match p("arguments") {
                    Value::Object(a) => Value::Object(a.clone()),
                    _ => json!({}),
                };
                let (text, bad) =
                    match ask_deck(url, token, "call", &json!({"name": name, "args": args})) {
                        Ok(Value::Object(j)) => (
                            text(j.get("text").unwrap_or(&NULL)),
                            !truthy(j.get("ok").unwrap_or(&NULL)),
                        ),
                        Ok(_) => ("the deck did not answer: AttributeError".into(), true),
                        Err(f) => (format!("the deck did not answer: {}", f.kind), true),
                    };
                send(
                    json!({"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": py_slice(&text, 0, OUT_MAX)}], "isError": bad}}),
                )?
            }
            _ => send(
                json!({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "no such method"}}),
            )?,
        }
    }
    Ok(())
}
