//! What the tests of the tasks and the queue (brief 16) share: a world of the test's own, named by the environment as
//! a trial deck's is; the smallest stand-ins of the parts these two call (the sessions with their workspaces and
//! projects, the summaries, a model, the matters, the sessions that last), which start nothing and type nowhere; and
//! the Python program run on the same made-up input, with what the two give made comparable.
//!
//! No test here asks a real model, starts an agent, runs Zellij, tmux or tailscale, or reads or writes anything of
//! the person's: HOME, the mailbox, the cache, the settings, the tasks' store, Claude Code's and Codex's folders are
//! all the test's own.

#![allow(dead_code)] // (each test binary uses its part)

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Done, Obj};
use sturnus_deck::web::Reply;

// ---------- the world of a test ----------

static SERIAL: Mutex<()> = Mutex::new(());

/// The folders of one test, and the lock that keeps the tests of a binary one at a time (they share the
/// environment). The folder goes with it.
pub struct World {
    pub dir: PathBuf,
    _tmp: tempfile::TempDir,
    _held: MutexGuard<'static, ()>,
}

impl World {
    pub fn p(&self, x: &str) -> String {
        self.dir.join(x).to_string_lossy().into_owned()
    }

    /// The environment a side of a cross test is run in: the same as this process has been given.
    pub fn env(&self) -> Vec<(&'static str, String)> {
        let mut env = vec![
            ("HOME", self.p("home")),
            ("AMAIL_HOME", self.p("mail")),
            ("STURNUS_CACHE", self.p("cache")),
            ("STURNUS_CONF", self.p("conf/config.json")),
            ("STURNUS_TASKS", self.p("state/tasks.db")),
            ("STURNUS_SESSIONS", self.p("state/sessions.db")),
            ("AMAIL_CLAUDE_SESSIONS", self.p("claude-sessions")),
            ("CODEX_HOME", self.p("home/.codex")),
            ("ZELLIJ_SOCKET_DIR", self.p("zellij")),
            ("TMUX_TMPDIR", self.p("tmux")),
            ("STURNUS_DRY", "1".into()),
            ("AMAIL_NAME", "tasks-test".into()),
            ("PATH", format!("{}:/usr/bin:/bin", self.p("standin-bin"))),
        ];
        if let Ok(t) = std::env::var("TMPDIR") {
            env.push(("TMPDIR", t));
        }
        env
    }
}

/// A world of its own for one test: every place the libraries and the Python find by the environment points into it.
pub fn world() -> World {
    let held = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::Builder::new()
        .prefix("sturnus-tasks-")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    for d in [
        "home/.codex",
        "home/.claude/projects",
        "mail",
        "cache",
        "conf",
        "state",
        "claude-sessions",
        "zellij",
        "tmux",
        "ws/app",
        "ws/lib",
        "ws/notes",
        "standin-bin",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    // (stand-ins for every program a slip could start: each fails and does nothing)
    for name in [
        "claude",
        "codex",
        "cursor-agent",
        "pi",
        "zellij",
        "tmux",
        "tailscale",
    ] {
        let f = dir.join("standin-bin").join(name);
        std::fs::write(
            &f,
            "#!/bin/sh\necho 'a stand-in: the tests reach no real program' >&2\nexit 1\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let w = World {
        dir,
        _tmp: tmp,
        _held: held,
    };
    // SAFETY: the tests of a binary hold SERIAL while they run, and none leaves a thread behind that reads the
    // environment.
    unsafe {
        for (k, v) in w.env() {
            if k != "TMPDIR" {
                std::env::set_var(k, v);
            }
        }
        for k in [
            "CLAUDE_CONFIG_DIR",
            "ZELLIJ",
            "ZELLIJ_SESSION_NAME",
            "ZELLIJ_PANE_ID",
            "TMUX",
            "TMUX_PANE",
            "STURNUS_LANG",
        ] {
            std::env::remove_var(k);
        }
    }
    sturnus_transcripts::forget();
    w
}

pub fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

/// `session(**kw)` of `tests/test_app.py`: a Claude Code session, idle in a Zellij pane.
pub fn session(over: Value) -> Obj {
    let mut s = obj(json!({
        "id": "claude:abc", "name": "work-1", "kind": "claude", "state": "idle", "since": 50, "at": 60,
        "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "title": "", "summary": "", "needs_you": "",
        "asks": [], "tool": null, "tool_at": null, "tool_end": null, "born": 10,
    }));
    s.extend(obj(over));
    s
}

/// What an action said: its line, or the `msg` of its data.
pub fn line(done: &Done) -> (bool, String) {
    match done {
        (ok, Reply::Msg(m)) => (*ok, m.clone()),
        (ok, Reply::Data(d)) => (
            *ok,
            d.get("msg")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        ),
    }
}

/// An action's answer as the page is given it: `{ok, msg}` or `{ok, **data}`.
pub fn answer(done: &Done) -> Value {
    match done {
        (ok, Reply::Msg(m)) => json!({"ok": ok, "msg": m}),
        (ok, Reply::Data(d)) => {
            let mut out = obj(json!({"ok": ok}));
            out.extend(d.clone());
            Value::Object(out)
        }
    }
}

// ---------- the workspace and its projects ----------

/// One workspace (`<world>/ws`) and the projects in it (`app`, `lib`): a folder in a project is on it, one elsewhere in
/// the workspace is on the workspace alone. The Python side of the cross tests is given the same (`Places` there).
pub struct Places {
    pub ws: String,
    pub projects: Vec<(String, String, String)>,
}

impl Places {
    pub fn new(w: &World) -> Places {
        let ws = w.p("ws");
        let projects = ["app", "lib"]
            .iter()
            .map(|n| {
                let path = format!("{ws}/{n}");
                (sturnus_mail::key_of("p", &path), n.to_string(), path)
            })
            .collect();
        Places { ws, projects }
    }

    pub fn wkey(&self) -> String {
        sturnus_mail::key_of("w", &self.ws)
    }

    pub fn pkey(&self, name: &str) -> String {
        self.projects
            .iter()
            .find(|p| p.1 == name)
            .map(|p| p.0.clone())
            .unwrap()
    }

    fn project(&self, p: &(String, String, String)) -> Obj {
        obj(json!({"key": p.0, "name": p.1, "path": p.2, "git": true, "workspace": self.ws}))
    }

    fn under(p: &str, top: &str) -> bool {
        p == top || p.starts_with(&format!("{top}/"))
    }
}

impl api::Projects for Places {
    fn known(&self) -> Obj {
        self.projects
            .iter()
            .map(|p| (p.0.clone(), Value::Object(self.project(p))))
            .collect()
    }
    fn known_of(&self, key: &str) -> Option<Obj> {
        self.projects
            .iter()
            .find(|p| p.0 == key)
            .map(|p| self.project(p))
    }
    fn ws_channel(&self, wkey: &str) -> Option<Obj> {
        (wkey == self.wkey())
            .then(|| obj(json!({"key": wkey, "name": "ws", "path": self.ws, "kind": "workspace"})))
    }
    fn r#where(&self, p: &str) -> Obj {
        let project = self
            .projects
            .iter()
            .find(|x| Self::under(p, &x.2))
            .map(|x| Value::Object(self.project(x)))
            .unwrap_or(Value::Null);
        let ws = if Self::under(p, &self.ws) {
            json!(self.ws)
        } else {
            Value::Null
        };
        obj(json!({"project": project, "workspace": ws, "work": null, "branch": null}))
    }
    fn attribute(&self, s: &mut Obj) -> bool {
        let cwd = s
            .get("cwd")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(p) = self.projects.iter().find(|x| Self::under(&cwd, &x.2)) {
            s.insert("project".into(), p.0.clone().into());
        }
        if Self::under(&cwd, &self.ws) {
            s.insert("workspace".into(), self.wkey().into());
            return true;
        }
        false
    }
    fn workspace_paths(&self) -> Vec<String> {
        vec![self.ws.clone()]
    }
    fn holds_projects(&self, _p: &str) -> bool {
        false
    }
    fn places_clear(&self) {}
    fn settle(&self, _s: &mut Obj, _ws: &str, _how: &str) {}
    fn wpath(&self, wkey: &str) -> Option<String> {
        (wkey == self.wkey()).then(|| self.ws.clone())
    }
    fn facts_of(&self, _key: &str) -> Value {
        Value::Null
    }
    fn configured(&self) -> Vec<String> {
        vec![self.ws.clone()]
    }
    fn ever_has(&self, _ws: &str) -> bool {
        false
    }
    fn projects_in(&self, _ws: &str) -> Vec<Obj> {
        self.projects.iter().map(|p| self.project(p)).collect()
    }
    fn set_manual(&self, _sid: &str, _value: &str) {}
}

/// The Python's twin of `Places`, for the Python side of a cross test (`Places(ws, [(key, name, path)])`).
pub const PLACES_PY: &str = r#"
class Places:
    """The workspace and its projects the Rust side's stand-in has: the same rules, line for line."""

    def __init__(self, ws, projects):
        self.ws, self.projects = ws, [tuple(p) for p in projects]
        self.wkey = A.key_of('w', ws)
        self.known = {p[0]: self.project(p) for p in self.projects}

    def project(self, p):
        return {'key': p[0], 'name': p[1], 'path': p[2], 'git': True, 'workspace': self.ws}

    @staticmethod
    def under(p, top):
        return p == top or p.startswith(top + '/')

    def ws_channel(self, wkey):
        return {'key': wkey, 'name': 'ws', 'path': self.ws, 'kind': 'workspace'} if wkey == self.wkey else None

    def where(self, p):
        project = next((self.project(x) for x in self.projects if self.under(p, x[2])), None)
        return {'project': project, 'workspace': self.ws if self.under(p, self.ws) else None, 'work': None, 'branch': None}

    def attribute(self, s):
        cwd = s.get('cwd') if isinstance(s.get('cwd'), str) else ''
        p = next((x for x in self.projects if self.under(cwd, x[2])), None)
        if p:
            s['project'] = p[0]
        if self.under(cwd, self.ws):
            s['workspace'] = self.wkey
            return True
        return False
"#;

// ---------- the sessions' part ----------

/// The sessions' part as these two see it: the sessions of the page (the state's), all of the last collect
/// (`everyone`), the lines said on the page, the words the person had said to a session (`say`), and the state's keys
/// put at once.
pub struct Sessions {
    pub places: Arc<Places>,
    pub state: Mutex<Arc<Obj>>,
    pub everyone: Mutex<Arc<Vec<Obj>>>,
    pub notes: Mutex<Vec<(String, bool)>>,
    pub said: Mutex<Vec<Obj>>,
    /// What `say` answers: (ok, the answer's data), `{msg, how}` by default.
    pub say_answer: Mutex<(bool, Value)>,
    pub put: Mutex<Vec<Obj>>,
}

impl Sessions {
    pub fn new(places: Arc<Places>, sessions: Vec<Obj>) -> Arc<Sessions> {
        let s = Arc::new(Sessions {
            places,
            state: Mutex::new(Arc::new(Obj::new())),
            everyone: Mutex::new(Arc::new(Vec::new())),
            notes: Mutex::default(),
            said: Mutex::default(),
            say_answer: Mutex::new((true, json!({"msg": "已发给 work-1", "how": "type"}))),
            put: Mutex::default(),
        });
        s.set(sessions);
        s
    }

    /// The sessions of a collect: on the page and among everyone.
    pub fn set(&self, sessions: Vec<Obj>) {
        let mut state = (**self.state.lock().unwrap()).clone();
        state.insert(
            "sessions".into(),
            Value::Array(sessions.iter().cloned().map(Value::Object).collect()),
        );
        *self.state.lock().unwrap() = Arc::new(state);
        *self.everyone.lock().unwrap() = Arc::new(sessions);
    }

    pub fn notes(&self) -> Vec<(String, bool)> {
        self.notes.lock().unwrap().clone()
    }

    fn rows(&self) -> Vec<Obj> {
        self.state
            .lock()
            .unwrap()
            .get("sessions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_object().cloned())
            .collect()
    }
}

impl api::Sessions for Sessions {
    fn find(&self, sid: &str) -> Option<Obj> {
        self.rows().into_iter().find(|s| s["id"] == sid)
    }
    fn find_name(&self, name: &str) -> Option<Obj> {
        if name.is_empty() {
            return None;
        }
        self.rows()
            .into_iter()
            .find(|s| s["name"] == name && !py::truthy(s.get("unknown").unwrap_or(&Value::Null)))
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn say(&self, b: &Obj) -> anyhow::Result<Done> {
        self.said.lock().unwrap().push(b.clone());
        let (ok, data) = self.say_answer.lock().unwrap().clone();
        Ok(match data {
            Value::Object(d) => (ok, Reply::Data(d)),
            other => (ok, Reply::Msg(py::py_str(&other))),
        })
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        self.everyone.lock().unwrap().clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        self.state.lock().unwrap().clone()
    }
    fn state_put(&self, keys: Obj) {
        self.put.lock().unwrap().push(keys.clone());
        let mut state = (**self.state.lock().unwrap()).clone();
        state.extend(keys);
        *self.state.lock().unwrap() = Arc::new(state);
    }
    fn changed_notify(&self) {}
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, _marker: &str, _l: Obj) {}
    fn launched_kept(&self, _kid: &str) -> bool {
        false
    }
    fn pending_put(&self, _marker: &str, _name: &str) {}
    fn linking_put(&self, _marker: &str, _l: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        self.places.clone()
    }
    fn talk_all(&self) -> Vec<Obj> {
        Vec::new()
    }
}

// ---------- the summaries: what a model wrote of the sessions ----------

#[derive(Default)]
pub struct Sums {
    pub data: Mutex<Obj>,
    pub decisions: Mutex<Vec<Obj>>,
}

impl api::Sums for Sums {
    fn get(&self, sid: &str) -> Option<Obj> {
        self.data
            .lock()
            .unwrap()
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
    }
    fn data_len(&self) -> usize {
        self.data.lock().unwrap().len()
    }
    fn open_asks(&self, _sid: &str) -> Vec<Obj> {
        Vec::new()
    }
    fn ticked(&self, _sid: &str, _since: f64) -> Vec<Obj> {
        Vec::new()
    }
    fn decisions(&self) -> Arc<Vec<Obj>> {
        Arc::new(self.decisions.lock().unwrap().clone())
    }
    fn busy(&self) -> Option<String> {
        None
    }
    fn error(&self) -> String {
        String::new()
    }
}

#[derive(Default)]
pub struct Reports {
    pub data: Mutex<Obj>,
}

impl api::Reports for Reports {
    fn data(&self) -> Arc<Obj> {
        Arc::new(self.data.lock().unwrap().clone())
    }
    fn get(&self, sid: &str) -> Option<Obj> {
        self.data
            .lock()
            .unwrap()
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
    }
    fn asked(&self) -> Vec<String> {
        Vec::new()
    }
    fn busy(&self) -> Option<String> {
        None
    }
}

#[derive(Default)]
pub struct Summaries {
    pub sums: Arc<Sums>,
    pub reports: Arc<Reports>,
}

impl api::Summaries for Summaries {
    fn model_from(&self, _b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)> {
        anyhow::bail!("not asked of the summaries by the tasks or the queue")
    }
    fn models_view(&self) -> Obj {
        Obj::new()
    }
    fn review_cfg(&self) -> Obj {
        Obj::new()
    }
    fn voice_view(&self) -> Obj {
        Obj::new()
    }
    fn sums(&self) -> Arc<dyn api::Sums> {
        self.sums.clone()
    }
    fn reports(&self) -> Arc<dyn api::Reports> {
        self.reports.clone()
    }
    fn stories(&self) -> Arc<dyn api::Stories> {
        unreachable!("the tasks and the queue read no stories")
    }
    fn digests(&self) -> Arc<dyn api::Digests> {
        unreachable!("the tasks and the queue read no overviews")
    }
    fn reviews_brief(&self) -> Value {
        Value::Null
    }
}

// ---------- a model, which answers what it is told to ----------

/// A model in the Python's `S.ask_model`'s place: what it was asked (prompt, role), and its answers, one per asking
/// (an `Err` is what the Python's raises).
#[derive(Default)]
pub struct Model {
    pub asked: Mutex<Vec<(String, String)>>,
    pub answers: Mutex<VecDeque<anyhow::Result<String>>>,
    /// Run while the model is asked (a test has the person do something in that while).
    #[allow(clippy::type_complexity)]
    pub at_asking: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Model {
    pub fn answer(&self, a: anyhow::Result<String>) {
        self.answers.lock().unwrap().push_back(a);
    }

    pub fn asked(&self) -> Vec<(String, String)> {
        self.asked.lock().unwrap().clone()
    }
}

impl api::Model for Model {
    fn ask(&self, prompt: &str, role: &str, _how: &api::Ask) -> anyhow::Result<String> {
        self.asked
            .lock()
            .unwrap()
            .push((prompt.into(), role.into()));
        if let Some(f) = self.at_asking.lock().unwrap().as_ref() {
            f();
        }
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err(py::raise("RuntimeError", "no answer was set for this test")))
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

// ---------- the matters, told to read the tasks anew ----------

#[derive(Default)]
pub struct Matters {
    pub anew: Mutex<usize>,
}

impl api::Matters for Matters {
    fn matters_live(&self) -> Obj {
        Obj::new()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        Arc::new(Vec::new())
    }
    fn show_page(
        &self,
        _r: &Obj,
        _ss: Option<&Obj>,
        _now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        Ok(None)
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        unreachable!("the tasks read no record of matters")
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        Ok(Value::Null)
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn matters_tasks_anew(&self) {
        *self.anew.lock().unwrap() += 1;
    }
}

// ---------- the sessions that last: typing that reaches no terminal ----------

/// `kept` as the queue sees it: `type_in` keeps what it was asked to type, and where, and types it nowhere.
pub struct Kept {
    pub typed: Mutex<Vec<(Option<String>, String, bool)>>,
    /// What `type_in` answers.
    pub answer: Mutex<(bool, String)>,
    /// Run at the moment something is typed (a test looks at what is on disk just then).
    #[allow(clippy::type_complexity)]
    pub at_typing: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            typed: Mutex::default(),
            answer: Mutex::new((true, "已发给 work-1".into())),
            at_typing: Mutex::default(),
        }
    }
}

impl Kept {
    pub fn typed(&self) -> Vec<(Option<String>, String, bool)> {
        self.typed.lock().unwrap().clone()
    }
}

impl api::Kept for Kept {
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        unreachable!()
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        unreachable!()
    }
    fn kept_refresh(&self) -> anyhow::Result<()> {
        unreachable!()
    }
    fn kept_words(&self, _args: &[String]) -> String {
        unreachable!()
    }
    fn launch(
        &self,
        _kid: &str,
        _prompt: &str,
        _group: &str,
        _kind: &str,
        _force: bool,
    ) -> anyhow::Result<Done> {
        unreachable!()
    }
    fn new_session(&self, _b: &Obj) -> anyhow::Result<Done> {
        unreachable!()
    }
    fn rest_pass(&self, _now: Option<f64>) -> anyhow::Result<Vec<String>> {
        unreachable!()
    }
    fn stop(&self, _s: &Obj, _kid: Option<&str>, _why: &str) -> anyhow::Result<bool> {
        unreachable!()
    }
    fn type_in(&self, s: Option<&Obj>, text: &str, enter: bool) -> (bool, String) {
        let name = s.and_then(|s| s.get("name")).and_then(Value::as_str);
        self.typed
            .lock()
            .unwrap()
            .push((name.map(str::to_string), text.into(), enter));
        if let Some(f) = self.at_typing.lock().unwrap().as_ref() {
            f();
        }
        self.answer.lock().unwrap().clone()
    }
    fn kept_page(&self, _kid: &str) -> anyhow::Result<Option<Obj>> {
        unreachable!()
    }
    fn kept(&self) -> Arc<Obj> {
        unreachable!()
    }
    fn kept_of(&self, _kid: &str) -> Option<Obj> {
        unreachable!()
    }
}

// ---------- the Python program, run on the same input ----------

/// A file of this tree (its top).
pub fn here(name: &str) -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(name),
    )
    .unwrap()
}

/// A file of the Python program: under `reference/`.
pub fn reference(name: &str) -> PathBuf {
    here("reference").join(name)
}

/// The Python's SCRIPT run in DIR with ARGS, by python3 (3.9, as the person's machine has it), with only ENV for its
/// environment: what it printed. It loads `reference/sturnus` (its path is in `STURNUS_PY`).
pub fn python(dir: &Path, script: &str, args: &[&str], env: &[(&str, String)]) -> String {
    let file = dir.join("side.py");
    std::fs::write(&file, script).unwrap();
    let exe = if Path::new("/usr/bin/python3").exists() {
        "/usr/bin/python3"
    } else {
        "python3"
    };
    let mut cmd = Command::new(exe);
    cmd.args([
        "-I",
        "-c",
        "import sys; p = sys.argv[1]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
    ])
    .arg(&file)
    .args(args)
    .env_clear()
    .env("STURNUS_PY", reference("sturnus"))
    .env("LANG", "en_US.UTF-8");
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    // (under a heavy load macOS now and then ends a program as it is started: the kernel's log says "killed, exiting
    // with signal 9" of it, and it has written nothing. That is the machine, not the measure: it is started again)
    let mut tries = 0;
    let got = loop {
        let got = cmd
            .output()
            .expect("python3 is needed: the Python program is the measure");
        use std::os::unix::process::ExitStatusExt;
        let ended_at_start =
            got.status.signal() == Some(9) && got.stdout.is_empty() && got.stderr.is_empty();
        if !ended_at_start || tries == 2 {
            break got;
        }
        tries += 1;
        eprintln!("python3 was ended by the system as it started (signal 9): started again");
    };
    assert!(
        got.status.success(),
        "python3 failed ({:?}):\n{}\n{}",
        got.status,
        String::from_utf8_lossy(&got.stderr),
        String::from_utf8_lossy(&got.stdout)
    );
    String::from_utf8(got.stdout).unwrap()
}

static NEW_TASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bt-[0-9a-f]{6}\b").unwrap());
static NEW_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9a-f]{10}\z").unwrap());

/// What a side gave, made comparable with the other's: a time within ten minutes of now is "now" (the two sides run
/// a moment apart), a task's id made at random is named by the order it first shows up in (`t-new1`, …), and so is a
/// queued item's (`q-new1`, …). Ids the plan gave are left as they are.
pub fn comparable(v: &Value) -> Value {
    let now = sturnus_base::now();
    let mut tasks: Vec<String> = Vec::new();
    let mut items: Vec<String> = Vec::new();
    fn walk(v: &Value, now: f64, tasks: &mut Vec<String>, items: &mut Vec<String>) -> Value {
        match v {
            Value::Number(n) if n.is_f64() && (n.as_f64().unwrap() - now).abs() < 600.0 => {
                json!("now")
            }
            Value::String(s) if NEW_ITEM.is_match(s) => {
                if !items.contains(s) {
                    items.push(s.clone());
                }
                json!(format!(
                    "q-new{}",
                    items.iter().position(|x| x == s).unwrap() + 1
                ))
            }
            Value::String(s) => {
                let out = NEW_TASK.replace_all(s, |c: &regex::Captures| {
                    let id = c[0].to_string();
                    if !tasks.contains(&id) {
                        tasks.push(id.clone());
                    }
                    format!("t-new{}", tasks.iter().position(|x| *x == id).unwrap() + 1)
                });
                json!(out)
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| walk(x, now, tasks, items)).collect()),
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| (k.clone(), walk(x, now, tasks, items)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    walk(v, now, &mut tasks, &mut items)
}

/// Where a step meets a fault of the Python's put right in 0.45.1 (the Python is left as it was), its result on the
/// Python's side is levelled at exactly the places the step names, each with a comment `fixed in 0.45.1: …` beside
/// the step in its plan: `"drop"`, JSON pointers to items of a list the Python's side has and this side has not;
/// `"level"`, JSON pointers whose value is taken from this side's, which must differ there (else the level is not
/// needed). Every other place of the step is compared as ever.
pub fn level(step: &serde_json::Value, py: &mut serde_json::Value, rust: &serde_json::Value) {
    let pointers = |k: &str| -> Vec<String> {
        step.get(k)
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().map(|p| p.as_str().unwrap().to_string()).collect())
            .unwrap_or_default()
    };
    for p in pointers("drop") {
        let (list, i) = p.rsplit_once('/').unwrap();
        let list = py
            .pointer_mut(list)
            .and_then(serde_json::Value::as_array_mut)
            .unwrap_or_else(|| panic!("no list at {list} on the Python's side"));
        let i: usize = i.parse().unwrap();
        assert!(i < list.len(), "no item {p} on the Python's side");
        list.remove(i);
    }
    for p in pointers("level") {
        let r = rust
            .pointer(&p)
            .unwrap_or_else(|| panic!("nothing at {p} on this side"));
        let slot = py
            .pointer_mut(&p)
            .unwrap_or_else(|| panic!("nothing at {p} on the Python's side"));
        assert_ne!(&*slot, r, "levelled at {p}, where the two agree");
        *slot = r.clone();
    }
}

/// What two sides gave, step by step, made comparable first: each step's result as the JSON the Python writes of it.
/// (P16_SHOW=<folder>: both sides written there, to be read by a person.)
pub fn same(plan: &[Value], py_side: &str, rust_side: &[Value]) {
    let py_side = py::loads(py_side).unwrap();
    let mut py_side = comparable(&py_side);
    let rust_side = comparable(&json!(rust_side));
    for ((step, p), r) in plan
        .iter()
        .zip(py_side.as_array_mut().unwrap())
        .zip(rust_side.as_array().unwrap())
    {
        level(step, p, r);
    }
    if let Some(dir) = std::env::var_os("P16_SHOW") {
        let _ = std::fs::write(
            Path::new(&dir).join("python.json"),
            py::dumps(&py_side, py::json::INDENT2),
        );
        let _ = std::fs::write(
            Path::new(&dir).join("rust.json"),
            py::dumps(&rust_side, py::json::INDENT2),
        );
    }
    let (py_side, rust_side) = (py_side.as_array().unwrap(), rust_side.as_array().unwrap());
    assert_eq!(
        py_side.len(),
        plan.len(),
        "the Python went through every step"
    );
    assert_eq!(rust_side.len(), plan.len());
    let mut differ = vec![];
    for (i, step) in plan.iter().enumerate() {
        let (a, b) = (py::dumps(&py_side[i], true), py::dumps(&rust_side[i], true));
        if a != b {
            differ.push(format!(
                "step {i} {}:\n  python: {a}\n  rust:   {b}",
                py::dumps(step, true)
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} steps differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}
