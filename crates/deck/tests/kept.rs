//! The sessions that last (the part `kept`). The Python's tests of it, ported under their own names
//! (`tests/test_app.py`: `Family` and `OwnSessions` for the records taken out, `Unreported` for what is unread, `Talk`
//! for what was said and its pictures, `Trial` for a deck that ends no process); the terminals it opens and closes,
//! its actions and its routes, in a world made up for the test; and its git helpers, its views and its handover gone
//! through by the Python and by this on the same made-up input.
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are: no test reads the person's
//! record, mailbox or conversations, starts an agent, or runs Zellij or tmux (the stand-in for `run()` starts
//! nothing), and none ends a process but one it started itself.

mod p13;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::kept::{self, Keep, With};
use sturnus_deck::web::Reply;
use sturnus_store::Book;
use sturnus_terms::{Env, Procs, Ran, Terms};

// ---------- the world of a test ----------

/// The folders of one test, the environment that names them (put back as it was when the test ends), and the lock
/// that keeps the tests of this file one at a time.
struct World {
    dir: PathBuf,
    _env: p13::EnvGuard,
    _tmp: tempfile::TempDir,
    _held: MutexGuard<'static, ()>,
}

/// The environment of a test's world, for this process and for the Python's.
fn env_of(dir: &Path) -> Vec<(&'static str, String)> {
    let p = |x: &str| dir.join(x).to_string_lossy().into_owned();
    vec![
        ("HOME", p("home")),
        ("AMAIL_HOME", p("mail")),
        ("STURNUS_CACHE", p("cache")),
        ("STURNUS_CONF", p("conf/config.json")),
        ("AMAIL_CLAUDE_SESSIONS", p("claude")),
        ("STURNUS_TASKS", p("state/tasks.db")),
        ("STURNUS_SESSIONS", p("state/sessions.db")),
        ("TMUX_TMPDIR", p("tm")),
        ("ZELLIJ_SOCKET_DIR", p("zj")),
        ("STURNUS_DRY", "1".into()),
        // (git: nobody's settings, a made-up author, one moment for every commit, and no repository above the test's
        // folders: they lie in this one's build folder)
        ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
        ("GIT_CONFIG_SYSTEM", "/dev/null".into()),
        ("GIT_CONFIG_NOSYSTEM", "1".into()),
        (
            "GIT_CEILING_DIRECTORIES",
            dir.to_string_lossy().into_owned(),
        ),
        ("GIT_AUTHOR_NAME", "A Tester".into()),
        ("GIT_AUTHOR_EMAIL", "tester@example.invalid".into()),
        ("GIT_COMMITTER_NAME", "A Tester".into()),
        ("GIT_COMMITTER_EMAIL", "tester@example.invalid".into()),
        ("GIT_AUTHOR_DATE", "2026-11-20T10:00:00Z".into()),
        ("GIT_COMMITTER_DATE", "2026-11-20T10:00:00Z".into()),
        // (the system's own folders: git, python3, sysctl; no agent, and on a Mac neither Zellij nor tmux)
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    ]
}

fn world() -> World {
    let held = p13::serial();
    let (tmp, dir) = p13::root("kept");
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let mut env = p13::EnvGuard::new();
    for (k, v) in env_of(&dir) {
        env.set(k, v);
    }
    for k in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "ZELLIJ",
        "ZELLIJ_SESSION_NAME",
        "ZELLIJ_PANE_ID",
        "TMUX",
        "TMUX_PANE",
        "AMAIL_NAME",
        "STURNUS_NEW",
        "STURNUS_SESSION",
        "SHELL",
    ] {
        env.unset(k);
    }
    World {
        dir,
        _env: env,
        _tmp: tmp,
        _held: held,
    }
}

impl World {
    fn p(&self, x: &str) -> String {
        self.dir.join(x).to_string_lossy().into_owned()
    }

    /// A folder of the world, made.
    fn folder(&self, x: &str) -> String {
        std::fs::create_dir_all(self.dir.join(x)).unwrap();
        self.p(x)
    }
}

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

/// The trial switch off for as long as the guard lives (the deck in use: what it ends and types goes to the
/// stand-ins this file gives it).
struct InUse;

impl InUse {
    fn new() -> InUse {
        // SAFETY: the test holds the file's lock, and no thread of it reads the environment meanwhile.
        unsafe { std::env::remove_var("STURNUS_DRY") };
        InUse
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { std::env::set_var("STURNUS_DRY", "1") };
    }
}

// ---------- a table of processes in place of the machine's ----------

#[derive(Clone, Default)]
struct P {
    pid: i64,
    comm: String,
    ppid: i64,
    start: f64,
    /// (its command line and environment: none unless a test gives them)
    args: Vec<String>,
    env: HashMap<String, String>,
}

fn proc(pid: i64, ppid: i64, start: f64) -> P {
    P {
        pid,
        comm: "claude".into(),
        ppid,
        start,
        ..P::default()
    }
}

#[derive(Default)]
struct Table(Mutex<Vec<P>>);

impl Table {
    fn find(&self, pid: i64) -> Option<P> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.pid == pid)
            .cloned()
    }

    fn end(&self, pid: i64) {
        self.0.lock().unwrap().retain(|p| p.pid != pid);
    }
}

impl Procs for Table {
    fn pids(&self) -> Vec<i64> {
        self.0.lock().unwrap().iter().map(|p| p.pid).collect()
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        self.find(pid).map(|p| (p.comm, p.ppid, p.start))
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        self.find(pid).map(|p| p.args).filter(|a| !a.is_empty())
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.find(pid).map(|p| p.env).unwrap_or_default()
    }
    fn proc_cwd(&self, _pid: i64) -> Option<String> {
        None
    }
    fn proc_exe(&self, _pid: i64) -> String {
        String::new()
    }
    fn proc_nfiles(&self, _pid: i64) -> Option<i64> {
        None
    }
    fn proc_nofile(&self, _pid: i64) -> Option<i64> {
        None
    }
    fn ancestors(&self, pid: Option<i64>) -> Vec<(i64, String)> {
        let (mut pid, mut out) = (pid.unwrap_or(0), Vec::new());
        while pid > 1 && out.len() < 30 {
            let Some(p) = self.find(pid) else { break };
            out.push((pid, p.comm.clone()));
            pid = p.ppid;
        }
        out
    }
    fn mac(&self) -> bool {
        cfg!(target_os = "macos")
    }
}

/// A process of the table that runs MARK's setup command (this program by its word, before it becomes the agent):
/// PID, under PPID; with WORD another word in its place (what the agent it became says, for one).
fn setup_proc(pid: i64, ppid: i64, mark: &str, word: &str) -> P {
    P {
        pid,
        comm: "sturnus".into(),
        ppid,
        start: 100.0,
        args: [
            "/opt/made-up/sturnus",
            word,
            "zh",
            "/x/setups/m",
            "npm ci",
            "claude",
        ]
        .map(String::from)
        .to_vec(),
        env: HashMap::from([("STURNUS_NEW".to_string(), mark.to_string())]),
    }
}

/// What `run()` was asked to run, in order.
type Asked = Arc<Mutex<Vec<Vec<String>>>>;

/// No Zellij and no tmux: every program fails.
fn nothing(_argv: &[String]) -> Ran {
    Ran::new(1, "", "")
}

/// A tmux that opens what it is asked to (pane %5) and answers nothing else.
fn tmux_opens(argv: &[String]) -> Ran {
    if argv.iter().any(|a| a == "new-session" || a == "new-window") {
        Ran::new(0, "%5\n", "")
    } else {
        Ran::new(1, "", "")
    }
}

// ---------- stand-ins for the other parts ----------

/// The projects: only told when the places are to be worked out anew.
#[derive(Default)]
struct Places(Mutex<usize>);

impl api::Projects for Places {
    fn known(&self) -> Obj {
        unimplemented!()
    }
    fn known_of(&self, _key: &str) -> Option<Obj> {
        unimplemented!()
    }
    fn ws_channel(&self, _wkey: &str) -> Option<Obj> {
        unimplemented!()
    }
    fn r#where(&self, _p: &str) -> Obj {
        unimplemented!()
    }
    fn attribute(&self, _s: &mut Obj) -> bool {
        unimplemented!()
    }
    fn workspace_paths(&self) -> Vec<String> {
        unimplemented!()
    }
    fn holds_projects(&self, _p: &str) -> bool {
        unimplemented!()
    }
    fn places_clear(&self) {
        *self.0.lock().unwrap() += 1;
    }
    fn settle(&self, _s: &mut Obj, _ws: &str, _how: &str) {
        unimplemented!()
    }
    fn wpath(&self, _wkey: &str) -> Option<String> {
        unimplemented!()
    }
    fn facts_of(&self, _key: &str) -> Value {
        unimplemented!()
    }
    fn configured(&self) -> Vec<String> {
        unimplemented!()
    }
    fn ever_has(&self, _ws: &str) -> bool {
        unimplemented!()
    }
    fn projects_in(&self, _ws: &str) -> Vec<Obj> {
        unimplemented!()
    }
    fn set_manual(&self, _sid: &str, _value: &str) {
        unimplemented!()
    }
}

/// The sessions' part: the rows and the state a test gives it, and what it was told.
#[derive(Default)]
struct Rows {
    everyone: Mutex<Arc<Vec<Obj>>>,
    state: Mutex<Arc<Obj>>,
    notes: Mutex<Vec<(String, bool)>>,
    launched: Mutex<Vec<(String, Obj)>>,
    pending: Mutex<Vec<(String, String)>>,
    linking: Mutex<Vec<(String, Obj)>>,
    places: Arc<Places>,
}

impl Rows {
    fn set(&self, rows: Vec<Obj>) {
        *self.everyone.lock().unwrap() = Arc::new(rows);
    }

    fn notes(&self) -> Vec<String> {
        self.notes
            .lock()
            .unwrap()
            .iter()
            .map(|(t, _)| t.clone())
            .collect()
    }
}

impl api::Sessions for Rows {
    fn find(&self, sid: &str) -> Option<Obj> {
        let rows = self.everyone.lock().unwrap().clone();
        rows.iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(sid))
            .cloned()
    }
    fn find_name(&self, name: &str) -> Option<Obj> {
        let rows = self.everyone.lock().unwrap().clone();
        rows.iter()
            .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
            .cloned()
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn say(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unimplemented!()
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        self.everyone.lock().unwrap().clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, sid: &str, fields: Obj) {
        let mut all = self.everyone.lock().unwrap();
        let mut rows = all.to_vec();
        for s in rows
            .iter_mut()
            .filter(|s| s.get("id").and_then(Value::as_str) == Some(sid))
        {
            s.extend(fields.clone());
        }
        *all = Arc::new(rows);
    }
    fn state(&self) -> Arc<Obj> {
        self.state.lock().unwrap().clone()
    }
    fn state_put(&self, keys: Obj) {
        let mut st = self.state.lock().unwrap();
        let mut now = (**st).clone();
        now.extend(keys);
        *st = Arc::new(now);
    }
    fn changed_notify(&self) {}
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, marker: &str, l: Obj) {
        self.launched.lock().unwrap().push((marker.into(), l));
    }
    fn launched_kept(&self, kid: &str) -> bool {
        let l = self.launched.lock().unwrap();
        l.iter()
            .any(|(_, l)| l.get("kept").and_then(Value::as_str) == Some(kid))
    }
    fn pending_put(&self, marker: &str, name: &str) {
        self.pending
            .lock()
            .unwrap()
            .push((marker.into(), name.into()));
    }
    fn linking_put(&self, marker: &str, l: Obj) {
        self.linking.lock().unwrap().push((marker.into(), l));
    }
    fn projects(&self) -> Arc<dyn api::Projects> {
        self.places.clone()
    }
    fn talk_all(&self) -> Vec<Obj> {
        Vec::new()
    }
}

struct NoAccounts;

impl api::Accounts for NoAccounts {
    fn accounts_view(&self, _now: f64) -> Obj {
        Obj::new()
    }
    fn agents_view(&self) -> Vec<Obj> {
        Vec::new()
    }
    fn meta_of(&self, _k: &Obj, _l: Option<&Obj>, _now: f64) -> Value {
        Value::Null
    }
    fn acct_confs_put(&self, _acct: &str, _conf: &str) {}
}

/// What was settled in each conversation (`self.stories.data`), as a test gives it.
#[derive(Default)]
struct Told(Mutex<Obj>);

impl api::Stories for Told {
    fn data(&self) -> Arc<Obj> {
        Arc::new(self.0.lock().unwrap().clone())
    }
    fn get(&self, sid: &str) -> Option<Obj> {
        self.0
            .lock()
            .unwrap()
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
    }
    fn asked(&self) -> Vec<String> {
        unimplemented!()
    }
    fn asked_add(&self, _sid: &str) {
        unimplemented!()
    }
    fn busy(&self) -> Option<String> {
        unimplemented!()
    }
    fn latest(&self, _n: usize) -> Vec<Obj> {
        unimplemented!()
    }
    fn view(&self, _sid: &str) -> Obj {
        unimplemented!()
    }
}

#[derive(Default)]
struct Summed(Arc<Told>);

impl api::Summaries for Summed {
    fn model_from(&self, _b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)> {
        unimplemented!()
    }
    fn models_view(&self) -> Obj {
        unimplemented!()
    }
    fn review_cfg(&self) -> Obj {
        unimplemented!()
    }
    fn voice_view(&self) -> Obj {
        unimplemented!()
    }
    fn sums(&self) -> Arc<dyn api::Sums> {
        unimplemented!()
    }
    fn reports(&self) -> Arc<dyn api::Reports> {
        unimplemented!()
    }
    fn stories(&self) -> Arc<dyn api::Stories> {
        self.0.clone()
    }
    fn digests(&self) -> Arc<dyn api::Digests> {
        unimplemented!()
    }
    fn reviews_brief(&self) -> Value {
        unimplemented!()
    }
}

/// The tasks' part: every folder is in the scope it was made with (or in none), and a task's brief is its title.
#[derive(Default)]
struct Jobs(Mutex<Option<(String, String)>>);

impl api::Tasks for Jobs {
    fn scope_at(&self, _folder: &str) -> Option<(String, String)> {
        self.0.lock().unwrap().clone()
    }
    fn scope_of(&self, _s: &Obj) -> Option<(String, String)> {
        unimplemented!()
    }
    fn task_brief(&self, t: &Obj) -> String {
        format!(
            "Do this: {}",
            t.get("title").and_then(Value::as_str).unwrap_or("?")
        )
    }
    fn tasks_tick(&self, _sessions: &[Obj]) -> Vec<Obj> {
        unimplemented!()
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn tasks_current(&self) -> Obj {
        unimplemented!()
    }
}

/// The phone's side: the prompt each session is at, as a test says.
#[derive(Default)]
struct AtPrompt(Mutex<String>);

impl api::Phone for AtPrompt {
    fn phone_prompt(&self, _s: &Obj) -> String {
        self.0.lock().unwrap().clone()
    }
}

// ---------- the part, made for a test ----------

struct Made {
    keep: Arc<Keep>,
    rows: Arc<Rows>,
    book: Arc<Book>,
    cfg: Arc<Config>,
    table: Arc<Table>,
    told: Arc<Told>,
    jobs: Arc<Jobs>,
    /// The processes it was asked to end.
    ended: Arc<Mutex<Vec<i64>>>,
    ran: Asked,
}

/// The part over a record at FILE, a table of processes and a `run()` that starts nothing and answers as RUN says.
fn made_at(file: &Path, table: Vec<P>, run: fn(&[String]) -> Ran) -> Made {
    let table = Arc::new(Table(Mutex::new(table)));
    let ran: Asked = Arc::default();
    let asked = ran.clone();
    let runner = move |argv: &[String], _timeout: u64, _env: Option<&Env>| {
        asked.lock().unwrap().push(argv.to_vec());
        run(argv)
    };
    let cache = sturnus_base::paths::cache();
    let terms: Arc<Terms> = Arc::new(
        sturnus_terms::setup(
            Arc::new(|| json!({})),
            &cache,
            cache.join("none.wasm"),
            "0.0.0",
        )
        .with_procs(table.clone())
        .with_run(Arc::new(runner)),
    );
    let (rows, told, jobs) = (
        Arc::new(Rows::default()),
        Arc::new(Told::default()),
        Arc::new(Jobs::default()),
    );
    let (book, cfg) = (
        Arc::new(Book::new(Some(file)).unwrap()),
        Arc::new(Config::load()),
    );
    let ended: Arc<Mutex<Vec<i64>>> = Arc::default();
    let (to_end, gone) = (ended.clone(), table.clone());
    let keep = Arc::new(Keep::new(With {
        cfg: cfg.clone(),
        terms,
        book: book.clone(),
        sessions: rows.clone(),
        accounts: Arc::new(NoAccounts),
        summaries: Arc::new(Summed(told.clone())),
        tasks: jobs.clone(),
        // (told to end, a process of the table is gone from it)
        kill: Arc::new(move |pid| {
            to_end.lock().unwrap().push(pid);
            gone.end(pid);
        }),
    }));
    Made {
        keep,
        rows,
        book,
        cfg,
        table,
        told,
        jobs,
        ended,
        ran,
    }
}

fn made(w: &World, table: Vec<P>, run: fn(&[String]) -> Ran) -> Made {
    made_at(&w.dir.join("state/sessions.db"), table, run)
}

/// What an action answered: whether it was done, and its words (a dict's `msg`).
fn line(done: anyhow::Result<(bool, Reply)>) -> (bool, String) {
    match done.unwrap() {
        (ok, Reply::Msg(m)) => (ok, m),
        (ok, Reply::Data(d)) => (
            ok,
            d.get("msg")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        ),
    }
}

/// What an action answered, as the page gets it: a dict, or its words.
fn answer(done: anyhow::Result<(bool, Reply)>) -> (bool, Value) {
    match done.unwrap() {
        (ok, Reply::Msg(m)) => (ok, Value::String(m)),
        (ok, Reply::Data(d)) => (ok, Value::Object(d)),
    }
}

fn act(m: &Made, what: &str, body: Value) -> (bool, String) {
    line(m.keep.act(what, &obj(body)))
}

/// A row as the Python's tests make one (`session(**kw)` of tests/test_app.py).
fn session(over: Value) -> Obj {
    let mut s = obj(json!({
        "id": "claude:abc", "name": "work-1", "kind": "claude", "state": "idle", "since": 50, "at": 60,
        "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "title": "", "summary": "", "needs_you": "", "asks": [],
        "tool": null, "tool_at": null, "tool_end": null, "born": 10,
    }));
    s.extend(obj(over));
    s
}

fn rows(v: &[Obj]) -> Vec<Value> {
    v.iter().cloned().map(Value::Object).collect()
}

fn names(book: &Book, prefix: &str) -> Vec<String> {
    let mut all: Vec<String> = book
        .all()
        .unwrap()
        .iter()
        .map(|k| {
            k["name"]
                .as_str()
                .unwrap()
                .strip_prefix(prefix)
                .unwrap()
                .to_string()
        })
        .collect();
    all.sort();
    all
}

fn ids(book: &Book, prefix: &str) -> HashMap<String, String> {
    book.all()
        .unwrap()
        .iter()
        .map(|k| {
            (
                k["name"]
                    .as_str()
                    .unwrap()
                    .strip_prefix(prefix)
                    .unwrap()
                    .to_string(),
                k["id"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

// ---------- the Python's tests ----------

/// class Unreported
#[test]
fn test_a_reply_is_unread_until_looked_at_and_not_while_it_works_or_stops_at_a_prompt() {
    let w = world();
    let (d, m) = (w.folder("d"), made(&w, vec![], nothing));
    let row = |over: Value| {
        let mut s = session(
            json!({"session": "c1", "pid": 500, "pid_at": 70, "transcript": format!("{d}/c1.jsonl"), "home": d, "cwd": d}),
        );
        s.extend(obj(over));
        s
    };
    let kid = m
        .book
        .bind(
            &rows(&[row(json!({"replied": 120}))]),
            Some(121.0),
            0.0,
            None,
        )
        .unwrap()["claude:abc"]
        .clone();
    let view = |mut s: Obj| {
        s.insert("kept".into(), kid.clone().into());
        let (kept, _) = m.keep.kept_view(&mut [s]).unwrap();
        kept.into_iter().find(|k| k["id"] == json!(kid)).unwrap()
    };
    assert_eq!(
        view(row(json!({"replied": 120})))["unseen"],
        json!(true),
        "its turn ended and the person has not looked"
    );
    let mut live = [row(json!({"replied": 120, "kept": kid}))];
    m.keep.kept_view(&mut live).unwrap();
    assert_eq!(
        live[0]["unseen"],
        json!(true),
        "its row says so too: the phone lists it"
    );
    assert_eq!(
        view(row(json!({"replied": 120, "state": "working"})))["unseen"],
        json!(false),
        "at work again: the next words are on their way"
    );
    assert_eq!(
        view(row(
            json!({"replied": 120, "state": "waiting", "prompting": true})
        ))["unseen"],
        json!(false),
        "at a prompt: that says more"
    );
    m.book.set(&kid, &json!({"seen": true})).unwrap();
    assert_eq!(
        view(row(json!({"replied": 120})))["unseen"],
        json!(false),
        "looked at"
    );
    let now = sturnus_base::now();
    m.book
        .bind(
            &rows(&[row(json!({"replied": now + 5.0}))]),
            Some(now + 6.0),
            0.0,
            None,
        )
        .unwrap();
    assert_eq!(
        view(row(json!({})))["unseen"],
        json!(true),
        "and its next reply is unread again"
    );
}

/// A terminal of its own, open now, for a record (the Python's tests write one into the record so).
fn open_terminal(book: &Book, kid: &str, origin: &str) {
    // (begun now, where the Python's test says 1: this part's own list is put together anew after a taking out, which
    // the Python's test leaves out, and a terminal from before the machine's start is closed at once there)
    let now = sturnus_base::now();
    book.tx(|c| {
        c.execute(
            "INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, pid, pid_at, began) VALUES (?, 1, '', '', '', '', ?, 1, 1, ?)",
            rusqlite::params![kid, origin, now],
        )?;
        Ok(())
    })
    .unwrap();
}

/// class Family
#[test]
fn test_records_made_of_such_threads_are_taken_out_and_no_other() {
    let w = world();
    let (d, m) = (w.folder("d"), made(&w, vec![], nothing));
    // (a thread's file, as far as its first line)
    let first_at = |file: String, payload: Value| {
        std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            json!({"type": "session_meta", "payload": payload}).to_string() + "\n",
        )
        .unwrap();
        file
    };
    let first = |name: &str, payload: Value| first_at(format!("{d}/{name}.jsonl"), payload);
    let own = first(
        "own",
        json!({"id": "T-own", "source": "vscode", "thread_source": "user", "cwd": d}),
    );
    let spawned = first(
        "spawned",
        json!({"id": "T-spawned", "source": {"subagent": {"thread_spawn": {"parent_thread_id": "T-own"}}}, "thread_source": "subagent", "cwd": d}),
    );
    // (a file found on disk by the thread's id: where Codex keeps its threads. The Python's test puts a function in
    // `transcript_of`'s place for it)
    first_at(
        w.p("home/.codex/sessions/2026/11/19/rollout-2026-11-19T10-00-00-T-late.jsonl"),
        json!({"id": "T-late", "source": "vscode", "thread_source": "user", "cwd": d}),
    );
    let conv = |name: &str, path: &str| json!({"kind": "codex", "conv": format!("T-{name}"), "path": path, "folder": d, "began": 1_700_000_000, "at": 1_700_000_400, "title": "", "name": format!("codex-{name}")});
    m.book
        .learn(
            &[
                conv("own", &own),
                conv("spawned", &spawned),
                conv("late", ""),
                conv("brief", ""),
                conv("brief2", ""),
                conv("named", ""),
                conv("renamed", ""),
                conv("pinned", ""),
                conv("said", ""),
                conv("open", ""),
            ],
            None,
        )
        .unwrap();
    let ids = ids(&m.book, "codex-");
    m.book
        .set(&ids["named"], &json!({"title": "the one I called so"}))
        .unwrap(); // (the person's word on it: kept)
    m.book
        .set(&ids["renamed"], &json!({"title": "codex-renamed"}))
        .unwrap(); // (called what it was called: no word of the person's)
    m.book
        .set(&ids["pinned"], &json!({"pinned": true}))
        .unwrap();
    // (a copy of what was said, its file gone since)
    m.book
        .say(
            &ids["said"],
            1,
            &format!("{d}/gone.jsonl"),
            10,
            &[json!({"who": "user", "text": "hello", "at": "2026-11-19T10:00:00.000Z"})],
            0,
            false,
        )
        .unwrap();
    open_terminal(&m.book, &ids["open"], "Codex"); // (one running now: a terminal of its own is open)
    assert_eq!(m.keep.subs_out().unwrap(), 4);
    assert_eq!(m.keep.subs_out().unwrap(), 0);
    assert_eq!(
        names(&m.book, "codex-"),
        ["late", "named", "open", "own", "pinned", "said"]
    );
    assert_eq!(m.rows.notes().len(), 1);
    m.book
        .learn(&[conv("brief", ""), conv("spawned", &spawned)], None)
        .unwrap(); // (taken out for good: not learned from disk again)
    assert_eq!(m.book.all().unwrap().len(), 6);
}

/// class OwnSessions
#[test]
fn test_records_made_of_such_runs_are_taken_out_and_no_other() {
    let w = world();
    let (d, m) = (w.folder("d"), made(&w, vec![], nothing));
    // (a conversation's file, as far as its first line)
    let first_at = |file: String, name: &str, entry: &str| {
        std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
        let l = json!({"type": "user", "entrypoint": entry, "cwd": d, "sessionId": format!("c-{name}"), "timestamp": "2026-11-28T10:00:00.000Z",
                       "message": {"role": "user", "content": "hello"}});
        std::fs::write(&file, l.to_string() + "\n").unwrap();
        file
    };
    let first = |name: &str, entry: &str| first_at(format!("{d}/{name}.jsonl"), name, entry);
    let files: HashMap<&str, String> = [
        ("own", "cli"),
        ("run", "sdk-cli"),
        ("run-named", "sdk-cli"),
        ("run-taken-up", "sdk-cli"),
    ]
    .into_iter()
    .map(|(n, e)| (n, first(n, e)))
    .collect();
    // (files found on disk by their ids: where Claude Code keeps its conversations)
    for (n, e) in [("run-late", "sdk-cli"), ("own-late", "cli")] {
        first_at(w.p(&format!("home/.claude/projects/-d/c-{n}.jsonl")), n, e);
    }
    {
        // (a run the person went on with at a terminal later: theirs now)
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&files["run-taken-up"])
            .unwrap();
        let l = json!({"type": "user", "entrypoint": "cli", "cwd": d, "message": {"role": "user", "content": "and now by hand"}});
        f.write_all((l.to_string() + "\n").as_bytes()).unwrap();
    }
    let conv = |name: &str, path: &str| json!({"kind": "claude", "conv": format!("c-{name}"), "path": path, "folder": d, "began": 1_700_000_000, "at": 1_700_000_400, "title": "", "name": format!("work-{name}")});
    let all = [
        "own",
        "run",
        "run-late",
        "own-late",
        "run-named",
        "run-taken-up",
        "bare",
        "bare2",
        "named",
        "placed",
        "pinned",
        "said",
        "open",
        "started",
    ];
    let learned: Vec<Value> = all
        .iter()
        .map(|n| conv(n, files.get(n).map_or("", String::as_str)))
        .collect();
    m.book.learn(&learned, None).unwrap();
    // (a window opened and shut with nothing said: Claude Code named its conversation's file and never wrote it. And
    // four that look like it but are not: one a summary gave a title, one that left a line of what it said, one
    // with words copied here, one the person started from the page: their files have gone since, or are to come)
    let silent: Vec<Value> = [
        "silent",
        "silent-titled",
        "silent-noted",
        "silent-said",
        "silent-started",
    ]
    .iter()
    .map(|n| {
        let mut c = obj(conv(n, &format!("{d}/never-written-{n}.jsonl")));
        c.insert(
            "title".into(),
            if *n == "silent-titled" {
                "Fixing the build"
            } else {
                ""
            }
            .into(),
        );
        c.insert(
            "note".into(),
            if *n == "silent-noted" {
                "Done: the build is green"
            } else {
                ""
            }
            .into(),
        );
        Value::Object(c)
    })
    .collect();
    m.book.learn(&silent, None).unwrap();
    let ids = ids(&m.book, "work-");
    let hello = [json!({"who": "user", "text": "hello", "at": "2026-11-28T10:00:00.000Z"})];
    m.book
        .say(
            &ids["silent-said"],
            1,
            &format!("{d}/never-written-silent-said.jsonl"),
            10,
            &hello,
            0,
            false,
        )
        .unwrap();
    let sql = |q: &str, kid: &str| {
        m.book.tx(|c| Ok(c.execute(q, [kid]).map(|_| ())?)).unwrap();
    };
    sql(
        "UPDATE segs SET how = 'new' WHERE kept = ?",
        &ids["silent-started"],
    );
    m.book
        .set(&ids["named"], &json!({"title": "the one I called so"}))
        .unwrap(); // (the person's word on it: kept)
    m.book
        .set(&ids["run-named"], &json!({"title": "a run I gave a name"}))
        .unwrap(); // (even a run, once they named it)
    // (put in a workspace by hand: their word too)
    let elsewhere = m
        .book
        .space_add("elsewhere", &[format!("{d}/elsewhere")], None, "", None)
        .unwrap();
    m.book
        .set(&ids["placed"], &json!({"space": elsewhere}))
        .unwrap();
    m.book
        .set(&ids["pinned"], &json!({"pinned": true}))
        .unwrap();
    m.book
        .say(
            &ids["said"],
            1,
            &format!("{d}/gone.jsonl"),
            10,
            &hello,
            0,
            false,
        )
        .unwrap(); // (a copy of what was said, its file gone since)
    open_terminal(&m.book, &ids["open"], "Python"); // (running now)
    sql(
        "UPDATE segs SET how = 'new' WHERE kept = ?",
        &ids["started"],
    ); // (started for a session the person made, not yet spoken in)
    // (the same run went on under a new id)
    sql(
        "INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 2, 'claude', 'c-bare2-again', '', 2, 'clear')",
        &ids["bare2"],
    );
    assert_eq!(m.keep.subs_out().unwrap(), 5);
    assert_eq!(m.keep.subs_out().unwrap(), 0);
    assert_eq!(
        names(&m.book, "work-"),
        [
            "named",
            "open",
            "own",
            "own-late",
            "pinned",
            "placed",
            "run-named",
            "run-taken-up",
            "said",
            "silent-noted",
            "silent-said",
            "silent-started",
            "silent-titled",
            "started"
        ]
    );
    assert_eq!(m.rows.notes().len(), 1);
    // (taken out for good: not learned from disk again)
    m.book
        .learn(
            &[
                conv("bare", ""),
                conv("run", &files["run"]),
                conv("silent", &format!("{d}/never-written-silent.jsonl")),
            ],
            None,
        )
        .unwrap();
    assert_eq!(m.book.all().unwrap().len(), 14);
}

// ----- class Talk -----

fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

fn png(w: u32, h: u32, more: usize) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    for _ in 0..more / 256 + 1 {
        b.extend(0..=255u8);
    }
    b
}

fn jpeg(w: u16, h: u16, more: usize) -> Vec<u8> {
    // (two segments before the frame's)
    let mut b = b"\xff\xd8\xff\xe0\x00\x10JFIF\x00".to_vec();
    b.extend_from_slice(&[0; 9]);
    b.extend_from_slice(b"\xff\xe1\x00\x22");
    b.extend_from_slice(&[0; 32]);
    b.extend_from_slice(b"\xff\xc0\x00\x11\x08");
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    for _ in 0..more / 256 + 1 {
        b.extend(0..=255u8);
    }
    b
}

fn cc_pic(b: &[u8], kind: &str) -> Value {
    json!({"type": "image", "source": {"type": "base64", "media_type": format!("image/{kind}"), "data": b64(b)}})
}

/// `Talk.line`
fn said_line(who: &str, text: &str, at: &str) -> String {
    json!({"type": who, "message": {"role": who, "content": text}, "timestamp": at}).to_string()
}

/// `Talk.mid`
fn mid(text: &str, at: &str) -> String {
    json!({"type": "attachment", "timestamp": at, "attachment": {"type": "queued_command", "prompt": text, "commandMode": "prompt",
           "origin": {"kind": "human"}, "humanTurn": true}})
    .to_string()
}

fn texts(items: &[Obj]) -> Vec<&str> {
    items.iter().map(|i| i["text"].as_str().unwrap()).collect()
}

fn sql(book: &Book, q: &str) {
    book.tx(|c| Ok(c.execute(q, []).map(|_| ())?)).unwrap();
}

#[test]
fn test_a_session_s_pictures_on_its_page_kept_or_read_from_the_file() {
    let w = world();
    let d = w.folder("d");
    let m = made_at(&Path::new(&d).join("sessions.db"), vec![], nothing);
    let (path, at) = (format!("{d}/pics.jsonl"), "2026-11-19T10:00:00.000Z");
    let (mine, shot) = (png(640, 480, 600), jpeg(1280, 800, 400_000)); // (the screenshot's line is longer than a line read whole)
    let lines = [
        json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "text", "text": "look at this"}, cc_pic(&mine, "png")]}}).to_string(),
        json!({"type": "assistant", "timestamp": at, "message": {"role": "assistant", "content": [{"type": "tool_use", "name": "Read", "input": {"file_path": "/t/shot.jpg"}}]}}).to_string(),
        json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "tool_result", "content": [cc_pic(&shot, "jpeg")]}]}}).to_string(),
        said_line("assistant", "I see it.", at),
    ];
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    m.book
        .learn(&[json!({"kind": "claude", "conv": "pics-1", "path": path, "folder": d, "began": 1_700_000_000, "at": 1_700_000_400, "title": "pics"})], None)
        .unwrap();
    let kid = m.book.all().unwrap()[0]["id"].as_str().unwrap().to_string();
    let (items, _) = m.keep.kept_said(&kid, 200).unwrap();
    let shape: Vec<Value> = items
        .iter()
        .map(|i| {
            let pics: Vec<Vec<&String>> = i
                .get("pics")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|p| {
                    let mut keys: Vec<&String> = p.as_object().unwrap().keys().collect();
                    keys.sort();
                    keys
                })
                .collect();
            json!([i["who"], i["text"], i.get("n"), pics])
        })
        .collect();
    assert_eq!(
        json!(shape),
        json!([
            ["user", "look at this", 1, [["h", "ht", "t", "w"]]],
            ["tool", "Read(/t/shot.jpg)", null, []],
            ["tool", "", 3, [["h", "ht", "t", "w"]]],
            ["assistant", "I see it.", null, []]
        ])
    );
    let h1 = items[0]["pics"][0]["h"].as_str().unwrap().to_string();
    let h3 = items[2]["pics"][0]["h"].as_str().unwrap().to_string();
    let pic =
        |kid: &str, seg: i64, n: i64, i: i64, h: &str| m.keep.kept_pic(kid, seg, n, i, h).unwrap();
    let (a_png, a_jpeg) = (
        Some(("png".to_string(), mine.clone())),
        Some(("jpeg".to_string(), shot.clone())),
    );
    assert_eq!(
        (
            pic(&kid, 1, 1, 0, &h1),
            pic(&kid, 1, 3, 0, &h3),
            pic(&kid, 1, 3, 0, "")
        ),
        (a_png.clone(), a_jpeg.clone(), a_jpeg.clone())
    );
    // not another picture's digest, not one past the last, not an item with none, not another session
    for got in [
        pic(&kid, 1, 1, 0, &h3),
        pic(&kid, 1, 1, 1, &h1),
        pic(&kid, 1, 2, 0, ""),
        pic(&kid, 1, 9, 0, ""),
        pic("s-none", 1, 1, 0, ""),
        pic(&kid, 1, 1, -1, ""),
    ] {
        assert_eq!(got, None);
    }
    let listed = |dir: &str| -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(listed(&format!("{d}/pics/{kid}")), [format!("{h1}.png")]); // (the person's own is kept with the record)
    // a copy made before pictures were kept is made again from the file, pictures and all
    sql(&m.book, "DELETE FROM said WHERE text = ''");
    sql(&m.book, "UPDATE said SET pics = ''");
    sql(&m.book, "UPDATE reads SET v = 2");
    let pics_of = |kid: &str| -> Vec<usize> {
        m.book
            .said(kid, 200, false)
            .unwrap()
            .iter()
            .map(|i| i.get("pics").and_then(Value::as_array).map_or(0, Vec::len))
            .collect()
    };
    let none_kept: Vec<Option<Value>> = m
        .book
        .said(&kid, 200, false)
        .unwrap()
        .iter()
        .map(|i| i.get("pics").filter(|p| !p.is_null()).cloned())
        .collect();
    assert_eq!(
        (none_kept, m.book.stale().unwrap().len()),
        (vec![None, None, None], 1)
    );
    m.keep.keep_again(256 << 20).unwrap();
    assert_eq!(
        (
            m.book.stale().unwrap().len(),
            pics_of(&kid),
            pic(&kid, 1, 3, 0, &h3)
        ),
        (0, vec![1, 0, 1, 0], a_jpeg)
    );
    // the file written anew: what a step showed is gone with it (never another file's bytes); the person's own is still there
    let long = "x".repeat(lines[0].len() + lines[1].len() + lines[2].len() + 99);
    std::fs::write(&path, said_line("user", &long, at) + "\n").unwrap();
    assert_eq!(
        (pic(&kid, 1, 3, 0, &h3), pic(&kid, 1, 1, 0, &h1)),
        (None, a_png.clone())
    );
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        (pic(&kid, 1, 3, 0, &h3), pic(&kid, 1, 1, 0, &h1)),
        (None, a_png)
    );
    // deleted for good, its pictures go with it
    m.book.set(&kid, &json!({"archived": true})).unwrap();
    Book::drop(&m.book, &kid).unwrap();
    assert_eq!(
        (
            Path::new(&format!("{d}/pics/{kid}")).exists(),
            pic(&kid, 1, 1, 0, &h1)
        ),
        (false, None)
    );
}

#[test]
fn test_the_whole_of_a_long_conversation_on_asking_and_an_old_copy_made_again() {
    let w = world();
    let d = w.folder("d");
    let m = made_at(&Path::new(&d).join("sessions.db"), vec![], nothing);
    let path = format!("{d}/long.jsonl");
    // (`time.strftime('%Y-%m-%dT%H:%M:%S.000Z', time.gmtime(1_700_000_000 + i))`: 2023-11-14T22:13:20Z and on)
    let t = |i: u64| {
        let s = 22 * 3600 + 13 * 60 + 20 + i;
        format!(
            "2023-11-14T{:02}:{:02}:{:02}.000Z",
            s / 3600,
            s / 60 % 60,
            s % 60
        )
    };
    let mut all: Vec<String> = vec![];
    for i in 0..60 {
        all.push(said_line("user", &format!("early ask {i}"), &t(2 * i)));
        all.push(said_line(
            "assistant",
            &format!("early answer {i}"),
            &t(2 * i + 1),
        ));
    }
    // (7 MB of tool output: no words)
    let fill = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "content": "x".repeat(250_000)}]}, "timestamp": t(200)}).to_string();
    all.extend(std::iter::repeat_n(fill, 28));
    for i in 0..20 {
        all.push(said_line("user", &format!("late ask {i}"), &t(300 + 3 * i)));
        all.push(mid(&format!("late aside {i}"), &t(301 + 3 * i)));
        all.push(said_line(
            "assistant",
            &format!("late answer {i}"),
            &t(302 + 3 * i),
        ));
    }
    std::fs::write(&path, all.join("\n") + "\n").unwrap();
    let learned = m
        .book
        .learn(&[json!({"kind": "claude", "conv": "long-1", "path": path, "folder": d, "began": 1_700_000_000, "at": 1_700_000_400, "title": "long"})], None)
        .unwrap();
    assert_eq!(learned, 1);
    let kid = m.book.all().unwrap()[0]["id"].as_str().unwrap().to_string();
    let said = |n: i64| m.keep.kept_said(&kid, n).unwrap();
    let said_n = || m.book.said_n(&kid).unwrap();
    let append = |l: String| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all((l + "\n").as_bytes())
            .unwrap();
    };

    // first met, a long file is read from near its end: the page has the last of it, and is told there is more
    let (items, more) = said(200);
    assert_eq!(
        (texts(&items[..3]), items.len(), more),
        (
            vec!["late ask 0", "late aside 0", "late answer 0"],
            60,
            true
        )
    );
    assert_eq!(
        (items[1]["who"].as_str(), said_n()),
        (Some("user"), (60, vec![path.clone()]))
    );
    assert!(said(50).1);
    // asked for more than the record holds: the file is read whole, once, and its words are in order
    let (items, more) = said(600);
    assert_eq!(
        (
            texts(&items[..2]),
            texts(&items[118..122]),
            items.len(),
            more
        ),
        (
            vec!["early ask 0", "early answer 0"],
            vec![
                "early ask 59",
                "early answer 59",
                "late ask 0",
                "late aside 0"
            ],
            180,
            false
        )
    );
    let size = std::fs::metadata(&path).unwrap().len();
    assert_eq!(
        (
            said_n(),
            m.book.reading(&path).unwrap().unwrap()["off"].as_u64(),
            m.book.find("late aside 7", 40).unwrap().len()
        ),
        ((180, vec![]), Some(size), 1)
    );
    let (items, more) = said(50); // (the last fifty, and more before them)
    assert_eq!(
        (items.len(), items.last().unwrap()["text"].as_str(), more),
        (50, Some("late answer 19"), true)
    );
    // what is written after that goes after it, as before
    append(said_line("user", "one more", &t(400)));
    let (items, _) = said(600);
    assert_eq!(
        texts(&items[items.len() - 2..]),
        ["late answer 19", "one more"]
    );

    // a copy an older reading made (here: one that passed over the words sent mid-turn) is made again from the file
    sql(&m.book, "DELETE FROM said WHERE text LIKE 'late aside%'");
    sql(&m.book, "UPDATE reads SET v = 0");
    assert_eq!((said_n().0, m.book.stale().unwrap().len()), (161, 1));
    m.keep.keep_again(256 << 20).unwrap();
    let (items, _) = said(600);
    assert_eq!(
        (
            said_n().0,
            m.book.stale().unwrap().len(),
            texts(&items[items.len() - 3..])
        ),
        (181, 0, vec!["late aside 19", "late answer 19", "one more"])
    );
    // so is one that kept more than this reading does (what the harness wrote in the person's place): fewer items is not a file cut short
    m.book
        .tx(|c| {
            for i in 0..9 {
                c.execute(
                    "INSERT INTO said (kept, seg, n, who, text, at) VALUES (?, 1, ?, 'user', 'This session is being continued from a previous conversation …', 1)",
                    rusqlite::params![kid, 5000 + i],
                )?;
            }
            c.execute("UPDATE reads SET v = 0", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(said_n().0, 190);
    m.keep.keep_again(256 << 20).unwrap();
    assert_eq!(
        (
            said_n().0,
            m.book.stale().unwrap().len(),
            m.book.find("being continued", 40).unwrap().len()
        ),
        (181, 0, 0)
    );
    // a file cut short since it was read has less than the copy: the copy stays as it is
    std::fs::write(&path, said_line("user", "written anew", &t(500)) + "\n").unwrap();
    sql(&m.book, "UPDATE reads SET v = 0");
    m.keep.keep_again(256 << 20).unwrap();
    assert_eq!(
        (
            m.book.stale().unwrap().len(),
            said_n().0,
            said(600).0[0]["text"].as_str()
        ),
        (0, 181, Some("early ask 0"))
    );
    // a file that is gone keeps the copy it has, and is not tried again
    sql(&m.book, "UPDATE reads SET v = 0, clipped = 1");
    std::fs::remove_file(&path).unwrap();
    m.keep.keep_again(256 << 20).unwrap();
    assert_eq!(
        (m.book.stale().unwrap().len(), said_n(), said(600).1),
        (0, (181, vec![]), false)
    );
}

/// class Trial: "A deck to try things on (STURNUS_DRY) ends no process: the sessions it shows may be the person's
/// real ones (one given a copy of the real mailbox lists them), and a session at rest long enough is stopped with
/// nobody asking."
#[test]
fn test_a_deck_to_try_things_on_ends_no_process() {
    /// A process of this test's own, ended with the test whatever becomes of it.
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let w = world();
    let mut child = Child(
        std::process::Command::new("/bin/sleep")
            .arg("60")
            .spawn()
            .unwrap(),
    );
    let pid = i64::from(child.0.id());
    // (the machine's own table of processes and a real signal, as the Python's test has them: this one test)
    let cache = sturnus_base::paths::cache();
    let runner = |_: &[String], _: u64, _: Option<&Env>| Ran::new(1, "", "");
    let terms = Arc::new(
        sturnus_terms::setup(
            Arc::new(|| json!({})),
            &cache,
            cache.join("none.wasm"),
            "0.0.0",
        )
        .with_run(Arc::new(runner)),
    );
    let (rows, book) = (
        Arc::new(Rows::default()),
        Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap()),
    );
    let born = terms.a.proc(pid).map_or(0.0, |p| p.2);
    let keep = Keep::new(With {
        cfg: Arc::new(Config::load()),
        terms,
        book: book.clone(),
        sessions: rows.clone(),
        accounts: Arc::new(NoAccounts),
        summaries: Arc::new(Summed::default()),
        tasks: Arc::new(Jobs::default()),
        kill: Arc::new(kept::sigterm),
    });
    let row = session(
        json!({"id": "claude:tr", "name": "tr", "session": "tr", "pid": pid, "pid_at": born}),
    );
    let kid = book.bind(&rows_of(&row), None, 0.0, None).unwrap()["claude:tr"].clone();
    let ended = |book: &Book| {
        let t = book.get(&kid).unwrap().unwrap()["terms"][0].clone();
        (t["ended"].is_null(), t["why"].clone())
    };
    assert!(!keep.stop(&row, Some(&kid), "stopped").unwrap());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        child.0.try_wait().unwrap().is_none(),
        "its process is still there"
    );
    assert_eq!(
        (ended(&book).0, rows.notes().len()),
        (true, 1),
        "its terminal is not marked over, and the page is told nothing was ended"
    );
    let _in_use = InUse::new(); // (the deck in use does end it)
    assert!(keep.stop(&row, Some(&kid), "stopped").unwrap());
    let mut gone = false;
    for _ in 0..100 {
        if child.0.try_wait().unwrap().is_some() {
            gone = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(gone, "its process was ended");
    assert_eq!(ended(&book), (false, json!("stopped")));
}

fn rows_of(s: &Obj) -> Vec<Value> {
    vec![Value::Object(s.clone())]
}

// ---------- a session's terminal: opened, gone on with, closed ----------

/// What tmux was asked to open: the words after `new-session` / `new-window` of the latest such call.
fn opened(ran: &Asked) -> Vec<String> {
    let ran = ran.lock().unwrap();
    let call = ran
        .iter()
        .rev()
        .find(|a| a.iter().any(|x| x == "new-session" || x == "new-window"))
        .expect("a terminal was asked for");
    let i = call
        .iter()
        .position(|x| x == "new-session" || x == "new-window")
        .unwrap();
    call[i..].to_vec()
}

/// A tmux that opens what it is asked to (pane %5 of group work), says so when asked for its panes, and answers
/// nothing else.
fn tmux_places(argv: &[String]) -> Ran {
    if argv.iter().any(|a| a == "list-panes") {
        Ran::new(0, "%5\twork\n", "")
    } else {
        tmux_opens(argv)
    }
}

/// A stopped Claude Code session with a conversation on disk, begun in FOLDER: its id.
fn stopped(w: &World, m: &Made, folder: &str, conv: &str, title: &str, name: &str) -> String {
    let file = w.p(&format!("home/.claude/projects/-p/{conv}.jsonl"));
    std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
    let first = json!({"type": "user", "cwd": folder, "sessionId": conv, "timestamp": "2026-11-28T10:00:00.000Z", "message": {"role": "user", "content": "hello"}});
    std::fs::write(&file, first.to_string() + "\n").unwrap();
    let before: Vec<String> = m
        .book
        .all()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .collect();
    m.book
        .learn(&[json!({"kind": "claude", "conv": conv, "path": file, "folder": folder, "began": 1_700_000_000, "at": 1_700_000_400, "title": title, "name": name})], None)
        .unwrap();
    let all = m.book.all().unwrap();
    all.iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .find(|k| !before.contains(k))
        .expect("a session was learned")
}

#[test]
fn a_stopped_session_goes_on_in_a_new_terminal_and_another_agent_starts_it_anew() {
    let w = world();
    let (proj, m) = (w.folder("home/proj"), made(&w, vec![], tmux_opens));
    let kid = stopped(&w, &m, &proj, "conv-1", "Fix the list", "fixer");
    m.keep.kept_refresh().unwrap();
    // on with its conversation, in the group named, by its own name, with the words as its next ask
    let (ok, r) = answer(m.keep.launch(&kid, "go on", "tmux:work", "", false));
    assert!(ok, "{r}");
    let marker = r["marker"].as_str().unwrap().to_string();
    assert_eq!(
        (&r["msg"], &r["kept"]),
        (
            &json!("新建了 tmux 组 work，在 work 里接着开了「Fix the list」"),
            &json!(kid)
        )
    );
    assert_eq!(
        opened(&m.ran),
        [
            "new-session",
            "-d",
            "-s",
            "work",
            "-n",
            "Fix the list",
            "-c",
            &proj,
            "-P",
            "-F",
            "#{pane_id}",
            "-e",
            "COLORTERM=truecolor",
            "-e",
            &format!("STURNUS_NEW={marker}"),
            "-e",
            &format!("STURNUS_SESSION={kid}"),
            "-e",
            "AMAIL_NAME=fixer",
            "--",
            "claude",
            "--resume",
            "conv-1",
            "--name",
            "fixer",
            "go on"
        ]
    );
    let launched = m.rows.launched.lock().unwrap().clone();
    assert_eq!(launched.len(), 1);
    let (mark, mut l) = launched[0].clone();
    assert!(l.remove("at").is_some_and(|at| at.as_f64().is_some()));
    assert_eq!(
        (mark, Value::Object(l)),
        (
            marker,
            json!({"kind": "claude", "name": "Fix the list", "group": "tmux:work", "cwd": proj, "kept": kid})
        )
    );
    assert_eq!(
        m.rows.notes(),
        ["新建了 tmux 组 work，在 work 里接着开了「Fix the list」"]
    );
    // while what was opened for it has not come up, no second one
    assert_eq!(
        line(m.keep.launch(&kid, "", "tmux:work", "", false)),
        (false, "这条会话已经在跑了：进它现在的终端".into())
    );
    // another agent takes it on: from the start, with what it is told, and no name of Claude Code's own
    m.rows.launched.lock().unwrap().clear();
    let (ok, r) = answer(
        m.keep
            .launch(&kid, "read the handover", "tmux:work", "codex", false),
    );
    assert!(ok, "{r}");
    assert_eq!(
        r["msg"],
        json!("新建了 tmux 组 work，在 work 里开了「Fix the list」")
    );
    let asked = opened(&m.ran);
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "codex", "read the handover"]
    );
    // a name another live session holds is left to it
    m.rows.launched.lock().unwrap().clear();
    m.rows.set(vec![session(
        json!({"id": "claude:other", "name": "fixer"}),
    )]);
    assert!(m.keep.launch(&kid, "", "tmux:work", "", false).unwrap().0);
    let asked = opened(&m.ran);
    assert!(
        !asked.iter().any(|x| x.starts_with("AMAIL_NAME=")),
        "{asked:?}"
    );
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "claude", "--resume", "conv-1"]
    );
    // what cannot be: no such session, a terminal that does not open, a folder that is gone
    assert_eq!(
        line(m.keep.launch("s-none", "", "tmux:work", "", false)),
        (false, "找不到这条会话".into())
    );
    let m = made(&w, vec![], nothing);
    assert_eq!(
        line(m.keep.launch(&kid, "", "tmux:work", "", false)),
        (false, "tmux 开不了：".into())
    );
    assert!(m.rows.launched.lock().unwrap().is_empty());
    std::fs::rename(&proj, w.p("home/moved")).unwrap();
    assert_eq!(
        line(m.keep.launch(&kid, "", "tmux:work", "", false)),
        (false, "它原来的目录不在了，没法在原地继续：~/proj".into())
    );
}

#[test]
fn what_a_terminal_runs_for_an_agent() {
    let argv = |cfg: Value, kind: &str, conv: &str, name: &str, prompt: &str| {
        kept::agent_argv(&cfg, kind, conv, name, prompt)
    };
    assert_eq!(argv(json!({}), "claude", "", "", ""), ["claude"]);
    assert_eq!(
        argv(json!({}), "claude", "c1", "n1", "do it"),
        ["claude", "--resume", "c1", "--name", "n1", "do it"]
    );
    assert_eq!(
        argv(json!({}), "codex", "t1", "n1", ""),
        ["codex", "resume", "t1"]
    );
    assert_eq!(
        argv(json!({}), "cursor", "u1", "", "x"),
        ["cursor-agent", "--resume", "u1", "x"]
    );
    // the command as set; one set to nothing is the usual one
    let set = json!({"launch": {"claude": ["claude", "--model", "opus"], "codex": []}});
    assert_eq!(
        argv(set.clone(), "claude", "", "", ""),
        ["claude", "--model", "opus"]
    );
    assert_eq!(argv(set.clone(), "codex", "", "", ""), ["codex"]);
}

#[test]
fn a_new_session_is_a_record_and_a_terminal_or_neither() {
    let w = world();
    let (proj, m) = (w.folder("home/proj"), made(&w, vec![], tmux_opens));
    let new = |m: &Made, b: Value| answer(m.keep.new_session(&obj(b)));
    // what cannot be
    for (b, why) in [
        (json!({"kind": "vim", "cwd": proj}), "选一个 agent，或终端"),
        (
            json!({"kind": "claude", "cwd": proj, "group": "tmux:a b"}),
            "组名只能用字母、数字和 _ . -",
        ),
        (
            json!({"kind": "claude", "cwd": proj, "group": "tmux:work", "name": "a/b"}),
            "名字只能用字母、数字和 _ . -",
        ),
        (
            json!({"kind": "claude", "cwd": proj, "group": "tmux:work", "space": "sp-none"}),
            "没有这个工作区",
        ),
    ] {
        assert_eq!(new(&m, b), (false, json!(why)));
    }
    let gone = w.p("home/none");
    assert_eq!(
        new(
            &m,
            json!({"kind": "claude", "cwd": gone, "group": "tmux:work"})
        ),
        (false, json!(format!("目录不存在：{gone}")))
    );
    assert!(m.book.all().unwrap().is_empty() && m.ran.lock().unwrap().is_empty());

    // an agent with a name and a first ask: called after its ask for now
    let (ok, r) = new(
        &m,
        json!({"kind": "claude", "cwd": "~/proj", "group": "tmux:work", "name": "n1", "prompt": " Fix the list\nand the rest "}),
    );
    assert!(ok, "{r}");
    let (kid, marker) = (
        r["kept"].as_str().unwrap().to_string(),
        r["marker"].as_str().unwrap().to_string(),
    );
    assert_eq!(
        r["msg"],
        json!("新建了 tmux 组 work，在 work 里开了「n1」（Claude Code，~/proj）")
    );
    assert_eq!(
        opened(&m.ran),
        [
            "new-session",
            "-d",
            "-s",
            "work",
            "-n",
            "n1",
            "-c",
            &proj,
            "-P",
            "-F",
            "#{pane_id}",
            "-e",
            "COLORTERM=truecolor",
            "-e",
            &format!("STURNUS_NEW={marker}"),
            "-e",
            &format!("STURNUS_SESSION={kid}"),
            "-e",
            "AMAIL_NAME=n1",
            "--",
            "claude",
            "--name",
            "n1",
            "Fix the list\nand the rest"
        ]
    );
    let k = m.book.get(&kid).unwrap().unwrap();
    assert_eq!(
        (
            &k["title"],
            &k["titled"],
            &k["folder"],
            &k["kind"],
            &k["name"]
        ),
        (
            &json!("Fix the list"),
            &json!(0),
            &json!(proj),
            &json!("claude"),
            &json!("n1")
        )
    );
    let (mark, l) = m.rows.launched.lock().unwrap()[0].clone();
    assert_eq!(
        (mark, &l["name"], &l["group"], &l["kept"]),
        (marker, &json!("n1"), &json!("tmux:work"), &json!(kid))
    );
    assert!(m.rows.pending.lock().unwrap().is_empty() && m.rows.linking.lock().unwrap().is_empty());

    // a title of the person's own stays theirs; a Codex thread takes its name once it shows up
    let (ok, r) = new(
        &m,
        json!({"kind": "codex", "cwd": proj, "group": "tmux:work", "name": "cx", "title": "The phone app"}),
    );
    assert!(ok, "{r}");
    let k = m.book.get(r["kept"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(
        (&k["title"], &k["titled"]),
        (&json!("The phone app"), &json!(1))
    );
    assert_eq!(
        *m.rows.pending.lock().unwrap(),
        [(r["marker"].as_str().unwrap().to_string(), "cx".to_string())]
    );
    assert_eq!(
        r["msg"],
        json!("新建了 tmux 组 work，在 work 里开了「cx」（Codex，~/proj）")
    );
    let asked = opened(&m.ran);
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "codex"]
    );

    // something the person asked to get done: a task from the start, which says what to do
    *m.jobs.0.lock().unwrap() = Some(("p-0123456789ab".into(), "proj".into()));
    let (ok, r) = new(
        &m,
        json!({"kind": "claude", "cwd": proj, "group": "tmux:work", "task_title": "Write the notes"}),
    );
    assert!(ok, "{r}");
    let linking = m.rows.linking.lock().unwrap().clone();
    let task = linking[0].1["task"].as_str().unwrap().to_string();
    assert_eq!(
        (
            &linking[0].0,
            &sturnus_mail::task_get(&task).unwrap()["title"]
        ),
        (
            &r["marker"].as_str().unwrap().to_string(),
            &json!("Write the notes")
        )
    );
    let k = m.book.get(r["kept"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(
        (&k["title"], &k["titled"]),
        (&json!("Write the notes"), &json!(0))
    );
    let asked = opened(&m.ran);
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "claude", "Do this: Write the notes"]
    );
    assert_eq!(asked[5], "Write the notes", "its tab is called after it");

    // a terminal that does not open: the record made for it never was
    let n = m.book.all().unwrap().len();
    let m2 = made(&w, vec![], nothing);
    assert_eq!(
        new(
            &m2,
            json!({"kind": "claude", "cwd": proj, "group": "tmux:work", "prompt": "x"})
        ),
        (false, json!("tmux 开不了："))
    );
    assert_eq!(m2.book.all().unwrap().len(), n);
    assert!(m2.rows.launched.lock().unwrap().is_empty());
}

#[test]
fn a_terminal_with_no_agent_is_no_session_and_the_page_is_told_where_it_is() {
    let w = world();
    let (proj, m) = (w.folder("home/proj"), made(&w, vec![], tmux_places));
    let (ok, r) = answer(m.keep.new_session(&obj(
        json!({"kind": "shell", "cwd": proj, "group": "tmux:work"}),
    )));
    assert!(ok, "{r}");
    assert_eq!(
        (&r["msg"], &r["term"]),
        (
            &json!("新建了 tmux 组 work，在 work 里开了终端「终端·proj」"),
            &json!({"group": "tmux:work", "pane": "%5"})
        )
    );
    let asked = opened(&m.ran);
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "/bin/bash", "-l"]
    );
    assert!(!asked.iter().any(|x| x.starts_with("STURNUS_SESSION=")));
    assert!(m.book.all().unwrap().is_empty() && m.rows.launched.lock().unwrap().is_empty());
}

/// A repository with one commit on main at DIR.
fn repo(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["commit", "-q", "--allow-empty", "-m", "First"],
    ] {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// New in 0.45.2: the words a team's workflow adds to its agents' command line (a model, the tools as settings) stand
/// after the agent's own launch words and before the prompt, each an argument of its own.
#[test]
fn the_words_a_workflow_adds_stand_before_the_prompt() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let more: Vec<String> = [
        "--model",
        "sonnet",
        "--settings",
        r#"{"permissions":{"deny":["WebSearch"]}}"#,
    ]
    .map(String::from)
    .to_vec();
    let b = obj(
        json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "p1", "prompt": "Do the piece.\n- a rule"}),
    );
    let (ok, r) = answer(m.keep.new_session_how(&b, &more));
    assert!(ok, "{r}");
    let ran = m.ran.lock().unwrap();
    let line = ran
        .iter()
        .map(|argv| argv.join(" "))
        .find(|l| l.contains("--model"))
        .unwrap_or_else(|| panic!("{ran:?}"));
    let at = |part: &str| line.find(part).unwrap_or_else(|| panic!("{part}: {line}"));
    assert!(
        at("claude") < at("--model") && at("--model") < at("sonnet"),
        "{line}"
    );
    assert!(
        at("sonnet") < at("--settings") && at("--settings") < at("WebSearch"),
        "{line}"
    );
    assert!(at("WebSearch") < at("Do the piece."), "{line}");
    // a terminal gets none of them: it is no agent
    drop(ran);
    m.ran.lock().unwrap().clear();
    let b = obj(json!({"kind": "shell", "cwd": app, "group": "tmux:work"}));
    let (ok, r) = answer(m.keep.new_session_how(&b, &more));
    assert!(ok, "{r}");
    assert!(
        m.ran
            .lock()
            .unwrap()
            .iter()
            .all(|argv| !argv.join(" ").contains("--model"))
    );
}

/// What the last terminal asked for runs: the words after `--`.
fn runs(m: &Made) -> Vec<String> {
    let asked = opened(&m.ran);
    asked[asked.iter().position(|x| x == "--").unwrap() + 1..].to_vec()
}

#[test]
fn a_session_started_as_a_workflow_says_goes_on_as_it_was_started() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let settings = r#"{"permissions":{"deny":["WebSearch"]}}"#;
    let more: Vec<String> = [
        "--model",
        "sonnet",
        "--permission-mode",
        "dontAsk",
        "--settings",
        settings,
    ]
    .map(String::from)
    .to_vec();
    let b = obj(
        json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "p1", "prompt": "Do the piece."}),
    );
    let (ok, r) = answer(m.keep.new_session_how(&b, &more));
    assert!(ok, "{r}");
    let kid = r["kept"].as_str().unwrap().to_string();
    assert_eq!(
        runs(&m),
        [
            "claude",
            "--model",
            "sonnet",
            "--permission-mode",
            "dontAsk",
            "--settings",
            settings,
            "Do the piece."
        ]
    );
    assert_eq!(
        kept::how_kept(&m.book, &kid, "claude").unwrap(),
        Ok(more.clone())
    );
    // one started as any session is has nothing kept, and no table is made for it
    let plain = stopped(&w, &m, &app, "conv-9", "Plain", "");
    assert_eq!(
        kept::how_kept(&m.book, &plain, "claude").unwrap(),
        Ok(vec![])
    );

    // its terminal gone (the machine restarted, it was stopped, it is moved to another group): gone on with, it is
    // the same agent with the same tools denied to it, not one started with the settings' words alone
    m.rows.launched.lock().unwrap().clear();
    m.keep.kept_refresh().unwrap();
    let (ok, r) = answer(m.keep.launch(&kid, "go on", "tmux:work", "", false));
    assert!(ok, "{r}");
    assert_eq!(
        runs(&m),
        [
            "claude",
            "--model",
            "sonnet",
            "--permission-mode",
            "dontAsk",
            "--settings",
            settings,
            "go on"
        ]
    );
    // on with a conversation: after what names the conversation, before what it is told
    let conv = stopped(&w, &m, &app, "conv-1", "A piece", "fixer");
    m.book
        .tx(|c| {
            c.execute(
                "INSERT INTO kept_how (kept, kind, more) VALUES (?, 'claude', ?)",
                [conv.as_str(), json!(more).to_string().as_str()],
            )?;
            Ok(())
        })
        .unwrap();
    m.rows.launched.lock().unwrap().clear();
    m.keep.kept_refresh().unwrap();
    let (ok, r) = answer(m.keep.launch(&conv, "go on", "tmux:work", "", false));
    assert!(ok, "{r}");
    assert_eq!(
        runs(&m),
        [
            "claude",
            "--resume",
            "conv-1",
            "--name",
            "fixer",
            "--model",
            "sonnet",
            "--permission-mode",
            "dontAsk",
            "--settings",
            settings,
            "go on"
        ]
    );
    // another agent takes it on: the words were Claude Code's, and are not its
    m.rows.launched.lock().unwrap().clear();
    let (ok, r) = answer(m.keep.launch(&conv, "read on", "tmux:work", "codex", false));
    assert!(ok, "{r}");
    assert_eq!(runs(&m), ["codex", "read on"]);

    // what was kept cannot be read: it is not started without it, as if nothing had been kept
    for bad in [
        "not json".to_string(),
        json!(["--model"]).to_string(),
        json!(["--dangerously-skip-permissions", "x"]).to_string(),
        json!(["--model", "--dangerously-skip-permissions"]).to_string(),
    ] {
        m.book
            .tx(|c| {
                c.execute(
                    "UPDATE kept_how SET more = ? WHERE kept = ?",
                    [bad.as_str(), kid.as_str()],
                )?;
                Ok(())
            })
            .unwrap();
        m.rows.launched.lock().unwrap().clear();
        m.ran.lock().unwrap().clear();
        let (ok, said) = line(m.keep.launch(&kid, "", "tmux:work", "", false));
        assert!(!ok && said.contains("读不出来"), "{bad}: {said}");
        assert!(
            m.ran
                .lock()
                .unwrap()
                .iter()
                .all(|a| !a.iter().any(|x| x == "new-session" || x == "new-window")),
            "{bad}: a terminal was opened"
        );
    }
}

#[test]
fn where_the_person_s_launch_words_and_a_workflow_s_say_the_same_thing_the_workflow_s_stand() {
    let words = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    // nothing added: the command as it is
    let own = words(&[
        "claude",
        "--dangerously-skip-permissions",
        "--model",
        "opus",
    ]);
    assert_eq!(kept::with_more(own.clone(), &[]), Ok(own.clone()));
    // a model of the workflow's: the person's is taken out, in either way of writing it; how it asks stays theirs
    assert_eq!(
        kept::with_more(own.clone(), &words(&["--model", "sonnet"])),
        Ok(words(&[
            "claude",
            "--dangerously-skip-permissions",
            "--model",
            "sonnet"
        ]))
    );
    assert_eq!(
        kept::with_more(
            words(&[
                "claude",
                "--model=opus",
                "--effort",
                "max",
                "--resume",
                "c1"
            ]),
            &words(&["--model", "sonnet", "--effort", "low"])
        ),
        Ok(words(&[
            "claude", "--resume", "c1", "--model", "sonnet", "--effort", "low"
        ]))
    );
    // how it asks: the workflow's way, and not asking at all is a way of asking
    assert_eq!(
        kept::with_more(
            words(&[
                "claude",
                "--dangerously-skip-permissions",
                "--permission-mode",
                "auto",
                "--verbose"
            ]),
            &words(&["--permission-mode", "acceptEdits"])
        ),
        Ok(words(&[
            "claude",
            "--verbose",
            "--permission-mode",
            "acceptEdits"
        ]))
    );
    // (a word that only begins like an option is another word)
    assert_eq!(
        kept::with_more(
            words(&["claude", "--model-fallback", "x"]),
            &words(&["--model", "sonnet"])
        ),
        Ok(words(&[
            "claude",
            "--model-fallback",
            "x",
            "--model",
            "sonnet"
        ]))
    );
    // settings on both sides: neither is dropped in silence, the session is not started
    let tools = words(&["--settings", r#"{"permissions":{"deny":["WebSearch"]}}"#]);
    for theirs in [
        words(&["claude", "--settings", "/home/me/s.json"]),
        words(&["claude", "--settings=/home/me/s.json"]),
    ] {
        let no = kept::with_more(theirs, &tools).unwrap_err();
        assert!(no.contains("--settings"), "{no}");
    }
    assert!(
        kept::with_more(
            words(&["claude", "--settings", "x.json"]),
            &words(&["--model", "sonnet"])
        )
        .is_ok()
    );
}

#[test]
fn a_session_in_a_worktree_of_its_own_and_the_worktree_taken_back_when_nothing_opens() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let (ok, r) = answer(m.keep.new_session(&obj(json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Fix the list", "worktree": true}))));
    assert!(ok, "{r}");
    let (wt, k) = (
        format!("{app}/.claude/worktrees/fix-the-list"),
        m.book.get(r["kept"].as_str().unwrap()).unwrap().unwrap(),
    );
    assert_eq!(
        (&k["wt"], &k["wt_branch"], &k["folder"]),
        (&json!(wt), &json!("fix-the-list"), &json!(wt))
    );
    assert!(Path::new(&wt).is_dir());
    assert_eq!(
        r["msg"],
        json!(
            "新建了 tmux 组 work，在 work 里开了「Fix the list」（Claude Code，~/app/.claude/worktrees/fix-the-list）"
        )
    );
    // in no repository: no worktree, and nothing begun
    let plain = w.folder("home/plain");
    let (ok, r) = answer(m.keep.new_session(&obj(
        json!({"kind": "claude", "cwd": plain, "group": "tmux:work", "worktree": true}),
    )));
    assert_eq!(
        (ok, r),
        (false, json!("这个目录不在 git 仓库里，开不了 worktree"))
    );
    // a terminal that does not open: the worktree and its branch are taken away again
    let m2 = made(&w, vec![], nothing);
    let n = m2.book.all().unwrap().len();
    let (ok, _) = answer(m2.keep.new_session(&obj(json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Another thing", "worktree": true}))));
    assert!(!ok);
    assert!(!Path::new(&format!("{app}/.claude/worktrees/another-thing")).exists());
    let branches = std::process::Command::new("git")
        .args(["-C", &app, "branch", "--format=%(refname:short)"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&branches.stdout)
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["fix-the-list", "main"]
    );
    assert_eq!(m2.book.all().unwrap().len(), n);
}

/// A session at rest in a pane of Zellij, bound in the record and on the part's list: (its row, its id).
fn at_rest(w: &World, m: &Made, pid: i64, over: Value) -> (Obj, String) {
    let d = w.folder("d");
    let file = format!("{d}/c1.jsonl");
    std::fs::write(
        &file,
        said_line("user", "hello", "2026-11-28T10:00:00.000Z") + "\n",
    )
    .unwrap();
    let now = sturnus_base::now();
    let mut row = session(
        json!({"session": "c1", "pid": pid, "pid_at": 70, "transcript": file, "home": d, "cwd": d, "at": now - 60.0, "since": now - 90.0}),
    );
    let kid = m.book.bind(&rows_of(&row), None, 0.0, None).unwrap()["claude:abc"].clone();
    row.insert("kept".into(), kid.clone().into());
    row.extend(obj(over)); // (what the row says of itself now: the record has it as a session at rest)
    m.rows.set(vec![row.clone()]);
    m.keep.kept_refresh().unwrap();
    (row, kid)
}

#[test]
fn a_session_s_agent_is_ended_with_what_it_started_and_no_other_process() {
    let w = world();
    let _in_use = InUse::new();
    // (500 the agent, 501 and 502 under it, 600 another's)
    let table = || {
        vec![
            proc(500, 1, 70.0),
            proc(501, 500, 80.0),
            proc(502, 501, 81.0),
            proc(600, 1, 70.0),
        ]
    };
    let m = made(&w, table(), nothing);
    let (row, kid) = at_rest(&w, &m, 500, json!({}));
    assert!(m.keep.stop(&row, Some(&kid), "stopped").unwrap());
    assert_eq!(*m.ended.lock().unwrap(), [500, 501, 502]);
    assert_eq!(
        m.book.get(&kid).unwrap().unwrap()["terms"][0]["why"],
        json!("stopped")
    );
    // that number is another process's by now: not this session's to end
    let m = made(&w, table(), nothing);
    let other = session(json!({"pid": 500, "pid_at": 10}));
    assert!(!m.keep.stop(&other, None, "stopped").unwrap());
    // a Codex thread with no window of its own has none to end; one with a window has that
    let thread = session(json!({"kind": "codex", "pid": 500, "pid_at": 70}));
    assert!(!m.keep.stop(&thread, None, "stopped").unwrap());
    assert!(m.ended.lock().unwrap().is_empty());
    let window = session(json!({"kind": "codex", "pid": 500, "window_pid": 600}));
    assert!(m.keep.stop(&window, None, "stopped").unwrap());
    assert_eq!(*m.ended.lock().unwrap(), [600]);
    // a process already gone: nothing to end, and its terminal is over all the same
    let gone = session(json!({"pid": 999}));
    assert!(m.keep.stop(&gone, None, "stopped").unwrap());
    assert_eq!(*m.ended.lock().unwrap(), [600]);
}

/// Zellij whose clients look at pane 3 (and nothing else of it answers).
fn watched(argv: &[String]) -> Ran {
    if argv.iter().any(|a| a == "list-clients") {
        Ran::new(
            0,
            "CLIENT_ID ZELLIJ_PANE_ID RUNNING_COMMAND\n1 terminal_3 claude\n",
            "",
        )
    } else {
        Ran::new(1, "", "")
    }
}

#[test]
fn a_session_long_at_rest_has_its_terminal_closed_and_no_other() {
    let w = world();
    let _in_use = InUse::new();
    let later = || Some(sturnus_base::now() + 8.0 * 86400.0);
    let n = std::cell::Cell::new(0);
    let rested = |run: fn(&[String]) -> Ran, over: Value, set: Value| {
        // (a record of its own each time: a terminal closed is not the same row's again)
        n.set(n.get() + 1);
        let m = made_at(
            &w.dir.join(format!("state/r{}.db", n.get())),
            vec![proc(500, 1, 70.0)],
            run,
        );
        m.cfg.set(obj(set)).unwrap();
        let (_, kid) = at_rest(&w, &m, 500, over);
        (m, kid)
    };
    // seven days by default: not yet after six, closed after eight
    let (m, kid) = rested(nothing, json!({}), json!({}));
    assert_eq!(m.keep.kept_now()[&kid]["live"], json!("claude:abc"));
    assert!(
        m.keep
            .rest_pass(Some(sturnus_base::now() + 6.0 * 86400.0))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        m.keep.rest_pass(later()).unwrap(),
        std::slice::from_ref(&kid)
    );
    assert_eq!(*m.ended.lock().unwrap(), [500]);
    assert_eq!(
        m.rows.notes(),
        ["「work-1」7 天没用了：关了它的终端，对话都还在，要用时点继续"]
    );
    assert_eq!(
        m.book.get(&kid).unwrap().unwrap()["terms"][0]["why"],
        json!("rested")
    );
    // the days as set, and never with none
    let (m, kid) = rested(nothing, json!({}), json!({"rest_days": 2.5}));
    assert_eq!(
        m.keep
            .rest_pass(Some(sturnus_base::now() + 3.0 * 86400.0))
            .unwrap(),
        [kid]
    );
    assert_eq!(
        m.rows.notes(),
        ["「work-1」2.5 天没用了：关了它的终端，对话都还在，要用时点继续"]
    );
    let (m, _) = rested(nothing, json!({}), json!({"rest_days": 0}));
    assert!(m.keep.rest_pass(later()).unwrap().is_empty());
    // (seven again from here on: what was set is saved, and the next deck of this world reads it)
    let week = || json!({"rest_days": 7});
    // one waiting on the person for an answer in words is at rest too
    let (m, kid) = rested(nothing, json!({"state": "waiting"}), week());
    assert_eq!(m.keep.rest_pass(later()).unwrap(), [kid]);
    // not one at work, at a prompt, starting, another's run, or pinned; not one somebody has in front of them
    for over in [
        json!({"state": "working"}),
        json!({"state": "waiting", "prompting": true}),
        json!({"starting": true}),
        json!({"parent_id": "claude:up"}),
        json!({"unknown": true}),
    ] {
        let (m, _) = rested(nothing, over.clone(), week());
        assert!(m.keep.rest_pass(later()).unwrap().is_empty(), "{over}");
        assert!(m.ended.lock().unwrap().is_empty());
    }
    let (m, kid) = rested(nothing, json!({}), week());
    m.book.set(&kid, &json!({"pinned": true})).unwrap();
    m.keep.kept_refresh().unwrap();
    assert!(m.keep.rest_pass(later()).unwrap().is_empty());
    let (m, kid) = rested(watched, json!({}), week());
    assert_eq!(m.keep.kept_now()[&kid]["live"], json!("claude:abc"));
    assert!(m.keep.rest_pass(later()).unwrap().is_empty());
    assert!(
        m.ran
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.iter().any(|x| x == "list-clients")),
        "it was looked for in the terminals' views"
    );
    // nor one with no conversation to go on with afterwards
    let (m, _) = rested(nothing, json!({}), week());
    std::fs::remove_file(w.p("d/c1.jsonl")).unwrap();
    assert!(m.keep.rest_pass(later()).unwrap().is_empty());
    assert!(m.ended.lock().unwrap().is_empty());
}

#[test]
fn a_session_outside_the_page_s_reach_goes_on_in_a_terminal_of_the_deck_s_own() {
    let w = world();
    let _in_use = InUse::new();
    let (proj, m) = (
        w.folder("home/proj"),
        made(&w, vec![proc(500, 1, 70.0)], tmux_opens),
    );
    let kid = stopped(&w, &m, &proj, "conv-9", "Out there", "");
    m.keep.kept_refresh().unwrap();
    let row = |over: Value| {
        let mut s = session(
            json!({"session": "conv-9", "pid": 500, "pid_at": 70, "loc": null, "kept": kid}),
        );
        s.extend(obj(over));
        s
    };
    assert_eq!(
        line(m.keep.take(&kid, &session(json!({})), "tmux:work")),
        (false, "它已经在 Zellij 或 tmux 里了".into())
    );
    assert_eq!(
        line(
            m.keep
                .take(&kid, &row(json!({"state": "working"})), "tmux:work")
        ),
        (false, "它正在工作：等它停下来再搬".into())
    );
    assert!(m.ended.lock().unwrap().is_empty());
    // its process is ended first, then it goes on with its conversation
    let (ok, r) = answer(m.keep.take(&kid, &row(json!({})), "tmux:work"));
    assert!(ok, "{r}");
    assert_eq!(*m.ended.lock().unwrap(), [500]);
    let asked = opened(&m.ran);
    assert_eq!(
        asked[asked.iter().position(|x| x == "--").unwrap()..],
        ["--", "claude", "--resume", "conv-9"]
    );
}

#[test]
fn words_are_typed_into_a_session_s_pane_or_it_is_said_why_not() {
    fn types(_: &[String]) -> Ran {
        Ran::new(0, "", "")
    }
    let w = world();
    let m = made(&w, vec![], types);
    let nowhere = "这个会话不在 Zellij 或 tmux 里";
    assert_eq!(m.keep.type_in(None, "hi", true), (false, nowhere.into()));
    assert_eq!(
        m.keep
            .type_in(Some(&session(json!({"loc": null}))), "hi", true),
        (false, nowhere.into())
    );
    // a deck to try things on types nowhere, and says what it would have typed
    let s = session(json!({}));
    assert_eq!(
        m.keep.type_in(Some(&s), &"好".repeat(100), true),
        (true, "（试用）会在 work-1 的终端里输入".into())
    );
    assert_eq!(
        m.rows.notes(),
        [format!("（试用，没有真的输入）work-1：{}", "好".repeat(80))]
    );
    assert!(m.ran.lock().unwrap().is_empty());
    // the deck in use: typed, and when it cannot be, said so by the group
    let _in_use = InUse::new();
    assert_eq!(
        m.keep.type_in(Some(&s), "hi", false),
        (true, "已在 work-1 的终端里输入".into())
    );
    assert!(
        m.ran
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.iter().any(|x| x == "write-chars") && a.last().is_some_and(|x| x == "hi"))
    );
    let m = made(&w, vec![], nothing);
    assert_eq!(
        m.keep.type_in(Some(&s), "hi", false),
        (false, "写不进它的终端窗格（组 work）".into())
    );
}

// ---------- the person's word: the actions ----------

#[test]
fn the_person_s_word_on_a_session_that_lasts() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(&w, vec![proc(500, 1, 70.0)], nothing);
    let (_, kid) = at_rest(&w, &m, 500, json!({}));
    let kept = |m: &Made, b: Value| answer(m.keep.kept_act(&obj(b)));
    let k = |m: &Made| m.book.get(&kid).unwrap().unwrap();
    assert_eq!(
        kept(&m, json!({"id": "s-none", "do": "title"})),
        (false, json!("找不到这条会话"))
    );
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "fly"})),
        (false, json!("不认识的操作 fly"))
    );
    assert_eq!(
        kept(&m, json!({"id": kid})),
        (false, json!("不认识的操作 None"))
    );
    // its title, pinned, read, its workspace
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "title", "title": "The list"})),
        (true, json!({}))
    );
    assert_eq!(kept(&m, json!({"id": kid, "do": "pin"})), (true, json!({})));
    assert_eq!(
        (
            &k(&m)["title"],
            k(&m)["pinned"].as_f64().is_some_and(|p| p > 0.0)
        ),
        (&json!("The list"), true)
    );
    assert_eq!(
        m.keep.kept_now()[&kid]["title"],
        json!("The list"),
        "the page's list is put together anew"
    );
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "pin", "on": false})),
        (true, json!({}))
    );
    assert!(!py::truthy(&k(&m)["pinned"]));
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "space", "space": "sp-none"})),
        (false, json!("没有这个工作区"))
    );
    let sp = m
        .book
        .space_add("Software", &[w.folder("home/sw")], None, "", None)
        .unwrap();
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "space", "space": sp})),
        (true, json!({}))
    );
    assert_eq!(k(&m)["space"], json!(sp));
    // deleted only once archived; archiving a running one stops it first
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "delete"})),
        (false, json!("先归档，才能删除"))
    );
    assert!(m.ended.lock().unwrap().is_empty());
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "archive"})),
        (true, json!({}))
    );
    assert_eq!(*m.ended.lock().unwrap(), [500]);
    assert!(py::truthy(&k(&m)["archived"]));
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "stop"})),
        (false, json!("它没有在这台机器的终端里跑，这里停不了"))
    );
    assert_eq!(
        kept(&m, json!({"id": kid, "do": "delete"})),
        (true, json!({}))
    );
    assert!(m.book.get(&kid).unwrap().is_none());
    // all that is unread, read
    assert_eq!(kept(&m, json!({"do": "seen_all"})), (true, json!({})));
}

#[test]
fn a_session_s_own_worktree_is_merged_and_cleared_away_only_when_nothing_runs_in_it() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let (_, r) = answer(m.keep.new_session(&obj(json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Fix the list", "worktree": true}))));
    let (kid, wt) = (
        r["kept"].as_str().unwrap().to_string(),
        format!("{app}/.claude/worktrees/fix-the-list"),
    );
    let merge = |b: Value| answer(m.keep.kept_act(&obj(b)));
    // another session runs in it
    m.rows.set(vec![session(json!({"id": "claude:other", "name": "other-1", "title": "A guest", "cwd": format!("{wt}/src"), "kept": "s-other"}))]);
    assert_eq!(
        merge(json!({"id": kid, "do": "merge"})),
        (
            false,
            json!("「A guest」还在这个 worktree 里跑：先停掉它，再合并")
        )
    );
    m.rows.set(vec![]);
    // a file git ignores would go with the folder: asked first
    std::fs::write(format!("{wt}/.gitignore"), ".env\n").unwrap();
    std::fs::write(format!("{wt}/notes.txt"), "notes\n").unwrap();
    for args in [&["add", "-A"][..], &["commit", "-q", "-m", "Notes"]] {
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&wt)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    std::fs::write(format!("{wt}/.env"), "KEY=made-up\n").unwrap();
    assert_eq!(
        merge(json!({"id": kid, "do": "merge"})),
        (
            false,
            json!({"ask": "ignored", "files": [".env"], "more": 0})
        )
    );
    assert!(Path::new(&wt).is_dir());
    assert_eq!(
        merge(json!({"id": kid, "do": "merge", "drop": true})),
        (
            true,
            json!("fix-the-list 的 1 个提交已合进 main，worktree 和分支都清掉了")
        )
    );
    assert!(!Path::new(&wt).exists() && Path::new(&format!("{app}/notes.txt")).is_file());
    assert_eq!(
        (
            m.book.get(&kid).unwrap().unwrap()["wt"].clone(),
            *m.rows.places.0.lock().unwrap()
        ),
        (json!(""), 1)
    );
    assert_eq!(
        merge(json!({"id": kid, "do": "merge"})),
        (false, json!("这条会话没有 Sturnus 给它开的 worktree"))
    );
}

#[test]
fn the_folders_of_this_machine_and_how_terminals_are_opened_and_closed() {
    let w = world();
    let m = made(&w, vec![], nothing);
    for d in [
        "home/pick/beta",
        "home/pick/Alpha",
        "home/pick/.hidden",
        "home/pick/gamma",
    ] {
        w.folder(d);
    }
    std::fs::write(w.p("home/pick/a-file"), "x").unwrap();
    std::os::unix::fs::symlink(w.p("home/pick/beta"), w.p("home/pick/delta")).unwrap();
    let (ok, r) = answer(m.keep.act("dirs", &obj(json!({"path": "~/pick"}))));
    assert_eq!(
        (ok, r),
        (
            true,
            json!({"path": w.p("home/pick"), "show": "~/pick", "dirs": ["Alpha", "beta", "delta", "gamma"], "more": 0})
        )
    );
    let none = w.p("home/none");
    assert_eq!(
        act(&m, "dirs", json!({"path": none})),
        (false, format!("没有这个目录：{none}"))
    );
    assert_eq!(
        answer(m.keep.act("dirs", &obj(json!({})))).1["show"],
        json!("~")
    );
    // how many days a session may rest
    for bad in [
        json!(-1),
        json!(366),
        json!("soon"),
        json!(null),
        json!("nan"),
    ] {
        assert_eq!(
            act(&m, "terminal", json!({"rest_days": bad})),
            (false, "天数要在 0 到 365 之间".into()),
            "{bad}"
        );
    }
    assert_eq!(
        act(&m, "terminal", json!({"rest_days": "3"})),
        (true, "空闲 3 天的会话会自动关掉终端".into())
    );
    assert_eq!(
        act(&m, "terminal", json!({"rest_days": 0.5})),
        (true, "空闲 0.5 天的会话会自动关掉终端".into())
    );
    assert_eq!(
        (m.cfg.get("rest_days"), Config::load().get("rest_days")),
        (json!(0.5), json!(0.5)),
        "set, and saved"
    );
    assert_eq!(
        act(&m, "terminal", json!({"rest_days": 0})),
        (true, "不再自动关掉空闲会话的终端".into())
    );
    // the way new terminals are opened: only one this machine has (asked with a PATH that holds neither Zellij nor
    // tmux: a folder of the test's own, as the system's folders have tmux on a Linux that installed it)
    {
        let mut bare = p13::EnvGuard::new();
        bare.set("PATH", w.p("home/pick"));
        for way in [json!("tmux-window"), json!("carrier-pigeon"), json!(null)] {
            assert_eq!(
                act(&m, "terminal", json!({"way": way})),
                (false, "这台机器上用不了这种打开方式".into())
            );
        }
    }
    // what another agent would be told: only for an agent, of a session there is
    assert_eq!(
        act(&m, "handover", json!({"id": "s-none", "kind": "codex"})),
        (false, "选一个 agent".into())
    );
    let kid = stopped(
        &w,
        &m,
        &w.folder("home/proj"),
        "conv-h",
        "Fix the list",
        "fixer",
    );
    assert_eq!(
        act(&m, "handover", json!({"id": kid, "kind": "shell"})),
        (false, "选一个 agent".into())
    );
    let (ok, r) = answer(m.keep.act(
        "handover",
        &obj(json!({"id": kid, "kind": "codex", "text": "mind the tests"})),
    ));
    assert!(
        ok && r["note"].as_str().unwrap().contains("mind the tests"),
        "{r}"
    );
    assert_eq!(r["file"], json!(w.p(&format!("state/handover/{kid}.md"))));
}

#[test]
fn a_phone_s_keys_go_only_to_the_prompt_it_showed() {
    let w = world();
    let m = made(&w, vec![], nothing);
    m.rows.set(vec![session(json!({}))]);
    let typed = "（试用）会在 work-1 的终端里输入";
    let changed = "它的提示刚变了：看一眼屏幕再按";
    assert_eq!(
        act(&m, "type", json!({"id": "claude:abc", "text": "y"})),
        (true, typed.into())
    );
    assert_eq!(
        act(&m, "type", json!({"id": "claude:none", "text": "y"})),
        (false, "这个会话不在 Zellij 或 tmux 里".into())
    );
    // with the phone's part not there, nobody can say which prompt it is at: the keys go nowhere
    assert_eq!(
        act(
            &m,
            "type",
            json!({"id": "claude:abc", "text": "y", "seen": ""})
        ),
        (false, changed.into())
    );
    let phone = Arc::new(AtPrompt::default());
    m.keep.phone.set(Some(phone.clone() as Arc<dyn api::Phone>));
    assert_eq!(
        act(
            &m,
            "type",
            json!({"id": "claude:abc", "text": "y", "seen": ""})
        ),
        (true, typed.into())
    );
    assert_eq!(
        act(
            &m,
            "type",
            json!({"id": "claude:abc", "text": "y", "seen": null})
        ),
        (true, typed.into())
    );
    *phone.0.lock().unwrap() = "Allow the edit?".into();
    assert_eq!(
        act(
            &m,
            "type",
            json!({"id": "claude:abc", "text": "y", "seen": ""})
        ),
        (false, changed.into())
    );
    assert_eq!(
        act(
            &m,
            "type",
            json!({"id": "claude:abc", "text": "y", "seen": "Allow the edit?"})
        ),
        (true, typed.into())
    );
    assert_eq!(m.rows.notes().len(), 4);
}

#[test]
fn the_sessions_a_restart_ended_are_offered_once_to_go_on_together() {
    let w = world();
    let m = made(&w, vec![], tmux_opens);
    let boot = sturnus_deck::util::boot_time();
    let row = |id: &str, over: Value| {
        let mut k = obj(
            json!({"id": id, "archived": null, "live": null, "ended": {"why": "restart", "at": boot - 60.0}}),
        );
        k.extend(obj(over));
        k
    };
    let kept = [
        row("k1", json!({})),
        row("k2", json!({"archived": 5})),
        row("k3", json!({"live": "claude:abc"})),
        row(
            "k4",
            json!({"ended": {"why": "stopped", "at": boot - 60.0}}),
        ),
        row(
            "k5",
            json!({"ended": {"why": "restart", "at": boot - 15.0 * 86400.0}}),
        ),
        row("k6", json!({"ended": null})),
    ];
    assert_eq!(m.keep.recover_view(&kept), ["k1"]);
    // the offer put away: not made again for this start of the machine, by this deck or the next
    assert_eq!(
        answer(m.keep.act("recover", &obj(json!({})))),
        (true, json!({}))
    );
    assert!(m.keep.recover_view(&kept).is_empty());
    assert!(
        made(&w, vec![], nothing)
            .keep
            .recover_view(&kept)
            .is_empty()
    );
}

// ---------- the part as a plugin: its routes and actions through the web side ----------

#[test]
fn the_plugin_answers_the_page_with_its_routes_and_actions() {
    use sturnus_deck::access::Access;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let (proj, m) = (w.p("home/app"), made(&w, vec![], nothing));
    repo(&proj);
    // a session with a conversation of two turns and a picture, in a repository with a change
    let file = w.p("home/.claude/projects/-p/conv-r.jsonl");
    std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
    let (at, mine) = ("2026-11-19T10:00:00.000Z", png(64, 48, 600));
    let lines = [
        json!({"type": "user", "cwd": proj, "timestamp": at, "message": {"role": "user", "content": [{"type": "text", "text": "look at the heron"}, cc_pic(&mine, "png")]}}).to_string(),
        said_line("assistant", "A grey heron, standing still.", at),
    ];
    std::fs::write(&file, lines.join("\n") + "\n").unwrap();
    m.book
        .learn(&[json!({"kind": "claude", "conv": "conv-r", "path": file, "folder": proj, "began": 1_700_000_000, "at": 1_700_000_400, "title": "Birds", "name": "birder"})], None)
        .unwrap();
    let kid = m.book.all().unwrap()[0]["id"].as_str().unwrap().to_string();
    std::fs::write(format!("{proj}/new.txt"), "one\ntwo\n").unwrap();
    // a live session too, in no record: its conversation is read from its file
    let loose = w.p("home/.claude/projects/-p/conv-l.jsonl");
    std::fs::write(&loose, said_line("user", "a loose word", at) + "\n").unwrap();
    std::fs::create_dir_all(w.p("home/.claude/projects/-p/conv-l/subagents")).unwrap();
    std::fs::write(
        w.p("home/.claude/projects/-p/conv-l/subagents/agent-abc123.jsonl"),
        said_line("user", "a sub-agent's word", at) + "\n",
    )
    .unwrap();
    m.rows.set(vec![session(
        json!({"id": "claude:loose", "session": "conv-l", "transcript": loose}),
    )]);

    let page = w.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let (rows, book, cfg, told, jobs) = (
        m.rows.clone(),
        m.book.clone(),
        m.cfg.clone(),
        m.told.clone(),
        m.jobs.clone(),
    );
    let (table, ran) = (m.table.clone(), m.ran.clone());
    drop(m);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: Option<Value>| -> Answer {
            let h = vec![
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
            web.handle(&req)
        };
        let json_of = |a: &Answer| -> Value {
            serde_json::from_slice(&a.body)
                .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&a.body)))
        };
        let get = |path: &str| {
            let a = ask("GET", path, None);
            (a.status, json_of(&a))
        };

        let (web_, book_, rows_) = (web.clone(), book.clone(), rows.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone())?;
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(rows_.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::ACCOUNTS,
                Arc::new(Arc::new(NoAccounts) as Arc<dyn api::Accounts>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(Summed(told.clone())) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(api::TASKS, Arc::new(jobs.clone() as Arc<dyn api::Tasks>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        // (the terminals over the test's table and its `run()` that starts nothing; a recorder for what is ended)
        let cache = sturnus_base::paths::cache();
        let asked = ran.clone();
        let runner = move |argv: &[String], _: u64, _: Option<&Env>| {
            asked.lock().unwrap().push(argv.to_vec());
            Ran::new(1, "", "")
        };
        let terms = Arc::new(
            sturnus_terms::setup(
                Arc::new(|| json!({})),
                &cache,
                cache.join("none.wasm"),
                "0.0.0",
            )
            .with_procs(table)
            .with_run(Arc::new(runner)),
        );
        let part = kept::plugin(kept::Parts {
            terms,
            kill: Arc::new(|_| {}),
        });
        root.plugin(&part, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let keep = root.get::<Arc<dyn api::Kept>>(api::KEPT).unwrap();
        keep.kept_refresh().unwrap();

        // nobody signed in gets nothing
        let bare = Req::new(
            "GET",
            "/api/kept",
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788")],
        );
        assert_eq!(web.handle(&bare).status, 401);

        // the sessions that last: all of them, one with its conversations and terminals, none
        let (code, all) = get("/api/kept");
        assert_eq!(
            (
                code,
                &all["ok"],
                &all["kept"][0]["id"],
                &all["kept"][0]["title"]
            ),
            (200, &json!(true), &json!(kid), &json!("Birds"))
        );
        let (code, one) = get(&format!("/api/kept?id={kid}"));
        assert_eq!(
            (
                code,
                &one["ok"],
                &one["kept"]["segs"][0]["conv"],
                &one["kept"]["live"],
                &one["kept"]["show"]
            ),
            (
                200,
                &json!(true),
                &json!("conv-r"),
                &Value::Null,
                &json!("~/app")
            )
        );
        assert_eq!(
            get("/api/kept?id=s-none"),
            (404, json!({"ok": false, "msg": "找不到这条会话"}))
        );

        // what it changed in its folder, and one file's diff
        let (_, d) = get(&format!("/api/diff?kept={kid}"));
        assert_eq!(
            (&d["ok"], &d["branch"], &d["own"], &d["files"]),
            (
                &json!(true),
                &json!("main"),
                &json!(false),
                &json!([{"path": "new.txt", "add": 0, "del": 0, "state": "new"}])
            )
        );
        let (_, d) = get(&format!("/api/diff?kept={kid}&file=new.txt"));
        assert_eq!(
            (
                &d["ok"],
                &d["path"],
                d["diff"].as_str().unwrap().contains("+one\n+two\n"),
                &d["cut"]
            ),
            (&json!(true), &json!("new.txt"), true, &json!(false))
        );
        assert_eq!(
            get("/api/diff?kept=s-none").1,
            json!({"ok": false, "msg": "找不到这条会话"})
        );

        // its conversation, all of it from the record; asked again with its mark, it is not sent again
        let (_, t) = get(&format!("/api/transcript?kept={kid}"));
        assert_eq!(
            t["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["text"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["look at the heron", "A grey heron, standing still."]
        );
        assert_eq!(
            (&t["more"], t["sig"].as_str().map(str::len)),
            (&json!(false), Some(16))
        );
        let sig = t["sig"].as_str().unwrap();
        assert_eq!(
            get(&format!("/api/transcript?kept={kid}&have={sig}&n=x")).1,
            json!({"same": true, "sig": sig, "more": false})
        );
        // (never fewer than fifty are given)
        let (_, few) = get(&format!("/api/transcript?kept={kid}&n=1"));
        assert_eq!(
            (few["items"].as_array().map(Vec::len), &few["more"]),
            (Some(2), &json!(false))
        );
        // a live session's, from its file; a sub-agent's from beside it; none for one not there
        assert_eq!(
            get("/api/transcript?id=claude:loose").1["items"][0]["text"],
            json!("a loose word")
        );
        assert_eq!(
            get("/api/transcript?id=claude:loose&sub=abc123").1["items"][0]["text"],
            json!("a sub-agent's word")
        );
        assert_eq!(
            get("/api/transcript?id=claude:loose&sub=../../x").1,
            json!({"items": []})
        );
        assert_eq!(
            get("/api/transcript?id=claude:none").1,
            json!({"items": []})
        );

        // a picture of it, by where it is in the record: its bytes, kept by the browser for good, and nothing a page could run
        let h = t["items"][0]["pics"][0]["h"].as_str().unwrap();
        let a = ask(
            "GET",
            &format!("/api/pic?kept={kid}&seg=1&n=1&i=0&h={h}"),
            None,
        );
        assert_eq!((a.status, &a.body), (200, &mine));
        let heads: Vec<(&str, &str)> = a
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let len = mine.len().to_string();
        assert_eq!(
            heads,
            [
                ("Content-Type", "image/png"),
                ("Content-Length", len.as_str()),
                ("Cache-Control", "private, max-age=31536000, immutable"),
                ("X-Content-Type-Options", "nosniff"),
                ("Content-Security-Policy", "default-src 'none'")
            ]
        );
        for gone in [
            format!("/api/pic?kept={kid}&seg=1&n=1&i=0&h=0000"),
            format!("/api/pic?kept={kid}&seg=1&n=two"),
            format!("/api/pic?kept={kid}&n=1"),
            "/api/pic?seg=1&n=1".to_string(),
        ] {
            assert_eq!(
                get(&gone),
                (404, json!({"ok": false, "msg": "这张图片已经不在了"})),
                "{gone}"
            );
        }

        // where something was said
        let (_, s) = get("/api/search?q=%20grey%20heron%20");
        assert_eq!(
            (
                &s["ok"],
                &s["hits"][0]["kept"],
                &s["hits"][0]["title"],
                &s["hits"][0]["line"]
            ),
            (
                &json!(true),
                &json!(kid),
                &json!("Birds"),
                &json!("A grey heron, standing still.")
            )
        );
        assert_eq!(
            get("/api/search?q=albatross").1,
            json!({"ok": true, "hits": []})
        );

        // the actions, each by its name
        let post =
            |what: &str, body: Value| json_of(&ask("POST", &format!("/api/{what}"), Some(body)));
        assert_eq!(
            post("kept", json!({"id": kid, "do": "title", "title": "Herons"})),
            json!({"ok": true})
        );
        assert_eq!(get("/api/kept").1["kept"][0]["title"], json!("Herons"));
        assert_eq!(
            post("resume", json!({"id": "s-none"})),
            json!({"ok": false, "msg": "找不到这条会话"})
        );
        assert_eq!(
            post("new", json!({"kind": "vim"})),
            json!({"ok": false, "msg": "选一个 agent，或终端"})
        );
        assert_eq!(
            post("terminal", json!({"rest_days": 400})),
            json!({"ok": false, "msg": "天数要在 0 到 365 之间"})
        );
        assert_eq!(
            post("handover", json!({"id": kid, "kind": "vim"})),
            json!({"ok": false, "msg": "选一个 agent"})
        );
        assert_eq!(post("recover", json!({})), json!({"ok": true}));
        assert_eq!(
            post("dirs", json!({"path": "~/app"}))["show"],
            json!("~/app")
        );
        // the phone's part comes later than this one: until it is there its keys go nowhere, then to the prompt it showed
        let seen = json!({"id": "claude:abc", "text": "y", "seen": ""});
        rows.set(vec![session(json!({}))]);
        assert_eq!(
            post("type", seen.clone()),
            json!({"ok": false, "msg": "它的提示刚变了：看一眼屏幕再按"})
        );
        let phone = plugin_fn(api::PHONE, Inject::default(), move |ctx, _| {
            ctx.provide(
                api::PHONE,
                Arc::new(Arc::new(AtPrompt::default()) as Arc<dyn api::Phone>),
            )?;
            Ok(())
        });
        let fiber = root.plugin(&phone, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        tokio::task::yield_now().await;
        assert_eq!(
            post("type", seen.clone()),
            json!({"ok": true, "msg": "（试用）会在 work-1 的终端里输入"})
        );
        fiber.dispose().await;
        assert_eq!(
            post("type", seen),
            json!({"ok": false, "msg": "它的提示刚变了：看一眼屏幕再按"})
        );
    }));
}

// ---------- the same steps gone through by the Python and by this ----------

const SIDE: &str = r#"
import hashlib, importlib.machinery, importlib.util, json, os, re, subprocess, sys, threading, time, types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
K, T = S.K, S.T
root = sys.argv[2]
assert S.DRY, 'a deck to try things on: it types nowhere and ends nothing'
ran = []


def no_program(argv, timeout=10, **kw):
    """In place of the terminals' run(): tmux opens what it is asked to (pane %5), nothing else answers, nothing is started."""
    ran.append(list(argv))
    if 'new-session' in argv or 'new-window' in argv:
        return subprocess.CompletedProcess(argv, 0, '%5\n', '')
    if 'list-panes' in argv:
        return subprocess.CompletedProcess(argv, 0, '%5\twork\n', '')
    return subprocess.CompletedProcess(argv, 1, '', '')


assert T.A is S.A
T.run = no_program
T.procs = lambda: []  # (no process of this machine is read: the other side has a table with none)
S.A.pids = lambda: []
notes = []
D = type('D', (), {n: S.Deck.__dict__[n] for n in (
    'kept_view', 'kept_refresh', 'kept_live', 'kept_page', 'kept_words', 'kept_act', 'recover_view', 'recover', 'search', 'keep_talk', 'keep_whole',
    'keep_again', 'kept_items', 'kept_pic', 'kept_said', 'handover', 'launch', 'new_session', 'started', 'type_in', 'stop', 'take')})
d = D()
d.book = K.Book(os.path.join(root, 'state', 'sessions.db'))
d.cfg, d.lock, d.keep_lock = S.config(), threading.Lock(), threading.RLock()
d.state, d.kept, d.everyone, d.items = {}, {}, [], {}
d.launched, d.pending, d.linking = {}, {}, {}
d.note = lambda text, ok=True: notes.append(text)
d.meta_of = lambda k, l, now: None
d.stories = types.SimpleNamespace(data={})
d.projects = types.SimpleNamespace(places={'x': 1})
d.recovered = d.book.meta('recover')
d.scope = None
d.scope_at = lambda cwd: d.scope
d.task_brief = lambda t: 'Do this: ' + t['title']
known = {}


def tags():
    """Every session and workspace of the record not met before gets a name both sides give alike."""
    new = sorted((k for k in d.book.all() if k['id'] not in known), key=lambda k: (k['name'] or '', k['title'] or '', k['folder'] or ''))
    for k in new:
        known[k['id']] = f'<K{sum(1 for v in known.values() if v.startswith("<K")) + 1}>'
    for sp in sorted((x for x in d.book.spaces() if x['id'] not in known), key=lambda x: x['name']):
        known[sp['id']] = f'<S{sum(1 for v in known.values() if v.startswith("<S")) + 1}>'


def near(v, now):
    """A time that is now, said so (both sides read the clock at their own moment)."""
    if isinstance(v, dict):
        return {k: near(x, now) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [near(x, now) for x in v]
    if isinstance(v, (int, float)) and not isinstance(v, bool) and abs(v - now) < 3600:
        return 'now'
    return v


def said_of(r):
    text = json.dumps(near(r, time.time()))
    text = text.replace(json.dumps(root)[1:-1], '<R>')
    for real, tag in known.items():
        text = text.replace(real, tag)
    return json.loads(re.sub(r'\b[0-9a-f]{12}\b', '<M>', text))  # (the mark of what was opened: made by chance)


def opened():
    """What tmux was last asked to open, from `new-session` / `new-window` on; and what was told since the last look."""
    call = next((a for a in reversed(ran) if 'new-session' in a or 'new-window' in a), None)
    i = next((i for i, x in enumerate(call or []) if x in ('new-session', 'new-window')), 0)
    out = {'asked': call[i:] if call else None, 'launched': list(d.launched.values()), 'pending': list(d.pending.values()),
           'linking': [l['task'] and S.A.task_get(l['task'])['title'] for l in d.linking.values()], 'notes': notes[:]}
    ran.clear(), d.launched.clear(), d.pending.clear(), d.linking.clear(), notes.clear()
    return out


plan = open(sys.argv[3], encoding='utf-8').read().replace('<R>', json.dumps(root)[1:-1])
out = []
for st in json.loads(plan):
    text = json.dumps(st).replace('"<NOW>"', repr(time.time()))
    for real, tag in known.items():
        text = text.replace(tag, real)
    st = json.loads(text)
    do, r = st['do'], None
    if do == 'mkdir':
        os.makedirs(st['p'], exist_ok=True)
    elif do == 'write':
        os.makedirs(os.path.dirname(st['p']), exist_ok=True)
        with open(st['p'], 'a' if st.get('more') else 'w', encoding='utf-8') as f:
            f.write(st['text'])
    elif do == 'git':
        g = subprocess.run(['git', '-C', st['cwd'], *st['args']], capture_output=True, text=True)
        r = [g.returncode, g.stdout.strip()]
    elif do == 'repo_of':
        r = S.repo_of(st['p'])
    elif do == 'main_branch':
        r = S.main_branch(st['p'])
    elif do == 'worktree_add':
        r = S.worktree_add(st['p'], st['want'])
    elif do == 'git_status':
        r = S.git_status(st['p'], st['ignored'])
    elif do == 'worktree_gone':
        S.worktree_gone(st['p'], st['branch'], st['force'])
    elif do == 'worktree_done':
        r = S.worktree_done(st['p'], st['made'], st['drop'])
    elif do == 'changes':
        r = S.changes(st['p'], st['one'])
    elif do == 'agent_argv':
        r = S.agent_argv(st['cfg'], st['kind'], st['conv'], st['name'], st['prompt'])
    elif do == 'kept_words':
        r = D.kept_words(K.No(*st['args']))
    elif do == 'cfg':
        d.cfg.update(st['set'])
    elif do == 'learn':
        r = d.book.learn(st['convs'])
    elif do == 'bind':
        r = d.book.bind(st['rows'], st['now'])
    elif do == 'set':
        d.book.set(st['kid'], **st['f'])
    elif do == 'space_add':
        r = d.book.space_add(st['name'], st['paths'])
    elif do == 'rows':
        d.everyone = st['rows']
    elif do == 'everyone':
        r = d.everyone
    elif do == 'tasks':
        d.state['tasks'] = st['tasks']
    elif do == 'stories':
        d.stories.data = st['data']
    elif do == 'scope':
        d.scope = st['scope'] and tuple(st['scope'])
    elif do == 'kept_refresh':
        d.kept_refresh()
        r = [d.state.get('kept'), d.state.get('spaces'), d.kept]
    elif do == 'kept_view':
        rows = st['rows']
        r = [d.kept_view(rows), rows]
    elif do == 'kept_page':
        r = d.kept_page(st['kid'])
    elif do == 'kept_act':
        r = [d.kept_act(st['b']), d.projects.places]
    elif do == 'launch':
        r = [d.launch(st['kid'], st['prompt'], st['group'], st['kind']), opened()]
    elif do == 'new_session':
        r = [d.new_session(st['b']), opened()]
    elif do == 'type_in':
        r = [d.type_in(st['s'], st['text'], st['enter']), opened()['notes']]
    elif do == 'kept_said':
        r = d.kept_said(st['kid'], st['limit'])
    elif do == 'kept_items':
        r = d.kept_items(st['kid'], st['limit'])
    elif do == 'kept_pic':
        got = d.kept_pic(st['kid'], st['seg'], st['n'], st['i'], st['h'])
        r = got and [got[0], hashlib.sha1(got[1]).hexdigest()]
    elif do == 'search':
        r = d.search(st['q'])
    elif do == 'handover':
        note, f = d.handover(st['kid'], 'codex', st['words'])
        r = [note, f, open(f, encoding='utf-8').read() if f else None]
    elif do == 'recover_view':
        r = d.recover_view(st['kept'])
    elif do == 'recover_now':
        r = d.recover_view(list(d.kept.values()))
    elif do == 'recover':
        r = [d.recover(st['b']), opened()]
    elif do == 'record':
        k = d.book.get(st['kid'])
        r = k and {f: k[f] for f in st['f']}
    else:
        raise SystemExit(f'no such step: {do}')
    tags()
    out.append(said_of(r))
sys.stdout.write(json.dumps(out))
"#;

/// What this side says of a step, as the Python's side says it: times that are now said so, the test's folder, the
/// record's ids and the marks of what was opened by the names both sides give them.
fn said_of(r: Value, root: &str, known: &[(String, String)]) -> Value {
    fn near(v: Value, now: f64) -> Value {
        match v {
            Value::Object(o) => {
                Value::Object(o.into_iter().map(|(k, x)| (k, near(x, now))).collect())
            }
            Value::Array(a) => Value::Array(a.into_iter().map(|x| near(x, now)).collect()),
            Value::Number(n) if n.as_f64().is_some_and(|n| (n - now).abs() < 3600.0) => {
                "now".into()
            }
            v => v,
        }
    }
    let inside = |s: &str| {
        let text = py::dumps(&json!(s), true);
        text[1..text.len() - 1].to_string()
    };
    let mut text = py::dumps(&near(r, sturnus_base::now()), true).replace(&inside(root), "<R>");
    for (real, tag) in known {
        text = text.replace(real, tag);
    }
    py::loads(
        &regex::Regex::new(r"\b[0-9a-f]{12}\b")
            .unwrap()
            .replace_all(&text, "<M>"),
    )
    .unwrap()
}

/// `tags()` of the Python's side.
fn tags(book: &Book, known: &mut Vec<(String, String)>) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut new: Vec<Obj> = book
        .all()
        .unwrap()
        .into_iter()
        .filter(|k| !known.iter().any(|(id, _)| *id == text(&k["id"])))
        .collect();
    new.sort_by_key(|k| (text(&k["name"]), text(&k["title"]), text(&k["folder"])));
    for k in new {
        let n = known.iter().filter(|(_, t)| t.starts_with("<K")).count() + 1;
        known.push((text(&k["id"]), format!("<K{n}>")));
    }
    let mut new: Vec<Obj> = book
        .spaces()
        .unwrap()
        .into_iter()
        .filter(|x| !known.iter().any(|(id, _)| *id == text(&x["id"])))
        .collect();
    new.sort_by_key(|x| text(&x["name"]));
    for sp in new {
        let n = known.iter().filter(|(_, t)| t.starts_with("<S")).count() + 1;
        known.push((text(&sp["id"]), format!("<S{n}>")));
    }
}

/// `opened()` of the Python's side.
fn opened_since(m: &Made) -> Value {
    let asked = {
        let ran = m.ran.lock().unwrap();
        ran.iter()
            .rev()
            .find(|a| a.iter().any(|x| x == "new-session" || x == "new-window"))
            .map(|call| {
                let i = call
                    .iter()
                    .position(|x| x == "new-session" || x == "new-window")
                    .unwrap();
                call[i..].to_vec()
            })
    };
    let values = |v: &Mutex<Vec<(String, Obj)>>| -> Vec<Obj> {
        v.lock().unwrap().iter().map(|(_, l)| l.clone()).collect()
    };
    let linking: Vec<Value> = values(&m.rows.linking)
        .iter()
        .map(|l| match l["task"].as_str() {
            Some(t) => sturnus_mail::task_get(t).unwrap()["title"].clone(),
            None => l["task"].clone(),
        })
        .collect();
    let pending: Vec<String> = m
        .rows
        .pending
        .lock()
        .unwrap()
        .iter()
        .map(|(_, n)| n.clone())
        .collect();
    let out = json!({"asked": asked, "launched": values(&m.rows.launched), "pending": pending, "linking": linking, "notes": m.rows.notes()});
    m.ran.lock().unwrap().clear();
    m.rows.launched.lock().unwrap().clear();
    m.rows.pending.lock().unwrap().clear();
    m.rows.linking.lock().unwrap().clear();
    m.rows.notes.lock().unwrap().clear();
    out
}

fn done(d: anyhow::Result<(bool, Reply)>) -> Value {
    let (ok, v) = answer(d);
    json!([ok, v])
}

/// One step of the plan, on this side.
fn step(m: &Made, st: &Value) -> Value {
    let s = |k: &str| st[k].as_str().unwrap_or_else(|| panic!("{k} of {st}"));
    let list = |k: &str| st[k].as_array().unwrap().clone();
    let flag = |k: &str| st[k].as_bool().unwrap();
    match s("do") {
        "mkdir" => {
            std::fs::create_dir_all(s("p")).unwrap();
            Value::Null
        }
        "write" => {
            use std::io::Write;
            std::fs::create_dir_all(Path::new(s("p")).parent().unwrap()).unwrap();
            let more = st["more"].as_bool().unwrap_or(false);
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(more)
                .truncate(!more)
                .open(s("p"))
                .unwrap();
            f.write_all(s("text").as_bytes()).unwrap();
            Value::Null
        }
        "git" => {
            let args: Vec<String> = list("args")
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect();
            let g = std::process::Command::new("git")
                .arg("-C")
                .arg(s("cwd"))
                .args(&args)
                .output()
                .unwrap();
            json!([g.status.code(), String::from_utf8_lossy(&g.stdout).trim()])
        }
        "repo_of" => kept::repo_of(s("p")).map_or(Value::Null, |(a, b, c)| json!([a, b, c])),
        "main_branch" => kept::main_branch(s("p")).into(),
        "worktree_add" => match kept::worktree_add(s("p"), s("want")) {
            Ok((path, branch)) => json!([true, path, branch]),
            Err(why) => json!([false, why, ""]),
        },
        "git_status" => json!(kept::git_status(s("p"), flag("ignored"))),
        "worktree_gone" => {
            kept::worktree_gone(s("p"), s("branch"), flag("force"));
            Value::Null
        }
        "worktree_done" => match kept::worktree_done(s("p"), s("made"), flag("drop")) {
            (ok, kept::Merged::Words(w)) => json!([ok, w]),
            (ok, kept::Merged::Ask(a)) => json!([ok, a]),
        },
        "changes" => kept::changes(s("p"), s("one")).map_or(Value::Null, Value::Object),
        "agent_argv" => json!(kept::agent_argv(
            &st["cfg"],
            s("kind"),
            s("conv"),
            s("name"),
            s("prompt")
        )),
        "kept_words" => {
            let args: Vec<String> = list("args")
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect();
            kept::kept_words(&args).into()
        }
        "cfg" => {
            m.cfg.set(obj(st["set"].clone())).unwrap();
            Value::Null
        }
        "learn" => json!(m.book.learn(&list("convs"), None).unwrap()),
        "bind" => json!(
            m.book
                .bind(&list("rows"), st["now"].as_f64(), 0.0, None)
                .unwrap()
        ),
        "set" => {
            m.book.set(s("kid"), &st["f"]).unwrap();
            Value::Null
        }
        "space_add" => {
            let paths: Vec<String> = list("paths")
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect();
            m.book
                .space_add(s("name"), &paths, None, "", None)
                .unwrap()
                .into()
        }
        "rows" => {
            m.rows.set(list("rows").into_iter().map(obj).collect());
            Value::Null
        }
        "everyone" => json!(*m.rows.everyone.lock().unwrap().clone()),
        "tasks" => {
            api::Sessions::state_put(&*m.rows, obj(json!({"tasks": st["tasks"]})));
            Value::Null
        }
        "stories" => {
            *m.told.0.lock().unwrap() = obj(st["data"].clone());
            Value::Null
        }
        "scope" => {
            *m.jobs.0.lock().unwrap() = st["scope"]
                .as_array()
                .map(|x| (x[0].as_str().unwrap().into(), x[1].as_str().unwrap().into()));
            Value::Null
        }
        "kept_refresh" => {
            m.keep.kept_refresh().unwrap();
            let state = api::Sessions::state(&*m.rows);
            json!([state.get("kept"), state.get("spaces"), *m.keep.kept_now()])
        }
        "kept_view" => {
            let mut rows: Vec<Obj> = list("rows").into_iter().map(obj).collect();
            let (kept, spaces) = m.keep.kept_view(&mut rows).unwrap();
            json!([[kept, spaces], rows])
        }
        "kept_page" => m
            .keep
            .kept_page(s("kid"))
            .unwrap()
            .map_or(Value::Null, Value::Object),
        // (the Python's places: one made-up entry, gone when they are worked out anew)
        "kept_act" => {
            let r = done(m.keep.kept_act(&obj(st["b"].clone())));
            json!([
                r,
                if *m.rows.places.0.lock().unwrap() == 0 {
                    json!({"x": 1})
                } else {
                    json!({})
                }
            ])
        }
        "launch" => json!([
            done(
                m.keep
                    .launch(s("kid"), s("prompt"), s("group"), s("kind"), false)
            ),
            opened_since(m)
        ]),
        "new_session" => json!([
            done(m.keep.new_session(&obj(st["b"].clone()))),
            opened_since(m)
        ]),
        "type_in" => {
            let (ok, words) = m
                .keep
                .type_in(st["s"].as_object(), s("text"), flag("enter"));
            json!([[ok, words], opened_since(m)["notes"]])
        }
        "kept_said" => {
            let (items, more) = m
                .keep
                .kept_said(s("kid"), st["limit"].as_i64().unwrap())
                .unwrap();
            json!([items, more])
        }
        "kept_items" => json!(
            m.keep
                .kept_items(s("kid"), st["limit"].as_i64().unwrap())
                .unwrap()
        ),
        "kept_pic" => {
            use sha1::Digest;
            let n = |k: &str| st[k].as_i64().unwrap();
            match m
                .keep
                .kept_pic(s("kid"), n("seg"), n("n"), n("i"), s("h"))
                .unwrap()
            {
                Some((t, bytes)) => json!([
                    t,
                    sha1::Sha1::digest(&bytes)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                ]),
                None => Value::Null,
            }
        }
        "search" => json!(m.keep.search(s("q")).unwrap()),
        "handover" => {
            let (note, f) = m.keep.handover(s("kid"), s("words")).unwrap();
            let text = if f.is_empty() {
                Value::Null
            } else {
                std::fs::read_to_string(&f).unwrap().into()
            };
            json!([note, f, text])
        }
        "recover_view" => {
            let kept: Vec<Obj> = list("kept").into_iter().map(obj).collect();
            json!(m.keep.recover_view(&kept))
        }
        "recover_now" => {
            let kept: Vec<Obj> = m.keep.kept_now().values().cloned().map(obj).collect();
            json!(m.keep.recover_view(&kept))
        }
        "recover" => json!([done(m.keep.recover(&obj(st["b"].clone()))), opened_since(m)]),
        "record" => match m.book.get(s("kid")).unwrap() {
            Some(k) => Value::Object(
                list("f")
                    .iter()
                    .map(|f| {
                        (
                            f.as_str().unwrap().to_string(),
                            k[f.as_str().unwrap()].clone(),
                        )
                    })
                    .collect(),
            ),
            None => Value::Null,
        },
        other => panic!("no such step: {other}"),
    }
}

/// The plan gone through on both sides, each in a world of its own, and what each step gave compared.
fn both_sides(plan: Vec<Value>) {
    // the Python's side, in its own folders
    let held = p13::serial();
    let (_py_tmp, py_root) = p13::root("kept-py");
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj",
    ] {
        std::fs::create_dir_all(py_root.join(d)).unwrap();
    }
    let plan_text = py::dumps(&json!(plan), true);
    let plan_file = py_root.join("plan.json");
    std::fs::write(&plan_file, &plan_text).unwrap();
    let py_side = p13::python(
        &py_root,
        SIDE,
        &[&py_root.to_string_lossy(), &plan_file.to_string_lossy()],
        &env_of(&py_root),
    );
    drop(held);
    // this side
    let w = world();
    let m = made(&w, vec![], tmux_places);
    let root = w.dir.to_string_lossy().into_owned();
    let inside = |s: &str| {
        let text = py::dumps(&json!(s), true);
        text[1..text.len() - 1].to_string()
    };
    let mine: Value = py::loads(&plan_text.replace("<R>", &inside(&root))).unwrap();
    let (mut known, mut rust_side): (Vec<(String, String)>, Vec<Value>) = (vec![], vec![]);
    for st in mine.as_array().unwrap() {
        let mut text =
            py::dumps(st, true).replace("\"<NOW>\"", &format!("{:?}", sturnus_base::now()));
        for (real, tag) in &known {
            text = text.replace(tag, real);
        }
        let r = step(&m, &py::loads(&text).unwrap());
        tags(&m.book, &mut known);
        rust_side.push(said_of(r, &root, &known));
    }
    p13::same(&plan, &py_side, &rust_side);
}

#[test]
fn the_git_helpers_as_the_python_s_do() {
    let git = |cwd: &str, args: &[&str]| json!({"do": "git", "cwd": cwd, "args": args});
    let (app, wt, wt2) = (
        "<R>/home/app",
        "<R>/home/app/.claude/worktrees/fix-the-list",
        "<R>/home/app/.claude/worktrees/fix-the-list-2",
    );
    both_sides(vec![
        json!({"do": "mkdir", "p": "<R>/home/plain"}),
        json!({"do": "mkdir", "p": format!("{app}/src")}),
        git(app, &["init", "-q", "-b", "main"]),
        // Compare the actual paths. The reference reads a quoted path as its literal name.
        git(app, &["config", "core.quotePath", "false"]),
        json!({"do": "write", "p": format!("{app}/README"), "text": "the app\n"}),
        json!({"do": "write", "p": format!("{app}/src/a.txt"), "text": "one\ntwo\nthree\n"}),
        git(app, &["add", "-A"]),
        git(app, &["commit", "-q", "-m", "First"]),
        // the repository a folder is in, and the branch work is merged into
        json!({"do": "repo_of", "p": app}),
        json!({"do": "repo_of", "p": format!("{app}/src")}),
        json!({"do": "repo_of", "p": "<R>/home/plain"}),
        json!({"do": "repo_of", "p": "<R>/home/none"}),
        json!({"do": "repo_of", "p": ""}),
        json!({"do": "main_branch", "p": app}),
        // a worktree and a branch of its own for a session; a second of the same name; none outside a repository
        json!({"do": "worktree_add", "p": format!("{app}/src"), "want": "Fix the list!"}),
        json!({"do": "worktree_add", "p": app, "want": "Fix the list!"}),
        json!({"do": "worktree_add", "p": "<R>/home/plain", "want": "x"}),
        json!({"do": "worktree_add", "p": app, "want": "修一下 列表 — and a name far longer than forty characters allows"}),
        git(app, &["worktree", "list", "--porcelain"]),
        git(app, &["status", "--porcelain", "--ignored"]),
        json!({"do": "repo_of", "p": wt}),
        json!({"do": "main_branch", "p": wt}),
        // what a session changed in it: a file changed, one staged and changed again, one new, one renamed
        json!({"do": "changes", "p": wt, "one": ""}),
        json!({"do": "write", "p": format!("{wt}/README"), "text": "the app\nwith a line more\n"}),
        json!({"do": "write", "p": format!("{wt}/src/a.txt"), "text": "one\n2\nthree\n"}),
        git(wt, &["add", "src/a.txt"]),
        json!({"do": "write", "p": format!("{wt}/src/a.txt"), "text": "one\n2\n3\n"}),
        json!({"do": "write", "p": format!("{wt}/notes 新.txt"), "text": "notes\n"}),
        json!({"do": "git_status", "p": wt, "ignored": false}),
        json!({"do": "changes", "p": wt, "one": ""}),
        json!({"do": "changes", "p": wt, "one": "README"}),
        json!({"do": "changes", "p": wt, "one": "notes 新.txt"}),
        json!({"do": "changes", "p": wt, "one": "none.txt"}),
        json!({"do": "changes", "p": wt, "one": "../../../README"}),
        json!({"do": "changes", "p": "<R>/home/plain", "one": ""}),
        json!({"do": "changes", "p": app, "one": ""}),
        // merged and taken away: not with changes not committed, not on another branch, not from the main checkout
        json!({"do": "worktree_done", "p": wt, "made": "fix-the-list", "drop": false}),
        json!({"do": "write", "p": format!("{wt}/.gitignore"), "text": ".env\nnode_modules/\n"}),
        git(wt, &["add", "-A"]),
        git(wt, &["commit", "-q", "-m", "The list, fixed"]),
        git(wt, &["mv", "README", "READ.me"]),
        json!({"do": "git_status", "p": wt, "ignored": true}),
        git(wt, &["commit", "-q", "-m", "Renamed"]),
        json!({"do": "changes", "p": wt, "one": ""}),
        json!({"do": "worktree_done", "p": wt, "made": "another-branch", "drop": false}),
        json!({"do": "worktree_done", "p": app, "made": "", "drop": false}),
        json!({"do": "worktree_done", "p": format!("{wt}/src"), "made": "", "drop": false}),
        json!({"do": "worktree_done", "p": "<R>/home/plain", "made": "", "drop": false}),
        // files git ignores would go with the folder: asked first
        json!({"do": "write", "p": format!("{wt}/.env"), "text": "KEY=made-up\n"}),
        json!({"do": "write", "p": format!("{wt}/node_modules/x/index.js"), "text": "x\n"}),
        json!({"do": "git_status", "p": wt, "ignored": true}),
        json!({"do": "worktree_done", "p": wt, "made": "fix-the-list", "drop": false}),
        // the main checkout on another branch, or moved on: nothing merged
        git(app, &["checkout", "-q", "-b", "side"]),
        json!({"do": "worktree_done", "p": wt, "made": "fix-the-list", "drop": true}),
        git(app, &["checkout", "-q", "main"]),
        json!({"do": "write", "p": format!("{app}/main.txt"), "text": "main moves on\n"}),
        git(app, &["add", "-A"]),
        git(app, &["commit", "-q", "-m", "Main moves on"]),
        json!({"do": "worktree_done", "p": wt, "made": "fix-the-list", "drop": true}),
        git(wt, &["rebase", "-q", "main"]),
        json!({"do": "worktree_done", "p": wt, "made": "fix-the-list", "drop": true}),
        git(app, &["log", "--format=%s"]),
        // one with nothing new; one just made, taken away again
        json!({"do": "worktree_done", "p": wt2, "made": "", "drop": false}),
        json!({"do": "worktree_add", "p": app, "want": "Gone soon"}),
        json!({"do": "worktree_gone", "p": format!("{app}/.claude/worktrees/gone-soon"), "branch": "gone-soon", "force": true}),
        json!({"do": "worktree_gone", "p": "<R>/home/plain", "branch": "x", "force": false}),
        git(app, &["worktree", "list", "--porcelain"]),
        git(app, &["branch", "--format=%(refname:short)"]),
    ]);
}

#[test]
fn the_record_s_views_and_what_is_said_and_opened_as_the_python_s_do() {
    use sha1::Digest;
    let git = |cwd: &str, args: &[&str]| json!({"do": "git", "cwd": cwd, "args": args});
    let (app, lib, repo) = ("<R>/home/app", "<R>/home/lib", "<R>/home/repo");
    let conv = |n: &str| format!("<R>/home/.claude/projects/-p/conv-{n}.jsonl");
    let at = |m: u32| format!("2026-11-19T10:{m:02}:00.000Z");
    let heron = png(64, 48, 600);
    let h: String = sha1::Sha1::digest(b64(&heron).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let a = [
        json!({"type": "user", "cwd": app, "timestamp": at(0), "message": {"role": "user", "content": [{"type": "text", "text": "look at the heron"}, cc_pic(&heron, "png")]}}).to_string(),
        said_line("assistant", "A grey heron, standing still.\nIt has not moved for an hour.", &at(1)),
        said_line("user", "and the kingfisher?", &at(2)),
        said_line("assistant", "Blue and quick.", &at(3)),
    ];
    let b = [json!({"type": "user", "cwd": lib, "timestamp": at(5), "message": {"role": "user", "content": "count the trout"}}).to_string(), said_line("assistant", "Seven TROUT, and a pike.", &at(6))];
    let learnt = |n: &str, kind: &str, folder: &str, title: &str, name: &str, path: String| json!({"kind": kind, "conv": format!("conv-{n}"), "path": path, "folder": folder, "began": 1_700_000_000, "at": 1_700_000_400, "title": title, "name": name});
    let row = |over: Value| {
        let mut r = obj(json!({
            "id": "claude:abc", "name": "birder", "kind": "claude", "session": "conv-a", "state": "idle", "since": 1_700_000_500, "at": 1_700_000_600, "born": 1_700_000_450,
            "pid": 4242, "pid_at": 1_700_000_450, "transcript": conv("a"), "home": app, "cwd": app,
            "loc": {"mux": "tmux", "session": "tmux:work", "pane": "%5", "sock": "<R>/tm/tmux-x/default"}, "title": "", "summary": "", "needs_you": "", "asks": [],
            "tool": null, "tool_at": null, "tool_end": null,
        }));
        r.extend(obj(over));
        Value::Object(r)
    };
    let act = |b: Value| json!({"do": "kept_act", "b": b});
    let new = |b: Value| json!({"do": "new_session", "b": b});
    let record = |kid: &str| json!({"do": "record", "kid": kid, "f": ["title", "titled", "pinned", "space", "archived", "folder", "kind", "name", "wt", "wt_branch", "seen"]});
    both_sides(vec![
        json!({"do": "mkdir", "p": app}),
        json!({"do": "mkdir", "p": lib}),
        json!({"do": "write", "p": conv("a"), "text": a.join("\n") + "\n"}),
        json!({"do": "write", "p": conv("b"), "text": b.join("\n") + "\n"}),
        // four sessions the record learns of: two with their conversations on disk, a Codex one with none, one whose folder is gone
        json!({"do": "learn", "convs": [
            learnt("a", "claude", app, "Birds", "birder", conv("a")),
            learnt("b", "claude", lib, "", "fisher", conv("b")),
            learnt("c", "codex", app, "Otters", "otter 1", String::new()),
            learnt("d", "claude", "<R>/home/gone", "Voles", "voler", conv("d")),
        ]}),
        json!({"do": "space_add", "name": "Work 工作", "paths": [app]}),
        json!({"do": "kept_refresh"}),
        json!({"do": "kept_page", "kid": "<K1>"}),
        json!({"do": "kept_page", "kid": "<K3>"}),
        json!({"do": "kept_page", "kid": "s-none"}),
        // what was said in one, the last of it, and its picture
        json!({"do": "kept_said", "kid": "<K1>", "limit": 200}),
        json!({"do": "kept_said", "kid": "<K2>", "limit": 0}),
        json!({"do": "kept_said", "kid": "<K3>", "limit": 5000}),
        json!({"do": "kept_said", "kid": "s-none", "limit": 200}),
        json!({"do": "kept_items", "kid": "<K1>", "limit": 2}),
        json!({"do": "kept_pic", "kid": "<K1>", "seg": 1, "n": 1, "i": 0, "h": ""}),
        json!({"do": "kept_pic", "kid": "<K1>", "seg": 1, "n": 1, "i": 0, "h": h[..16]}),
        json!({"do": "kept_pic", "kid": "<K1>", "seg": 1, "n": 1, "i": 0, "h": "0000000000000000"}),
        json!({"do": "kept_pic", "kid": "<K1>", "seg": 1, "n": 1, "i": 3, "h": ""}),
        json!({"do": "kept_pic", "kid": "<K2>", "seg": 1, "n": 1, "i": 0, "h": ""}),
        // more said since: the record's copy is brought up to date when asked
        json!({"do": "write", "p": conv("a"), "more": true, "text": said_line("user", "one more: the wren", &at(8)) + "\n" + &said_line("assistant", "Small, loud, in the hedge.", &at(9)) + "\n"}),
        json!({"do": "kept_said", "kid": "<K1>", "limit": 200}),
        // where something was said
        json!({"do": "search", "q": "heron"}),
        json!({"do": "search", "q": "trout"}),
        json!({"do": "search", "q": "the"}),
        json!({"do": "search", "q": "albatross"}),
        json!({"do": "search", "q": ""}),
        // what another agent is told when it takes one on: in the working language, with tasks and what was settled
        json!({"do": "handover", "kid": "<K1>", "words": ""}),
        json!({"do": "handover", "kid": "s-none", "words": ""}),
        json!({"do": "cfg", "set": {"work_lang": "en"}}),
        json!({"do": "tasks", "tasks": [
            {"title": "Count the birds", "shown": "doing", "now": "herons done", "next": "the wrens", "sessions": [{"sid": "claude:conv-a"}]},
            {"title": "By its name", "shown": "todo", "sessions": [{"name": "birder"}]},
            {"title": "Done long ago", "shown": "done", "sessions": [{"sid": "claude:conv-a"}]},
            {"title": "Another's", "shown": "doing", "sessions": [{"sid": "claude:conv-b"}]},
        ]}),
        json!({"do": "stories", "data": {"claude:conv-a": {"at": 5, "topics": [{"topic": "Where to count", "now": "at the river", "why": "the heron is there"}, {"topic": "When", "now": "at dawn"}]}}}),
        json!({"do": "handover", "kid": "<K1>", "words": "  Go on with the wrens. "}),
        json!({"do": "handover", "kid": "<K3>", "words": ""}),
        json!({"do": "cfg", "set": {"work_lang": "zh"}}),
        json!({"do": "handover", "kid": "<K2>", "words": ""}),
        // the person's word on a session
        act(json!({"id": "<K1>", "do": "title", "title": "Birds of the river"})),
        act(json!({"id": "<K1>", "do": "pin"})),
        act(json!({"id": "<K2>", "do": "pin", "on": false})),
        act(json!({"id": "<K1>", "do": "seen"})),
        act(json!({"id": "<K2>", "do": "space", "space": "<S1>"})),
        act(json!({"id": "<K2>", "do": "space", "space": "w-none"})),
        act(json!({"id": "<K2>", "do": "stop"})),
        act(json!({"id": "<K2>", "do": "merge"})),
        act(json!({"id": "<K2>", "do": "fly"})),
        act(json!({"id": "s-none", "do": "pin"})),
        act(json!({"do": "seen_all"})),
        act(json!({"id": "<K4>", "do": "delete"})),
        act(json!({"id": "<K4>", "do": "archive"})),
        json!({"do": "kept_refresh"}),
        act(json!({"id": "<K4>", "do": "archive", "on": false})),
        record("<K1>"),
        record("<K2>"),
        // one of them runs: its row, what the page lists, and the words on it while it does
        json!({"do": "bind", "rows": [row(json!({}))], "now": 1_700_000_700}),
        json!({"do": "rows", "rows": [row(json!({"kept": "<K1>"}))]}),
        json!({"do": "kept_refresh"}),
        json!({"do": "everyone"}),
        json!({"do": "kept_page", "kid": "<K1>"}),
        json!({"do": "kept_view", "rows": [row(json!({"kept": "<K1>", "state": "working"})), row(json!({"id": "claude:sub", "kept": "<K1>", "parent_id": "claude:abc"})), row(json!({"id": "claude:hid", "kept": "<K2>", "hidden": true}))]}),
        json!({"do": "kept_view", "rows": [row(json!({"kept": "<K1>", "unknown": true})), row(json!({"id": "claude:two", "kept": "<K1>", "state": "waiting"}))]}),
        act(json!({"id": "<K1>", "do": "stop"})),
        json!({"do": "kept_refresh"}),
        act(json!({"id": "<K1>", "do": "stop"})),
        act(json!({"id": "<K1>", "do": "merge"})),
        json!({"do": "launch", "kid": "<K1>", "prompt": "", "group": "tmux:work", "kind": ""}),
        json!({"do": "type_in", "s": row(json!({})), "text": "yes, go on", "enter": true}),
        json!({"do": "type_in", "s": row(json!({"loc": null})), "text": "x", "enter": false}),
        json!({"do": "type_in", "s": null, "text": "x", "enter": false}),
        // it has stopped: gone on with in a new terminal, by its own agent and by another
        json!({"do": "rows", "rows": []}),
        json!({"do": "kept_refresh"}),
        json!({"do": "launch", "kid": "<K1>", "prompt": "go on with the wrens", "group": "tmux:work", "kind": ""}),
        json!({"do": "launch", "kid": "<K1>", "prompt": "", "group": "tmux:birds", "kind": "codex"}),
        json!({"do": "launch", "kid": "<K3>", "prompt": "", "group": "tmux:work", "kind": ""}),
        json!({"do": "launch", "kid": "<K3>", "prompt": "", "group": "tmux:work", "kind": "vim"}),
        json!({"do": "launch", "kid": "<K4>", "prompt": "", "group": "tmux:work", "kind": ""}),
        json!({"do": "launch", "kid": "s-none", "prompt": "", "group": "tmux:work", "kind": ""}),
        json!({"do": "launch", "kid": "<K2>", "prompt": "", "group": "tmux:bad name", "kind": ""}),
        json!({"do": "record", "kid": "<K1>", "f": ["archived", "terms"]}),
        // a new session: what cannot be, then each agent's, with a name, a task, a title of its own
        new(json!({"kind": "vim"})),
        new(json!({"kind": "claude", "group": "tmux:bad name"})),
        new(json!({"kind": "claude", "group": "tmux:work", "name": "bad name"})),
        new(json!({"kind": "claude", "group": "tmux:work", "cwd": "<R>/home/none"})),
        new(json!({"kind": "claude", "group": "tmux:work", "cwd": app, "space": "w-none"})),
        new(
            json!({"kind": "claude", "group": "tmux:work", "cwd": app, "name": "wren-1", "prompt": "find the wren\nin the hedge"}),
        ),
        record("<K5>"),
        new(
            json!({"kind": "codex", "group": " tmux:work ", "cwd": format!(" {lib} "), "name": "pike-1", "title": "  The pike   in the pond  ", "space": "<S1>"}),
        ),
        record("<K6>"),
        new(json!({"kind": "cursor", "group": "work", "mux": "tmux", "cwd": lib})),
        json!({"do": "scope", "scope": ["proj:lib", "Lib"]}),
        new(
            json!({"kind": "claude", "group": "tmux:work", "cwd": lib, "task_title": "Weigh the trout"}),
        ),
        json!({"do": "scope", "scope": null}),
        new(
            json!({"kind": "claude", "group": "tmux:work", "cwd": lib, "task_title": "No project here", "title": "Loose"}),
        ),
        // in a worktree of its own, in the workspace of the folder asked for; merged and cleared away
        json!({"do": "mkdir", "p": repo}),
        git(repo, &["init", "-q", "-b", "main"]),
        json!({"do": "write", "p": format!("{repo}/README"), "text": "the repo\n"}),
        git(repo, &["add", "-A"]),
        git(repo, &["commit", "-q", "-m", "First"]),
        json!({"do": "space_add", "name": "Repo", "paths": [repo]}),
        new(
            json!({"kind": "claude", "group": "tmux:work", "cwd": repo, "worktree": true, "title": "Fix the list"}),
        ),
        new(
            json!({"kind": "claude", "group": "tmux:work", "cwd": lib, "worktree": true, "title": "Not in a repository"}),
        ),
        json!({"do": "kept_refresh"}),
        git(repo, &["worktree", "list", "--porcelain"]),
        act(json!({"id": "<K10>", "do": "merge"})),
        git(repo, &["worktree", "list", "--porcelain"]),
        // a terminal with no agent in it is no session
        new(
            json!({"kind": "shell", "group": "tmux:work", "cwd": lib, "prompt": "not said to a shell", "worktree": true, "task_title": "nor a task"}),
        ),
        // the sessions a restart ended, offered once to go on together: one whose terminal began long before this machine
        // started and was in use a moment ago. (No group is named for it and neither Zellij nor tmux is here: it does
        // not open, which is said)
        json!({"do": "recover_view", "kept": []}),
        json!({"do": "recover_now"}),
        json!({"do": "bind", "rows": [row(json!({"id": "claude:fish", "name": "fisher", "session": "conv-b", "transcript": conv("b"), "home": lib, "cwd": lib, "at": "<NOW>"}))], "now": null}),
        json!({"do": "rows", "rows": []}),
        json!({"do": "kept_refresh"}),
        json!({"do": "record", "kid": "<K2>", "f": ["terms"]}),
        json!({"do": "recover_now"}),
        json!({"do": "recover", "b": {"do": "all"}}),
        json!({"do": "recover_now"}),
        json!({"do": "recover", "b": {}}),
        json!({"do": "kept_refresh"}),
    ]);
}

// ---------- a new worktree: the files git ignores brought over, the person's setup command first ----------

/// New: a worktree made for a session gets the main checkout's files that `.worktreeinclude` names and git ignores,
/// said where its making is said; the person's setup command for the repository (written on the form, remembered for
/// the repository in the settings, never read from the repository) runs in its terminal before the agent, and a
/// failure is said on the session's page. With neither, the terminal runs what it always ran.
#[test]
fn a_new_worktree_gets_the_ignored_files_named_and_runs_the_person_s_setup_first() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    std::fs::write(format!("{app}/.gitignore"), ".env\n").unwrap();
    std::fs::write(format!("{app}/.worktreeinclude"), ".env\n").unwrap();
    std::fs::write(format!("{app}/.env"), "KEY=made-up\n").unwrap();
    let root = py::realpath(&app);
    let m = made(&w, vec![], tmux_opens);
    let new = |title: &str, more: Value| {
        let mut b = obj(
            json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": title, "worktree": true}),
        );
        b.extend(obj(more));
        answer(m.keep.new_session(&b))
    };
    let (ok, r) = new("Fix the list", json!({"setup": "  npm ci  "}));
    assert!(ok, "{r}");
    let wt = format!("{app}/.claude/worktrees/fix-the-list");
    assert_eq!(
        std::fs::read_to_string(format!("{wt}/.env")).unwrap(),
        "KEY=made-up\n"
    );
    assert_eq!(
        r["msg"],
        json!(
            "新建了 tmux 组 work，在 work 里开了「Fix the list」（Claude Code，~/app/.claude/worktrees/fix-the-list）。从主工作区带过来 1 个 git 不管的文件（按 .worktreeinclude）"
        )
    );
    assert_eq!(
        m.rows.notes.lock().unwrap().last().unwrap().0,
        r["msg"].as_str().unwrap()
    );
    // (remembered for the repository, by its main checkout, in the settings)
    assert_eq!(m.cfg.get("worktree_setup"), json!({root.clone(): "npm ci"}));
    // (what its terminal runs: this program with the command and where to write how it ended, then the agent's words)
    let mark = r["marker"].as_str().unwrap().to_string();
    let file = format!("{}/setups/{mark}", w.p("cache"));
    let me = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        runs(&m),
        [
            me.as_str(),
            "worktree-setup",
            "zh",
            &file,
            "npm ci",
            "claude"
        ]
    );
    assert!(Path::new(&w.p("cache/setups")).is_dir());
    let launched = m.rows.launched.lock().unwrap().last().unwrap().clone();
    assert_eq!(
        (launched.0.as_str(), &launched.1["setup"]),
        (mark.as_str(), &json!("npm ci"))
    );
    // (how it ended: not known yet, then a failure, read once and kept)
    let kid = r["kept"].as_str().unwrap().to_string();
    let page = |m: &Made| m.keep.kept_page(&kid).unwrap().unwrap()["kept"].clone();
    assert_eq!(page(&m).get("setup"), None);
    assert!(!kept::setup::done(&m.book, &mark));
    std::fs::write(&file, "1\n").unwrap();
    assert!(kept::setup::done(&m.book, &mark));
    assert_eq!(page(&m)["setup"], json!({"cmd": "npm ci", "code": 1}));
    assert!(!Path::new(&file).exists());
    assert_eq!(page(&m)["setup"], json!({"cmd": "npm ci", "code": 1}));
    // (what the deck knows of its end is what the record keeps: the file read and taken away, it has still ended)
    assert!(kept::setup::done(&m.book, &mark));
    // (a second session in the same worktree: it is not new any more)
    let (ok, r) = answer(m.keep.new_session(&obj(
        json!({"kind": "claude", "cwd": wt, "group": "tmux:work"}),
    )));
    assert!(ok, "{r}");
    assert_eq!(runs(&m), ["claude"]);
    // (the next worktree of the repository: the command remembered, though the form did not send one; it succeeds,
    // and success is not said)
    let (ok, r) = new("Second", json!({}));
    assert!(ok, "{r}");
    let (mark, kid) = (r["marker"].as_str().unwrap(), r["kept"].as_str().unwrap());
    assert_eq!(runs(&m)[4..], ["npm ci", "claude"]);
    std::fs::write(kept::setup::code_file(mark).unwrap(), "0\n").unwrap();
    assert_eq!(
        m.keep.kept_page(kid).unwrap().unwrap()["kept"].get("setup"),
        None
    );
    // (a team's worktree: made by the teams, new until a session is started in it; the session is started in its folder,
    // with no worktree asked for)
    sturnus_base::carry::made_new(&wt);
    let (ok, _) = answer(m.keep.new_session(&obj(
        json!({"kind": "claude", "cwd": wt, "group": "tmux:work"}),
    )));
    assert!(ok);
    assert_eq!(
        runs(&m)[1..5],
        ["worktree-setup", "zh", &runs(&m)[3], "npm ci"]
    );
    // (the form's field emptied: none from now on, and the terminal runs what it always ran, word for word)
    let (ok, r) = new("Third", json!({"setup": ""}));
    assert!(ok, "{r}");
    assert_eq!(runs(&m), ["claude"]);
    assert_eq!(m.cfg.get("worktree_setup"), json!({}));
    // (a command of more than one line is refused before anything is made)
    let before = std::fs::read_dir(format!("{app}/.claude/worktrees"))
        .unwrap()
        .count();
    let (ok, r) = new("Fourth", json!({"setup": "npm ci\nrm -rf x"}));
    assert_eq!(
        (ok, r),
        (false, json!("准备命令只能是一行：换行和控制字符都不行"))
    );
    assert_eq!(
        std::fs::read_dir(format!("{app}/.claude/worktrees"))
            .unwrap()
            .count(),
        before
    );
}

/// New: with no `.worktreeinclude` and no setup command, a session's worktree is made, said and run as it always was.
#[test]
fn with_no_worktreeinclude_and_no_setup_nothing_differs() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    std::fs::write(format!("{app}/.gitignore"), ".env\n").unwrap();
    std::fs::write(format!("{app}/.env"), "KEY=made-up\n").unwrap();
    let m = made(&w, vec![], tmux_opens);
    let (ok, r) = answer(m.keep.new_session(&obj(json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Fix the list", "worktree": true, "prompt": "Go"}))));
    assert!(ok, "{r}");
    assert_eq!(
        r["msg"],
        json!(
            "新建了 tmux 组 work，在 work 里开了「Fix the list」（Claude Code，~/app/.claude/worktrees/fix-the-list）"
        )
    );
    assert_eq!(runs(&m), ["claude", "Go"]);
    assert!(!Path::new(&format!("{app}/.claude/worktrees/fix-the-list/.env")).exists());
    assert!(
        m.rows
            .launched
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .get("setup")
            .is_none()
    );
    assert_eq!(m.cfg.get("worktree_setup"), Value::Null);
    let kid = r["kept"].as_str().unwrap();
    assert_eq!(
        m.keep.kept_page(kid).unwrap().unwrap()["kept"].get("setup"),
        None
    );
}

/// New: the setup command of a folder's repository, as the form asks for it, and set or cleared from the settings.
#[test]
fn a_repository_s_setup_command_is_read_set_and_cleared_by_the_terminal_action() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let sub = w.folder("home/app/src");
    let plain = w.folder("home/plain");
    let root = py::realpath(&app);
    let m = made(&w, vec![], tmux_opens);
    let ask = |b: Value| answer(m.keep.act("terminal", &obj(b)));
    assert_eq!(
        ask(json!({"setup_of": sub})),
        (true, json!({"repo": root, "show": "~/app", "setup": ""}))
    );
    assert_eq!(
        ask(json!({"setup_of": plain})),
        (false, json!("这个目录不在 git 仓库里"))
    );
    assert_eq!(
        ask(json!({"setup_for": sub, "setup": "make deps"})),
        (
            true,
            json!("~/app 的新 worktree 里，agent 开始前会先跑：make deps")
        )
    );
    assert_eq!(
        m.cfg.get("worktree_setup"),
        json!({root.clone(): "make deps"})
    );
    assert_eq!(ask(json!({"setup_of": app})).1["setup"], json!("make deps"));
    assert_eq!(
        kept::setup::view(&m.cfg.all()),
        [json!({"repo": root, "show": "~/app", "setup": "make deps"})]
    );
    // (one kept for a checkout that is gone is still cleared by the name it was kept under)
    kept::setup::remember(&m.cfg, "/nowhere/gone", "x").unwrap();
    assert_eq!(
        ask(json!({"setup_for": "/nowhere/gone", "setup": ""})),
        (true, json!("/nowhere/gone 的新 worktree 不再先跑准备命令"))
    );
    assert_eq!(
        ask(json!({"setup_for": "/nowhere/gone", "setup": "y"})),
        (false, json!("这个目录不在 git 仓库里"))
    );
    assert_eq!(
        ask(json!({"setup_for": app, "setup": "x".repeat(1001)})),
        (false, json!("准备命令太长了：最多 1000 个字"))
    );
    assert!(ask(json!({"setup_for": app, "setup": ""})).0);
    assert_eq!(m.cfg.get("worktree_setup"), json!({}));
}

// ---------- a setup command that runs: the session runs; stopped with it; ended at its bound ----------

/// New: a session whose setup command still runs (its terminal's process is this program by its word, with the mark
/// the terminal was opened under) is one that runs: it is not gone on with a second time, nor its worktree merged away;
/// stopped, that process is ended first and then what it started, so that no agent starts after it, and the session
/// is gone as any stopped one. A deck to try things on ends nothing.
#[test]
fn a_session_whose_setup_runs_is_one_that_runs_and_its_stop_ends_the_setup_first() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let (ok, r) = answer(m.keep.new_session(&obj(
        json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Fix the list", "worktree": true, "setup": "npm ci"}),
    )));
    assert!(ok, "{r}");
    let (mark, kid) = (
        r["marker"].as_str().unwrap().to_string(),
        r["kept"].as_str().unwrap().to_string(),
    );
    // (its terminal is not up yet: nothing of it runs)
    assert!(m.keep.preparing(&kid).is_empty());
    {
        let mut t = m.table.0.lock().unwrap();
        t.push(setup_proc(700, 1, &mark, "worktree-setup"));
        // (the shell that runs the command, and what that started)
        let mut sh = proc(701, 700, 100.0);
        sh.env.insert("STURNUS_NEW".into(), mark.clone());
        t.push(sh);
        t.push(proc(702, 701, 100.0));
        // (another terminal's, and one with this mark that is this program no longer: neither is its setup)
        t.push(setup_proc(800, 1, "0123abcd", "worktree-setup"));
        t.push(setup_proc(801, 1, &mark, "--resume"));
    }
    assert_eq!(m.keep.preparing(&kid), [700]);
    assert!(api::Kept::preparing(&*m.keep, &kid));
    // (not gone on with a second time, even once the page has forgotten the card it put up for it)
    m.rows.launched.lock().unwrap().clear();
    assert_eq!(
        line(m.keep.launch(&kid, "", "", "", true)),
        (false, "这条会话已经在跑了：进它现在的终端".to_string())
    );
    assert_eq!(
        line(m.keep.kept_act(&obj(json!({"id": kid, "do": "merge"})))),
        (false, "它还在跑：先停止，再合并".to_string())
    );
    // (a deck to try things on ends nothing, and says so)
    assert_eq!(
        line(m.keep.kept_act(&obj(json!({"id": kid, "do": "stop"})))),
        (false, "（试用）这里不会真的结束进程".to_string())
    );
    assert!(m.ended.lock().unwrap().is_empty());
    let _in_use = InUse::new();
    assert!(line(m.keep.kept_act(&obj(json!({"id": kid, "do": "stop"})))).0);
    assert_eq!(*m.ended.lock().unwrap(), [700, 701, 702]);
    // (gone as any stopped one: stopped in the record, nothing of it runs, nothing more is said. No agent came up in
    // its terminal, so it has no terminal of its own to mark over)
    assert!(m.keep.preparing(&kid).is_empty());
    let k = m.book.get(&kid).unwrap().unwrap();
    assert_eq!(
        (k["terms"].clone(), k["state"].clone()),
        (json!([]), json!("stopped"))
    );
    assert!(kept::setup::done(&m.book, &mark));
    assert_eq!(
        m.keep.kept_page(&kid).unwrap().unwrap()["kept"].get("setup"),
        None
    );
    assert_eq!(
        api::Kept::stop_setup(&*m.keep, &kid, "stopped").unwrap(),
        None
    );
    // (archived while its setup runs: the same)
    let (ok, r) = answer(m.keep.new_session(&obj(
        json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": "Second", "worktree": true}),
    )));
    assert!(ok, "{r}");
    let (mark, kid) = (
        r["marker"].as_str().unwrap().to_string(),
        r["kept"].as_str().unwrap().to_string(),
    );
    m.table
        .0
        .lock()
        .unwrap()
        .push(setup_proc(710, 1, &mark, "worktree-setup"));
    assert!(line(m.keep.kept_act(&obj(json!({"id": kid, "do": "archive"})))).0);
    assert_eq!(*m.ended.lock().unwrap(), [700, 701, 702, 710]);
}

/// New: a setup command may run `MOST_SECONDS` (30 minutes): past them, at a pass of the deck's clock (the test's own
/// here), it is ended with what it started, its agent does not start, its terminal is marked over and the failure is
/// said, on the deck's line and on the session's page. At the same passes the end of one that ended by itself is read,
/// and one whose terminal went without a word is looked for no more. A deck to try things on ends nothing.
#[test]
fn a_setup_command_past_its_bound_is_ended_at_the_clock_s_pass_and_said() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let new = |title: &str| {
        let (ok, r) = answer(m.keep.new_session(&obj(
            json!({"kind": "claude", "cwd": app, "group": "tmux:work", "title": title, "worktree": true, "setup": "npm ci"}),
        )));
        assert!(ok, "{r}");
        (
            r["marker"].as_str().unwrap().to_string(),
            r["kept"].as_str().unwrap().to_string(),
        )
    };
    let t0 = sturnus_base::now();
    let (slow, slow_k) = new("Slow");
    let (quick, _) = new("Quick");
    let (closed, closed_k) = new("Closed");
    m.table.0.lock().unwrap().extend([
        setup_proc(700, 1, &slow, "worktree-setup"),
        proc(701, 700, 100.0),
    ]);
    std::fs::write(kept::setup::code_file(&quick).unwrap(), "0\n").unwrap();
    let page = |kid: &str| m.keep.kept_page(kid).unwrap().unwrap()["kept"].clone();
    // (a minute on: nothing to end; the one that ended is read and kept; the one not seen yet is not given up yet)
    assert!(m.keep.setups_pass(t0 + 60.0).unwrap().is_empty());
    assert!(kept::setup::done(&m.book, &quick));
    assert!(!kept::setup::code_file(&quick).unwrap().exists());
    assert!(!kept::setup::done(&m.book, &closed));
    let past = t0 + kept::setup::MOST_SECONDS + 1.0;
    assert!(m.keep.setups_pass(past).unwrap().is_empty());
    assert!(m.ended.lock().unwrap().is_empty());
    // (the one whose terminal went: looked for no more, and nothing said of it)
    assert!(kept::setup::done(&m.book, &closed));
    assert_eq!(page(&closed_k).get("setup"), None);
    let _in_use = InUse::new();
    assert_eq!(m.keep.setups_pass(past).unwrap(), [slow_k.as_str()]);
    assert_eq!(*m.ended.lock().unwrap(), [700, 701]);
    assert_eq!(
        page(&slow_k)["setup"],
        json!({"cmd": "npm ci", "code": -1, "late": 30})
    );
    assert_eq!(
        m.book.get(&slow_k).unwrap().unwrap()["state"],
        json!("stopped")
    );
    assert_eq!(
        m.rows.notes().last().unwrap(),
        "「Slow」的准备命令跑了超过 30 分钟，结束了它，agent 没有开始：npm ci"
    );
    // (once)
    assert!(m.keep.setups_pass(past + 60.0).unwrap().is_empty());
    assert_eq!(m.ended.lock().unwrap().len(), 2);
}

// ---------- a session whose agent runs is never setting up (fixed in the second review) ----------

/// A process of the session's own making that looks like its setup (this program's word and the session's mark, here
/// under its agent) beside the live agent, while the record still has the setup open: the person's Stop ends the agent,
/// with what it started, and the record says stopped, truly. (Before, Stop ended only that process, the agent went on,
/// and the record said stopped.) The setup is taken to have ended, once, with no code known and nothing said; Archive
/// does the same.
#[test]
fn a_forged_setup_beside_a_live_agent_is_no_setup_and_stop_stops_the_agent() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(&w, vec![proc(500, 1, 70.0), proc(501, 500, 80.0)], nothing);
    let (_row, kid) = at_rest(&w, &m, 500, json!({}));
    assert!(m.keep.kept_live(&kid).is_some());
    let mark = "abcdef012345";
    kept::setup::keep(&m.book, &kid, "npm ci", mark).unwrap();
    let mut forged = setup_proc(900, 501, mark, "worktree-setup");
    forged.comm = "sh".into();
    m.table.0.lock().unwrap().push(forged.clone());
    assert!(line(m.keep.kept_act(&obj(json!({"id": kid, "do": "stop"})))).0);
    assert_eq!(*m.ended.lock().unwrap(), [500, 501, 900]);
    let k = m.book.get(&kid).unwrap().unwrap();
    assert_eq!(
        (k["state"].clone(), k["terms"][0]["why"].clone()),
        (json!("stopped"), json!("stopped"))
    );
    // (its setup was taken to have ended, with no code known, and nothing is said of it)
    assert!(kept::setup::done(&m.book, mark));
    assert_eq!(
        m.keep.kept_page(&kid).unwrap().unwrap()["kept"].get("setup"),
        None
    );
    assert!(m.rows.notes().is_empty());
    // (archived, the same: the agent is stopped, the look-alike with it)
    let m = made_at(
        &w.dir.join("state/archived.db"),
        vec![proc(500, 1, 70.0), proc(501, 500, 80.0), forged],
        nothing,
    );
    let (_row, kid) = at_rest(&w, &m, 500, json!({}));
    kept::setup::keep(&m.book, &kid, "npm ci", mark).unwrap();
    assert!(m.keep.preparing(&kid).is_empty());
    assert!(!api::Kept::preparing(&*m.keep, &kid));
    assert!(line(m.keep.kept_act(&obj(json!({"id": kid, "do": "archive"})))).0);
    assert_eq!(*m.ended.lock().unwrap(), [500, 501, 900]);
}

/// The same look-alike, alive after the agent has ended: once the deck has seen the agent running (at its clock's pass
/// here), the setup is over, and the look-alike holds up neither Merge nor Continue, and at 30 minutes nothing is
/// ended, closed or said. (Before, Merge and Continue were refused for up to 30 minutes, and then the session was
/// closed with "the agent did not start" while it ran.)
#[test]
fn a_forged_setup_holds_up_nothing_once_the_agent_has_been_seen() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(&w, vec![proc(500, 1, 70.0)], nothing);
    let (_row, kid) = at_rest(&w, &m, 500, json!({}));
    let mark = "abcdef012346";
    let t0 = sturnus_base::now();
    kept::setup::keep(&m.book, &kid, "npm ci", mark).unwrap();
    m.table
        .0
        .lock()
        .unwrap()
        .push(setup_proc(900, 1, mark, "worktree-setup"));
    assert!(m.keep.setups_pass(t0 + 60.0).unwrap().is_empty());
    assert!(kept::setup::done(&m.book, mark));
    // (its agent ends; the look-alike goes on)
    m.table.0.lock().unwrap().retain(|p| p.pid != 500);
    m.rows.set(vec![]);
    m.keep.kept_refresh().unwrap();
    assert!(m.keep.kept_live(&kid).is_none() && m.keep.preparing(&kid).is_empty());
    assert_eq!(
        line(m.keep.kept_act(&obj(json!({"id": kid, "do": "merge"})))),
        (false, "这条会话没有 Sturnus 给它开的 worktree".to_string())
    );
    // (gone on with, as far as its terminal: the stand-in here opens none)
    assert_eq!(
        line(m.keep.launch(&kid, "", "", "", false)),
        (false, "建不了组 work：".to_string())
    );
    let past = t0 + kept::setup::MOST_SECONDS + 1.0;
    assert!(m.keep.setups_pass(past).unwrap().is_empty());
    assert!(m.ended.lock().unwrap().is_empty());
    assert!(
        m.rows.notes().iter().all(|n| !n.contains("准备命令")),
        "{:?}",
        m.rows.notes()
    );
    assert_eq!(
        m.keep.kept_page(&kid).unwrap().unwrap()["kept"].get("setup"),
        None
    );
}

/// The real order, unchanged: this program in the terminal runs the setup command (the session is setting up), writes
/// how it ended, then becomes the agent, which the deck sees running: no longer setting up, and the code the terminal
/// wrote is what the record keeps (a failure said on the page), whoever looks first.
#[test]
fn the_real_setup_then_its_agent_reads_as_setting_up_then_as_running() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(&w, vec![], nothing);
    let (row, kid) = at_rest(&w, &m, 500, json!({}));
    // (before its agent: no row of it yet, and this program with the terminal's mark)
    m.rows.set(vec![]);
    m.keep.kept_refresh().unwrap();
    let mark = "abcdef012347";
    kept::setup::keep(&m.book, &kid, "npm ci", mark).unwrap();
    m.table
        .0
        .lock()
        .unwrap()
        .push(setup_proc(500, 1, mark, "worktree-setup"));
    assert_eq!(m.keep.preparing(&kid), [500]);
    assert_eq!(
        line(m.keep.launch(&kid, "", "", "", false)),
        (false, "这条会话已经在跑了：进它现在的终端".to_string())
    );
    // (the command ends with 1, and the same process becomes the agent, which comes up as the session's row)
    let file = kept::setup::code_file(mark).unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "1\n").unwrap();
    *m.table.0.lock().unwrap() = vec![proc(500, 1, 70.0)];
    m.rows.set(vec![row]);
    m.keep.kept_refresh().unwrap();
    assert!(m.keep.kept_live(&kid).is_some());
    assert!(m.keep.preparing(&kid).is_empty());
    assert_eq!(
        m.keep.kept_page(&kid).unwrap().unwrap()["kept"]["setup"],
        json!({"cmd": "npm ci", "code": 1})
    );
    assert!(m.ended.lock().unwrap().is_empty());
}

#[test]
fn review_concurrent_resume() {
    let w = world();
    fn slow_tmux(argv: &[String]) -> Ran {
        if argv.iter().any(|a| a == "new-session" || a == "new-window") {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        tmux_opens(argv)
    }
    let m = made(&w, vec![], slow_tmux);
    let kid = stopped(
        &w,
        &m,
        &w.folder("home/proj"),
        "conv-1",
        "Fix the list",
        "fixer",
    );
    m.keep.kept_refresh().unwrap();
    let b = std::sync::Barrier::new(2);
    let call = || {
        b.wait();
        answer(m.keep.act(
            "resume",
            &obj(json!({"id":kid,"text":"go on","group":"tmux:work"})),
        ))
    };
    let (x, y) = std::thread::scope(|scope| {
        let first = scope.spawn(call);
        (call(), first.join().unwrap())
    });
    let n = m
        .ran
        .lock()
        .unwrap()
        .iter()
        .filter(|a| a.iter().any(|x| x == "new-session" || x == "new-window"))
        .count();
    assert_eq!(n, 1, "resume replies: {x:?}, {y:?}");
}

fn review_run_fixture_git(dir: &str, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn review_merge_preserves_ignored_files_in_main_checkout() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    std::fs::write(format!("{app}/.gitignore"), "local.ini\n").unwrap();
    review_run_fixture_git(&app, &["add", ".gitignore"]);
    review_run_fixture_git(&app, &["commit", "-qm", "Ignore local settings"]);
    let (wt, branch) = kept::worktree_add(&app, "change").unwrap();
    let local = format!("{app}/local.ini");
    std::fs::write(&local, "local only").unwrap();
    std::fs::write(format!("{wt}/local.ini"), "from session").unwrap();
    review_run_fixture_git(&wt, &["add", "-f", "local.ini"]);
    review_run_fixture_git(&wt, &["commit", "-qm", "Add tracked settings"]);
    let (merged, _) = kept::worktree_done(&wt, &branch, false);
    assert_eq!(std::fs::read_to_string(&local).unwrap(), "local only");
    assert!(!merged);
    assert!(Path::new(&wt).is_dir());
}

#[test]
fn review_diff_paths_open_for_chinese_and_renamed_files() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    for name in ["记录.txt", "first.txt"] {
        std::fs::write(format!("{app}/{name}"), format!("{name}\n")).unwrap();
    }
    review_run_fixture_git(&app, &["add", "-A"]);
    review_run_fixture_git(&app, &["commit", "-qm", "Two files"]);
    review_run_fixture_git(&app, &["mv", "first.txt", "second.txt"]);
    std::fs::write(format!("{app}/记录.txt"), "more\n").unwrap();
    let view = kept::changes(&app, "").unwrap();
    let rows = view["files"].as_array().unwrap();
    assert!(!rows.is_empty());
    let missing: Vec<_> = rows
        .iter()
        .filter_map(|f| {
            let path = f["path"].as_str().unwrap();
            let diff = kept::changes(&app, path).unwrap();
            (diff["diff"] == "").then_some(path)
        })
        .collect();
    assert!(missing.is_empty(), "Paths with no diff: {missing:?}");
}

fn review_long_conversation(w: &World, m: &Made, extra: i64) -> String {
    let kid = stopped(
        w,
        m,
        &w.folder("home/proj"),
        "long-1",
        "A long task",
        "writer",
    );
    m.keep.keep_talk(Some(&kid), 8 << 20).unwrap();
    let rows = m.book.said(&kid, 2, true).unwrap();
    assert_eq!(rows[0]["text"], "hello");
    let seg = rows[0]["seg"].as_i64().unwrap();
    m.book
        .tx(|c| {
            c.execute(
                "WITH RECURSIVE seq(i) AS (VALUES(2) UNION ALL SELECT i+1 FROM seq WHERE i<=?1)
            INSERT INTO said(kept,seg,n,who,text) SELECT ?2,?3,i,'assistant','row-'||i FROM seq",
                rusqlite::params![extra, kid, seg],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(m.book.said_n(&kid).unwrap().0, extra + 1);
    kid
}

#[test]
fn review_full_handover_includes_first_message() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let kid = review_long_conversation(&w, &m, 4000);
    let (_, file) = m.keep.handover(&kid, "").unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("row-4001"));
    assert!(
        text.contains("hello"),
        "Missing the initial instruction from the full handover"
    );
}

#[test]
fn review_earlier_words_make_progress_or_stop() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let kid = review_long_conversation(&w, &m, 20_000);
    let (first, more) = m.keep.kept_said(&kid, 20_200).unwrap();
    if more {
        let (next, again) = m.keep.kept_said(&kid, 20_600).unwrap();
        assert!(
            !again || next.len() > first.len(),
            "Both requests return {} rows and more=true",
            first.len()
        );
    }
}

#[test]
fn a_history_cursor_reaches_the_first_word_across_the_old_limit() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let kid = review_long_conversation(&w, &m, 20_000);
    let mut cursor = None;
    let mut seen = 0;
    loop {
        let (rows, more, reset) = m.keep.history_page(&kid, cursor).unwrap();
        assert!(!reset);
        for item in rows.iter().rev() {
            assert_eq!(item["n"], 20001 - seen);
            seen += 1;
        }
        let first = rows.first().unwrap();
        if !more {
            assert_eq!(first["text"], "hello");
            break;
        }
        assert!(seen < 20001);
        cursor = Some((first["seg"].as_i64().unwrap(), first["n"].as_i64().unwrap()));
    }
    assert_eq!(seen, 20001);
}

#[test]
fn a_partial_handover_preserves_the_persons_exact_words() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let kid = review_long_conversation(&w, &m, 2);
    sql(&m.book, "UPDATE reads SET clipped = 2");
    let words = "把完整记录保存到 full record.md";
    let (note, file) = m.keep.handover(&kid, words).unwrap();
    assert!(note.ends_with(words), "{note}");
    assert!(note.contains("已保存的部分记录") || note.contains("available partial record"));
    let saved = std::fs::read_to_string(file).unwrap();
    assert!(!saved.contains("Everything said") && !saved.contains("到目前为止说过的话"));
    assert!(saved.contains("hello"));
}

#[test]
fn initial_history_can_use_the_file_when_the_saved_copy_is_unavailable() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let kid = review_long_conversation(&w, &m, 2);
    sql(&m.book, "DROP TABLE said");
    let (items, more, _) = m.keep.history_page(&kid, None).unwrap();
    assert_eq!(items[0]["text"], "hello");
    assert!(!more);
    assert!(m.keep.history_page(&kid, Some((1, 3))).is_err());
}

#[test]
fn removing_a_worktree_clears_its_path_even_when_git_keeps_the_branch() {
    let w = world();
    let app = w.p("home/app");
    repo(&app);
    let m = made(&w, vec![], tmux_opens);
    let (ok, r) = answer(m.keep.new_session(&obj(json!({"kind": "claude", "cwd": app,
        "group": "tmux:work", "title": "Keep branch", "worktree": true}))));
    assert!(ok, "{r}");
    let kid = r["kept"].as_str().unwrap();
    let record = m.book.get(kid).unwrap().unwrap();
    let wt = record["wt"].as_str().unwrap();
    let branch = record["wt_branch"].as_str().unwrap();
    // branch -d checks its configured upstream, which has not yet taken this commit.
    review_run_fixture_git(wt, &["branch", "upstream"]);
    review_run_fixture_git(wt, &["branch", "--set-upstream-to=upstream"]);
    review_run_fixture_git(wt, &["commit", "--allow-empty", "-qm", "Local work"]);
    m.rows.launched.lock().unwrap().clear();
    let (ok, msg) = answer(m.keep.kept_act(&obj(json!({"id":kid, "do":"merge"}))));
    assert!(ok && msg.as_str().unwrap().contains("未删除"), "{msg}");
    assert!(!Path::new(wt).exists());
    assert_eq!(m.book.get(kid).unwrap().unwrap()["wt"], "");
    review_run_fixture_git(&app, &["rev-parse", "--verify", branch]);
}

// ---------- the sessions of a project together, and another agent that goes on (brief 59) ----------

/// The matters' part as far as the sessions that last ask it: the record of matters, over the test's own record.
struct Desk(Arc<sturnus_matters::Matters>);

impl api::Matters for Desk {
    fn matters_live(&self) -> Obj {
        unimplemented!()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        unimplemented!()
    }
    fn show_page(
        &self,
        _r: &Obj,
        _ss: Option<&Obj>,
        _now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        self.0.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        unimplemented!()
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn matters_tasks_anew(&self) {
        unimplemented!()
    }
}

/// The test's own folders counted as no temporary ones while this lives (a session in one is a trial, on no matter),
/// and what counted as temporary before put back after.
struct NoTemp(Vec<String>);

impl NoTemp {
    fn new() -> NoTemp {
        let was = sturnus_matters::temp_dirs();
        sturnus_matters::set_temp(&[]);
        NoTemp(was)
    }
}

impl Drop for NoTemp {
    fn drop(&mut self) {
        let was: Vec<&str> = self.0.iter().map(String::as_str).collect();
        sturnus_matters::set_temp(&was);
    }
}

/// A folder `home/garden` with the repositories `app` and `lib` in it, a workspace over it, and the matters' part
/// given to the sessions' part: (the folder, app, lib, the workspace's id, the record of matters).
fn garden(
    w: &World,
    m: &Made,
) -> (
    String,
    String,
    String,
    String,
    Arc<sturnus_matters::Matters>,
) {
    let ws = w.folder("home/garden");
    let (app, lib) = (format!("{ws}/app"), format!("{ws}/lib"));
    repo(&app);
    repo(&lib);
    let space = m
        .book
        .space_add("garden", &[ws.as_str()], None, "", None)
        .unwrap();
    let roots = Arc::new(sturnus_matters::Roots::new(Some(&w.p("home")), &[]));
    let record =
        Arc::new(sturnus_matters::Matters::new(m.book.clone(), Some(roots), None, None).unwrap());
    m.keep
        .matters
        .set(Some(Arc::new(Desk(record.clone())) as Arc<dyn api::Matters>));
    (ws, app, lib, space, record)
}

/// What the person said in a session and what the agent did for it, in the record.
fn told(m: &Made, kid: &str, at: f64, words: &str, step: &str) {
    let mut rows = vec![json!({"who": "user", "text": words, "at": at})];
    if !step.is_empty() {
        rows.push(json!({"who": "tool", "text": step, "at": at + 1.0}));
    }
    m.book
        .say(kid, 1, &format!("/none/{kid}.jsonl"), 0, &rows, 0, false)
        .unwrap();
}

#[test]
fn the_list_says_which_project_a_session_is_on_and_the_person_may_put_it_elsewhere() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    // (with no matters' part there, the list is as it always was, and nothing can be placed)
    let lone = stopped(&w, &m, &w.folder("home/notes"), "conv-0", "Notes", "");
    m.keep.kept_refresh().unwrap();
    assert!(!m.keep.kept_row(&lone).unwrap().contains_key("matter"));
    assert_eq!(
        act(
            &m,
            "kept",
            json!({"id": lone, "do": "place", "to": "m-any"})
        ),
        (false, "没有这个项目".into())
    );
    let (ws, app, lib, _space, record) = garden(&w, &m);
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    // (one opened in a repository; two opened in the folder that holds the repositories, as the person does, each at
    // work in one of them; one in a folder that is no project)
    let a = stopped(&w, &m, &app, "conv-a", "Fix the list", "fixer");
    told(&m, &a, 100.0, "what is this project", "");
    let b = stopped(&w, &m, &ws, "conv-b", "Tidy the library", "");
    told(
        &m,
        &b,
        200.0,
        "tidy the library",
        &format!("Edit({lib}/util.py)"),
    );
    let c = stopped(&w, &m, &ws, "conv-c", "The list, again", "");
    told(
        &m,
        &c,
        300.0,
        "look at the list",
        &format!("Read({app}/list.py)"),
    );
    record.index(false, None, true, true).unwrap();
    m.keep.kept_refresh().unwrap();
    let matter = |kid: &str| m.keep.kept_row(kid).unwrap().get("matter").cloned();
    assert_eq!(
        matter(&a),
        Some(json!({"id": mid(&app), "title": "app", "kind": "repo"}))
    );
    assert_eq!(matter(&b).unwrap()["id"], json!(mid(&lib)));
    assert_eq!(matter(&c).unwrap()["id"], json!(mid(&app)));
    assert_eq!(matter(&lone), None);
    // (the person's word on the whole session: there at once, and said to be theirs)
    assert_eq!(
        act(&m, "kept", json!({"id": b, "do": "place", "to": mid(&app)})),
        (true, String::new())
    );
    assert_eq!(
        matter(&b),
        Some(json!({"id": mid(&app), "title": "app", "kind": "repo", "put": true}))
    );
    // (taken back: where its work is, again)
    assert_eq!(
        act(&m, "kept", json!({"id": b, "do": "place", "to": ""})),
        (true, String::new())
    );
    assert_eq!(
        matter(&b),
        Some(json!({"id": mid(&lib), "title": "lib", "kind": "repo"}))
    );
    assert_eq!(
        act(&m, "kept", json!({"id": b, "do": "place", "to": "m-none"})),
        (false, "没有这个项目".into())
    );
    assert_eq!(
        act(
            &m,
            "kept",
            json!({"id": "s-none", "do": "place", "to": mid(&app)})
        ),
        (false, "找不到这条会话".into())
    );
}

#[test]
fn another_agent_goes_on_beside_a_session_with_a_note_of_where_it_stands() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, space, record) = garden(&w, &m);
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    // (Codex's session, opened in the folder of the repositories and at work in one of them)
    let a = stopped(&w, &m, &ws, "conv-a", "Fix the list", "fixer");
    told(
        &m,
        &a,
        100.0,
        "fix the list",
        &format!("Edit({app}/list.py)"),
    );
    record.index(false, None, true, true).unwrap();
    m.keep.kept_refresh().unwrap();
    assert_eq!(m.book.get(&a).unwrap().unwrap()["space"], json!(space));
    let note_of = |b: Value| {
        let (ok, r) = answer(m.keep.act("handover", &obj(b)));
        assert!(ok, "{r}");
        r["note"].as_str().unwrap().to_string()
    };
    // (the note for the agent that takes the session itself on is as it was)
    let same = note_of(json!({"id": a, "kind": "codex"}));
    assert!(
        same.starts_with("你来接手一条进行中的会话，之前由 Claude Code 在做。"),
        "{same}"
    );
    assert!(
        !same.contains("项目：") && !same.contains("amail find"),
        "{same}"
    );
    // (the one for a session beside it says what it is, that the other has stopped, the project, and how to ask)
    let note = note_of(json!({"id": a, "kind": "codex", "beside": true}));
    assert!(
        note.starts_with(
            "你来接着做另一条会话在做的事。那条会话由 Claude Code 在做，它已经停了；你是在同一个目录里新开的一条会话。下面是交接说明；要细节时读完整记录："
        ),
        "{note}"
    );
    let lines: Vec<&str> = note.lines().collect();
    assert_eq!(lines[1], "那条会话在做的事：Fix the list");
    assert!(lines.contains(&"项目：app"), "{note}");
    assert!(
        lines.contains(
            &"这个项目以前记下的事（做过什么、定过什么、踩过的坑）可以查：amail find --here 关键词"
        ),
        "{note}"
    );
    assert!(lines.last().unwrap().starts_with("接下来："), "{note}");

    // (a session to go on from that is not there: nothing is opened)
    assert_eq!(
        answer(m.keep.act(
            "new",
            &obj(json!({"kind": "codex", "after": "s-none", "group": "tmux:work"}))
        )),
        (false, json!("找不到要接着做的那条会话"))
    );
    assert!(m.ran.lock().unwrap().is_empty());

    // (started with the note: a session of its own in the other's folder and workspace, called as the other is for
    // now, on the other's project from the start, tied to it, its first words written down as Sturnus's)
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "codex", "after": a, "prompt": note, "group": "tmux:work"})),
    ));
    assert!(ok, "{r}");
    let new = r["kept"].as_str().unwrap().to_string();
    assert_ne!(new, a);
    let asked = opened(&m.ran);
    let at_c = asked.iter().position(|x| x == "-c").unwrap();
    assert_eq!(asked[at_c + 1], ws);
    assert!(asked.contains(&format!("STURNUS_SESSION={new}")));
    assert_eq!(asked.last().unwrap(), &note);
    let k = m.book.get(&new).unwrap().unwrap();
    assert_eq!(
        (&k["folder"], &k["space"], &k["title"], &k["kind"]),
        (
            &json!(ws),
            &json!(space),
            &json!("Fix the list"),
            &json!("codex")
        )
    );
    m.keep.kept_refresh().unwrap();
    let row = m.keep.kept_row(&new).unwrap();
    assert_eq!(row["after"], json!({"kept": a, "title": "Fix the list"}));
    assert_eq!(
        row["matter"],
        json!({"id": mid(&app), "title": "app", "kind": "repo"})
    );
    assert!(!m.keep.kept_row(&a).unwrap().contains_key("after"));
    let said: Vec<(String, String)> = m
        .book
        .read(|c| {
            Ok(
                sturnus_store::dicts(c, "SELECT kind, target FROM deck_said", [])?
                    .iter()
                    .map(|r| {
                        (
                            r["kind"].as_str().unwrap().to_string(),
                            r["target"].as_str().unwrap().to_string(),
                        )
                    })
                    .collect(),
            )
        })
        .unwrap();
    assert_eq!(said, [("handover".to_string(), new.clone())]);
    // (its own words lead on from there: what it does in another repository goes to that one)
    told(&m, &new, 500.0, "read the note and go on", "");
    told(
        &m,
        &new,
        600.0,
        "the library needs it too",
        &format!("Edit({lib}/util.py)"),
    );
    record.index(false, None, true, true).unwrap();
    m.keep.kept_refresh().unwrap();
    assert_eq!(
        m.keep.kept_row(&new).unwrap()["matter"]["id"],
        json!(mid(&lib))
    );

    // (a session opened for a project, with none to go on from: on that project from the start, tied to nothing)
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "claude", "cwd": ws, "matter": mid(&lib), "group": "tmux:work", "name": "n2"})),
    ));
    assert!(ok, "{r}");
    m.keep.kept_refresh().unwrap();
    let for_lib = m.keep.kept_row(r["kept"].as_str().unwrap()).unwrap();
    assert_eq!(for_lib["matter"]["id"], json!(mid(&lib)));
    assert!(!for_lib.contains_key("after"));
}

#[test]
fn the_note_for_a_session_beside_one_that_is_open_says_how_to_ask_it() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(&w, vec![proc(500, 1, 70.0)], nothing);
    let (_row, kid) = at_rest(&w, &m, 500, json!({}));
    assert!(m.keep.kept_live(&kid).is_some());
    let name = m.book.get(&kid).unwrap().unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!name.is_empty());
    let (note, _file) = m.keep.handover_how(&kid, "then ship it", true).unwrap();
    assert!(
        note.starts_with(&format!(
            "你来接着做另一条会话在做的事。那条会话由 Claude Code 在做，它还开着，在 amail 上叫 {name}，有要问它的可以发消息；你是在同一个目录里新开的一条会话。"
        )),
        "{note}"
    );
    // (no project known of it: nothing said of one, nor of its record)
    assert!(
        !note.contains("项目：") && !note.contains("amail find"),
        "{note}"
    );
    assert_eq!(note.lines().last().unwrap(), "接下来：then ship it");
}

// ---------- the page, on the deck's own rows (brief 59) ----------

/// A matter's title and a session's title as no one would give them, set through what the deck allows: neither may
/// reach the page as markup.
const MT: &str = "<img src=x onerror=alert(1)>\"'&";
const ST: &str = "<img src=s onerror=alert(2)>\"'&";
/// The two as the page's `esc` writes them.
const MT_TEXT: &str = "&lt;img src=x onerror=alert(1)&gt;&quot;&#39;&amp;";
const ST_TEXT: &str = "&lt;img src=s onerror=alert(2)&gt;&quot;&#39;&amp;";

/// A stopped Claude Code session begun in FOLDER and last at work at AT, when WORDS were said in it (and STEP done, if
/// any): its id. (`stopped`, with its moment given: the list orders the stopped ones by it.)
fn stopped_at(
    w: &World,
    m: &Made,
    folder: &str,
    conv: &str,
    at: f64,
    words: &str,
    step: &str,
) -> String {
    let file = w.p(&format!("home/.claude/projects/-p/{conv}.jsonl"));
    std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
    let first = json!({"type": "user", "cwd": folder, "sessionId": conv, "timestamp": "2026-11-28T10:00:00.000Z", "message": {"role": "user", "content": "hello"}});
    std::fs::write(&file, first.to_string() + "\n").unwrap();
    let before: Vec<String> = m
        .book
        .all()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .collect();
    m.book
        .learn(&[json!({"kind": "claude", "conv": conv, "path": file, "folder": folder, "began": at - 100.0, "at": at, "title": words, "name": ""})], None)
        .unwrap();
    let kid = m
        .book
        .all()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .find(|k| !before.contains(k))
        .expect("a session was learned");
    told(m, &kid, at, words, step);
    kid
}

/// What a sidebar's HTML shows, in order: `line NAME COUNT` for a project's line, `in ID` for a session's row under
/// one, `row ID` for any other row of a session.
fn side_shown(html: &str) -> Vec<String> {
    let cut = |s: &str, from: &str, to: &str| -> String {
        let i = s
            .find(from)
            .map(|i| i + from.len())
            .unwrap_or_else(|| panic!("no {from} in {s}"));
        s[i..i + s[i..].find(to).unwrap()].to_string()
    };
    let (mut out, mut at) = (vec![], 0);
    loop {
        let line = html[at..].find("<div class=\"ks-ph\" data-kmshut=");
        let row = html[at..].find("<a class=\"ks-row");
        let Some(next) = [line, row].into_iter().flatten().min() else {
            break;
        };
        let rest = &html[at + next..];
        if Some(next) == line {
            out.push(format!(
                "line {} {}",
                cut(rest, "<span class=\"nm\">", "</span>"),
                cut(rest, "<span class=\"c\">", "</span>")
            ));
        } else {
            let class = cut(rest, "<a class=\"", "\"");
            let how = if class.split(' ').any(|c| c == "in") {
                "in"
            } else {
                "row"
            };
            out.push(format!("{how} {}", cut(rest, "href=\"#/k/", "\"")));
        }
        at += next + 1;
    }
    out
}

/// A session started beside another is placed where that one works now: what was said in it since the record was last
/// gone through counts (the deck goes through the record by itself only every so often).
#[test]
fn a_session_beside_another_is_placed_where_that_one_works_now_though_the_record_was_not_gone_through()
 {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, _space, record) = garden(&w, &m);
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    let a = stopped_at(
        &w,
        &m,
        &ws,
        "c-a",
        1_700_000_000.0,
        "look at the list",
        &format!("Read({app}/list.py)"),
    );
    // (nothing has gone through the record since that was said)
    assert!(!record.of_sessions().unwrap().contains_key(&a));
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "codex", "after": a, "prompt": "go on from there", "group": "tmux:work"})),
    ));
    assert!(ok, "{r}");
    let d = r["kept"].as_str().unwrap().to_string();
    let of = record.of_sessions().unwrap();
    assert_eq!(
        (&of[&a]["id"], &of[&d]["id"]),
        (&json!(mid(&app)), &json!(mid(&app)))
    );
    // (it works on the library now, and nothing goes through the record: the note for a session beside it names the
    // library, where it works by the time the note is asked for)
    m.book
        .say(
            &a,
            1,
            &format!("/none/{a}.jsonl"),
            2,
            &[
                json!({"who": "user", "text": "now the library", "at": 1_700_000_100.0}),
                json!({"who": "tool", "text": format!("Edit({lib}/util.py)"), "at": 1_700_000_101.0}),
            ],
            0,
            false,
        )
        .unwrap();
    assert_eq!(record.of_sessions().unwrap()[&a]["id"], json!(mid(&app)));
    let (ok, r) = answer(m.keep.act(
        "handover",
        &obj(json!({"id": a, "kind": "codex", "beside": true})),
    ));
    assert!(ok, "{r}");
    let note = r["note"].as_str().unwrap();
    assert!(
        note.lines()
            .any(|l| l == "项目：lib" || l == "Project: lib"),
        "{note}"
    );
}

/// The page (`web/kept.js`, run in node as the browser runs it) given the rows the deck makes: the sessions of a
/// workspace by project in the sidebar and on its page, the project beside a session's title and its menu, the panel
/// for another agent, the placing and its undo; no matter title or session title drawn as markup.
#[test]
fn the_page_puts_the_sessions_of_one_project_together_from_the_deck_s_own_rows() {
    // (node where it is found now: the test's world has only the system's folders on its PATH)
    let node = match std::process::Command::new("node")
        .args(["-e", "process.stdout.write(process.execPath)"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8(o.stdout).unwrap(),
        _ => {
            eprintln!("no node here: the page is not drawn");
            return;
        }
    };
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, space, record) = garden(&w, &m);
    let (web, tools, notes) = (
        format!("{ws}/web"),
        format!("{ws}/tools"),
        w.folder("home/garden/notes"),
    );
    repo(&web);
    repo(&tools);
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    let t0 = 1_700_000_000.0;
    // (in the folder of the repositories, as the person works, or in one of them; the latest first:)
    let s1 = stopped_at(&w, &m, &app, "c-s1", t0 + 9000.0, "fix the list", ""); // app, by its folder
    let s2 = stopped_at(
        &w,
        &m,
        &ws,
        "c-s2",
        t0 + 8000.0,
        "tidy the library",
        &format!("Edit({lib}/util.py)"),
    ); // lib, alone on it
    let s3 = stopped_at(&w, &m, &notes, "c-s3", t0 + 7000.0, "a note to self", ""); // on no project
    let s4 = stopped_at(
        &w,
        &m,
        &ws,
        "c-s4",
        t0 + 6000.0,
        "look at the list",
        &format!("Read({app}/list.py)"),
    ); // app
    let p = stopped_at(
        &w,
        &m,
        &ws,
        "c-p",
        t0 + 5000.0,
        "the front page",
        &format!("Edit({web}/index.html)"),
    ); // web, then put on app
    let s6 = stopped_at(&w, &m, &web, "c-s6", t0 + 4000.0, "hello", ""); // web, alone on it; its folder is called so
    let t1 = stopped_at(
        &w,
        &m,
        &ws,
        "c-t1",
        t0 + 2000.0,
        "the build",
        &format!("Edit({tools}/build.sh)"),
    ); // tools
    let t2 = stopped_at(&w, &m, &tools, "c-t2", t0 + 1000.0, "the build again", ""); // tools
    let x = stopped_at(&w, &m, &app, "c-x", t0 + 500.0, "an old try", ""); // app, archived
    record.index(false, None, true, true).unwrap();
    // (the person's word on a whole session; a title of their own; another agent beside a session; one put away)
    assert_eq!(
        act(&m, "kept", json!({"id": p, "do": "place", "to": mid(&app)})),
        (true, String::new())
    );
    assert_eq!(
        act(&m, "kept", json!({"id": s1, "do": "title", "title": ST})),
        (true, String::new())
    );
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "codex", "after": s1, "prompt": "go on from there", "group": "tmux:work"})),
    ));
    assert!(ok, "{r}");
    let d = r["kept"].as_str().unwrap().to_string();
    assert_eq!(
        act(&m, "kept", json!({"id": x, "do": "archive"})),
        (true, String::new())
    );
    // (the project renamed as the desk renames one)
    assert!(record.set(&mid(&app), Some(MT), None, None, None).unwrap());
    // (one that runs, in the repository's folder, stopped at a question for the person)
    let file = w.p("home/w0.jsonl");
    std::fs::write(
        &file,
        said_line("user", "hello", "2026-11-28T10:00:00.000Z") + "\n",
    )
    .unwrap();
    let now = sturnus_base::now();
    let mut row = session(
        json!({"session": "c-w0", "pid": 500, "pid_at": 70, "transcript": file, "home": app, "cwd": app, "state": "waiting", "at": now - 60.0, "since": now - 90.0}),
    );
    let w0 = m.book.bind(&rows_of(&row), None, 0.0, None).unwrap()["claude:abc"].clone();
    row.insert("kept".into(), w0.clone().into());
    let snap = |live: &mut Vec<Obj>| {
        let (kept, spaces) = m.keep.kept_view(live).unwrap();
        json!({"kept": rows(&kept), "spaces": rows(&spaces), "sessions": rows(live)})
    };
    let mut live = vec![row];
    let first = snap(&mut live);
    // (the rows as the deck has them: each on the project the design says, the person's placing said, the tie kept)
    let of = |id: &str| {
        first["kept"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["id"] == json!(id))
            .unwrap_or_else(|| panic!("{id} not listed"))
            .clone()
    };
    for (k, on) in [
        (&w0, &app),
        (&d, &app),
        (&s1, &app),
        (&s4, &app),
        (&p, &app),
        (&s2, &lib),
        (&s6, &web),
        (&t1, &tools),
        (&t2, &tools),
    ] {
        assert_eq!(of(k)["matter"]["id"], json!(mid(on)), "{k}");
        assert_eq!(of(k)["space"], json!(space), "{k}");
    }
    assert_eq!(of(&s1)["matter"]["title"], json!(MT));
    assert_eq!(of(&p)["matter"]["put"], json!(true));
    assert!(of(&s4)["matter"].get("put").is_none());
    assert!(of(&s3).get("matter").is_none());
    assert_eq!(of(&d)["after"], json!({"kept": s1, "title": ST}));
    assert_eq!(of(&d)["title"], json!(ST));
    assert_eq!(of(&w0)["live"], json!("claude:abc"));
    assert_eq!(first["kept"].as_array().unwrap().len(), 10);
    let archived = Value::Object(m.keep.kept_row(&x).unwrap());
    assert!(
        archived["archived"].as_f64().is_some_and(|t| t > 0.0),
        "{archived}"
    );
    for k in [&t1, &t2] {
        assert_eq!(
            act(&m, "kept", json!({"id": k, "do": "pin"})),
            (true, String::new())
        );
    }
    let pinned = snap(&mut live);

    let web_dir = format!("{}/../../web", env!("CARGO_MANIFEST_DIR"));
    let ids = json!({"w0": w0, "d": d, "s1": s1, "s2": s2, "s3": s3, "s4": s4, "p": p, "s6": s6, "t1": t1, "t2": t2, "x": x});
    let mids = json!({"app": mid(&app), "lib": mid(&lib), "web": mid(&web), "tools": mid(&tools)});
    let input = json!({"web": web_dir, "space": space, "first": first, "pinned": pinned, "archived": archived, "ids": ids, "mids": mids});
    let mut node = std::process::Command::new(&node)
        .arg(format!(
            "{}/tests/together_page.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        node.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let r = node.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out: Vec<(String, String)> = serde_json::from_slice(&r.stdout).unwrap();
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };

    // (nothing reaches the page as markup, nor as a value the page did not mean to write)
    for (what, html) in &out {
        for raw in [
            MT,
            ST,
            "<img src=",
            "alert(1)>",
            "alert(2)>",
            "[object",
            "undefined",
            "NaN",
        ] {
            assert!(
                !html.contains(raw),
                "{what}: {raw} comes out as it is: {html}"
            );
        }
    }
    for lang in ["zh", "en"] {
        let d_ = |what: &str| drawn(&format!("{lang} · {what}"));
        // (the sidebar: the project's line where two or more are on it, its sessions under it in the list's order,
        // brought to the place of the first; one alone on its project, and one on none, plain rows where they stand)
        let line = format!("line {MT_TEXT} 5");
        let open = side_shown(&d_("side space open"));
        assert_eq!(
            open,
            [
                line.clone(),
                format!("in {w0}"),
                format!("in {d}"),
                format!("in {s1}"),
                format!("in {s4}"),
                format!("in {p}"),
                format!("row {s2}"),
                format!("row {s3}"),
                format!("row {s6}"),
                "line tools 2".to_string(),
                format!("in {t1}"),
                format!("in {t2}"),
            ],
            "{lang}"
        );
        // (as it opens: the first six of the list's own order (w0, d, s1, s2, s3, s4) and what runs, and only then
        // those of one project brought together: s2 and s3 do not give way to the older p. The line still says all
        // five. The rest behind the cut, a project none of whose rows is in sight without its line)
        let side = d_("side space");
        assert_eq!(
            side_shown(&side),
            [
                line.clone(),
                format!("in {w0}"),
                format!("in {d}"),
                format!("in {s1}"),
                format!("in {s4}"),
                format!("row {s2}"),
                format!("row {s3}"),
            ],
            "{lang}: {side}"
        );
        assert!(
            side.contains("data-kopen=")
                && side.contains(if lang == "zh" {
                    "还有 4 条"
                } else {
                    "4 more"
                }),
            "{side}"
        );
        // (the line: the project's name, how many, and a + that goes on from the latest of them; each row's hover
        // text names its project, and what it goes on from)
        assert!(
            side.contains(&format!("data-kmshut=\"{space}|{}\"", mid(&app))),
            "{side}"
        );
        assert!(side.contains(&format!("data-kbeside=\"{d}\"")), "{side}");
        let hover = |html: &str, id: &str| -> String {
            let i = html
                .find(&format!("href=\"#/k/{id}\" title=\""))
                .unwrap_or_else(|| panic!("no row {id}"));
            let rest = &html[i + format!("href=\"#/k/{id}\" title=\"").len()..];
            rest[..rest.find('"').unwrap()].to_string()
        };
        let pj = if lang == "zh" { "项目 " } else { "Project " };
        let open_html = d_("side space open");
        assert!(
            hover(&open_html, &s4).contains(&format!("{pj}{MT_TEXT}")),
            "{open_html}"
        );
        assert!(
            hover(&open_html, &s2).contains(&format!("{pj}lib")),
            "{open_html}"
        );
        assert!(!hover(&open_html, &s3).contains(pj), "{open_html}");
        let goes_on = if lang == "zh" {
            format!("接着「{ST_TEXT}」做")
        } else {
            format!("Goes on from “{ST_TEXT}”")
        };
        assert!(hover(&open_html, &d).contains(&goes_on), "{open_html}");
        assert!(
            open_html.contains(&format!("<span>{ST_TEXT}</span>")),
            "{open_html}"
        );
        // (folded: under the line only the row being looked at; how many wait for the person, said on it)
        // (a project folded takes one place of the six: folding it hides nothing else, and brings up what was cut)
        let rest = [
            format!("row {s2}"),
            format!("row {s3}"),
            format!("row {s6}"),
            "line tools 2".to_string(),
            format!("in {t1}"),
            format!("in {t2}"),
        ];
        assert_eq!(
            side_shown(&d_("side space app shut at s4")),
            [vec![line.clone(), format!("in {s4}")], rest.to_vec()].concat(),
            "{lang}"
        );
        let shut = d_("side space app shut");
        assert_eq!(
            side_shown(&shut),
            [vec![line.clone()], rest.to_vec()].concat(),
            "{lang}"
        );
        assert!(!shut.contains("data-kopen="), "{shut}");
        // (a folded project behind the cut is one of what "N more" brings up: p, s6 and the line of tools)
        let tools_shut = d_("side space tools shut");
        assert_eq!(side_shown(&tools_shut), side_shown(&side), "{lang}");
        assert!(
            tools_shut.contains(if lang == "zh" {
                "还有 3 条"
            } else {
                "3 more"
            }),
            "{tools_shut}"
        );
        // (the latest of the project's sessions pinned, so not under its line: the + still goes on from it)
        let top = d_("side space top pinned");
        assert_eq!(
            side_shown(&top)[..2],
            [format!("row {d}"), format!("line {MT_TEXT} 4")],
            "{lang}"
        );
        assert!(top.contains(&format!("data-kbeside=\"{d}\"")), "{top}");
        assert!(
            shut.contains("<span class=\"c\">5</span><span class=\"n hot\""),
            "{shut}"
        );
        assert!(!open_html.contains("class=\"n hot\""), "{open_html}");
        let shut_open = d_("side space open app shut");
        assert_eq!(
            side_shown(&shut_open),
            [
                line.clone(),
                format!("row {s2}"),
                format!("row {s3}"),
                format!("row {s6}"),
                "line tools 2".into(),
                format!("in {t1}"),
                format!("in {t2}")
            ],
            "{lang}"
        );
        // (by status, agent, date, or as one list; and the pinned: by matter nowhere)
        for v in [
            "side view state",
            "side view kind",
            "side view day",
            "side view flat",
        ] {
            let h = d_(v);
            assert!(!h.contains("data-kmshut"), "{lang} {v}: {h}");
            assert!(
                side_shown(&h).iter().all(|x| x.starts_with("row ")),
                "{lang} {v}"
            );
        }
        let pinned_side = side_shown(&d_("side pinned"));
        assert_eq!(
            pinned_side[..2],
            [format!("row {t1}"), format!("row {t2}")],
            "{lang}: pinned first, plain"
        );
        assert_eq!(pinned_side[2], line, "{lang}");
        assert!(
            !pinned_side.iter().any(|x| x.starts_with("line tools")),
            "{lang}"
        );
        for k in [&t1, &t2] {
            assert_eq!(
                pinned_side
                    .iter()
                    .filter(|x| x.ends_with(k.as_str()))
                    .count(),
                1,
                "{lang}: {k}"
            );
        }

        // (the workspace's page: a line over a project two are on, the project's name before the folder where the two
        // differ)
        let page = d_("space page");
        let n = |k: usize| {
            if lang == "zh" {
                format!("{k} 条会话")
            } else {
                format!("{k} sessions")
            }
        };
        assert!(
            page.contains(&format!(
                "<div class=\"wk-ph\"><b>{MT_TEXT}</b><span>{}</span></div>",
                n(5)
            )),
            "{page}"
        );
        assert!(
            page.contains(&format!(
                "<div class=\"wk-ph\"><b>tools</b><span>{}</span></div>",
                n(2)
            )),
            "{page}"
        );
        assert_eq!(page.matches("class=\"wk-ph\"").count(), 2, "{page}");
        assert_eq!(
            page.matches("<div class=\"wk-row in\">").count(),
            7,
            "{page}"
        );
        assert_eq!(page.matches("<div class=\"wk-row\">").count(), 3, "{page}");
        assert!(
            page.contains("<span class=\"w where\">lib · <span class=\"mono\">garden</span>"),
            "{page}"
        );
        assert!(
            page.contains("<span class=\"w where\"><span class=\"mono\">web"),
            "{page}"
        );
        assert!(!page.contains("web · "), "{page}");
        assert!(
            page.contains("<span class=\"w where\"><span class=\"mono\">notes</span>"),
            "{page}"
        );
        assert!(page.contains(&format!("<b>{ST_TEXT}</b>")), "{page}");
        let order: Vec<usize> = [&w0, &d, &s1, &s4, &p, &s2, &s3, &s6, &t1, &t2]
            .iter()
            .map(|k| page.find(&format!("href=\"#/k/{k}\"")).unwrap())
            .collect();
        assert!(order.windows(2).all(|x| x[0] < x[1]), "{page}");

        // (the project beside a session's title: its name, or that it is on none; none on an archived one)
        let chip = |html: &str| -> Option<String> {
            let i = html.find("data-kplace aria-haspopup=\"menu\"")?;
            let rest = &html[i..];
            let j = rest.find("<span class=\"nm\">").unwrap() + "<span class=\"nm\">".len();
            Some(rest[j..j + rest[j..].find("</span>").unwrap()].to_string())
        };
        assert_eq!(chip(&d_("head s1")), Some(MT_TEXT.into()));
        assert_eq!(chip(&d_("head s2")), Some("lib".into()));
        assert_eq!(
            chip(&d_("head s3")),
            Some(
                if lang == "zh" {
                    "未归到项目"
                } else {
                    "No project"
                }
                .into()
            )
        );
        assert!(d_("head s3").contains("kh-model kh-proj none"));
        assert_eq!(chip(&d_("head x")), None);
        assert!(!d_("head menu x").contains("kplace-menu"));
        assert!(d_("head s1").contains(&format!(">{ST_TEXT}</h1>")));
        // (its menu: the projects of the list, the one it is on marked; the way back only where the person put it)
        let menu = d_("head menu s2");
        for (m_, on) in [
            (mid(&app), false),
            (mid(&lib), true),
            (mid(&web), false),
            (mid(&tools), false),
        ] {
            assert!(
                menu.contains(&format!("aria-checked=\"{on}\" data-kplaceto=\"{m_}\"")),
                "{menu}"
            );
        }
        assert!(
            menu.contains(&format!(
                "title=\"{MT_TEXT}\"><span class=\"nm\">{MT_TEXT}</span>"
            )),
            "{menu}"
        );
        assert!(!menu.contains("data-kplaceto=\"\""), "{menu}");
        let menu = d_("head menu p");
        assert!(
            menu.contains(&format!(
                "aria-checked=\"true\" data-kplaceto=\"{}\"",
                mid(&app)
            )),
            "{menu}"
        );
        assert!(menu.contains("data-kplaceto=\"\""), "{menu}");
        assert!(!d_("head s1").contains("kplace-menu"));

        // (another session beside one: the way to it beside the words of one that is open; its panel, with any
        // agent and no choice of where; a stopped one's panel, with the choice)
        assert!(d_("beside w0").contains("data-khand"));
        assert!(d_("beside s1").contains("data-khand"));
        assert_eq!(d_("beside x"), "");
        let foot = d_("foot w0");
        assert!(
            foot.contains("data-khandkind=\"claude\"") && foot.contains("data-khandkind=\"codex\""),
            "{foot}"
        );
        assert!(!foot.contains("data-khandway"), "{foot}");
        let foot = d_("foot s1");
        assert!(
            !foot.contains("data-khandkind=\"claude\"")
                && foot.contains("data-khandkind=\"codex\""),
            "{foot}"
        );
        assert!(
            foot.contains("data-khandway=\"same\" aria-pressed=\"true\"")
                && foot.contains("data-khandway=\"beside\" aria-pressed=\"false\""),
            "{foot}"
        );
        // (the panel of the one that goes on from another: which, by its title)
        let info = d_("info d");
        assert!(
            info.contains(&format!("<a href=\"#/k/{s1}\">{ST_TEXT}</a>")),
            "{info}"
        );

        // (placed, said in a line with an undo; the undo puts it back where the person had it, else to what its work
        // says)
        let undo = d_("undo s2");
        let now_under = if lang == "zh" {
            format!("已归到 {MT_TEXT}")
        } else {
            format!("Now under {MT_TEXT}")
        };
        assert!(undo.contains(&now_under), "{undo}");
        assert_eq!(
            serde_json::from_str::<Value>(&d_("calls s2")).unwrap(),
            json!([["kept", {"id": s2, "do": "place", "to": mid(&app)}], ["kept", {"id": s2, "do": "place", "to": ""}]])
        );
        assert!(d_("undo p").contains(if lang == "zh" {
            "已归到 lib"
        } else {
            "Now under lib"
        }));
        assert_eq!(
            serde_json::from_str::<Value>(&d_("calls p")).unwrap(),
            json!([["kept", {"id": p, "do": "place", "to": mid(&lib)}], ["kept", {"id": p, "do": "place", "to": mid(&app)}]])
        );
    }
}
