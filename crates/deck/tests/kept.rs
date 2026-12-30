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
mod page;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
    made_with(file, table, run, |_| Arc::new(NoAccounts))
}

fn made_with(
    file: &Path,
    table: Vec<P>,
    run: fn(&[String]) -> Ran,
    accounts: fn(Arc<Book>) -> Arc<dyn api::Accounts>,
) -> Made {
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
        accounts: accounts(book.clone()),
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
    m.book.learn(&[conv("spawned", &spawned)], None).unwrap(); // (taken out for good: not learned from disk again)
    assert_eq!(m.book.all().unwrap().len(), 6);
}

/// class OwnSessions
/// A window of Claude Code's opened by hand is not in the list, nor counted in its workspace, until something is said in
/// it: its session is in the record from the moment it starts. One that asks something, is at work, was started from the
/// page, or was named, pinned or placed by the person is there to be seen.
#[test]
fn a_window_with_nothing_said_in_it_is_not_listed_until_something_is() {
    let w = world();
    let (d, m) = (w.folder("d"), made(&w, vec![], nothing));
    let space = m
        .book
        .space_add("work", std::slice::from_ref(&d), None, "", None)
        .unwrap();
    let file = format!("{d}/c1.jsonl");
    let row = |state: &str| {
        session(
            json!({"session": "c1", "pid": 500, "pid_at": 70, "transcript": file, "home": d, "cwd": d, "state": state}),
        )
    };
    let kid = m
        .book
        .bind(&rows(&[row("idle")]), Some(121.0), 0.0, None)
        .unwrap()["claude:abc"]
        .clone();
    // (whether it is in the list, how many its workspace is said to have, and whether its own row is still known)
    let seen = |over: Value| {
        let mut s = row("idle");
        s.insert("kept".into(), kid.clone().into());
        s.extend(obj(over));
        let mut rows = [s];
        let (kept, spaces) = m.keep.kept_view(&mut rows).unwrap();
        let sp = spaces
            .iter()
            .find(|x| x["id"] == json!(space))
            .unwrap()
            .clone();
        assert!(m.keep.kept_row(&kid).is_some(), "its page still opens");
        assert_eq!(sp["n"], sp["live"]);
        let listed = kept.iter().any(|k| k["id"] == json!(kid));
        // (said on the row that runs it, too, which a phone's page lists)
        assert_eq!(rows[0].contains_key("unsaid"), !listed);
        assert_eq!(sp["n"], json!(u8::from(listed)));
        listed
    };
    assert!(!seen(json!({})), "its file is not written yet");
    let write = |lines: &[Value]| {
        let all: String = lines.iter().map(|l| l.to_string() + "\n").collect();
        std::fs::write(&file, all).unwrap();
    };
    let user = |text: &str| json!({"type": "user", "entrypoint": "cli", "message": {"role": "user", "content": text}});
    let model = [
        user("<command-name>/model</command-name>\n<command-args></command-args>"),
        user("<local-command-stdout>Set model to Opus</local-command-stdout>"),
    ];
    write(&model);
    assert!(!seen(json!({})), "only the model was changed in it");
    assert!(
        seen(json!({"state": "waiting"})),
        "it asks something: the person has to see it"
    );
    assert!(seen(json!({"state": "working"})), "at work");
    assert!(seen(json!({"starting": true})), "just being opened");
    for (set, unset) in [
        (json!({"title": "mine"}), json!({"title": ""})),
        (json!({"pinned": true}), json!({"pinned": false})),
    ] {
        m.book.set(&kid, &set).unwrap();
        assert!(seen(json!({})), "{set}: the person's word on it");
        m.book.set(&kid, &unset).unwrap();
    }
    let how = |to: &str| {
        m.book
            .tx(|c| {
                Ok(
                    c.execute("UPDATE segs SET how = ?1 WHERE kept = ?2", [to, &kid])
                        .map(|_| ())?,
                )
            })
            .unwrap();
    };
    how("new");
    assert!(seen(json!({})), "started from the page");
    how("found");
    assert!(!seen(json!({})));
    write(&[model[0].clone(), model[1].clone(), user("mend the lamp")]);
    assert!(seen(json!({})), "something was said in it");
    // (a line that cannot be read says nothing either way: it is shown; so is a file that lost what it held)
    for held in ["{\"type\": \"user\", \"mess", ""] {
        std::fs::write(&file, held).unwrap();
        assert!(seen(json!({})), "{held:?}");
    }
    // (a second conversation, begun by /clear, with nothing in it: as the first was. That one's file gone since: it
    // held something)
    write(&model);
    let next = format!("{d}/c2.jsonl");
    std::fs::copy(&file, &next).unwrap();
    sql(
        &m.book,
        &format!(
            "INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES ('{kid}', 2, 'claude', 'c2', '{next}', 122, 'clear')"
        ),
    );
    assert!(!seen(json!({})));
    std::fs::remove_file(&file).unwrap();
    assert!(seen(json!({})), "the first conversation's file is gone");
    assert_eq!(m.keep.subs_out().unwrap(), 0);
}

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
    // five that look like it but are not: one a summary gave a title, one that left a line of what it said, one
    // with words copied here, one the person started from the page, one that replied: their files have gone since, or
    // are to come)
    let silent: Vec<Value> = [
        "silent",
        "silent-titled",
        "silent-noted",
        "silent-said",
        "silent-started",
        "silent-replied",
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
    sql(
        "UPDATE kept SET replied = 250 WHERE id = ?",
        &ids["silent-replied"],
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
    // (a window in which only the model was changed: Claude Code writes the file for that alone. And one in which
    // something was said after it)
    let model = [
        json!({"type": "file-history-snapshot", "messageId": "m", "snapshot": {}}),
        json!({"type": "user", "isMeta": true, "entrypoint": "cli", "message": {"role": "user", "content": "<local-command-caveat>Caveat: the messages below were generated by the user while running local commands.</local-command-caveat>"}}),
        json!({"type": "user", "entrypoint": "cli", "message": {"role": "user", "content": "<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}),
        json!({"type": "user", "entrypoint": "cli", "message": {"role": "user", "content": "<local-command-stdout>Set model to Opus</local-command-stdout>"}}),
    ]
    .map(|l| l.to_string() + "\n")
    .concat();
    let told = json!({"type": "user", "entrypoint": "cli", "message": {"role": "user", "content": "mend the lamp"}}).to_string() + "\n";
    std::fs::write(format!("{d}/model-only.jsonl"), &model).unwrap();
    std::fs::write(format!("{d}/model-said.jsonl"), model + &told).unwrap();
    m.book
        .learn(
            &["model-only", "model-said"].map(|n| conv(n, &format!("{d}/{n}.jsonl"))),
            None,
        )
        .unwrap();
    assert_eq!(m.keep.subs_out().unwrap(), 6);
    assert_eq!(m.keep.subs_out().unwrap(), 0);
    assert_eq!(
        names(&m.book, "work-"),
        [
            "model-said",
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
            "silent-replied",
            "silent-said",
            "silent-started",
            "silent-titled",
            "started"
        ]
    );
    assert_eq!(m.rows.notes().len(), 1);
    // (a run is taken out for good: not learned from disk again)
    m.book.learn(&[conv("run", &files["run"])], None).unwrap();
    assert_eq!(m.book.all().unwrap().len(), 16);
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
            json!({"kind": "claude", "name": "Fix the list", "group": "tmux:work", "cwd": proj, "kept": kid, "given": true})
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
    // the command as set; one set to nothing is the usual one
    let set = json!({"launch": {"claude": ["claude", "--model", "opus"], "codex": []}});
    assert_eq!(
        argv(set.clone(), "claude", "", "", ""),
        ["claude", "--model", "opus"]
    );
    assert_eq!(argv(set.clone(), "codex", "", "", ""), ["codex"]);
}

/// A session of Cursor's that an earlier version kept: read from the record's own copy, put away and deleted as any
/// other, handed to another agent, and not gone on with as Cursor's.
#[test]
fn a_session_kept_of_cursor_s_is_read_and_handed_over_and_not_gone_on_with() {
    let w = world();
    let (proj, m) = (w.folder("home/proj"), made(&w, vec![], tmux_opens));
    let kid = stopped(&w, &m, &proj, "conv-1", "Fix the list", "fixer");
    m.keep.keep_talk(Some(&kid), 8 << 20).unwrap();
    sql(&m.book, "UPDATE kept SET kind = 'cursor'");
    sql(&m.book, "UPDATE segs SET kind = 'cursor'");
    // (its own file is there still, longer than when it was copied; the copy is one of the last part of it, by an
    // older reading: both are reasons to read it again)
    let file = w.p("home/.claude/projects/-p/conv-1.jsonl");
    let more = said_line("user", "never copied", "2026-11-28T11:00:00.000Z");
    let had = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, had + &more + "\n").unwrap();
    sql(&m.book, "UPDATE reads SET clipped = 1, v = v - 1");
    m.keep.keep_again(8 << 20).unwrap();
    m.keep.keep_talk(None, 8 << 20).unwrap();
    m.keep.kept_refresh().unwrap();

    // listed, its page opened, what was said read and found
    let (mut none, get) = (vec![], |m: &Made| m.keep.kept_row(&kid).unwrap());
    let (listed, _) = m.keep.kept_view(&mut none).unwrap();
    let row = listed.iter().find(|k| k["id"] == json!(kid)).unwrap();
    assert_eq!(
        (&row["kind"], &row["title"]),
        (&json!("cursor"), &json!("Fix the list"))
    );
    let page = m.keep.kept_page(&kid).unwrap().unwrap();
    assert_eq!(page["kept"]["segs"][0]["kind"], json!("cursor"));
    let (items, left) = m.keep.kept_said(&kid, 200).unwrap();
    assert_eq!((texts(&items), left), (vec!["hello"], false));
    assert_eq!(items[0]["kind"], json!("cursor"));
    let (items, ..) = m.keep.history_page(&kid, None).unwrap();
    assert_eq!(texts(&items), ["hello"]);
    let hits = m.keep.search("hello").unwrap();
    assert_eq!((hits.len(), &hits[0]["kept"]), (1, &json!(kid)));
    assert!(m.keep.search("never copied").unwrap().is_empty());

    // on as Cursor's: refused, whether it is named or not, in the person's language, and no terminal opened
    let over = "Sturnus 不再支持 Cursor；可以换 Claude Code 或 Codex 接着做";
    let en = "Sturnus no longer supports Cursor; Claude Code or Codex can go on from here";
    for kind in ["", "cursor"] {
        let on = || {
            act(
                &m,
                "resume",
                json!({"id": kid, "text": "go on", "kind": kind}),
            )
        };
        assert_eq!(on(), (false, over.into()), "{kind:?}");
        let said = sturnus_base::with_lang(Some(sturnus_base::Lang::En), on);
        assert_eq!(said, (false, en.into()), "{kind:?}");
    }
    assert_eq!(
        act(&m, "new", json!({"kind": "cursor", "cwd": proj})),
        (false, "选一个 agent，或终端".into())
    );
    assert_eq!(
        act(&m, "handover", json!({"id": kid, "kind": "cursor"})),
        (false, "选一个 agent".into())
    );
    let new = |x: &String| x == "new-session" || x == "new-window";
    assert!(!m.ran.lock().unwrap().iter().any(|a| a.iter().any(new)));
    assert!(m.rows.launched.lock().unwrap().is_empty());
    // (nor is it offered with those a restart ended)
    let mut ended = get(&m);
    ended.insert(
        "ended".into(),
        json!({"why": "restart", "at": sturnus_base::now()}),
    );
    ended.insert("live".into(), Value::Null);
    assert!(m.keep.recover_view(&[ended.clone()]).is_empty());
    ended.insert("kind".into(), json!("codex"));
    assert_eq!(m.keep.recover_view(&[ended]), std::slice::from_ref(&kid));

    // to another agent, with what was said: from the start
    for (kind, argv0) in [("codex", "codex"), ("claude", "claude")] {
        let (ok, r) = answer(m.keep.act(
            "handover",
            &obj(json!({"id": kid, "kind": kind, "beside": true})),
        ));
        assert!(ok, "{r}");
        let record = std::fs::read_to_string(r["file"].as_str().unwrap()).unwrap();
        assert!(record.contains("hello") && !record.contains("never copied"));
        m.rows.launched.lock().unwrap().clear();
        let (ok, r) = answer(
            m.keep
                .launch(&kid, "read the handover", "tmux:work", kind, false),
        );
        assert!(ok, "{r}");
        let asked = opened(&m.ran);
        let argv = &asked[asked.iter().position(|x| x == "--").unwrap() + 1..];
        assert_eq!(argv[0], argv0);
        assert_eq!(argv.last().unwrap(), "read the handover");
        assert!(!argv.iter().any(|x| x == "--resume" || x == "conv-1"));
    }

    // put away (not while its terminal is only being opened: it would come up all the same), and deleted
    let put_away = || act(&m, "kept", json!({"id": kid, "do": "archive"}));
    assert_eq!(put_away(), (false, "它的终端还在打开，过几秒再归档".into()));
    m.rows.launched.lock().unwrap().clear();
    assert!(put_away().0);
    assert!(get(&m)["archived"].as_f64().is_some());
    assert!(act(&m, "kept", json!({"id": kid, "do": "delete"})).0);
    assert!(m.book.get(&kid).unwrap().is_none());
    assert!(Path::new(&file).exists());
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

// ---------- a folder trusted in the agents' own lists ----------

/// git with ARGS in the folder DIR.
fn git(dir: &str, args: &[&str]) {
    let done = std::process::Command::new("git")
        .args(["-C", dir])
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

const CODEX_S: &str = "# mine\nmodel = \"m\"\n\n[tui]\ntheme = \"dark\"\n";

/// The agents' own files in W's home folder, as on a machine both have run on: each with something of its own in it,
/// and no folder trusted.
fn agents_ran(w: &World) {
    w.folder("home/.codex");
    let claude = json!({"numStartups": 3, "projects": {}});
    std::fs::write(w.p("home/.claude.json"), claude.to_string()).unwrap();
    std::fs::write(w.p("home/.codex/config.toml"), CODEX_S).unwrap();
}

/// The places each agent's own list trusts, as they are called within W: Claude Code's, and Codex's. (What else the two
/// files say is there still.)
fn trusted(w: &World) -> [Vec<String>; 2] {
    let base = std::fs::canonicalize(&w.dir).unwrap();
    let short = |p: &str| {
        let within = Path::new(p).strip_prefix(&base);
        within.map_or(p.to_string(), |p| p.to_string_lossy().into_owned())
    };
    let read = |f: &str| std::fs::read_to_string(w.p(f)).unwrap();
    let all: Value = serde_json::from_str(&read("home/.claude.json")).unwrap();
    assert_eq!(all["numStartups"], 3);
    let claude = (all["projects"].as_object().unwrap().iter())
        .filter(|(_, v)| v["hasTrustDialogAccepted"] == json!(true))
        .map(|(k, _)| short(k))
        .collect();
    let text = read("home/.codex/config.toml");
    let added = text.strip_prefix(CODEX_S).expect("what was there");
    let codex = (sturnus_base::toml::tables(added).unwrap().iter())
        .filter(|t| !t.name.is_empty())
        .map(|t| {
            assert_eq!(
                (t.name.len(), &*t.name[0], t.lines.len()),
                (2, "projects", 1)
            );
            let l = &t.lines[0];
            assert_eq!(&added[l.from..l.to], "trust_level = \"trusted\"\n");
            short(&t.name[1])
        })
        .collect();
    [claude, codex]
}

/// A session of KIND opened in the folder CWD, by what else B says.
fn open_in(m: &Made, kind: &str, cwd: &str, b: Value) {
    let mut all = obj(json!({"kind": kind, "cwd": cwd, "group": "tmux:work"}));
    all.extend(obj(b));
    m.rows.launched.lock().unwrap().clear();
    let (ok, r) = answer(m.keep.new_session(&all));
    assert!(ok, "{r}");
}

/// New after 0.66.1 (brief 77): Claude Code and Codex ask, in the terminal, whether to trust a folder they have not
/// been in, and nothing begins until the person has answered. Where the person opens a session, it is noted for them.
#[test]
fn a_folder_the_person_opens_a_session_in_is_trusted_by_its_agent() {
    let (w, _in_use) = (world(), InUse::new());
    let (app, lib) = (w.p("home/proj/App"), w.p("home/proj/lib"));
    repo(&app);
    repo(&lib);
    git(
        &app,
        &["worktree", "add", "-q", "-b", "away", &w.p("home/away")],
    );
    git(
        &lib,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &app,
            "mod",
        ],
    );
    w.folder("home/proj/App/docs/deep");
    std::os::unix::fs::symlink(&app, w.p("home/link")).unwrap();
    git(
        &w.dir.to_string_lossy(),
        &["clone", "-q", "--bare", &app, &w.p("home/bare.git")],
    );
    git(
        &w.p("home/bare.git"),
        &["worktree", "add", "-q", &w.p("home/of-bare"), "main"],
    );
    git(
        &w.p("home/proj/lib/mod"),
        &["worktree", "add", "-q", "-b", "of-mod", &w.p("home/of-mod")],
    );
    // (one whose git folder lies elsewhere, and a worktree of it; a bare one that is the `.git` of a folder)
    std::fs::create_dir(w.p("home/meta")).unwrap();
    let base = w.dir.to_string_lossy();
    git(
        &base,
        &[
            "clone",
            "-q",
            "--separate-git-dir",
            &w.p("home/meta/.git"),
            &app,
            &w.p("home/apart"),
        ],
    );
    git(
        &w.p("home/apart"),
        &["worktree", "add", "-q", "-b", "two", &w.p("home/of-apart")],
    );
    git(
        &base,
        &["clone", "-q", "--bare", &app, &w.p("home/hold/.git")],
    );
    git(
        &w.p("home/hold/.git"),
        &["worktree", "add", "-q", "-b", "one", &w.p("home/hold/one")],
    );
    // (one that lies beside its worktrees under another name, with a file `.git` that names it)
    beside(&w, &app, "home/kept");
    // (a folder that only says it is a worktree of App's)
    w.folder("home/fake");
    std::fs::copy(w.p("home/away/.git"), w.p("home/fake/.git")).unwrap();
    let m = made(&w, vec![], tmux_opens);
    let none: [Vec<String>; 2] = Default::default();
    let same = |cwd, place| (cwd, [place, place]);
    let mut cases = vec![
        same("home/proj/App", "home/proj/App"),
        // (a folder in it, a worktree of it elsewhere, a link to it: its main checkout)
        same("home/proj/App/docs/deep", "home/proj/App"),
        same("home/away", "home/proj/App"),
        same("home/link", "home/proj/App"),
        // (a repository within another is one of its own; so is one whose git folder lies elsewhere)
        same("home/proj/lib/mod", "home/proj/lib/mod"),
        same("home/apart", "home/apart"),
        same("home/fake", "home/fake"),
        // (a worktree goes by the folder that holds its repository's `.git`; where that has another name, Claude Code goes by
        // the git folder itself and Codex by the worktree)
        same("home/of-apart", "home/meta"),
        same("home/hold/one", "home/hold"),
        ("home/of-bare", ["home/bare.git", "home/of-bare"]),
        // (there Codex goes by the folder that has it as its `.git`)
        ("home/kept/one", ["home/kept/.bare", "home/kept"]),
        (
            "home/of-mod",
            ["home/proj/lib/.git/modules/mod", "home/of-mod"],
        ),
    ];
    if Path::new(&w.p("home/proj/app")).exists() {
        // (written with other capitals, on a disk that does not tell them apart: as the disk has it)
        cases.push(same("home/proj/app", "home/proj/App"));
    }
    for (cwd, places) in cases {
        for (n, kind) in ["claude", "codex"].into_iter().enumerate() {
            agents_ran(&w);
            open_in(&m, kind, &w.p(cwd), json!({}));
            let mut want = none.clone();
            want[n].push(places[n].into());
            assert_eq!(trusted(&w), want, "{kind} in {cwd}");
        }
    }
    // (by where the folder lies, whatever repository this program was started with: git starts its hooks so)
    {
        let mut env = p13::EnvGuard::new();
        env.set("GIT_DIR", format!("{lib}/.git"));
        env.set("GIT_WORK_TREE", &lib);
        agents_ran(&w);
        for kind in ["claude", "codex"] {
            open_in(&m, kind, &app, json!({}));
        }
        let its = vec!["home/proj/App".to_string()];
        assert_eq!(trusted(&w), [its.clone(), its.clone()]);
        // (and a worktree made for the session is one of the repository it was asked for in)
        agents_ran(&w);
        for kind in ["claude", "codex"] {
            let b = json!({"worktree": true, "title": format!("hook {kind}")});
            open_in(&m, kind, &app, b);
            let made = w.p(&format!("home/proj/App/.claude/worktrees/hook-{kind}"));
            assert_eq!(kept::repo_of(&made).unwrap().0, py::realpath(&app));
        }
        assert_eq!(trusted(&w), [its.clone(), its]);
        assert!(!Path::new(&w.p("home/proj/lib/.claude")).exists());
    }
    // with a worktree of its own: the repository, once and for all that are to come
    agents_ran(&w);
    open_in(
        &m,
        "claude",
        &lib,
        json!({"worktree": true, "title": "One"}),
    );
    assert_eq!(trusted(&w)[0], ["home/proj/lib"]);
    let stands = |f: &str| {
        let m = std::fs::metadata(w.p(f)).unwrap();
        (
            std::os::unix::fs::MetadataExt::ino(&m),
            m.modified().unwrap(),
        )
    };
    let was = stands("home/.claude.json");
    open_in(
        &m,
        "claude",
        &lib,
        json!({"worktree": true, "title": "Two"}),
    );
    assert_eq!(stands("home/.claude.json"), was);
    // a folder in no repository: Claude Code's list has the folder; Codex asks there only where it has settings of its
    // own for Codex, and else is told nothing
    let out = tempfile::tempdir().unwrap();
    let plain = std::fs::canonicalize(out.path()).unwrap();
    let plain = plain.to_string_lossy();
    agents_ran(&w);
    open_in(&m, "claude", &plain, json!({}));
    open_in(&m, "codex", &plain, json!({}));
    assert_eq!(trusted(&w), [vec![plain.to_string()], vec![]]);
    std::fs::create_dir(out.path().join(".codex")).unwrap();
    open_in(&m, "codex", &plain, json!({}));
    assert_eq!(
        trusted(&w),
        [vec![plain.to_string()], vec![plain.to_string()]]
    );
    // the home folder, even where it is a repository, and a terminal with no agent: nothing
    agents_ran(&w);
    open_in(&m, "shell", &app, json!({}));
    repo(&w.p("home"));
    for kind in ["claude", "codex"] {
        open_in(&m, kind, &w.p("home"), json!({}));
        open_in(&m, kind, &w.folder("home/notes"), json!({}));
    }
    assert_eq!(trusted(&w), none);
}

/// What a session opens at its own word runs a repository's own hooks with nobody asked, once it is trusted: that is
/// the person's to say, and holds where they have said it, to either agent.
#[test]
fn what_a_session_opens_is_trusted_only_where_the_person_has_trusted_it() {
    let (w, _in_use) = (world(), InUse::new());
    let (app, lib) = (w.p("home/app"), w.p("home/lib"));
    repo(&app);
    repo(&lib);
    agents_ran(&w);
    let m = made(&w, vec![], tmux_opens);
    let of = |p: &[&str]| p.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    let by = json!({"by_session": true});
    for kind in ["claude", "codex"] {
        open_in(&m, kind, &app, by.clone());
    }
    assert_eq!(trusted(&w), [of(&[]), of(&[])]);
    open_in(&m, "codex", &app, json!({}));
    assert_eq!(trusted(&w), [of(&[]), of(&["home/app"])]);
    open_in(&m, "claude", &app, by.clone());
    open_in(&m, "claude", &lib, by.clone());
    assert_eq!(trusted(&w), [of(&["home/app"]), of(&["home/app"])]);
    // (and the other way round)
    agents_ran(&w);
    open_in(&m, "claude", &lib, json!({}));
    open_in(&m, "codex", &lib, by.clone());
    assert_eq!(trusted(&w), [of(&["home/lib"]), of(&["home/lib"])]);
    // (a yes to one worktree is none to the repository, which is what Claude Code's list speaks for)
    let base = w.dir.to_string_lossy();
    git(
        &base,
        &["clone", "-q", "--bare", &app, &w.p("home/bare.git")],
    );
    for (repo, tree) in [("home/bare.git", "home/of-bare"), ("home/app", "home/away")] {
        git(
            &w.p(repo),
            &["worktree", "add", "-q", "-b", "two", &w.p(tree)],
        );
        agents_ran(&w);
        let place = std::fs::canonicalize(w.p(tree)).unwrap();
        let yes = format!(
            "{CODEX_S}\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            place.display()
        );
        std::fs::write(w.p("home/.codex/config.toml"), yes).unwrap();
        for kind in ["claude", "codex"] {
            open_in(&m, kind, &w.p(tree), by.clone());
        }
        assert_eq!(trusted(&w), [of(&[]), of(&[tree])]);
    }
    // (one to the folder that has a repository's git folder as its own is, by whatever name that goes)
    beside(&w, &app, "home/kept");
    agents_ran(&w);
    open_in(&m, "codex", &w.p("home/kept/one"), json!({}));
    open_in(&m, "claude", &w.p("home/kept/one"), by.clone());
    assert_eq!(trusted(&w), [of(&["home/kept/.bare"]), of(&["home/kept"])]);
    // (taken back while Claude Code's lock is waited for: a yes to the repository that has become one to a worktree)
    let codex = |text: &str| std::fs::write(w.p("home/.codex/config.toml"), text).unwrap();
    let yes = |p: &str| {
        let place = std::fs::canonicalize(w.p(p)).unwrap();
        format!(
            "{CODEX_S}\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            place.display()
        )
    };
    agents_ran(&w);
    codex(&yes("home/app"));
    let lock = w.p("home/.claude.json.lock");
    std::fs::create_dir(&lock).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            codex(&yes("home/away"));
            std::fs::remove_dir(&lock).unwrap();
        });
        open_in(&m, "claude", &w.p("home/away"), by.clone());
    });
    assert_eq!(trusted(&w)[0], of(&[]));
}

/// A repository that is kept as HOLDS/.bare beside its worktrees, a copy of the one in FROM: the file HOLDS/.git names it,
/// and HOLDS/one is a worktree of it.
fn beside(w: &World, from: &str, holds: &str) {
    let at = w.folder(holds);
    let bare = format!("{at}/.bare");
    git(&at, &["clone", "-q", "--bare", from, &bare]);
    std::fs::write(format!("{at}/.git"), "gitdir: ./.bare\n").unwrap();
    let one = format!("{at}/one");
    git(&at, &["worktree", "add", "-q", "-b", "one", &one]);
}

#[test]
fn where_the_person_said_no_or_wants_to_be_asked_nothing_is_noted() {
    let (w, in_use) = (world(), InUse::new());
    let app = w.p("home/app");
    repo(&app);
    agents_ran(&w);
    let m = made(&w, vec![], tmux_opens);
    let files =
        || ["home/.claude.json", "home/.codex/config.toml"].map(|f| std::fs::read(w.p(f)).unwrap());
    let nothing_new = |why: &str| {
        let was = files();
        for kind in ["claude", "codex"] {
            open_in(&m, kind, &app, json!({}));
        }
        assert_eq!(files(), was, "{why}");
    };
    // Codex was told not to trust it: that stands, and Claude Code is not told otherwise
    let word = |p: &str, says: &str| {
        let place = std::fs::canonicalize(p).unwrap();
        format!(
            "[projects.\"{}\"]\ntrust_level = \"{says}\"\n",
            place.display()
        )
    };
    let settings = |text: &str| std::fs::write(w.p("home/.codex/config.toml"), text).unwrap();
    settings(&word(&app, "untrusted"));
    nothing_new("a no");
    // (said of one worktree alone, it holds there, and there only; so does a yes)
    let away = w.p("home/away");
    git(&app, &["worktree", "add", "-q", "-b", "away", &away]);
    agents_ran(&w);
    let was = files();
    settings(&word(&away, "untrusted"));
    for kind in ["claude", "codex"] {
        open_in(&m, kind, &away, json!({}));
    }
    assert_eq!(
        files(),
        [was[0].clone(), word(&away, "untrusted").into_bytes()]
    );
    settings(&word(&away, "trusted"));
    open_in(&m, "codex", &away, json!({}));
    assert_eq!(files()[1], word(&away, "trusted").into_bytes());
    open_in(&m, "codex", &app, json!({}));
    let both = word(&away, "trusted") + "\n" + &word(&app, "trusted");
    assert_eq!(files()[1], both.into_bytes());
    // (a no to the repository is one to what Claude Code would be told, whatever is said of a worktree or a folder)
    w.folder("home/away/docs");
    let docs = w.p("home/away/docs");
    for text in [
        word(&app, "untrusted") + &word(&away, "trusted"),
        word(&app, "untrusted") + &word(&docs, "trusted"),
        word(&away, "untrusted") + &word(&docs, "trusted"),
    ] {
        settings(&text);
        let was = files();
        for kind in ["claude", "codex"] {
            open_in(&m, kind, &docs, json!({}));
        }
        assert_eq!(files(), was, "{text}");
    }
    // (nor one to the folder that has a bare repository beside its worktrees as its own)
    beside(&w, &app, "home/kept");
    let (holds, one) = (w.p("home/kept"), w.p("home/kept/one"));
    agents_ran(&w);
    for text in [
        word(&holds, "untrusted"),
        word(&holds, "untrusted") + &word(&one, "trusted"),
    ] {
        settings(&text);
        let was = files();
        for kind in ["claude", "codex"] {
            open_in(&m, kind, &one, json!({}));
        }
        assert_eq!(files(), was, "{text}");
    }
    // (a folder Codex's settings have, with nothing of trust: Codex goes by that, and a word on the repository would not
    // be heard)
    settings(&word(&docs, "").replace("trust_level = \"\"\n", ""));
    let was = files();
    open_in(&m, "codex", &docs, json!({}));
    assert_eq!(files(), was);
    // (settings that may hold a no which is not read here: nothing is noted for either)
    let (yes, no) = (word(&app, "trusted"), word(&app, "untrusted"));
    let place = no.split('"').nth(1).unwrap();
    for text in [
        format!("{no}trust_level = \"trusted\"\n"),
        format!(
            "[projects]\n\"/w/x='''\" = {{ trust_level = \"trusted\" }}\n\"{place}\".trust_level = \"untrusted\"\n# '''\n"
        ),
        format!("[projects]\n\"{place}\" = {{ trust_level = \"untrusted\" }}\n"),
        format!("projects = {{ \"{place}\" = {{ trust_level = \"untrusted\" }} }}\n"),
        no.replace("/app\"", "/\\u0061pp\""),
        format!("[mcp_servers.\"a\\u0062\"]\ncommand = \"x\"\n{no}"),
        format!("{no}#{}\n", "x".repeat(5 << 20)),
    ] {
        settings(&text);
        nothing_new(&text[..text.len().min(120)]);
    }
    let mode = |f: &str, mode| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(w.p(f), PermissionsExt::from_mode(mode)).unwrap();
    };
    for f in ["home/.codex/config.toml", "home/.claude.json"] {
        // (not to be read; to be read only, as the person has it)
        for m_ in [0o000, 0o444] {
            agents_ran(&w);
            let was = files();
            mode(f, m_);
            open_in(&m, "claude", &app, json!({}));
            open_in(
                &m,
                if m_ == 0 { "claude" } else { "codex" },
                &app,
                json!({}),
            );
            mode(f, 0o644);
            let of = if f.ends_with("json") { 0 } else { 1 };
            assert_eq!(files()[of], was[of], "{f} {m_:o}");
            if m_ == 0 {
                assert_eq!(files()[0], was[0], "{f} {m_:o}");
            }
        }
    }
    // (a link to settings that are not there just now)
    agents_ran(&w);
    let conf = w.p("home/.codex/config.toml");
    std::fs::remove_file(&conf).unwrap();
    std::os::unix::fs::symlink(w.p("away/config.toml"), &conf).unwrap();
    let was = std::fs::read(w.p("home/.claude.json")).unwrap();
    for kind in ["claude", "codex"] {
        open_in(&m, kind, &app, json!({}));
    }
    assert_eq!(std::fs::read(w.p("home/.claude.json")).unwrap(), was);
    assert!(std::fs::symlink_metadata(&conf).unwrap().is_symlink());
    std::fs::remove_file(&conf).unwrap();
    // (what they say while another's lock is waited for: a no to this folder, or to all of it)
    let (lock, conf) = (w.p("home/.claude.json.lock"), m.cfg.clone());
    let says: [&(dyn Fn() + Sync); 2] = [&|| settings(&no), &|| {
        conf.set(obj(json!({"trust_folders": false}))).unwrap();
    }];
    for say in says {
        agents_ran(&w);
        settings(&yes.replace(place, "/w/other"));
        let was = files()[0].clone();
        std::fs::create_dir(&lock).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                say();
                std::fs::remove_dir(&lock).unwrap();
            });
            open_in(&m, "claude", &app, json!({}));
        });
        assert_eq!(files()[0], was);
        assert!(!Path::new(&lock).exists());
    }
    agents_ran(&w);
    nothing_new("switched off");
    m.cfg.set(obj(json!({"trust_folders": true}))).unwrap();
    // a deck to try things on changes nothing of the person's
    drop(in_use);
    nothing_new("a trial");
    let _in_use = InUse::new();
    // what cannot be noted holds nothing up: a lock another holds is waited for a while and left, a list that is none is
    // not written over
    std::fs::create_dir(w.p("home/.claude.json.lock")).unwrap();
    std::fs::write(w.p("home/.codex/config.toml"), "[half").unwrap();
    nothing_new("not to be written");
    assert!(Path::new(&w.p("home/.claude.json.lock")).is_dir());
    std::fs::remove_dir(w.p("home/.claude.json.lock")).unwrap();
    // an agent that was never set up here is given no files
    for f in ["home/.claude.json", "home/.codex/config.toml"] {
        std::fs::remove_file(w.p(f)).unwrap();
    }
    std::fs::remove_dir(w.p("home/.codex")).unwrap();
    for kind in ["claude", "codex"] {
        open_in(&m, kind, &app, json!({}));
    }
    assert!(!Path::new(&w.p("home/.claude.json")).exists());
    assert!(!Path::new(&w.p("home/.codex")).exists());
}

#[test]
fn a_session_gone_on_with_is_trusted_where_it_worked() {
    let (w, _in_use) = (world(), InUse::new());
    let app = w.p("home/app");
    repo(&app);
    agents_ran(&w);
    let m = made(&w, vec![], tmux_opens);
    let kid = stopped(&w, &m, &app, "conv-1", "Fix the list", "fixer");
    m.keep.kept_refresh().unwrap();
    let went = |kind: &str| {
        m.rows.launched.lock().unwrap().clear();
        let (ok, r) = answer(m.keep.launch(&kid, "go on", "tmux:work", kind, false));
        assert!(ok, "{r}");
        trusted(&w).map(|p| p.join(" "))
    };
    assert_eq!(went(""), ["home/app", ""]);
    assert_eq!(went("codex"), ["home/app", "home/app"]);
    // (switched off while Claude Code's lock is waited for)
    agents_ran(&w);
    let (lock, conf) = (w.p("home/.claude.json.lock"), m.cfg.clone());
    std::fs::create_dir(&lock).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            conf.set(obj(json!({"trust_folders": false}))).unwrap();
            std::fs::remove_dir(&lock).unwrap();
        });
        assert_eq!(went(""), ["", ""]);
    });
    m.cfg.set(obj(json!({"trust_folders": true}))).unwrap();
    // one that a session started is no more the person's word now than it was then
    agents_ran(&w);
    let by = kept::StartedBy {
        kept: kid.clone(),
        by: "lead".into(),
        agent: "claude".into(),
        place: "pass".into(),
        ..Default::default()
    };
    kept::by_put(&m.book, &by).unwrap();
    assert_eq!(went(""), ["", ""]);
    // (as long as the record has it: the row is not let go with those whose session is gone)
    let late = |kept: &str| kept::StartedBy {
        kept: kept.into(),
        at: sturnus_base::now(),
        ..by.clone()
    };
    kept::by_put(&m.book, &late("k-gone")).unwrap();
    assert_eq!(went(""), ["", ""]);
    let of = |kid: &str| kept::by_of(&m.book, kid).unwrap().is_some();
    assert_eq!((of(&kid), of("k-gone")), (true, true));
    let gone = kept::StartedBy {
        at: 0.0,
        ..late("k-gone")
    };
    kept::by_put(&m.book, &gone).unwrap();
    kept::by_put(&m.book, &late("k-new")).unwrap();
    assert_eq!((of(&kid), of("k-gone")), (true, false));
}

/// Whose word a session was opened at is kept with it, also where no row says who asked for it (a team's steps): gone on
/// with later, by a deck started anew, it is trusted no more than it was.
#[test]
fn a_session_opened_at_a_session_s_word_stays_so() {
    let (w, _in_use) = (world(), InUse::new());
    let app = w.p("home/app");
    repo(&app);
    agents_ran(&w);
    let kid = {
        let m = made(&w, vec![], tmux_opens);
        let b = json!({"kind": "claude", "cwd": app, "group": "tmux:work", "by_session": true});
        let (ok, r) = answer(m.keep.new_session(&obj(b)));
        assert!(ok, "{r}");
        assert!(kept::by_all(&m.book).unwrap().is_empty());
        r["kept"].as_str().unwrap().to_string()
    };
    let m = made(&w, vec![], tmux_opens);
    m.keep.kept_refresh().unwrap();
    let goes = |kid: &str, kind: &str| {
        m.rows.launched.lock().unwrap().clear();
        let (ok, r) = answer(m.keep.launch(kid, "go on", "tmux:work", kind, false));
        assert!(ok, "{r}");
    };
    goes(&kid, "");
    goes(&kid, "codex");
    assert_eq!(trusted(&w), [vec![], vec![]] as [Vec<String>; 2]);
    // (where the person has said yes meanwhile, it goes for this one too)
    open_in(&m, "claude", &app, json!({}));
    goes(&kid, "codex");
    assert_eq!(trusted(&w), [vec!["home/app"], vec!["home/app"]]);
}

/// The steps of a team a session began under a deck older than that mark: the team's own tables tell them, be a step the
/// last on its part of the work or one that another took up since. (A team the person began is theirs.)
#[test]
fn the_steps_of_a_team_a_session_began_stay_so_too() {
    let (w, _in_use) = (world(), InUse::new());
    let app = w.p("home/app");
    repo(&app);
    agents_ran(&w);
    let m = made(&w, vec![], tmux_opens);
    let none = |_: &str| Ok(());
    let opened = |_: &str, _: &str, _: &str, _: &str| Ok(None);
    let stands = |_: &str| Ok(("idle".to_string(), 0.0));
    let _teams = sturnus_teams::Teams::open(
        m.book.clone(),
        opened,
        |_: &str, _: &str| Ok(false),
        stands,
        none,
        &w.p("jobs"),
        "",
    )
    .unwrap();
    let step = |name: &str| {
        let (tree, _) = kept::worktree_add(&app, name).unwrap();
        let kid = m.book.add(name, &tree, "claude", None, "", None).unwrap();
        (kid, tree)
    };
    let team = |id: &str, by: bool| {
        let [plan, accept, first, last] =
            ["plan", "accept", "first", "last"].map(|s| step(&format!("{id}-{s}")));
        m.book
            .tx(|c| {
                let job = "INSERT INTO jobs (id, repo, goal, n, kind, check_, workflow, state, made, at, lead) \
                     VALUES (?, ?, 'g', 1, 'claude', '', 'build', 'accepting', 1, 1, ?)";
                c.execute(job, [id, &app, &accept.0])?;
                if by {
                    c.execute("INSERT INTO job_by (job, who, at) VALUES (?, 'lead', 1)", [id])?;
                }
                for (what, text) in [("plan", &plan.0), ("accept", &accept.0)] {
                    let log = "INSERT INTO job_log (job, at, what, text) VALUES (?, 1, ?, ?)";
                    c.execute(log, [id, what, text])?;
                }
                // (a piece whose first session ended before it was done; one that is still its first's)
                let piece = "INSERT INTO pieces (job, id, title, brief, state, by, wt) VALUES (?, ?, 't', 'b', 'doing', ?, ?)";
                c.execute(piece, [id, "P1", "another", &first.1])?;
                c.execute(piece, [id, "P2", &last.0, "/w/moved"])?;
                Ok(())
            })
            .unwrap();
        [plan.0, accept.0, first.0, last.0]
    };
    let (its, theirs) = (team("a", true), team("b", false));
    let goes = |kid: &str| {
        agents_ran(&w);
        m.rows.launched.lock().unwrap().clear();
        m.keep.kept_refresh().unwrap();
        let (ok, r) = answer(m.keep.launch(kid, "go on", "tmux:work", "", false));
        assert!(ok, "{r}");
        trusted(&w)[0].join(" ")
    };
    for kid in &its {
        assert_eq!(goes(kid), "");
    }
    for kid in &theirs {
        assert_eq!(goes(kid), "home/app");
    }
}

/// Git that does not answer holds the start up for a moment, and no longer.
#[test]
fn a_slow_git_is_not_waited_for_where_a_folder_is_noted() {
    use std::os::unix::fs::PermissionsExt;
    let (w, _in_use) = (world(), InUse::new());
    let app = w.p("home/app");
    repo(&app);
    agents_ran(&w);
    let m = made(&w, vec![], tmux_opens);
    let (bin, slow) = (w.folder("slow"), w.p("slow/git"));
    let real = sturnus_base::run::which("git").unwrap();
    // (only what is asked for this, which wants the checkout's own git folder too)
    let sh = format!(
        "#!/bin/sh\ncase \"$*\" in *--git-common-dir*) echo x >> '{bin}/asked'; exec /bin/sleep 20;; esac\nexec '{real}' \"$@\"\n"
    );
    std::fs::write(&slow, sh).unwrap();
    std::fs::set_permissions(&slow, PermissionsExt::from_mode(0o755)).unwrap();
    let mut env = p13::EnvGuard::new();
    env.set("PATH", format!("{bin}:/usr/bin:/bin"));
    let began = std::time::Instant::now();
    open_in(&m, "claude", &app, json!({}));
    let took = began.elapsed().as_secs_f64();
    assert_eq!(trusted(&w)[0], [""; 0]);
    let asked = std::fs::read_to_string(w.p("slow/asked")).unwrap();
    assert_eq!(asked.lines().count(), 1);
    assert!(took < 8.0, "{took}");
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

/// An agent told to end takes a moment, and writes its conversation until it has: gone on with right after, its terminal
/// is opened once it has gone (by its own name), and not at all while it stays.
#[test]
fn a_session_just_stopped_is_gone_on_with_once_its_process_has_gone() {
    let w = world();
    let _in_use = InUse::new();
    let mut agent = proc(500, 1, 70.0);
    let m = made(&w, vec![agent.clone()], tmux_opens);
    let (row, kid) = at_rest(&w, &m, 500, json!({}));
    let stays = |p: &P| {
        assert!(m.keep.stop(&row, Some(&kid), "stopped").unwrap());
        m.table.0.lock().unwrap().push(p.clone());
        m.ran.lock().unwrap().clear();
    };
    let go_on = || line(m.keep.launch(&kid, "", "tmux:work", "", false));
    stays(&agent);
    assert_eq!(
        go_on(),
        (false, "它上一个进程还没退出：过几秒再点「继续」".into())
    );
    assert!(m.ran.lock().unwrap().is_empty());
    // (it goes while that is waited for)
    let began = std::time::Instant::now();
    let goes = {
        let table = m.table.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            table.end(500);
        })
    };
    let (ok, said) = go_on();
    assert!(ok, "{said}");
    assert!(began.elapsed().as_millis() >= 600);
    goes.join().unwrap();
    let argv = opened(&m.ran);
    assert!(argv.contains(&"AMAIL_NAME=work-1".to_string()), "{argv:?}");
    // (its number is another process's by then: that one is not waited for)
    m.rows.launched.lock().unwrap().clear();
    m.table.0.lock().unwrap().push(agent.clone());
    agent.start = 900.0;
    stays(&agent);
    m.table.0.lock().unwrap().retain(|p| p.start > 800.0);
    let (ok, said) = go_on();
    assert!(ok, "{said}");
}

/// T as a conversation's lines have it.
fn iso(t: f64) -> String {
    let secs = t.floor() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // (days since 1970-01-01 as a date: Howard Hinnant's `civil_from_days`)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// A command that Claude Code's process AGENT has running: the shell its Bash tool runs it in.
fn shell_of(agent: i64, pid: i64) -> P {
    let line = "source /x/.claude/shell-snapshots/snapshot-zsh-1.sh && eval 'npm run dev'";
    P {
        comm: "zsh".into(),
        args: ["/bin/zsh", "-c", line].map(String::from).to_vec(),
        ..proc(pid, agent, 200.0)
    }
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
        // (a server it left on, though it did not stir for a day; a sub-agent of it at work)
        json!({"stale": true, "jobs": [{"id": "b1"}]}),
        json!({"stale": true, "busy_back": true}),
    ] {
        let (m, _) = rested(nothing, over.clone(), week());
        assert!(m.keep.rest_pass(later()).unwrap().is_empty(), "{over}");
        assert!(m.ended.lock().unwrap().is_empty());
    }
    // (nor one that has begun something since the deck last looked)
    let (m, kid) = rested(nothing, json!({}), week());
    m.table.0.lock().unwrap().push(shell_of(500, 501));
    assert!(m.keep.rest_pass(later()).unwrap().is_empty());
    assert!(m.ended.lock().unwrap().is_empty());
    m.table.0.lock().unwrap().retain(|p| p.pid != 501);
    assert_eq!(m.keep.rest_pass(later()).unwrap(), [kid]);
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

// ---------- what a conversation names: files, and its own steps (docs/design/briefs/75) ----------

/// A file is given to the page only by leave of the very thing said that names it; what holds keys never is, what lies in a
/// folder macOS guards only after a press; and a step is read back whole from the agent's own file.
#[test]
fn a_conversation_shows_the_files_it_names_and_its_steps_and_no_other() {
    use sturnus_deck::web::{Answer, Asked, Came, Req};
    let w = world();
    let (proj, m) = (w.p("home/app"), made(&w, vec![], nothing));
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    };
    put(
        &format!("{proj}/out/chart.html"),
        b"<p>one</p><img src=\"pic.png\">",
    );
    put(&format!("{proj}/out/pic.png"), &png(8, 8, 60));
    put(&format!("{proj}/notes one.md"), "# 笔记\n".as_bytes());
    put(&format!("{proj}/deep/a/pic.png"), b"x");
    put(&format!("{proj}/data.bin"), &[0, 1, 2, 3]);
    put(&format!("{proj}/.env"), b"A=1");
    put(&w.p("home/else/pic.png"), b"y");
    put(&w.p("home/Documents/report.html"), b"<p>two</p>");
    put(
        &w.p("home/film.mp4"),
        &(0..=255u8).cycle().take(1000).collect::<Vec<u8>>(),
    );
    std::os::unix::fs::symlink(w.p("home/Documents"), format!("{proj}/docs")).unwrap();
    std::os::unix::fs::symlink(format!("{proj}/.env"), format!("{proj}/plain.txt")).unwrap();
    let mark = format!(
        "\u{e200}visualize\u{e202}{}\u{e201}",
        json!({"path": format!("{proj}/out/chart.html")})
    );
    let words = [
        format!("Here it is:\n{mark}"),
        format!(
            "See [notes](<notes%20one.md:1>), ![film]({}), [env]({proj}/.env), [plain](plain.txt), [all](out), [bin](data.bin).",
            w.p("home/film.mp4")
        ),
        format!(
            "It is in {} and docs/report.html.",
            w.p("home/Documents/report.html")
        ),
    ];
    let file = w.p("home/.claude/projects/-p/conv-n.jsonl");
    let at = |s: u32| format!("2026-11-19T10:00:{s:02}.500Z");
    let lines = [
        said_line("user", "draw it", &at(0)),
        json!({"type": "assistant", "timestamp": at(1), "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "t1", "name": "Write", "input": {"file_path": format!("{proj}/out/chart.html"), "content": "<p>one</p>"}}]}}).to_string(),
        json!({"type": "user", "timestamp": at(2), "toolUseResult": {"type": "create", "filePath": format!("{proj}/out/chart.html")}, "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "File created"}]}}).to_string(),
        said_line("assistant", &words[0], &at(3)),
        said_line("assistant", &words[1], &at(4)),
        said_line("assistant", &words[2], &at(5)),
    ];
    put(&file, (lines.join("\n") + "\n").as_bytes());
    m.book
        .learn(&[json!({"kind": "claude", "conv": "conv-n", "path": file, "folder": proj, "began": 1_700_000_000, "at": 1_700_000_400, "title": "Shown"})], None)
        .unwrap();
    let kid = m.book.all().unwrap()[0]["id"].as_str().unwrap().to_string();
    m.keep.kept_said(&kid, 200).unwrap();
    let ask = |what: &str, q: &str, head: &[(&str, &str)]| -> Answer {
        let req = Req::new(
            "GET",
            &format!("/api/{what}?kept={kid}&seg=1&{q}"),
            "127.0.0.1",
            head,
        );
        let a = Asked {
            req: &req,
            came: &Came {
                via: String::new(),
                https: false,
            },
            body: &Value::Null,
        };
        if what == "step" {
            m.keep.step(&a).unwrap()
        } else {
            m.keep.shown(&a).unwrap()
        }
    };
    let head = |a: &Answer, k: &str| {
        a.headers
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let pct = |s: &str| s.bytes().map(|b| format!("%{b:02X}")).collect::<String>();
    // the number each has in the record
    let (rows, _, _) = m.keep.history_page(&kid, None).unwrap();
    let n_of = |text: &str| {
        rows.iter()
            .find(|r| r["text"].as_str().unwrap().starts_with(text))
            .unwrap()["n"]
            .as_i64()
            .unwrap()
    };
    let (wrote, chart, more, docs) = (n_of("Write("), n_of("Here"), n_of("See"), n_of("It is"));
    let shown = |n: i64, path: &str, rest: &str| {
        ask("shown", &format!("n={n}&path={}{rest}", pct(path)), &[])
    };
    let why = |a: Answer| -> (u16, String) {
        let v: Value = serde_json::from_slice(&a.body).unwrap_or_default();
        (a.status, v["why"].as_str().unwrap_or("").to_string())
    };

    // the page its mark names: words, never a page of the deck's own
    let page = format!("{proj}/out/chart.html");
    let a = shown(chart, &page, "");
    assert_eq!(
        (a.status, a.body.as_slice()),
        (200, b"<p>one</p><img src=\"pic.png\">".as_slice())
    );
    assert_eq!(
        (
            head(&a, "Content-Type"),
            head(&a, "Content-Security-Policy"),
            head(&a, "X-Content-Type-Options")
        ),
        (
            "text/plain; charset=utf-8".into(),
            "default-src 'none'; style-src 'unsafe-inline'; sandbox".into(),
            "nosniff".into()
        )
    );
    // the same by the step that wrote it; not by a message that does not speak of it
    assert_eq!(shown(wrote, &page, "").status, 200);
    assert_eq!(why(shown(more, &page, "")), (404, "unnamed".into()));
    assert_eq!(
        why(ask("shown", &format!("n=999&path={}", pct(&page)), &[])),
        (404, "unnamed".into())
    );
    // a picture beside the page, by leave of the page; not one of another folder, nor one the page is not in
    let beside = format!("&beside={}", pct(&page));
    assert_eq!(
        head(
            &shown(chart, &format!("{proj}/out/pic.png"), &beside),
            "Content-Type"
        ),
        "image/png"
    );
    assert_eq!(
        shown(chart, &format!("{proj}/deep/a/pic.png"), &beside).status,
        200,
        "of the folder the session works in"
    );
    assert_eq!(
        why(shown(chart, &w.p("home/else/pic.png"), &beside)),
        (404, "unnamed".into())
    );
    assert_eq!(
        why(shown(more, &format!("{proj}/out/pic.png"), &beside)),
        (404, "unnamed".into())
    );
    // a name from the folder it works in, written as an address writes it; bytes that are no words are for saving
    let a = shown(more, "notes%20one.md", "");
    assert_eq!(
        (a.status, String::from_utf8_lossy(&a.body).as_ref()),
        (200, "# 笔记\n")
    );
    let a = shown(more, "data.bin", "");
    assert_eq!(
        (
            head(&a, "Content-Type").as_str(),
            head(&a, "Content-Disposition").starts_with("attachment;")
        ),
        ("application/octet-stream", true)
    );
    assert_eq!(why(shown(more, "out", "")), (404, "folder".into()));
    // a film by its parts, as a browser asks
    let film = w.p("home/film.mp4");
    let part = |r: &str| {
        ask(
            "shown",
            &format!("n={more}&path={}", pct(&film)),
            &[("Range", r)],
        )
    };
    let a = part("bytes=10-19");
    assert_eq!(
        (
            a.status,
            a.body.len(),
            a.body[0],
            head(&a, "Content-Range").as_str(),
            head(&a, "Content-Type").as_str()
        ),
        (206, 10, 10, "bytes 10-19/1000", "video/mp4")
    );
    assert_eq!(
        (part("bytes=1000-").status, part("bytes=990-").body.len()),
        (416, 10)
    );
    let whole = shown(more, &film, "");
    assert_eq!(
        head(&whole, "Content-Security-Policy"),
        "default-src 'none'; media-src 'self'; style-src 'unsafe-inline'",
        "opened by itself it is asked for again by the browser's player"
    );
    let mark = head(&whole, "ETag");
    let same = ask(
        "shown",
        &format!("n={more}&path={}", pct(&film)),
        &[("If-None-Match", &mark)],
    );
    assert_eq!((same.status, same.body.len()), (304, 0));
    // what holds keys is not given, by its name or by a link that leads to it
    for p in [format!("{proj}/.env"), "plain.txt".into()] {
        assert_eq!(why(shown(more, &p, "&ok=1")), (403, "keys".into()), "{p}");
    }
    // one in a folder macOS guards waits for the person, whichever way it is reached
    for p in [w.p("home/Documents/report.html"), "docs/report.html".into()] {
        let first = shown(docs, &p, "");
        if cfg!(target_os = "macos") {
            assert_eq!(why(first), (409, "guarded".into()), "{p}");
        } else {
            assert_eq!(first.status, 200, "{p}");
        }
        assert_eq!(shown(docs, &p, "&ok=1").body, b"<p>two</p>", "{p}");
    }
    // gone is said to be gone
    std::fs::remove_file(&page).unwrap();
    assert_eq!(why(shown(chart, &page, "")), (404, "gone".into()));

    // the step, whole
    let s: Value = serde_json::from_slice(&ask("step", &format!("n={wrote}"), &[]).body).unwrap();
    assert_eq!(
        json!([
            s["ok"],
            s["name"],
            s["given"]["content"],
            s["text"],
            s["bad"],
            s["more"]["type"],
            s["cut"]
        ]),
        json!([
            true,
            "Write",
            "<p>one</p>",
            "File created",
            false,
            "create",
            false
        ])
    );
    let none = ask("step", &format!("n={chart}"), &[]);
    assert_eq!(none.status, 404, "words are no step");
}

/// Two conversations with everything in them there is a kind for, a session of Claude Code's and one of Codex's, drawn by
/// the page from what the deck answers: whatever the page asks for (the steps it opens, the files the words name, the
/// parts of a page beside it) goes to the deck's own routes, until it asks for nothing more. Every name, word and output
/// holds markup, and none of it is read as markup (tests/show_page.js says what is to be seen).
#[test]
fn the_page_draws_a_conversation_from_what_the_deck_answers() {
    use sturnus_deck::web::{Asked, Came, Req};
    const MARK: &str = "\"><xss onx=\"1\">&";
    let Some(node) = page::node() else { return };
    let w = world();
    let (proj, m) = (w.p("home/app"), made(&w, vec![], nothing));
    let put = |p: &str, b: &[u8]| {
        std::fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    };
    put(
        &format!("{proj}/out/chart.html"),
        format!(
            "<title>Costs {MARK}</title><style>p{{background:url(img/ground.png)}}</style><p>one</p><img src=\"img/ground.png\"><script src=\"../lib/draw.js\"></script><a href=\"https://written.example/a\">a</a>"
        )
        .as_bytes(),
    );
    put(&format!("{proj}/out/img/ground.png"), &png(8, 8, 60));
    put(&format!("{proj}/lib/draw.js"), b"window.drawn = 1");
    put(&format!("{proj}/out/pic.png"), &png(8, 8, 60));
    put(&format!("{proj}/notes.md"), "# 笔记\n".as_bytes());
    // (in a folder macOS itself guards: read once the person says so)
    put(&w.p("home/Documents/plan.csv"), b"day,birds\nMon,3\n");
    let clock = std::cell::Cell::new(0);
    let at = || {
        clock.set(clock.get() + 1);
        format!(
            "2026-11-19T10:{:02}:{:02}.500Z",
            clock.get() / 60,
            clock.get() % 60
        )
    };
    let lines_of = |all: &[Value]| {
        all.iter()
            .map(|v| v.to_string() + "\n")
            .collect::<String>()
            .into_bytes()
    };

    // ---- Claude Code's
    let nth = std::cell::Cell::new(0);
    let step = |name: &str, given: Value, text: &str, more: Value, bad: bool| {
        nth.set(nth.get() + 1);
        let id = format!("t{}", nth.get());
        [
            json!({"type": "assistant", "timestamp": at(), "message": {"role": "assistant", "content": [{"type": "tool_use", "id": id, "name": name, "input": given}]}}),
            json!({"type": "user", "timestamp": at(), "toolUseResult": more, "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": text, "is_error": bad}]}}),
        ]
    };
    let says = |who: &str, text: String| {
        serde_json::from_str::<Value>(&said_line(who, &text, &at())).unwrap()
    };
    let mut lines = vec![
        says("user", format!("draw it {MARK}")),
        says(
            "assistant",
            format!(
                "See [notes {MARK}](notes.md:2).\n\n![a {MARK}](out/pic.png)\n\n```python\nprint(\"{MARK}\")\n```\n\n```csv\nname,count\nheron {MARK},12\nowl,3\n```\n\n```diff\n@@ -1 +1 @@\n-old {MARK}\n+new\n```\n\n```unheard-of\nas it is {MARK}\n```\n\n```svg\n<svg viewBox=\"0 0 40 20\"><text>{MARK}</text></svg>\n```"
            ),
        ),
    ];
    let shell = format!("\u{1b}[31mFAILED\u{1b}[0m {MARK}\nsecond line");
    lines.extend(step("Bash", json!({"command": format!("ls {MARK}"), "description": format!("List {MARK}")}), &shell,
        json!({"stdout": shell, "stderr": "", "interrupted": false, "bashEditDiff": {"files": [{"filePath": format!("{proj}/{MARK}.md"), "created": true, "hunks": [{"oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 1, "lines": [format!("+made {MARK}")]}]}]}}), false));
    lines.extend(step(
        "Bash",
        json!({"command": "false"}),
        &format!("Exit code 3\nno such thing {MARK}"),
        json!(format!("Error: Exit code 3 {MARK}")),
        true,
    ));
    lines.extend(step("Edit", json!({"file_path": format!("{proj}/notes.md"), "old_string": "a", "new_string": MARK}), "updated",
        json!({"filePath": format!("{proj}/notes.md"), "structuredPatch": [{"oldStart": 3, "oldLines": 2, "newStart": 3, "newLines": 3, "lines": [" same", "-was", format!("+now {MARK}"), "+and more"]}]}), false));
    lines.extend(step(
        "Write",
        json!({"file_path": format!("{proj}/new.py"), "content": format!("x = '{MARK}'\n")}),
        "created",
        json!({"type": "create"}),
        false,
    ));
    lines.extend(step("Read", json!({"file_path": format!("{proj}/notes.md"), "offset": 4, "limit": 2}), "4\tfour\n5\tfive",
        json!({"type": "text", "file": {"filePath": format!("{proj}/notes.md"), "content": format!("four {MARK}\nfive"), "numLines": 2, "startLine": 4, "totalLines": 90}}), false));
    lines.extend(step("WebSearch", json!({"query": format!("herons {MARK}")}), "Links: …",
        json!({"query": "herons", "results": [{"tool_use_id": "x", "content": [{"title": format!("Heron {MARK}"), "url": "https://found.example/heron"}, {"title": "No address", "url": format!("javascript:{MARK}")}]}]}), false));
    lines.extend(step("TodoWrite", json!({"todos": [{"content": format!("tidy {MARK}"), "status": "completed"}, {"content": "draw", "status": "in_progress"}, {"content": "write", "status": "pending"}]}), "ok", json!({}), false));
    lines.extend(step("AskUserQuestion", json!({"questions": [{"question": format!("By day {MARK}?"), "options": [{"label": format!("Day {MARK}")}, {"label": "Week"}]}]}), "answered",
        json!({"answers": {format!("By day {MARK}?"): format!("Day {MARK}")}}), false));
    lines.extend(step(
        "mcp__notes__lookup",
        json!({"term": MARK, "limit": 3, "filters": {"tags": [MARK]}}),
        &json!({"hits": [MARK]}).to_string(),
        Value::Null,
        false,
    ));
    lines.extend(step("mcp__easel__chart", json!({"title": format!("Seen {MARK}"), "data": [{"day": "2026-11-01", "herons": 3, "owls": 1}, {"day": "2026-11-02", "herons": 5, "owls": 2}], "unit": MARK}), "drawn", Value::Null, false));
    lines.extend(step(
        "mcp__visualize__show_widget",
        json!({"title": "bird_flow", "loading_messages": [], "widget_code": "<p>in its frame</p>"}),
        "rendered",
        Value::Null,
        false,
    ));
    lines.extend(step(
        "Artifact",
        json!({"file_path": format!("{proj}/out/chart.html"), "title": format!("Page {MARK}")}),
        "published",
        json!({"url": "https://claude.ai/artifacts/made-up"}),
        false,
    ));
    lines.push(says(
        "assistant",
        format!("All of it is there {MARK}, and [the plan](~/Documents/plan.csv)."),
    ));
    let claude = w.p("home/.claude/projects/-p/conv-t.jsonl");
    put(&claude, &lines_of(&lines));

    // ---- Codex's
    let item = |p: Value| json!({"timestamp": at(), "type": "response_item", "payload": p});
    let said = |role: &str, text: String| {
        item(
            json!({"type": "message", "role": role, "content": [{"type": if role == "user" { "input_text" } else { "output_text" }, "text": text}]}),
        )
    };
    let did = |x: Value| json!({"timestamp": at(), "type": "event_msg", "payload": {"type": "item_completed", "item": x}});
    let changed = format!("{proj}/src/{MARK}.rs");
    let codex_lines = [
        json!({"timestamp": at(), "type": "session_meta", "payload": {"id": "conv-x", "cwd": proj}}),
        said("user", format!("compare them {MARK}")),
        item(
            json!({"type": "custom_tool_call", "name": "exec", "input": format!("await tools.exec_command({{cmd: \"{MARK}\"}});"), "call_id": "c1"}),
        ),
        did(
            json!({"type": "CommandExecution", "command": ["bash", "-lc", format!("cargo test {MARK}")], "aggregated_output": format!("1 failed {MARK}"), "exit_code": 101, "duration": {"secs": 4, "nanos": 0}}),
        ),
        did(
            json!({"type": "FileChange", "changes": {changed: {"type": "update", "unified_diff": format!("@@ -1 +1 @@\n-old\n+new {MARK}\n"), "move_path": null}, format!("{proj}/made.md"): {"type": "add", "content": format!("made {MARK}\n")}}}),
        ),
        did(
            json!({"type": "Extension", "kind": "web_search", "query": MARK, "results": [{"domain": MARK, "title": MARK, "url": "https://found.example/b", "snippet": MARK}]}),
        ),
        did(
            json!({"type": "McpToolCall", "server": "notes", "tool": MARK, "arguments": {"term": MARK}, "result": {"content": [{"type": "text", "text": format!("found {MARK}")}]}}),
        ),
        did(json!({"type": "ImageView", "path": format!("{proj}/out/pic.png")})),
        did(json!({"type": "SubAgentActivity", "kind": MARK, "model": "a-model"})),
        item(
            json!({"type": "custom_tool_call_output", "call_id": "c1", "output": [{"type": "input_text", "text": "Script completed"}]}),
        ),
        item(
            json!({"type": "function_call", "name": "update_plan", "arguments": json!({"explanation": MARK, "plan": [{"step": format!("test {MARK}"), "status": "completed"}, {"step": "draw", "status": "in_progress"}]}).to_string(), "call_id": "c2"}),
        ),
        item(json!({"type": "function_call_output", "call_id": "c2", "output": "Plan updated"})),
        said(
            "assistant",
            format!(
                "Here it is {MARK}:\n\n\u{e200}visualize\u{e202}{}\u{e201}\n\n::code-comment{{title=\"[P1] The edge {}\" body=\"Twice **over** {}\" file=\"{proj}/src/lib.rs\" start=4 end=6 priority=1}}\n\n::git-commit{{cwd=\"{proj}\"}}\n\n::git-create-pr{{branch=\"limits\" url=\"https://written.example/pull/1\" isDraft=true}}\n\n::created-thread{{threadId=\"conv-t\"}}\n\n::browser-complete{{url=\"https://written.example/b\" title=\"The page\"}}\n\nAs in :codex-file-citation[the file]{{path=\"{proj}/notes.md\" purpose=\"why\"}}.\n\n:codex-followup[Go on]{{prompt=\"Make it smooth {}\"}}",
                json!({"path": format!("{proj}/out/chart.html"), "title": format!("Costs {MARK}")}),
                MARK.replace('"', ""),
                MARK.replace('"', ""),
                MARK.replace('"', "")
            ),
        ),
    ];
    let codex = w.p("home/.codex/sessions/2026/11/19/rollout-2026-11-19T10-00-00-conv-x.jsonl");
    put(&codex, &lines_of(&codex_lines));

    m.book
        .learn(
            &[
                json!({"kind": "claude", "conv": "conv-t", "path": claude, "folder": proj, "began": 1_700_000_000, "at": 1_700_000_400, "title": format!("Shown {MARK}")}),
                json!({"kind": "codex", "conv": "conv-x", "path": codex, "folder": proj, "began": 1_700_000_000, "at": 1_700_000_300, "title": "Compared"}),
            ],
            None,
        )
        .unwrap();
    for (kind, conv, phone) in [
        ("claude", "conv-t", false),
        ("codex", "conv-x", false),
        ("claude", "conv-t", true),
    ] {
        let all = m.book.all().unwrap();
        let k = all.iter().find(|k| k["kind"] == kind).unwrap();
        let kid = k["id"].as_str().unwrap().to_string();
        let row = json!({"id": kid, "kind": kind, "title": format!("Shown {MARK}"), "folder": proj, "show": "app", "conv": conv, "convs": [conv], "state": "stopped", "live": null, "at": 1_700_000_400});
        m.keep.kept_said(&kid, 200).unwrap();
        let mut answers = serde_json::Map::new();
        for pass in 0.. {
            assert!(pass < 12, "it goes on asking: {:?}", answers.keys());
            let done = page::run(
                &node,
                "show_page.js",
                json!({"scene": "talk", "check": kind, "phone": phone, "kept": row, "answers": answers, "proj": proj}),
            );
            let Some(asks) = done["asks"].as_array() else {
                assert_eq!(done, "ok");
                // (and it stands still while its parts are drawn: the one of the two that has many)
                if kind == "claude" {
                    let input =
                        json!({"scene": "stays", "phone": phone, "kept": row, "answers": answers});
                    assert_eq!(page::run(&node, "show_page.js", input), "ok");
                }
                break;
            };
            for ask in asks {
                let (url, range) = (ask[0].as_str().unwrap(), ask[1].as_str().unwrap());
                let head = [("Range", range)];
                let req = Req::new(
                    "GET",
                    url,
                    "127.0.0.1",
                    if range.is_empty() { &[] } else { &head },
                );
                let a = Asked {
                    req: &req,
                    came: &Came {
                        via: String::new(),
                        https: false,
                    },
                    body: &Value::Null,
                };
                let r = match url.split('?').next().unwrap() {
                    "/api/transcript" => {
                        let v = m.keep.transcript(&a).unwrap();
                        sturnus_deck::web::Answer::json(&req, &v, 200)
                    }
                    "/api/step" => m.keep.step(&a).unwrap(),
                    "/api/shown" => m.keep.shown(&a).unwrap(),
                    other => panic!("{other}"),
                };
                let key = if range.is_empty() {
                    url.to_string()
                } else {
                    format!("{url} {range}")
                };
                answers.insert(key, json!({"status": r.status, "headers": r.headers.iter().cloned().collect::<HashMap<_, _>>(), "body": b64(&r.body)}));
            }
        }
    }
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

        // what a conversation names, and its steps: each has its route
        for path in ["shown", "step"] {
            let (code, v) = get(&format!("/api/{path}?kept={kid}&seg=1&n=1&path=/etc/hosts"));
            assert_eq!(
                (code, &v["ok"], v["msg"].is_string()),
                (404, &json!(false), true),
                "{path}"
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
    // (that its first words went with the start is this program's own: `sessions::collect`, `lasting`)
    for (_, l) in m.rows.launched.lock().unwrap().iter_mut() {
        assert!(l.shift_remove("given").is_none_or(|g| g == json!(true)));
    }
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
        new(json!({"kind": "codex", "group": "work", "mux": "tmux", "cwd": lib})),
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
            "你来接着做另一条会话在做的事。那条会话由 Claude Code 在做，它已经停了；你是为接着做它新开的一条会话。下面是交接说明；要细节时读完整记录："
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

    // (started with the note: a session of its own in the other's workspace, called as the other is for now, on the
    // other's project from the start, tied to it, its first words written down as Sturnus's. The other was opened in
    // the folder that holds the repositories: this one starts in the project's own)
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "codex", "after": a, "prompt": note, "group": "tmux:work"})),
    ));
    assert!(ok, "{r}");
    let new = r["kept"].as_str().unwrap().to_string();
    assert_ne!(new, a);
    let asked = opened(&m.ran);
    let at_c = asked.iter().position(|x| x == "-c").unwrap();
    assert_eq!(asked[at_c + 1], app);
    assert!(asked.contains(&format!("STURNUS_SESSION={new}")));
    assert_eq!(asked.last().unwrap(), &note);
    let k = m.book.get(&new).unwrap().unwrap();
    assert_eq!(
        (&k["folder"], &k["space"], &k["title"], &k["kind"]),
        (
            &json!(app),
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

    // (a project there is none of: said, and nothing opened)
    let ran = m.ran.lock().unwrap().len();
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(
            json!({"kind": "claude", "cwd": ws, "matter": "m-none", "group": "tmux:work", "name": "n3"}),
        ),
    ));
    assert_eq!((ok, &r), (false, &json!("没有这个项目")));
    assert_eq!(m.ran.lock().unwrap().len(), ran);

    // (what the form says it will run on is what is set for the project it is for, whatever its folder)
    for (project, model) in [(&app, "sonnet"), (&lib, "opus")] {
        let set = json!({"do": "set", "kind": "claude", "project": mid(project), "model": model});
        assert!(answer(m.keep.act("agents", &obj(set))).0);
    }
    let model = |of: &str| m.keep.given_new("claude", &lib, of, "")["model"].clone();
    assert_eq!(
        [model(""), model(&mid(&app))],
        [json!("opus"), json!("sonnet")]
    );
}

/// The folder of a session that goes on from another, when none is given: that of the project the other works on by
/// what it said last, though the list was made before that.
#[test]
fn one_that_goes_on_from_another_starts_where_its_work_is_now() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, _, record) = garden(&w, &m);
    let a = stopped(&w, &m, &ws, "conv-a", "Fix the list", "fixer");
    told(
        &m,
        &a,
        100.0,
        "fix the list",
        &format!("Read({app}/list.py)"),
    );
    record.index(false, None, true, true).unwrap();
    m.keep.kept_refresh().unwrap();
    let of = |kid: &str| record.of_sessions().unwrap()[kid]["title"].clone();
    assert_eq!(of(&a), json!("app"));
    // (the note says which project it is about: the form that asks for it stands at one)
    let about = || {
        let ask = json!({"id": a, "kind": "codex", "beside": true, "text": ""});
        let (ok, h) = answer(m.keep.act("handover", &obj(ask)));
        assert!(ok, "{h}");
        h["project"].clone()
    };
    let mid = |r: &str| json!(sturnus_matters::Matters::mid("repo", r));
    assert_eq!(about(), mid(&app));
    told(
        &m,
        &a,
        200.0,
        "now the library",
        &format!("Edit({lib}/util.py)"),
    );
    let (ok, r) = answer(m.keep.act(
        "new",
        &obj(json!({"kind": "codex", "after": a, "group": "tmux:work", "prompt": "go on"})),
    ));
    assert!(ok, "{r}");
    assert_eq!(of(r["kept"].as_str().unwrap()), json!("lib"));
    let argv = opened(&m.ran);
    assert_eq!(argv[argv.iter().position(|x| x == "-c").unwrap() + 1], lib);
    assert_eq!(about(), mid(&lib));
}

/// What the ten-minute pass takes out for having nothing said in it comes back when it is found to hold words: its folder
/// could not be read just then. One that went on after another conversation is not taken out at all, and the offer after a
/// restart leaves such a window where it is.
#[test]
fn a_session_taken_out_as_empty_by_mistake_is_listed_again() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let d = w.folder("home/work");
    let files = w.p("home/.claude/projects/-p");
    let [away, two] = ["away", "two"].map(|n| stopped(&w, &m, &d, n, "", n));
    let words = json!({"type": "user", "entrypoint": "cli", "cwd": d, "sessionId": "away", "timestamp": "2026-11-28T10:00:00.000Z", "message": {"role": "user", "content": "mend the lamp"}});
    let file = format!("{files}/away.jsonl");
    std::fs::write(&file, format!("{words}\n")).unwrap();
    // (written an hour ago: one of the last ten minutes is taken to be running, and left to its window)
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    sql(
        &m.book,
        &format!(
            "INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES ('{two}', 2, 'claude', 'two-next', '{files}/two-next.jsonl', 122, 'clear')"
        ),
    );
    let there = |kid: &str| m.book.get(kid).unwrap().is_some();
    assert_eq!(m.keep.subs_out().unwrap(), 0);
    std::fs::rename(&files, w.p("elsewhere")).unwrap();
    assert_eq!(m.keep.subs_out().unwrap(), 1);
    assert_eq!((there(&away), there(&two)), (false, true));
    std::fs::rename(w.p("elsewhere"), &files).unwrap();
    m.keep.index_pass();
    let convs: Vec<Value> = m
        .book
        .all()
        .unwrap()
        .iter()
        .map(|k| k["seg"]["conv"].clone())
        .collect();
    assert!(convs.contains(&json!("away")), "{convs:?}");

    let empty = stopped(&w, &m, &d, "empty", "", "empty");
    std::fs::write(format!("{files}/empty.jsonl"), "{\"type\":\"mode\"}\n").unwrap();
    for kid in [&empty, &two] {
        open_terminal(&m.book, kid, "Terminal");
        m.book
            .close(kid, "restart", Some(sturnus_deck::util::boot_time() - 60.0))
            .unwrap();
    }
    m.keep.kept_view(&mut []).unwrap();
    let all: Vec<Obj> = [&empty, &two]
        .iter()
        .map(|k| m.keep.kept_row(k).unwrap())
        .collect();
    assert_eq!(all[0]["unsaid"], true);
    assert_eq!(m.keep.recover_view(&all), [two]);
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
            "你来接着做另一条会话在做的事。那条会话由 Claude Code 在做，它还开着，在 amail 上叫 {name}，有要问它的可以发消息；你是为接着做它新开的一条会话。"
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

/// What stands in `s` between the first `from` and the `to` after it.
fn cut_at<'a>(s: &'a str, from: &str, to: &str) -> &'a str {
    let i = s
        .find(from)
        .map(|i| i + from.len())
        .unwrap_or_else(|| panic!("no {from} in {s}"));
    &s[i..i + s[i..].find(to).unwrap()]
}

/// The words of a piece of the page, without its tags.
fn bare(html: &str) -> String {
    html.split('<')
        .map(|x| x.split_once('>').map_or(x, |(_, words)| words))
        .collect()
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
    let Some(node) = page::node() else { return };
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
    let t0 = sturnus_base::now() - 86_400.0; // (yesterday: at rest, and not for days)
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
        assert!(
            side.contains(&format!("href=\"#/new/{}\" data-kfrom=\"{d}\"", mid(&app))),
            "{side}"
        );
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
        assert!(
            top.contains(&format!("href=\"#/new/{}\" data-kfrom=\"{d}\"", mid(&app))),
            "{top}"
        );
        assert!(
            shut.contains("<span class=\"ks-ps\"><span class=\"n hot\"")
                && shut.contains(">1</span><span class=\"c\">5</span></span>"),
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
        // (sessions that did nothing for days: those of a project at work stand behind one line at its end, take no
        // place in the list and are brought out by a click; a project of none but such is its line alone, until it
        // is opened)
        let days = d_("side days");
        let (at_work, rest) = (
            [line.clone(), format!("in {w0}"), format!("in {d}")],
            [
                format!("row {s2}"),
                format!("row {s3}"),
                format!("row {s6}"),
                "line tools 2".to_string(),
            ],
        );
        assert_eq!(
            side_shown(&days),
            [&at_work[..], &rest[..]].concat(),
            "{lang}"
        );
        let older = |html: &str, words: &str| {
            assert_eq!(html.matches("data-kmold=").count(), 1, "{html}");
            assert!(html.contains(words), "{words}: {html}");
        };
        older(
            &days,
            if lang == "zh" {
                "更早的 3 条"
            } else {
                "3 older"
            },
        );
        assert!(!days.contains("data-kopen="), "{days}");
        let out = d_("side days brought out");
        let olds = [&s1, &s4, &p].map(|k| format!("in {k}"));
        assert_eq!(
            side_shown(&out),
            [
                &at_work[..],
                &olds[..],
                &rest[..],
                &[format!("in {t1}"), format!("in {t2}")]
            ]
            .concat(),
            "{lang}"
        );
        older(
            &out,
            if lang == "zh" {
                "收起更早的"
            } else {
                "Fold the older ones"
            },
        );
        // (the one in front of the person stays in sight; and an opening made while a project rested is forgotten
        // once it is at work: its older ones are behind the line as ever)
        let here = d_("side days at s4");
        assert_eq!(
            side_shown(&here),
            [&at_work[..], &[format!("in {s4}")], &rest[..]].concat(),
            "{lang}"
        );
        older(
            &here,
            if lang == "zh" {
                "更早的 2 条"
            } else {
                "2 older"
            },
        );
        assert_eq!(
            side_shown(&d_("side days opened before")),
            side_shown(&days)
        );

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

        // (the workspace's page: a line a project, the latest first, with the marks of its sessions; those on none in
        // one line after them, however lately one of them moved)
        let page = d_("space page");
        let lines = |html: &str| -> Vec<String> {
            let parts = html.split("<section class=\"pl-r").skip(1);
            parts
                .map(|x| {
                    let name = bare(cut_at(x, "<b>", "</b>"));
                    let marks = cut_at(x, "<div class=\"pl-fs\">", "</div>")
                        .matches("<a class=\"pl-f")
                        .count();
                    format!("{name} {marks}")
                })
                .collect()
        };
        let none = if lang == "zh" {
            "没归到项目的会话 1"
        } else {
            "Sessions on no project 1"
        };
        let by_time = [
            format!("{MT_TEXT} 5"),
            "lib 1".into(),
            "web 1".into(),
            "tools 2".into(),
            none.to_string(),
        ];
        assert_eq!(lines(&page), by_time, "{page}");
        assert!(!page.contains("class=\"pl-s"), "{page}");
        // (its name leads to its page, and the + to a session that goes on from the latest of it)
        for (on, from) in [(&app, &d), (&lib, &s2), (&web, &s6), (&tools, &t1)] {
            let id = mid(on);
            assert!(
                page.contains(&format!("<a href=\"#/m/{id}\"><b>")),
                "{page}"
            );
            assert!(
                page.contains(&format!("href=\"#/new/{id}\" data-kfrom=\"{from}\"")),
                "{page}"
            );
        }
        // (brought out: its sessions under it, in the order of the list beside the page)
        let out = d_("space page open");
        assert_eq!(lines(&out), by_time, "{out}");
        let under: Vec<&str> = out
            .split("<a class=\"pl-s")
            .skip(1)
            .map(|x| cut_at(x, "href=\"#/k/", "\""))
            .collect();
        assert_eq!(under, [&w0, &d, &s1, &s4, &p, &s3], "{out}");
        assert!(out.contains(&format!("<b>{ST_TEXT}</b>")), "{out}");
        // (and the head: the workspace's name, how many projects and sessions, how many wait for the person; the way to
        // the other workspaces from it)
        let (head, others) = (
            page.split("<div class=\"pl-w\">").next().unwrap(),
            d_("space page others"),
        );
        for words in if lang == "zh" {
            ["4 个项目", "10 条会话", "1 条等你回答"]
        } else {
            ["4 projects", "10 sessions", "1 waiting for you"]
        } {
            assert!(head.contains(words), "{head}");
        }
        assert!(
            !head.contains("kw-menu") && others.contains(&format!("href=\"#/w/{space}\"")),
            "{others}"
        );

        // (a project's pages, one step away wherever it is named: under its line in the sidebar when brought out there,
        // and over the list of the others in a session's head, for a session alone on its project too)
        let ways = |id: &str, all: bool| -> Vec<String> {
            let mut to: Vec<String> = ["sessions", "tasks", "files", "said", "pack"]
                .iter()
                .map(|x| format!("#/m/{id}/{x}"))
                .collect();
            if all {
                to.extend(
                    ["pack/life/~issues", "talk", "material", "product", "team"]
                        .map(|x| format!("#/m/{id}/{x}")),
                );
                to.extend([format!("#/sync/{id}"), format!("#/rules/p/{id}")]);
            }
            to
        };
        let hrefs = |html: &str| -> Vec<String> {
            html.split("href=\"")
                .skip(1)
                .map(|x| x[..x.find('"').unwrap()].to_string())
                .collect()
        };
        let brought = d_("side space app pages");
        assert_eq!(
            brought.matches("<nav class=\"ks-go\"").count(),
            1,
            "{brought}"
        );
        let nav = cut_at(&brought, "<nav class=\"ks-go\"", "</nav>");
        let id = mid(&app);
        assert_eq!(
            hrefs(nav),
            [vec![format!("#/new/{id}")], ways(&id, true)].concat(),
            "{nav}"
        );
        assert!(!side.contains("ks-go"), "{side}");
        for (what, on) in [("head project s4", &app), ("head project s2", &lib)] {
            let html = d_(what);
            assert_eq!(
                hrefs(cut_at(&html, "<div class=\"kw-ways\">", "</div>")),
                ways(&mid(on), false),
                "{html}"
            );
        }

        // (the page of every session: one list, with no project's line and no row set in under one; each row says
        // its project before its folder where the two differ. By 0.53.0 only the first row of the list did: the
        // others were drawn as rows under a project's line)
        let all = d_("all page");
        assert_eq!(all.matches("class=\"wk-ph\"").count(), 0, "{all}");
        assert_eq!(all.matches("<div class=\"wk-row in\">").count(), 0, "{all}");
        assert_eq!(all.matches("<div class=\"wk-row\">").count(), 10, "{all}");
        assert_eq!(
            all.matches(&format!(" · {MT_TEXT} · <span class=\"mono\">"))
                .count(),
            5,
            "{all}"
        );
        assert_eq!(
            all.matches(" · tools · <span class=\"mono\">garden</span>")
                .count(),
            1,
            "{all}"
        );
        assert!(
            all.contains(" · lib · <span class=\"mono\">garden</span>"),
            "{all}"
        );
        assert!(!all.contains("web · "), "{all}");

        // (the line of where a session is: its workspace, its project, or that it is on none, and its own name; each of
        // the first two leads there, and an archived one says where it was too)
        let way = |html: &str| -> Vec<(String, String)> {
            html.split("<span class=\"kw-p ")
                .skip(1)
                .map(|x| {
                    let part = &x[x.find('>').unwrap() + 1..x.find("<button").unwrap()];
                    let to = if part.contains("href=\"") {
                        cut_at(part, "href=\"", "\"")
                    } else {
                        ""
                    };
                    // (the letter on a workspace's tile is no part of its name)
                    (bare(part.split("</i>").last().unwrap()), to.to_string())
                })
                .collect()
        };
        let there = |on: Option<(&str, &str)>, name: &str| {
            let sp = ("garden".to_string(), format!("#/w/{space}"));
            let none = if lang == "zh" {
                "未归到项目"
            } else {
                "No project"
            };
            let pj = on.map_or((none.to_string(), String::new()), |(n, r)| {
                (n.to_string(), format!("#/m/{}", mid(r)))
            });
            vec![sp, pj, (name.to_string(), String::new())]
        };
        assert_eq!(way(&d_("head s1")), there(Some((MT_TEXT, &app)), ST_TEXT));
        assert_eq!(
            way(&d_("head s2"))[..2],
            there(Some(("lib", &lib)), "")[..2]
        );
        assert_eq!(way(&d_("head s3"))[..2], there(None, "")[..2]);
        assert_eq!(
            way(&d_("head x"))[..2],
            there(Some((MT_TEXT, &app)), "")[..2]
        );
        // (beside its project the others of the workspace, and those of this session's project beside it; from there
        // which one it belongs to is changed, but for one that is archived)
        let rows = |html: &str| hrefs(cut_at(html, "id=\"kwL\">", "</div>"));
        let projects = [&app, &lib, &web, &tools].map(|r| format!("#/m/{}", mid(r)));
        let sessions =
            |of: &[&String]| -> Vec<String> { of.iter().map(|k| format!("#/k/{k}")).collect() };
        for name in ["s1", "s2", "s3"] {
            let html = d_(&format!("head project {name}"));
            assert_eq!(rows(&html), projects, "{html}");
            assert_eq!(html.matches("data-kplace>").count(), 1, "{html}");
        }
        assert_eq!(
            rows(&d_("head session s1")),
            sessions(&[&w0, &d, &s1, &s4, &p])
        );
        assert_eq!(rows(&d_("head session s2")), sessions(&[&s2]));
        assert_eq!(rows(&d_("head session s3")), sessions(&[&s3]));
        assert_eq!(
            rows(&d_("head session x")),
            sessions(&[&w0, &d, &s1, &s4, &p])
        );
        assert_eq!(rows(&d_("head space s1")), [format!("#/w/{space}")]);
        assert!(!d_("head project x").contains("data-kplace"));
        assert!(!d_("head s1").contains("kw-menu"));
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

// ---------- what agents are given for new work, and sessions brought over (brief 61) ----------

/// What the form for a new session says it will run on is what it is started with, wherever that comes from: set for
/// everything, for its project, for one made one with it; written in the start command; the agent's own.
#[test]
fn the_form_says_what_a_session_begun_there_is_given() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, space, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    let of_app = format!("p:{}", mid(&app));
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    std::fs::create_dir_all(w.p("home/.claude")).unwrap();
    std::fs::write(w.p("home/.claude/settings.json"), "{\"model\": \"haiku\"}").unwrap();
    let agents = |b: Value| {
        let (ok, r) = answer(m.keep.act("agents", &obj(b)));
        assert!(ok, "{r}");
        r
    };
    let set = |project: &str, model: &str, effort: &str| {
        agents(
            json!({"do": "set", "kind": "claude", "project": project, "model": model, "effort": effort}),
        );
    };
    // (what the form says, and the words a session started from it has)
    let check = |cwd: &str, says: Value, words: &str| {
        let said = m.keep.given_new("claude", cwd, "", "");
        let of = |k: &str| json!([said[k], said["by"][k]]);
        assert_eq!(
            json!([of("model"), of("effort"), said["of"]]),
            says,
            "{cwd}"
        );
        let new = json!({"kind": "claude", "cwd": cwd, "group": "tmux:work", "prompt": "go"});
        let (ok, r) = answer(m.keep.new_session(&obj(new)));
        assert!(ok, "{r}");
        assert_eq!(runs(&m).join(" "), words, "{cwd}");
    };
    let start = |words: &[&str]| {
        m.cfg
            .set(obj(json!({"launch": {"claude": words}})))
            .unwrap()
    };
    check(&app, json!([["haiku", "own"], ["", ""], ""]), "claude go");
    start(&["claude", "--model", "sonnet", "--effort=low"]);
    check(
        &app,
        json!([["sonnet", "launch"], ["low", "launch"], ""]),
        "claude --model sonnet --effort=low go",
    );
    set(&mid(&app), "", "max");
    check(
        &app,
        json!([["sonnet", "launch"], ["max", "set"], of_app]),
        "claude --model sonnet --effort max go",
    );
    start(&["claude"]);
    set("", "fable", "high");
    check(
        "~/garden/app",
        json!([["fable", "set"], ["max", "set"], of_app]),
        "claude --model fable --effort max go",
    );
    check(
        &lib,
        json!([["fable", "set"], ["high", "set"], ""]),
        "claude --model fable --effort high go",
    );
    // (the workspace's goes before everywhere's and after the project's; the form names it, or the folder does)
    let of_space = |model: &str| {
        agents(json!({"do": "set", "kind": "claude", "space": space, "model": model}));
        m.keep.given_new("claude", "~", "", &space)["of"].clone()
    };
    assert_eq!(of_space("haiku"), json!(format!("w:{space}")));
    check(
        &lib,
        json!([["haiku", "set"], ["high", "set"], format!("w:{space}")]),
        "claude --model haiku --effort high go",
    );
    check(
        &app,
        json!([["haiku", "set"], ["max", "set"], of_app]),
        "claude --model haiku --effort max go",
    );
    assert_eq!(of_space(""), json!(""));
    // (one made one with another: what was set for either holds in the folders of both, and the page shows it as the
    // one's; set anew for that one it is said once)
    set(&mid(&lib), "opus", "");
    agents(json!({"do": "words", "project": mid(&lib), "text": "Of the library"}));
    let made_one = |id: &str, into: &str| {
        assert!(record.set(id, None, None, Some(into), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    made_one(&mid(&lib), &mid(&app));
    let both = "claude --model opus --effort max go";
    check(&app, json!([["opus", "set"], ["max", "set"], of_app]), both);
    check(&lib, json!([["opus", "set"], ["max", "set"], of_app]), both);
    let shown = || m.keep.agents_page()["prefs"]["projects"].clone();
    let claude = json!({"model": "opus", "effort": "max"});
    assert_eq!(
        shown(),
        json!({mid(&app): {"claude": claude, "words": "Of the library"}})
    );
    set(&mid(&app), "", "max");
    agents(json!({"do": "words", "project": mid(&app), "text": ""}));
    assert_eq!(
        shown(),
        json!({mid(&app): {"claude": {"model": "", "effort": "max"}}})
    );
    check(
        &lib,
        json!([["fable", "set"], ["max", "set"], of_app]),
        "claude --model fable --effort max go",
    );
    let told = |place: &str| {
        sturnus_deck::prefs::Near::by_places(&Config::load().all(), "", "", &[place])
            .words()
            .project
    };
    assert_eq!((told(&lib), told(&app)), Default::default());
    // (words written for the one are its own: parted, the other has its own again, which stood under them)
    agents(json!({"do": "words", "project": mid(&app), "text": "Of both"}));
    assert_eq!(
        (told(&lib), told(&app)),
        ("Of both".into(), "Of both".into())
    );
    made_one(&mid(&lib), "");
    assert_eq!(
        (told(&lib), told(&app)),
        ("Of the library".into(), "Of both".into())
    );
    agents(json!({"do": "words", "project": mid(&app), "text": ""}));
    made_one(&mid(&lib), &mid(&app));
    assert_eq!(told(&app), "Of the library");
    agents(json!({"do": "words", "project": mid(&app), "text": ""}));
    assert_eq!((told(&lib), told(&app)), Default::default());
    made_one(&mid(&lib), "");
    assert_eq!(
        (told(&lib), told(&app)),
        ("Of the library".into(), String::new())
    );
}

/// What the page sends with a change of the line LINK, or to take it away, as `keep` shows it to that page now: the
/// project, the line's words, and whose it is.
fn as_drawn(m: &Made, id: &str, link: &str) -> Value {
    let v = m.keep.material(id).unwrap();
    let list = v["list"].as_array().unwrap();
    let x = list.iter().find(|x| x["link"] == link).unwrap();
    json!({"id": id, "link": link, "had": x["what"], "on": x["on"]})
}

/// A and B laid together, B's over A's.
fn with(a: Value, b: Value) -> Value {
    let mut a = obj(a);
    a.extend(obj(b));
    a.into()
}

/// The documents kept elsewhere that the person lists for a project (brief 69): put, changed, taken away and put back
/// where it was, each refusal in words; what a session of the project is told; what of the words stands beside them;
/// and all of it still so when two projects are made one.
#[test]
fn a_project_s_material_is_listed_by_the_person_and_told_to_its_sessions() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    let sent = |b: Value| answer(m.keep.act("material", &obj(b)));
    let put = |id: &str, link: &str, what: &str| {
        sent(json!({"do": "put", "id": id, "link": link, "what": what}))
    };
    let whats = |id: &str| -> Vec<String> {
        m.keep.material(id).unwrap()["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["what"].as_str().unwrap().to_string())
            .collect()
    };
    let told_in = |place: &str| -> String {
        let cfg = Config::load().all();
        sturnus_deck::material::told(
            &sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[place]).material(),
        )
    };
    // (nothing yet: an empty list, of a project that has a folder)
    let none = m.keep.material(&a).unwrap();
    assert_eq!(
        none,
        json!({"ok": true, "id": a, "ids": [a], "folder": true, "most": 12, "what_most": 120, "list": []})
    );
    assert_eq!(m.keep.material("m-none"), None);
    assert_eq!(m.keep.material(""), None);
    // (put: kept without what Google adds to a copied link, and shown with what it leads to)
    let folder = "https://drive.google.com/drive/folders/1AbC";
    let (ok, r) = put(
        &a,
        &format!(" {folder}?usp=drive_link "),
        " The  plans\nof the app ",
    );
    assert!(ok, "{r}");
    assert_eq!(
        r["list"],
        json!([{"link": folder, "what": "The plans of the app", "kind": "drive-folder", "name": "Drive 文件夹",
                "of": "google drive", "on": [a]}])
    );
    assert!(put(&a, "https://example.com/spec", "规格").0);
    assert!(put(&a, "https://docs.google.com/document/d/9/edit", "会议记录").0);
    // (saved: a deck started anew has it, and a session begun in the project's folder is told of it)
    let line = format!("- The plans of the app (Google Drive folder): {folder}");
    assert!(told_in(&format!("{app}/src")).contains(&line));
    assert_eq!(told_in(&lib), "");
    // (what is refused, and that nothing came of it)
    for (b, says) in [
        (
            json!({"do": "put", "id": a, "link": "example.com/x", "what": "w"}),
            "要一个完整的网址",
        ),
        (
            json!({"do": "put", "id": a, "link": "javascript:alert(1)", "what": "w"}),
            "要一个完整的网址",
        ),
        (
            json!({"do": "put", "id": a, "link": "https://me:word@example.com/", "what": "w"}),
            "要一个完整的网址",
        ),
        (
            json!({"do": "put", "id": a, "link": "https://example.com/new", "what": " \n "}),
            "写一句它是什么",
        ),
        (
            json!({"do": "put", "id": a, "link": "https://example.com/new", "what": "x".repeat(121)}),
            "写一句它是什么",
        ),
        (
            json!({"do": "put", "id": a, "link": format!("{folder}?usp=sharing"), "what": "again"}),
            "已经在列表里了",
        ),
        (
            json!({"do": "put", "id": a, "link": "https://example.com/new", "what": "w", "was": "https://example.com/gone"}),
            "已经不在了",
        ),
        (
            json!({"do": "put", "id": a, "link": folder, "what": "w", "was": "https://example.com/spec"}),
            "已经在列表里了",
        ),
        (
            json!({"do": "drop", "id": a, "link": "https://example.com/gone"}),
            "已经不在了",
        ),
        (
            json!({"do": "put", "id": "m-none", "link": "https://example.com/new", "what": "w"}),
            "没有这个项目",
        ),
        (
            json!({"do": "put", "link": "https://example.com/new", "what": "w"}),
            "没有这个项目",
        ),
        (json!({"do": "wash", "id": a}), "不认识的操作"),
    ] {
        let (ok, r) = sent(b.clone());
        // (where the page had another list before it than there is, that is given with it)
        let (msg, list) = (r.get("msg").unwrap_or(&r), r.get("list"));
        assert!(!ok && msg.as_str().unwrap().contains(says), "{b}: {r}");
        assert_eq!(list.is_some(), says == "已经不在了", "{b}");
    }
    assert_eq!(whats(&a), ["The plans of the app", "规格", "会议记录"]);
    // (changed in its place: its line alone, or its link too)
    let was = "https://example.com/spec";
    let change = |link: &str, what: &str| {
        let b = json!({"do": "put", "link": link, "what": what, "was": was});
        sent(with(as_drawn(&m, &a, was), b)).0
    };
    let drop = |link: &str| sent(with(as_drawn(&m, &a, link), json!({"do": "drop"})));
    assert!(change(was, "规格 v2"));
    assert!(change("https://example.com/v3", "规格 v3"));
    assert_eq!(whats(&a), ["The plans of the app", "规格 v3", "会议记录"]);
    // (taken away, and put back where it was)
    let v3 = "https://example.com/v3";
    let (ok, r) = drop(v3);
    let on = json!([{"id": a, "at": 1, "row": {"link": v3, "what": "规格 v3"}}]);
    assert_eq!(
        (ok, &r["gone"]),
        (
            true,
            &json!({"link": v3, "what": "规格 v3", "at": 1, "on": on, "all": 3, "of": [a]})
        )
    );
    assert_eq!(whats(&a), ["The plans of the app", "会议记录"]);
    let back = json!({"do": "put", "back": true, "id": a});
    let (ok, r) = sent(with(r["gone"].clone(), back));
    assert_eq!((ok, &r["kept"], &r["to"]), (true, &json!(v3), &json!([])));
    assert_eq!(whats(&a), ["The plans of the app", "规格 v3", "会议记录"]);
    // (the words of a project and its material stand beside each other: neither takes the other away)
    let words = |id: &str, text: &str| {
        assert!(
            act(
                &m,
                "agents",
                json!({"do": "words", "project": id, "text": text})
            )
            .0
        )
    };
    let words_in = |place: &str| {
        sturnus_deck::prefs::Near::by_places(&Config::load().all(), "", "", &[place])
            .words()
            .project
    };
    words(&a, "Test first");
    words(&a, "");
    assert_eq!((words_in(&app), whats(&a).len()), (String::new(), 3));
    assert!(
        told_in(&app).contains(&line),
        "the project is still found by its folders"
    );
    words(&a, "Test first");
    assert!(drop(v3).0);
    assert_eq!((words_in(&app), whats(&a).len()), ("Test first".into(), 2));
    // (two made one: what was listed for either is the one's, each once, told in the folders of both)
    assert!(put(&l, "https://example.com/lib", "库的说明").0);
    assert!(put(&l, folder, "The same folder").0);
    assert!(record.set(&l, None, None, Some(&a), None).unwrap());
    sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    for place in [&app, &lib] {
        let said = told_in(place);
        assert!(
            said.contains(&line) && said.contains("- 库的说明 ("),
            "{said}"
        );
        assert_eq!(words_in(place), "Test first");
    }
    let both = ["The plans of the app", "会议记录", "库的说明"];
    assert_eq!(
        (whats(&a), whats(&l)),
        (
            both.map(String::from).to_vec(),
            both.map(String::from).to_vec()
        )
    );
    assert!(put(&l, "https://example.com/more", "More").0);
    for place in [&app, &lib] {
        let said = told_in(place);
        assert!(
            said.contains(&line)
                && said.contains("- 库的说明 (web page): https://example.com/lib")
                && said.contains("- More "),
            "{said}"
        );
        assert_eq!(words_in(place), "Test first");
    }
    // (no more than twelve)
    for i in whats(&a).len()..12 {
        assert!(put(&a, &format!("https://example.com/n{i}"), "One more").0);
    }
    let (ok, r) = put(&a, "https://example.com/too-many", "One too many");
    assert!(!ok && r.as_str().unwrap().contains("最多 12 条"), "{r}");
    // (the last taken away: nothing is left of it in the settings, and the words stay)
    for x in m.keep.material(&a).unwrap()["list"].as_array().unwrap() {
        assert!(drop(x["link"].as_str().unwrap()).0);
    }
    let mut left = Config::load().all()["prefs"]["projects"].clone();
    let of = left[&a]["folders"].as_array_mut().unwrap();
    of.sort_by_key(|f| f.to_string());
    assert_eq!(
        left,
        json!({a.clone(): {"words": "Test first", "folders": [app, lib]}})
    );
    words(&a, "");
    assert_eq!(Config::load().all()["prefs"]["projects"], json!({}));
}

/// Of two projects made one each keeps its own list, words and folders under the one they are shown and told as: parted
/// again, each has its own, with what was changed meanwhile.
#[test]
fn what_is_listed_for_projects_made_one_is_each_s_own_again_when_they_are_parted() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    let link = |n: &str| format!("https://example.org/{n}");
    let act = |b: Value| {
        let (ok, r) = answer(m.keep.act("material", &obj(b.clone())));
        assert!(ok, "{b}: {r}");
        r
    };
    let put = |id: &str, n: &str| {
        act(json!({"do": "put", "id": id, "link": link(n), "what": n}));
    };
    let words = |id: &str, text: &str| {
        let (ok, r) = answer(m.keep.act(
            "agents",
            &obj(json!({"do": "words", "project": id, "text": text})),
        ));
        assert!(ok, "{r}");
    };
    let into = |x: &str| {
        assert!(record.set(&l, None, None, Some(x), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    // (what the page shows of a project, what a session is told in its folder, and its words there: the same list)
    let told = |id: &str, place: &str| -> (String, String) {
        let cfg = Config::load().all();
        let start = sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[place]).material();
        let start: Vec<&str> = start.iter().map(|x| x.what.as_str()).collect();
        let v = m.keep.material(id).unwrap();
        let list = v["list"].as_array().unwrap();
        let page: Vec<&str> = list.iter().map(|x| x["what"].as_str().unwrap()).collect();
        assert_eq!(start, page);
        let words = sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[place])
            .words()
            .project;
        (page.join(" "), words)
    };
    let both = |list: &str, words: &str| {
        for place in [&app, &lib] {
            assert_eq!(told(&a, place), (list.to_string(), words.to_string()));
        }
    };
    let each = |of_app: (&str, &str), of_lib: (&str, &str)| {
        let own = |(x, y): (&str, &str)| (x.to_string(), y.to_string());
        assert_eq!(told(&a, &app), own(of_app));
        assert_eq!(told(&l, &lib), own(of_lib));
    };
    for (id, n) in [(&a, "app"), (&l, "lib")] {
        put(id, n);
        words(id, n);
    }
    put(&l, "lib2");
    each(("app", "app"), ("lib lib2", "lib"));
    into(&a);
    both("app lib lib2", "app");
    // (each line says whose it is; a new one is the first's)
    let on = |v: &Value| -> Vec<Value> {
        let list = v["list"].as_array().unwrap().iter();
        list.map(|x| x["on"].clone()).collect()
    };
    assert_eq!(
        on(&m.keep.material(&l).unwrap()),
        [json!([a]), json!([l]), json!([l])]
    );
    put(&l, "together");
    both("app together lib lib2", "app");
    // (changed, and taken away and put back, on the list it stands on)
    let of = |n: &str| as_drawn(&m, &a, &link(n));
    act(with(
        of("lib2"),
        json!({"do": "put", "was": link("lib2"), "what": "lib3"}),
    ));
    let gone = act(with(of("lib"), json!({"do": "drop"})))["gone"].clone();
    let on = json!([{"id": l, "at": 0, "row": {"link": link("lib"), "what": "lib"}}]);
    assert_eq!(
        gone,
        json!({"link": link("lib"), "what": "lib", "at": 2, "on": on, "all": 4, "of": [a, l]})
    );
    both("app together lib3", "app");
    act(with(gone, json!({"do": "put", "id": a, "back": true})));
    both("app together lib lib3", "app");
    into("");
    each(("app together", "app"), ("lib lib3", "lib"));
    // (one the record does not have is left as it is; and nothing is written where all is in line)
    let conf = || std::fs::read_to_string(sturnus_base::paths::conf()).unwrap();
    m.cfg
        .part_saved("prefs", |p| {
            let of = p["projects"].as_object_mut().unwrap();
            of.insert(
                "m-elsewhere".into(),
                json!({"words": "x", "folders": ["/elsewhere"]}),
            );
        })
        .unwrap();
    let was = conf();
    let at = std::fs::metadata(sturnus_base::paths::conf())
        .unwrap()
        .modified()
        .unwrap();
    sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    let now = std::fs::metadata(sturnus_base::paths::conf()).unwrap();
    assert_eq!((conf(), now.modified().unwrap()), (was, at));
    // (one without a folder, made one with one that has: what is written for it is that one's, whose sessions are told)
    let topic = record.add("Moving house", None).unwrap().unwrap();
    into(&topic);
    put(&topic, "house");
    words(&topic, "Of the house");
    assert_eq!(told(&topic, &lib).1, "Of the house");
    into("");
    each(("app together", "app"), ("lib lib3 house", "Of the house"));
    assert_eq!(m.keep.material(&topic).unwrap()["list"], json!([]));
}

/// Two pages open on one project: what each adds is there, however close together; a change of a line another page
/// changed or took away is not made unseen, and the answer has the list as it is.
#[test]
fn what_two_pages_do_at_once_is_all_there_and_none_writes_over_the_other_unseen() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, _, _, record) = garden(&w, &m);
    let one = stopped(&w, &m, &app, "conv-a", "Work", "conv-a");
    told(
        &m,
        &one,
        100.0,
        "update it",
        &format!("Edit({app}/main.py)"),
    );
    record.index(false, None, true, true).unwrap();
    let a = sturnus_matters::Matters::mid("repo", &app);
    let link = |n: &str| format!("https://example.org/{n}");
    let act = |b: Value| answer(m.keep.act("material", &obj(b)));
    let put = |n: &str| act(json!({"do": "put", "id": a, "link": link(n), "what": n})).0;
    let words = |text: &str| {
        let b = json!({"do": "words", "project": a, "text": text});
        answer(m.keep.act("agents", &obj(b))).0
    };
    let saved = || {
        let cfg = Config::load().all();
        let list = sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[&app]).material();
        let mut list: Vec<String> = list.into_iter().map(|x| x.what).collect();
        list.sort();
        (
            list,
            sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[&app])
                .words()
                .project,
        )
    };
    for i in 0..30 {
        let (go, text) = (std::sync::Barrier::new(3), format!("round {i}"));
        let all = std::thread::scope(|s| {
            let some = ["one", "two"].map(|n| {
                let (go, put) = (&go, &put);
                s.spawn(move || {
                    go.wait();
                    put(n)
                })
            });
            go.wait();
            words(&text) && some.map(|t| t.join().unwrap()) == [true; 2]
        });
        assert!(all, "{text}");
        assert_eq!(saved(), (vec!["one".into(), "two".into()], text));
        for n in ["one", "two"] {
            assert!(act(json!({"do": "drop", "id": a, "link": link(n), "had": n, "on": [a]})).0);
        }
    }
    // (the page had other words before it than there are now)
    assert!(put("plan"));
    let change = |had: &str, what: &str| {
        let l = link("plan");
        act(json!({"do": "put", "id": a, "link": l, "was": l, "had": had, "on": [a], "what": what}))
    };
    assert!(change("plan", "The plan").0);
    let (ok, r) = change("plan", "Another plan");
    assert_eq!(
        (ok, &r["msg"], &r["list"][0]["what"]),
        (
            false,
            &json!("这一条刚在别处改成了「The plan」"),
            &json!("The plan")
        )
    );
    assert!(r["ok"].is_null(), "{r}");
    // (the same words as there are: nothing to say)
    assert!(change("plan", "The plan").0);
    assert!(change("The plan", "Another plan").0);
    // (nor is a line taken away that says something else than the page showed)
    let drop = |had: Value| {
        act(with(
            json!({"do": "drop", "id": a, "link": link("plan"), "on": [a]}),
            had,
        ))
    };
    for had in [json!({"had": "The plan"}), json!({})] {
        let (ok, r) = drop(had);
        assert_eq!(
            (ok, &r["msg"], &r["list"][0]["what"]),
            (
                false,
                &json!("这一条刚在别处改成了「Another plan」"),
                &json!("Another plan")
            )
        );
    }
    // (nor where it is not said whose it is, or what it said: a page from before that)
    let l = link("plan");
    let same = json!({"do": "put", "id": a, "link": l, "was": l, "what": "Another plan"});
    for b in [
        json!({"do": "drop", "id": a, "link": l, "had": "Another plan"}),
        with(same.clone(), json!({"on": [a]})),
    ] {
        let (ok, r) = act(b.clone());
        assert!(!ok && r["list"][0]["what"] == "Another plan", "{b}: {r}");
    }
    assert!(act(with(same, json!({"had": "The plan"}))).0);
    assert!(drop(json!({"had": "Another plan"})).0);
    let (ok, r) = change("Another plan", "x");
    assert_eq!(
        (ok, &r["msg"], &r["list"]),
        (false, &json!("这一条已经不在了"), &json!([]))
    );
}

/// Projects made one may have more than twelve lines together: all are kept and shown, no more can be added, and a
/// session is told how many it is not told of.
#[test]
fn more_lines_than_one_project_may_have_are_kept_and_counted_when_projects_are_made_one() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    let act = |b: Value| answer(m.keep.act("material", &obj(b)));
    let long = "x".repeat(200);
    let link = |i: usize| format!("https://example.org/{i}/{long}");
    let put = |id: &str, i: usize| {
        act(json!({"do": "put", "id": id, "link": link(i), "what": format!("row-{i}")}))
    };
    for i in 0..24 {
        assert!(put(if i < 12 { &a } else { &l }, i).0, "{i}");
    }
    assert!(!put(&l, 99).0);
    assert!(record.set(&l, None, None, Some(&a), None).unwrap());
    sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    let v = m.keep.material(&a).unwrap();
    assert_eq!(
        (v["list"].as_array().unwrap().len(), &v["most"]),
        (24, &json!(12))
    );
    assert!(!put(&a, 99).0);
    let cfg = Config::load().all();
    let start = sturnus_deck::material::told(
        &sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[&lib]).material(),
    );
    let lines = start.matches("\n- row-").count();
    assert!(lines > 5 && lines < 24, "{lines}");
    let rest = format!("\n({} more: amail find --here lists them all.)", 24 - lines);
    assert!(start.ends_with(&rest), "{start}");
    // (one taken away is put back though there are more than twelve)
    let drop = |id: &str, i: usize| {
        let (ok, r) = act(with(as_drawn(&m, id, &link(i)), json!({"do": "drop"})));
        assert!(ok, "{r}");
        with(
            r["gone"].clone(),
            json!({"do": "put", "id": id, "back": true}),
        )
    };
    let back = drop(&a, 20);
    assert!(act(back.clone()).0);
    assert_eq!(m.keep.material(&a).unwrap()["list"], v["list"]);
    let (ok, r) = act(back);
    assert_eq!((ok, &r), (false, &json!("这个链接已经在列表里了")));
    // (parted again each has twelve; the place one left was taken meanwhile: it is not put back over the limit, and
    // is once there is room)
    let back = drop(&a, 20);
    assert!(record.set(&l, None, None, Some(""), None).unwrap());
    sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    let count = |id: &str| {
        m.keep.material(id).unwrap()["list"]
            .as_array()
            .unwrap()
            .len()
    };
    assert!(put(&l, 50).0);
    assert_eq!((count(&a), count(&l)), (12, 12));
    let (ok, r) = act(back.clone());
    assert!(!ok && r.as_str().unwrap().contains("最多 12 条"), "{r}");
    assert_eq!((count(&a), count(&l)), (12, 12));
    drop(&l, 50);
    assert!(act(back).0);
    assert_eq!((count(&a), count(&l)), (12, 12));
}

/// Two projects made one may say each its own of the same link: a change is made where what was shown is said, and
/// what the other says is not changed unseen; taken away and put back, each has its own again, also when they were
/// parted meanwhile. And what the page showed holds only for the projects it was of then.
#[test]
fn what_two_projects_say_of_one_link_stays_each_s_own() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    let link = |n: &str| format!("https://example.org/{n}");
    let act = |b: Value| answer(m.keep.act("material", &obj(b)));
    let made_one = |x: &str| {
        assert!(record.set(&l, None, None, Some(x), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    let put = |id: &str, n: &str, what: &str| {
        assert!(act(json!({"do": "put", "id": id, "link": link(n), "what": what})).0)
    };
    let said = |place: &str| -> Vec<String> {
        let cfg = Config::load().all();
        let list = sturnus_deck::prefs::Near::by_places(&cfg, "", "", &[place]).material();
        let name = |link: &str| link.rsplit('/').next().unwrap().to_string();
        (list.iter())
            .map(|x| format!("{}: {}", name(&x.link), x.what))
            .collect()
    };
    let conf = || std::fs::read_to_string(sturnus_base::paths::conf()).unwrap();
    put(&l, "notes", "Notes");
    for (id, what) in [(&a, "of the app"), (&l, "of the library")] {
        put(id, "plan", what);
    }
    put(&a, "same", "same");
    put(&l, "same", "same");
    made_one(&a);
    let drawn = |n: &str| as_drawn(&m, &a, &link(n));
    let change = |n: &str, to: &str, what: &str| {
        let b = json!({"do": "put", "was": link(n), "link": link(to), "what": what});
        act(with(drawn(n), b))
    };
    // (saved as it was: nothing is written)
    let was = conf();
    assert!(change("plan", "plan", "of the app").0);
    assert_eq!(conf(), was);
    // (other words: of the one that said what was shown; the same words of both: of both. Another link: wherever it is)
    assert!(change("plan", "plan", "of the app, 2").0);
    assert!(change("same", "same", "same, 2").0);
    assert!(change("plan", "plan-2", "of the app, 3").0);
    let of_app = ["plan-2: of the app, 3", "same: same, 2"];
    let of_lib = ["notes: Notes", "plan-2: of the library", "same: same, 2"];
    assert_eq!(said(&app), [&of_app[..], &of_lib[..1]].concat());
    // (taken away and put back)
    let (ok, r) = act(with(drawn("plan-2"), json!({"do": "drop"})));
    assert!(ok, "{r}");
    assert_eq!(said(&app), ["same: same, 2", "notes: Notes"]);
    let back = |gone: &Value| {
        let b = json!({"do": "put", "id": a, "back": true});
        act(with(gone.clone(), b))
    };
    assert!(back(&r["gone"]).0);
    made_one("");
    assert_eq!(
        (said(&app), said(&lib)),
        (
            of_app.map(String::from).to_vec(),
            of_lib.map(String::from).to_vec()
        )
    );
    // (a page that shows them made one takes a line away; they are parted before it is put back: each on its own list
    // again, and that one of them is not shown here is said)
    made_one(&a);
    let gone =
        ["plan-2", "notes"].map(|n| act(with(drawn(n), json!({"do": "drop"}))).1["gone"].clone());
    made_one("");
    assert_eq!(
        (said(&app), said(&lib)),
        (
            vec!["same: same, 2".into()],
            vec!["same: same, 2".to_string()]
        )
    );
    for (gone, lines) in gone.iter().rev().zip([1, 2]) {
        let (ok, r) = back(gone);
        assert!(ok, "{r}");
        assert_eq!(
            (&r["to"], r["list"].as_array().unwrap().len()),
            (&json!(["lib"]), lines)
        );
    }
    assert_eq!(
        (said(&app), said(&lib)),
        (
            of_app.map(String::from).to_vec(),
            of_lib.map(String::from).to_vec()
        )
    );
    // (what a page showed before they were made one, or before they were parted, was another line)
    let (old, looks) = (drawn("same"), "合在一起的项目刚在别处变了：看一眼再点一次");
    let refused = |b: &Value, more: Value| {
        let (ok, r) = act(with(b.clone(), more));
        assert_eq!((ok, &r["msg"]), (false, &json!(looks)), "{r}");
        assert!(r["list"].as_array().is_some_and(|l| !l.is_empty()));
    };
    let new = json!({"do": "put", "was": link("same"), "what": "new"});
    made_one(&a);
    let both = drawn("same");
    refused(&old, new.clone());
    refused(&old, json!({"do": "drop"}));
    made_one("");
    refused(&both, new);
    refused(&both, json!({"do": "drop"}));
    assert_eq!(
        (said(&app), said(&lib)),
        (
            of_app.map(String::from).to_vec(),
            of_lib.map(String::from).to_vec()
        )
    );
    // (never into another project's list: where the one it was listed for is no longer there, that is said)
    let row = json!({"link": link("else"), "what": "x"});
    for (on, says) in [
        (
            json!([{"id": "m-none", "at": 0, "row": row}]),
            "它原来所在的项目已经没有了，放不回去",
        ),
        (
            json!([{"id": a, "at": 0, "row": {"link": link("same"), "what": "x"}}]),
            "没有可以放回去的",
        ),
        (json!([{"id": a, "at": 0}]), "没有可以放回去的"),
        (json!([a]), "没有可以放回去的"),
        (json!([]), "没有可以放回去的"),
    ] {
        let (ok, r) = back(&json!({"link": link("else"), "what": "x", "at": 0, "on": on}));
        assert_eq!((ok, r), (false, json!(says)));
    }
}

/// What a page shows is of the projects as they were made one then. Taken away for two and put back when one of them
/// has been made one with a third: each of the two has its own again, though the third has the link too; and where one
/// of the two has it again itself, nothing is put back and it is said, as often as it is tried. A line that is being
/// changed as its project is parted is not added to the other in its place.
#[test]
fn a_line_goes_back_only_to_the_projects_it_was_taken_from() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let third = w.p("home/garden/third");
    repo(&third);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [
        ("conv-a", &app, "main.py"),
        ("conv-b", &lib, "util.py"),
        ("conv-c", &third, "c.py"),
    ] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l, c) = (mid(&app), mid(&lib), mid(&third));
    let act = |b: Value| answer(m.keep.act("material", &obj(b)));
    let made_one = |x: &str| {
        assert!(record.set(&l, None, None, Some(x), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    let link = "https://example.org/ref";
    let put =
        |id: &str, what: &str| act(json!({"do": "put", "id": id, "link": link, "what": what}));
    let each = || {
        let own = [&a, &l, &c].map(|id| m.keep.material(id).unwrap()["list"].clone());
        own.map(|list| {
            (list.as_array().unwrap().iter())
                .map(|x| x["what"].clone())
                .collect::<Vec<_>>()
        })
    };
    for (id, what) in [(&a, "A"), (&l, "B"), (&c, "C")] {
        assert!(put(id, what).0);
    }
    made_one(&a);
    let drop = || act(with(as_drawn(&m, &a, link), json!({"do": "drop"}))).1["gone"].clone();
    let back = |gone: &Value| {
        act(with(
            gone.clone(),
            json!({"do": "put", "id": a, "back": true}),
        ))
    };
    let gone = drop();
    made_one(&c);
    let (ok, r) = back(&gone);
    assert!(ok, "{r}");
    assert_eq!(r["to"], json!(["third"]));
    made_one("");
    assert_eq!(
        each(),
        [vec![json!("A")], vec![json!("B")], vec![json!("C")]]
    );
    // (the parted one has it again by now, in other words)
    made_one(&a);
    let gone = drop();
    made_one("");
    assert!(put(&l, "B, anew").0);
    for _ in 0..2 {
        let (ok, r) = back(&gone);
        assert_eq!(
            (ok, r),
            (
                false,
                json!("项目「lib」的资料里又有这个链接了，所以没有放回去")
            )
        );
        assert_eq!(each(), [vec![], vec![json!("B, anew")], vec![json!("C")]]);
    }
    assert!(act(with(as_drawn(&m, &l, link), json!({"do": "drop"}))).0);
    assert!(back(&gone).0);
    assert_eq!(
        each(),
        [vec![json!("A")], vec![json!("B")], vec![json!("C")]]
    );
    // (being changed on a page as its project is parted from the page's)
    let one = "https://example.org/one";
    assert!(act(json!({"do": "put", "id": l, "link": one, "what": "One"})).0);
    let (ok, r) =
        act(json!({"do": "put", "id": a, "link": one, "what": "Changed", "at": 1, "on": [l]}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("合在一起的项目刚在别处变了：看一眼再点一次"))
    );
    assert_eq!((each()[0].len(), &r["ids"]), (1, &json!([a])));
}

/// The settings are the person's to write too: what they wrote there by hand beside the running deck, for a project
/// or for anything, is there after the deck brought the projects in line with the record; and what it cannot read of
/// a list stays, whatever is changed on the page.
#[test]
fn what_the_person_wrote_in_the_settings_is_not_written_over() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    let link = |n: &str| format!("https://example.org/{n}");
    let act = |b: Value| answer(m.keep.act("material", &obj(b)));
    let put = |id: &str, n: &str| act(json!({"do": "put", "id": id, "link": link(n), "what": n})).0;
    let made_one = |x: &str| {
        assert!(record.set(&l, None, None, Some(x), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    assert!(put(&a, "app") && put(&l, "lib"));
    let conf = sturnus_base::paths::conf();
    let read = || -> Value { serde_json::from_slice(&std::fs::read(&conf).unwrap()).unwrap() };
    let mut mine = read();
    mine["prefs"]["projects"][&l]["words"] = json!("written by hand");
    mine["mine"] = json!("too");
    let list = json!([{"link": link("lib"), "what": "lib", "note": "see page 3"}, {"link": link("later"), "what": ""}]);
    mine["prefs"]["projects"][&l]["material"] = list.clone();
    std::fs::write(&conf, mine.to_string()).unwrap();
    // (all is in line: the file is not touched)
    let at = || std::fs::metadata(&conf).unwrap().modified().unwrap();
    let was = at();
    for _ in 0..3 {
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    }
    assert_eq!((at(), read()), (was, mine.clone()));
    // (made one: what is written is that, and the rest stands)
    made_one(&a);
    let of_lib = || read()["prefs"]["projects"][&l].clone();
    let words = |place: &str| {
        sturnus_deck::prefs::Near::by_places(&m.cfg.all(), "", "", &[place])
            .words()
            .project
    };
    assert_eq!(
        (&read()["mine"], &of_lib()["words"], words(&lib)),
        (
            &json!("too"),
            &json!("written by hand"),
            "written by hand".into()
        )
    );
    assert!(put(&a, "more"));
    assert_eq!(of_lib()["material"], list);
    // (the line itself changed, taken away and put back: what else stands on that list is there)
    let drawn = as_drawn(&m, &a, &link("lib"));
    assert!(
        act(with(
            drawn,
            json!({"do": "put", "was": link("lib"), "what": "lib 2"})
        ))
        .0
    );
    let mut want = list;
    want[0]["what"] = json!("lib 2");
    assert_eq!(of_lib()["material"], want);
    assert!(act(with(as_drawn(&m, &a, &link("lib")), json!({"do": "drop"}))).0);
    assert_eq!(of_lib()["material"], json!([want[1]]));
    // (a link that stands twice on a list written by hand is one line of the page's; taken away and put back, both are
    // there again, with whatever else stood in them)
    let mut twice = read();
    let rows = json!([{"link": link("two"), "what": "One of them", "n": 1}, {"link": link("later"), "what": ""},
                      {"link": link("two"), "what": "The other", "n": 2}]);
    twice["prefs"]["projects"][&l]["material"] = rows.clone();
    std::fs::write(&conf, twice.to_string()).unwrap();
    let (ok, r) =
        act(json!({"do": "drop", "id": a, "link": link("two"), "had": "One of them", "on": [l]}));
    assert!(ok, "{r}");
    assert_eq!(of_lib()["material"], json!([rows[1]]));
    assert!(
        act(with(
            r["gone"].clone(),
            json!({"do": "put", "id": a, "back": true})
        ))
        .0
    );
    assert_eq!(of_lib()["material"], rows);
    // (what was written there since the deck read it: the page is told, and what it reads next says the same)
    let seen = as_drawn(&m, &a, &link("two"));
    twice["prefs"]["projects"][&l]["material"][0]["what"] = json!("By hand");
    std::fs::write(&conf, twice.to_string()).unwrap();
    let (ok, r) = act(with(seen, json!({"do": "drop"})));
    assert!(!ok && r["msg"].as_str().unwrap().contains("By hand"), "{r}");
    assert_eq!(m.keep.material(&a).unwrap()["list"], r["list"]);
    // (what is there and is not written as it is read here: said, with the place, and left. That of another project
    // does not keep this one's from being changed)
    let was = read();
    for (at, wrong) in [
        ("", rows.clone()),
        (".material", json!("see the wiki")),
        (".material", json!({"link": link("x"), "what": "x"})),
    ] {
        let mut odd = was.clone();
        let of = &mut odd["prefs"]["projects"][&l];
        match at {
            "" => *of = wrong,
            _ => of["material"] = wrong,
        }
        std::fs::write(&conf, odd.to_string()).unwrap();
        for id in [&a, &l] {
            let (ok, r) = act(json!({"do": "put", "id": id, "link": link("x"), "what": "x"}));
            let says = format!("里的 prefs.projects.{l}{at} 不是这里认得的写法，先把它改好");
            assert!(!ok && r.as_str().unwrap().contains(&says), "{r}");
        }
        assert_eq!(read(), odd);
        // (the folders of a project the deck writes itself)
        let mine = |v: Value| match v["prefs"]["projects"][&l].clone() {
            Value::Object(o) => o["material"].clone(),
            list => list,
        };
        made_one("");
        assert!(put(&a, "own") && !put(&l, "x"));
        assert!(act(with(as_drawn(&m, &a, &link("own")), json!({"do": "drop"}))).0);
        assert_eq!(mine(read()), mine(odd.clone()));
        made_one(&a);
        assert_eq!(mine(read()), mine(odd.clone()));
    }
    std::fs::write(&conf, was.to_string()).unwrap();
    sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    // (half written: nothing is put in its place, the page is told, and what was there is shown)
    let half = read().to_string();
    let half = &half[..half.len() / 2];
    std::fs::write(&conf, half).unwrap();
    let no = m.keep.act(
        "material",
        &obj(json!({"do": "put", "id": a, "link": link("x"), "what": "x"})),
    );
    assert!(no.is_err_and(|e| e.to_string().contains("先把它改好")));
    assert_eq!(std::fs::read_to_string(&conf).unwrap(), half);
    assert_eq!(
        m.keep.material(&a).unwrap()["list"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

/// The block of a project's own page that lists them (`web/material.js` on the whole page), over what the deck answers:
/// tests/material_page.js says each case.
#[test]
fn the_page_lists_a_project_s_material_as_the_deck_has_it() {
    let Some(node) = page::node() else { return };
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (_, app, lib, _, record) = garden(&w, &m);
    let mid = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    let (a, l) = (mid(&app), mid(&lib));
    // (what the page sends is sent here, and what the deck answers is given to the page: the same bodies on both sides)
    let act = |b: Value| {
        let (ok, r) = answer(m.keep.act("material", &obj(b.clone())));
        let j = match r {
            Value::Object(mut o) => {
                o.insert("ok".into(), json!(ok));
                Value::Object(o)
            }
            msg => json!({"ok": ok, "msg": msg}),
        };
        json!([b, j])
    };
    let view = || m.keep.material(&a).unwrap();
    let none = view();
    let drive = "https://drive.google.com/drive/folders/1AbC";
    let copied = format!("{drive}?usp=drive_link");
    let what = "Plans <b>\"of\"</b> the app";
    let put = |link: &str, what: &str| json!({"do": "put", "link": link, "what": what, "id": a});
    let change = |link: &str, had: &str, what: &str| json!({"do": "put", "link": link, "what": what, "was": link, "had": had, "on": [a], "id": a});
    let at = |x: &str| format!("https://example.com/{x}");
    let mut acts = vec![act(put(&copied, what))];
    let first = view();
    acts.extend([
        act(put("nowhere", "规格")),
        act(put(&at("spec"), "规格")),
        act(change(&at("spec"), "规格", "规格 v2")),
        act(json!({"do": "drop", "link": drive, "had": what, "on": [a], "id": a})),
        act(json!({"do": "put", "link": drive, "what": what, "at": 0,
                   "on": [{"id": a, "at": 0, "row": {"link": drive, "what": what}}], "all": 2,
                   "of": [a], "back": true, "id": a})),
    ]);
    for i in 0..5 {
        act(put(&at(&i.to_string()), &format!("No. {i}")));
    }
    let seven = view();
    let mut busy = vec![act(
        json!({"do": "drop", "link": at("1"), "had": "No. 1", "on": [a], "id": a}),
    )];
    busy.push(act(with(
        busy[0][1]["gone"].clone(),
        json!({"do": "put", "back": true, "id": a}),
    )));
    // (another page at the same list meanwhile: it takes away the line this one is writing over, and changes another)
    act(json!({"do": "drop", "link": at("1"), "had": "No. 1", "on": [a], "id": a}));
    let dropped = view();
    let held = act(change(&at("1"), "No. 1", "My words"));
    let mut later = vec![act(
        json!({"do": "put", "link": at("1"), "what": "My words", "at": 3, "on": [a], "id": a}),
    )];
    act(change(&at("2"), "No. 2", "Theirs"));
    let stale = act(json!({"do": "drop", "link": at("2"), "had": "No. 2", "on": [a], "id": a}));
    later.extend([
        act(change(&at("2"), "No. 2", "Mine")),
        act(change(&at("2"), "Theirs", "Mine")),
        act(change(&at("3"), "No. 3", "First")),
        act(change(&at("3"), "First", "First and more")),
    ]);
    for i in 7..12 {
        act(put(&at(&i.to_string()), &format!("No. {i}")));
    }
    let full = view();
    let matter = record
        .view(&a, &json!({}), &[], None, true)
        .unwrap()
        .unwrap();
    // (another project made one with it, which lists a link of its own and one this has too)
    for (n, what) in [("theirs", "Theirs"), ("11", "The other's word for it")] {
        act(with(put(&at(n), what), json!({"id": l})));
    }
    let made_one = |x: &str| {
        assert!(record.set(&l, None, None, Some(x), None).unwrap());
        sturnus_deck::prefs::in_line(&m.cfg, &record).unwrap();
    };
    made_one(&a);
    let joined = view();
    let theirs = at("theirs");
    let new = json!({"do": "put", "was": theirs, "what": "Theirs, changed"});
    let mut one = vec![act(with(as_drawn(&m, &a, &theirs), new))];
    one.push(act(with(as_drawn(&m, &a, &theirs), json!({"do": "drop"}))));
    made_one("");
    one.push(act(with(
        one[1][1]["gone"].clone(),
        json!({"do": "put", "back": true, "id": a}),
    )));
    // (a page that was changing the other's line as they were parted: there is room for one, and it is its own)
    act(json!({"do": "drop", "link": at("0"), "had": "No. 0", "on": [a], "id": a}));
    let parted = view();
    let ours = vec![act(put(&theirs, "Ours"))];
    let mut bare = none.clone();
    bare["folder"] = json!(false);
    let input = json!({"id": a, "matter": matter, "none": none, "first": first, "seven": seven, "bare": bare, "acts": acts,
                       "dropped": dropped, "later": later, "full": full, "held": held, "stale": stale, "joined": joined,
                       "one": one, "parted": parted, "ours": ours, "busy": busy});
    let d = page::run(&node, "material_page.js", input);
    let row = [what, "Drive", drive];
    assert_eq!(
        d,
        json!({
            // (nothing yet: said in words, with the way to begin; pressed, a form with the keyboard in it)
            "none": [true, 0, 1], "open": ["mtLink", 0],
            // (no link, no word: said in the form, and what was typed is there)
            "lacks": ["先贴上链接", "mtLink"], "wordless": ["写一句它是什么：会话靠这句话判断要不要去读", "mtWhat", copied],
            // (drawn anew because the list changed elsewhere: the words, the keyboard and the mark are kept; while an input
            // method composes, not drawn)
            "anew": ["Plans", "mtWhat", [2, 4]], "composing": [true, false],
            "added": [[row], 0, "[data-mt-add]"], "row": [true, "_blank", "noopener noreferrer"],
            // (refused: in the deck's words, in the form, with what was typed)
            "refused": ["要一个完整的网址，以 http:// 或 https:// 开头，不带用户名和密码，最多 1000 个字符", "nowhere", "规格", "mtWhat"],
            "again": 2,
            // (changed in its place: the keyboard is at the end of the words. Escape leaves it as it was)
            "edit": [1, "规格", "mtWhat", 2, 0], "left": [2, 0], "changed": "规格 v2",
            "gone": [["规格 v2"], true], "back": [[what, "规格 v2"], false],
            "seven": [5, "还有 2 条"], "wide": [7, 0],
            // (the line written over was taken away by another page: what is typed stays, with a word of it, and is
            // added again in its place)
            "lost": ["My words", "这一条刚在别处移除了：要留着就再加上，不要就取消", "加上", 0], "kept": ["My words", 0],
            // (changed by another page: refused once, with what it says now, and then in its place)
            "theirs": ["Mine", "这一条刚在别处改成了「Theirs」：保存会换成你写的", "保存", 1, "", "mtWhat"], "mine": ["Mine", 0, "other"],
            // (typed on while it was on its way: that is not lost with the form)
            "part": ["First and more", "刚才那样已经存好了，后来改的还没存", "保存", 1, "mtWhat"], "whole": ["First and more", 0],
            // (a draft is not thrown away by 「改」 of another line: that is said, and it stands; taken away elsewhere as
            // the button was held down: what the person saw is what is sent, so nothing is added unseen)
            "draft": ["My words", "先保存或取消这一条，再改别的", "mtWhat", 1],
            "held": [true, "My words", "这一条刚在别处移除了：要留着就再加上，不要就取消", "加上"], "then": "No. 2",
            // (nor is a line taken away that another page wrote other words on)
            "stale": [[["这一条刚在别处改成了「Theirs」", false]], "Theirs", false],
            // (twelve and the other's one; changed there, taken away, and put back where it was: no more on this page)
            "joined": [13, "Theirs, changed", 12, 12, false, [["放回去了，在项目「lib」的资料里：它们现在分开了", true]]],
            "parted": ["合在一起的项目刚分开，这里没有这一条了：要在这里加一条就加上，不要就取消", "Ours", 0],
            // (an answer on its way as the person begins to write over another line)
            "writing": ["Being written", "mtWhat", 3, true], "written": ["Being written", "mtWhat", 3, false],
            // (no more can be added: said in the place of the button)
            "full": [0, "最多 12 条"],
            // (an agent without a way to where they lie: said under them, once for each service, and only where it is known)
            "lack": [0, 0, [["No <b>way</b> to it", "#/tools/connector%3Agoogle-drive", true]], ["[\"google drive\",1]"]],
            // (a matter with no folder of its own has no such list; its address opens the page at the block, and keeps it
            // there as what is above comes, until the person moves the page or a few seconds are over)
            "bare": 0, "at": [true, 1, 2, 2, 0],
        })
    );
}

/// What stands in the settings' file in the place of a preference, written in another form than is read here, is not
/// written over: the person is told where it is, and the file stays as it is. What stands beside it is set. (Fixed after
/// 0.61.0: a model written as a word was gone with the first press on the page.)
#[test]
fn a_preference_takes_the_place_of_nothing_written_in_another_form() {
    use sturnus_deck::prefs;
    let _w = world();
    let file = sturnus_base::paths::conf();
    let one = |model: &str| prefs::Pref::of_json(&json!({"model": model}));
    let mine = ["m-1".to_string(), "m-2".to_string()];
    let set = |cfg: &Config, at: &str| match at {
        "claude" => prefs::set(cfg, prefs::Scope::All, "claude", &one("opus")),
        "words" => prefs::set_words(cfg, prefs::Scope::All, "Be brief"),
        _ => prefs::set(cfg, prefs::Scope::Project(&mine), "claude", &one("opus")),
    };
    for (written, by, at) in [
        (json!({"prefs": "opus"}), "claude", "prefs"),
        (json!({"prefs": {"all": "opus"}}), "claude", "prefs.all"),
        (
            json!({"prefs": {"all": {"claude": "opus"}}}),
            "claude",
            "prefs.all.claude",
        ),
        (
            json!({"prefs": {"all": {"words": ["Be brief"]}}}),
            "words",
            "prefs.all.words",
        ),
        (
            json!({"prefs": {"projects": []}}),
            "project",
            "prefs.projects",
        ),
        (
            json!({"prefs": {"projects": {"m-2": "opus"}}}),
            "project",
            "prefs.projects.m-2",
        ),
        (
            json!({"prefs": {"projects": {"m-1": {"claude": "opus"}}}}),
            "project",
            "prefs.projects.m-1.claude",
        ),
    ] {
        let text = written.to_string();
        std::fs::write(&file, &text).unwrap();
        let cfg = Config::load();
        let no = set(&cfg, by).unwrap_err().to_string();
        assert!(
            no.contains(&format!("里的 {at} 不是这里认得的写法，先把它改好")),
            "{no}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        assert_eq!(cfg.all()["prefs"], written["prefs"]);
    }
    // (what stands beside it, and what nobody wrote in another form)
    let text = json!({"mine": 1, "prefs": {"all": {"claude": "opus", "note": [1]}, "projects": {"m-3": "x"}}});
    std::fs::write(&file, text.to_string()).unwrap();
    let cfg = Config::load();
    set(&cfg, "words").unwrap();
    prefs::set(&cfg, prefs::Scope::All, "codex", &one("gpt-x")).unwrap();
    set(&cfg, "project").unwrap();
    let now: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        now,
        json!({"mine": 1, "prefs": {
            "all": {"claude": "opus", "note": [1], "words": "Be brief", "codex": {"model": "gpt-x", "effort": ""}},
            "projects": {"m-3": "x", "m-1": {"claude": {"model": "opus", "effort": ""}}},
        }})
    );
    assert_eq!(cfg.all()["prefs"], now["prefs"]);
}

#[test]
fn a_new_session_is_given_what_was_set_and_goes_on_with_its_effort() {
    let w = world();
    let (proj, m) = (w.folder("home/proj"), made(&w, vec![], tmux_opens));
    let set = |b: Value| act(&m, "agents", b);
    assert!(set(json!({"do": "set", "kind": "claude", "model": "opus", "effort": "max"})).0);
    assert!(set(json!({"do": "set", "kind": "codex", "model": "gpt-6.3-astra", "effort": ""})).0);
    // (saved: a deck started anew has it)
    assert_eq!(
        Config::load().all()["prefs"]["all"]["claude"],
        json!({"model": "opus", "effort": "max"})
    );
    for no in [
        json!({"do": "set", "kind": "claude", "model": "--resume x"}),
        json!({"do": "set", "kind": "pi", "model": "x"}),
        json!({"do": "set", "kind": "claude", "model": "opus", "project": "m-none"}),
        json!({"do": "words", "text": "x".repeat(2001)}),
    ] {
        assert!(!set(no.clone()).0, "{no}");
    }
    let new = |b: Value| {
        let (ok, r) = answer(m.keep.new_session(&obj(b)));
        assert!(ok, "{r}");
        (
            r["kept"].as_str().unwrap_or("").to_string(),
            runs(&m).join(" "),
        )
    };
    let form = |more: Value| {
        let mut b = json!({"kind": "claude", "cwd": proj, "group": "tmux:work", "prompt": "go"});
        b.as_object_mut().unwrap().extend(obj(more));
        b
    };
    assert_eq!(
        new(form(json!({}))).1,
        "claude --model opus --effort max go"
    );
    // (the form's word stands before what was set, each by itself)
    assert_eq!(
        new(form(json!({"model": "fable"}))).1,
        "claude --model fable --effort max go"
    );
    assert_eq!(
        new(form(json!({"kind": "codex"}))).1,
        "codex -m gpt-6.3-astra go"
    );
    assert!(!answer(m.keep.new_session(&obj(form(json!({"model": "-x"}))))).0);
    // a session gone on with keeps its own model, and Claude Code's effort is given it again
    let kid = stopped(&w, &m, &proj, "conv-1", "Fix the list", "fixer");
    m.keep.kept_refresh().unwrap();
    let go = |kid: &str| {
        m.rows.launched.lock().unwrap().clear();
        let (ok, r) = answer(m.keep.launch(kid, "", "tmux:work", "", false));
        assert!(ok, "{r}");
        runs(&m).join(" ")
    };
    assert_eq!(
        go(&kid),
        "claude --resume conv-1 --name fixer",
        "as it was before there were preferences"
    );
    // it is to change: the new model until it has answered once, then its effort only, the last it had
    let (ok, said) = act(
        &m,
        "move",
        json!({"do": "start", "ids": [kid], "model": "sonnet", "effort": "high"}),
    );
    assert_eq!((ok, said.as_str()), (true, "1 条没在跑，下次继续时用新的"));
    let want = "claude --resume conv-1 --name fixer --model sonnet --effort high";
    assert_eq!(go(&kid), want);
    assert_eq!(
        go(&kid),
        want,
        "nothing was said since: its conversation still names the old model"
    );
    let later = sturnus_base::now() + 5.0;
    let answered = |meta: Value| {
        m.book
            .tx(|c| {
                Ok(c.execute(
                    "UPDATE kept SET replied = ?, meta = ? WHERE id = ?",
                    rusqlite::params![later, meta.to_string(), kid],
                )?)
            })
            .unwrap();
    };
    answered(json!({"model": "claude-sonnet-5-6"}));
    assert_eq!(
        go(&kid),
        "claude --resume conv-1 --name fixer --effort high"
    );
    answered(json!({"model": "claude-sonnet-5-6", "effort": "low"}));
    assert_eq!(go(&kid), "claude --resume conv-1 --name fixer --effort low");
    // (the model alone changed: the effort its conversation ran with goes with it; nothing changed at all, as for a
    // newer program, takes nothing away of what it was given and has not answered with yet)
    m.book
        .tx(|c| {
            let before = sturnus_base::now();
            Ok(c.execute(
                "UPDATE kept SET replied = ? WHERE id = ?",
                rusqlite::params![before, kid],
            )?)
        })
        .unwrap();
    for (b, want) in [
        (
            json!({"do": "start", "ids": [kid], "model": "opus"}),
            "claude --resume conv-1 --name fixer --model opus --effort low",
        ),
        (
            json!({"do": "start", "ids": [kid]}),
            "claude --resume conv-1 --name fixer --model opus --effort low",
        ),
    ] {
        assert!(act(&m, "move", b.clone()).0, "{b}");
        assert_eq!(go(&kid), want, "{b}");
    }
    // another agent takes it on: its own preference
    m.rows.launched.lock().unwrap().clear();
    assert!(
        m.keep
            .launch(&kid, "read", "tmux:work", "codex", false)
            .unwrap()
            .0
    );
    assert_eq!(runs(&m).join(" "), "codex -m gpt-6.3-astra read");
}

/// What the Zellij of the next test shows in its panes, and the last pane it was asked to open.
static SHOWN: Mutex<String> = Mutex::new(String::new());
static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// What happens while it reads a screen, once, after LOOKS other readings of it; whether the panes cannot be listed;
/// and whether a program runs yet in the one the agent was in (3).
static MEANWHILE: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);
static LOOKS: AtomicUsize = AtomicUsize::new(0);
static UNLISTED: AtomicBool = AtomicBool::new(false);
static TAKEN: AtomicBool = AtomicBool::new(false);
/// What it says when it is asked for a pane (None: the number of the new one), and whether the new one is listed with
/// the command it was given.
static NEW_PANE: Mutex<Option<Ran>> = Mutex::new(None);
static NO_COMMAND: AtomicBool = AtomicBool::new(false);

fn zellij_shows(argv: &[String]) -> Ran {
    match argv.get(4).map(String::as_str) {
        Some("dump-screen") => {
            if LOOKS.load(Ordering::SeqCst) > 0 {
                LOOKS.fetch_sub(1, Ordering::SeqCst);
            } else if let Some(f) = MEANWHILE.lock().unwrap().take() {
                f();
            }
            Ran::new(0, SHOWN.lock().unwrap().as_str(), "")
        }
        // (a key's delivery is not always known: it is not pressed again for that)
        Some("write") => Ran::new(124, "", "timed out"),
        // (from when it was asked for one)
        Some("list-panes")
            if UNLISTED.load(Ordering::SeqCst) && !OPENED.lock().unwrap().is_empty() =>
        {
            Ran::new(1, "", "timed out")
        }
        Some("new-pane") => {
            *OPENED.lock().unwrap() = argv.to_vec();
            let said = NEW_PANE.lock().unwrap().clone();
            said.unwrap_or(Ran::new(0, "terminal_9\n", ""))
        }
        Some("list-panes") => {
            let cmd = OPENED.lock().unwrap().join(" ");
            let mut all = vec![
                json!({"id": 3, "is_plugin": false, "exited": !TAKEN.load(Ordering::SeqCst),
                "terminal_command": "claude"}),
            ];
            if !cmd.is_empty() {
                let bare = NO_COMMAND.load(Ordering::SeqCst);
                all.push(json!({"id": 9, "is_plugin": false, "exited": false,
                    "terminal_command": (!bare).then_some(cmd)}));
            }
            Ran::new(0, &json!(all).to_string(), "")
        }
        _ => Ran::new(0, "", ""),
    }
}

/// What stands on the screen of an agent at rest.
const AT_REST: &str = "answer\n────\n❯\u{a0}\n────\n  footer";

/// A Claude Code session that runs in a pane of Zellij, to be brought over to another model.
struct Over<'a> {
    w: &'a World,
    m: Made,
    kid: String,
    proj: String,
    /// (its process is this test's own number, for Claude Code's list is held against the machine's processes; it is
    /// ended in the made-up table only)
    pid: i64,
    agent: P,
    _in_use: InUse,
}

impl<'a> Over<'a> {
    fn new(w: &'a World) -> Over<'a> {
        let _in_use = InUse::new();
        let proj = w.folder("home/proj");
        let pid = i64::from(std::process::id());
        let mut agent = proc(pid, 900, 100.0);
        agent.env = HashMap::from([
            ("ZELLIJ_PANE_ID".to_string(), "3".to_string()),
            ("ZELLIJ_SESSION_NAME".to_string(), "work".to_string()),
        ]);
        let mut server = proc(900, 1, 50.0);
        server.comm = "zellij".into();
        server.args = vec!["zellij".into(), "--server".into(), w.p("zj/0.44.3/work")];
        let m = made(w, vec![agent.clone(), server], zellij_shows);
        let kid = stopped(w, &m, &proj, "conv-1", "Fix the list", "fixer");
        OPENED.lock().unwrap().clear();
        Over {
            w,
            m,
            kid,
            proj,
            pid,
            agent,
            _in_use,
        }
    }

    /// The deck looks: its row of the session, what Claude Code's list says of it, what its pane shows.
    fn look(&self, over: Value, status: &str, screen: &str) {
        let (w, m, proj) = (self.w, &self.m, &self.proj);
        let line = json!({"pid": self.pid, "sessionId": "conv-1", "status": status, "name": "fixer", "cwd": proj,
            "startedAt": sturnus_base::now() * 1000.0});
        std::fs::create_dir_all(w.p("claude")).unwrap();
        std::fs::write(w.p("claude/1.json"), line.to_string()).unwrap();
        *SHOWN.lock().unwrap() = screen.to_string();
        let mut r = session(json!({
            "id": "claude:conv-1", "name": "fixer", "session": "conv-1", "kept": self.kid, "pid": self.pid, "pid_at": 100.0,
            "transcript": w.p("home/.claude/projects/-p/conv-1.jsonl"), "home": proj, "cwd": proj,
        }));
        r.extend(obj(over));
        m.book.bind(&rows_of(&r), None, 0.0, None).unwrap();
        m.rows.set(vec![r]);
        m.keep.kept_refresh().unwrap();
    }

    /// Where it stands: the stage, and why, in words.
    fn state(&self) -> (String, String) {
        let row = self.m.keep.kept_row(&self.kid).unwrap();
        let x = row.get("moving").cloned().unwrap_or_default();
        (
            x["stage"].as_str().unwrap_or("").to_string(),
            x["why"].as_str().unwrap_or("").to_string(),
        )
    }

    fn start(&self) -> (bool, String) {
        let b = json!({"do": "start", "ids": [self.kid], "model": "opus"});
        act(&self.m, "move", b)
    }

    /// One look of the deck's at what is under way: the keys it pressed, as Zellij was given them.
    fn step(&self) -> Vec<String> {
        let before = self.m.ran.lock().unwrap().len();
        self.m.keep.moves_step().unwrap();
        self.m.ran.lock().unwrap()[before..]
            .iter()
            .filter(|a| a.iter().any(|x| x == "write"))
            .map(|a| a.join(" "))
            .collect()
    }

    /// An agent, PID, that began just now in the pane PANE.
    fn runs(&self, pid: i64, pane: &str) {
        let mut p = proc(pid, 900, sturnus_base::now());
        p.args = ["claude", "--resume", "conv-1"].map(String::from).to_vec();
        p.env = HashMap::from([
            ("STURNUS_NEW".to_string(), "x".to_string()),
            ("STURNUS_SESSION".to_string(), self.kid.clone()),
            ("ZELLIJ_PANE_ID".to_string(), pane.to_string()),
            ("ZELLIJ_SESSION_NAME".to_string(), "work".to_string()),
        ]);
        self.gone(pid);
        self.m.table.0.lock().unwrap().push(p);
    }

    fn gone(&self, pid: i64) {
        self.m.table.0.lock().unwrap().retain(|p| p.pid != pid);
    }

    /// It is under way since AGO, at STAGE: ended from the pane 3, where it stood ON, on with its conversation.
    fn under_way(&self, stage: &str, on: &str, ago: f64) {
        let loc = json!({"mux": "zellij", "session": "work", "pane": "3"});
        let under = json!({"pid": self.pid, "born": 100.0, "on": on, "conv": "conv-1"});
        let (kid, at) = (&self.kid, sturnus_base::now() - ago);
        self.sql(&format!(
            "INSERT OR REPLACE INTO moves (kept, at, now, stage, why, since, loc, under, was)
             VALUES ('{kid}', 1.0, 0, '{stage}', '', {at}, '{loc}', '{under}', '')"
        ));
    }

    /// The person's word on it, as the page they see sends it.
    fn word(&self, what: &str) -> (bool, String) {
        let row = self.m.keep.kept_row(&self.kid).unwrap();
        let asked = row
            .get("moving")
            .map_or(Value::Null, |x| x["asked"].clone());
        act(
            &self.m,
            "move",
            json!({"do": what, "id": self.kid, "asked": asked}),
        )
    }

    fn sql(&self, set: &str) {
        self.m.book.tx(|c| Ok(c.execute(set, [])?)).unwrap();
        self.m.keep.kept_refresh().unwrap();
    }
}

/// Stopped or put away while it is being brought over, between its old process and its new one, or while that still
/// waits: it is not opened again, and takes the model up when the person goes on with it. (Its new terminal was opened a
/// moment later, and it was not put away any more.)
#[test]
fn one_stopped_or_put_away_while_it_is_brought_over_is_not_opened_again() {
    for (what, stage) in [
        ("archive", "ending"),
        ("stop", "ending"),
        ("archive", "starting"),
        ("archive", "wait"),
        ("stop", "wait"),
    ] {
        let w = world();
        let x = Over::new(&w);
        let m = &x.m;
        x.look(json!({}), "idle", AT_REST);
        assert!(x.start().0);
        if stage != "wait" {
            x.under_way(stage, "alone", 30.0);
        }
        assert_eq!(x.state().0, stage);
        let done = act(m, "kept", json!({"id": x.kid, "do": what}));
        assert_eq!(done, (true, String::new()), "{what}, {stage}");
        assert_eq!(*m.ended.lock().unwrap(), [x.pid], "{what}, {stage}");
        // (nothing of it is left to go on with, before the deck has even seen the process gone)
        assert_eq!(x.state().0, "", "{what}, {stage}");
        m.rows.set(vec![]);
        m.keep.kept_refresh().unwrap();
        assert!(x.step().is_empty());
        assert!(OPENED.lock().unwrap().is_empty(), "{what}, {stage}");
        assert_eq!(x.state().0, "", "{what}, {stage}");
        let archived = &m.book.get(&x.kid).unwrap().unwrap()["archived"];
        assert_eq!(!archived.is_null(), what == "archive", "{stage}");
        let (ok, said) = line(m.keep.launch(&x.kid, "", "", "", false));
        assert!(ok, "{what}, {stage}: {said}");
        let ran = m.ran.lock().unwrap();
        let tab = ran.iter().rfind(|a| a.iter().any(|x| x == "new-tab"));
        let layout = std::fs::read_to_string(tab.unwrap().last().unwrap()).unwrap();
        assert!(
            layout.contains(r#""--model" "opus""#),
            "{what}, {stage}: {layout}"
        );
    }
}

#[test]
fn a_running_session_is_brought_over_in_its_pane_when_its_turn_is_over() {
    let w = world();
    let x = Over::new(&w);
    let (m, kid, pid, agent) = (&x.m, x.kid.clone(), x.pid, x.agent.clone());
    let look = |over: Value, status: &str, screen: &str| x.look(over, status, screen);
    let state = || x.state();
    let empty = AT_REST;
    look(json!({"state": "working"}), "busy", empty);
    assert_eq!(x.start(), (true, "1 条开始换".into()));
    // each thing that is waited for, and said
    for (over, status, screen, why) in [
        (json!({"state": "working"}), "busy", empty, "等它这一轮做完"),
        (
            json!({}),
            "shell",
            empty,
            "它启动的命令或子 agent 还在后台跑",
        ),
        // (a sub-agent of its own at work, which Claude Code's list says nothing of; one left on for a day)
        (
            json!({"busy_back": true}),
            "idle",
            empty,
            "它启动的命令或子 agent 还在后台跑",
        ),
        (
            json!({"stale": true, "jobs": [{"id": "b1"}]}),
            "idle",
            empty,
            "它启动的命令或子 agent 还在后台跑",
        ),
        // (it waits for the answer of a session it started, and a command of its own goes on as well; or a run of its own
        // without a window, which only the deck's word tells of)
        (
            json!({"busy_back": true, "awaits": ["k-other"], "awaits_only": true, "jobs": [{"id": "b1"}]}),
            "idle",
            empty,
            "它启动的命令或子 agent 还在后台跑",
        ),
        (
            json!({"busy_back": true, "awaits": ["k-other"]}),
            "idle",
            empty,
            "它启动的命令或子 agent 还在后台跑",
        ),
        (
            json!({"state": "waiting", "prompting": true}),
            "permission",
            empty,
            "它停在一个提示上，等你回答",
        ),
        (json!({}), "permission", empty, "它停在一个提示上，等你回答"),
        (
            json!({}),
            "idle",
            "────\n❯\u{a0}half a sent\n────",
            "输入框里有没发出的字，先发出或删掉",
        ),
        (
            json!({}),
            "idle",
            "Pick a theme",
            "看不到它的输入框（可能开着菜单）",
        ),
    ] {
        look(over.clone(), status, screen);
        m.keep.moves_step().unwrap();
        assert_eq!(state(), ("wait".into(), why.into()), "{over} {status}");
        assert!(m.ended.lock().unwrap().is_empty());
    }
    // (a command that began since the deck last looked, of which Claude Code's list says nothing yet)
    look(json!({}), "idle", empty);
    m.table.0.lock().unwrap().push(shell_of(pid, 77_001));
    m.keep.moves_step().unwrap();
    assert_eq!(state().1, "它启动的命令或子 agent 还在后台跑");
    assert!(m.ended.lock().unwrap().is_empty());
    m.table.0.lock().unwrap().retain(|p| p.pid != 77_001);
    // (nor of a sub-agent begun since then, which has no process of its own)
    let conv = w.dir.join("home/.claude/projects/-p/conv-1.jsonl");
    let talk = std::fs::read_to_string(&conv).unwrap();
    let subs = conv.with_extension("").join("subagents");
    std::fs::create_dir_all(&subs).unwrap();
    let now = iso(sturnus_base::now());
    let launch = json!({"type": "user", "timestamp": now, "toolUseResult": {"isAsync": true, "agentId": "abc123"},
        "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "begun"}]}});
    std::fs::write(&conv, format!("{talk}{launch}\n")).unwrap();
    std::fs::write(
        subs.join("agent-abc123.meta.json"),
        r#"{"agentType": "worker", "description": "read"}"#,
    )
    .unwrap();
    let first =
        json!({"type": "user", "timestamp": now, "message": {"role": "user", "content": "read"}});
    std::fs::write(subs.join("agent-abc123.jsonl"), format!("{first}\n")).unwrap();
    m.keep.moves_step().unwrap();
    assert_eq!(state().1, "它启动的命令或子 agent 还在后台跑");
    assert!(m.ended.lock().unwrap().is_empty());
    std::fs::remove_dir_all(&subs).unwrap();
    std::fs::write(&conv, talk).unwrap();
    // at rest: ended, and gone on with in the pane it had, by its name, on the new model. (One that only waits for the
    // answer of a session it started is: that one does not end with it, and the answer finds it where it goes on)
    look(
        json!({"busy_back": true, "awaits": ["k-other"], "awaits_only": true}),
        "idle",
        empty,
    );
    m.keep.moves_step().unwrap();
    assert_eq!(*m.ended.lock().unwrap(), [pid]);
    let argv = OPENED.lock().unwrap().clone();
    assert_eq!(
        argv[..5],
        ["zellij", "--session", "work", "action", "new-pane"]
    );
    assert!(
        argv.contains(&"--close-replaced-pane".to_string()),
        "{argv:?}"
    );
    assert!(argv.contains(&"AMAIL_NAME=fixer".to_string()), "{argv:?}");
    let from = argv.iter().position(|x| x == "claude").unwrap();
    assert_eq!(
        argv[from..].join(" "),
        "claude --resume conv-1 --name fixer --model opus"
    );
    assert_eq!(state().0, "starting");
    // it asks how to go on: with all of it
    m.rows.set(vec![]);
    let asks = "────\n Resume this conversation?\n\n ❯ 1. Resume: keep working in the saved conversation\n   2. Start a new conversation\n\n Enter to confirm";
    *SHOWN.lock().unwrap() = asks.into();
    assert!(x.step().is_empty(), "no agent runs there yet");
    x.runs(950, "9");
    assert_eq!(
        x.step(),
        ["zellij --session work action write --pane-id 9 -- 13"]
    );
    assert_eq!(state().0, "starting");
    // up
    look(
        json!({"pid": 950, "pid_at": sturnus_base::now(), "loc": {"mux": "zellij", "session": "work", "pane": "9"}}),
        "idle",
        empty,
    );
    m.keep.moves_step().unwrap();
    assert_eq!(state(), ("up".into(), String::new()));
    // (a page that is behind offers "now" for it yet: it has work of its own again, and is left at it)
    let late = x.word("now");
    assert_eq!((late.0, state().0), (false, "up".into()));
    // (until it answers its row says what it was given: what it answered with last is still the old model)
    let given = || m.keep.kept_row(&kid).unwrap().get("next").cloned();
    assert_eq!(given(), Some(json!({"model": "opus", "effort": ""})));
    let replied = |at: f64| {
        let set = "UPDATE kept SET replied = ? WHERE id = ?";
        m.book
            .tx(|c| Ok(c.execute(set, rusqlite::params![at, kid])?))
            .unwrap();
        m.keep.kept_refresh().unwrap();
    };
    replied(sturnus_base::now() + 1.0);
    assert_eq!(given(), None);
    replied(0.0);
    assert!(
        m.rows
            .notes()
            .contains(&"「Fix the list」已经换好，接着原来的对话".to_string()),
        "{:?}",
        m.rows.notes()
    );
    // told to change now: its turn is not waited for, an unsent draft still is
    m.table.0.lock().unwrap().push(agent);
    look(
        json!({"state": "working"}),
        "busy",
        "────\n❯\u{a0}half\n────",
    );
    act(
        m,
        "move",
        json!({"do": "start", "ids": [kid], "model": "fable", "now": true}),
    );
    m.keep.moves_step().unwrap();
    assert_eq!(state().1, "输入框里有没发出的字，先发出或删掉");
    // and left as it is after all
    assert!(x.word("drop").0);
    // (on the one it was brought over to and has not answered with yet)
    let was = json!({"model": "opus", "effort": ""});
    assert_eq!(
        (state(), given()),
        ((String::new(), String::new()), Some(was))
    );
    assert_eq!(m.ended.lock().unwrap().len(), 1);
}

/// What is under way when the deck is started anew, when the person starts the agent again by hand meanwhile, and what
/// the agent asks as it comes up.
#[test]
fn a_session_under_way_is_ended_once_answered_once_and_not_lost() {
    let w = world();
    let x = Over::new(&w);
    let m = &x.m;
    x.look(json!({}), "idle", AT_REST);
    x.start();
    // the person started it again in its pane since the deck last looked: what would be ended is not what was looked at
    x.look(json!({"pid": 777, "pid_at": 90.0}), "idle", AT_REST);
    x.step();
    assert_eq!(x.state(), ("wait".into(), "它刚启动，等它起来".into()));
    assert!(m.ended.lock().unwrap().is_empty() && OPENED.lock().unwrap().is_empty());

    // under way it is not begun a second time, and goes on under a deck started anew: in the pane it had, over what
    // stood there; one that runs after all, or whose pane has another agent in it, is looked at anew
    x.under_way("ending", "alone", 1.0);
    assert_eq!(x.start(), (false, "1 条换不了".into()));
    assert_eq!(x.state(), ("ending".into(), String::new()));
    m.rows.set(vec![]);
    x.under_way("ending", "alone", 30.0);
    x.step();
    assert_eq!(x.state().0, "wait", "its process is there yet");
    x.gone(x.pid);
    assert!(OPENED.lock().unwrap().is_empty());
    // (its pane has something else in it by now, an agent or any program: that is left alone, and it goes on in a tab
    // of its own)
    let tabs = || {
        let ran = m.ran.lock().unwrap();
        let word = |a: &&Vec<String>| a.get(4).is_some_and(|w| w == "new-tab");
        ran.iter().filter(word).count()
    };
    for (n, agent) in [true, false].into_iter().enumerate() {
        m.rows.launched.lock().unwrap().clear();
        if agent {
            x.runs(951, "3");
            let mut ps = m.table.0.lock().unwrap();
            let theirs = ps.iter_mut().find(|p| p.pid == 951).unwrap();
            theirs.args = vec!["claude".into()];
        }
        TAKEN.store(!agent, Ordering::SeqCst);
        x.under_way("ending", "alone", 30.0);
        x.step();
        x.gone(951);
        TAKEN.store(false, Ordering::SeqCst);
        assert_eq!((x.state().0, tabs()), ("starting".into(), n + 1), "{agent}");
        assert!(OPENED.lock().unwrap().is_empty(), "{agent}");
    }
    for (on, how) in [
        ("alone", "--close-replaced-pane"),
        ("shell", "--close-on-exit"),
    ] {
        m.rows.launched.lock().unwrap().clear();
        OPENED.lock().unwrap().clear();
        x.under_way("ending", on, 1.0);
        x.step();
        assert!(OPENED.lock().unwrap().is_empty(), "it is given its time");
        x.under_way("ending", on, 30.0);
        x.step();
        assert!(OPENED.lock().unwrap().contains(&how.to_string()), "{on}");
        assert_eq!(x.state().0, "starting");
    }
    // (begun, and the deck ended before it saw where: it is not begun again)
    OPENED.lock().unwrap().clear();
    x.under_way("starting", "alone", 30.0);
    x.step();
    assert!(OPENED.lock().unwrap().is_empty());
    // (its conversation is no longer on disk: it is not begun anew without it)
    let file = w.p("home/.claude/projects/-p/conv-1.jsonl");
    std::fs::rename(&file, w.p("aside")).unwrap();
    x.under_way("ending", "alone", 30.0);
    x.step();
    std::fs::rename(w.p("aside"), &file).unwrap();
    assert!(OPENED.lock().unwrap().is_empty());
    assert_eq!(x.state().0, "failed");
    m.table.0.lock().unwrap().push(x.agent.clone());
    x.look(json!({}), "idle", AT_REST);
    x.under_way("ending", "alone", 30.0);
    x.step();
    assert_eq!(x.state().0, "wait");

    // it asks how to go on, with the summary marked: the mark is brought to all of the conversation, then Enter, once,
    // though the question is still on the screen; and what stays unanswered is the person's
    let asks = |a: &str, b: &str| {
        format!(
            "────\n Resume this conversation?\n\n{a}. Resume from summary (recommended)\n{b}. Resume full session as-is\n"
        )
    };
    m.rows.set(vec![]);
    x.under_way("starting", "", 1.0);
    x.runs(951, "3");
    let shows = |screen: String| *SHOWN.lock().unwrap() = screen;
    shows(asks(" ❯ 1", "   2"));
    let key = |k: &str| {
        vec![format!(
            "zellij --session work action write --pane-id 3 -- {k}"
        )]
    };
    assert_eq!(x.step(), key("27 91 66"));
    shows(asks("   1", " ❯ 2"));
    assert_eq!(x.step(), key("13"));
    assert_eq!((x.step(), x.step()), (vec![], vec![]));
    // (nor by a deck started anew: what was pressed is kept)
    let agents = m.table.0.lock().unwrap().clone();
    let anew = made(&w, agents, zellij_shows);
    anew.keep.kept_refresh().unwrap();
    anew.keep.moves_step().unwrap();
    let ran = anew.ran.lock().unwrap().clone();
    assert!(!ran.iter().flatten().any(|a| a == "write"), "{ran:?}");
    x.sql("UPDATE moves SET since = since - 200");
    assert!(x.step().is_empty());
    assert_eq!(
        x.state(),
        (
            "failed".into(),
            "Claude Code 在问怎么接着做，去它的终端选一下".into()
        )
    );
    // (a mark that does not move is not followed for ever)
    x.under_way("starting", "", 1.0);
    shows(asks(" ❯ 1", "   2"));
    let look = |_| {
        let n = x.step().len();
        assert!(x.step().is_empty(), "each is given its time");
        x.sql("UPDATE moves SET under = json_set(under, '$.pressed', 1.0)");
        n
    };
    let pressed: usize = (0..20).map(look).sum();
    assert_eq!(pressed, 6);

    // another agent's screen that shows this question asks nothing
    x.sql("UPDATE segs SET kind = 'codex'");
    x.sql("UPDATE kept SET kind = 'codex'");
    assert_eq!(m.keep.kept_row(&x.kid).unwrap()["kind"], "codex");
    x.under_way("starting", "", 1.0);
    shows(asks("   1", " ❯ 2"));
    assert!(x.step().is_empty());
    x.under_way("starting", "", 200.0);
    assert!(x.step().is_empty());
    assert_eq!(
        x.state(),
        ("failed".into(), "两分钟了还没起来，去它的终端看看".into())
    );

    // a deck to try things on, given a copy of the record, presses nothing and starts nothing
    x.sql("UPDATE segs SET kind = 'claude'");
    x.sql("UPDATE kept SET kind = 'claude'");
    OPENED.lock().unwrap().clear();
    // SAFETY: the test holds the file's lock, and no thread of it reads the environment meanwhile.
    unsafe { std::env::set_var("STURNUS_DRY", "1") };
    for stage in ["ending", "starting"] {
        x.under_way(stage, "alone", 30.0);
        assert!(x.step().is_empty() && OPENED.lock().unwrap().is_empty());
        assert_eq!(x.state().0, "failed", "{stage}");
    }

    // one that waits and is deleted meanwhile waits no longer
    let waits = || {
        let all = |c: &rusqlite::Connection| {
            Ok(c.query_row("SELECT COUNT(*) FROM moves", [], |r| r.get::<_, i64>(0))?)
        };
        m.book.read(all).unwrap()
    };
    x.under_way("wait", "busy", 1.0);
    x.step();
    assert_eq!(waits(), 1);
    x.sql(&format!("DELETE FROM kept WHERE id = '{}'", x.kid));
    x.step();
    assert_eq!(waits(), 0);
}

/// Which conversation is gone on with, what the person does while the deck looks, and what is not to be lost.
#[test]
fn only_the_conversation_it_is_on_is_gone_on_with_and_what_the_person_did_last_counts() {
    let w = world();
    let x = Over::new(&w);
    let m = &x.m;
    let ended = || m.ended.lock().unwrap().len();
    let opened = || OPENED.lock().unwrap().clone();
    // words of the person's below an empty line, or under a mark they typed, are waited for as any
    for draft in [
        "answer\n──────\n❯ \n\n  not sent yet\n──────\n  footer",
        "answer\n──────\n❯ as you wrote:\n  > \n──────\n  footer",
    ] {
        x.look(json!({}), "idle", draft);
        x.start();
        x.step();
        assert_eq!(x.state().1, "输入框里有没发出的字，先发出或删掉");
        // (nor are they sent with a command of the deck's)
        let sent = act(
            m,
            "type",
            json!({"id": "claude:conv-1", "text": "/model opus", "enter": true, "clear": true}),
        );
        assert_eq!(sent, (false, "输入框里有没发出的字，先发出或删掉".into()));
    }
    // a conversation the record does not have yet is waited for
    // (put into the record alone: the deck's next look would write the live one in again)
    let named = |conv: &str| {
        let set = format!("UPDATE segs SET conv = '{conv}'");
        m.book.tx(|c| Ok(c.execute(&set, [])?)).unwrap();
    };
    x.look(json!({}), "idle", AT_REST);
    x.start();
    named("conv-0");
    x.step();
    assert_eq!(
        x.state(),
        ("wait".into(), "它刚换了一条对话，等记下来".into())
    );
    m.rows.set(vec![]);
    x.sql("DELETE FROM segs WHERE conv = 'conv-1'");
    named("conv-1");
    // taken back while its screen is read: the row is not written again, and nothing is ended
    x.look(json!({}), "idle", AT_REST);
    x.start();
    let (keep, kid) = (m.keep.clone(), x.kid.clone());
    let asked = m.keep.kept_row(&kid).unwrap()["moving"]["asked"].clone();
    *MEANWHILE.lock().unwrap() = Some(Box::new(move || {
        let back = obj(json!({"do": "drop", "id": kid, "asked": asked}));
        assert!(keep.act("move", &back).unwrap().0);
    }));
    x.step();
    assert!(MEANWHILE.lock().unwrap().is_none());
    assert_eq!((x.state().0, ended()), (String::new(), 0));
    // begun, and Zellij does not say where: begun once
    x.start();
    UNLISTED.store(true, Ordering::SeqCst);
    x.step();
    UNLISTED.store(false, Ordering::SeqCst);
    let ran = m.ran.lock().unwrap().clone();
    let begun = ran
        .iter()
        .flatten()
        .filter(|a| ["new-pane", "new-tab"].contains(&a.as_str()))
        .count();
    assert_eq!((x.state().0, ended(), begun), ("starting".into(), 1, 1));
    // another conversation than its own comes up: that is not it
    x.runs(950, "9");
    let at = sturnus_base::now();
    let mark = |a: &String| a.strip_prefix("STURNUS_NEW=").map(String::from);
    let mark = opened().iter().find_map(mark).unwrap();
    let loc = json!({"mux": "zellij", "session": "work", "pane": "9"});
    x.look(
        json!({"id": "claude:conv-9", "session": "conv-9", "transcript": "", "mark": mark, "want": x.kid, "pid": 950, "pid_at": at, "loc": loc}),
        "idle",
        AT_REST,
    );
    x.step();
    assert_eq!(x.state().0, "starting");
    x.sql("UPDATE moves SET since = since - 200");
    x.step();
    assert_eq!(
        x.state(),
        (
            "failed".into(),
            "它起来了，但接的不是原来那条对话，去它的终端看看".into()
        )
    );
}

/// What changes while the deck looks for the last time, after its first look found it at rest: nothing is ended, and
/// what is waited for is said.
#[test]
fn a_session_is_looked_at_once_more_right_before_it_is_ended() {
    let w = world();
    let x = Over::new(&w);
    let says = |k: &'static str, v: &'static str| -> Box<dyn FnOnce() + Send> {
        let f = w.p("claude/1.json");
        Box::new(move || {
            let mut e: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
            e[k] = json!(v);
            std::fs::write(&f, e.to_string()).unwrap();
        })
    };
    let types: Box<dyn FnOnce() + Send> =
        Box::new(|| *SHOWN.lock().unwrap() = AT_REST.replace("❯\u{a0}", "❯\u{a0}one more"));
    for (change, why) in [
        (says("sessionId", "conv-2"), "它刚换了一条对话，等记下来"),
        (says("status", "busy"), "等它这一轮做完"),
        (says("status", "permission"), "它停在一个提示上，等你回答"),
        (types, "输入框里有没发出的字，先发出或删掉"),
    ] {
        x.look(json!({}), "idle", AT_REST);
        assert!(x.start().0);
        LOOKS.store(1, Ordering::SeqCst);
        *MEANWHILE.lock().unwrap() = Some(change);
        x.step();
        assert!(MEANWHILE.lock().unwrap().is_none(), "{why}");
        assert_eq!(x.state(), ("wait".into(), why.into()));
        assert!(x.m.ended.lock().unwrap().is_empty() && OPENED.lock().unwrap().is_empty());
        assert!(x.word("drop").0);
    }
    // (nothing changed: it is)
    x.look(json!({}), "idle", AT_REST);
    x.start();
    x.step();
    assert_eq!(x.m.ended.lock().unwrap().len(), 1);
}

/// A click on a page that is behind is of the asking that page shows, and of no other.
#[test]
fn a_late_click_reaches_no_other_asking() {
    let w = world();
    let x = Over::new(&w);
    let m = &x.m;
    x.look(json!({"state": "working"}), "busy", AT_REST);
    let asked = || m.keep.kept_row(&x.kid).unwrap()["moving"]["asked"].clone();
    x.start();
    let first = asked();
    assert!(x.word("drop").0);
    x.start();
    assert_ne!(asked(), first);
    for b in [
        json!({"do": "now", "id": x.kid, "asked": first}),
        json!({"do": "drop", "id": x.kid, "asked": first}),
        json!({"do": "now", "id": x.kid}),
    ] {
        assert!(!act(m, "move", b.clone()).0, "{b}");
        let row = m.keep.kept_row(&x.kid).unwrap();
        assert_eq!(row["moving"]["now"], json!(false), "{b}");
    }
    assert!(x.word("now").0);
    assert_eq!(
        m.keep.kept_row(&x.kid).unwrap()["moving"]["now"],
        json!(true)
    );
}

/// Whatever Zellij answers when it is asked for the pane, one conversation is not given two agents.
#[test]
fn one_conversation_is_begun_once_whatever_is_answered() {
    let asked = |m: &Made| {
        let ran = m.ran.lock().unwrap();
        let of = |word: &str| {
            let is = |a: &&Vec<String>| a.get(4).is_some_and(|w| w == word);
            ran.iter().filter(is).count()
        };
        (of("new-pane"), of("new-tab"))
    };
    let late = Ran::new(1, "", "Command '['zellij']' timed out after 10 seconds");
    for (said, bare) in [
        (Some(late.clone()), false),
        (Some(late), true),
        (None, true),
    ] {
        let w = world();
        let x = Over::new(&w);
        let m = &x.m;
        x.look(json!({}), "idle", AT_REST);
        *NEW_PANE.lock().unwrap() = said;
        NO_COMMAND.store(bare, Ordering::SeqCst);
        assert!(x.start().0);
        x.step();
        *NEW_PANE.lock().unwrap() = None;
        NO_COMMAND.store(false, Ordering::SeqCst);
        assert_eq!(x.state(), ("starting".into(), String::new()));
        assert_eq!(asked(m), (1, 0));
        // (nor by the person's 继续 meanwhile, on a page that is behind or under a deck started anew)
        m.rows.set(vec![]);
        m.rows.launched.lock().unwrap().clear();
        m.keep.kept_refresh().unwrap();
        let again = answer(m.keep.launch(&x.kid, "", "", "", false));
        assert_eq!(again, (false, json!("它正在换模型，等它接着开起来")));
        assert_eq!(asked(m), (1, 0));
    }
    // (the person went on with it by hand while the deck was started anew, and its list does not have it yet)
    let w = world();
    let x = Over::new(&w);
    let mut hand = proc(960, 1, sturnus_base::now());
    hand.args = ["claude", "--resume", "conv-1"].map(String::from).to_vec();
    x.look(json!({"state": "working"}), "busy", AT_REST);
    assert!(x.start().0);
    x.m.rows.set(vec![]);
    x.gone(x.pid);
    x.m.table.0.lock().unwrap().push(hand);
    x.under_way("ending", "alone", 30.0);
    x.step();
    assert_eq!((x.state().0, asked(&x.m)), ("wait".into(), (0, 0)));
}

/// Of two askings the second counts: the same model means the one it is on, not one it was given before; and taken
/// back, what it was still to change to from the one before holds again.
#[test]
fn what_it_was_given_before_comes_back_only_when_the_new_asking_is_taken_back() {
    let w = world();
    let x = Over::new(&w);
    let given = || x.m.keep.kept_row(&x.kid).unwrap().get("next").cloned();
    let ask = |model: &str| {
        let b = json!({"do": "start", "ids": [x.kid], "model": model});
        assert!(act(&x.m, "move", b).0, "{model}");
    };
    // (brought over to haiku, and not answered since)
    x.look(json!({"state": "working"}), "busy", AT_REST);
    ask("haiku");
    x.sql("UPDATE moves SET stage = 'up'");
    let haiku = Some(json!({"model": "haiku", "effort": ""}));
    ask("opus");
    ask("fable");
    assert!(x.word("drop").0);
    assert_eq!(given(), haiku);
    // (answered since: it is on haiku by its conversation. The same model asked for revives nothing)
    x.sql("UPDATE kept SET replied = 4000000000");
    ask("");
    x.sql("UPDATE kept SET replied = 0");
    assert_eq!(given(), None);
    x.look(json!({}), "idle", AT_REST);
    x.step();
    let argv = OPENED.lock().unwrap().join(" ");
    assert!(
        argv.ends_with("claude --resume conv-1 --name fixer"),
        "{argv}"
    );
}

/// The person went back to an earlier of its conversations: that one is gone on with, not the record's last.
#[test]
fn an_earlier_conversation_the_person_went_back_to_is_the_one_gone_on_with() {
    let w = world();
    let x = Over::new(&w);
    let last = w.p("home/.claude/projects/-p/conv-2.jsonl");
    let line = json!({"type": "user", "sessionId": "conv-2", "cwd": x.proj});
    std::fs::write(&last, line.to_string()).unwrap();
    x.m.book
        .tx(|c| {
            Book::_seg(
                c,
                &x.kid,
                "claude",
                "conv-2",
                &last,
                1_800_000_000.0,
                "clear",
            )
        })
        .unwrap();
    x.look(json!({}), "idle", AT_REST);
    assert!(x.start().0);
    x.step();
    assert_eq!(x.state().0, "starting");
    let argv = OPENED.lock().unwrap().join(" ");
    assert!(argv.contains(" --resume conv-1 "), "{argv}");
}

#[test]
fn an_agent_is_brought_up_to_date_by_its_own_command() {
    let w = world();
    let exe = w.p("agent");
    let script =
        "#!/bin/sh\necho \"asked: $*\"\nprintf '\\033[32mdone\\033[0m\\n'\nexit \"${EXIT:-0}\"\n";
    // (a new file each time: macOS ends a program written over where it lies, once that file was run)
    let put = |script: &str| {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::remove_file(&exe);
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    put(script);
    assert_eq!(kept::update(&exe), (true, "asked: update\ndone".into()));
    put(&script.replace("${EXIT:-0}", "3"));
    assert!(!kept::update(&exe).0);
    let (ok, said) = kept::update(&w.p("none"));
    assert!(!ok && !said.is_empty(), "{said}");
    // (what it leaves running holds its output: its end is not waited for)
    put("#!/bin/sh\necho \"on\"\nsleep 20 &\n");
    let from = std::time::Instant::now();
    assert_eq!(kept::update(&exe), (true, "on".into()));
    assert!(from.elapsed().as_secs() < 10, "{:?}", from.elapsed());
    // (a deck to try things on updates nothing)
    let m = made(&w, vec![], nothing);
    assert_eq!(
        act(&m, "agents", json!({"do": "update", "kind": "claude"})),
        (false, "（试用）这里不会真的更新".into())
    );
    let page = m.keep.agents_page();
    assert_eq!((&page["ok"], &page["old"]), (&json!(true), &json!([])));
}

/// What the sessions it starts by itself run on is given to the program of a session: in its environment to Claude
/// Code, on its command line to Codex, to one that begins and to one gone on with, as the nearest place says; a terminal
/// without an agent is given none.
#[test]
fn a_session_is_begun_with_what_its_sub_agents_run_on() {
    let w = world();
    let file = w.dir.join("state/sessions.db");
    let m = made_with(&file, vec![], tmux_opens, |book| {
        let of = sturnus_deck::accounts::Accounts::with(
            book,
            "",
            Arc::new(|_: &str| None),
            Arc::new(|_job| {}),
        );
        of.st().latest = obj(json!({"claude": "2.1.357", "codex": "0.173.0"}));
        Arc::new(of)
    });
    let (_, app, _, space, _) = garden(&w, &m);
    let set = |b: Value| assert!(act(&m, "agents", b).0);
    let subs = json!({"claude": {"model": "opus", "effort": "high"}, "codex": {"effort": "low"}});
    set(json!({"do": "subs", "rule": subs}));
    set(json!({"do": "subs", "rule": {"claude": {"model": "sonnet"}}, "space": space}));
    set(json!({"do": "review", "rule": {"by": {"kind": "codex", "model": "gpt-6.2-sol"}}}));
    // (the environment it is opened with, the marks of the start aside; its command)
    let begun = || {
        let all = opened(&m.ran);
        let env = all.windows(2).filter(|w| w[0] == "-e").map(|w| &w[1]);
        let env: Vec<&str> = env
            .filter(|v| v.starts_with("CLAUDE_CODE_"))
            .map(String::as_str)
            .collect();
        m.rows.launched.lock().unwrap().clear();
        (env.join(" "), runs(&m).join(" "))
    };
    let new = |kind: &str, cwd: &str| {
        let form = json!({"kind": kind, "cwd": cwd, "group": "tmux:work", "prompt": "go"});
        let (ok, r) = answer(m.keep.new_session(&obj(form)));
        assert!(ok, "{r}");
        begun()
    };
    let effort = "CLAUDE_CODE_SUBAGENT_EFFORT=high";
    let codex =
        "-c agents.default_subagent_reasoning_effort=\"low\" -c review_model=\"gpt-6.2-sol\"";
    let there = format!("CLAUDE_CODE_SUBAGENT_MODEL=sonnet {effort}");
    let other = w.folder("home/other");
    assert_eq!(new("claude", &app), (there.clone(), "claude go".into()));
    assert_eq!(
        new("claude", &other),
        (
            format!("CLAUDE_CODE_SUBAGENT_MODEL=opus {effort}"),
            "claude go".into()
        )
    );
    assert_eq!(
        new("codex", &app),
        (String::new(), format!("codex {codex} go"))
    );
    let shell = json!({"kind": "shell", "cwd": app, "group": "tmux:work"});
    let (ok, r) = answer(m.keep.new_session(&obj(shell)));
    assert!(ok, "{r}");
    assert_eq!(begun().0, "");
    let kid = stopped(&w, &m, &app, "conv-1", "Fix the list", "fixer");
    m.keep.kept_refresh().unwrap();
    let go = |kind: &str| {
        let (ok, r) = answer(m.keep.launch(&kid, "", "tmux:work", kind, false));
        assert!(ok, "{r}");
        begun()
    };
    assert_eq!(
        go(""),
        (there, "claude --resume conv-1 --name fixer".into())
    );
    let (env, line) = go("codex");
    assert!(
        env.is_empty() && line.starts_with(&format!("codex {codex}")),
        "{line}"
    );
    // (gone on with where no deck is asked: the same, and nobody is asked for a version when nothing is set)
    let alone = |cfg: &Value, version: &str| {
        let place = |_: &str| Some("/x/claude".to_string());
        let version = |_: &str| version.to_string();
        let how = sturnus_deck::kept::how_alone(&m.book, cfg, &kid, &place, &version);
        how.unwrap().begins.env.join(" ")
    };
    let set_now = m.cfg.all();
    assert_eq!(alone(&set_now, "2.1.357"), go("").0);
    assert_eq!(alone(&set_now, ""), "");
    assert_eq!(alone(&json!({"launch": set_now["launch"]}), "2.1.357"), "");
    // (another program started for it than the one whose version is known: it has the rules in words alone)
    let wrapped = json!({"launch": {"claude": ["/none/wrapped", "--fast"]}});
    m.cfg.set(obj(wrapped)).unwrap();
    assert_eq!(alone(&m.cfg.all(), "2.1.357"), "");
    assert_eq!(
        new("claude", &app),
        (String::new(), "/none/wrapped --fast go".into())
    );
}

/// Of several projects made one with another, each with a rule of its own, one holds: the same on the page, in what a
/// session is begun with, and in what it is told, whichever of their folders it is in.
#[test]
fn of_projects_made_one_the_page_shows_the_rule_a_session_goes_by() {
    use sturnus_deck::prefs::{Near, in_line, tell};
    let w = world();
    let _no_temp = NoTemp::new();
    let file = w.dir.join("state/sessions.db");
    let m = made_with(&file, vec![], tmux_opens, |book| {
        let none = Arc::new(|_: &str| None);
        let of = sturnus_deck::accounts::Accounts::with(book, "", none, Arc::new(|_job| {}));
        of.st().latest = obj(json!({"codex": "0.173.0"}));
        Arc::new(of)
    });
    let (ws, app, lib, _, record) = garden(&w, &m);
    let more = ["tools", "book"].map(|n| format!("{ws}/{n}"));
    more.iter().for_each(|p| repo(p));
    let all = [&app, &lib, &more[0], &more[1]];
    let id = |p: &str| sturnus_matters::Matters::mid("repo", p);
    for (i, p) in all.iter().enumerate() {
        let kid = stopped(&w, &m, p, &format!("conv-{i}"), "Work", "");
        told(&m, &kid, 500.0 - 100.0 * i as f64, "go on", "");
    }
    record.index(false, None, true, true).unwrap();
    for (i, p) in all.iter().enumerate().skip(1) {
        let rule = json!({"by": {"kind": "codex", "model": format!("gpt-9.{i}")}});
        assert!(
            act(
                &m,
                "agents",
                json!({"do": "review", "rule": rule, "project": id(p)})
            )
            .0
        );
        let into = id(&app);
        assert!(record.set(&id(p), None, None, Some(&into), None).unwrap());
    }
    in_line(&m.cfg, &record).unwrap();
    let page = m.keep.rules_page(&format!("p:{}", id(&app)), "").unwrap();
    let by = page.unwrap()["own"]["review"]["by"]["model"].clone();
    let by = by.as_str().expect("one of them holds").to_string();
    for p in all {
        let form = json!({"kind": "codex", "cwd": p, "group": "tmux:work"});
        let (ok, r) = answer(m.keep.new_session(&obj(form)));
        assert!(ok, "{r}");
        m.rows.launched.lock().unwrap().clear();
        let begun = runs(&m).join(" ");
        assert_eq!(begun, format!("codex -c review_model=\"{by}\""), "{p}");
        let cfg = Config::load().all();
        let words = tell::text(&Near::by_places(&cfg, "", "", &[p]), "claude");
        assert!(words.contains(&by), "{p}: {words}");
    }
}

/// Where a session is started for is said in its environment only where it would be told other rules without: a
/// workspace or a project named for a folder of none, or of another; a workspace the deck's view does not have yet; a
/// name that view has at another place. `sturnus open`, which asks no deck, begins it as the page does.
#[test]
fn a_session_is_told_where_it_is_started_for_where_it_would_not_know() {
    use sturnus_deck::kept::{how_alone, launch_session};
    use sturnus_mail::place::{AT, started};
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, space, record) = garden(&w, &m);
    let other = w.folder("home/other");
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    let a = stopped(&w, &m, &app, "conv-a", "Fix the list", "fixer");
    let b = stopped(&w, &m, &lib, "conv-b", "Read the book", "reader");
    let d = stopped(&w, &m, &lib, "conv-d", "Index the book", "");
    for (i, (kid, words)) in [(&a, "fix"), (&b, "read"), (&d, "index")]
        .iter()
        .enumerate()
    {
        told(&m, kid, 100.0 * i as f64, words, "");
    }
    record.index(false, None, true, true).unwrap();
    // (what the deck wrote last, a moment ago)
    let view = |sessions: Value, spaces: Value| {
        let deck = json!({"at": sturnus_base::now(), "sessions": sessions, "spaces": spaces});
        std::fs::write(w.dir.join("mail/deck.json"), deck.to_string()).unwrap();
    };
    let known = json!({&space: [ws]});
    view(json!({}), known.clone());
    // (what the last terminal has of it, all but the time, and the name it gives; and what that is to be)
    let timeless = |at: &str| at.rsplit_once(',').unwrap().0.to_string();
    let given = || {
        m.rows.launched.lock().unwrap().clear();
        let call = opened(&m.ran);
        let at = call.iter().find(|w| w.starts_with(AT));
        let name = call.iter().find_map(|w| w.strip_prefix("AMAIL_NAME="));
        (at.map(|at| timeless(at)), name.unwrap_or("").to_string())
    };
    let is_for = |matter: &str, space: &str, folder: &str| {
        let name = given().1;
        Some(timeless(&started(matter, space, &name, folder)))
    };
    let new = |more: Value| {
        let mut form = obj(json!({"kind": "claude", "group": "tmux:work"}));
        form.extend(obj(more));
        let (ok, r) = answer(m.keep.new_session(&form));
        assert!(ok, "{r}");
        given().0
    };
    let on = |kid: &str| {
        let (ok, r) = answer(m.keep.launch(kid, "", "tmux:work", "", false));
        assert!(ok, "{r}");
        given().0
    };
    let for_app = json!({"cwd": lib, "matter": mid(&app)});
    assert_eq!(new(for_app.clone()), None, "there are no rules");
    let set = |b: Value| assert!(act(&m, "agents", b).0);
    set(json!({"do": "words", "text": "Words of app.", "project": mid(&app)}));
    set(json!({"do": "words", "text": "Words of the garden.", "space": space}));
    set(
        json!({"do": "set", "kind": "claude", "model": "opus", "effort": "", "project": mid(&app)}),
    );
    // its folder says both, or nobody said either
    assert_eq!(new(json!({"cwd": app})), None);
    let both = json!({"cwd": app, "space": space, "matter": mid(&app)});
    assert_eq!(new(both), None);
    assert_eq!(new(json!({"cwd": other})), None);
    // its folder is in neither, or in another
    let there = new(json!({"cwd": other, "space": space}));
    assert!(there.is_some() && there == is_for("", &space, &other));
    assert_eq!(new(for_app), is_for(&mid(&app), &space, &lib));
    // one gone on with, that the person put on another project; one in its project's folder; and one whose conversation
    // began in another, where it is opened
    for kid in [&b, &d] {
        let to = json!({"id": kid, "do": "place", "to": mid(&app)});
        assert!(act(&m, "kept", to).0);
    }
    m.keep.kept_refresh().unwrap();
    assert_eq!(on(&b), is_for(&mid(&app), &space, &lib));
    assert_eq!(on(&a), None);
    let c = stopped(&w, &m, &app, "conv-c", "Fix it again", "");
    let file = w.p("home/.claude/projects/-p/conv-c.jsonl");
    let said = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, said.replace(&app, &other)).unwrap();
    m.keep.kept_refresh().unwrap();
    assert_eq!(on(&c), is_for(&mid(&app), &space, &other));
    // the same, with no deck asked: one with its conversation, and one that begins anew, on the project's model
    std::fs::remove_file(w.p("home/.claude/projects/-p/conv-d.jsonl")).unwrap();
    m.keep.kept_refresh().unwrap();
    for kid in [&a, &b, &c, &d] {
        let page = (on(kid), runs(&m));
        let cfg = m.cfg.all();
        let how = how_alone(&m.book, &cfg, kid, &|_| None, &|_| String::new()).unwrap();
        let ran = m.ran.clone();
        let run = move |argv: &[String], _: u64, _: Option<&Env>| {
            ran.lock().unwrap().push(argv.to_vec());
            tmux_opens(argv)
        };
        let cache = sturnus_base::paths::cache();
        let none = cache.join("none.wasm");
        let terms = sturnus_terms::setup(Arc::new(|| json!({})), &cache, none, "0.0.0")
            .with_run(Arc::new(run));
        let taken = Default::default();
        m.ran.lock().unwrap().clear();
        let made = launch_session(
            &terms,
            &m.book,
            &cfg,
            kid,
            "",
            "tmux:work",
            "",
            &taken,
            "",
            &how,
        );
        assert!(made.unwrap().is_ok());
        assert_eq!((given().0, runs(&m)), page);
        let anew = kid == &d;
        assert_eq!(page.1.join(" ").contains("--model opus"), anew, "{page:?}");
    }
    // what the session itself would go by says otherwise: the workspace is new, or the name was another's
    view(json!({}), json!({}));
    assert_eq!(new(json!({"cwd": app})), is_for(&mid(&app), &space, &app));
    view(
        json!({"fixer": {"space": "", "matter": mid(&lib), "folder": lib}}),
        known,
    );
    assert_eq!(on(&a), is_for(&mid(&app), &space, &app));
    assert_eq!(given().1, "fixer");
}

/// A deck every agent is there for, by its own reading of them; none is asked for its version.
fn made_with_agents(w: &World) -> Made {
    made_with(
        &w.dir.join("state/sessions.db"),
        vec![],
        tmux_opens,
        |book| {
            Arc::new(sturnus_deck::accounts::Accounts::with(
                book,
                "",
                Arc::new(|name: &str| Some(format!("/none/{name}"))),
                Arc::new(|_job| {}),
            ))
        },
    )
}

/// The page of the rules (`web/rules.js` on the whole page) over what the deck's own code answers. Each step is done here
/// and pressed there: the page is to send what was done here, and is given what the deck answered (tests/rules_page.js
/// says each).
#[test]
fn the_page_of_the_rules_sends_what_the_deck_takes() {
    let Some(node) = page::node() else { return };
    let w = world();
    let _no_temp = NoTemp::new();
    let put = |file: &str, text: &str| {
        let f = w.dir.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, text).unwrap();
        f
    };
    let one = |id: &str, name: &str| json!({"id": id, "name": name});
    let models = [
        one("claude-opus-5-6", "Opus 5.6"),
        one("claude-sonnet-5-5", "Sonnet 5.5"),
    ];
    put("home/.claude/cache/model-catalog/a-cc.json", &json!({"fetchedAt": 1, "catalog": {"config": {"models": models, "provider_alias_targets": {"opus": {"default": "claude-opus-5-6"}}}}}).to_string());
    let efforts = json!([{"effort": "medium"}, {"effort": "high"}, {"effort": "xhigh"}]);
    put("home/.codex/models_cache.json", &json!({"models": [{"slug": "gpt-6.2-sol", "display_name": "gpt-6.2-sol", "visibility": "list", "priority": 1, "supported_reasoning_levels": efforts}]}).to_string());
    let mine = put(
        "home/.claude/CLAUDE.md",
        &format!(
            "# Mine\n\n## Reviews\n\nAll of them by Codex, `gpt-6.2-sol` at effort xhigh, without Fast. At most 3 rounds.\n\n- If it cannot run: `worker-opus`.\n\n## Sub-agents\n\n`worker-sonnet` reads for you.\n\n## {MT}\n\nSay {ST} in plain words.\n"
        ),
    );
    let first = std::fs::read_to_string(&mine).unwrap();
    put(
        "home/.codex/config.toml",
        "model = \"gpt-6.2-sol\"\nreview_model = \"gpt-6.3-astra\"\n",
    );
    let reader = put(
        "home/.claude/agents/reader.md",
        "---\nname: reader\ndescription: Reads a lot, says little.\nmodel: claude-sonnet-5-5\n---\n\nRead only.\n",
    );
    let m = made_with_agents(&w);
    let (ws, app, lib, space, record) = garden(&w, &m);
    put(
        "home/garden/app/AGENTS.md",
        "Tests\n-----\n\nRun `make check`.\n\n## Later\n\nTODO.\n\n## Docs\n\nIn English.\n\n## Later\n\nTODO.\n",
    );
    let dash = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let notes = format!(
        "home/.claude/projects/{}/memory",
        ws.chars().map(dash).collect::<String>()
    );
    put(
        &format!("{notes}/MEMORY.md"),
        "- [Reviews by another maker](reviews.md) — app is reviewed by gpt-6.3-astra\n",
    );
    put(
        &format!("{notes}/reviews.md"),
        "---\nname: reviews\ndescription: app is reviewed by gpt-6.3-astra\nmetadata:\n  type: feedback\n---\n\nEach change of app is reviewed by gpt-6.3-astra.\n",
    );
    for (conv, dir, file) in [("conv-a", &app, "main.py"), ("conv-b", &lib, "util.py")] {
        let one = stopped(&w, &m, dir, conv, "Work", conv);
        told(&m, &one, 100.0, "update it", &format!("Edit({dir}/{file})"));
    }
    record.index(false, None, true, true).unwrap();
    // (the library made one with the app)
    let id = |p: &str| sturnus_matters::Matters::mid("repo", p);
    let (project, also) = (id(&app), id(&lib));
    assert!(record.set(&also, None, None, Some(&project), None).unwrap());
    let places = [String::new(), format!("w:{space}"), format!("p:{project}")];
    let page = |of: &str| m.keep.rules_page(of, "").unwrap().unwrap();
    assert_eq!(page(&format!("p:{also}"))["of"], json!(places[2]));
    assert!(m.keep.rules_page("p:m-none", "").unwrap().is_none());
    let now = || {
        let mut pages: Vec<(String, Value)> =
            places.iter().map(|of| (of.clone(), page(of))).collect();
        pages.push((format!("p:{also}"), page(&format!("p:{also}"))));
        let mut wholes = serde_json::Map::new();
        for p in pages
            .iter()
            .flat_map(|(_, j)| j["pieces"].as_array().unwrap())
        {
            let id = p["id"].as_str().unwrap();
            let whole = m.keep.rules_page("", id).unwrap();
            wholes.insert(id.into(), whole.unwrap());
        }
        json!({"agents": m.keep.agents_page(), "pages": Value::Object(pages.into_iter().collect()), "wholes": wholes})
    };
    let begun = now();
    let steps = std::cell::RefCell::new(vec![]);
    let step = |what: &str, sent: Value| {
        let (ok, r) = answer(m.keep.act(what, &obj(sent.clone())));
        let mut said = match r {
            Value::Object(o) => o,
            msg => obj(json!({"msg": msg})),
        };
        said.insert("ok".into(), json!(ok));
        steps
            .borrow_mut()
            .push(json!({"what": what, "sent": sent, "said": said, "now": now()}));
        ok
    };
    // (everywhere: what the files say made the rule, and then more of it)
    let mut rule = json!({"by": begun["pages"][""]["guess"]["by"], "rounds": 3});
    assert_eq!(
        rule["by"],
        json!({"kind": "codex", "model": "gpt-6.2-sol", "effort": "xhigh", "fast": false})
    );
    assert!(step("agents", json!({"do": "review", "rule": rule})));
    rule["when"] = json!("each");
    assert!(step("agents", json!({"do": "review", "rule": rule})));
    rule["other"] = json!({"kind": "claude"});
    assert!(step("agents", json!({"do": "review", "rule": rule})));
    rule["other"]["model"] = json!("opus");
    assert!(step("agents", json!({"do": "review", "rule": rule})));
    assert!(step(
        "agents",
        json!({"do": "subs", "rule": {"claude": {"model": "opus"}}})
    ));
    assert!(step(
        "agents",
        json!({"do": "set", "kind": "claude", "model": "", "effort": "high"})
    ));
    assert!(step("agents", json!({"do": "words", "text": MT})));
    assert!(step(
        "agents",
        json!({"do": "subs", "rule": {"when": "spare"}, "space": space})
    ));
    // (the project: a part of its own, then the reviewer the wider place names, on another effort)
    let mut own = json!({"rounds": 1});
    assert!(step(
        "agents",
        json!({"do": "review", "rule": own, "project": project})
    ));
    own["by"] = rule["by"].clone();
    assert!(step(
        "agents",
        json!({"do": "review", "rule": own, "project": project})
    ));
    own["by"]["effort"] = json!("high");
    assert!(step(
        "agents",
        json!({"do": "review", "rule": own, "project": project})
    ));
    let there = page(&places[2]);
    assert_eq!(
        (
            &there["holds"]["review"],
            &there["from"]["review"],
            &there["from"]["subs"]
        ),
        (
            &json!({"when": "each", "rounds": 1, "by": own["by"], "other": {"kind": "claude", "model": "opus"}}),
            &json!({"when": "", "rounds": places[2], "by": places[2], "other": ""}),
            &json!({"when": places[1], "claude": "", "claude.model": ""}),
        )
    );
    let piece_at = |of: &str, title: &str| {
        let all = page(of);
        let all = all["pieces"].as_array().unwrap();
        let id = &all.iter().find(|p| p["title"] == title).expect(title)["id"];
        let whole = m
            .keep
            .rules_page("", id.as_str().unwrap())
            .unwrap()
            .unwrap();
        (id.clone(), whole["mark"].clone())
    };
    let piece = |title: &str| piece_at("", title);
    // (two sections of one name that say the same: the first is taken out, then the other changed; both put back)
    let tests = w.dir.join("home/garden/app/AGENTS.md");
    {
        let _used = InUse::new();
        let had = std::fs::read_to_string(&tests).unwrap();
        let (it, mark) = piece_at(&places[2], "Later");
        assert!(step(
            "rules",
            json!({"do": "drop", "piece": it, "mark": mark})
        ));
        let (it, mark) = piece_at(&places[2], "Later");
        assert!(step(
            "rules",
            json!({"do": "write", "piece": it, "mark": mark, "text": "## Later\n\nBy May.\n"})
        ));
        assert!(
            std::fs::read_to_string(&tests)
                .unwrap()
                .ends_with("check`.\n\n## Docs\n\nIn English.\n\n## Later\n\nBy May.\n")
        );
        assert!(step("rules", json!({"do": "undo"})));
        assert!(step("rules", json!({"do": "undo"})));
        assert_eq!(std::fs::read_to_string(&tests).unwrap(), had);
    }
    // (the files: a trial changes none; else one is changed where it stands, unless it was written since, and put back)
    let (it, mark) = piece("Reviews");
    let write =
        json!({"do": "write", "piece": it, "mark": mark, "text": "## Reviews\n\nBy nobody.\n"});
    assert!(!step("rules", write.clone()));
    let read = |f: &Path| std::fs::read_to_string(f).unwrap();
    assert_eq!(read(&mine), first);
    {
        let _used = InUse::new();
        let (ok, said) = act(
            &m,
            "rules",
            json!({"do": "write", "piece": it, "mark": "0", "text": "x"}),
        );
        assert!(!ok && said.contains("刚被别处改过"), "{said}");
        assert!(step("rules", write));
        let changed = read(&mine);
        assert!(
            changed.starts_with("# Mine\n\n## Reviews\n\nBy nobody.\n"),
            "{changed}"
        );
        assert!(changed.ends_with(&first[first.find("## Sub-agents").unwrap()..]));
        let (other, mark) = piece("Sub-agents");
        assert!(step(
            "rules",
            json!({"do": "write", "piece": other, "mark": mark, "text": "## Helpers\n\nNone at all.\n"})
        ));
        assert!(step("rules", json!({"do": "undo"})));
        assert_eq!(read(&mine), changed);
        assert!(step("rules", json!({"do": "undo"})));
        assert_eq!(read(&mine), first);
        let (it, mark) = piece("reader");
        assert!(step(
            "rules",
            json!({"do": "field", "piece": it, "mark": mark, "model": "opus", "effort": ""})
        ));
        assert!(read(&reader).contains("\nmodel: opus\n---\n\nRead only."));
        let (it, mark) = piece("reader");
        assert!(step(
            "rules",
            json!({"do": "field", "piece": it, "mark": mark, "model": "opus", "effort": "high"})
        ));
        assert!(read(&reader).contains("\nmodel: opus\neffort: high\n---\n\nRead only."));
        let (it, mark) = piece(MT);
        assert!(step(
            "rules",
            json!({"do": "drop", "piece": it, "mark": mark})
        ));
        let rest = first[..first.find("## <img").unwrap()].trim_end();
        assert_eq!(read(&mine), format!("{rest}\n"));
    }
    let input = json!({"now": begun, "steps": steps.into_inner(), "space": places[1], "project": places[2], "also": format!("p:{also}"), "raw": [MT, ST]});
    assert_eq!(page::run(&node, "rules_page.js", input), json!("ok"));
}

/// What is typed over a section on the page of the rules goes with that section, however its file changes meanwhile, by
/// the page itself or by somebody else. Where nobody can tell which section it was, or a link leads to another file, it
/// is kept and cannot be saved. Each step is done here and pressed there (tests/rules_draft.js says each).
#[test]
fn what_is_typed_over_a_section_goes_with_it() {
    let Some(node) = page::node() else { return };
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made_with_agents(&w);
    let _used = InUse::new();
    let file = Path::new(&w.folder("home/.claude")).join("CLAUDE.md");
    let same = |body: &str| format!("## Same\n\n{body}\n\n");
    let (todo, tail) = (same("TODO."), "## Tail\n\nEnd.\n");
    let three = format!("{todo}{todo}{todo}{tail}");
    std::fs::write(&file, &three).unwrap();
    let page = || m.keep.rules_page("", "").unwrap().unwrap();
    let now = || {
        let all = page();
        let ids = all["pieces"].as_array().unwrap().iter().map(|p| &p["id"]);
        let whole = |id: &str| m.keep.rules_page("", id).unwrap().unwrap();
        let ids = ids.map(|id| id.as_str().unwrap());
        let wholes: serde_json::Map<String, Value> =
            ids.map(|id| (id.to_string(), whole(id))).collect();
        json!({"agents": m.keep.agents_page(), "pages": {"": all}, "wholes": wholes})
    };
    let begun = now();
    let steps = std::cell::RefCell::new(vec![]);
    let step = |sent: Value| {
        let (ok, r) = answer(m.keep.act("rules", &obj(sent.clone())));
        assert!(ok, "{sent}: {r}");
        let mut said = obj(r);
        said.insert("ok".into(), json!(true));
        steps
            .borrow_mut()
            .push(json!({"what": "rules", "sent": sent, "said": said, "now": now()}));
        std::fs::read_to_string(&file).unwrap()
    };
    // (the section called TITLE that is the Nth of that name, for a change of it)
    let nth = |what: &str, title: &str, n: usize| {
        let all = page();
        let all = all["pieces"].as_array().unwrap().iter();
        let mut all: Vec<&Value> = all.filter(|p| p["title"] == title).collect();
        all.sort_by_key(|p| p["line"].as_i64());
        json!({"do": what, "piece": all[n]["id"], "mark": all[n]["mark"]})
    };
    let drop = |title: &str, n: usize| step(nth("drop", title, n));
    let put = |title: &str, n: usize, text: &str| {
        let mut sent = nth("write", title, n);
        sent["text"] = json!(text);
        step(sent)
    };
    let write =
        |title: &str, n: usize, body: &str| put(title, n, &format!("## {title}\n\n{body}\n"));
    let undo = || step(json!({"do": "undo"}));
    // (the file changed by somebody else; what was read of it a moment ago does not count)
    let outside = |change: &dyn Fn()| {
        change();
        let gone = json!({"do": "drop", "piece": "none"});
        assert!(!answer(m.keep.act("rules", &obj(gone))).0);
        steps.borrow_mut().push(json!({"sent": null, "now": now()}));
    };
    let is = |text: &str| outside(&|| std::fs::write(&file, text).unwrap());

    // three that say the same: the second is being changed, and the first is taken out
    assert_eq!(drop("Same", 0), format!("{todo}{todo}{tail}"));
    let mine = same("Mine.");
    assert_eq!(write("Same", 0, "Mine."), format!("{mine}{todo}{tail}"));
    undo();
    assert_eq!(undo(), three);
    // the first is taken out, the one that is the first by then is being changed, and the other comes back
    drop("Same", 0);
    undo();
    let changed = format!("{todo}{mine}{todo}{tail}");
    assert_eq!(write("Same", 1, "Mine."), changed);
    undo();
    // the first is taken out and comes back, the second is being changed, and the last is taken out: the file is then
    // as it was without the first
    let two_left = drop("Same", 0);
    undo();
    assert_eq!(drop("Same", 2), two_left);
    assert_eq!(write("Same", 1, "Mine."), format!("{todo}{mine}{tail}"));
    undo();
    // the last is being changed, and a block of code is begun in the first that nobody ends: all after it is in that
    is(&three);
    let changed = format!("## Same\n\n```\n\n{todo}{todo}{tail}");
    assert_eq!(write("Same", 0, "```"), changed);
    undo();
    write("Tail", 0, "Mine.");
    // two of one name, the second is being changed: the first is made to say what that says, then goes by another name
    let (one, renamed) = (same("One."), "## Other\n\nOne.\n\n");
    is(&format!("{one}{todo}{tail}"));
    assert_eq!(write("Same", 0, "TODO."), two_left);
    let changed = format!("{renamed}{todo}{tail}");
    assert_eq!(put("Same", 0, "## Other\n\nOne.\n"), changed);
    let changed = format!("{renamed}{mine}{tail}");
    assert_eq!(write("Same", 0, "Mine."), changed);
    // three that begin alike: somebody else takes the first one out
    let [one, two, last] = ["One.", "Two.", "Three."].map(|t| same(&format!("Alike.\n\n{t}")));
    is(&format!("{one}{two}{last}{tail}"));
    is(&format!("{two}{last}{tail}"));
    let changed = format!("{mine}{last}{tail}");
    assert_eq!(write("Same", 0, "Mine."), changed);
    // the same by somebody else with three that say the same: which one it was cannot be told, until it is back
    let later = same("Later.");
    let alike = format!("{later}{later}{later}{tail}");
    is(&alike);
    is(&format!("{later}{later}{tail}"));
    is(&alike);
    let changed = format!("{later}{mine}{later}{tail}");
    assert_eq!(write("Same", 1, "Mine."), changed);
    undo();
    // the second of the three is being changed, and there are two, then one: nor can that one be told by its being left
    is(&format!("{later}{later}{tail}"));
    is(&format!("{later}{tail}"));
    is(&alike);
    assert_eq!(write("Same", 1, "Mine."), changed);
    undo();
    // two of the three are: each stands where it stood while there is such a place, then by itself
    is(&format!("{later}{later}{tail}"));
    is(&format!("{later}{tail}"));
    is(&alike);
    let first = same("Other.");
    let changed = format!("{first}{later}{later}{tail}");
    assert_eq!(write("Same", 0, "Other."), changed);
    let changed = format!("{first}{mine}{later}{tail}");
    assert_eq!(write("Same", 1, "Mine."), changed);
    // the very one that is being changed is taken out, one of that name with other words comes, and it is back
    is(&three);
    is(&format!("{todo}{todo}{todo}"));
    is(&format!("{todo}{todo}{todo}## Tail\n\nOther.\n"));
    is(&three);
    // it is changed, and says again what it said beside another change: it alone says that
    let other = same("Two.");
    is(&format!("{one}{tail}"));
    is(&format!("{other}{tail}"));
    is(&format!("{one}## Tail\n\nOther.\n"));
    let changed = format!("{mine}## Tail\n\nOther.\n");
    assert_eq!(write("Same", 0, "Mine."), changed);
    // but not where that was written over another section from here
    is(&format!("{one}{tail}"));
    is(&format!("{other}{tail}"));
    let changed = format!("{other}## Same\n\nOne.\n");
    assert_eq!(put("Tail", 0, "## Same\n\nOne.\n"), changed);
    is(&format!("{one}{tail}"));
    // a link that leads to another file, one that says the same
    let [a, b] = ["a.md", "b.md"].map(|f| Path::new(&w.folder("home/rules")).join(f));
    let both = || {
        for f in [&a, &b] {
            std::fs::write(f, &three).unwrap();
        }
    };
    let leads = |to: &Path| {
        outside(&|| {
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink(to, &file).unwrap();
        });
    };
    let says = |f: &Path| std::fs::read_to_string(f).unwrap();
    both();
    leads(&a);
    leads(&b);
    leads(&a);
    write("Tail", 0, "Mine.");
    assert_eq!(says(&b), three);
    // it leads to the other one, which the list on the page does not say yet, and the section is opened
    both();
    leads(&a);
    leads(&b);
    write("Tail", 0, "Mine.");
    assert_eq!(says(&a), three);

    let input = json!({"now": begun, "steps": steps.into_inner()});
    assert_eq!(page::run(&node, "rules_draft.js", input), json!("ok"));
}

/// What is typed on the page over a section is saved over that very section or not at all, and no more is held back than
/// has to be, whatever is done to the file from there and by somebody else (tests/rules_follow.js says how): in some
/// thousand made-up files, and in the few that were found to try what hardly any other does.
#[test]
fn what_is_typed_is_saved_over_its_own_section_only() {
    let runs = [
        (1, 5000),
        (159_128, 1),
        (1_284_811, 1),
        (1_825_049, 1),
        (1_965_657, 1),
        (2_120_953, 1),
    ];
    for (from, rounds) in runs {
        let input = json!({"from": from, "rounds": rounds});
        let Some(seen) = page::page("rules_follow.js", input) else {
            return;
        };
        if rounds > 1 {
            let tried = |what: &str| seen[what].as_i64().unwrap_or(0);
            let all = [
                "over one of several that say the same",
                "both at once",
                "found again",
                "still lost",
                "by itself",
                "undone",
                "taken back",
                "saved",
            ];
            assert!(all.iter().all(|x| tried(x) > 100), "{seen}");
        }
    }
}

/// The page of the agents (`web/agents.js`, run in node as the browser runs it) given what the deck answers: the models
/// there are, which sessions are ticked, what each choice sends (tests/agents_page.js says each).
#[test]
fn the_page_of_the_agents_shows_what_the_deck_says() {
    let Some(node) = page::node() else { return };
    let w = world();
    let _no_temp = NoTemp::new();
    let codex = w.folder("home/.codex");
    let models = json!({"models": [{"slug": "gpt-6.3-astra", "display_name": "GPT-6.3-Astra", "visibility": "list", "priority": 1,
        "supported_reasoning_levels": [{"effort": "medium"}, {"effort": "high"}]}]});
    std::fs::write(format!("{codex}/models_cache.json"), models.to_string()).unwrap();
    // (Claude Code's own list of its models: one for each account, the newest read; what is no model is left out)
    let lists = w.folder("home/.claude/cache/model-catalog");
    let list = |at: f64, opus: &str| {
        let one = |id: &str, name: &str| json!({"id": id, "name": name, "runtime": {"effort_levels": ["low", "high", "max"]}});
        let mut models = vec![
            one("claude-opus-5-6", "Opus 5.6"),
            one("claude-fable-5-2", "Fable 5.2"),
            one("claude-opus-5-5", "Opus 5.5"),
            one("claude-sonnet-4-6", "Sonnet 4.6"),
            one("--bad", "Bad"),
            json!(7),
        ];
        for late in [1, 2] {
            models[late]["min_claude_code_version"] = json!("9.1.0");
        }
        models[3]["disabled"] = json!(true);
        json!({"fetchedAt": at, "catalog": {"config": {"models": models,
            "provider_alias_targets": {"opus": {"default": opus}, "fable": {"default": "claude-fable-5-2"}, "haiku": {"default": "claude-gone"}}}}})
        .to_string()
    };
    std::fs::write(format!("{lists}/a-cc.json"), list(1.0, "claude-opus-5-5")).unwrap();
    std::fs::write(format!("{lists}/b-cc.json"), list(2.0, "claude-opus-5-6")).unwrap();
    std::fs::write(format!("{lists}/c-cc.json"), "{ not json").unwrap();
    std::fs::write(
        format!("{lists}/b-cc.badges.json"),
        list(3.0, "claude-opus-5-5"),
    )
    .unwrap();
    let m = made_with_agents(&w);
    let (_ws, app, other, _space, record) = garden(&w, &m);
    let mid = sturnus_matters::Matters::mid("repo", &app);
    let now = sturnus_base::now();
    let at = |ago: f64| now - ago;
    let of = |conv: &str, ago: f64| stopped_at(&w, &m, &app, conv, at(ago), "fix the list", "");
    let (older, already, inside, rested) = (
        of("c-older", 1400.0),
        of("c-already", 1500.0),
        of("c-inside", 1600.0),
        of("c-rested", 1700.0),
    );
    record.index(false, None, true, true).unwrap();
    assert!(record.set(&mid, Some(MT), None, None, None).unwrap());
    for (k, model, effort) in [
        (&older, "claude-opus-5-5", "max"),
        (&already, "claude-opus-5-6", "max"),
        (&inside, "claude-opus-5-5", "max"),
        (&rested, "claude-opus-5-5", "max"),
    ] {
        let title = json!({"id": k, "do": "title", "title": ST});
        assert!(act(&m, "kept", title).0);
        let meta = json!({"model": model, "effort": effort});
        m.book.set(k, &json!({"meta": meta})).unwrap();
    }
    for b in [
        json!({"do": "set", "kind": "claude", "model": "opus", "effort": "max"}),
        json!({"do": "set", "kind": "claude", "model": "fable", "project": mid}),
        json!({"do": "words", "text": "Say <b>so</b>"}),
    ] {
        let (ok, said) = act(&m, "agents", b.clone());
        assert!(ok, "{b}: {said}");
    }
    // (three that run: two in tmux, one that a session started inside another)
    let mut live: Vec<Obj> = vec![];
    for (i, (k, conv)) in [
        (&older, "c-older"),
        (&already, "c-already"),
        (&inside, "c-inside"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = session(json!({
            "id": format!("claude:{conv}"), "name": conv, "session": conv, "pid": 500 + i, "pid_at": 70, "home": app, "cwd": app,
            "transcript": w.p(&format!("home/.claude/projects/-p/{conv}.jsonl")), "at": now - 60.0,
        }));
        if k == &inside {
            row.insert("loc".into(), Value::Null);
        }
        m.book.bind(&rows_of(&row), None, 0.0, None).unwrap();
        row.insert("kept".into(), json!(k));
        live.push(row);
    }
    m.rows.set(live.clone());
    m.keep.kept_refresh().unwrap();
    let (kept, spaces) = m.keep.kept_view(&mut live).unwrap();
    let mut kept = rows(&kept);
    for k in &mut kept {
        let name = [
            (&older, "older"),
            (&already, "already"),
            (&inside, "inside"),
            (&rested, "rested"),
        ]
        .iter()
        .find(|(id, _)| k["id"] == json!(id))
        .unwrap()
        .1;
        k["name"] = json!(name);
    }
    // (a project put away from the desk is one still, one made one with another is that one, a session's own matter is
    // none; one without a folder has no session its words would reach)
    let lib = record.add("Same thing", None).unwrap().unwrap();
    let hand = json!(record.add("By hand", None).unwrap().unwrap());
    assert!(record.set(&mid, None, Some(true), None, None).unwrap());
    assert!(record.set(&lib, None, None, Some(&mid), None).unwrap());
    let words = |of: &Value, text: &str| {
        act(
            &m,
            "agents",
            json!({"do": "words", "text": text, "project": of}),
        )
    };
    let (ok, said) = words(&hand, "Say so");
    assert!(!ok && said.contains("没有自己的文件夹"), "{said}");
    assert!(words(&hand, "").0);
    // (a folder of its own made one with another: a session started in it is given that one's choice)
    let one = stopped_at(&w, &m, &other, "c-other", at(1800.0), "the library", "");
    told(
        &m,
        &one,
        200.0,
        "update the library",
        &format!("Edit({other}/util.py)"),
    );
    record.index(false, None, true, true).unwrap();
    let theirs = sturnus_matters::Matters::mid("repo", &other);
    assert!(record.set(&theirs, None, None, Some(&mid), None).unwrap());
    // (sessions that sessions start: may they, how many did in a day, and the most there may be)
    let starts = |set: Value| {
        let (ok, said) = act(&m, "agents", set.clone());
        (
            ok,
            said,
            m.keep.agents_page()["starts"]["on"].as_bool().unwrap(),
        )
    };
    assert_eq!(
        m.keep.agents_page()["starts"],
        json!({"on": true, "held": false, "day": [], "one": 6, "all": 20, "project": 2, "once": 4})
    );
    assert!(!starts(json!({"do": "starts", "on": false})).2);
    let (ok, said, on) = starts(json!({"do": "starts", "on": "yes"}));
    assert!(!ok && said.contains("要说开还是关") && !on, "{said}");
    assert!(starts(json!({"do": "starts", "on": true})).2);
    // (and whether a folder is trusted where a session is opened: a switch of the same kind)
    let trust = |on: Value| {
        let done = act(&m, "agents", json!({"do": "trust", "on": on}));
        (done.0, m.keep.agents_page()["trust"].clone())
    };
    assert_eq!(m.keep.agents_page()["trust"], json!(true));
    assert_eq!(trust(json!(false)), (true, json!(false)));
    assert_eq!(trust(json!(1)), (false, json!(false)));
    assert_eq!(trust(json!(true)), (true, json!(true)));
    for (i, (kept, by_kept, by, place, own, ago)) in [
        (&older, already.as_str(), "already", "here", false, 300.0),
        (
            &rested,
            already.as_str(),
            "already",
            "worktree",
            true,
            200.0,
        ),
        (&inside, "", "<i>why</i>", "pass", false, 100.0),
        (&one, already.as_str(), "already", "here", false, 100_000.0),
    ]
    .into_iter()
    .enumerate()
    {
        let s = sturnus_deck::kept::StartedBy {
            kept: kept.clone(),
            by: by.into(),
            by_kept: by_kept.into(),
            matter: mid.clone(),
            agent: "claude".into(),
            place: place.into(),
            name: format!("started-{i}"),
            at: now - ago,
            own,
            ..Default::default()
        };
        sturnus_deck::kept::by_put(&m.book, &s).unwrap();
    }
    let mut page = m.keep.agents_page();
    let day: Vec<(&Value, &Value, &Value)> = page["starts"]["day"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (&d["name"], &d["by_kept"], &d["how"]))
        .collect();
    assert_eq!(
        day,
        [
            (&json!("started-2"), &json!(""), &json!("pass")),
            (&json!("started-1"), &json!(already), &json!("own")),
            (&json!("started-0"), &json!(already), &json!("answer")),
        ]
    );
    assert!(page["cannot"][&inside].is_string(), "{page}");
    assert_eq!(page["into"][&lib], json!(mid));
    let its = |id: &Value| {
        let all = page["projects"].as_array().unwrap();
        let mut its = all.iter().find(|p| p["id"] == *id).unwrap()["paths"].clone();
        its.as_array_mut().unwrap().sort_by_key(Value::to_string);
        its
    };
    let mut both = [&app, &other];
    both.sort();
    assert_eq!((its(&json!(mid)), its(&hand)), (json!(both), json!([])));
    let models = page["agents"][0]["models"].as_array().unwrap();
    let names: Vec<&str> = models.iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert_eq!(
        names.join(" "),
        "fable opus sonnet haiku claude-opus-5-6 claude-fable-5-2 claude-opus-5-5 claude-sonnet-4-6"
    );
    assert_eq!(
        models[1],
        json!({"id": "opus", "name": "Opus", "alias": true, "now": "claude-opus-5-6", "now_name": "Opus 5.6", "efforts": ["low", "high", "max"]})
    );
    assert_eq!(models[3].get("now"), None);
    assert_eq!(
        (&models[6]["needs"], &models[7]["gone"]),
        (&json!("9.1.0"), &json!(true))
    );
    let of: Vec<(&Value, &Value)> = page["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (&p["id"], &p["path"]))
        .collect();
    assert!(of.contains(&(&json!(mid), &json!(app))), "{of:?}");
    assert!(of.contains(&(&hand, &json!(""))), "{of:?}");
    let rows_now = record.rows().unwrap();
    assert!(
        of.iter()
            .all(|(id, _)| rows_now[id.as_str().unwrap()]["kind"] != "talk")
    );
    page["agents"][0]["version"] = json!("9.1.0"); // (which is not asked here)
    let input = json!({"web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")), "page": page, "kept": kept, "spaces": rows(&spaces),
        "sessions": rows(&live), "project": mid, "folder": app, "other": other, "raw": [MT, ST, "Say <b>", "<i>why", "alert(1)>", "alert(2)>"]});
    let mut node = std::process::Command::new(&node)
        .arg(format!(
            "{}/tests/agents_page.js",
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
}

/// The way back is there for every session with words in it: one that began with a long request, or with a question under
/// pasted command output, is listed again as one with a short request is. And while the place Claude Code keeps its
/// conversations in is away as a whole, none is taken out for a file that is not found.
#[test]
fn a_long_first_request_and_one_under_pasted_output_come_back_too() {
    let w = world();
    let m = made(&w, vec![], nothing);
    let d = w.folder("home/work");
    let files = w.folder("home/.claude/projects/-p");
    let long = "Please go through these edits before the release. ".repeat(12);
    let pasted =
        "<local-command-stdout>Set model to Opus</local-command-stdout>\nWhy did this change?";
    for (i, (id, text)) in [
        ("short", "Go through the switch"),
        ("long", &long),
        ("pasted", pasted),
    ]
    .into_iter()
    .enumerate()
    {
        let file = format!("{files}/{id}.jsonl");
        let live = session(
            json!({"id": format!("claude:{id}"), "session": id, "pid": 510 + i, "pid_at": 70, "transcript": file, "home": d, "cwd": d}),
        );
        let kid = m.book.bind(&rows(&[live]), Some(121.0), 0.0, None).unwrap()
            [&format!("claude:{id}")]
            .clone();
        m.book.close(&kid, "stopped", Some(122.0)).unwrap();
        let row = json!({"type": "user", "entrypoint": "cli", "cwd": d, "sessionId": id, "timestamp": "2026-11-28T10:00:00.000Z", "message": {"role": "user", "content": text}});
        std::fs::write(&file, format!("{row}\n")).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
    }
    let (root, away) = (w.p("home/.claude/projects"), w.p("away"));
    // (all of it away: they stay, and are in sight)
    std::fs::rename(&root, &away).unwrap();
    assert_eq!(m.keep.subs_out().unwrap(), 0);
    assert_eq!(m.keep.kept_view(&mut []).unwrap().0.len(), 3);
    std::fs::rename(&away, &root).unwrap();
    // (only their folder: not to be told from windows in which nothing was said. Taken out, and listed again)
    std::fs::rename(&files, &away).unwrap();
    assert_eq!(m.keep.subs_out().unwrap(), 3);
    std::fs::rename(&away, &files).unwrap();
    m.keep.index_pass();
    let mut back: Vec<(Value, Value)> = (m.book.all().unwrap().iter())
        .map(|k| (k["seg"]["conv"].clone(), k["title"].clone()))
        .collect();
    back.sort_by_key(|(c, _)| c.to_string());
    let titles: Vec<&str> = back.iter().map(|(_, t)| t.as_str().unwrap()).collect();
    assert_eq!(titles.len(), 3, "{back:?}");
    assert!(
        titles[0].starts_with("Please go through these edits"),
        "{back:?}"
    );
    assert_eq!(
        titles[1..],
        ["Why did this change?", "Go through the switch"]
    );
}

/// A note shown on a session's own page is for the project that session was on then: the new one opens there, though the
/// session has gone over to another project since.
#[test]
fn a_note_that_was_shown_opens_the_project_it_is_about() {
    let w = world();
    let _no_temp = NoTemp::new();
    let m = made(&w, vec![], tmux_opens);
    let (ws, app, lib, _, record) = garden(&w, &m);
    let a = stopped(&w, &m, &ws, "source", "Fix the list", "fixer");
    told(
        &m,
        &a,
        100.0,
        "fix the list",
        &format!("Read({app}/list.py)"),
    );
    record.index(false, None, true, true).unwrap();
    let ask = json!({"id": a, "kind": "codex", "beside": true});
    let (ok, h) = answer(m.keep.act("handover", &obj(ask)));
    assert!(ok, "{h}");
    told(
        &m,
        &a,
        200.0,
        "now the library",
        &format!("Edit({lib}/util.py)"),
    );
    // (what the page sends: the note as shown, and the project it was said to be about)
    let go = json!({"kind": "codex", "after": a, "prompt": h["note"], "matter": h["project"], "group": "tmux:work"});
    let (ok, r) = answer(m.keep.act("new", &obj(go)));
    assert!(ok, "{r}");
    let argv = opened(&m.ran);
    assert_eq!(argv[argv.iter().position(|x| x == "-c").unwrap() + 1], app);
    record.index(false, None, true, true).unwrap();
    let of = record.of_sessions().unwrap();
    assert_eq!(of[r["kept"].as_str().unwrap()]["title"], json!("app"));
    assert_eq!(of[&a]["title"], json!("lib"));
}
