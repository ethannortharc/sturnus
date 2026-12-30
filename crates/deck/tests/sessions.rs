//! The sessions' part. The Python's tests of it, ported under their own names (`tests/test_app.py`, the class
//! `Unreported`: what a window is before its hooks report, a shared service that reports to another mailbox), and a
//! collect, the actions and the channels in a world made up for the test. (How the whole state compares with the
//! Python's on the same world is the state differ's: `tests/contract/state_differ.py`.)
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are: no test reads the person's
//! mailbox, settings or conversations, starts an agent, or runs Zellij or tmux (the stand-in for `run()` starts
//! nothing).

mod p16;
mod page;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::api::{self, Obj, Sessions};
use sturnus_deck::config::Config;
use sturnus_deck::deck_said::{self, Kind, Offer};
use sturnus_deck::kept::Keep;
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

/// The processes; and what happens, once, while the deck looks through what one of them started.
#[derive(Default)]
struct Table(Mutex<Vec<P>>, Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl Table {
    /// The process PID is another by now: the program COMM, begun just now.
    fn another(&self, pid: i64, comm: &str) {
        let mut t = self.0.lock().unwrap();
        t.retain(|p| p.pid != pid);
        let mut p = proc(pid, comm, &[comm]);
        p.start = sturnus_base::now();
        t.push(p);
    }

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
        let meanwhile = self.1.lock().unwrap().take();
        if let Some(does) = meanwhile {
            does();
        }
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
    let table = Arc::new(Table(Mutex::new(table), Mutex::default()));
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

#[test]
fn with_the_usual_mailbox_another_user_s_a_window_that_names_none_is_still_this_deck_s() {
    // Where the usual mailbox is not a folder of this user's (here a link, as another user could leave one), every
    // program comes to the mailbox apart from it, the deck too. A window that names no mailbox was still held to
    // report to the usual one: with the deck's own mail apart, no Codex window was listed or typed into.
    let w = world();
    let usual = PathBuf::from(w.p("usual"));
    std::os::unix::fs::symlink(w.p("somebody-s"), &usual).unwrap();
    let (t, table, _) = terms(vec![proc(9, "codex", &["codex"])]);
    let here = Here::placed(t.clone(), usual.clone(), PathBuf::from(w.p("mail")));
    assert!(here.reports_here(9, 100.0));
    // (and one that names the usual place outright comes to the same)
    table.env(9, "AMAIL_HOME", &usual.to_string_lossy());
    here.forget();
    assert!(here.reports_here(9, 100.0));
    // (the usual mailbox this user's, or not there yet: a window that names none is the installed deck's, and this
    // deck, on a mailbox of its own, shows none of it)
    table.env(9, "AMAIL_HOME", "");
    std::fs::remove_file(&usual).unwrap();
    let beside = Here::placed(t, usual, PathBuf::from(w.p("apart")));
    assert!(!beside.reports_here(9, 100.0));
}

#[test]
fn a_trial_deck_does_not_tell_of_the_person_s_own_codex_service() {
    // `codex_silent` reads the environment of every `codex app-server --listen` on the machine: a deck tried out on a
    // mailbox of its own found the person's own service (it names no mailbox: the usual one) and said its silent
    // windows report "elsewhere", where the page's advice (restart that service in a plain terminal) would cut off the
    // person's Codex sessions and change nothing for the trial. A deck on the usual mailbox (the installed service has
    // nothing else in its environment) is told as before: for it such a service is its own.
    let w = world();
    assert_ne!(
        sturnus_base::py::realpath(&w.p("mail")),
        sturnus_base::py::realpath(&sturnus_mail::usual_home().to_string_lossy())
    );
    let service = proc(3, "codex", &["codex", "app-server", "--listen", "unix://"]);
    let (t, table, _) = terms(vec![service]);
    let ps = t.procs();
    let here = Here::new(t.clone());
    assert_eq!(here.codex_elsewhere(&ps), ""); // (none named: the usual mailbox, the person's own)
    assert_eq!(here.codex_silent(&ps), json!({"why": "hooks"}));
    table.env(
        3,
        "AMAIL_HOME",
        &sturnus_mail::usual_home().to_string_lossy(),
    );
    here.forget();
    assert_eq!(here.codex_elsewhere(&ps), ""); // (named outright: the same)
    table.env(3, "AMAIL_HOME", "/tmp/st-other-trial/mail");
    here.forget();
    assert_eq!(here.codex_elsewhere(&ps), "/tmp/st-other-trial/mail"); // (one another trial started still is)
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
    let bare = window("codex", 8, None, 10.0, None, None, None);
    assert_eq!(bare["name"], "Codex · pid 8");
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

/// Fixed in 0.45.1: a message between Claude Code sessions is read to its line's end, and timed exactly. (The Python
/// cut what it read with `splitlines()`, which breaks a line at U+2028, U+2029 and U+0085 too, characters JSON allows
/// raw in a string: a message holding one was lost. And it read the line's time, which is UTC, as local time less
/// `time.timezone`: an hour early while summer time is in force.)
#[test]
fn fixed_a_message_between_claude_code_sessions_is_read_whole_and_timed_exactly() {
    let w = world();
    let f = w.p("c.jsonl");
    let said = "<cross-session-message from-name=\"a\" kind=\"note\">one\u{2028}two\u{0085}three\u{2029}four</cross-session-message>";
    let row = json!({"timestamp": "2026-07-02T03:04:05.000Z", "message": {"content": [{"type": "text", "text": said}]}});
    std::fs::write(&f, row.to_string() + "\n").unwrap();
    // (the characters stand raw in the file, as Claude Code writes them)
    let raw = std::fs::read(&f).unwrap();
    assert!(raw.windows(3).any(|b| b == "\u{2028}".as_bytes()));
    let mut talk = Talk::new();
    talk.scan_claude("b", &f).unwrap();
    let all = talk.all();
    assert_eq!(all.len(), 1, "{all:?}");
    let text = all[0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("one") && text.ends_with("four"),
        "{text:?}"
    );
    // (a day of July: summer time where the machine keeps it, and the time is the file's all the same)
    assert_eq!(
        all[0]["at"],
        json!(sturnus_base::py::timegm((2026, 7, 2, 3, 4, 5)) as f64)
    );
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

/// The matters' part as far as the loop asks it: the record of matters, over the test's own record.
struct Rec(Arc<sturnus_matters::Matters>);

impl api::Matters for Rec {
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
        Ok(())
    }
    fn matters_tasks_anew(&self) {}
}

/// The loop has the record go through what was said since, off the loop (`Hub::record_tick`): the sessions' list
/// says which project a session's work is on with nobody reading the desk. One going-through that fails is said on
/// the page, once for as long as it fails the same way.
#[test]
fn the_loop_has_the_record_gone_through_with_the_desk_not_open() {
    let w = world();
    let m = made(&w);
    // (the test's own folders counted as no temporary ones: a session in one is a trial, on no matter)
    let was = sturnus_matters::temp_dirs();
    sturnus_matters::set_temp(&[]);
    let home = w.p("rec-home");
    let app = format!("{home}/work/app");
    std::fs::create_dir_all(format!("{app}/.git")).unwrap();
    let book = Arc::new(Book::new(Some(&w.dir.join("rec-home/sessions.db"))).unwrap());
    let roots = Arc::new(sturnus_matters::Roots::new(Some(&home), &[]));
    let record =
        Arc::new(sturnus_matters::Matters::new(book.clone(), Some(roots), None, None).unwrap());
    let k = book
        .add(
            "The list",
            &format!("{home}/work"),
            "claude",
            None,
            "lister",
            Some(1000.0),
        )
        .unwrap();
    book.say(
        &k,
        1,
        "/none/lister.jsonl",
        0,
        &[
            json!({"who": "user", "text": "fix the list", "at": 1010.0}),
            json!({"who": "tool", "text": format!("Edit({app}/list.py)"), "at": 1011.0}),
        ],
        0,
        false,
    )
    .unwrap();
    assert!(record.of_sessions().unwrap().is_empty());
    m.hub
        .matters
        .set(Some(Arc::new(Rec(record.clone())) as Arc<dyn api::Matters>));
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let t = std::time::Instant::now();
        while !done() {
            assert!(t.elapsed().as_secs() < 20, "waited 20 s for {what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    // (asked: it does not wait for the going-through, which is done a moment later; asked again within the time
    // between two, nothing is started)
    let t = std::time::Instant::now();
    m.hub.record_tick(3600.0);
    assert!(t.elapsed().as_secs_f64() < 5.0);
    until("the session's project", &|| {
        record.of_sessions().unwrap().contains_key(&k)
    });
    assert_eq!(
        record.of_sessions().unwrap()[&k]["id"],
        json!(sturnus_matters::Matters::mid("repo", &app))
    );
    book.say(
        &k,
        1,
        "/none/lister.jsonl",
        2,
        &[json!({"who": "user", "text": "and again", "at": 1020.0})],
        0,
        false,
    )
    .unwrap();
    m.hub.record_tick(3600.0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let went = |c: &rusqlite::Connection| {
        sturnus_store::py::dicts(c, "SELECT n FROM went WHERE kept = ?", [k.as_str()])
    };
    assert_eq!(book.read(went).unwrap().len(), 1);
    // (when it is time again: gone through)
    until("the second word", &|| {
        m.hub.record_tick(0.0);
        book.read(went).unwrap().len() == 2
    });
    // (one that fails is said on the page by the next asking, and once)
    let said = || -> usize {
        m.hub.collect().unwrap();
        m.hub.state()["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                let t = e["text"].as_str().unwrap_or("");
                t.contains("Going through the record failed") || t.contains("整理会话记录时出错")
            })
            .count()
    };
    assert_eq!(said(), 0);
    book.tx(|c| {
        c.execute("DROP TABLE went_seen", [])?;
        Ok(())
    })
    .unwrap();
    until("the failure said", &|| {
        m.hub.record_tick(0.0);
        said() > 0
    });
    for _ in 0..5 {
        m.hub.record_tick(0.0);
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    assert_eq!(said(), 1);
    let was: Vec<&str> = was.iter().map(String::as_str).collect();
    sturnus_matters::set_temp(&was);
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
    let got = sturnus_mail::take("codex-1", true, false, None, sturnus_mail::Held::Leave).unwrap();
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
        sturnus_mail::take("codex-1", true, false, None, sturnus_mail::Held::Leave)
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

// ---------- faults kept from the Python, put right in 0.45.1 ----------

/// A hub in the test's world over a table of processes of its own, with nothing seeded.
fn hub_over(w: &World, table: Vec<P>) -> (Arc<Hub>, Arc<Table>) {
    hub_with(w, table, "/usr/bin/false")
}

/// `hub_over`, whose amail is the program AMAIL.
fn hub_with(w: &World, table: Vec<P>, amail: &str) -> (Arc<Hub>, Arc<Table>) {
    let (terms, table, _) = terms(table);
    let hub = Arc::new(Hub::new(With {
        cfg: Arc::new(Config::load()),
        terms,
        book: Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap()),
        projects: Arc::new(OneProject {
            ws: w.p("ws"),
            manual: Mutex::default(),
        }),
        accounts: Arc::new(NoAccounts),
        amail: vec![amail.into()],
    }));
    (hub, table)
}

/// A moment as the agents write it in their files: UTC, `2026-12-04T10:00:00.000Z`.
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

/// A Codex thread's conversation file as Codex begins it (its first line says where it began and who runs it), under
/// the test's home where a thread is found by its id; in a day's folder no window of a test opened on.
fn rollout(w: &World, id: &str, began: f64, meta: Value) -> String {
    let f = w.dir.join(format!(
        "home/.codex/sessions/2026/01/01/rollout-2026-01-01T00-00-00-{id}.jsonl"
    ));
    let mut payload = obj(json!({"id": id, "timestamp": iso(began)}));
    payload.extend(obj(meta));
    let first = json!({"timestamp": iso(began), "type": "session_meta", "payload": payload});
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, first.to_string() + "\n").unwrap();
    f.to_string_lossy().into_owned()
}

/// A Codex window: the TUI's process in a Zellij pane of the group "work", started where FOLDER is, reporting to the
/// test's mailbox.
fn codex_window(w: &World, pid: i64, args: &[&str], pane: &str, folder: &str, start: f64) -> P {
    let mut p = proc(pid, "codex", args);
    p.start = start;
    p.cwd = Some(folder.into());
    for (k, v) in [
        ("ZELLIJ_SESSION_NAME", "work"),
        ("ZELLIJ_PANE_ID", pane),
        ("AMAIL_HOME", &w.p("mail")),
    ] {
        p.env.insert(k.into(), v.into());
    }
    p
}

/// A session of everyone the last collect saw, by its id.
fn row(hub: &Hub, id: &str) -> Obj {
    hub.everyone()
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no row {id}"))
}

/// The ids of the sessions the page is shown.
fn shown_ids(hub: &Hub) -> Vec<String> {
    let mut ids: Vec<String> = hub.state()["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

/// (a session's pane, as the page has it: its group and pane, or nothing)
fn pane_of(s: &Obj) -> Option<(String, String)> {
    s.get("loc")
        .and_then(Value::as_object)
        .map(|l| (py_s(&l["session"]), py_s(&l["pane"])))
}

fn py_s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[test]
fn a_claude_code_session_renamed_in_its_own_cli_takes_its_channel_places_to_its_new_name_once() {
    // Renamed with /rename, a Claude Code session's next hook makes board/<new name>.json beside the old entry (gone):
    // two rows of one id. The places went from one name to the other and back at every collect, the discussion's
    // file written anew every two seconds, and where they rested went by the order the board's folder is listed in.
    let w = world();
    let now = sturnus_base::now();
    let me = i64::from(std::process::id());
    let folder = w.p("ws/demo");
    let registry = w.dir.join(format!("claude/{me}.json"));
    let listed = |name: &str| {
        put(
            &registry,
            &json!({"pid": me, "sessionId": "C-renamed", "name": name, "cwd": folder, "status": "idle",
                    "kind": "interactive", "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0,
                    "statusUpdatedAt": (now - 90.0) * 1000.0}),
        )
    };
    let entry = |name: &str, at: f64| {
        put(
            w.dir.join(format!("mail/board/{name}.json")),
            &json!({"name": name, "kind": "claude", "session": "C-renamed", "state": "idle", "since": at,
                    "at": at, "cwd": folder}),
        )
    };
    entry("before", now - 600.0);
    listed("before");
    // (its place on its project's channel, and in a discussion there, under the name it had)
    let (hub, _) = hub_over(&w, vec![]);
    let key = sturnus_mail::key_of("p", &folder);
    sturnus_mail::chan_ensure(&obj(
        json!({"key": key, "name": "demo", "path": folder, "kind": "project"}),
    ))
    .unwrap();
    sturnus_mail::join("before", &key, None, false).unwrap();
    let t = sturnus_mail::topic_new("user", &key, "who does what", "", &["before".into()], None)
        .unwrap();
    let topic = w.dir.join(format!(
        "mail/channels/{key}/topics/{}.json",
        t["id"].as_str().unwrap()
    ));
    let seen = |name: &str| {
        w.dir
            .join(format!("mail/channels/{key}/seen/{name}.json"))
            .exists()
    };
    let members = || -> Vec<String> {
        sturnus_base::get(&topic).unwrap()["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(py_s)
            .collect()
    };
    let written = || std::fs::metadata(&topic).unwrap().modified().unwrap();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let set_long_ago = || {
        std::fs::File::options()
            .write(true)
            .open(&topic)
            .unwrap()
            .set_modified(long_ago)
            .unwrap()
    };
    hub.collect().unwrap();
    assert!(seen("before") && members() == ["before", "user"]); // (nothing renamed yet: nothing moved)

    // renamed in its own CLI: the next hook's entry beside the old one
    listed("after");
    entry("after", now - 5.0);
    hub.collect().unwrap();
    assert!(seen("after") && !seen("before"));
    assert_eq!(members(), ["after", "user"]);
    assert_eq!(
        shown_ids(&hub),
        ["claude:C-renamed"],
        "the old entry is gone from the page"
    );
    assert_eq!(hub.find("claude:C-renamed").unwrap()["name"], "after");
    // a pass that changes nothing writes nothing, and the places stay at the name it has now
    set_long_ago();
    for _ in 0..3 {
        hub.collect().unwrap();
    }
    assert_eq!(
        written(),
        long_ago,
        "the discussion's file was written again"
    );
    assert!(seen("after") && !seen("before"));
    assert_eq!(members(), ["after", "user"]);

    // a deck started after the rename finds the places under the old name: they go to the name it has now, once
    let restarted = || hub_over(&w, vec![]).0;
    std::fs::rename(
        w.dir.join(format!("mail/channels/{key}/seen/after.json")),
        w.dir.join(format!("mail/channels/{key}/seen/before.json")),
    )
    .unwrap();
    let mut t = sturnus_base::get(&topic).unwrap();
    t["members"] = json!(["before", "user"]);
    put(&topic, &t);
    let again = restarted();
    again.collect().unwrap();
    assert!(seen("after") && !seen("before"));
    assert_eq!(members(), ["after", "user"]);
    set_long_ago();
    again.collect().unwrap();
    assert_eq!(written(), long_ago);

    // renamed once more: the places follow, from the name it had to the one it has
    listed("third");
    entry("third", now - 1.0);
    again.collect().unwrap();
    assert!(seen("third") && !seen("after") && !seen("before"));
    assert_eq!(members(), ["third", "user"]);
    assert_eq!(shown_ids(&again), ["claude:C-renamed"]);
}

#[test]
fn a_codex_window_is_never_given_the_thread_of_a_headless_run() {
    // A window with no thread of its own yet took whatever thread had stirred in its folder since it opened: a
    // `codex exec` started from another pane (its hooks name the pane it came from) was shown in the window, typed
    // into there, and the window had no row of its own.
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let run = "11111111-2222-7333-8444-0000000000a2";
    let file = rollout(
        &w,
        run,
        now - 30.0,
        json!({"cwd": folder, "originator": "codex_exec", "source": "exec"}),
    );
    put(
        w.dir.join("mail/board/codex-run.json"),
        &json!({"name": "codex-run", "kind": "codex", "session": run, "state": "working", "since": now - 30.0,
                "at": now - 2.0, "cwd": folder, "transcript": file,
                "from": {"zellij": {"session": "work", "pane": "2"}}, "parent": null}),
    );
    let window = codex_window(&w, 701, &["codex"], "1", &folder, now - 60.0);
    let (hub, _) = hub_over(&w, vec![window]);
    hub.collect().unwrap();
    let r = row(&hub, &format!("codex:{run}"));
    assert_eq!(
        (r.get("window_pid"), pane_of(&r)),
        (None, None),
        "the run was given the window: {r:?}"
    );
    assert!(r["from"].is_object()); // (it keeps the pane it was started from)
    let own = row(&hub, "codex-window:701");
    assert_eq!(
        (&own["unknown"], &own["session"], pane_of(&own)),
        (
            &json!(true),
            &Value::Null,
            Some(("work".into(), "1".into()))
        )
    );
    assert!(shown_ids(&hub).contains(&"codex-window:701".to_string()));
}

#[test]
fn a_guardian_check_that_names_no_parent_hangs_under_no_headless_run() {
    // A guardian check of an older Codex names no parent: it is given to the thread of the person's in its folder that
    // stirred last, and a headless run started there was taken for one. With no thread of the person's there it hangs
    // under nothing (a sub-agent whose starter is not here is not on the page).
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let run = "11111111-2222-7333-8444-0000000000f2";
    let file = rollout(
        &w,
        run,
        now - 30.0,
        json!({"cwd": folder, "originator": "codex_exec", "source": "exec"}),
    );
    put(
        w.dir.join("mail/board/codex-run.json"),
        &json!({"name": "codex-run", "kind": "codex", "session": run, "state": "working", "since": now - 30.0,
                "at": now - 2.0, "cwd": folder, "transcript": file,
                "from": {"zellij": {"session": "work", "pane": "2"}}, "parent": null}),
    );
    let check = "11111111-2222-7333-8444-0000000000f3";
    let file = rollout(
        &w,
        check,
        now - 10.0,
        json!({"cwd": folder, "source": {"subagent": "guardian"}}),
    );
    put(
        w.dir.join("mail/board/codex-check.json"),
        &json!({"name": "codex-check", "kind": "codex", "session": check, "state": "working", "since": now - 10.0,
                "at": now - 1.0, "cwd": folder, "transcript": file}),
    );
    let (hub, _) = hub_over(&w, vec![]);
    hub.collect().unwrap();
    let c = row(&hub, &format!("codex:{check}"));
    assert_eq!(
        (&c["parent"], &c["hidden"]),
        (&Value::Null, &json!(true)),
        "{c:?}"
    );
}

/// A thread a Codex window shows (its hooks named it: it stirred ten seconds ago), begun at BEGAN in FOLDER.
fn tui_thread(w: &World, name: &str, id: &str, began: f64, folder: &str) {
    let now = sturnus_base::now();
    let file = rollout(
        w,
        id,
        began,
        json!({"cwd": folder, "originator": "codex-tui", "source": "cli"}),
    );
    put(
        w.dir.join(format!("mail/board/{name}.json")),
        &json!({"name": name, "kind": "codex", "session": id, "state": "idle", "since": now - 20.0,
                "at": now - 10.0, "cwd": folder, "transcript": file}),
    );
}

/// A thread of Codex's shared service shows up under a name of the service's, and is given the one its session was
/// started under, also by a deck begun again in between, which kept none in its memory; and amail is told since when that
/// name is its own. One started under no name keeps its own, and so does one that has had a conversation since: its name
/// was changed then. (Fixed after 0.59.0, brief 68: after a restart the session went by another name than the one its
/// asker was told, and nobody was told of its answer.)
#[test]
fn a_thread_takes_the_name_its_session_was_started_under_after_a_restart_too() {
    use std::os::unix::fs::PermissionsExt;
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    // (a stand-in amail: it writes down what it is asked and since when, and gives the board's entry its new name)
    let amail = w.dir.join("bin/amail-stand-in");
    std::fs::create_dir_all(amail.parent().unwrap()).unwrap();
    std::fs::write(
        &amail,
        "#!/bin/sh\necho \"$*, since $AMAIL_NAME_SINCE\" >> \"$0.log\"\ncd \"$AMAIL_HOME/board\" && test -e \"$2.json\" || exit 1\nsed \"s/$2/$4/\" \"$2.json\" > \"$4.json\" && rm \"$2.json\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&amail, std::fs::Permissions::from_mode(0o755)).unwrap();
    let asked =
        || std::fs::read_to_string(w.dir.join("bin/amail-stand-in.log")).unwrap_or_default();
    let id = |n: usize| format!("11111111-2222-7333-8444-0000000000b{n}");
    let its = |n: usize| sturnus_mail::default_name("codex", &id(n));
    // (three sessions started, and the deck begun again before any of them was seen)
    let (first, _) = hub_over(&w, vec![]);
    let mut windows = vec![];
    let mut kids = vec![];
    for (n, name) in ["helper", "", "earlier"].iter().enumerate() {
        let (pid, marker) = (721 + n as i64, format!("0a1b2c3d4e5{n}"));
        let kid = first
            .book
            .add("Review it", &folder, "codex", None, name, None)
            .unwrap();
        first
            .book
            .start(&marker, &kid, Some(now - 91.0 - n as f64))
            .unwrap();
        let mut win = codex_window(
            &w,
            pid,
            &["codex", "resume", &id(n)],
            &(n + 1).to_string(),
            &folder,
            now - 90.0,
        );
        for (k, v) in [
            ("STURNUS_NEW", marker.as_str()),
            ("STURNUS_SESSION", &kid),
            ("AMAIL_NAME", name),
        ] {
            win.env.insert(k.into(), v.into());
        }
        tui_thread(&w, &its(n), &id(n), now - 80.0, &folder);
        windows.push(win);
        kids.push(kid);
    }
    first
        .book
        .tx(|c| Book::_seg(c, &kids[2], "codex", "conv-before", "", now - 50.0, "start"))
        .unwrap();
    drop(first);
    let (hub, _) = hub_with(&w, windows, &amail.to_string_lossy());
    for _ in 0..2 {
        hub.collect().unwrap();
    }
    assert_eq!(
        asked(),
        format!("--as {} rename helper, since {}\n", its(0), now - 91.0)
    );
    let shown = |n: usize| py_s(&row(&hub, &format!("codex:{}", id(n)))["name"]);
    assert_eq!(
        [shown(0), shown(1), shown(2)],
        ["helper".to_string(), its(1), its(2)]
    );
    // (and the record keeps the one it was started under)
    let mut r = row(&hub, &format!("codex:{}", id(0)));
    r.extend(obj(
        json!({"proc": 721, "pid_at": now - 90.0, "mark": "0a1b2c3d4e50", "want": kids[0]}),
    ));
    let got = hub
        .book
        .bind(&[Value::Object(r)], Some(now), 0.0, None)
        .unwrap();
    assert_eq!(got[&format!("codex:{}", id(0))], kids[0]);
    assert_eq!(hub.book.get(&kids[0]).unwrap().unwrap()["name"], "helper");
}

#[test]
fn a_new_codex_window_takes_no_thread_a_window_holds_by_its_id() {
    // A window resumed on its thread by id, and a new window opened beside it: the new one, matched first, took that
    // thread by its folder, lost it again in the same pass to the window that names it, and had no row of its own.
    // (A new window opened from the page would have given that thread the name asked for the new one.) So did a
    // window resumed on a thread no hook has named yet (the state differ's window X6, a case taken out of it).
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let a = "11111111-2222-7333-8444-0000000000a3";
    tui_thread(&w, "codex-a", a, now - 7200.0, &folder);
    let unnamed = "11111111-2222-7333-8444-0000000000d3";
    let unnamed_file = rollout(
        &w,
        unnamed,
        now - 7200.0,
        json!({"cwd": folder, "originator": "codex-tui", "source": "cli"}),
    );
    let resumed = codex_window(&w, 711, &["codex", "resume", a], "1", &folder, now - 3600.0);
    let fresh = codex_window(&w, 712, &["codex"], "2", &folder, now - 60.0);
    let on_unnamed = codex_window(
        &w,
        713,
        &["codex", "resume", unnamed],
        "3",
        &folder,
        now - 50.0,
    );
    let (hub, _) = hub_over(&w, vec![resumed, fresh, on_unnamed]);
    hub.collect().unwrap();
    let r = row(&hub, &format!("codex:{a}"));
    assert_eq!(
        (&r["window_pid"], pane_of(&r)),
        (&json!(711), Some(("work".into(), "1".into())))
    );
    assert_eq!(
        pane_of(&row(&hub, "codex-window:712")),
        Some(("work".into(), "2".into())),
        "the new window has a row of its own"
    );
    let x6 = row(&hub, "codex-window:713");
    assert_eq!(
        (&x6["session"], &x6["transcript"], pane_of(&x6)),
        (
            &json!(unnamed),
            &json!(unnamed_file),
            Some(("work".into(), "3".into()))
        )
    );
    assert!(shown_ids(&hub).contains(&"codex-window:713".to_string()));
}

#[test]
fn a_new_codex_window_takes_no_thread_begun_before_it_opened_that_another_window_holds() {
    // A window that holds the thread begun as it opened, and a new window opened beside it later: the new one took
    // that thread (it stirred since the new one opened), and the window that has it was left without it.
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let b = "11111111-2222-7333-8444-0000000000b3";
    // (begun two hours after the window opened: a thread's start is read an hour early while summer time is in force)
    let w1 = codex_window(&w, 721, &["codex"], "1", &folder, now - 4.0 * 3600.0);
    tui_thread(&w, "codex-b", b, now - 2.0 * 3600.0, &folder);
    let (hub, table) = hub_over(&w, vec![w1]);
    hub.collect().unwrap();
    assert_eq!(row(&hub, &format!("codex:{b}"))["window_pid"], 721);
    table
        .0
        .lock()
        .unwrap()
        .push(codex_window(&w, 722, &["codex"], "2", &folder, now - 30.0));
    hub.collect().unwrap();
    let r = row(&hub, &format!("codex:{b}"));
    assert_eq!(
        (&r["window_pid"], pane_of(&r)),
        (&json!(721), Some(("work".into(), "1".into())))
    );
    assert_eq!(row(&hub, "codex-window:722")["session"], Value::Null);
    // (a deck that starts with both open tells them apart the same way)
    let (fresh_deck, _) = hub_over(
        &w,
        vec![
            codex_window(&w, 721, &["codex"], "1", &folder, now - 4.0 * 3600.0),
            codex_window(&w, 722, &["codex"], "2", &folder, now - 30.0),
        ],
    );
    fresh_deck.collect().unwrap();
    assert_eq!(row(&fresh_deck, &format!("codex:{b}"))["window_pid"], 721);
    assert!(
        fresh_deck
            .everyone()
            .iter()
            .any(|s| s["id"] == "codex-window:722")
    );
}

#[test]
fn a_codex_window_keeps_the_older_thread_it_went_back_to_when_a_new_window_opens_beside_it() {
    // A window that went back to an older thread from inside (/resume) holds it by its folder alone; a new window
    // opened beside it took it at the next collect.
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let c = "11111111-2222-7333-8444-0000000000c3";
    tui_thread(&w, "codex-c", c, now - 86400.0, &folder);
    let (hub, table) = hub_over(
        &w,
        vec![codex_window(
            &w,
            731,
            &["codex"],
            "1",
            &folder,
            now - 3600.0,
        )],
    );
    hub.collect().unwrap();
    assert_eq!(row(&hub, &format!("codex:{c}"))["window_pid"], 731);
    table
        .0
        .lock()
        .unwrap()
        .push(codex_window(&w, 732, &["codex"], "2", &folder, now - 30.0));
    for _ in 0..2 {
        hub.collect().unwrap();
        let r = row(&hub, &format!("codex:{c}"));
        assert_eq!(
            (&r["window_pid"], pane_of(&r)),
            (&json!(731), Some(("work".into(), "1".into())))
        );
        assert!(hub.everyone().iter().any(|s| s["id"] == "codex-window:732"));
    }
}

#[test]
fn reading_the_channels_for_the_page_writes_nothing_in_the_mailbox() {
    // (`boards_view` counted the posts of a discussion made before amail kept their count with `topic_n`, which takes
    // the discussion's lock and writes the count into its file: the page's reading wrote to the mailbox)
    let w = world();
    let m = made(&w);
    let pk = m.projects.pkey();
    sturnus_mail::chan_ensure(&m.projects.demo()).unwrap();
    let t = sturnus_mail::topic_new("user", &pk, "who does what", "first", &[], None).unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    sturnus_mail::post("codex-1", &pk, "I take the tests", Some(&tid), None).unwrap();
    // (as amail left a discussion before it kept the count)
    let topic = w.dir.join(format!("mail/channels/{pk}/topics/{tid}.json"));
    let mut old = sturnus_base::get(&topic).unwrap();
    old.as_object_mut().unwrap().remove("n");
    put(&topic, &old);
    let topics = w.dir.join(format!("mail/channels/{pk}/topics"));
    let listed = || {
        let mut l: Vec<String> = std::fs::read_dir(&topics)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        l.sort();
        l
    };
    let (before, files) = (std::fs::read_to_string(&topic).unwrap(), listed());
    m.hub.collect().unwrap();
    let boards = m.hub.state()["boards"].clone();
    assert_eq!(
        (
            &boards[&pk]["topics"][0]["id"],
            &boards[&pk]["topics"][0]["n"]
        ),
        (&json!(tid), &json!(2)),
        "counted"
    );
    assert_eq!(
        std::fs::read_to_string(&topic).unwrap(),
        before,
        "the discussion's file as it was"
    );
    assert_eq!(listed(), files, "no lock left beside it");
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

        // what runs in a session's background: nothing here, of a session that is; none of one that is not
        let a = ask("GET", "/api/back?id=claude:C-1", &[], None);
        let v = json_of(&a);
        assert_eq!(
            (a.status, &v["ok"], &v["ended"], v.get("job")),
            (200, &json!(true), &json!([]), None)
        );
        let a = ask("GET", "/api/back?id=codex:T-1&job=p9", &[], None);
        assert_eq!(
            json_of(&a)["job"],
            json!({"id": "p9", "cmd": "", "out": null})
        );
        assert_eq!(
            ask("GET", "/api/back?id=claude:nope", &[], None).status,
            404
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
        // (opening a channel only reads. Fixed in 0.45.1: a discussion made before amail kept its count had the count
        // written into its file as the page read it)
        let t = sturnus_mail::topic_new("user", &pk, "who does what", "first", &[], None).unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        let topic = w.dir.join(format!("mail/channels/{pk}/topics/{tid}.json"));
        let mut old = sturnus_base::get(&topic).unwrap();
        old.as_object_mut().unwrap().remove("n");
        put(&topic, &old);
        let before = std::fs::read_to_string(&topic).unwrap();
        let b = json_of(&ask("GET", &format!("/api/board?key={pk}"), &[], None));
        assert_eq!(
            (&b["topics"][0]["id"], &b["topics"][0]["n"]),
            (&json!(tid), &json!(1))
        );
        assert_eq!(std::fs::read_to_string(&topic).unwrap(), before);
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

/// What goes on in the background of a session (2026-12-22, the person's word: a session whose turn is over while
/// commands and sub-agents it started go on is at work, not idle, and what they are stands beside its conversation):
/// from Claude Code's own list, the processes and the conversation, to the state, amail's view, the route and the page.
#[test]
fn a_session_whose_commands_and_sub_agents_go_on_is_at_work_and_they_are_listed() {
    let w = world();
    let now = sturnus_base::now();
    let me = i64::from(std::process::id());
    let list = |name: &str, pid: i64, sid: &str, status: &str| {
        put(
            w.dir.join(format!("claude/{pid}.json")),
            &json!({"pid": pid, "sessionId": sid, "name": name, "cwd": w.p("ws/demo"), "status": status, "kind": "interactive",
                    "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 90.0) * 1000.0}),
        );
    };
    list("busy-behind", me, "C-bg", "shell");
    // (the conversation: a build that goes on, a watch, one that failed, and two sub-agents)
    let tasks = w.dir.join("home/run/tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(
        tasks.join("bbuild1.output"),
        "compiling\n\u{1b}[32mhalf way\u{1b}[0m <b>there</b>\n",
    )
    .unwrap();
    let out = tasks.join("bbuild1.output").to_string_lossy().into_owned();
    let talk = std::cell::RefCell::new(String::new());
    let said = |t: f64, mut v: Value| {
        v["timestamp"] = json!(iso(t));
        *talk.borrow_mut() += &format!("{v}\n");
    };
    let call = |id: &str, name: &str, cmd: &str, what: &str| {
        json!({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": name, "input": {"command": cmd, "description": what}}]}})
    };
    let answer = |id: &str, result: Value| {
        json!({"type": "user", "toolUseResult": result,
               "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": "x"}]}})
    };
    said(
        now - 700.0,
        call("t1", "Bash", "make <all>", "Build <b>everything</b>"),
    );
    said(
        now - 699.0,
        answer(
            "t1",
            json!({"backgroundTaskId": "bbuild1", "backgroundOutputPath": out}),
        ),
    );
    said(
        now - 600.0,
        call("t2", "Monitor", "tail -f log", "Errors in the log"),
    );
    said(
        now - 599.0,
        answer("t2", json!({"taskId": "mwatch1", "timeoutMs": 1})),
    );
    said(
        now - 500.0,
        call("t3", "Bash", "false", "The one that failed"),
    );
    said(
        now - 499.0,
        answer("t3", json!({"backgroundTaskId": "bfail01"})),
    );
    for (id, what) in [("a00000001", "Goes on"), ("a00000002", "Has ended")] {
        said(
            now - 400.0,
            answer(
                "t4",
                json!({"isAsync": true, "status": "async_launched", "agentId": id, "description": what}),
            ),
        );
    }
    for (id, how, words) in [
        ("bfail01", "failed", "failed with exit code 2"),
        ("a00000002", "completed", "done"),
    ] {
        let note = format!(
            "<task-notification>\n<task-id>{id}</task-id>\n<status>{how}</status>\n<summary>{words}</summary>\n</task-notification>"
        );
        said(
            now - 300.0,
            json!({"type": "queue-operation", "operation": "enqueue", "content": note}),
        );
    }
    let folder = w.dir.join("home/.claude/projects/-demo");
    std::fs::create_dir_all(folder.join("C-bg/subagents")).unwrap();
    std::fs::write(folder.join("C-bg.jsonl"), talk.borrow().as_bytes()).unwrap();
    for (id, what) in [("a00000001", "Goes on"), ("a00000002", "Has ended")] {
        let f = folder.join(format!("C-bg/subagents/agent-{id}"));
        put(
            f.with_extension("meta.json"),
            &json!({"agentType": "worker", "description": what}),
        );
        let first = json!({"type": "user", "timestamp": iso(now - 400.0), "message": {"role": "user", "content": "go"}});
        std::fs::write(f.with_extension("jsonl"), format!("{first}\n")).unwrap();
        // (quiet for five minutes: on a long command, or over)
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(300);
        for x in ["meta.json", "jsonl"] {
            std::fs::File::open(f.with_extension(x))
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
    }

    let shell = |pid: i64, ago: f64, cmd: &str| {
        let line =
            format!("source /x/shell-snapshots/snapshot-zsh-1.sh && eval '{cmd}' < /dev/null");
        let mut p = proc(pid, "zsh", &["/bin/zsh", "-c", &line]);
        p.ppid = me;
        p.start = now - ago;
        p
    };
    let mut claude = proc(me, "claude", &["claude"]);
    claude.start = now - 5000.0;
    let (hub, table) = hub_over(
        &w,
        vec![
            claude,
            shell(801, 699.5, "make <all>"),
            shell(802, 599.5, "tail -f log"),
        ],
    );
    hub.collect().unwrap();
    let s = row(&hub, "claude:C-bg");
    assert_eq!(
        (&s["state"], &s["busy_back"]),
        (&json!("idle"), &json!(true)),
        "{s:?}"
    );
    let jobs = s["jobs"].as_array().unwrap();
    let brief: Vec<_> = jobs
        .iter()
        .map(|j| (&j["id"], &j["kind"], &j["what"], &j["cmd"]))
        .collect();
    assert_eq!(
        brief,
        [
            (
                &json!("mwatch1"),
                &json!("watch"),
                &json!("Errors in the log"),
                &json!("tail -f log")
            ),
            (
                &json!("bbuild1"),
                &json!("command"),
                &json!("Build <b>everything</b>"),
                &json!("make <all>")
            ),
        ]
    );
    let subs: HashMap<&str, (&Value, bool)> = s["subs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["id"].as_str().unwrap(),
                (&a["state"], a.get("back").is_some()),
            )
        })
        .collect();
    assert_eq!(subs["a00000001"], (&json!("quiet"), true));
    assert_eq!(subs["a00000002"], (&json!("done"), false));
    // (what `amail status` reads: at work, and that its line takes words)
    let view = sturnus_base::get(w.dir.join("mail/deck.json")).unwrap();
    let v = &view["sessions"]["busy-behind"];
    assert_eq!(
        (&v["state"], &v["back"]),
        (&json!("working"), &json!(true)),
        "{v}"
    );
    let first = hub.state();

    // (only the sub-agent left, an hour without a word, and Claude Code's list says idle: no end of it was said)
    table.0.lock().unwrap().retain(|p| p.pid == me);
    list("busy-behind", me, "C-bg", "idle");
    let hour = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for x in ["meta.json", "jsonl"] {
        std::fs::File::open(folder.join(format!("C-bg/subagents/agent-a00000001.{x}")))
            .unwrap()
            .set_modified(hour)
            .unwrap();
    }
    hub.collect().unwrap();
    let s = row(&hub, "claude:C-bg");
    assert_eq!((&s["busy_back"], s.get("jobs")), (&json!(true), None));
    // (also with more that ended since than are listed: those are cut, it is not)
    let ended: Vec<_> = (0..25)
        .map(|i| folder.join(format!("C-bg/subagents/agent-b000000{i:02}")))
        .collect();
    for f in &ended {
        put(
            f.with_extension("meta.json"),
            &json!({"agentType": "worker", "description": "x", "finished": true}),
        );
        std::fs::write(f.with_extension("jsonl"), "").unwrap();
    }
    hub.collect().unwrap();
    let s = row(&hub, "claude:C-bg");
    let subs = s["subs"].as_array().unwrap();
    assert_eq!(
        (&s["busy_back"], subs.len(), &subs[0]["id"]),
        (&json!(true), 20, &json!("a00000001"))
    );
    for f in &ended {
        for x in ["meta.json", "jsonl"] {
            std::fs::remove_file(f.with_extension(x)).unwrap();
        }
    }

    // (all of it over: idle, with nothing listed)
    let note = "<task-notification><task-id>bbuild1</task-id><status>completed</status><summary>ok</summary></task-notification><task-notification><task-id>mwatch1</task-id><status>completed</status></task-notification><task-notification><task-id>a00000001</task-id><status>completed</status></task-notification>";
    said(
        now - 1.0,
        json!({"type": "queue-operation", "operation": "enqueue", "content": note}),
    );
    std::fs::write(folder.join("C-bg.jsonl"), talk.borrow().as_bytes()).unwrap();
    hub.collect().unwrap();
    let s = row(&hub, "claude:C-bg");
    assert!(
        s.get("busy_back").is_none() && s.get("jobs").is_none(),
        "{s:?}"
    );
    let view = sturnus_base::get(w.dir.join("mail/deck.json")).unwrap();
    let v = &view["sessions"]["busy-behind"];
    assert_eq!((&v["state"], v.get("back")), (&json!("idle"), None));
    let after = hub.state();

    page_of_the_background(&first, &after);
}

/// The rows known in the record by their conversations, in the place of the workspaces' part (whose own rules `spaces.rs`
/// holds it to).
struct Known;

impl api::Spaces for Known {
    fn first_spaces(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn new_spaces(&self, _sessions: &[Obj], _now: f64) -> anyhow::Result<()> {
        Ok(())
    }
    fn bind(&self, sessions: &mut [Obj], _born: &api::Born, _now: f64) -> anyhow::Result<()> {
        for s in sessions {
            let id = format!("k-{}", py_s(&s["session"]));
            s.insert("kept".into(), json!(id));
        }
        Ok(())
    }
}

/// One whose turn is over and that waits for the answer of a session it started (`amail session start`) is at work while
/// that one is, as the state, the page and `amail status` have it (new after 0.59: before, it was shown as idle while the
/// other worked for it). Not once the answer has long gone, once the deck keeps no watch on that one for it any more, nor
/// once that one was stopped, unless it was asked again since.
#[test]
fn a_session_that_waits_for_the_answer_of_one_it_started_is_at_work() {
    let w = world();
    let now = sturnus_base::now();
    let asks = i64::from(std::process::id());
    let child = Sleeper(
        std::process::Command::new("/bin/sleep")
            .arg("600")
            .spawn()
            .unwrap(),
    );
    let helps = i64::from(child.0.id());
    let listed = |pid: i64, conv: &str, name: &str, status: &str, ago: f64| {
        put(
            w.dir.join(format!("claude/{pid}.json")),
            &json!({"pid": pid, "sessionId": conv, "name": name, "cwd": w.p("ws/demo"), "status": status,
                    "kind": "interactive", "entrypoint": "cli", "startedAt": (now - 900.0) * 1000.0,
                    "updatedAt": (now - ago) * 1000.0, "statusUpdatedAt": (now - ago) * 1000.0}),
        );
    };
    listed(asks, "C-asks", "asker", "idle", 300.0);
    listed(helps, "C-helps", "helper", "busy", 60.0);
    let (hub, _) = hub_over(
        &w,
        vec![
            in_pane(&w, proc(asks, "claude", &["claude"]), "1"),
            in_pane(&w, proc(helps, "claude", &["claude"]), "3"),
        ],
    );
    hub.spaces
        .set(Some(Arc::new(Known) as Arc<dyn api::Spaces>));
    let (its, helper) = ("k-C-asks".to_string(), "k-C-helps".to_string());
    let stands = || {
        hub.collect().unwrap();
        let s = row(&hub, "claude:C-asks");
        let v =
            sturnus_base::get(w.dir.join("mail/deck.json")).unwrap()["sessions"]["asker"].clone();
        (
            s.get("awaits").cloned().unwrap_or(Value::Null),
            s.get("busy_back").is_some(),
            py_s(&v["state"]),
        )
    };
    let rests = (Value::Null, false, "idle".to_string());
    let waits = (json!([helper]), true, "working".to_string());
    assert_eq!(stands(), rests);
    let book = Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap();
    let by = sturnus_deck::kept::StartedBy {
        kept: helper.clone(),
        by: "asker".into(),
        by_kept: its,
        agent: "claude".into(),
        place: "here".into(),
        name: "helper".into(),
        at: now - 120.0,
        ..Default::default()
    };
    sturnus_deck::kept::by_put(&book, &by).unwrap();
    assert_eq!(stands(), rests, "nobody is told when it stops");
    sturnus_mail::watch("asker", "helper", None, Some("Review it")).unwrap();
    assert_eq!(stands(), waits);
    // (the one that works for it is at work by its own turn, and waits for nobody)
    let h = row(&hub, "claude:C-helps");
    assert_eq!(
        (&h["state"], h.get("awaits"), h.get("busy_back")),
        (&json!("working"), None, None)
    );
    // its turn over: the answer is on its way for a while
    listed(helps, "C-helps", "helper", "idle", 30.0);
    assert_eq!(stands(), waits);
    listed(helps, "C-helps", "helper", "idle", 200.0);
    assert_eq!(stands(), rests);
    // at work again, and stopped by a session; or its watch gone
    listed(helps, "C-helps", "helper", "busy", 10.0);
    assert_eq!(stands(), waits);
    sturnus_deck::kept::by_stopped(&book, &helper, "asker", sturnus_base::now()).unwrap();
    assert_eq!(stands(), rests);
    // (the person went on with it, and it is asked again: that is a wait, for all that it was stopped once)
    std::thread::sleep(std::time::Duration::from_millis(5));
    sturnus_mail::watch("asker", "helper", None, Some("Once more")).unwrap();
    assert_eq!(stands(), waits);
    for f in std::fs::read_dir(w.dir.join("mail/watches")).unwrap() {
        std::fs::remove_file(f.unwrap().path()).unwrap();
    }
    assert_eq!(stands(), rests);
}

/// The page over the two states: at work in the list, its head and under its conversation, its tab with what runs and
/// what ended (`tests/back_page.js` draws it with the page's own functions); then idle.
fn page_of_the_background(first: &Obj, after: &Obj) {
    let input = json!({"web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")), "first": first, "after": after,
        "back": {"ok": true, "now": 0, "written": {"bbuild1": sturnus_base::now() - 200.0}, "ended": [
            {"id": "bfail01", "kind": "command", "what": "The one that failed", "cmd": "false", "start": 10.0, "end": 75.0, "how": "failed", "code": 2},
            {"id": "a00000002", "kind": "agent", "what": "Has ended", "cmd": "", "start": 1.0, "end": 2.0, "how": "completed", "code": null}],
            "job": {"id": "bbuild1", "cmd": "make <all>", "out": {"text": "half way <b>there</b>", "size": 20, "at": 1.0}}}});
    let mut node = std::process::Command::new("node")
        .arg(format!("{}/tests/back_page.js", env!("CARGO_MANIFEST_DIR")))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        let mut to = node.stdin.take().unwrap();
        to.write_all(input.to_string().as_bytes()).unwrap();
    }
    let r = node.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out: Vec<(String, String)> = serde_json::from_slice(&r.stdout).unwrap();
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.as_str())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    let has = |what: &str, all: &[&str]| {
        for x in all {
            assert!(drawn(what).contains(x), "{what}: no {x}\n{}", drawn(what));
        }
    };
    let not = |what: &str, all: &[&str]| {
        for x in all {
            assert!(!drawn(what).contains(x), "{what}: {x}\n{}", drawn(what));
        }
    };
    for (what, html) in &out {
        for raw in [
            "<b>everything</b>",
            "<b>there</b>",
            "make <all>",
            "undefined",
            "NaN",
            "[object",
        ] {
            assert!(!html.contains(raw), "{what}: {raw}\n{html}");
        }
    }
    // (drawn again while something in it is being read with the keyboard)
    for part in [".kb-o", ".kb-c", "summary"] {
        assert_eq!(
            drawn(&format!("en · keyboard {part}")),
            format!("[\"{part}\"]")
        );
    }
    // (at work wherever it is shown, though its own turn is over)
    assert_eq!(drawn("zh · first standing"), r#"[["working","工作中"],3]"#);
    has("zh · first row", &["st-working", "工作中"]);
    has(
        "zh · first head",
        &["kchip working", "data-kback", "<b>3</b>"],
    );
    has(
        "zh · first pill",
        &["这一轮答完了，后台还在跑", "kspin", "Goes on", "等 3 项"],
    );
    // (the tab: what runs, counted on it, before what is over)
    has(
        "zh · first tab",
        &[
            "title=\"3 项在跑\">3</b>",
            "data-tab=\"sub/a00000001\"",
            "data-kb=\"bbuild1\"",
            "持续监看",
            "没有新输出",
            "其他子 agent",
        ],
    );
    let tab = drawn("zh · first tab");
    assert!(tab.find("sub/a00000001").unwrap() < tab.find("其他子 agent").unwrap());
    assert!(tab.find("sub/a00000002").unwrap() > tab.find("其他子 agent").unwrap());
    not("zh · first tab", &["最近结束的命令"]); // (not read yet)
    has(
        "zh · first tab read",
        &[
            "最近结束的命令",
            "出错，退出码 2",
            "跑了 1 分 5 秒",
            "上次输出在",
        ],
    );
    not("zh · first tab read", &["data-kb=\"a00000002\""]); // (a sub-agent stands among the sub-agents)
    has(
        "zh · first tab open",
        &[
            "data-kb=\"bbuild1\" open",
            "half way &lt;b&gt;there&lt;/b&gt;",
        ],
    );
    has("zh · left on", &["空闲 · 后台在跑", "kbg still"]);
    // (over: idle, nothing said of a background)
    assert_eq!(drawn("zh · after standing"), r#"[["idle","空闲"],0]"#);
    assert_eq!(drawn("zh · after pill"), "");
    assert_eq!(drawn("zh · cut off"), r#"[["idle","空闲"],0,""]"#);
    assert_eq!(drawn("zh · let go"), "[0,false]");
    not("zh · after head", &["data-kback"]);
    has(
        "zh · after tab",
        &[
            "后台没有在跑的东西",
            "其他子 agent<span class=\"n\">2</span>",
        ],
    );
    has("zh · stopped", &["这条会话停着"]);
    assert_eq!(
        drawn("zh · kids stopped"),
        r#"["<button class=\"btn\" data-stop=\"run\">停止</button>","",""]"#
    );
    // (its turn over, it waits for a session it started: at work, said so, and that one is the first of those it
    // started, each with the way to it, what it is to this one and since when)
    assert_eq!(
        drawn("zh · waits standing"),
        r#"[["working","工作中"],1,0]"#
    );
    has(
        "zh · waits pill",
        &[
            "这一轮答完了，在等另一个会话回答",
            "kspin",
            "Made 2 &lt;b&gt;it&lt;/b&gt;",
        ],
    );
    has(
        "zh · waits head",
        &["kchip working", "data-kback", "<b>1</b>"],
    );
    has(
        "zh · waits tab",
        &["它启动的会话<span class=\"n\">7</span>", "还有 2 个"],
    );
    not("zh · waits tab", &["正在跑</h3>", "后台没有在跑的东西"]);
    let order = |what: &str| -> Vec<String> {
        drawn(what)
            .split("href=\"#/k/")
            .skip(1)
            .map(|x| x.split('"').next().unwrap().to_string())
            .collect()
    };
    assert_eq!(order("zh · waits tab"), ["m2", "m1", "m3", "m4", "m5"]);
    assert_eq!(
        order("zh · waits all"),
        ["m2", "m1", "m3", "m4", "m5", "m6", "m7"]
    );
    has("zh · waits all", &["只看最近 5 个"]);
    // (one it waits for is in the list also where the record did not know this session yet when it asked for it. Fixed
    // after 0.59: counted at the tab, and not to be found under it)
    assert_eq!(
        order("zh · waits unknown asker"),
        ["m2", "m1", "m3", "m4", "m5"]
    );
    let row = |what: &str, id: &str| {
        let all = drawn(what);
        let from = all.find(&format!("href=\"#/k/{id}\"")).unwrap();
        let end = from + all[from..].find("</a>").unwrap();
        all[from..end].to_string()
    };
    for (id, words) in [
        ("m2", ["工作中", "做完回答这条会话", "2 小时前"]),
        ("m1", ["已停止", "交给它自己做", "1 小时前"]),
        ("m3", ["已停止", "转给它的项目", "3 小时前"]),
        ("m5", ["已停止", "做完回答这条会话", "5 小时前"]),
    ] {
        let r = row("zh · waits tab", id);
        for x in words {
            assert!(r.contains(x), "{id}: no {x} in {r}");
        }
        assert!(r.contains("&lt;b&gt;it&lt;/b&gt;"), "{r}");
    }
    // (the phone has no such tab: its page of a session says whom it waits for, with the way there)
    has(
        "zh · waits phone",
        &[
            "在等它启动的会话回答",
            "data-go=\"claude:M2\"",
            "Made 2 &lt;b&gt;it&lt;/b&gt;",
            "工作中",
        ],
    );
    has("en · waits phone", &["Waiting for an answer from"]);
    assert_eq!(drawn("zh · waits phone not"), "");
    // (something of its own goes on too: that is what is said, and both are counted; only its own ends with it)
    has(
        "zh · waits and runs pill",
        &["这一轮答完了，后台还在跑", "Made 2", "等 3 项"],
    );
    has("zh · waits and runs", &["正在跑</h3>", "它启动的会话"]);
    assert_eq!(drawn("zh · waits and runs count"), "[3,2]");
    // (none it waits for: the ones it started are listed all the same, whether it runs or not)
    assert_eq!(drawn("zh · waits not standing"), r#"[["idle","空闲"],0]"#);
    has(
        "zh · waits not",
        &[
            "后台没有在跑的东西",
            "它启动的会话<span class=\"n\">7</span>",
        ],
    );
    has("zh · waits stopped", &["这条会话停着", "它启动的会话"]);
    has(
        "en · waits pill",
        &["This turn is over; waiting for another session’s answer"],
    );
    has(
        "en · waits tab",
        &[
            "Sessions it started",
            "answers this session",
            "its own work now",
            "passed on to its project",
            "2 more",
        ],
    );
    has(
        "en · first tab open",
        &[
            "Running",
            "Other sub-agents",
            "Commands that ended lately",
            "The end of its output",
        ],
    );
    assert!(drawn("asked").contains("/api/back?id=claude%3AC-bg&job=bbuild1"));
}

/// Words Sturnus composed, said to a session through the sessions' `say` (a part's, saying what it composed; or the
/// assistant's draft offered for the session, sent from the page): typed into its pane, they are written down with
/// the kept session (`deck_said`); by mail, where the session is in no pane, nothing is: mail is no turn of the
/// person's. What the page sends can never say Sturnus composed it.
#[test]
fn what_sturnus_composed_is_written_down_when_typed_in_and_not_when_mailed() {
    let w = world();
    let m = made(&w);
    m.hub.collect().unwrap();
    let rows = || -> Vec<(String, String)> {
        let book = Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap();
        book.read(|c| {
            let Ok(mut st) = c.prepare("SELECT kind, target FROM deck_said ORDER BY id") else {
                return Ok(vec![]);
            };
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .unwrap()
    };
    let now = sturnus_base::now();
    let draft = "zqdraft Yes, go on with the release, and tag it.";
    let brief = "Pick up task t-0a1b2c \"Release\". Next: tag it.";
    let o = Offer::of(Kind::Task, brief, now).unwrap();
    let part_say = |text: &str| {
        let (ok, _) = m
            .hub
            .say(&obj(
                json!({"id": "codex:T-1", "text": text, "deck_said": o.to_json()}),
            ))
            .unwrap();
        assert!(ok);
    };
    deck_said::offer("session:codex:T-1", Kind::Draft, draft, now);
    assert!(act(&m.hub, "say", json!({"id": "codex:T-1", "text": draft})).0);
    part_say(brief);
    assert_eq!(
        sturnus_mail::take("codex-1", true, false, None, sturnus_mail::Held::Leave)
            .unwrap()
            .len(),
        2
    );
    assert!(rows().is_empty(), "mailed: {:?}", rows());
    // (the same session, now in a pane, and kept)
    let kept = Arc::new(p16::Kept::default());
    m.hub.kept.set(Some(kept.clone() as Arc<dyn api::Kept>));
    m.hub.everyone_update(
        "codex:T-1",
        obj(json!({"loc": {"mux": "tmux", "session": "tmux:work", "pane": "%3"}, "kept": "s-0000dddd"})),
    );
    assert!(act(&m.hub, "say", json!({"id": "codex:T-1", "text": draft})).0);
    part_say(brief);
    part_say(&format!("{brief} And the notes."));
    // (the page's own words, whatever its request says of them)
    assert!(
        act(
            &m.hub,
            "say",
            json!({"id": "codex:T-1", "text": brief, "deck_said": o.to_json()})
        )
        .0
    );
    assert_eq!(kept.typed().len(), 4);
    let k = "s-0000dddd".to_string();
    assert_eq!(
        rows(),
        [
            ("draft".to_string(), k.clone()),
            ("task".to_string(), k.clone()),
            ("task".to_string(), k)
        ]
    );
}

/// New with the setup command: the card of a session whose terminal runs the person's setup command says so while that
/// program's process is there with the terminal's mark (made again from the record when the deck started anew after
/// it opened the terminal), and no longer once the process has become the agent, or once how the command ended is
/// known (read, kept, and its file taken away).
#[test]
fn a_card_says_its_setup_runs_only_while_it_does_and_comes_back_after_the_deck_starts_anew() {
    let w = world();
    let (hub, table) = hub_over(&w, vec![]);
    let kid = hub
        .book
        .add("Fix the list", &w.p("ws/demo"), "claude", None, "", None)
        .unwrap();
    let mark = "0a1b2c3d4e5f";
    sturnus_deck::kept::setup::keep(&hub.book, &kid, "npm ci", mark).unwrap();
    let mut p = proc(
        700,
        "sturnus",
        &[
            "/opt/made-up/sturnus",
            "worktree-setup",
            "zh",
            "/x",
            "npm ci",
            "claude",
        ],
    );
    for (k, v) in [
        ("STURNUS_NEW", mark),
        ("ZELLIJ_SESSION_NAME", "work"),
        ("ZELLIJ_PANE_ID", "3"),
    ] {
        p.env.insert(k.into(), v.into());
    }
    table.0.lock().unwrap().push(p);
    let card = || {
        hub.collect().unwrap();
        let c = row(&hub, &format!("new:{mark}"));
        (py_s(&c["state"]), py_s(&c["kept"]), py_s(&c["summary"]))
    };
    let running = "在跑这个仓库的准备命令，跑完 agent 才开始：npm ci".to_string();
    // (no card was put up by this deck: it comes back from the record, as at work)
    assert_eq!(card(), ("working".into(), kid.clone(), running.clone()));
    // (the process has become the agent: starting, not setting up)
    let becomes = |comm: &str, args: &[&str]| {
        let mut table = table.0.lock().unwrap();
        table[0].comm = comm.into();
        table[0].args = args.iter().map(|a| a.to_string()).collect();
    };
    becomes("claude", &["claude"]);
    assert_ne!(card().2, running);
    // (how it ended is known, read and kept, its file taken away: the deck knows it ended, whatever runs there)
    becomes("sturnus", &["/opt/made-up/sturnus", "worktree-setup"]);
    assert_eq!(card().2, running);
    let file = sturnus_deck::kept::setup::code_file(mark).unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "0\n").unwrap();
    assert_eq!(
        sturnus_deck::kept::setup::said(&hub.book, &kid).unwrap(),
        None
    );
    assert!(!file.exists());
    assert_ne!(card().2, running);
}

/// A session that was given its first words as it was started, and is none though its terminal is open, stands at a
/// question of its agent's own there: its card says so once it had the time to begin, whichever agent it is, and stays
/// under the name it was given for as long as the terminal does. One that was given nothing waits for the person's first
/// words, as before; and what a setup command took is not its agent's time. (Fixed after 0.61.0: a Codex started by a
/// session stood at the question whether to trust the folder; its card said it was ready for the person's first message,
/// and after an hour it was gone, and the name with it.)
#[test]
fn one_that_does_not_begin_with_its_first_words_stands_at_a_question_of_its_own() {
    let w = world();
    let now = sturnus_base::now();
    let folder = w.p("ws/demo");
    let mut table = vec![];
    let mut put = |marker: &str, kind: &str, pid: i64| {
        let mut p = codex_window(&w, pid, &[kind], &pid.to_string(), &folder, now - 9.0);
        p.comm = kind.into();
        p.env.insert("STURNUS_NEW".into(), marker.into());
        table.push(p);
    };
    for (n, marker) in ["given", "bare", "claude", "odd"].iter().enumerate() {
        let kind = match *marker {
            "claude" => "claude",
            "odd" => "pi",
            _ => "codex",
        };
        put(marker, kind, 731 + n as i64);
    }
    let (hub, table) = hub_over(&w, table);
    let launched = |marker: &str, ago: f64, more: Value| {
        let kind = match marker {
            "claude" => "claude",
            "odd" => "pi",
            _ => "codex",
        };
        let mut l = obj(
            json!({"kind": kind, "name": format!("name-{marker}"), "group": "work", "cwd": folder,
                   "at": sturnus_base::now() - ago, "kept": format!("k-{marker}")}),
        );
        l.extend(obj(more));
        api::Sessions::launched_put(&*hub, marker, l);
    };
    let given = || json!({"given": true});
    let card = |marker: &str| {
        let c = row(&hub, &format!("new:{marker}"));
        assert_eq!(py_s(&c["name"]), format!("name-{marker}"));
        (
            py_s(&c["state"]),
            c.get("stands").is_some(),
            py_s(&c["summary"]),
            py_s(&c["needs_you"]).contains("答完它就开始做交给它的事"),
        )
    };
    let is = |state: &str, stands: bool, said: &str| {
        (state.to_string(), stands, said.to_string(), stands)
    };
    let begins = is("working", false, "开好了，正在开始做交给它的事");
    let stands = is(
        "waiting",
        true,
        "还没开始：它停在自己窗口里的一个提问上，等你回答",
    );
    let unsaid = is("waiting", false, "刚开起来，还没登记成会话");
    // (twenty seconds after: it is beginning; one that was given nothing waits for its first words)
    launched("given", 20.0, given());
    launched("bare", 20.0, json!({}));
    launched("claude", 20.0, given());
    hub.collect().unwrap();
    assert_eq!(card("given"), begins);
    let (state, _, said, _) = card("bare");
    assert_eq!(state, "idle");
    assert!(said.starts_with("开好了，等你说第一句话"), "{said}");
    assert_eq!(card("claude"), unsaid);
    // (over a minute; an agent of which it is not known that it registers is said nothing of that is not known)
    launched("given", 70.0, given());
    launched("claude", 70.0, given());
    launched("odd", 70.0, given());
    hub.collect().unwrap();
    assert_eq!(
        [card("given"), card("claude")],
        [stands.clone(), stands.clone()]
    );
    assert_eq!(card("odd"), unsaid);
    // (hours later: its card is there as long as its terminal is; the others are not known to be any session)
    for marker in ["given", "claude"] {
        launched(marker, 40_000.0, given());
    }
    launched("bare", 3601.0, json!({}));
    launched("odd", 3601.0, given());
    hub.collect().unwrap();
    assert_eq!(
        [card("given"), card("claude")],
        [stands.clone(), stands.clone()]
    );
    let there = |marker: &str| {
        let id = format!("new:{marker}");
        hub.everyone().iter().any(|s| s["id"] == json!(id))
    };
    assert!(!there("bare") && !there("odd"));
    // (what the setup command took is not the agent's time: it has only just been started)
    launched(
        "given",
        300.0,
        json!({"given": true, "set_up": sturnus_base::now() - 5.0}),
    );
    hub.collect().unwrap();
    assert_eq!(card("given"), is("working", false, "正在启动…"));
    launched("given", 40_000.0, given());
    // (its terminal is closed)
    table.0.lock().unwrap().retain(|p| p.pid != 731);
    hub.collect().unwrap();
    assert!(!there("given") && there("claude"));
}

/// What an agent has started has its marks too, and may go on once it has ended: a command it left in the background, a
/// run of its own kind without a window, Codex's shared service. No card is kept for that: nobody could answer there.
#[test]
fn what_an_agent_left_behind_is_not_the_agent() {
    let w = world();
    let folder = w.p("ws/demo");
    let mark = "mark-left";
    let ago = |t: f64| sturnus_base::now() - t;
    let there = |kind: &str, table: Vec<P>| {
        let marked = |mut p: P| {
            p = in_pane(&w, p, "1");
            p.env.insert("STURNUS_NEW".into(), mark.into());
            p
        };
        let (hub, _) = hub_over(&w, table.into_iter().map(marked).collect());
        let l = json!({"kind": kind, "name": "helper", "group": "work", "cwd": folder, "at": ago(7200.0),
                       "kept": "k-1", "given": true});
        api::Sessions::launched_put(&*hub, mark, obj(l));
        hub.collect().unwrap();
        let id = json!(format!("new:{mark}"));
        hub.everyone().iter().any(|s| s["id"] == id)
    };
    let own = |kind: &str| proc(751, kind, &[kind, "Look into the app-server"]);
    let left = || proc(752, "sleep", &["sleep", "9000"]);
    for kind in ["codex", "claude"] {
        assert!(there(kind, vec![own(kind)]) && there(kind, vec![left(), own(kind)]));
        assert!(!there(kind, vec![]) && !there(kind, vec![left()]), "{kind}");
    }
    assert!(!there(
        "claude",
        vec![proc(753, "claude", &["claude", "-p", "x"])]
    ));
    assert!(!there(
        "codex",
        vec![proc(753, "codex", &["codex", "exec", "x"])]
    ));
    let service = ["codex", "app-server", "--listen", "unix://"];
    assert!(!there("codex", vec![proc(755, "codex", &service)]));
    // (the program that runs the setup command first becomes the agent)
    let first = proc(754, "sturnus", &["/x/sturnus", "worktree-setup", "zh"]);
    assert!(there("codex", vec![first]));
}

/// What was started a moment ago and is seen in no pane yet stands for no window: not for the one that is in none, as
/// a Codex in a terminal of the person's own.
#[test]
fn one_just_started_hides_no_window_that_is_in_no_pane() {
    let w = world();
    let folder = w.p("ws/demo");
    let began = sturnus_base::now() - 70.0;
    let mut own = codex_window(&w, 752, &["codex"], "2", &folder, began);
    own.env.retain(|k, _| !k.starts_with("ZELLIJ_"));
    let (hub, _) = hub_over(&w, vec![own]);
    let l = json!({"kind": "codex", "name": "helper", "at": sturnus_base::now() - 8.0, "cwd": folder, "given": true});
    api::Sessions::launched_put(&*hub, "mark-new", obj(l));
    hub.collect().unwrap();
    let all: Vec<String> = hub.everyone().iter().map(|s| py_s(&s["id"])).collect();
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.contains(&"codex-window:752".to_string()), "{all:?}");
}

/// Two windows in one folder: the first stands at a question of its agent's own, with no thread yet, and the second,
/// opened half a minute later, has begun one. That is the second's, and tells nothing of the first: its card stays, and
/// the name it was given; whether the second's thread is known by its hooks, by its own words, or by its file alone.
#[test]
fn the_thread_of_another_window_is_not_taken_for_one_s_own() {
    let w = world();
    let folder = w.p("ws/demo");
    let (mark, id) = ("mark-first", "11111111-2222-7333-8444-0000000000b9");
    let start = sturnus_base::now() - 150.0;
    let began = start + 35.0;
    // (its file has the name Codex gives one, by the time of day here)
    let file = {
        let had = rollout(
            &w,
            id,
            began,
            json!({"cwd": folder, "originator": "codex-tui", "source": "cli"}),
        );
        let t = sturnus_base::py::localtime(began);
        let day = format!("{:04}-{:02}-{:02}", t.year, t.mon, t.mday);
        let time = format!("{:02}-{:02}-{:02}", t.hour, t.min, t.sec);
        let dir = w
            .dir
            .join("home/.codex/sessions")
            .join(day.replace('-', "/"));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("rollout-{day}T{time}-{id}.jsonl"));
        std::fs::rename(had, &file).unwrap();
        file
    };
    let first = || {
        let mut p = codex_window(&w, 753, &["codex", "Review it"], "1", &folder, start);
        p.env.insert("STURNUS_NEW".into(), mark.into());
        p
    };
    let seen = |args: &[&str]| {
        let second = codex_window(&w, 754, args, "2", &folder, began - 1.0);
        let (hub, _) = hub_over(&w, vec![first(), second]);
        let l = json!({"kind": "codex", "name": "helper", "at": start, "kept": "k-1", "cwd": folder, "given": true});
        api::Sessions::launched_put(&*hub, mark, obj(l));
        hub.collect().unwrap();
        let card = row(&hub, &format!("new:{mark}"));
        assert_eq!(
            (&card["name"], &card["stands"]),
            (&json!("helper"), &json!(true))
        );
        hub
    };
    for args in [&["codex"][..], &["codex", "resume", id]] {
        assert_eq!(row(&seen(args), "codex-window:754")["session"], json!(id));
    }
    let now = sturnus_base::now();
    put(
        w.dir.join("mail/board/other.json"),
        &json!({"name": "other", "kind": "codex", "session": id, "state": "idle", "since": began + 2.0, "at": now - 10.0,
                "cwd": folder, "transcript": file}),
    );
    let known = row(&seen(&["codex"]), &format!("codex:{id}"));
    assert_eq!(known["window_pid"], json!(754));
}

/// A deck begun again has the cards of what was started before and is no session yet, as they were: under the name it
/// was given, and known to stand at a question of its agent's own. One whose terminal was closed meanwhile has none, nor
/// one that is a session by then, and nothing of either is kept. (Fixed after 0.61.0: they were idle windows without a
/// name, and the one that had asked for such a session waited for nobody.)
#[test]
fn a_deck_begun_again_has_the_cards_of_what_has_not_begun() {
    let w = world();
    let now = sturnus_base::now();
    let folder = |n: usize| w.p(&format!("ws/demo/{n}"));
    let marks = ["mark-a", "mark-b", "mark-c", "mark-d"];
    let windows = |of: &[usize]| -> Vec<P> {
        let one = |n: &usize| {
            let (pid, pane) = (731 + *n as i64, n.to_string());
            let mut p = codex_window(&w, pid, &["codex", "x"], &pane, &folder(*n), now - 99.0);
            p.env.insert("STURNUS_NEW".into(), marks[*n].into());
            p
        };
        of.iter().map(one).collect()
    };
    let cards = |hub: &Hub| -> Vec<String> {
        hub.collect().unwrap();
        let mut all: Vec<String> = (hub.everyone().iter())
            .map(|s| {
                let of = |k: &str| s.get(k).map(py_s).unwrap_or_default();
                let stands = s.get("stands").is_some();
                format!(
                    "{} {} {} {stands} {}",
                    of("id"),
                    of("name"),
                    of("state"),
                    of("kept")
                )
            })
            .collect();
        all.sort();
        all
    };
    let kept = |hub: &Hub| -> Vec<String> {
        let rows = |c: &_| sturnus_store::dicts(c, "SELECT mark FROM kept_launched", []);
        let rows = hub.book.read(|c| rows(c)).unwrap();
        let mut all: Vec<String> = rows.iter().map(|r| py_s(&r["mark"])).collect();
        all.sort();
        all
    };
    let (hub, _) = hub_over(&w, windows(&[0, 1, 2, 3]));
    for (n, ago, more) in [
        (0, 7200.0, json!({"given": true})),
        (1, 20.0, json!({})),
        // (its setup command took ten minutes, and ended a moment ago)
        (
            2,
            600.0,
            json!({"given": true, "setup": "make", "set_up": now - 2.0}),
        ),
        (3, 90.0, json!({"given": true})),
    ] {
        let mut l = obj(
            json!({"kind": "codex", "name": format!("name-{n}"), "group": "work", "cwd": folder(n),
                   "at": now - ago, "kept": format!("k-{n}")}),
        );
        l.extend(obj(more));
        api::Sessions::launched_put(&*hub, marks[n], l);
    }
    let a = "new:mark-a name-0 waiting true k-0";
    let b = "new:mark-b name-1 idle false k-1";
    let c = "new:mark-c name-2 working false k-2";
    let d = "new:mark-d name-3 waiting true k-3";
    assert_eq!(cards(&hub), [a, b, c, d]);
    assert_eq!(kept(&hub), marks);
    drop(hub);
    // (begun again, and the last one's terminal closed meanwhile)
    let (hub, _) = hub_over(&w, windows(&[0, 1, 2]));
    for _ in 0..2 {
        assert_eq!(cards(&hub), [a, b, c]);
    }
    assert_eq!(kept(&hub), marks[..3]);
    // (the first has been answered: it is a session, and no card any more, here and in a deck begun again)
    let id = "11111111-2222-7333-8444-0000000000d9";
    tui_thread(&w, "name-0", id, sturnus_base::now() - 1.0, &folder(0));
    let there = cards(&hub);
    assert!(
        there.iter().any(|s| s.starts_with(&format!("codex:{id} "))),
        "{there:?}"
    );
    assert_eq!(
        (there.len(), kept(&hub)),
        (3, marks[1..3].iter().map(|m| m.to_string()).collect())
    );
    drop(hub);
    let (hub, _) = hub_over(&w, windows(&[0, 1, 2]));
    let there = cards(&hub);
    assert!(!there.contains(&a.to_string()), "{there:?}");
    assert!(
        [b, c].iter().all(|x| there.contains(&x.to_string())),
        "{there:?}"
    );
}

// ---------- put right after 0.49.0: a session at work shown as stopped, then gone on with as another agent ----------

/// An agent's process in a Zellij pane of the group "work", reporting to the test's mailbox.
fn in_pane(w: &World, mut p: P, pane: &str) -> P {
    for (k, v) in [
        ("ZELLIJ_SESSION_NAME", "work"),
        ("ZELLIJ_PANE_ID", pane),
        ("AMAIL_HOME", &w.p("mail")),
    ] {
        p.env.insert(k.into(), v.into());
    }
    p
}

/// The board's entry of a Claude Code session "lead" whose process is this test's (one that is alive), in pane 1, and
/// its line in Claude Code's own list.
fn lead_entry(w: &World, more: Value) {
    let now = sturnus_base::now();
    let mut e = obj(
        json!({"name": "lead", "kind": "claude", "session": "C-9", "state": "idle", "since": now - 30.0, "at": now - 5.0,
               "cwd": w.p("ws/demo"), "home": w.p("ws/demo"), "pid": std::process::id(), "parent": null,
               "zellij": {"session": "work", "pane": "1"}}),
    );
    e.extend(obj(more));
    put(w.dir.join("mail/board/lead.json"), &Value::Object(e));
    // (and in Claude Code's own list, as a session that runs is)
    let me = std::process::id();
    put(
        w.dir.join(format!("claude/{me}.json")),
        &json!({"pid": me, "sessionId": "C-9", "name": "lead", "cwd": w.p("ws/demo"), "status": "idle", "kind": "interactive",
                "entrypoint": "cli", "updatedAt": (now - 5.0) * 1000.0, "statusUpdatedAt": (now - 30.0) * 1000.0}),
    );
}

#[test]
fn a_session_whose_entry_names_a_pane_it_was_started_from_is_the_person_s_while_its_process_has_a_window()
 {
    // Until 0.49.0 a run with no window that a session started (`claude -p` from its shell) went by the session's
    // mailbox name, and its hooks wrote the pane it was started from into the session's own entry, for good. A row
    // with that word is a run another session started, no session of the person's: the session was shown as stopped
    // while it worked. An entry whose own process is alive and has a window is no such run, whatever it says.
    let w = world();
    let me = i64::from(std::process::id());
    lead_entry(
        &w,
        json!({"from": {"zellij": {"session": "work", "pane": "1"}}}),
    );
    let own = proc(
        me,
        "claude",
        &["claude", "--resume", "C-9", "--name", "lead"],
    );
    let (hub, table) = hub_over(&w, vec![in_pane(&w, own, "1")]);
    hub.collect().unwrap();
    let r = row(&hub, "claude:C-9");
    assert!(r["from"].is_null(), "{r:?}");
    assert!(sturnus_store::bindable(&Value::Object(r.clone())), "{r:?}");
    assert_eq!(pane_of(&r), Some(("work".into(), "1".into())));
    assert!(shown_ids(&hub).contains(&"claude:C-9".to_string()));
    // (a run with no window keeps the pane it was started from: its own process says what it is)
    table.0.lock().unwrap()[0].args = ["claude", "-p", "look at the build"]
        .map(String::from)
        .to_vec();
    hub.collect().unwrap();
    let r = row(&hub, "claude:C-9");
    assert!(r["from"].is_object(), "{r:?}");
    assert!(!sturnus_store::bindable(&Value::Object(r)));
    // (and a window whose process began long after the entry's last event is another's, given the run's number
    // since: the entry is the run's still)
    {
        let mut ps = table.0.lock().unwrap();
        ps[0].args = ["claude", "--resume", "C-1"].map(String::from).to_vec();
        ps[0].start = sturnus_base::now() + 3600.0;
    }
    hub.collect().unwrap();
    assert!(row(&hub, "claude:C-9")["from"].is_object());
}

#[test]
fn a_codex_thread_whose_entry_names_a_pane_is_a_thread_still_where_the_shared_service_holds_it() {
    // The same through Codex's shared service: a run with no window that a command of a thread started went by the
    // name of the window that had started the service, and left its word in that Codex session's entry. The entry's
    // process is the service, where a thread's hooks run; a run of Codex's own has a process of its own.
    let w = world();
    let me = i64::from(std::process::id());
    let now = sturnus_base::now();
    put(
        w.dir.join("mail/board/cx.json"),
        &json!({"name": "cx", "kind": "codex", "session": "T-7", "state": "idle", "since": now - 30.0, "at": now - 5.0,
                "cwd": w.p("ws/demo"), "home": w.p("ws/demo"), "pid": me, "parent": null,
                "zellij": {"session": "work", "pane": "2"},
                "from": {"zellij": {"session": "work", "pane": "2"}}}),
    );
    let service = proc(me, "codex", &["codex", "app-server", "--listen", "unix://"]);
    let (hub, table) = hub_over(&w, vec![service]);
    hub.collect().unwrap();
    let r = row(&hub, "codex:T-7");
    // (whether it is a session of the person's is then said by the rest, as for any thread: this world keeps no
    // conversation file for it)
    assert!(r["from"].is_null(), "{r:?}");
    // (a run of Codex's own keeps the pane it was started from)
    table.0.lock().unwrap()[0].args = ["codex", "exec", "review the branch"]
        .map(String::from)
        .to_vec();
    hub.collect().unwrap();
    let r = row(&hub, "codex:T-7");
    assert!(r["from"].is_object(), "{r:?}");
}

#[test]
fn cursor_s_cli_is_no_session_wherever_it_runs() {
    // Cursor is no agent of the deck's any more: its CLI, which runs as node and was known by its command line, is no
    // session, neither one run from a session's own shell nor one in a pane of its own.
    let w = world();
    let me = i64::from(std::process::id());
    lead_entry(&w, json!({}));
    let own = proc(
        me,
        "claude",
        &["claude", "--resume", "C-9", "--name", "lead"],
    );
    let mut run = proc(
        801,
        "MainThread",
        &["/made-up/.local/bin/agent", "--version"],
    );
    run.ppid = me;
    let apart = proc(802, "MainThread", &["/made-up/.local/bin/cursor-agent"]);
    let (hub, _) = hub_over(
        &w,
        vec![
            in_pane(&w, own, "1"),
            in_pane(&w, run, "1"),
            in_pane(&w, apart, "2"),
        ],
    );
    hub.collect().unwrap();
    let ids: Vec<String> = hub.everyone().iter().map(|s| py_s(&s["id"])).collect();
    assert_eq!(ids, ["claude:C-9"]);
}

// ---------- put right after 0.49.0: a session called what a live one is called was that session to the deck ----------

/// A child that sleeps, ended when the test is over (by its own handle: no other process is touched).
struct Sleeper(std::process::Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Claude Code calls a session nobody named `<folder>-xx`, and a person's projects are folders named alike: a
/// session started in one was called what a session at work in another was called. The board had one entry for the
/// name, the deck one row: the new session's first event went into the older one's entry, and the row was given
/// the older one's process and place. Each is a row of its own now, with its own process, place and folder. (What
/// the record makes of the two: `spaces.rs`, `test_kept.rs`.)
#[test]
fn a_session_called_what_a_live_one_is_called_is_a_row_of_its_own() {
    let w = world();
    std::fs::create_dir_all(w.dir.join("ws/notes")).unwrap();
    let now = sturnus_base::now();
    // (the new session's process is this test's, the older one's a child of it that sleeps: both alive)
    let new = i64::from(std::process::id());
    let child = Sleeper(
        std::process::Command::new("/bin/sleep")
            .arg("600")
            .spawn()
            .unwrap(),
    );
    let old = i64::from(child.0.id());
    let listed = |pid: i64, conv: &str, folder: &str, status: &str, began: f64| {
        put(
            w.dir.join(format!("claude/{pid}.json")),
            &json!({"pid": pid, "sessionId": conv, "name": "project-3c", "cwd": w.p(folder), "status": status,
                    "kind": "interactive", "entrypoint": "cli", "startedAt": began * 1000.0, "updatedAt": (now - 5.0) * 1000.0,
                    "statusUpdatedAt": (now - 30.0) * 1000.0}),
        );
    };
    listed(old, "C-old", "ws/demo", "idle", now + 1.0);
    listed(new, "C-new", "ws/notes", "busy", now + 2.0);
    let table = || {
        vec![
            in_pane(&w, proc(old, "claude", &["claude"]), "1"),
            in_pane(&w, proc(new, "claude", &["claude"]), "3"),
        ]
    };
    let shown = |hub: &Hub, conv: &str| {
        let s = row(hub, &format!("claude:{conv}"));
        (
            py_s(&s["name"]),
            s["pid"].as_i64().unwrap_or(0),
            pane_of(&s).map(|p| p.1).unwrap_or_default(),
            py_s(&s["home"]),
            py_s(&s["cc_status"]),
        )
    };
    let own = |name: &str| name.starts_with("project-3c-") && name.len() == "project-3c-".len() + 4;

    // Before either has said a word to the mailbox: the one that began first keeps the name.
    let (hub, _) = hub_over(&w, table());
    hub.collect().unwrap();
    let (theirs, mine) = (shown(&hub, "C-old"), shown(&hub, "C-new"));
    assert_eq!(
        theirs,
        (
            "project-3c".into(),
            old,
            "1".into(),
            w.p("ws/demo"),
            "idle".into()
        )
    );
    assert!(own(&mine.0), "{mine:?}");
    assert_eq!(
        (mine.1, mine.2.as_str(), mine.3.as_str(), mine.4.as_str()),
        (new, "3", w.p("ws/notes").as_str(), "busy")
    );

    // What 0.49.0 left under the name: the new session's first event, in the older one's entry. The entry is of the
    // new session (its process): that one keeps the name, and the older one is shown by what Claude Code says of it.
    put(
        w.dir.join("mail/board/project-3c.json"),
        &json!({"name": "project-3c", "kind": "claude", "session": "C-new", "state": "working", "since": now - 30.0,
                "at": now - 5.0, "cwd": w.p("ws/notes"), "home": w.p("ws/notes"), "pid": new, "parent": null,
                "zellij": {"session": "work", "pane": "3"}}),
    );
    let (hub, _) = hub_over(&w, table());
    hub.collect().unwrap();
    let (theirs, mine) = (shown(&hub, "C-old"), shown(&hub, "C-new"));
    assert_eq!(
        mine,
        (
            "project-3c".into(),
            new,
            "3".into(),
            w.p("ws/notes"),
            "busy".into()
        )
    );
    assert!(own(&theirs.0), "{theirs:?}");
    assert_eq!(
        (
            theirs.1,
            theirs.2.as_str(),
            theirs.3.as_str(),
            theirs.4.as_str()
        ),
        (old, "1", w.p("ws/demo").as_str(), "idle")
    );
    assert_eq!(shown_ids(&hub), ["claude:C-new", "claude:C-old"]);

    // Claude Code has given the new session a name of its own since (as it does a few seconds on), and the entry
    // under the old name is still there: the older session is not shown with the new one's conversation and pane.
    listed(new, "C-new", "ws/notes", "busy", now + 2.0);
    put(
        w.dir.join(format!("claude/{new}.json")),
        &json!({"pid": new, "sessionId": "C-new", "name": "notes-map", "cwd": w.p("ws/notes"), "status": "busy",
                "kind": "interactive", "entrypoint": "cli", "startedAt": (now + 2.0) * 1000.0, "updatedAt": (now - 5.0) * 1000.0,
                "statusUpdatedAt": (now - 30.0) * 1000.0}),
    );
    let (hub, _) = hub_over(&w, table());
    hub.collect().unwrap();
    assert_eq!(
        shown(&hub, "C-old"),
        (
            "project-3c".into(),
            old,
            "1".into(),
            w.p("ws/demo"),
            "idle".into()
        )
    );
    assert_eq!(
        shown(&hub, "C-new"),
        (
            "notes-map".into(),
            new,
            "3".into(),
            w.p("ws/notes"),
            "busy".into()
        )
    );

    // The older session stands at a question of its own (Claude Code's list says so), and the entry left under its
    // name tells of a question of the new session's: that is not shown as the older one's, and not what an answer
    // from the phone is held against.
    put(
        w.dir.join(format!("claude/{old}.json")),
        &json!({"pid": old, "sessionId": "C-old", "name": "project-3c", "cwd": w.p("ws/demo"), "status": "waiting",
                "kind": "interactive", "entrypoint": "cli", "startedAt": (now + 1.0) * 1000.0, "updatedAt": (now - 5.0) * 1000.0,
                "statusUpdatedAt": (now - 30.0) * 1000.0}),
    );
    put(
        w.dir.join("mail/board/project-3c.json"),
        &json!({"name": "project-3c", "kind": "claude", "session": "C-new", "state": "waiting", "since": now - 30.0,
                "at": now + 60.0, "cwd": w.p("ws/notes"), "home": w.p("ws/notes"), "pid": new, "parent": null,
                "zellij": {"session": "work", "pane": "3"}, "waiting_for": "permission",
                "asking": {"tool": "Bash", "what": "the other session's question"}}),
    );
    let (hub, _) = hub_over(&w, table());
    hub.collect().unwrap();
    let theirs = row(&hub, "claude:C-old");
    let said = |k: &str| theirs.get(k).filter(|v| !v.is_null()).cloned();
    assert_eq!(
        (py_s(&theirs["state"]), said("asking"), said("waiting_for")),
        ("waiting".to_string(), None, None),
        "{theirs:?}"
    );
    let (line, entry) = sturnus_deck::phone::phone_now(&theirs).unwrap();
    assert_eq!(line.unwrap()["sessionId"], "C-old");
    assert!(entry.is_empty(), "{entry:?}");
}

#[test]
fn review_pending_item_survives_history_trimming() {
    struct QueueWithHistory;
    impl api::Queue for QueueWithHistory {
        fn queue_act(&self, _: &Obj) -> anyhow::Result<api::Done> {
            unreachable!()
        }
        fn queue(&self) -> Vec<Obj> {
            let mut rows = vec![obj(json!({"id":"waiting-for-me","status":"ready"}))];
            rows.extend((0..120).map(|i| obj(json!({"id":i.to_string(),"status":"sent"}))));
            rows
        }
    }
    let w = world();
    let m = made(&w);
    m.hub.queue.set(Some(Arc::new(QueueWithHistory)));
    m.hub.collect().unwrap();
    let state = m.hub.state();
    let shown = state["queue"].as_array().unwrap();
    assert!(
        shown.iter().any(|q| q["id"] == "waiting-for-me"),
        "{} rows, none ready",
        shown.len()
    );
}

// ---------- stopped before it is a session, and what is not stopped with it (after 0.62.0) ----------

/// The deck in use, as long as it lives: what it ends here are processes of the test's table.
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

/// No tasks. A collect asks for them once it has its rows: what is put here is done then, once, as what the person does
/// while the deck looks.
#[derive(Default)]
struct NoTasks(Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl api::Tasks for NoTasks {
    fn scope_at(&self, _: &str) -> Option<(String, String)> {
        None
    }
    fn scope_of(&self, _: &Obj) -> Option<(String, String)> {
        None
    }
    fn task_brief(&self, _: &Obj) -> String {
        String::new()
    }
    fn tasks_tick(&self, _: &[Obj]) -> Vec<Obj> {
        let meanwhile = self.0.lock().unwrap().take();
        if let Some(does) = meanwhile {
            does();
        }
        Vec::new()
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn tasks_current(&self) -> Obj {
        Obj::new()
    }
}

/// The hub with the sessions that last and the workspaces over it, as a deck has them: the page's Stop goes through all
/// three.
struct Whole {
    hub: Arc<Hub>,
    keep: Arc<Keep>,
    tasks: Arc<NoTasks>,
    table: Arc<Table>,
    /// The processes it told to end, in order.
    ended: Arc<Mutex<Vec<i64>>>,
    /// Whether one told to end takes its time: it is there until the test takes it out of the table.
    slow: Arc<std::sync::atomic::AtomicBool>,
}

fn whole(w: &World, table: Vec<P>) -> Whole {
    let (hub, table) = hub_over(w, table);
    whole_of(hub, table)
}

fn whole_of(hub: Arc<Hub>, table: Arc<Table>) -> Whole {
    let (ended, slow): (Arc<Mutex<Vec<i64>>>, Arc<std::sync::atomic::AtomicBool>) =
        Default::default();
    let (told, takes, all) = (ended.clone(), slow.clone(), table.clone());
    let tasks = Arc::new(NoTasks::default());
    let keep = Arc::new(Keep::new(sturnus_deck::kept::With {
        cfg: hub.cfg.clone(),
        terms: hub.terms.clone(),
        book: hub.book.clone(),
        sessions: hub.clone(),
        accounts: Arc::new(NoAccounts),
        summaries: Arc::new(p16::Summaries::default()),
        tasks: tasks.clone(),
        kill: Arc::new(move |pid| {
            told.lock().unwrap().push(pid);
            if !takes.load(Ordering::Relaxed) {
                all.0.lock().unwrap().retain(|p| p.pid != pid);
            }
        }),
    }));
    let spaces = sturnus_deck::spaces::Spaces::new(sturnus_deck::spaces::With {
        book: hub.book.clone(),
        sessions: hub.clone(),
        accounts: Arc::new(NoAccounts),
        kept: keep.clone(),
        terms: hub.terms.clone(),
        boot: Arc::new(|| 0.0),
        lasting: Arc::new(|_| false),
        claude_conf: String::new(),
    });
    hub.kept.set(Some(keep.clone()));
    hub.spaces.set(Some(Arc::new(spaces)));
    hub.tasks.set(Some(tasks.clone()));
    Whole {
        hub,
        keep,
        tasks,
        table,
        ended,
        slow,
    }
}

impl Whole {
    /// A session of KIND started from the page AGO seconds ago under MARK, in the terminal of the process PID (its first
    /// words with it, when GIVEN), and no session yet: its id in the record.
    fn started(
        &self,
        w: &World,
        kind: &str,
        mark: &str,
        pid: i64,
        ago: f64,
        given: bool,
    ) -> String {
        let kid = self
            .hub
            .book
            .add("Look into it", &w.p("ws/demo"), kind, None, "", None)
            .unwrap();
        self.opened(w, &kid, kind, mark, pid, ago, given);
        self.hub.collect().unwrap();
        kid
    }

    /// The terminal of `started` opened for the session KID, which no look of the deck has seen yet.
    #[allow(clippy::too_many_arguments)]
    fn opened(
        &self,
        w: &World,
        kid: &str,
        kind: &str,
        mark: &str,
        pid: i64,
        ago: f64,
        given: bool,
    ) {
        let at = sturnus_base::now() - ago;
        self.hub.book.start(mark, kid, Some(at)).unwrap();
        self.table.env(pid, "STURNUS_NEW", mark);
        self.table.env(pid, "STURNUS_SESSION", kid);
        let mut l = obj(
            json!({"kind": kind, "name": "helper", "group": "work", "cwd": w.p("ws/demo"), "at": at, "kept": kid}),
        );
        if given {
            l.insert("given".into(), true.into());
        }
        api::Sessions::launched_put(&*self.hub, mark, l);
    }

    /// What the page's Archive answers for the session KID.
    fn put_away(&self, kid: &str) -> (bool, String) {
        line(
            self.keep
                .kept_act(&obj(json!({"id": kid, "do": "archive"}))),
        )
    }

    fn told_to_end(&self) -> Vec<i64> {
        self.ended.lock().unwrap().clone()
    }

    /// What the page's Stop answers for the session KID.
    fn stop(&self, kid: &str) -> (bool, String) {
        line(self.keep.kept_act(&obj(json!({"id": kid, "do": "stop"}))))
    }

    /// Whether the state the page polls has the session KID as one that runs, or a card of one that starts; and what the
    /// record says of it.
    fn stands(&self, kid: &str) -> (bool, String) {
        let state = self.hub.state();
        let rows = |k: &str| state[k].as_array().unwrap().clone();
        let kept = rows("kept").into_iter().find(|k| k["id"] == kid).unwrap();
        let live =
            !kept["live"].is_null() || rows("sessions").iter().any(|s| s["starting"] == true);
        assert_eq!(live, !self.keep.kept_row(kid).unwrap()["live"].is_null());
        (
            live,
            py_s(&self.hub.book.get(kid).unwrap().unwrap()["state"]),
        )
    }
}

/// A window of the agent KIND in a pane, and a program it started.
fn window_of(w: &World, kind: &str, pid: i64) -> Vec<P> {
    let began = sturnus_base::now() - 9.0;
    let mut own = codex_window(w, pid, &[kind, "Look into it"], "1", &w.p("ws/demo"), began);
    own.comm = kind.into();
    let mut helper = proc(pid + 1, "node", &["node", "a-server.js"]);
    helper.ppid = pid;
    vec![own, helper]
}

/// One that stands at a question of its agent's own, before it is a session, is stopped as any other: its window's
/// process is ended with what it started, its card is gone at once, and while its process still goes it is not shown as
/// running again. (Its card named no process, so a stop said that it did not run in a terminal of this machine; the
/// session that had started it could not stop it either. What was stopped as it came up was shown as starting for up to
/// twenty seconds.)
#[test]
fn one_that_is_no_session_yet_is_stopped_as_any_other() {
    let w = world();
    let _in_use = InUse::new();
    for (n, (kind, ago, given)) in [
        ("codex", 70.0, true),
        ("claude", 70.0, true),
        // (as it comes up; and a Codex that waits for the person's first words)
        ("codex", 5.0, true),
        ("claude", 5.0, false),
        ("codex", 300.0, false),
    ]
    .into_iter()
    .enumerate()
    {
        let what = format!("{kind}, {ago} seconds ago, {given}");
        let pid = 731 + 10 * n as i64;
        let m = whole(&w, window_of(&w, kind, pid));
        let mark = format!("mark-{n}");
        let kid = m.started(&w, kind, &mark, pid, ago, given);
        let card = row(&m.hub, &format!("new:{mark}"));
        assert_eq!(card["pid"], json!(pid), "{what}");
        assert!(m.stands(&kid).0, "{what}");
        m.slow.store(true, Ordering::Relaxed);
        assert_eq!(m.stop(&kid), (true, String::new()), "{what}");
        assert_eq!(*m.ended.lock().unwrap(), [pid, pid + 1], "{what}");
        let gone = |when: &str| {
            assert_eq!(m.stands(&kid), (false, "stopped".into()), "{what}: {when}");
            assert!(
                !api::Sessions::launched_kept(&*m.hub, &kid),
                "{what}: {when}"
            );
            let card = |s: &Obj| s["id"] == json!(format!("new:{mark}"));
            assert!(!m.hub.everyone().iter().any(card), "{what}: {when}");
        };
        gone("at once");
        m.hub.collect().unwrap();
        gone("while its process goes");
        m.table.0.lock().unwrap().clear();
        m.hub.collect().unwrap();
        gone("after");
    }
}

/// A Codex window whose card has gone (it was opened over an hour ago with nothing said in it) has a process of its own
/// all the same. One whose terminal is not up yet has none: that is said, and not that it runs elsewhere.
#[test]
fn a_window_its_hooks_have_not_named_is_stopped_and_one_not_up_yet_is_to_be_waited_for() {
    let w = world();
    let _in_use = InUse::new();
    let m = whole(&w, window_of(&w, "codex", 731));
    let kid = m.started(&w, "codex", "mark-old", 731, 3700.0, false);
    assert_eq!(row(&m.hub, "codex-window:731")["kept"], json!(kid));
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(*m.ended.lock().unwrap(), [731, 732]);
    m.hub.collect().unwrap();
    assert_eq!(m.stands(&kid), (false, "stopped".into()));

    let m = whole(&w, vec![proc(5, "zsh", &["zsh"])]);
    let kid = m.started(&w, "codex", "mark-new", 5, 3.0, true);
    assert_eq!(m.stop(&kid), (false, "它的终端还在打开，过几秒再停".into()));
    assert!(m.ended.lock().unwrap().is_empty());
}

/// The person's setup command runs before the agent: the session runs, for the clock's pass too, and its stop ends the
/// command. (The card of a session that starts was taken for its agent: at the first pass its setup counted as ended,
/// the bound of thirty minutes held for nothing, and a stop found nothing to end.)
#[test]
fn a_card_is_no_agent_to_the_setup_that_runs_before_one() {
    let w = world();
    let _in_use = InUse::new();
    let up = |mark: &str| {
        let first = proc(
            700,
            "sturnus",
            &[
                "/x/sturnus",
                "worktree-setup",
                "zh",
                "/f",
                "npm ci",
                "claude",
            ],
        );
        let mut shell = proc(701, "sh", &["sh", "-c", "npm ci"]);
        shell.ppid = 700;
        let m = whole(&w, vec![in_pane(&w, first, "1"), shell]);
        let (book, folder) = (&m.hub.book, w.p("ws/demo"));
        let kid = book
            .add("Fix the list", &folder, "claude", None, "", None)
            .unwrap();
        sturnus_deck::kept::setup::keep(book, &kid, "npm ci", mark).unwrap();
        book.start(mark, &kid, None).unwrap();
        m.table.env(700, "STURNUS_NEW", mark);
        let l = json!({"kind": "claude", "name": "helper", "group": "work", "cwd": folder, "at": sturnus_base::now() - 9.0,
                       "kept": kid, "setup": "npm ci"});
        api::Sessions::launched_put(&*m.hub, mark, obj(l));
        m.hub.collect().unwrap();
        (m, kid)
    };
    let running = "在跑这个仓库的准备命令，跑完 agent 才开始：npm ci";
    let (m, kid) = up("0a1b2c3d4e50");
    for ago in [0.0, 1700.0] {
        assert!(
            m.keep
                .setups_pass(sturnus_base::now() + ago)
                .unwrap()
                .is_empty()
        );
        m.hub.collect().unwrap();
        assert_eq!(row(&m.hub, "new:0a1b2c3d4e50")["summary"], json!(running));
    }
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(*m.ended.lock().unwrap(), [700, 701]);
    assert_eq!(m.stands(&kid), (false, "stopped".into()));
    m.hub.collect().unwrap();
    assert_eq!(m.stands(&kid), (false, "stopped".into()));
    // (past its bound: ended by the clock, and off the page)
    let (m, kid) = up("0a1b2c3d4e51");
    let past = sturnus_base::now() + sturnus_deck::kept::setup::MOST_SECONDS + 1.0;
    assert_eq!(m.keep.setups_pass(past).unwrap(), [kid.as_str()]);
    assert_eq!(m.stands(&kid), (false, "stopped".into()));
    m.hub.collect().unwrap();
    assert_eq!(m.stands(&kid), (false, "stopped".into()));
    // (one that takes its time: each of its processes is told once)
    let (m, kid) = up("0a1b2c3d4e52");
    m.slow.store(true, Ordering::Relaxed);
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(m.told_to_end(), [700, 701]);
    // (its command ends, and it becomes the agent, right as it is to be ended: past its bound the agent is left alone,
    // at the page's Stop it is what is stopped)
    let ends_now = |m: &Whole, mark: &str| {
        let table = m.table.clone();
        let code = sturnus_deck::kept::setup::code_file(mark).unwrap();
        *m.table.1.lock().unwrap() = Some(Box::new(move || {
            std::fs::create_dir_all(code.parent().unwrap()).unwrap();
            std::fs::write(code, "0\n").unwrap();
            let mut t = table.0.lock().unwrap();
            t.retain(|p| p.pid == 700);
            t[0].comm = "claude".into();
            t[0].args = vec!["claude".into()];
        }));
    };
    let (m, kid) = up("0a1b2c3d4e53");
    ends_now(&m, "0a1b2c3d4e53");
    assert!(m.keep.setups_pass(past).unwrap().is_empty());
    assert!(m.told_to_end().is_empty());
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(m.told_to_end(), [700]);
    let (m, kid) = up("0a1b2c3d4e54");
    ends_now(&m, "0a1b2c3d4e54");
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(m.told_to_end(), [700]);
    assert_eq!(m.stands(&kid), (false, "stopped".into()));
}

/// Every Codex window of the machine has its threads in one shared service, which the first of them brought up: it
/// stays, with what runs in it, when that window's session is stopped. (It was ended with the window, and every other
/// Codex session of the machine with it.) What the window itself started goes with it.
#[test]
fn the_service_all_codex_windows_share_stays_when_the_one_that_began_it_is_stopped() {
    let w = world();
    let _in_use = InUse::new();
    let under = |pid: i64, ppid: i64, args: &[&str]| {
        let mut p = proc(pid, args[0], args);
        p.ppid = ppid;
        p
    };
    let mut table = window_of(&w, "codex", 731);
    table.extend([
        under(733, 731, &["codex", "app-server", "--listen", "unix://"]),
        under(734, 733, &["zsh", "-c", "npm test"]),
        under(735, 734, &["codex", "exec", "look at the branch"]),
        under(
            736,
            731,
            &["codex", "app-server", "daemon", "pid-update-loop"],
        ),
        // (a run of the window's own, and what that one started)
        under(737, 732, &["codex", "exec", "look into the app-server"]),
        under(738, 737, &["zsh", "-c", "git diff"]),
    ]);
    let m = whole(&w, table);
    let kid = m.started(&w, "codex", "mark-first", 731, 40.0, true);
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(*m.ended.lock().unwrap(), [731, 732, 737, 738]);
}

/// A thread Codex itself started for another has no process of its own: its hooks run in the shared service, or in the
/// window of the one it was started for. The page's Stop of what a session started is refused there, in words. (It
/// ended that process, and every Codex session of the machine with it.) A run with a process of its own is stopped as
/// before.
#[test]
fn a_sub_agent_in_codex_s_shared_service_is_not_stopped_by_ending_that() {
    let w = world();
    let me = i64::from(std::process::id());
    let (now, folder) = (sturnus_base::now(), w.p("ws/demo"));
    let (top, sub) = (
        "11111111-2222-7333-8444-0000000000c1",
        "11111111-2222-7333-8444-0000000000c2",
    );
    tui_thread(&w, "cx", top, now - 60.0, &folder);
    let spawned = json!({"subagent": {"thread_spawn": {"parent_thread_id": top, "depth": 1, "agent_role": "explorer"}}});
    let file = rollout(
        &w,
        sub,
        now - 30.0,
        json!({"cwd": folder, "source": spawned}),
    );
    let entry = |name: &str, session: &str, more: Value| {
        let mut e = obj(
            json!({"name": name, "kind": "codex", "session": session, "state": "working", "since": now - 30.0,
                               "at": now - 1.0, "cwd": folder, "pid": me}),
        );
        e.extend(obj(more));
        put(
            w.dir.join(format!("mail/board/{name}.json")),
            &Value::Object(e),
        );
    };
    entry("cx-sub", sub, json!({"transcript": file}));
    let (hub, table) = hub_over(
        &w,
        vec![proc(
            me,
            "codex",
            &["codex", "app-server", "--listen", "unix://"],
        )],
    );
    hub.collect().unwrap();
    let id = format!("codex:{sub}");
    let r = row(&hub, &id);
    assert_eq!(
        (&r["parent"], &r["pid"]),
        (&json!("cx"), &json!(me)),
        "{r:?}"
    );
    let stop = |id: &str| act(&hub, "stop", json!({"id": id}));
    let none =
        "它没有单独的进程可以结束：它在 Codex 共用的后台服务里跑。去启动它的那条会话里让它停";
    assert_eq!(stop(&id), (false, none.into()));
    // (an older Codex, with no shared service: the process is the window's)
    table.0.lock().unwrap()[0].args = vec!["codex".into()];
    hub.collect().unwrap();
    assert_eq!(stop(&id), (false, none.into()));
}

/// Stopped while the deck looks: that look has its card already, and does not put it back on the page. Put away before
/// its terminal is up it would come up all the same: that is said, and nothing is changed.
#[test]
fn one_stopped_while_the_deck_looks_is_not_put_back() {
    let w = world();
    let _in_use = InUse::new();
    let m = whole(&w, window_of(&w, "claude", 731));
    let kid = m.started(&w, "claude", "mark-meanwhile", 731, 40.0, true);
    let (hub, ended) = (m.hub.clone(), Arc::new(AtomicUsize::new(0)));
    let (k, n) = (kid.clone(), ended.clone());
    *m.tasks.0.lock().unwrap() = Some(Box::new(move || {
        hub.book.close(&k, "stopped", None).unwrap();
        api::Sessions::launched_over(&*hub, "mark-meanwhile");
        n.fetch_add(1, Ordering::Relaxed);
    }));
    m.hub.collect().unwrap();
    assert_eq!(ended.load(Ordering::Relaxed), 1);
    let cards = |rows: &[Obj]| rows.iter().filter(|s| s.contains_key("starting")).count();
    assert_eq!((cards(&m.hub.everyone()), cards(&m.hub.all())), (0, 0));
    let state = m.hub.state();
    let shown = state["sessions"].as_array().unwrap();
    assert!(shown.iter().all(|s| s["starting"].is_null()), "{shown:?}");
    assert_eq!(m.stands(&kid), (false, "stopped".into()));

    // (its pane's shell alone is there)
    let m = whole(&w, vec![proc(5, "zsh", &["zsh"])]);
    let kid = m.started(&w, "claude", "mark-away", 5, 3.0, true);
    let was = m.hub.book.get(&kid).unwrap();
    assert_eq!(
        m.put_away(&kid),
        (false, "它的终端还在打开，过几秒再归档".into())
    );
    assert_eq!(m.hub.book.get(&kid).unwrap(), was);
}

/// One that starts is waited for when it is to go on with another model; that it runs in Codex's own app was said of it.
#[test]
fn one_that_starts_is_not_said_to_be_in_the_codex_app() {
    let w = world();
    let m = whole(&w, window_of(&w, "codex", 731));
    let kid = m.started(&w, "codex", "mark-model", 731, 40.0, true);
    let page = m.keep.agents_page();
    assert_eq!(page["cannot"], json!({}), "{kid}: {page}");
    // (its agent is not there yet: its pane's shell alone)
    let m = whole(&w, vec![proc(731, "zsh", &["zsh"])]);
    let kid = m.started(&w, "codex", "mark-shell", 731, 3.0, true);
    assert!(row(&m.hub, "new:mark-shell").get("pid").is_none());
    let page = m.keep.agents_page();
    assert_eq!(page["cannot"], json!({}), "{kid}: {page}");
}

/// Its terminal has just been opened, and no look of the deck has seen it: stopped or put away, its agent is found by
/// the mark its terminal was opened under, and ended. (It was said to be put away, and came up a moment later.)
#[test]
fn one_no_look_has_seen_yet_is_ended_when_it_is_stopped_or_put_away() {
    let w = world();
    let _in_use = InUse::new();
    for (n, (kind, away)) in [("claude", true), ("codex", true), ("codex", false)]
        .into_iter()
        .enumerate()
    {
        let what = format!("{kind}, {away}");
        let pid = 741 + 10 * n as i64;
        let m = whole(&w, window_of(&w, kind, pid));
        let book = &m.hub.book;
        let kid = book
            .add("Look into it", &w.p("ws/demo"), kind, None, "", None)
            .unwrap();
        m.hub.collect().unwrap();
        m.opened(&w, &kid, kind, &format!("mark-new-{n}"), pid, 0.5, true);
        let done = if away { m.put_away(&kid) } else { m.stop(&kid) };
        assert_eq!(done, (true, String::new()), "{what}");
        assert_eq!(m.told_to_end(), [pid, pid + 1], "{what}");
        assert!(
            !api::Sessions::launched_kept(&*m.hub, &kid),
            "{what}: awaited"
        );
        m.hub.collect().unwrap();
        let (live, k) = (
            m.keep.kept_row(&kid).unwrap()["live"].clone(),
            book.get(&kid).unwrap().unwrap(),
        );
        assert_eq!(
            (live, &k["state"], !k["archived"].is_null()),
            (Value::Null, &json!("stopped"), away),
            "{what}"
        );
    }
}

/// What Codex's shared service runs has the mark of the window that brought the service up, a window of Codex's in it
/// too: that is not the window the page opened, whether that one is there or has gone.
#[test]
fn a_window_run_in_the_shared_service_is_not_taken_for_the_one_the_page_opened() {
    let w = world();
    let _in_use = InUse::new();
    let (mark, now) = ("mark-given-on", sturnus_base::now());
    let mut service = proc(
        753,
        "codex",
        &["codex", "app-server", "--listen", "unix://"],
    );
    service.ppid = 751;
    let mut shell = proc(754, "zsh", &["zsh", "-c", "codex resume"]);
    shell.ppid = 753;
    let folder = w.p("ws/demo");
    let mut inner = codex_window(&w, 755, &["codex", "resume"], "1", &folder, now - 1.0);
    inner.ppid = 754;
    inner.env.insert("STURNUS_NEW".into(), mark.into());
    let mut table = vec![inner];
    table.extend(window_of(&w, "codex", 751));
    table.extend([service, shell]);
    let m = whole(&w, table);
    let kid = m.started(&w, "codex", mark, 751, 12.0, true);
    assert_eq!(row(&m.hub, &format!("new:{mark}"))["pid"], json!(751));
    assert_eq!(m.stop(&kid), (true, String::new()));
    assert_eq!(m.told_to_end(), [751, 752]);
    // (its window has gone by itself, what the service runs has not)
    let kid = {
        m.table
            .0
            .lock()
            .unwrap()
            .extend(window_of(&w, "codex", 761));
        let kid = m.started(&w, "codex", "mark-gone", 761, 30.0, true);
        let mut t = m.table.0.lock().unwrap();
        t.retain(|p| p.pid < 760);
        let inner = t.iter_mut().find(|p| p.pid == 755).unwrap();
        inner.env.insert("STURNUS_NEW".into(), "mark-gone".into());
        kid
    };
    m.hub.collect().unwrap();
    assert!(!m.stands(&kid).0);
    assert_eq!(m.told_to_end(), [751, 752]);
}

/// A process's number may be another's by the time it is told to end: while the deck looks through what it started, or
/// since the deck last looked. Nothing of that other one is ended.
#[test]
fn a_number_that_is_another_process_s_by_now_is_not_ended() {
    let w = world();
    let _in_use = InUse::new();
    let m = whole(&w, window_of(&w, "claude", 771));
    let kid = m.started(&w, "claude", "mark-reused", 771, 9.0, true);
    let table = m.table.clone();
    *m.table.1.lock().unwrap() = Some(Box::new(move || {
        table.0.lock().unwrap().clear();
        table.another(771, "zsh");
        let mut under = proc(775, "git", &["git", "status"]);
        under.ppid = 771;
        table.0.lock().unwrap().push(under);
    }));
    assert!(!m.stop(&kid).0);
    assert!(m.told_to_end().is_empty());

    let m = whole(&w, window_of(&w, "codex", 781));
    let kid = m.started(&w, "codex", "mark-reused-2", 781, 9.0, true);
    m.table.another(781, "zsh");
    assert!(!m.stop(&kid).0 && !m.put_away(&kid).0);
    assert!(m.told_to_end().is_empty());
}

/// A stop that comes late, with what the deck saw before the session was stopped and started again: the start since then
/// is another one, and stays.
#[test]
fn a_stop_that_comes_late_leaves_what_was_started_since() {
    let w = world();
    let _in_use = InUse::new();
    let m = whole(&w, window_of(&w, "codex", 791));
    let kid = m.started(&w, "codex", "mark-first", 791, 9.0, true);
    let was = row(&m.hub, "new:mark-first");
    assert_eq!(m.stop(&kid), (true, String::new()));
    m.table
        .0
        .lock()
        .unwrap()
        .extend(window_of(&w, "codex", 795));
    m.opened(&w, &kid, "codex", "mark-second", 795, 0.5, true);
    m.hub.collect().unwrap();
    api::Kept::stop_kept(&*m.keep, &kid, Some(&was), "stopped").unwrap();
    assert_eq!(m.told_to_end(), [791, 792]);
    assert!(api::Sessions::launched_kept(&*m.hub, &kid));
    m.hub.collect().unwrap();
    assert_eq!(row(&m.hub, "new:mark-second")["pid"], json!(795));
    assert!(m.stands(&kid).0);
}

/// Codex's shared service goes on telling of a thread whose window the deck ended: it is over at once, can be gone on
/// with, and is there again once something stirs in it (it may go on in Codex's own app). (For two minutes it was a
/// session that ran in no terminal of this machine, which could be neither stopped nor gone on with.)
#[test]
fn a_codex_thread_is_over_as_soon_as_its_window_is_stopped() {
    let w = world();
    let _in_use = InUse::new();
    let me = i64::from(std::process::id());
    let (now, folder) = (sturnus_base::now(), w.p("ws/demo"));
    // (the service was brought up by that window, by another; a thread begun in Codex's own app)
    for (n, (parent, from)) in [(821, "codex-tui"), (1, "codex-tui"), (1, "codex_app")]
        .into_iter()
        .enumerate()
    {
        let what = format!("{parent}, {from}");
        let th = format!("11111111-2222-7333-8444-00000000007{n}");
        let args = ["codex", "resume", &th];
        let window = codex_window(&w, 821, &args, "1", &folder, now - 80.0);
        let mut service = proc(me, "codex", &["codex", "app-server", "--listen", "unix://"]);
        service.ppid = parent;
        let meta = json!({"cwd": folder, "originator": from, "source": "cli"});
        let file = rollout(&w, &th, now - 100.0, meta);
        let said = |at: f64| {
            let e = json!({"name": "seen", "kind": "codex", "session": th, "transcript": file, "cwd": folder,
                           "state": "idle", "at": at, "since": now - 20.0, "pid": me});
            put(w.dir.join("mail/board/seen.json"), &e);
        };
        said(now - 1.0);
        let m = whole(&w, vec![window, service]);
        m.hub.collect().unwrap();
        let r = row(&m.hub, &format!("codex:{th}"));
        assert_eq!(r["window_pid"], json!(821), "{what}");
        let kid = py_s(&r["kept"]);
        assert_eq!(m.stop(&kid), (true, String::new()), "{what}");
        assert_eq!(m.told_to_end(), [821], "{what}");
        // (what the end of its window still writes of it, a moment later, is not a word of its own)
        said(sturnus_base::now() + 3.0);
        for _ in 0..2 {
            m.hub.collect().unwrap();
            assert_eq!(m.stands(&kid), (false, "stopped".into()), "{what}");
        }
        said(sturnus_base::now() + 20.0);
        m.hub.collect().unwrap();
        assert!(m.stands(&kid).0, "{what}");
    }
}

/// What a session started is stopped by its process only while that is its own: not one of Codex's whose hooks run in
/// the shared service, whatever its file says of where it came from, nor one whose number is another's by now.
#[test]
fn what_a_session_started_is_ended_only_while_its_process_is_its_own() {
    let w = world();
    let me = i64::from(std::process::id());
    let (now, folder) = (sturnus_base::now(), w.p("ws/demo"));
    let service = ["codex", "app-server", "--listen", "unix://"];
    let (hub, table) = hub_over(&w, vec![proc(me, "codex", &service)]);
    for (name, id, parent) in [
        ("top", "11111111-2222-7333-8444-0000000000d1", Value::Null),
        (
            "run",
            "11111111-2222-7333-8444-0000000000d2",
            json!({"name": "top", "pid": me}),
        ),
    ] {
        let meta = json!({"cwd": folder, "source": "cli"});
        let file = rollout(&w, id, now - 30.0, meta);
        put(
            w.dir.join(format!("mail/board/{name}.json")),
            &json!({"name": name, "kind": "codex", "session": id, "transcript": file, "cwd": folder, "pid": me,
                    "state": "working", "at": now - 10.0, "since": now - 30.0, "parent": parent}),
        );
    }
    hub.collect().unwrap();
    let id = "codex:11111111-2222-7333-8444-0000000000d2";
    let r = row(&hub, id);
    assert!(
        r.contains_key("parent_id") && !r.contains_key("sub"),
        "{r:?}"
    );
    let stop = || act(&hub, "stop", json!({"id": id}));
    let none =
        "它没有单独的进程可以结束：它在 Codex 共用的后台服务里跑。去启动它的那条会话里让它停";
    assert_eq!(stop(), (false, none.into()));
    // (that number is a shell's by now; or a Codex's begun since it last said something)
    for comm in ["zsh", "codex"] {
        table.another(me, comm);
        assert_eq!(stop(), (false, "它的进程已经结束了".into()), "{comm}");
    }
    // (its own: this deck only shows what it would do)
    table.0.lock().unwrap()[0].start = now - 60.0;
    assert_eq!(stop(), (false, "（试用）这里不会真的结束进程".into()));
}

// ---------- a workspace's pages, a project's and a session's (brief 74) ----------

/// The matters' part as far as the state asks it: the record of matters, over the test's own record.
struct Record(Arc<sturnus_matters::Matters>);

impl api::Matters for Record {
    fn matters_live(&self) -> Obj {
        unimplemented!()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        unimplemented!()
    }
    fn show_page(&self, _: &Obj, _: Option<&Obj>, _: Option<f64>) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        self.0.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        unimplemented!()
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn matters_tasks_anew(&self) {}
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

/// `git` run in FOLDER.
fn git(folder: &str, args: &[&str]) {
    let done = std::process::Command::new("git")
        .args(["-C", folder])
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{args:?}: {said}");
}

/// A title no page may write as it stands: the words of it are, the rest is no markup.
const HOSTILE: &str = "The till <img src=x onerror=alert(1)>";

/// The state of the deck over two workspaces, with their projects and sessions, as every page reads it. In `ws`: the
/// repository `shop` (a branch of it not merged; a session that asks the person something, stopped ones, one put
/// away), `blank`, which no session has worked on, the folder `minutes`, a project though it is no repository, with a
/// session in it, `demo`, a folder no session has worked in; one session on no project, and one in the folder `scratch`,
/// which by its name is none; in `other`: the repository `tools` with one session. And MANY projects more in `ws`, each
/// with a session, where that is asked for.
///
/// Answered: what the pages are told of it (tests/place_page.js says what each is).
fn joined_up(w: &World, many: usize) -> Value {
    let me = i64::from(std::process::id());
    let now = sturnus_base::now();
    let (ws, other) = (w.p("ws"), w.p("other"));
    let (shop, minutes, tools) = (
        format!("{ws}/shop"),
        format!("{ws}/minutes"),
        format!("{other}/tools"),
    );
    for d in [&minutes, &format!("{ws}/scratch")] {
        std::fs::create_dir_all(d).unwrap();
    }
    // (a branch may be called what would be markup in a page: git allows it)
    for (r, main) in [
        (&shop, "main"),
        (&format!("{ws}/blank"), "main"),
        (&tools, "main<b>1</b>"),
    ] {
        std::fs::create_dir_all(r).unwrap();
        git(r, &["init", "-q", "-b", main]);
        git(r, &["commit", "-q", "--allow-empty", "-m", "First"]);
    }
    let till = format!("{shop}/.claude/worktrees/till");
    std::fs::write(format!("{shop}/.git/info/exclude"), ".claude/\n").unwrap();
    git(&shop, &["worktree", "add", "-q", "-b", "till", &till]);
    git(&till, &["commit", "-q", "--allow-empty", "-m", "Round up"]);
    std::fs::write(format!("{till}/list.py"), "1\n").unwrap();
    // (one that is merged and has nobody in it; where the repository is on the web; who has its branch locked for a push)
    git(
        &shop,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "done",
            &format!("{shop}/.claude/worktrees/done"),
        ],
    );
    git(
        &shop,
        &["remote", "add", "origin", "git@git.example:team/shop.git"],
    );
    sturnus_mail::locks::lock("till", &shop, "main", "a new <b>1</b>", false).unwrap();
    put(
        w.dir.join("conf/config.json"),
        &json!({"workspaces": [ws, other]}),
    );
    // (the one that asks: this very process stands for it, as its agent's own list says)
    put(
        w.dir.join(format!("claude/{me}.json")),
        &json!({"pid": me, "sessionId": "C-1", "name": "till", "cwd": till, "status": "waiting", "waitingFor": "a choice", "kind": "interactive",
                "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 90.0) * 1000.0}),
    );
    let (terms, table, _) = terms(vec![]);
    let cfg = Arc::new(Config::load());
    let projects = Arc::new(sturnus_deck::projects::Projects::new(cfg.clone()));
    let hub = Arc::new(Hub::new(With {
        cfg,
        terms,
        book: Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap()),
        projects: projects.clone(),
        accounts: Arc::new(NoAccounts),
        amail: vec!["/usr/bin/false".into()],
    }));
    let m = whole_of(hub, table);
    let book = &m.hub.book;
    for (name, folder) in [("ws", &ws), ("other", &other)] {
        book.space_add(name, &[folder.as_str()], None, "", None)
            .unwrap();
    }
    let known = || -> Vec<String> { book.all().unwrap().iter().map(|k| py_s(&k["id"])).collect() };
    // (one that has stopped, in FOLDER, AGO seconds ago, and what was said and done in it)
    let stopped = |conv: &str, folder: &str, ago: f64, words: &str, step: &str| {
        let (file, at, before) = (w.p(&format!("home/{conv}.jsonl")), now - ago, known());
        let first = json!({"type": "user", "cwd": folder, "sessionId": conv, "timestamp": iso(at), "message": {"role": "user", "content": words}});
        std::fs::write(&file, first.to_string() + "\n").unwrap();
        book.learn(&[json!({"kind": "claude", "conv": conv, "path": file, "folder": folder, "began": at - 100.0, "at": at, "title": words, "name": ""})], None)
            .unwrap();
        let kid = known().into_iter().find(|k| !before.contains(k)).unwrap();
        let mut rows = vec![json!({"who": "user", "text": words, "at": at})];
        if !step.is_empty() {
            rows.push(json!({"who": "tool", "text": step, "at": at + 1.0}));
        }
        book.say(&kid, 1, &format!("/none/{kid}.jsonl"), 0, &rows, 0, false)
            .unwrap();
        kid
    };
    let day = 86_400.0;
    let ids = json!({
        "list": stopped("c-list", &shop, 0.5 * day, HOSTILE, ""),
        "round": stopped("c-round", &ws, 0.6 * day, "round it up", &format!("Edit({shop}/till.py)")),
        "away": stopped("c-away", &shop, 9.0 * day, "an old try", ""),
        "talk": stopped("c-talk", &minutes, 0.3 * day, "write up the talk", ""),
        "alone": stopped("c-alone", &ws, 0.7 * day, "a note to self", ""),
        "aside": stopped("c-aside", &format!("{ws}/scratch"), 0.8 * day, "a try at it", ""),
        "tools": stopped("c-tools", &tools, 0.2 * day, "the build", ""),
    });
    for n in 0..many {
        let r = format!("{ws}/part-{n:02}");
        std::fs::create_dir_all(&r).unwrap();
        git(&r, &["init", "-q", "-b", "main"]);
        git(&r, &["commit", "-q", "--allow-empty", "-m", "First"]);
        let ago = 0.1 * day + 600.0 * n as f64;
        stopped(&format!("c-{n}"), &r, ago, &format!("part {n}"), "");
    }
    let roots = Arc::new(sturnus_matters::Roots::new(Some(&w.p("home")), &[]));
    let record =
        Arc::new(sturnus_matters::Matters::new(book.clone(), Some(roots), None, None).unwrap());
    m.keep.matters.set(Some(
        Arc::new(Record(record.clone())) as Arc<dyn api::Matters>
    ));
    m.hub.collect().unwrap(); // (the one that runs is in the record from here on)
    record.index(false, None, true, true).unwrap();
    let mid = |r: &str| sturnus_matters::Matters::mid("repo", r);
    // (a project the person has named, with a name that would be markup)
    assert!(
        record
            .set(&mid(&tools), Some("Tools <b>1</b>"), None, None, None)
            .unwrap()
    );
    assert!(m.put_away(ids["away"].as_str().unwrap()).0);
    m.hub.collect().unwrap();
    // (a word of the person's in the discussion of one of them)
    let key = |r: &str| sturnus_mail::key_of("p", &format!("{r}/.git"));
    let said = act(
        &m.hub,
        "board_post",
        json!({"key": key(&tools), "text": "which compiler?"}),
    );
    assert!(said.0, "{}", said.1);
    m.hub.collect().unwrap();
    // (what git says of each repository of the page: read by the deck's own loop, a moment after)
    let unread = m.hub.state()["projects"].clone();
    projects.facts_loop(&m.hub.everyone(), None, &|_, _| {});
    let all: std::collections::HashSet<String> = (m.hub.state()["projects"].as_object().unwrap())
        .keys()
        .cloned()
        .collect();
    projects.facts_loop(&m.hub.everyone(), Some(&all), &|_, _| {});
    m.hub.collect().unwrap();
    // (what agents noted: for a repository, for a folder that is none, and for the repository the person has named)
    let task = |id: &str, scope: String, title: &str, decided: Value| {
        json!({"id": id, "scope": scope, "title": title, "status": "doing", "now": "", "next": "", "results": [], "sessions": [],
               "at": now - 1000.0, "made": now - day, "decisions": decided})
    };
    let tasks = [
        task(
            "t-1",
            key(&shop),
            "Till",
            json!([{"what": "keep the old flag <b>1</b>", "by": "agent", "at": now - 3600.0}, {"what": "ship on friday", "by": "user", "at": now - 3000.0}]),
        ),
        task(
            "t-2",
            sturnus_mail::key_of("d", &minutes),
            "Minutes of May",
            json!([]),
        ),
        task(
            "t-3",
            key(&tools),
            "Build",
            json!([{"what": "one lock file", "by": "agent", "at": now - 1800.0}]),
        ),
    ];
    let live = json!({});
    let told = || {
        let of = |r: &str| record.view(&mid(r), &live, &tasks, None, false).unwrap();
        json!({
            "state": *m.hub.state(), "desk": record.desk(&live, &tasks, None).unwrap(),
            "matter": {"shop": of(&shop), "tools": of(&tools), "minutes": of(&minutes)},
        })
    };
    let mut out = told();
    let state = &out["state"];
    let keys: Obj = (state["projects"].as_object().unwrap().iter())
        .map(|(key, p)| (py_s(&p["name"]), json!(key)))
        .collect();
    let mut ids = ids;
    let runs = (state["kept"].as_array().unwrap().iter()).find(|k| !k["live"].is_null());
    ids["till"] = runs.unwrap()["id"].clone();
    out["unread"] = unread;
    out["keys"] = Value::Object(keys);
    out["mids"] = json!({"shop": mid(&shop), "tools": mid(&tools), "minutes": mid(&minutes)});
    // (the page of the one put away, which is in no list; and the discussion of the tools)
    let away = ids["away"].as_str().unwrap();
    out["away"] = json!(m.keep.kept_page(away).unwrap());
    out["board"] = json!({"meta": {"name": "tools"}, "posts": sturnus_mail::posts(&key(&tools), 0.0, None, Some(400)).unwrap(), "topics": [], "members": []});
    out["ids"] = ids;
    // (the same once the person has made the tools one with the shop)
    let into = record.set(&mid(&tools), None, None, Some(&mid(&shop)), None);
    assert!(into.unwrap());
    m.hub.collect().unwrap();
    out["merged"] = told();
    out
}

/// The state says of each repository, and of each folder of a workspace, which project of the record it is, by which its
/// page is known; of one no session has worked on, and of one that by its name is no project, nothing. It is the same
/// project as the row of a session that works there has.
#[test]
fn the_state_says_which_project_of_the_record_a_folder_is() {
    let w = world();
    let _no_temp = NoTemp::new();
    let t = joined_up(&w, 0);
    let of = |name: &str| &t["state"]["projects"][py_s(&t["keys"][name])];
    let on = |name: &str| {
        let rows = t["state"]["kept"].as_array().unwrap();
        &rows.iter().find(|k| k["id"] == t["ids"][name]).unwrap()["matter"]
    };
    for (name, git, title, kept) in [
        ("shop", true, "shop", "list"),
        ("tools", true, "Tools <b>1</b>", "tools"),
        ("minutes", false, "minutes", "talk"),
    ] {
        let p = of(name);
        assert_eq!(p["matter"], t["mids"][name], "{name}");
        assert_eq!((&p["git"], &p["title"]), (&json!(git), &json!(title)));
        assert_eq!(
            (&on(kept)["id"], &on(kept)["title"]),
            (&p["matter"], &p["title"])
        );
    }
    for (name, git) in [("blank", true), ("demo", false), ("scratch", false)] {
        assert_eq!(
            (&of(name)["name"], &of(name)["git"]),
            (&json!(name), &json!(git))
        );
        assert!(of(name).get("matter").is_none(), "{}", of(name));
    }
    assert_eq!((on("alone"), on("aside")), (&Value::Null, &Value::Null));
    // (and by which other names it may have been known: a repository's folder before it was one, and the other way round)
    for (name, git) in [
        ("shop", true),
        ("blank", true),
        ("minutes", false),
        ("demo", false),
    ] {
        let p = of(name);
        let path = p["path"].as_str().unwrap();
        let was = if git {
            sturnus_mail::key_of("d", path)
        } else {
            named("p", &format!("{path}/.git"))
        };
        assert_eq!(p["was"], json!([was]), "{name}");
    }
}

/// The key of KIND of what is at the path P, by that path as it is written.
fn named(kind: &str, p: &str) -> String {
    let sum = <sha1::Sha1 as sha1::Digest>::digest(p.as_bytes());
    let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
    format!("{kind}-{}", &hex[..12])
}

/// From a workspace to its projects, to their sessions, back up and sideways, wide and on a phone, over what the deck
/// answers for one world (`place_page.js` says each scene): the line of where one is and its lists, by the mouse and by
/// the keyboard; the addresses a repository was known by; a folder that is no repository; many projects in one
/// workspace; several repositories made one project, and taken apart again. No title reaches a page as markup; nothing
/// the person has begun to write is lost, or gets to somebody else, by what goes on under it, by another width or by an
/// answer that is late or a refusal; and what is in sight stays where it is.
#[test]
fn the_pages_of_a_workspace_a_project_and_a_session_lead_to_each_other() {
    let Some(node) = page::node() else { return };
    let made = |many: usize| {
        let w = world();
        let _no_temp = NoTemp::new();
        joined_up(&w, many)
    };
    let (few, many) = (made(0), made(28));
    let both = [
        "space",
        "session",
        "project",
        "repo",
        "led",
        "gone",
        "words",
        "said",
        "sent",
        "discussed",
        "apart",
        "first",
        "written",
        "quoted",
        "handed",
        "begun",
        "filed",
        "reread",
        "known",
        "rooms",
        "unread",
        "again",
        "rows",
        "aligned",
        "noted",
        "decided",
        "begin",
        "across",
        "meant",
        "away",
        "still",
        "stays",
        "moved",
        "back",
        "named",
        "lasting",
        "picked",
        "onway",
        "heard",
        "entries",
        "channel",
        "stowed",
        "adding",
        "reopened",
        "material",
        "grown",
        "heldup",
        "renamed",
    ];
    let one = [
        ("keys", false, &few),
        ("carried", false, &few),
        ("founded", false, &few),
        ("split", false, &few),
        ("tasked", false, &few),
        ("composed", false, &few),
        ("many", false, &many),
        ("pick", false, &few),
        ("running", true, &few),
    ];
    let scenes: Vec<_> = both
        .iter()
        .flat_map(|x| [(*x, false, &few), (*x, true, &few)])
        .chain(one)
        .collect();
    // (a few at a time: each is a program of its own)
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..10 {
            s.spawn(|| {
                while let Some((scene, phone, t)) =
                    scenes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let mut input = (*t).clone();
                    input["scene"] = json!(scene);
                    input["phone"] = json!(phone);
                    assert_eq!(
                        page::run(&node, "place_page.js", input),
                        "ok",
                        "{scene}, on a phone: {phone}"
                    );
                }
            });
        }
    });
}
