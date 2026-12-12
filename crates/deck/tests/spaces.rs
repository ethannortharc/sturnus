//! The workspaces (the part `spaces`). The Python's tests of it, ported under their own names (`tests/test_app.py`:
//! `Family` for the record that follows a session out of a pane, `Unreported` for a window this page started,
//! `OwnSessions` for a folder of projects that becomes a workspace); what the Python's tests do not hold (the
//! workspaces found before made the person's own, each row's process, account and session, the person's every word on
//! a workspace, the part as a plugin); and the same steps gone through by the Python and by this, every answer and
//! the record's rows compared.
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are: no test reads the person's
//! record, mailbox or processes, starts an agent, or runs Zellij or tmux (the stand-in for `run()` starts nothing,
//! and the processes are a table of the test's own).

mod p13;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Born, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::projects::Projects;
use sturnus_deck::spaces::{self, Lasting, Spaces, With};
use sturnus_deck::web::Reply;
use sturnus_store::Book;
use sturnus_terms::{Env, Procs, Ran, Terms};

// ---------- the world of a test ----------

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
        ("STURNUS_ADDONS", p("addons")),
        ("TMUX_TMPDIR", p("tm")),
        ("ZELLIJ_SOCKET_DIR", p("zj")),
        ("STURNUS_DRY", "1".into()),
        ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
        ("GIT_CONFIG_SYSTEM", "/dev/null".into()),
        ("GIT_CONFIG_NOSYSTEM", "1".into()),
        (
            "GIT_CEILING_DIRECTORIES",
            dir.to_string_lossy().into_owned(),
        ),
        // (the system's own folders: git, python3, sysctl; neither Zellij nor tmux, nor any agent)
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    ]
}

fn world() -> World {
    let held = p13::serial();
    let (tmp, dir) = p13::root("spaces");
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
        "STURNUS_QUIET",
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

    fn folder(&self, x: &str) -> String {
        std::fs::create_dir_all(self.dir.join(x)).unwrap();
        self.p(x)
    }
}

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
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

const PANE: &str = r#"{"mux": "zellij", "session": "work", "pane": "3"}"#;

fn pane() -> Value {
    serde_json::from_str(PANE).unwrap()
}

// ---------- a table of processes in place of the machine's ----------

#[derive(Default)]
struct Table {
    procs: Mutex<HashMap<i64, (String, i64, f64)>>,
    envs: Mutex<HashMap<i64, HashMap<String, String>>>,
    lines: Mutex<HashMap<i64, Vec<String>>>,
}

impl Table {
    /// A process of the table: its command name, the process above it, its command line.
    fn put(&self, pid: i64, comm: &str, ppid: i64, line: &[&str]) {
        self.procs
            .lock()
            .unwrap()
            .insert(pid, (comm.into(), ppid, 10.0));
        self.lines
            .lock()
            .unwrap()
            .insert(pid, line.iter().map(|x| x.to_string()).collect());
    }

    fn env(&self, pid: i64, pairs: &[(&str, &str)]) {
        self.envs.lock().unwrap().insert(
            pid,
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
    }
}

impl Procs for Table {
    fn pids(&self) -> Vec<i64> {
        self.procs.lock().unwrap().keys().copied().collect()
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        self.procs.lock().unwrap().get(&pid).cloned()
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        self.lines.lock().unwrap().get(&pid).cloned()
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.envs
            .lock()
            .unwrap()
            .get(&pid)
            .cloned()
            .unwrap_or_default()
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
        let (procs, mut pid, mut out) = (self.procs.lock().unwrap(), pid.unwrap_or(0), Vec::new());
        while pid > 1 && out.len() < 30 {
            let Some(p) = procs.get(&pid) else { break };
            out.push((pid, p.0.clone()));
            pid = p.1;
        }
        out
    }
    fn mac(&self) -> bool {
        cfg!(target_os = "macos")
    }
}

// ---------- stand-ins for the other parts ----------

/// The sessions' part: the projects it holds, and what it was told.
struct Rows {
    projects: Arc<dyn api::Projects>,
    notes: Mutex<Vec<(String, bool)>>,
}

impl Rows {
    fn notes(&self) -> Vec<String> {
        self.notes
            .lock()
            .unwrap()
            .iter()
            .map(|(t, _)| t.clone())
            .collect()
    }

    /// What was told since the last look, as the Python's side keeps it.
    fn take(&self) -> Value {
        let notes: Vec<Value> = self
            .notes
            .lock()
            .unwrap()
            .drain(..)
            .map(|(t, ok)| json!([t, ok]))
            .collect();
        Value::Array(notes)
    }
}

impl api::Sessions for Rows {
    fn find(&self, _sid: &str) -> Option<Obj> {
        None
    }
    fn find_name(&self, _name: &str) -> Option<Obj> {
        None
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn say(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unimplemented!()
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        Arc::new(Vec::new())
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        Arc::new(Vec::new())
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::new(Obj::new())
    }
    fn state_put(&self, _keys: Obj) {}
    fn changed_notify(&self) {}
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, _marker: &str, _l: Obj) {}
    fn launched_kept(&self, _kid: &str) -> bool {
        false
    }
    fn pending_put(&self, _marker: &str, _name: &str) {}
    fn linking_put(&self, _marker: &str, _l: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        self.projects.clone()
    }
    fn talk_all(&self) -> Vec<Obj> {
        Vec::new()
    }
}

/// The accounts' part: the sign-ins kept in other folders it was told of.
#[derive(Default)]
struct Accts(Mutex<Obj>);

impl api::Accounts for Accts {
    fn accounts_view(&self, _now: f64) -> Obj {
        Obj::new()
    }
    fn agents_view(&self) -> Vec<Obj> {
        Vec::new()
    }
    fn meta_of(&self, _k: &Obj, _l: Option<&Obj>, _now: f64) -> Value {
        Value::Null
    }
    fn acct_confs_put(&self, acct: &str, conf: &str) {
        self.0.lock().unwrap().insert(acct.into(), conf.into());
    }
}

/// The sessions that last: the page's list a test gives it, how often it was put together anew, and the person's
/// words for a refusal as that part has them.
#[derive(Default)]
struct Lasts {
    rows: Mutex<Obj>,
    refreshed: Mutex<usize>,
}

impl api::Kept for Lasts {
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        unimplemented!()
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        unimplemented!()
    }
    fn kept_refresh(&self) -> anyhow::Result<()> {
        *self.refreshed.lock().unwrap() += 1;
        Ok(())
    }
    fn kept_words(&self, args: &[String]) -> String {
        sturnus_deck::kept::kept_words(args)
    }
    fn launch(
        &self,
        _kid: &str,
        _prompt: &str,
        _group: &str,
        _kind: &str,
        _force: bool,
    ) -> anyhow::Result<api::Done> {
        unimplemented!()
    }
    fn new_session(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unimplemented!()
    }
    fn rest_pass(&self, _now: Option<f64>) -> anyhow::Result<Vec<String>> {
        unimplemented!()
    }
    fn stop(&self, _s: &Obj, _kid: Option<&str>, _why: &str) -> anyhow::Result<bool> {
        unimplemented!()
    }
    fn type_in(&self, _s: Option<&Obj>, _text: &str, _enter: bool) -> (bool, String) {
        unimplemented!()
    }
    fn kept_page(&self, _kid: &str) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn kept(&self) -> Arc<Obj> {
        Arc::new(self.rows.lock().unwrap().clone())
    }
    fn kept_of(&self, kid: &str) -> Option<Obj> {
        self.rows
            .lock()
            .unwrap()
            .get(kid)
            .and_then(Value::as_object)
            .cloned()
    }
}

// ---------- the part, made for a test ----------

struct Made {
    sp: Arc<Spaces>,
    rows: Arc<Rows>,
    book: Arc<Book>,
    cfg: Arc<Config>,
    table: Arc<Table>,
    accts: Arc<Accts>,
    lasts: Arc<Lasts>,
    boot: Arc<Mutex<f64>>,
    ran: Arc<Mutex<Vec<Vec<String>>>>,
}

/// The part over the record at FILE, the projects of the settings file, a table of processes and a `run()` that
/// starts nothing; LASTING says which folders may be a workspace by themselves, CLAUDE_CONF where Claude Code's
/// sign-in is when not in the usual place.
fn made_at(file: &Path, lasting: Lasting, claude_conf: &str) -> Made {
    let table = Arc::new(Table::default());
    let ran: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let asked = ran.clone();
    let runner = move |argv: &[String], _timeout: u64, _env: Option<&Env>| {
        asked.lock().unwrap().push(argv.to_vec());
        Ran::new(1, "", "")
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
    let cfg = Arc::new(Config::load());
    let rows = Arc::new(Rows {
        projects: Arc::new(Projects::new(cfg.clone())),
        notes: Mutex::new(Vec::new()),
    });
    let (book, accts, lasts) = (
        Arc::new(Book::new(Some(file)).unwrap()),
        Arc::new(Accts::default()),
        Arc::new(Lasts::default()),
    );
    let boot = Arc::new(Mutex::new(0.0));
    let at_boot = boot.clone();
    let sp = Arc::new(Spaces::new(With {
        book: book.clone(),
        sessions: rows.clone(),
        accounts: accts.clone(),
        kept: lasts.clone(),
        terms,
        boot: Arc::new(move || *at_boot.lock().unwrap()),
        lasting,
        claude_conf: claude_conf.into(),
    }));
    Made {
        sp,
        rows,
        book,
        cfg,
        table,
        accts,
        lasts,
        boot,
        ran,
    }
}

fn made(w: &World) -> Made {
    made_at(
        &w.dir.join("state/sessions.db"),
        Arc::new(sturnus_deck::projects::lasting),
        "",
    )
}

/// What an action answered, as the page gets it: a dict, or its words.
fn answer(done: anyhow::Result<(bool, Reply)>) -> (bool, Value) {
    match done.unwrap() {
        (ok, Reply::Msg(m)) => (ok, Value::String(m)),
        (ok, Reply::Data(d)) => (ok, Value::Object(d)),
    }
}

fn act(m: &Made, b: Value) -> (bool, Value) {
    answer(m.sp.space_act(&obj(b)))
}

fn names(book: &Book) -> Vec<String> {
    let mut all: Vec<String> = book
        .spaces()
        .unwrap()
        .iter()
        .map(|sp| sp["name"].as_str().unwrap().to_string())
        .collect();
    all.sort();
    all
}

fn places_of(book: &Book, sid: &str) -> Vec<String> {
    book.spaces()
        .unwrap()
        .iter()
        .filter(|sp| sp["id"] == sid)
        .flat_map(|sp| sp["places"].as_array().unwrap().clone())
        .map(|pl| pl["path"].as_str().unwrap().to_string())
        .collect()
}

fn off(book: &Book, p: &str) -> bool {
    book.meta(&format!("space-off:{}", sturnus_mail::key_of("w", p)), None)
        .unwrap()
        .is_some_and(|v| !v.is_empty())
}

// ---------- the Python's tests ----------

/// class Family
#[test]
fn test_the_record_follows_a_session_out_of_a_pane_whose_window_only_looks_at_it() {
    let w = world();
    let d = w.folder("t-family");
    let book = Book::new(Some(Path::new(&format!("{d}/sessions.db")))).unwrap();
    let row = |more: Value| {
        let mut s = session(
            json!({"id": "codex:T-1", "kind": "codex", "name": "codex-1", "session": "T-1", "transcript": "", "home": d, "cwd": d, "proc": null, "pid_at": 0}),
        );
        s.extend(obj(more));
        Value::Object(s)
    };
    // (started again in a window, as the deck then took it)
    let kid = book
        .bind(
            &[row(json!({"proc": 45, "pid_at": 70}))],
            Some(100.0),
            0.0,
            None,
        )
        .unwrap()["codex:T-1"]
        .clone();
    let terms = || -> Vec<(String, String, String, String, bool, String)> {
        let k = book.get(&kid).unwrap().unwrap();
        k["terms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    py::text(&t["mux"]),
                    py::text(&t["grp"]),
                    py::text(&t["pane"]),
                    py::text(&t["origin"]),
                    t["ended"].is_null(),
                    py::text(&t["why"]),
                )
            })
            .collect()
    };
    let t = |mux: &str, grp: &str, pane: &str, origin: &str, open: bool, why: &str| {
        (
            mux.to_string(),
            grp.to_string(),
            pane.to_string(),
            origin.to_string(),
            open,
            why.to_string(),
        )
    };
    assert_eq!(terms(), vec![t("zellij", "work", "3", "", true, "")]);
    // (its place not found for a pass: it is where it was)
    book.bind(&[row(json!({"loc": null}))], Some(110.0), 0.0, None)
        .unwrap();
    assert_eq!(terms(), vec![t("zellij", "work", "3", "", true, "")]);
    let looks = json!({"pid": 45, "loc": pane()});
    // (the window there only looks at it: another app runs it)
    book.bind(
        &[row(
            json!({"loc": null, "looks": looks, "origin": "Codex 桌面应用"}),
        )],
        Some(120.0),
        0.0,
        None,
    )
    .unwrap();
    assert_eq!(
        terms(),
        vec![
            t("zellij", "work", "3", "", false, "moved"),
            t("", "", "", "Codex 桌面应用", true, "")
        ]
    );
    // (and it stays so: no row for every pass)
    book.bind(
        &[row(
            json!({"loc": null, "looks": looks, "origin": "Codex 桌面应用"}),
        )],
        Some(130.0),
        0.0,
        None,
    )
    .unwrap();
    assert_eq!(terms().len(), 2);
    // (a window elsewhere: nothing of this terminal's)
    book.bind(
        &[row(
            json!({"loc": null, "looks": {"pid": 46, "loc": {"mux": "zellij", "session": "work", "pane": "9"}}, "origin": "Codex 桌面应用"}),
        )],
        Some(140.0),
        0.0,
        None,
    )
    .unwrap();
    assert_eq!(terms().len(), 2);
}

/// class Unreported: "A Codex window whose hooks have said nothing here is the session it was started for all the
/// same."
#[test]
fn test_a_window_this_page_started_is_its_session_by_its_own_process() {
    let w = world();
    let d = w.folder("t-window");
    let thread = format!("{d}/rollout-T-1.jsonl");
    std::fs::write(
        &thread,
        json!({"type": "session_meta", "payload": {"id": "T-1", "cwd": d, "source": "vscode"}})
            .to_string()
            + "\n",
    )
    .unwrap();
    let m = made_at(
        Path::new(&format!("{d}/sessions.db")),
        Arc::new(sturnus_deck::projects::lasting),
        "",
    );
    let kid = m
        .book
        .add("Which page statistics to use", &d, "codex", None, "", None)
        .unwrap();
    let other = m
        .book
        .add("Another one", &d, "codex", None, "", None)
        .unwrap();
    m.book.start("m1", &kid, None).unwrap();
    m.book.start("m0", &other, None).unwrap();
    // (the window carries what it was started for; Codex's shared service, pid 900, carries what its first window was
    // started for)
    m.table
        .env(4242, &[("STURNUS_SESSION", &kid), ("STURNUS_NEW", "m1")]);
    m.table
        .env(900, &[("STURNUS_SESSION", &other), ("STURNUS_NEW", "m0")]);
    let now = sturnus_base::now();
    let loc = sturnus_terms::Loc::zellij("work", "3");
    // (as a collect makes it: no hook has named its thread)
    let window = sturnus_deck::sessions::window(
        "codex",
        4242,
        Some(&loc),
        now - 60.0,
        Some(&d),
        Some(&thread),
        Some("T-1"),
    );
    assert!(py::truthy(&window["unknown"]) && window["session"] == "T-1");
    let mut rows = vec![window];
    let born: Born = HashMap::from([(4242, now - 60.0)]);
    m.sp.bind(&mut rows, &born, now).unwrap();
    let k = m.book.get(&kid).unwrap().unwrap();
    let segs: Vec<(Value, Value, Value)> = k["segs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["conv"].clone(), x["path"].clone(), x["how"].clone()))
        .collect();
    assert_eq!(
        (&rows[0]["kept"], segs),
        (
            &json!(kid),
            vec![(json!("T-1"), json!(thread), json!("new"))]
        )
    );
    let terms: Vec<Value> = k["terms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!([t["mux"], t["grp"], t["pane"], t["pid"], t["ended"]]))
        .collect();
    assert_eq!(terms, vec![json!(["zellij", "work", "3", 4242, null])]);
    assert_ne!(k["state"], "stopped");
    // its hooks report after all, from the shared service: the same session, the same terminal, and no other thread
    // of that service is taken for the session the service's own environment names
    let named = session(
        json!({"id": "codex:T-1", "kind": "codex", "session": "T-1", "name": "codex-1", "pid": 900, "window_pid": 4242, "transcript": thread}),
    );
    let stray = session(
        json!({"id": "codex:T-2", "kind": "codex", "session": "T-2", "name": "codex-2", "pid": 900, "loc": null}),
    );
    let mut rows = vec![named, stray];
    let born: Born = HashMap::from([(4242, now - 60.0), (900, now - 9000.0)]);
    m.sp.bind(&mut rows, &born, now + 5.0).unwrap();
    let k = m.book.get(&kid).unwrap().unwrap();
    assert_eq!(
        (
            &rows[0]["kept"],
            k["segs"].as_array().unwrap().len(),
            k["terms"].as_array().unwrap().len()
        ),
        (&json!(kid), 1, 1)
    );
    assert!(rows[1]["kept"] != json!(kid) && rows[1]["kept"] != json!(other));
    assert_eq!(m.book.get(&other).unwrap().unwrap()["terms"], json!([]));
}

/// New after 0.49.0. The marks the deck gives the terminal it opens for a session are inherited by whatever the
/// agent there starts. A process that runs under another agent names none: seen as a window (of Codex's here), it is
/// not what the deck started, and is not taken for its starter's session. (Until 0.49.0 it was, where the session had
/// been started again to go on with its conversation, and gave the session its own kind.)
#[test]
fn what_an_agent_starts_names_none_of_the_marks_its_starter_was_given() {
    let w = world();
    let d = w.folder("t-nested");
    let m = made_at(
        Path::new(&format!("{d}/sessions.db")),
        Arc::new(sturnus_deck::projects::lasting),
        "",
    );
    let kid = m.book.add("Mine", &d, "claude", None, "", None).unwrap();
    m.book.start("m1", &kid, None).unwrap();
    let marks = [("STURNUS_SESSION", kid.as_str()), ("STURNUS_NEW", "m1")];
    // (the session's own process, and a window its shell opened: both carry the marks)
    m.table.put(500, "claude", 1, &["claude", "--resume", "c1"]);
    m.table.put(600, "bash", 500, &["bash", "-c", "codex"]);
    m.table.put(4242, "codex", 600, &["codex"]);
    m.table.env(500, &marks);
    m.table.env(4242, &marks);
    let now = sturnus_base::now();
    let loc = sturnus_terms::Loc::zellij("work", "3");
    let window = |pid: i64| {
        sturnus_deck::sessions::window("codex", pid, Some(&loc), now - 60.0, Some(&d), None, None)
    };
    let mut rows = vec![window(4242)];
    let born: Born = HashMap::from([(4242, now - 60.0), (4243, now - 60.0)]);
    m.sp.bind(&mut rows, &born, now).unwrap();
    assert_eq!(
        (&rows[0]["want"], &rows[0]["mark"], &rows[0]["kept"]),
        (&Value::Null, &Value::Null, &Value::Null),
        "{:?}",
        rows[0]
    );
    let k = m.book.get(&kid).unwrap().unwrap();
    assert_eq!((&k["kind"], &k["terms"]), (&json!("claude"), &json!([])));
    // (a window that is under no agent is what was started: its session's, by its mark. A script of the agent's own
    // name that only runs it is no other agent)
    m.table
        .put(700, "codex", 1, &["node", "/made-up/bin/codex"]);
    m.table.put(4243, "codex", 700, &["codex"]);
    m.table.env(4243, &marks);
    let mut rows = vec![window(4243)];
    m.sp.bind(&mut rows, &born, now + 5.0).unwrap();
    assert_eq!(rows[0]["kept"], json!(kid), "{:?}", rows[0]);
}

/// New after 0.49.0: a conversation the record filed under another session goes to the session its process was
/// started for. Until 0.49.0 two live Claude Code sessions of one name (`<folder>-xx`: Claude Code's own, 256 for
/// every folder of that name) were one row, and a new session's first event was read as the next conversation of an
/// older session of that name; the session the person had started stayed empty. The row of the new session's own
/// process carries what the deck gave its terminal: by that it takes its conversation back.
#[test]
fn a_conversation_filed_under_a_session_of_the_same_name_goes_back_to_the_one_the_person_started() {
    let w = world();
    let d = w.folder("t-twins");
    let m = made_at(
        Path::new(&format!("{d}/sessions.db")),
        Arc::new(sturnus_deck::projects::lasting),
        "",
    );
    let now = sturnus_base::now();
    let seen = |conv: &str, name: &str, pid: i64, pane: &str| {
        obj(
            json!({"id": format!("claude:{conv}"), "kind": "claude", "session": conv, "name": name, "state": "idle",
            "at": now - 50.0, "since": now - 60.0, "born": now - 4000.0, "home": d, "cwd": d, "pid": pid,
            "loc": {"mux": "zellij", "session": "work", "pane": pane}, "transcript": "", "title": "", "summary": ""}),
        )
    };
    m.table.put(7011, "claude", 1, &["claude"]);
    m.table.put(7022, "claude", 1, &["claude"]);
    let born: Born = HashMap::from([(7011, now - 4000.0), (7022, now - 62.0)]);
    // The older session, long at work.
    let mut rows = vec![seen("C-old", "project-3c", 7011, "1")];
    m.sp.bind(&mut rows, &born, now - 3000.0).unwrap();
    let j = py::py_str(&rows[0]["kept"]);
    // The person starts a session; its terminal carries the deck's marks. What 0.49.0 made of its first event: the
    // older session's row, with the new conversation.
    let k = m.book.add("Learn", &d, "claude", None, "", None).unwrap();
    m.book.start("0a1b2c3d4e5f", &k, Some(now - 63.0)).unwrap();
    m.table.env(
        7022,
        &[
            ("STURNUS_SESSION", k.as_str()),
            ("STURNUS_NEW", "0a1b2c3d4e5f"),
        ],
    );
    let mut rows = vec![seen("C-new", "project-3c", 7011, "1")];
    m.sp.bind(&mut rows, &born, now - 58.0).unwrap();
    assert_eq!(rows[0]["kept"], json!(j), "{:?}", rows[0]);
    let convs = |kid: &str| -> Vec<(String, bool)> {
        m.book.get(kid).unwrap().unwrap()["segs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (py::py_str(&s["conv"]), s["ended"].is_null()))
            .collect()
    };
    assert_eq!(
        convs(&j),
        [("C-old".to_string(), false), ("C-new".to_string(), true)]
    );

    // Each as a row of its own, with its own process: the conversation is the started session's, the older
    // session's own stands open again, and each has the terminal its process is in.
    let mut rows = vec![
        seen("C-old", "project-3c", 7011, "1"),
        seen("C-new", "project-3c-1a2b", 7022, "3"),
    ];
    m.sp.bind(&mut rows, &born, now).unwrap();
    assert_eq!(
        (&rows[0]["kept"], &rows[1]["kept"]),
        (&json!(j), &json!(k)),
        "{rows:?}"
    );
    assert_eq!(convs(&k), [("C-new".to_string(), true)]);
    assert_eq!(convs(&j), [("C-old".to_string(), true)]);
    let pane = |kid: &str| -> Vec<(String, i64)> {
        m.book.get(kid).unwrap().unwrap()["terms"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["ended"].is_null())
            .map(|t| (py::py_str(&t["pane"]), t["pid"].as_i64().unwrap_or(0)))
            .collect()
    };
    assert_eq!(pane(&k), [("3".to_string(), 7022)]);
    assert_eq!(pane(&j), [("1".to_string(), 7011)]);
    // (and it stays so, in the other order of the rows too)
    rows.reverse();
    m.sp.bind(&mut rows, &born, now + 5.0).unwrap();
    assert_eq!(
        (&rows[0]["kept"], &rows[1]["kept"]),
        (&json!(k), &json!(j)),
        "{rows:?}"
    );
    assert_eq!(convs(&k), [("C-new".to_string(), true)]);
}

/// class OwnSessions
#[test]
fn test_a_folder_of_projects_a_session_begins_work_in_becomes_a_workspace() {
    let _w = world();
    // (under a temporary folder of the system's, as the Python's test is)
    let tmp = tempfile::Builder::new()
        .prefix("sturnus-spaces-")
        .tempdir()
        .unwrap();
    let d = std::fs::canonicalize(tmp.path())
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for sub in [
        "learning/workspace/athene",
        "plain/one",
        "many/a/.git",
        "many/b/.git",
        "old/workspace/x",
        "kids/workspace/y",
        "solo/workspace/z",
        "taken/workspace/t",
    ] {
        std::fs::create_dir_all(format!("{d}/{sub}")).unwrap();
    }
    // (these folders are under a temporary one)
    let m = made_at(
        Path::new(&format!("{d}/sessions.db")),
        Arc::new(py::isdir),
        "",
    );
    let old = m
        .book
        .space_add("old", &[format!("{d}/old/workspace")], None, "", None)
        .unwrap();
    m.book.space_set(&old, None, None, Some(true)).unwrap();
    let row = |name: &str, cwd: &str, more: Value| {
        let mut s = session(
            json!({"id": format!("claude:{name}"), "name": name, "cwd": format!("{d}/{cwd}")}),
        );
        s.extend(obj(more));
        s
    };
    let rows = vec![
        row("a", "learning/workspace/athene", json!({})),
        row("b", "plain/one", json!({})),
        row("c", "many/a", json!({})),
        row("d", "old/workspace/x", json!({})),
        row("e", "kids/workspace/y", json!({"parent": "a"})),
        row("f", "solo/workspace/z", json!({"state": "gone"})),
        row("g", "learning/workspace", json!({})),
    ];
    // (by itself, nothing under a temporary folder is a workspace)
    assert!(!sturnus_deck::projects::lasting(&format!(
        "{d}/learning/workspace"
    )));
    m.sp.new_spaces(&rows, 1000.0).unwrap();
    let made: HashMap<String, Obj> = m
        .book
        .spaces()
        .unwrap()
        .into_iter()
        .filter(|sp| sp["id"] != json!(old))
        .map(|sp| (sp["name"].as_str().unwrap().to_string(), sp))
        .collect();
    // (a folder called "workspace" under its own folder's name, and one holding two repositories; not a plain folder,
    // not one an archived workspace has, not for a session another started, nor for one that is gone)
    let shown: HashMap<String, Vec<String>> = made
        .iter()
        .map(|(n, sp)| {
            (
                n.clone(),
                sp["places"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p["path"].as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        HashMap::from([
            (
                "learning".to_string(),
                vec![format!("{d}/learning/workspace")]
            ),
            ("many".to_string(), vec![format!("{d}/many")]),
        ])
    );
    // (the key the deck knows the folder by: its channel and tasks)
    assert_eq!(
        made["learning"]["id"],
        json!(sturnus_mail::key_of(
            "w",
            &format!("{d}/learning/workspace")
        ))
    );
    assert_eq!(m.rows.notes().len(), 2);
    assert_eq!(
        sturnus_store::nearest(
            &m.book.spaces().unwrap(),
            &format!("{d}/learning/workspace/athene")
        ),
        made["learning"]["id"].as_str().map(String::from)
    );
    // (looked at a moment ago: not again yet)
    m.sp.new_spaces(&rows, 1001.0).unwrap();
    m.sp.new_spaces(&rows, 5000.0).unwrap();
    assert_eq!(m.book.spaces().unwrap().len(), 3);
    // the person deletes one: it is not made again while sessions still run there
    let learning = made["learning"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        act(&m, json!({"do": "delete", "id": learning})),
        (true, json!({"id": learning}))
    );
    m.sp.new_spaces(&rows, 9000.0).unwrap();
    assert_eq!(names(&m.book), ["many", "old"]);
    // nor is a folder they took out of a workspace
    let mine = m
        .book
        .space_add("mine", &[format!("{d}/taken/workspace")], None, "", None)
        .unwrap();
    act(
        &m,
        json!({"do": "place_drop", "id": mine, "path": format!("{d}/taken/workspace")}),
    );
    let mut more = rows.clone();
    more.push(row("h", "taken/workspace/t", json!({})));
    m.sp.new_spaces(&more, 13000.0).unwrap();
    assert_eq!(names(&m.book), ["many", "mine", "old"]);
    assert_eq!(m.rows.notes().len(), 2);
}

// ---------- beside them ----------

/// `first_spaces`: the workspaces the deck used to find by itself become the person's own, once.
#[test]
fn the_workspaces_found_before_become_the_person_s_own_once() {
    let w = world();
    let (outer, inner, other, taken) = (
        w.folder("home/src/workspace"),
        w.folder("home/src/workspace/inner/workspace"),
        w.folder("home/notes"),
        w.folder("home/taken"),
    );
    let m = made(&w);
    let theirs = m
        .book
        .space_add("theirs", &[&taken], None, "", None)
        .unwrap();
    m.cfg
        .set(obj(
            json!({"workspaces": [outer, inner, other, taken, w.p("home/gone")]}),
        ))
        .unwrap();
    m.sp.first_spaces().unwrap();
    // (of two with one inside the other, the inner one; none that is not there; one another workspace has already is
    // refused by the record, and passed over)
    let mut got: Vec<(String, Vec<String>, String)> = m
        .book
        .spaces()
        .unwrap()
        .iter()
        .filter(|sp| sp["id"] != json!(theirs))
        .map(|sp| {
            let id = sp["id"].as_str().unwrap().to_string();
            (
                sp["name"].as_str().unwrap().to_string(),
                places_of(&m.book, &id),
                id,
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            (
                "inner".to_string(),
                vec![inner.clone()],
                sturnus_mail::key_of("w", &inner)
            ),
            (
                "notes".to_string(),
                vec![other.clone()],
                sturnus_mail::key_of("w", &other)
            ),
        ]
    );
    let stamp = m.book.meta("spaces", None).unwrap().unwrap();
    assert!((py::float_of(&stamp).unwrap() - sturnus_base::now()).abs() < 60.0);
    // (once: what the settings say later is the person's to add)
    m.cfg
        .set(obj(json!({"workspaces": [w.folder("home/later")]})))
        .unwrap();
    m.sp.first_spaces().unwrap();
    assert_eq!(names(&m.book), ["inner", "notes", "theirs"]);
    // (nothing was noted: the person made these long ago, as far as they know)
    assert!(m.rows.notes().is_empty());
}

/// `bind`: what each row runs as, the account it runs on, what it was started for, and the session that lasts it is.
#[test]
fn each_row_is_told_its_process_its_account_and_its_session() {
    let w = world();
    let d = w.folder("home/app");
    let m = made_at(
        &w.dir.join("state/sessions.db"),
        Arc::new(sturnus_deck::projects::lasting),
        "/nonexistent/claude-main",
    );
    *m.boot.lock().unwrap() = 5.0;
    let kid = m
        .book
        .add("Asked for", &d, "claude", None, "", None)
        .unwrap();
    m.book.start("m-7", &kid, None).unwrap();
    m.table
        .procs
        .lock()
        .unwrap()
        .insert(71, ("claude".into(), 1, 1500.25));
    m.table.env(
        70,
        &[
            ("CLAUDE_CONFIG_DIR", "/nonexistent/claude-other"),
            ("STURNUS_SESSION", &kid),
            ("STURNUS_NEW", "m-7"),
        ],
    );
    m.table
        .env(71, &[("CLAUDE_CONFIG_DIR", "/nonexistent/claude-main")]);
    m.lasts
        .rows
        .lock()
        .unwrap()
        .insert(kid.clone(), json!({"id": kid, "title": "Asked for"}));
    let base = json!({"home": d, "cwd": d, "transcript": ""});
    let row = |more: Value| {
        let mut s = session(base.clone());
        s.extend(obj(more));
        s
    };
    let mut rows = vec![
        // (a Claude Code of another sign-in, started for a session from the page)
        row(json!({"id": "claude:one", "session": "c-one", "pid": 70})),
        // (one of the usual sign-in by the deck's own account, its start read from the table)
        row(json!({"id": "claude:two", "session": "c-two", "pid": 71, "name": "work-2"})),
        // (one that names no folder: the usual one)
        row(json!({"id": "claude:three", "session": "c-three", "pid": 72, "name": "work-3"})),
        // (a Codex window the hooks have named: its window's process; one row of Codex's service names none)
        row(
            json!({"id": "codex:T-1", "kind": "codex", "session": "T-1", "pid": 900, "window_pid": 4242, "name": "codex-1"}),
        ),
        row(
            json!({"id": "codex:T-2", "kind": "codex", "session": "T-2", "pid": 900, "name": "codex-2", "loc": null}),
        ),
        // (a Cursor: no account of its own here)
        row(
            json!({"id": "cursor:c1", "kind": "cursor", "session": "cu-1", "pid": 73, "name": "cursor-1"}),
        ),
        // (not sessions of their own: a card still starting keeps what it was started for, a run another started is
        // its starter's, one gone is left as it is)
        row(json!({"id": "new:m9", "starting": true, "kept": "s-card", "pid": 74})),
        row(
            json!({"id": "claude:sub", "session": "c-sub", "pid": 75, "parent_id": "claude:one", "name": "work-sub"}),
        ),
        row(
            json!({"id": "claude:gone", "session": "c-gone", "pid": 76, "state": "gone", "name": "work-gone"}),
        ),
    ];
    let born: Born = HashMap::from([(70, 1000.5), (4242, 1200.75), (900, 900.5)]);
    m.sp.bind(&mut rows, &born, 2000.0).unwrap();
    let field = |i: usize, k: &str| rows[i].get(k).cloned();
    let fields = |i: usize| {
        json!([
            field(i, "proc"),
            field(i, "pid_at"),
            field(i, "acct"),
            field(i, "want"),
            field(i, "mark")
        ])
    };
    let sha = sha8("/nonexistent/claude-other");
    assert_eq!(
        fields(0),
        json!([70, 1000.5, format!("claude:{sha}"), kid, "m-7"])
    );
    assert_eq!(fields(1), json!([71, 1500.25, "claude", null, null]));
    assert_eq!(fields(2), json!([72, 0, "claude:home", null, null]));
    assert_eq!(fields(3), json!([4242, 1200.75, "codex", null, null]));
    assert_eq!(fields(4), json!([null, 0, "codex", null, null]));
    assert_eq!(fields(5), json!([73, 0, null, null, null]));
    for i in 6..9 {
        assert_eq!(fields(i), json!([null, null, null, null, null]), "{i}");
    }
    // (the sign-ins in other folders, told to the accounts)
    assert_eq!(
        Value::Object(m.accts.0.lock().unwrap().clone()),
        json!({format!("claude:{sha}"): "/nonexistent/claude-other", "claude:home": ""})
    );
    // the session each is: the one it was started for, new ones for the others; the title its record has, while no
    // summary names it; a card's own; its starter's for a run another started; none for one gone
    assert_eq!(
        (&rows[0]["kept"], &rows[0]["title"]),
        (&json!(kid), &json!("Asked for"))
    );
    let kept: Vec<Value> = rows.iter().map(|s| s["kept"].clone()).collect();
    assert!(
        kept[1..6]
            .iter()
            .all(|k| k.as_str().is_some_and(|k| k.starts_with("s-") && k != kid))
    );
    assert_eq!(
        (&kept[6], &kept[7], &kept[8]),
        (&json!("s-card"), &json!(kid), &Value::Null)
    );
    assert_eq!(rows[1]["title"], "");
    // (what a process was started for is read once: its environment changed since is not read again)
    m.table.env(70, &[("STURNUS_SESSION", "s-other")]);
    let mut again = vec![rows[0].clone()];
    m.sp.bind(&mut again, &born, 2010.0).unwrap();
    assert_eq!(
        (&again[0]["want"], &again[0]["kept"]),
        (&json!(kid), &json!(kid))
    );
    // (a process started again under the same number is another: read anew)
    let born: Born = HashMap::from([(70, 1999.5)]);
    m.sp.bind(&mut again, &born, 2020.0).unwrap();
    assert_eq!(
        (&again[0]["want"], &again[0]["mark"], &again[0]["acct"]),
        (&json!("s-other"), &Value::Null, &json!("claude:home"))
    );
    // nothing was run for any of it: the panes were not asked after
    assert!(m.ran.lock().unwrap().is_empty());
}

/// The first eight hex digits of SHA-1 of a text: a sign-in's key.
fn sha8(text: &str) -> String {
    use sha1::Digest;
    sha1::Sha1::digest(text.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `bind` on a record that cannot be written: the error is the collect's to say, the rows are as they were.
#[test]
fn a_record_that_cannot_be_written_is_said_and_the_rows_stay() {
    let w = world();
    let d = w.folder("home/app");
    let file = w.dir.join("state/elsewhere.db");
    let m = made_at(&file, Arc::new(sturnus_deck::projects::lasting), "");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(&file).unwrap();
    let mut rows = vec![session(
        json!({"session": "c-1", "pid": 70, "home": d, "cwd": d}),
    )];
    let e = m.sp.bind(&mut rows, &Born::new(), 2000.0).unwrap_err();
    assert!(sturnus_deck::util::record_trouble(&e), "{e:#}");
    assert_eq!(
        (
            &rows[0]["id"],
            &rows[0]["session"],
            &rows[0]["proc"],
            rows[0].get("kept")
        ),
        (&json!("claude:abc"), &json!("c-1"), &json!(70), None)
    );
}

/// `space_act`: the person's every word on a workspace, and the words for what cannot be.
#[test]
fn the_person_s_word_on_a_workspace() {
    let w = world();
    let (code, docs, more) = (
        w.folder("home/code"),
        w.folder("home/docs"),
        w.folder("home/more"),
    );
    let m = made(&w);
    let refreshed = || *m.lasts.refreshed.lock().unwrap();
    // a new one: every folder must be there; blank ones are passed over
    assert_eq!(
        act(
            &m,
            json!({"do": "add", "name": "Work", "paths": [code, "~/nowhere"]})
        ),
        (false, json!("没有这个目录：~/nowhere"))
    );
    assert_eq!(
        act(&m, json!({"do": "add", "name": "  ", "paths": [code]})),
        (
            false,
            json!(sturnus_deck::kept::kept_words(&["name".into()]))
        )
    );
    let (ok, got) = act(
        &m,
        json!({"do": "add", "name": "Work", "paths": ["~/code", " ", null, docs]}),
    );
    let sid = got["id"].as_str().unwrap().to_string();
    assert!(ok && sid.starts_with("w-"));
    assert_eq!(places_of(&m.book, &sid), [code.clone(), docs.clone()]);
    assert_eq!(refreshed(), 1);
    // its name, its group
    assert_eq!(
        act(&m, json!({"do": "rename", "id": sid, "name": "Daily"})),
        (true, json!({"id": sid}))
    );
    assert_eq!(
        act(&m, json!({"do": "group", "id": sid, "group": "no spaces"})),
        (false, json!("组名只能用字母、数字和 _ . -"))
    );
    assert!(
        act(
            &m,
            json!({"do": "group", "id": sid, "group": " tmux:work.1 "})
        )
        .0
    );
    let sp = |k: &str| {
        m.book
            .spaces()
            .unwrap()
            .iter()
            .find(|x| x["id"] == json!(sid))
            .unwrap()[k]
            .clone()
    };
    assert_eq!(
        (sp("name"), sp("grp")),
        (json!("Daily"), json!("tmux:work.1"))
    );
    assert!(act(&m, json!({"do": "group", "id": sid, "group": ""})).0);
    assert_eq!(sp("grp"), json!(""));
    // a folder added (one not there, one another workspace has), made the default, taken out
    assert_eq!(
        act(
            &m,
            json!({"do": "place_add", "id": sid, "path": "~/nowhere"})
        ),
        (false, json!("没有这个目录：~/nowhere"))
    );
    let other = m.book.space_add("Other", &[&more], None, "", None).unwrap();
    assert_eq!(
        act(&m, json!({"do": "place_add", "id": sid, "path": more})),
        (
            false,
            json!(sturnus_deck::kept::kept_words(&[
                "taken".into(),
                more.clone(),
                "Other".into()
            ]))
        )
    );
    m.book.space_drop(&other).unwrap();
    assert!(act(&m, json!({"do": "place_add", "id": sid, "path": "~/more/"})).0);
    assert!(act(&m, json!({"do": "place_main", "id": sid, "path": more})).0);
    assert_eq!(places_of(&m.book, &sid)[0], more);
    assert_eq!(
        act(
            &m,
            json!({"do": "place_main", "id": sid, "path": w.p("home/elsewhere")})
        ),
        (
            false,
            json!(sturnus_deck::kept::kept_words(&[
                "place".into(),
                w.p("home/elsewhere")
            ]))
        )
    );
    assert!(!off(&m.book, &docs));
    assert!(act(&m, json!({"do": "place_drop", "id": sid, "path": "~/docs"})).0);
    assert_eq!(places_of(&m.book, &sid), [more.clone(), code.clone()]);
    // (taken out: no workspace is made of it by itself again)
    assert!(off(&m.book, &docs));
    // archived (by default) and back; deleted, its folders with it
    assert!(act(&m, json!({"do": "archive", "id": sid})).0);
    assert!(sp("archived").is_number());
    assert!(act(&m, json!({"do": "archive", "id": sid, "on": 0})).0);
    assert_eq!(sp("archived"), Value::Null);
    assert_eq!(
        act(&m, json!({"do": "delete", "id": sid})),
        (true, json!({"id": sid}))
    );
    assert!(names(&m.book).is_empty());
    assert!(off(&m.book, &code) && off(&m.book, &more));
    // what is not there to change, and what is no word of this part's
    assert_eq!(
        act(&m, json!({"do": "rename", "id": "w-none", "name": "x"})),
        (
            false,
            json!(sturnus_deck::kept::kept_words(&["space".into()]))
        )
    );
    assert_eq!(
        act(&m, json!({"do": "fly", "id": sid})),
        (false, json!("不认识的操作 fly"))
    );
    assert_eq!(
        act(&m, json!({"id": sid})),
        (false, json!("不认识的操作 None"))
    );
    // (the page's list put together anew after each change that went, and only then)
    assert_eq!(refreshed(), 10);
    // a list of folders that is no list: Python's TypeError, not a refusal
    let Err(e) =
        m.sp.space_act(&obj(json!({"do": "add", "name": "x", "paths": 5})))
    else {
        panic!("a number of folders was taken")
    };
    assert_eq!(py::str_of(&e), "'int' object is not iterable");
}

/// Fixed in 0.45.1: a folder added to a workspace, taken out of it or made its default with no path given is refused,
/// in the words each uses for a folder that is not there (or not in the workspace). It named the deck's own working
/// folder (`os.path.realpath('')`): `/` for the service, the folder it was started in by hand.
#[test]
fn a_workspace_s_folder_with_no_path_is_refused() {
    let w = world();
    let code = w.folder("home/code");
    let m = made(&w);
    let refreshed = || *m.lasts.refreshed.lock().unwrap();
    let sid = m.book.space_add("Work", &[&code], None, "", None).unwrap();
    let here = py::realpath(&std::env::current_dir().unwrap().to_string_lossy());
    let no_path = [
        json!({}),
        json!({"path": ""}),
        json!({"path": " \t "}),
        json!({"path": null}),
    ];
    let with = |what: &str, more: &Value| {
        let mut b = obj(json!({"do": what, "id": sid}));
        b.extend(obj(more.clone()));
        Value::Object(b)
    };
    for more in &no_path {
        assert_eq!(
            act(&m, with("place_add", more)),
            (false, json!("没有这个目录：")),
            "{more}"
        );
    }
    assert_eq!(places_of(&m.book, &sid), [code.as_str()]);
    // (the deck's own folder in the workspace: neither made its default nor taken out by a path not given)
    m.book.place_add(&sid, &here).unwrap();
    for what in ["place_main", "place_drop"] {
        for more in &no_path {
            assert_eq!(
                act(&m, with(what, more)),
                (
                    false,
                    json!(sturnus_deck::kept::kept_words(&["place".into()]))
                ),
                "{what} {more}"
            );
        }
    }
    assert_eq!(places_of(&m.book, &sid), [code.clone(), here.clone()]);
    assert!(!off(&m.book, &here));
    let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        (
            act(&m, with("place_add", &json!({"path": ""}))),
            act(&m, with("place_drop", &json!({"path": ""}))),
        )
    });
    assert_eq!(
        en,
        (
            (false, json!("No such folder: ")),
            (false, json!("That folder is not in this workspace"))
        )
    );
    assert_eq!(refreshed(), 0);
}

// ---------- the part as a plugin ----------

#[test]
fn the_plugin_puts_on_its_action_and_is_had_by_the_parts_below() {
    use sturnus_deck::access::Access;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let code = w.folder("home/code");
    let m = made(&w);
    let page = w.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let (rows, book, accts, lasts) = (
        m.rows.clone(),
        m.book.clone(),
        m.accts.clone(),
        m.lasts.clone(),
    );
    let table = m.table.clone();
    drop(m);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let post = |what: &str, body: Value| -> Value {
            let h = vec![
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            let mut req = Req::new("POST", &format!("/api/{what}"), "127.0.0.1", &h);
            req.body = body.to_string().into_bytes();
            let a = web.handle(&req);
            serde_json::from_slice(&a.body).unwrap()
        };
        let (web_, book_, rows_) = (web.clone(), book.clone(), rows.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::SESSIONS, Arc::new(rows_.clone() as Arc<dyn api::Sessions>))?;
            ctx.provide(api::ACCOUNTS, Arc::new(accts.clone() as Arc<dyn api::Accounts>))?;
            ctx.provide(api::KEPT, Arc::new(lasts.clone() as Arc<dyn api::Kept>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null).unwrap().settled().await.unwrap();
        // (a part below it takes it late, as the sessions' part does for its collect)
        let slot: Arc<api::Late<dyn api::Spaces>> = api::Late::new();
        let s2 = slot.clone();
        let lower = plugin_fn("lower", Inject::default(), move |ctx, _| {
            api::late(ctx, api::SPACES, &s2)?;
            Ok(())
        });
        root.plugin(&lower, Value::Null).unwrap().settled().await.unwrap();
        assert!(slot.get().is_none());
        let cache = sturnus_base::paths::cache();
        let terms = Arc::new(
            sturnus_terms::setup(Arc::new(|| json!({})), &cache, cache.join("none.wasm"), "0.0.0")
                .with_procs(table)
                .with_run(Arc::new(|_: &[String], _: u64, _: Option<&Env>| Ran::new(1, "", ""))),
        );
        let part = spaces::plugin(spaces::Parts {
            terms,
            boot: Arc::new(|| 0.0),
            lasting: Arc::new(sturnus_deck::projects::lasting),
            claude_conf: String::new(),
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        // (had by the part below once it is loaded: the collect's three calls reach it)
        let had = slot.get().expect("the part below has it");
        let mut rows_now = vec![session(json!({"session": "c-1", "pid": 70, "home": code, "cwd": code}))];
        had.first_spaces().unwrap();
        had.new_spaces(&rows_now, 1000.0).unwrap();
        had.bind(&mut rows_now, &Born::new(), 2000.0).unwrap();
        assert!(rows_now[0]["kept"].as_str().is_some_and(|k| k.starts_with("s-")));
        // the page's word on a workspace, through the web side
        let got = post("space", json!({"do": "add", "name": "Code", "paths": [code]}));
        assert_eq!((&got["ok"], got["id"].as_str().map(|s| s.starts_with("w-"))), (&json!(true), Some(true)));
        assert_eq!(
            post("space", json!({"do": "add", "name": "Again", "paths": [code]})),
            json!({"ok": false, "msg": sturnus_deck::kept::kept_words(&["taken".into(), code.clone(), "Code".into()])})
        );
        // gone with its plugin: the action and the late slot
        fiber.dispose().await;
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(slot.get().is_none());
        assert_eq!(
            post("space", json!({"do": "add", "name": "x", "paths": []})),
            json!({"ok": false, "msg": "不认识的操作 space"})
        );
    }));
}

// ---------- the same steps gone through by the Python and by this ----------

const SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, re, subprocess, sys, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
K, T = S.K, S.T
root = sys.argv[2]
assert S.DRY, 'a deck to try things on: it types nowhere and ends nothing'
assert T.A is S.A
T.run = lambda argv, timeout=10, **kw: subprocess.CompletedProcess(argv, 1, '', '')  # (nothing is started)
T.procs = lambda: []
S.A.pids = lambda: []
procs, envs, boot = {}, {}, [0]
S.A.proc = lambda pid: procs.get(pid)
S.A.proc_env = lambda pid: envs.get(pid, {})
S.boot_time = lambda: boot[0]
S.CLAUDE_CONF = '/nonexistent/claude-main'
notes, refreshed = [], [0]
D = type('D', (), {n: S.Deck.__dict__[n] for n in ('first_spaces', 'new_spaces', 'space_off', 'bind', 'space_act', 'kept_words')})
d = D()
d.book = K.Book(os.path.join(root, 'state', 'sessions.db'))
d.cfg = S.config()
d.projects = S.Projects(d.cfg)
d.unplaced, d.wants, d.confs, d.acct_confs, d.kept = {}, {}, {}, {}, {}
d.note = lambda text, ok=True: notes.append([text, ok])
d.kept_refresh = lambda: refreshed.__setitem__(0, refreshed[0] + 1)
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
    return json.loads(text)


def told():
    out = notes[:]
    notes.clear()
    return out


plan = open(sys.argv[3], encoding='utf-8').read().replace('<R>', json.dumps(root)[1:-1])
out = []
for st in json.loads(plan):
    text = json.dumps(st)
    for real, tag in known.items():
        text = text.replace(tag, real)
    st = json.loads(text)
    do, r = st['do'], None
    if do == 'mkdir':
        os.makedirs(st['p'], exist_ok=True)
    elif do == 'cfg':
        d.cfg.update(st['set'])
    elif do == 'procs':
        procs.clear()
        procs.update({int(k): tuple(v) for k, v in st['procs'].items()})
        envs.clear()
        envs.update({int(k): v for k, v in st['envs'].items()})
    elif do == 'boot':
        boot[0] = st['at']
    elif do == 'kept':
        d.kept = st['kept']
    elif do == 'add':
        r = d.book.add(st['title'], st['folder'], st['kind'])
    elif do == 'start':
        d.book.start(st['mark'], st['kid'])
    elif do == 'space_add':
        r = d.book.space_add(st['name'], st['paths'])
    elif do == 'first_spaces':
        d.first_spaces()
        r = told()
    elif do == 'new_spaces':
        d.new_spaces(st['rows'], st['now'])
        r = sorted(told())
    elif do == 'bind':
        rows = st['rows']
        d.bind(rows, {int(k): v for k, v in st['born'].items()}, st['now'])
        r = [rows, d.acct_confs]
    elif do == 'space_act':
        r = [d.space_act(st['b']), refreshed[0], told()]
    elif do == 'space_off':
        d.space_off(st['paths'])
    elif do == 'record':
        r = {'kept': [d.book.get(k['id']) for k in d.book.all()], 'spaces': d.book.spaces(), 'first': bool(d.book.meta('spaces'))}
    elif do == 'off':
        r = [bool(d.book.meta('space-off:' + S.A.key_of('w', p))) for p in st['paths']]
    else:
        raise SystemExit(f'no such step: {do}')
    tags()
    out.append(said_of(r))
sys.stdout.write(json.dumps(out))
"#;

/// This side made as the Python's side is: the record in the world's folder, the settings of its file, the made-up
/// processes, the sessions that last as the page lists them.
struct Side {
    m: Made,
    root: String,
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

/// What this side says of a step, as the Python's side says it.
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
    py::loads(&text).unwrap()
}

fn done(d: anyhow::Result<(bool, Reply)>) -> Value {
    let (ok, v) = answer(d);
    json!([ok, v])
}

fn told(m: &Made) -> Value {
    m.rows.take()
}

/// One step of the plan, on this side.
fn step(side: &Side, st: &Value) -> Value {
    let m = &side.m;
    let s = |k: &str| st[k].as_str().unwrap_or_else(|| panic!("{k} of {st}"));
    let list = |k: &str| st[k].as_array().unwrap().clone();
    let rows_of = |k: &str| -> Vec<Obj> { list(k).into_iter().map(obj).collect() };
    match s("do") {
        "mkdir" => {
            std::fs::create_dir_all(s("p")).unwrap();
            Value::Null
        }
        "cfg" => {
            m.cfg.set(obj(st["set"].clone())).unwrap();
            Value::Null
        }
        "procs" => {
            let mut procs = m.table.procs.lock().unwrap();
            procs.clear();
            for (k, v) in st["procs"].as_object().unwrap() {
                procs.insert(
                    k.parse().unwrap(),
                    (
                        v[0].as_str().unwrap().into(),
                        v[1].as_i64().unwrap(),
                        v[2].as_f64().unwrap(),
                    ),
                );
            }
            let mut envs = m.table.envs.lock().unwrap();
            envs.clear();
            for (k, v) in st["envs"].as_object().unwrap() {
                let env = v
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(a, b)| (a.clone(), b.as_str().unwrap().to_string()));
                envs.insert(k.parse().unwrap(), env.collect());
            }
            Value::Null
        }
        "boot" => {
            *m.boot.lock().unwrap() = st["at"].as_f64().unwrap();
            Value::Null
        }
        "kept" => {
            *m.lasts.rows.lock().unwrap() = obj(st["kept"].clone());
            Value::Null
        }
        "add" => m
            .book
            .add(s("title"), s("folder"), s("kind"), None, "", None)
            .unwrap()
            .into(),
        "start" => {
            m.book.start(s("mark"), s("kid"), None).unwrap();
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
        "first_spaces" => {
            m.sp.first_spaces().unwrap();
            told(m)
        }
        "new_spaces" => {
            m.sp.new_spaces(&rows_of("rows"), st["now"].as_f64().unwrap())
                .unwrap();
            let mut notes = told(m).as_array().unwrap().clone();
            notes.sort_by_key(|n| py::dumps(n, true));
            Value::Array(notes)
        }
        "bind" => {
            let mut rows = rows_of("rows");
            let born: Born = st["born"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.parse().unwrap(), v.as_f64().unwrap()))
                .collect();
            m.sp.bind(&mut rows, &born, st["now"].as_f64().unwrap())
                .unwrap();
            json!([rows, *m.accts.0.lock().unwrap()])
        }
        "space_act" => {
            let r = done(m.sp.space_act(&obj(st["b"].clone())));
            json!([r, *m.lasts.refreshed.lock().unwrap(), told(m)])
        }
        "space_off" => {
            let paths: Vec<String> = list("paths")
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect();
            m.sp.space_off(&paths).unwrap();
            Value::Null
        }
        "record" => {
            let kept: Vec<Value> = m
                .book
                .all()
                .unwrap()
                .iter()
                .map(|k| json!(m.book.get(k["id"].as_str().unwrap()).unwrap()))
                .collect();
            let first = m
                .book
                .meta("spaces", None)
                .unwrap()
                .is_some_and(|v| !v.is_empty());
            json!({"kept": kept, "spaces": m.book.spaces().unwrap(), "first": first})
        }
        "off" => json!(
            list("paths")
                .iter()
                .map(|p| off(&m.book, p.as_str().unwrap()))
                .collect::<Vec<_>>()
        ),
        other => panic!("no such step: {other}"),
    }
}

/// The plan gone through on both sides, each in a world of its own, and what each step gave compared.
fn both_sides(plan: Vec<Value>) {
    let held = p13::serial();
    let (_py_tmp, py_root) = p13::root("spaces-py");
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
    let w = world();
    let side = Side {
        m: made_at(
            &w.dir.join("state/sessions.db"),
            Arc::new(sturnus_deck::projects::lasting),
            "/nonexistent/claude-main",
        ),
        root: w.dir.to_string_lossy().into_owned(),
    };
    let inside = |s: &str| {
        let text = py::dumps(&json!(s), true);
        text[1..text.len() - 1].to_string()
    };
    let mine: Value = py::loads(&plan_text.replace("<R>", &inside(&side.root))).unwrap();
    let (mut known, mut rust_side): (Vec<(String, String)>, Vec<Value>) = (vec![], vec![]);
    for st in mine.as_array().unwrap() {
        let mut text = py::dumps(st, true);
        for (real, tag) in &known {
            text = text.replace(tag, real);
        }
        let r = step(&side, &py::loads(&text).unwrap());
        tags(&side.m.book, &mut known);
        rust_side.push(said_of(r, &side.root, &known));
    }
    p13::same(&plan, &py_side, &rust_side);
}

#[test]
fn the_workspaces_and_the_rows_bound_as_the_python_s_are() {
    let mkdir = |p: &str| json!({"do": "mkdir", "p": format!("<R>/{p}")});
    let r = |p: &str| format!("<R>/{p}");
    // (a row as the collect leaves it, the fields bind reads)
    let row = |over: Value| {
        let mut s = session(
            json!({"transcript": "", "home": r("home/src/workspace/app"), "cwd": r("home/src/workspace/app")}),
        );
        s.extend(obj(over));
        Value::Object(s)
    };
    let mut plan = vec![];
    for p in [
        "home/src/workspace/app",
        "home/src/workspace/lib",
        "home/garden/a/.git",
        "home/garden/b/.git",
        "home/garden/a/src",
        "home/plain/one",
        "home/old/workspace/x",
        "home/notes",
        "home/kept/workspace/in",
        "home/later/workspace/z",
    ] {
        plan.push(mkdir(p));
    }
    plan.extend([
        // the workspaces found before, made the person's own once
        json!({"do": "cfg", "set": {"workspaces": [r("home/notes"), r("home/kept/workspace"), r("home/kept/workspace/in"), r("home/gone")]}}),
        json!({"do": "space_add", "name": "old", "paths": [r("home/old/workspace")]}),
        json!({"do": "space_act", "b": {"do": "archive", "id": "<S1>"}}),
        json!({"do": "first_spaces"}),
        json!({"do": "record"}),
        json!({"do": "cfg", "set": {"workspaces": [r("home/notes"), r("home/later/workspace")]}}),
        json!({"do": "first_spaces"}),
        // the folders sessions begin work in (one workspace made in a pass at most: the Python goes through the folders
        // of a pass in an order each process draws anew)
        json!({"do": "new_spaces", "now": 1000, "rows": [
            row(json!({"id": "claude:a"})),
            row(json!({"id": "claude:a2", "home": r("home/src/workspace/app/")})),
            row(json!({"id": "claude:c", "cwd": r("home/plain/one"), "home": ""})),
            row(json!({"id": "claude:d", "home": r("home/old/workspace/x")})),
            row(json!({"id": "claude:e", "home": r("home/later/workspace/z"), "parent": "claude:a"})),
            row(json!({"id": "claude:f", "home": r("home/later/workspace/z"), "state": "gone"})),
            row(json!({"id": "claude:g", "home": r("home/later/workspace/z"), "hidden": true})),
            row(json!({"id": "vim:h", "kind": "vim", "home": r("home/later/workspace/z")})),
        ]}),
        json!({"do": "new_spaces", "now": 1100, "rows": [
            row(json!({"id": "claude:a"})),
            row(json!({"id": "claude:b", "cwd": r("home/garden/a/src"), "home": null})),
        ]}),
        json!({"do": "new_spaces", "now": 1300, "rows": [row(json!({"id": "claude:a"}))]}),
        json!({"do": "record"}),
        json!({"do": "space_act", "b": {"do": "delete", "id": "<S4>"}}),
        json!({"do": "off", "paths": [r("home/src/workspace"), r("home/garden"), r("home/notes")]}),
        json!({"do": "new_spaces", "now": 5000, "rows": [row(json!({"id": "claude:a"})), row(json!({"id": "claude:z", "home": r("home/later/workspace/z")}))]}),
        json!({"do": "record"}),
        // the person's word on a workspace
        json!({"do": "space_act", "b": {"do": "add", "name": "Work", "paths": ["~/plain", " ", null, r("home/plain/one")]}}),
        json!({"do": "space_act", "b": {"do": "add", "name": "Work", "paths": [r("home/none")]}}),
        json!({"do": "space_act", "b": {"do": "add", "name": "  ", "paths": []}}),
        json!({"do": "space_act", "b": {"do": "add", "name": "Again", "paths": [r("home/plain")]}}),
        json!({"do": "space_act", "b": {"do": "rename", "id": "<S7>", "name": "  Daily\u{7}  work "}}),
        json!({"do": "space_act", "b": {"do": "rename", "id": "<S7>", "name": ""}}),
        json!({"do": "space_act", "b": {"do": "group", "id": "<S7>", "group": "tmux:a b"}}),
        json!({"do": "space_act", "b": {"do": "group", "id": "<S7>", "group": " tmux:work-2 "}}),
        json!({"do": "space_act", "b": {"do": "place_add", "id": "<S7>", "path": "~/notes/"}}),
        json!({"do": "space_act", "b": {"do": "place_add", "id": "<S7>", "path": "~/src/workspace/app"}}),
        json!({"do": "space_act", "b": {"do": "place_add", "id": "<S7>", "path": "~/no/such"}}),
        json!({"do": "space_act", "b": {"do": "place_main", "id": "<S7>", "path": r("home/src/workspace/app")}}),
        json!({"do": "space_act", "b": {"do": "place_main", "id": "<S7>", "path": r("home/elsewhere")}}),
        json!({"do": "space_act", "b": {"do": "place_drop", "id": "<S7>", "path": "~/plain"}}),
        json!({"do": "space_act", "b": {"do": "archive", "id": "<S7>"}}),
        json!({"do": "space_act", "b": {"do": "archive", "id": "<S7>", "on": false}}),
        json!({"do": "space_act", "b": {"do": "archive", "id": "w-none"}}),
        json!({"do": "space_act", "b": {"do": "spin", "id": "<S7>"}}),
        json!({"do": "space_act", "b": {"do": 7}}),
        json!({"do": "space_off", "paths": [r("home/elsewhere")]}),
        json!({"do": "off", "paths": [r("home/plain"), r("home/elsewhere"), r("home/notes")]}),
        json!({"do": "record"}),
        // each row bound to its session: the processes, what they were started for, the accounts
        json!({"do": "add", "title": "From the page", "folder": r("home/src/workspace/app"), "kind": "claude"}),
        json!({"do": "add", "title": "A Codex one", "folder": r("home/src/workspace/lib"), "kind": "codex"}),
        json!({"do": "start", "mark": "m-1", "kid": "<K1>"}),
        json!({"do": "start", "mark": "m-2", "kid": "<K2>"}),
        json!({"do": "boot", "at": 500.5}),
        json!({"do": "procs",
               "procs": {"71": ["claude", 1, 1500.25], "4242": ["codex", 1, 1200.75]},
               "envs": {"70": {"CLAUDE_CONFIG_DIR": "/nonexistent/claude-other", "STURNUS_SESSION": "<K2>", "STURNUS_NEW": "m-1"},
                        "71": {"CLAUDE_CONFIG_DIR": "/nonexistent/claude-main"},
                        "4242": {"STURNUS_SESSION": "<K2>", "STURNUS_NEW": "m-2"},
                        "900": {"STURNUS_SESSION": "<K1>", "STURNUS_NEW": "m-1"}}}),
        json!({"do": "kept", "kept": {"<K2>": {"id": "<K2>", "title": "A Codex one"}}}),
        json!({"do": "bind", "now": 2000, "born": {"70": 1000.5, "900": 900.5}, "rows": [
            row(json!({"id": "claude:one", "session": "c-one", "pid": 70, "name": "one", "title": "Mine", "transcript": r("home/c-one.jsonl")})),
            row(json!({"id": "claude:two", "session": "c-two", "pid": 71, "name": "two", "born": 1500, "at": 1990})),
            row(json!({"id": "claude:three", "session": "c-three", "pid": 72, "name": "three", "loc": null, "origin": "Terminal"})),
            row(json!({"id": "codex:T-1", "kind": "codex", "session": "T-1", "pid": 900, "window_pid": 4242, "name": "codex-1", "home": r("home/src/workspace/lib"), "cwd": r("home/src/workspace/lib")})),
            row(json!({"id": "codex:T-2", "kind": "codex", "session": "T-2", "pid": 900, "name": "codex-2", "loc": null})),
            row(json!({"id": "codex:w", "kind": "codex", "session": "", "pid": 4243, "unknown": true, "name": "codex-w", "loc": {"mux": "zellij", "session": "work", "pane": "8"}})),
            row(json!({"id": "cursor:c", "kind": "cursor", "session": "cu-1", "pid": 73, "name": "cursor-1", "loc": {"mux": "tmux", "session": "tmux-x", "pane": "%3", "sock": r("tm/none")}})),
            row(json!({"id": "new:m9", "starting": true, "kept": "s-card", "pid": 74})),
            row(json!({"id": "claude:sub", "session": "c-sub", "pid": 75, "parent_id": "claude:one", "name": "sub"})),
            row(json!({"id": "claude:sub2", "session": "c-sub2", "parent_id": "claude:nobody", "name": "sub2"})),
            row(json!({"id": "claude:gone", "session": "c-gone", "pid": 76, "state": "gone", "name": "gone"})),
        ]}),
        json!({"do": "record"}),
        // the next pass: one moved to another pane, one out of sight, the environment changed (read once)
        json!({"do": "procs", "procs": {}, "envs": {"70": {"STURNUS_SESSION": "<K1>"}}}),
        json!({"do": "bind", "now": 2010, "born": {"70": 1000.5, "900": 900.5}, "rows": [
            row(json!({"id": "claude:one", "session": "c-one", "pid": 70, "name": "one", "loc": {"mux": "zellij", "session": "work", "pane": "4"}})),
            row(json!({"id": "codex:T-1", "kind": "codex", "session": "T-1", "pid": 900, "window_pid": 4242, "name": "codex-1"})),
        ]}),
        // long out of sight: their terminals ended (the zellij panes cannot be asked of; the tmux one is closed)
        json!({"do": "bind", "now": 3000, "born": {}, "rows": [
            row(json!({"id": "claude:one", "session": "c-one", "pid": 70, "name": "one", "loc": {"mux": "zellij", "session": "work", "pane": "4"}})),
        ]}),
        json!({"do": "bind", "now": 3020, "born": {}, "rows": [
            row(json!({"id": "claude:one", "session": "c-one", "pid": 70, "name": "one", "loc": {"mux": "zellij", "session": "work", "pane": "4"}})),
        ]}),
        // a restart since: what was open before it ended with it
        json!({"do": "boot", "at": 3025.5}),
        json!({"do": "bind", "now": 3030, "born": {"81": 3026.5}, "rows": [
            row(json!({"id": "claude:new", "session": "c-new", "pid": 81, "name": "new"})),
        ]}),
        json!({"do": "bind", "now": 3040, "born": {}, "rows": []}),
        json!({"do": "record"}),
    ]);
    both_sides(plan);
}
