//! The sessions' part. The Python's tests of it, ported under their own names (`tests/test_app.py`, the class
//! `Unreported`: what a window is before its hooks report, a shared service that reports to another mailbox), and a
//! collect, the actions and the channels in a world made up for the test. (How the whole state compares with the
//! Python's on the same world is the state differ's: `tests/contract/state_differ.py`.)
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are: no test reads the person's
//! mailbox, settings or conversations, starts an agent, or runs Zellij or tmux (the stand-in for `run()` starts
//! nothing).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::api::{self, Obj, Sessions};
use sturnus_deck::config::Config;
use sturnus_deck::sessions::world::{Here, came_up};
use sturnus_deck::sessions::{Hub, With, lock_issues, talk::Talk, window};
use sturnus_deck::web::Reply;
use sturnus_store::Book;
use sturnus_terms::{Env, Loc, Procs, Ran, Terms};

// ---------- the world of a test ----------

static SERIAL: Mutex<()> = Mutex::new(());
static N: AtomicUsize = AtomicUsize::new(0);
static TMP: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    tempfile::Builder::new()
        .prefix("sturnus-sessions-")
        .tempdir()
        .expect("a temporary folder")
});

/// The folders of one test, and the lock that keeps the tests of this file one at a time (they share the
/// environment).
struct World {
    dir: PathBuf,
    _held: MutexGuard<'static, ()>,
}

fn world() -> World {
    let held = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::fs::canonicalize(TMP.path())
        .unwrap()
        .join(format!("w{}", N.fetch_add(1, Ordering::Relaxed)));
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "ws/demo",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let p = |x: &str| dir.join(x).to_string_lossy().into_owned();
    // SAFETY: the tests of this file hold SERIAL while they run, and nothing else in this process reads or writes
    // the environment meanwhile.
    unsafe {
        std::env::set_var("HOME", p("home"));
        std::env::set_var("AMAIL_HOME", p("mail"));
        std::env::set_var("STURNUS_CACHE", p("cache"));
        std::env::set_var("STURNUS_CONF", p("conf/config.json"));
        std::env::set_var("AMAIL_CLAUDE_SESSIONS", p("claude"));
        std::env::set_var("STURNUS_TASKS", p("state/tasks.db"));
        std::env::set_var("STURNUS_SESSIONS", p("state/sessions.db"));
        std::env::set_var("STURNUS_DRY", "1");
        for k in [
            "CLAUDE_CONFIG_DIR",
            "CODEX_HOME",
            "ZELLIJ",
            "ZELLIJ_SESSION_NAME",
            "ZELLIJ_PANE_ID",
            "TMUX",
            "TMUX_PANE",
            "AMAIL_NAME",
        ] {
            std::env::remove_var(k);
        }
    }
    World { dir, _held: held }
}

impl World {
    fn p(&self, x: &str) -> String {
        self.dir.join(x).to_string_lossy().into_owned()
    }
}

fn put(file: impl AsRef<Path>, v: &Value) {
    let file = file.as_ref();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, serde_json::to_string(v).unwrap()).unwrap();
}

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

// ---------- a table of processes in place of the machine's (the Python's tests patch `S.procs`, `S.env_of`) ----------

#[derive(Clone, Default)]
struct P {
    pid: i64,
    comm: String,
    ppid: i64,
    start: f64,
    args: Vec<String>,
    env: HashMap<String, String>,
    cwd: Option<String>,
}

fn proc(pid: i64, comm: &str, args: &[&str]) -> P {
    P {
        pid,
        comm: comm.into(),
        ppid: 1,
        start: 100.0,
        args: args.iter().map(|a| a.to_string()).collect(),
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

    fn env(&self, pid: i64, k: &str, v: &str) {
        let mut t = self.0.lock().unwrap();
        t.iter_mut()
            .find(|p| p.pid == pid)
            .unwrap()
            .env
            .insert(k.into(), v.into());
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
        self.find(pid).map(|p| p.args)
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.find(pid).map(|p| p.env).unwrap_or_default()
    }
    fn proc_cwd(&self, pid: i64) -> Option<String> {
        self.find(pid).and_then(|p| p.cwd)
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

/// What `run()` was asked to run, in order.
type Asked = Arc<Mutex<Vec<Vec<String>>>>;

/// The terminals over a table of processes, with a `run()` that starts nothing and says every program failed (no
/// Zellij, no tmux); what it was asked to run is kept.
fn terms(table: Vec<P>) -> (Arc<Terms>, Arc<Table>, Asked) {
    let table = Arc::new(Table(Mutex::new(table)));
    let ran: Asked = Arc::default();
    let kept = ran.clone();
    let run = move |argv: &[String], _timeout: u64, _env: Option<&Env>| {
        kept.lock().unwrap().push(argv.to_vec());
        Ran::new(1, "", "")
    };
    let cache = sturnus_base::paths::cache();
    let t = sturnus_terms::setup(
        Arc::new(|| json!({})),
        &cache,
        cache.join("none.wasm"),
        "0.0.0",
    )
    .with_procs(table.clone())
    .with_run(Arc::new(run));
    (Arc::new(t), table, ran)
}

// ---------- stand-ins for the parts below the sessions' ----------

/// One workspace (`ws`) with one project (`demo`) in it: a session whose folder is in the project is on it.
struct OneProject {
    ws: String,
    manual: Mutex<Vec<(String, String)>>,
}

impl OneProject {
    fn wkey(&self) -> String {
        sturnus_mail::key_of("w", &self.ws)
    }

    /// (a project's key as amail makes one: its channel goes by it)
    fn pkey(&self) -> String {
        sturnus_mail::key_of("p", &format!("{}/demo", self.ws))
    }

    fn demo(&self) -> Obj {
        obj(
            json!({"key": self.pkey(), "name": "demo", "path": format!("{}/demo", self.ws), "git": true, "workspace": self.ws}),
        )
    }
}

impl api::Projects for OneProject {
    fn known(&self) -> Obj {
        obj(json!({self.pkey(): self.demo()}))
    }
    fn known_of(&self, key: &str) -> Option<Obj> {
        (key == self.pkey()).then(|| self.demo())
    }
    fn ws_channel(&self, wkey: &str) -> Option<Obj> {
        (wkey == self.wkey())
            .then(|| obj(json!({"key": wkey, "name": "ws", "path": self.ws, "kind": "workspace"})))
    }
    fn r#where(&self, _p: &str) -> Obj {
        Obj::new()
    }
    fn attribute(&self, s: &mut Obj) -> bool {
        let here = s
            .get("cwd")
            .and_then(Value::as_str)
            .is_some_and(|c| c.starts_with(&self.ws));
        if here {
            s.insert("project".into(), self.pkey().into());
            s.insert("workspace".into(), self.wkey().into());
        }
        here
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
        vec![self.demo()]
    }
    fn set_manual(&self, sid: &str, value: &str) {
        self.manual.lock().unwrap().push((sid.into(), value.into()));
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

struct Made {
    hub: Arc<Hub>,
    projects: Arc<OneProject>,
    ran: Asked,
}

/// What a test's world holds: a Codex session the hooks named (in no pane), and a Claude Code session its own list
/// names (this very process stands for it: it is alive).
fn seed(w: &World) {
    let now = sturnus_base::now();
    let me = i64::from(std::process::id());
    // (a Codex thread the person talks in has a file; one with none is the desktop app's own short run, and no session)
    let thread = w.p("home/rollout-T-1.jsonl");
    let first = json!({"type": "session_meta", "payload": {"id": "T-1", "cwd": w.p("ws/demo"), "originator": "codex_exec"}});
    std::fs::write(&thread, first.to_string() + "\n").unwrap();
    put(
        w.dir.join("mail/board/codex-1.json"),
        &json!({"name": "codex-1", "kind": "codex", "session": "T-1", "state": "working", "since": now - 30.0, "at": now - 5.0,
                "cwd": w.p("ws/demo"), "pid": 4242, "transcript": thread}),
    );
    put(
        w.dir.join(format!("claude/{me}.json")),
        &json!({"pid": me, "sessionId": "C-1", "name": "claude-1", "cwd": w.p("ws/demo"), "status": "idle", "kind": "interactive",
                "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 90.0) * 1000.0}),
    );
}

/// A hub in the test's world.
fn made(w: &World) -> Made {
    seed(w);
    let (terms, _, ran) = terms(vec![]);
    let projects = Arc::new(OneProject {
        ws: w.p("ws"),
        manual: Mutex::default(),
    });
    let hub = Arc::new(Hub::new(With {
        cfg: Arc::new(Config::load()),
        terms,
        book: Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap()),
        projects: projects.clone(),
        accounts: Arc::new(NoAccounts),
        amail: vec!["/usr/bin/false".into()],
    }));
    Made { hub, projects, ran }
}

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

fn act(hub: &Arc<Hub>, what: &str, body: Value) -> (bool, String) {
    line(hub.act(what, &obj(body)))
}

// ---------- the Python's tests (class Unreported) ----------

fn pane() -> Loc {
    Loc {
        mux: "zellij".into(),
        session: "work".into(),
        pane: "3".into(),
        sock: None,
    }
}

fn session(over: Value) -> Obj {
    let mut s = obj(
        json!({"id": "claude:s1", "name": "s1", "kind": "claude", "session": "s1", "state": "idle", "at": 0, "cwd": "/r"}),
    );
    s.extend(obj(over));
    s
}

#[test]
fn test_a_window_with_no_conversation_yet_is_still_starting_and_one_with_a_conversation_is_up() {
    let _w = world();
    let pane = pane();
    let card =
        obj(json!({"id": "new:m1", "loc": pane.to_value(), "unknown": true, "starting": true}));
    let bare = window("codex", 4242, Some(&pane), 10.0, Some("/r"), None, None);
    assert!(!came_up(Some(&pane), &[card, bare])); // (before its first word: the card stays)
    // (it shows a conversation: a session)
    assert!(came_up(
        Some(&pane),
        &[window(
            "codex",
            4242,
            Some(&pane),
            10.0,
            Some("/r"),
            Some("/r/none.jsonl"),
            Some("T-1")
        )]
    ));
    assert!(came_up(
        Some(&pane),
        &[session(json!({"loc": pane.to_value()}))]
    )); // (its hooks named it)
    let other = Loc {
        pane: "9".into(),
        ..pane.clone()
    };
    assert!(!came_up(
        Some(&other),
        &[session(json!({"loc": pane.to_value()}))]
    ));
    assert!(!came_up(None, &[session(json!({"loc": null}))]));
}

#[test]
fn test_a_shared_service_that_reports_to_another_mailbox_is_noticed() {
    let w = world();
    let home = w.p("mail");
    let mut table = vec![
        proc(1, "codex", &["codex", "look into the app-server"]),
        proc(2, "codex", &["codex", "resume", "T-1"]),
        proc(
            3,
            "codex",
            &["codex", "-c", "x=1", "app-server", "--listen", "unix://"],
        ),
        proc(4, "codex", &["codex", "app-server", "daemon"]),
    ];
    for (p, h) in table
        .iter_mut()
        .zip(["/tmp/a-window", "/tmp/a-window", &home, &home])
    {
        p.env.insert("AMAIL_HOME".into(), h.into());
    }
    let (t, table, _) = terms(table);
    let ps = t.procs();
    assert_eq!(ps.len(), 4);
    let here = Here::new(t.clone());
    assert_eq!(here.codex_elsewhere(&ps), ""); // (windows are not asked; the service reports here)
    // each deck shows the windows of its own world: one whose environment names another mailbox is another instance's
    assert_eq!(
        ps.iter()
            .map(|p| here.reports_here(p.pid, p.start))
            .collect::<Vec<_>>(),
        [false, false, true, true]
    );
    // (none named: the usual one)
    assert_eq!(
        here.reports_here(9, 100.0),
        sturnus_mail::home() == sturnus_mail::usual_home()
    );
    assert_eq!(here.codex_silent(&ps), json!({"why": "hooks"}));
    here.forget();
    table.env(4, "AMAIL_HOME", "/tmp/st-trial/mail");
    assert_eq!(here.codex_elsewhere(&ps), ""); // (the desktop app's own service is not the one the windows share)
    table.env(3, "AMAIL_HOME", "/tmp/st-trial/mail");
    here.forget();
    assert_eq!(here.codex_elsewhere(&ps), "/tmp/st-trial/mail");
    assert_eq!(
        here.codex_silent(&ps),
        json!({"why": "elsewhere", "home": "/tmp/st-trial/mail"})
    );
}

// ---------- this port's own ----------

#[test]
fn a_window_says_where_it_is_and_is_busy_while_its_conversation_is_written() {
    let w = world();
    let pane = Loc {
        mux: "tmux".into(),
        session: "tmux:work".into(),
        pane: "%3".into(),
        sock: Some("/tmp/s".into()),
    };
    let thread = w.p("thread.jsonl");
    std::fs::write(&thread, "").unwrap();
    let s = window(
        "codex",
        7,
        Some(&pane),
        10.0,
        Some("/r"),
        Some(&thread),
        Some("T-9"),
    );
    assert_eq!(s["id"], "codex-window:7");
    assert_eq!(s["name"], "Codex · work:%3"); // (a tmux group is shown by its own name)
    assert_eq!(
        (&s["state"], &s["unknown"], &s["session"]),
        (&json!("working"), &json!(true), &json!("T-9"))
    );
    let bare = window("cursor", 8, None, 10.0, None, None, None);
    assert_eq!(bare["name"], "Cursor · pid 8");
    assert_eq!(
        (&bare["state"], &bare["since"], &bare["transcript"]),
        (&json!("idle"), &json!(10.0), &Value::Null)
    );
}

#[test]
fn what_claude_code_sessions_tell_each_other_is_read_once_from_where_the_last_reading_ended() {
    let w = world();
    let f = w.p("c.jsonl");
    let row = |from: &str, text: &str, at: &str| {
        let said = format!(
            "<cross-session-message from-name=\"{from}\" kind=\"note\">{text}</cross-session-message>"
        );
        json!({"timestamp": at, "message": {"content": [{"type": "text", "text": said}]}})
            .to_string()
            + "\n"
    };
    std::fs::write(
        &f,
        row("a", " 第一句 ", "2026-01-02T03:04:05.000Z") + "{\"other\": 1}\n",
    )
    .unwrap();
    let mut talk = Talk::new();
    talk.scan_claude("b", &f).unwrap();
    talk.scan_claude("b", &f).unwrap(); // (nothing new: nothing taken twice)
    let mut more = std::fs::read_to_string(&f).unwrap();
    more += &row("a", " 第一句 ", "2026-01-02T03:04:06.000Z"); // (the same words again: taken once)
    more += &row("c", "second", "no time");
    more += "{\"half a line";
    std::fs::write(&f, more).unwrap();
    talk.scan_claude("b", &f).unwrap();
    let all = talk.all();
    let said: Vec<(String, String)> = all
        .iter()
        .map(|m| {
            (
                m["from"].as_str().unwrap().to_string(),
                m["text"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [("c".into(), "second".into()), ("a".into(), "第一句".into())]
    ); // (the newest first)
    assert_eq!(
        (&all[1]["to"], &all[1]["via"]),
        (&json!("b"), &json!("claude"))
    );
    assert_eq!(all[1]["at"], json!(1767323045.0)); // (the file's time is UTC)
    assert_eq!(all[1]["key"], "c:a:b:1767323045:5");
    talk.scan_claude("b", &w.p("none.jsonl")).unwrap(); // (a file that is not there: nothing)
}

#[test]
fn a_lock_whose_holder_is_gone_or_long_quiet_is_the_person_s_to_release() {
    let _w = world();
    let now = sturnus_base::now();
    let sessions = [
        session(json!({"name": "busy", "state": "working", "at": now - 9.0 * 3600.0})),
        session(json!({"name": "quiet", "state": "idle", "at": now - 5.0 * 3600.0 - 60.0})),
        session(json!({"name": "fresh", "state": "idle", "at": now - 60.0})),
        session(json!({"name": "over", "state": "gone", "at": now})),
    ];
    let lock = |holder: &str| json!({"key": "0123456789ab", "holder": holder, "branch": "main", "repo": "/r/sturnus", "since": 100});
    let locks: Vec<Value> = ["busy", "quiet", "fresh", "over", "gone-1"]
        .map(lock)
        .to_vec();
    let found = lock_issues(&sessions, &locks);
    let why: Vec<(&str, &str)> = found
        .iter()
        .map(|l| (l["holder"].as_str().unwrap(), l["why"].as_str().unwrap()))
        .collect();
    assert_eq!(
        why,
        [
            ("quiet", "quiet 5 小时没动静"),
            ("over", "over 已经退出"),
            ("gone-1", "gone-1 已经退出")
        ]
    );
    assert_eq!(found[2]["repo"], "/r/sturnus"); // (the lock itself, with why)
}

#[test]
fn a_collect_shows_what_the_hooks_and_claude_code_s_own_list_say() {
    let w = world();
    let m = made(&w);
    let pk = m.projects.pkey();
    let pk = pk.as_str();
    m.hub.collect().unwrap();
    let state = m.hub.state();
    let rows = state["sessions"].as_array().unwrap();
    let mut names: Vec<&str> = rows.iter().map(|s| s["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["claude-1", "codex-1"]);
    let codex = m
        .hub
        .find("codex:T-1")
        .expect("the session the hooks named");
    assert_eq!(
        (&codex["state"], &codex["kind"], &codex["project"]),
        (&json!("working"), &json!("codex"), &json!(pk))
    );
    assert_eq!(codex["workspace"], json!(m.projects.wkey()));
    let claude = m
        .hub
        .find_name("claude-1")
        .expect("the session Claude Code's list names");
    assert_eq!(
        (&claude["id"], &claude["state"], &claude["pid"]),
        (
            &json!("claude:C-1"),
            &json!("idle"),
            &json!(std::process::id())
        )
    );
    assert!(m.hub.find("nope").is_none() && m.hub.find_name("").is_none());
    // the workspace and its project, with how many work there
    let ws = state["workspaces"].as_array().unwrap();
    assert_eq!(ws.len(), 1);
    assert_eq!(
        (&ws[0]["name"], &ws[0]["live"], &ws[0]["projects"]),
        (&json!("ws"), &json!(2), &json!([pk]))
    );
    assert_eq!(
        (
            &state["projects"][pk]["live"],
            &state["projects"][pk]["name"]
        ),
        (&json!(2), &json!("demo"))
    );
    assert_eq!(state["projects"][pk]["workspace"], json!(m.projects.wkey()));
    // what the page needs beside the sessions, and the parts not loaded leave out what they would have said
    assert_eq!(
        (&state["me"], &state["version"], &state["pane_titles"]),
        (&json!("user"), &json!(sturnus_deck::VERSION), &json!(true))
    );
    assert_eq!(
        (
            &state["kept"],
            &state["tasks"],
            &state["queue"],
            &state["events"]
        ),
        (&json!([]), &json!([]), &json!([]), &json!([]))
    );
    assert!(sturnus_base::now() - state["at"].as_f64().unwrap() < 5.0);
    assert_eq!(m.hub.everyone().len(), 2);
    assert_eq!(m.hub.all().len(), 2);
    // amail's view of the deck
    let view = sturnus_base::get(w.dir.join("mail/deck.json")).unwrap();
    assert_eq!(view["sessions"]["codex-1"]["state"], "working");
    assert_eq!(
        view["sessions"]["codex-1"]["project"],
        json!({"key": pk, "name": "demo", "path": w.p("ws/demo"), "kind": "project"})
    );
    assert_eq!(view["sessions"]["claude-1"]["workspace"]["name"], "ws");
    // nothing was run but questions (no Zellij, no tmux here), and a second collect goes as the first
    assert!(m.ran.lock().unwrap().iter().all(|argv| {
        !argv
            .iter()
            .any(|a| a == "rename-pane" || a == "select-pane")
    }));
    m.hub.collect().unwrap();
    assert_eq!(m.hub.state()["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(m.hub.step(), 2.0);
}

#[test]
fn the_person_s_words_reach_a_session_in_no_pane_by_mail() {
    let w = world();
    let m = made(&w);
    m.hub.collect().unwrap();
    assert_eq!(
        act(&m.hub, "say", json!({"id": "codex:T-1", "text": "  "})),
        (false, "先写要说的话".into())
    );
    assert_eq!(
        act(&m.hub, "say", json!({"id": "nope", "text": "x"})),
        (false, "先写要说的话".into())
    );
    let done = m
        .hub
        .act("say", &obj(json!({"id": "codex:T-1", "text": " 看一下 "})))
        .unwrap();
    let (true, Reply::Data(d)) = done else {
        panic!("the words were not taken")
    };
    assert_eq!(d["how"], "mail");
    assert_eq!(
        d["msg"],
        "放进了 codex-1 的信箱：它不在 Zellij 或 tmux 里，下一步就会看到"
    );
    let got = sturnus_mail::take("codex-1", true, false, None).unwrap();
    assert_eq!(
        got.iter()
            .map(|x| (&x["from"], &x["text"], &x["kind"]))
            .collect::<Vec<_>>(),
        [(&json!("user"), &json!("看一下"), &json!("question"))]
    );
    // a note, to a session by its id or to a name
    assert_eq!(
        act(&m.hub, "send", json!({"id": "codex:T-1", "text": "hi"})),
        (true, "已发给 codex-1".into())
    );
    assert_eq!(
        act(&m.hub, "send", json!({"to": "claude-1", "text": "hi"})),
        (true, "已发给 claude-1".into())
    );
    assert_eq!(
        act(&m.hub, "send", json!({"to": "", "text": "hi"})),
        (false, "缺少收件人或内容".into())
    );
    assert_eq!(
        sturnus_mail::take("codex-1", true, false, None)
            .unwrap()
            .len(),
        2
    );
    // the same as another part asks it (`self.act('say', …)`)
    let (ok, _) =
        Sessions::say(&*m.hub, &obj(json!({"id": "codex:T-1", "text": "again"}))).unwrap();
    assert!(ok);
    assert_eq!(
        act(&m.hub, "jump", json!({"id": "codex:T-1"})),
        (false, "这个会话不在 Zellij 或 tmux 里".into())
    );
    assert_eq!(
        act(&m.hub, "jump", json!({})),
        (false, "找不到这个会话".into())
    );
    assert_eq!(
        act(&m.hub, "fly", json!({})),
        (false, "不认识的操作 fly".into())
    );
}

#[test]
fn a_session_is_put_on_a_project_renamed_and_stopped_only_as_the_python_lets_it() {
    let w = world();
    let m = made(&w);
    let pk = m.projects.pkey();
    let pk = pk.as_str();
    m.hub.collect().unwrap();
    assert_eq!(
        act(&m.hub, "attribute", json!({"id": "nope", "project": pk})),
        (false, "找不到这个会话".into())
    );
    assert_eq!(
        act(
            &m.hub,
            "attribute",
            json!({"id": "codex:T-1", "project": "p-0123456789ab"})
        ),
        (false, "没有这个项目".into())
    );
    assert_eq!(
        act(
            &m.hub,
            "attribute",
            json!({"id": "codex:T-1", "project": pk})
        ),
        (true, "codex-1 算作项目 demo 的会话".into())
    );
    let wkey = format!("w:{}", m.projects.wkey());
    assert_eq!(
        act(
            &m.hub,
            "attribute",
            json!({"id": "codex:T-1", "project": wkey})
        ),
        (true, "codex-1 算作工作区本身的会话".into())
    );
    assert_eq!(
        act(&m.hub, "attribute", json!({"id": "codex:T-1"})),
        (
            true,
            "codex-1 算作按它的目录和改的文件找到的项目的会话".into()
        )
    );
    let said: Vec<(String, String)> = m.projects.manual.lock().unwrap().clone();
    assert_eq!(
        said,
        [
            ("codex:T-1".into(), pk.into()),
            ("codex:T-1".into(), wkey),
            ("codex:T-1".into(), String::new())
        ]
    );

    let bad = "名字只能用字母、数字和 _ . -";
    assert_eq!(
        act(
            &m.hub,
            "rename",
            json!({"id": "codex:T-1", "name": "bad name"})
        ),
        (false, bad.into())
    );
    assert_eq!(
        act(&m.hub, "rename", json!({"id": "nope", "name": "fine"})),
        (false, bad.into())
    );
    assert_eq!(
        act(
            &m.hub,
            "rename",
            json!({"id": "claude:C-1", "name": "fine"})
        ),
        (
            false,
            "Claude 会话的名字由它自己定：在那个会话里输入 /rename fine，这里和 amail 会跟着变"
                .into()
        )
    );
    assert_eq!(
        act(
            &m.hub,
            "rename",
            json!({"id": "codex:T-1", "name": "claude-1"})
        ),
        (false, "claude-1 已经有人用了".into())
    );

    // (neither was started by another session)
    let only = "只能停止由别的会话启动、还在跑的子 agent";
    assert_eq!(
        act(&m.hub, "stop", json!({"id": "codex:T-1"})),
        (false, only.into())
    );
    assert_eq!(act(&m.hub, "stop", json!({})), (false, only.into()));

    assert_eq!(
        act(&m.hub, "titles", json!({"on": false})),
        (true, "窗格标题：关".into())
    );
    assert_eq!(m.hub.cfg.get("pane_titles"), json!(false));
    assert_eq!(
        sturnus_base::get(w.dir.join("conf/config.json")).unwrap()["pane_titles"],
        false
    );
    assert_eq!(
        act(&m.hub, "titles", json!({"on": 1})),
        (true, "窗格标题：开".into())
    );
}

#[test]
fn a_push_lock_is_released_only_by_its_key_and_from_the_holder_the_page_saw() {
    let w = world();
    let m = made(&w);
    let f = w.dir.join("mail/locks/0123456789ab.json");
    put(
        &f,
        &json!({"key": "0123456789ab", "holder": "gone-1", "branch": "main", "repo": "/r/sturnus", "since": 100}),
    );
    let gone = "这把锁已经不在了";
    assert_eq!(
        act(&m.hub, "unlock", json!({"key": "../locks/0123456789ab"})),
        (false, gone.into())
    );
    assert_eq!(
        act(&m.hub, "unlock", json!({"key": "0123456789ac"})),
        (false, gone.into())
    );
    assert_eq!(
        act(
            &m.hub,
            "unlock",
            json!({"key": "0123456789ab", "holder": "other"})
        ),
        (false, "这把锁现在是 gone-1 的了：不释放".into())
    );
    assert!(f.exists());
    assert_eq!(
        act(
            &m.hub,
            "unlock",
            json!({"key": "0123456789ab", "holder": "gone-1"})
        ),
        (true, "释放了 gone-1 在 sturnus 上的 main 推送锁".into())
    );
    assert!(!f.exists());
    assert_eq!(
        act(&m.hub, "unlock", json!({"key": "0123456789ab"})),
        (false, gone.into())
    );
}

#[test]
fn the_person_posts_to_a_channel_and_starts_and_ends_a_discussion() {
    let w = world();
    let m = made(&w);
    let pk = m.projects.pkey();
    let pk = pk.as_str();
    m.hub.collect().unwrap();
    assert_eq!(
        act(
            &m.hub,
            "board_post",
            json!({"key": "p-0123456789ab", "text": "x"})
        ),
        (false, "没有这个讨论区".into())
    );
    assert_eq!(
        act(&m.hub, "board_post", json!({"key": pk, "text": " "})),
        (false, "先写要说的话".into())
    );
    // (a project's channel nobody has posted to yet is made by the first post)
    assert_eq!(
        act(&m.hub, "board_post", json!({"key": pk, "text": "大家好"})),
        (true, "发到了 demo 的讨论区".into())
    );
    assert_eq!(
        act(&m.hub, "topic_new", json!({"key": pk, "title": " "})),
        (false, "给讨论起个题目".into())
    );
    assert_eq!(
        act(
            &m.hub,
            "topic_new",
            json!({"key": pk, "title": "T", "max": "x"})
        ),
        (false, "invalid literal for int() with base 10: 'x'".into())
    );
    let done = m.hub.act("topic_new", &obj(json!({"key": pk, "title": " 怎么分工 ", "text": "先说想法", "invite": ["codex-1", "bad name", 7]}))).unwrap();
    let d = match done {
        (true, Reply::Data(d)) => d,
        (ok, Reply::Msg(m)) => panic!("no discussion was started: {ok} {m}"),
        (ok, Reply::Data(d)) => panic!("no discussion was started: {ok} {d:?}"),
    };
    assert_eq!(d["msg"], "在 demo 发起了讨论「怎么分工」，叫了 codex-1");
    let tid = d["topic"].as_str().unwrap().to_string();
    // the page's view of the channels, after the next collect: nothing of the person's own is new to them
    m.hub.collect().unwrap();
    let boards = m.hub.state()["boards"].clone();
    let b = &boards[pk];
    assert_eq!(
        (&b["name"], &b["kind"], &b["unread"], &b["calls"]),
        (&json!("demo"), &json!("project"), &json!(0), &json!(0))
    );
    assert_eq!(
        b["topics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (&t["id"], &t["title"]))
            .collect::<Vec<_>>(),
        [(&json!(tid), &json!("怎么分工"))]
    );
    assert_eq!(b["last"]["from"], "user");
    assert_eq!(
        act(&m.hub, "topic_close", json!({"key": pk, "topic": "nope"})),
        (false, "no discussion nope".into())
    );
    assert_eq!(
        act(&m.hub, "topic_close", json!({"key": pk, "topic": tid})),
        (true, "讨论「怎么分工」结束了".into())
    );
    let (ok, Reply::Data(d)) = m.hub.act("board_seen", &obj(json!({"key": pk}))).unwrap() else {
        panic!()
    };
    assert!(ok && d.is_empty());
    // (a workspace's channel, by its key)
    assert_eq!(
        act(
            &m.hub,
            "board_post",
            json!({"key": m.projects.wkey(), "text": "hi"})
        ),
        (true, "发到了 ws 的讨论区".into())
    );
}

// ---------- the part as a plugin: its routes and actions on the web side, its collect as a loop ----------

#[test]
fn the_plugin_answers_the_page_and_goes_with_its_routes() {
    use sturnus_deck::access::Access;
    use sturnus_deck::sessions::{Parts, plugin};
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    seed(&w);
    let ws = w.p("ws");
    let pk = sturnus_mail::key_of("p", &w.p("ws/demo"));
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
    let book = Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap());
    let (terms, _, _) = terms(vec![]);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask =
            |method: &str, path: &str, more: &[(&str, &str)], body: Option<Value>| -> Answer {
                let mut h = vec![
                    ("Host", "127.0.0.1:7788"),
                    ("Cookie", cookie.as_str()),
                    ("X-Deck", "1"),
                ];
                h.extend_from_slice(more);
                let mut req = Req::new(method, path, "127.0.0.1", &h);
                req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
                web.handle(&req)
            };
        let json_of = |a: &Answer| -> Value { serde_json::from_slice(&a.body).unwrap() };

        let (web_, book_) = (web.clone(), book.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(Config::load()))?;
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::ACCOUNTS,
                Arc::new(Arc::new(NoAccounts) as Arc<dyn api::Accounts>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let part = plugin(Parts {
            projects: Box::new(move |_| {
                Arc::new(OneProject {
                    ws: ws.clone(),
                    manual: Mutex::default(),
                })
            }),
            terms,
            amail: vec!["/usr/bin/false".into()],
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();

        // the state, once the first collect is through; asked again with its mark, it has not changed
        let mut state = Value::Null;
        for _ in 0..100 {
            state = json_of(&ask("GET", "/api/state", &[], None));
            if state["sessions"].as_array().is_some_and(|s| s.len() == 2) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(
            state["sessions"].as_array().map(Vec::len),
            Some(2),
            "{state}"
        );
        assert_eq!(state["version"], sturnus_deck::VERSION);
        let a = ask("GET", "/api/state", &[], None);
        let mark = a
            .header("ETag")
            .expect("the state carries its mark")
            .to_string();
        let again = ask("GET", "/api/state", &[("If-None-Match", &mark)], None);
        assert!(matches!(again.status, 200 | 304)); // (a collect may have come between the two)
        assert_eq!(
            Req::new(
                "GET",
                "/api/state",
                "127.0.0.1",
                &[("Host", "127.0.0.1:7788")]
            )
            .header("Cookie"),
            None
        );
        assert_eq!(
            web.handle(&Req::new(
                "GET",
                "/api/state",
                "127.0.0.1",
                &[("Host", "127.0.0.1:7788")]
            ))
            .status,
            401
        );

        // a pane's screen and a terminal, of a session in no pane
        let a = ask("GET", "/api/screen?id=codex:T-1", &[], None);
        assert_eq!(
            (a.status, json_of(&a)),
            (
                404,
                json!({"ok": false, "msg": "它不在 Zellij 或 tmux 的窗格里"})
            )
        );
        let a = ask("GET", "/api/term?id=codex:T-1", &[], None);
        assert_eq!(
            (a.status, json_of(&a)),
            (403, json!({"ok": false, "msg": "forbidden"}))
        ); // (no socket asked for)
        let socket = [
            ("Upgrade", "websocket"),
            ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
            ("Origin", "http://127.0.0.1:7788"),
        ];
        let a = ask("GET", "/api/term?id=codex:T-1", &socket, None);
        assert_eq!(
            (a.status, json_of(&a)),
            (404, json!({"ok": false, "msg": "不在 Zellij 或 tmux 里"}))
        );
        let elsewhere = [
            ("Upgrade", "websocket"),
            ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
            ("Origin", "http://127.0.0.1:9999"),
        ];
        assert_eq!(
            ask("GET", "/api/term?id=codex:T-1", &elsewhere, None).status,
            403
        ); // (another port's page)
        assert_eq!(
            ask("GET", "/api/term?group=none&pane=3", &socket, None).status,
            404
        );

        // an action, and its line on the page's events at the next collect
        let a = ask(
            "POST",
            "/api/send",
            &[],
            Some(json!({"id": "codex:T-1", "text": "hi"})),
        );
        assert_eq!(json_of(&a), json!({"ok": true, "msg": "已发给 codex-1"}));
        let a = ask(
            "POST",
            "/api/say",
            &[],
            Some(json!({"id": "codex:T-1", "text": "看一下"})),
        );
        assert_eq!(
            (&json_of(&a)["ok"], &json_of(&a)["how"]),
            (&json!(true), &json!("mail"))
        );
        let mut events = Value::Null;
        for _ in 0..100 {
            events = json_of(&ask("GET", "/api/state", &[], None))["events"].clone();
            if events.as_array().is_some_and(|e| !e.is_empty()) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(
            (&events[0]["text"], &events[0]["ok"]),
            (&json!("已发给 codex-1"), &json!(true)),
            "{events}"
        );

        // a channel: none yet, then the person's first post
        let none = json_of(&ask("GET", &format!("/api/board?key={pk}"), &[], None));
        assert_eq!(
            none,
            json!({"meta": null, "posts": [], "topics": [], "members": []})
        );
        let a = ask(
            "POST",
            "/api/board_post",
            &[],
            Some(json!({"key": pk, "text": "大家好"})),
        );
        assert_eq!(
            json_of(&a),
            json!({"ok": true, "msg": "发到了 demo 的讨论区"})
        );
        let b = json_of(&ask("GET", &format!("/api/board?key={pk}"), &[], None));
        assert_eq!(
            (
                &b["meta"]["name"],
                &b["posts"][0]["text"],
                &b["posts"][0]["from"]
            ),
            (&json!("demo"), &json!("大家好"), &json!("user"))
        );
        assert_eq!(b["members"], json!([])); // (the person is not listed among its sessions)

        // the part goes: its routes and actions with it
        fiber.dispose().await;
        assert_ne!(ask("GET", "/api/state", &[], None).status, 200);
        assert_ne!(
            json_of(&ask(
                "POST",
                "/api/send",
                &[],
                Some(json!({"to": "codex-1", "text": "x"}))
            ))["ok"],
            json!(true)
        );
    }));
}
