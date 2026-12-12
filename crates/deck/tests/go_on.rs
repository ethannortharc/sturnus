//! Why a turn ended on an error, where a session's standing is shown, and the session going on after a usage limit
//! starts anew (`sturnus_deck::sessions::go_on`, docs/design/briefs/55-stop-reason.md): the rules alone (`judge`,
//! `line`), and through a hub's collect and its loop on a world of the test's own.
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are. No agent is started: the
//! agent's version is what a made-up conversation file says, its limits what a stand-in of the accounts says, the pane
//! a process runs in what a stand-in of the processes says (as a terminal's environment would), and the words are
//! typed into a stand-in that only writes them down and says what became of them (so the deck is no trial,
//! `STURNUS_DRY`, but where a test says so). Where several sessions need processes of their own that are alive, the
//! test starts `sleep`s and ends them by their PIDs. The loop is given the test's clock.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::api::{self, Obj, Sessions};
use sturnus_deck::config::Config;
use sturnus_deck::sessions::go_on::{self, By, Did, Plan, Seen, judge, line};
use sturnus_deck::sessions::{Hub, With};
use sturnus_store::Book;
use sturnus_terms::{Env, Procs, Ran, Terms, Typed};

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

// ---------- the rules ----------

const T: f64 = 1_765_400_000.0;

fn seen<'a>(limits: &'a [Value]) -> Seen<'a> {
    Seen {
        now: T,
        on: true,
        limits,
        known: None,
        version: None,
        person_at: 0.0,
        done: None,
        count: 0,
        pane_count: 0,
        all_count: 0,
    }
}

fn codex() -> Obj {
    obj(json!({"id": "codex:t1", "name": "codex-1", "kind": "codex", "state": "idle"}))
}

fn claude() -> Obj {
    obj(json!({"id": "claude:c1", "name": "claude-1", "kind": "claude", "state": "idle"}))
}

fn limit(more: Value) -> Obj {
    let mut s = obj(
        json!({"kind": "limit", "word": "rate_limit", "text": "API Error: Rate limit reached", "at": T - 600.0}),
    );
    s.extend(obj(more));
    s
}

fn window(pct: f64, resets: f64) -> Value {
    json!({"k": "5h", "mins": 300, "pct": pct, "resets": resets})
}

#[test]
fn who_has_a_session_go_on_and_when() {
    let used = [window(100.0, T + 900.0)];
    // (not a usage limit: said, and nobody goes on)
    let p = judge(
        &codex(),
        &obj(json!({"kind": "service", "at": T})),
        &seen(&used),
    );
    assert_eq!((p.by, p.due, p.not), (By::Nobody, None, ""));
    // (Codex: the deck, the margin after the used-up window starts anew)
    let p = judge(&codex(), &limit(json!({})), &seen(&used));
    assert_eq!(
        (p.by, p.resets, p.due, p.waits),
        (
            By::Deck,
            Some(T + 900.0),
            Some(T + 900.0 + go_on::MARGIN),
            true
        )
    );
    // (a window not used up is no reset; the error's own time stands then, and the later of the two otherwise)
    let p = judge(
        &codex(),
        &limit(json!({"details": "try again in 10 minutes"})),
        &seen(&[window(40.0, T + 99.0)]),
    );
    assert_eq!(p.resets, Some(T - 600.0 + 600.0));
    let p = judge(
        &codex(),
        &limit(json!({"text": "usage limit reached|1765409999"})),
        &seen(&used),
    );
    assert_eq!(p.resets, Some(1_765_409_999.0));
    // (nothing says when: the deck does not act; what was known at an earlier look stands)
    let p = judge(&codex(), &limit(json!({})), &seen(&[]));
    assert_eq!((p.by, p.due), (By::Deck, None));
    let w = Seen {
        known: Some(T - 30.0),
        ..seen(&[])
    };
    assert_eq!(
        judge(&codex(), &limit(json!({})), &w).due,
        Some(T - 30.0 + go_on::MARGIN)
    );
    // (Claude Code by its version: one that goes on by itself is left to it; an older one, the deck; one not known,
    // the deck after a grace)
    for (v, by, grace) in [
        (Some("2.1.234"), By::Agent, None),
        (Some("2.1.300"), By::Agent, None),
        (Some("2.1.233"), By::Deck, Some(0.0)),
        (None, By::Either, Some(go_on::GRACE)),
    ] {
        let w = Seen {
            version: v,
            ..seen(&used)
        };
        let p = judge(&claude(), &limit(json!({})), &w);
        assert_eq!(p.by, by, "{v:?}");
        assert_eq!(p.due, grace.map(|g| T + 900.0 + go_on::MARGIN + g), "{v:?}");
    }
    // (Claude Code's own word: it went on; its own wait ended while the computer slept, and the deck has it go on as
    // one that has no wait of its own: now, unless the limits still say used up; it will not)
    let new = Seen {
        version: Some("2.1.300"),
        ..seen(&[])
    };
    let p = judge(
        &claude(),
        &limit(json!({"agent": "fired", "agent_at": T - 5.0})),
        &new,
    );
    assert_eq!((p.by, p.due), (By::Agent, None));
    let p = judge(
        &claude(),
        &limit(json!({"agent": "stale", "agent_at": T - 5.0})),
        &new,
    );
    assert_eq!((p.by, p.due, p.waits), (By::Deck, Some(T - 5.0), true));
    let w = Seen {
        version: Some("2.1.300"),
        ..seen(&used)
    };
    let p = judge(
        &claude(),
        &limit(json!({"agent": "stale", "agent_at": T - 5.0})),
        &w,
    );
    assert_eq!(p.due, Some(T + 900.0 + go_on::MARGIN));
    let p = judge(
        &claude(),
        &limit(json!({"agent": "disabled", "agent_at": T - 5.0})),
        &new,
    );
    assert_eq!((p.by, p.not), (By::Nobody, "disabled"));
}

#[test]
fn the_deck_s_hand_keeps_within_its_bounds() {
    let used = [window(100.0, T + 900.0)];
    let not = |w: Seen, s: Obj| judge(&s, &limit(json!({})), &w).not;
    // (the person spoke to it since the stop)
    assert_eq!(
        not(
            Seen {
                person_at: T - 100.0,
                ..seen(&used)
            },
            codex()
        ),
        "person"
    );
    // (before it: no matter)
    assert_eq!(
        not(
            Seen {
                person_at: T - 700.0,
                ..seen(&used)
            },
            codex()
        ),
        ""
    );
    assert_eq!(
        not(
            Seen {
                count: go_on::MOST,
                ..seen(&used)
            },
            codex()
        ),
        "most"
    );
    assert_eq!(
        not(
            Seen {
                count: go_on::MOST - 1,
                ..seen(&used)
            },
            codex()
        ),
        ""
    );
    assert_eq!(
        not(
            Seen {
                on: false,
                ..seen(&used)
            },
            codex()
        ),
        "setting"
    );
    let mut ended = codex();
    ended.insert("state".into(), json!("ended"));
    assert_eq!(not(seen(&used), ended), "ended");
    // (the switch off holds the deck's hand only: a Claude Code that goes on by itself does so)
    let p = judge(
        &claude(),
        &limit(json!({})),
        &Seen {
            on: false,
            version: Some("2.1.300"),
            ..seen(&used)
        },
    );
    assert_eq!((p.by, p.not), (By::Agent, ""));
    // (what the record says it did: done, or the person's no)
    let did = |what: &str, why: &str| Did {
        session: "codex:t1".into(),
        kept: String::new(),
        stop: T - 600.0,
        at: T - 10.0,
        did: what.into(),
        why: why.into(),
        place: String::new(),
    };
    let typed = did("typed", "");
    let p = judge(
        &codex(),
        &limit(json!({})),
        &Seen {
            done: Some(&typed),
            ..seen(&used)
        },
    );
    assert_eq!((p.by, p.not, p.did.as_ref()), (By::Deck, "", Some(&typed)));
    let no = did("cancelled", "");
    let p = judge(
        &codex(),
        &limit(json!({})),
        &Seen {
            done: Some(&no),
            ..seen(&used)
        },
    );
    assert_eq!(p.not, "cancelled");
}

#[test]
fn each_stop_says_one_line_in_both_languages() {
    let plan = |by: By, not: &'static str, resets: Option<f64>| Plan {
        resets,
        by,
        due: resets.map(|r| r + 120.0),
        not,
        did: None,
        waits: not.is_empty() && by != By::Nobody,
        until: None,
    };
    let at = |h: i32, m: i32| sturnus_base::py::mktime(2026, 3, 4, h, m, 0).unwrap();
    let now = at(12, 0);
    let l = |stop: Value, p: Plan| line(&obj(stop), &p, "", now);
    let lim = json!({"kind": "limit"});
    assert_eq!(
        l(lim.clone(), plan(By::Nobody, "", Some(at(15, 45)))),
        (
            "额度用完，15:45 重置".into(),
            "usage limit reached, resets 15:45".into()
        )
    );
    assert_eq!(
        l(lim.clone(), plan(By::Agent, "", Some(at(15, 45)))),
        (
            "额度用完，15:45 重置后自己接着做（不想让它接着做：在它的终端里按 Esc）".into(),
            "usage limit reached; goes on by itself after the reset at 15:45 (to stop that: Esc in its terminal)"
                .into()
        )
    );
    assert_eq!(
        l(lim.clone(), plan(By::Deck, "", Some(at(15, 45)))),
        (
            "额度用完，15:45 重置后 Sturnus 让它接着做".into(),
            "usage limit reached; Sturnus has it go on after the reset at 15:45".into()
        )
    );
    assert_eq!(
        l(lim.clone(), plan(By::Nobody, "cancelled", Some(at(15, 45)))).0,
        "额度用完，15:45 重置；这次不接着做"
    );
    assert_eq!(
        l(lim.clone(), plan(By::Nobody, "disabled", None)).1,
        "usage limit reached; it will not go on by itself"
    );
    assert_eq!(
        l(lim.clone(), plan(By::Deck, "", None)).1,
        "usage limit reached; when it resets is not known yet"
    );
    // (another day: the day is said)
    let (zh, en) = l(
        lim.clone(),
        plan(By::Nobody, "", Some(at(12, 0) + 86400.0 * 2.0)),
    );
    assert_eq!(
        (zh.as_str(), en.as_str()),
        (
            "额度用完，3月6日 12:00 重置",
            "usage limit reached, resets Mar 6 12:00"
        )
    );
    // (held for now by the overview: said after it)
    assert_eq!(
        line(
            &obj(lim.clone()),
            &plan(By::Deck, "", Some(at(15, 45))),
            "held",
            now
        )
        .0,
        "额度用完，15:45 重置后 Sturnus 让它接着做；这个项目暂停着，先不接着做"
    );
    for (stop, zh, en) in [
        (
            json!({"kind": "service"}),
            "服务出错，这一轮没做完",
            "the service failed; this turn did not finish",
        ),
        (
            json!({"kind": "login", "word": "authentication_failed"}),
            "需要重新登录",
            "needs signing in again",
        ),
        (
            json!({"kind": "login", "word": "billing_error"}),
            "账号或账单有问题，这一轮没做完",
            "a problem with the account or its billing; this turn did not finish",
        ),
        (
            json!({"kind": "refused"}),
            "请求被拒，这一轮没做完",
            "the request was refused; this turn did not finish",
        ),
        (
            json!({"kind": "model"}),
            "模型用不了，这一轮没做完",
            "the model is not available; this turn did not finish",
        ),
        (
            json!({"kind": "cut"}),
            "回答太长被截断，这一轮没做完",
            "the answer was cut at its length; this turn did not finish",
        ),
        (
            json!({"kind": "something"}),
            "出错停下，这一轮没做完",
            "stopped on an error; this turn did not finish",
        ),
    ] {
        assert_eq!(l(stop, plan(By::Nobody, "", None)), (zh.into(), en.into()));
    }
}

// ---------- a hub in a world of the test's own ----------

static SERIAL: Mutex<()> = Mutex::new(());
static N: AtomicUsize = AtomicUsize::new(0);
static TMP: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    tempfile::Builder::new()
        .prefix("sturnus-go-on-")
        .tempdir()
        .expect("a temporary folder")
});

struct World {
    dir: PathBuf,
    _held: MutexGuard<'static, ()>,
}

fn world() -> World {
    let held = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::fs::canonicalize(TMP.path())
        .unwrap()
        .join(format!("w{}", N.fetch_add(1, Ordering::Relaxed)));
    for d in ["home", "mail", "cache", "conf", "claude", "state", "repo"] {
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
        for k in [
            "STURNUS_DRY",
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
    std::fs::write(dir.join("conf/config.json"), r#"{"pane_titles": false}"#).unwrap();
    World { dir, _held: held }
}

impl World {
    fn p(&self, x: &str) -> String {
        self.dir.join(x).to_string_lossy().into_owned()
    }

    fn put(&self, x: &str, v: &Value) {
        let f = self.dir.join(x);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, serde_json::to_string(v).unwrap()).unwrap();
    }
}

/// No process listed; the Zellij pane each process the test names runs in, as its environment would say it (every
/// other process is in none). So a session's pane is found now (`loc_live`) only where the test says so.
#[derive(Default)]
struct Panes(Mutex<HashMap<i64, (String, String)>>);

impl Panes {
    /// The process PID in the pane PANE of the Zellij session GROUP; None: in none.
    fn put(&self, pid: i64, at: Option<(&str, &str)>) {
        let mut p = self.0.lock().unwrap();
        match at {
            Some((group, pane)) => p.insert(pid, (group.into(), pane.into())),
            None => p.remove(&pid),
        };
    }
}

impl Procs for Panes {
    fn pids(&self) -> Vec<i64> {
        Vec::new()
    }
    fn proc(&self, _pid: i64) -> Option<(String, i64, f64)> {
        None
    }
    fn proc_args(&self, _pid: i64) -> Option<Vec<String>> {
        None
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.0
            .lock()
            .unwrap()
            .get(&pid)
            .map(|(group, pane)| {
                HashMap::from([
                    ("ZELLIJ_SESSION_NAME".to_string(), group.clone()),
                    ("ZELLIJ_PANE_ID".to_string(), pane.clone()),
                ])
            })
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
    fn ancestors(&self, _pid: Option<i64>) -> Vec<(i64, String)> {
        Vec::new()
    }
    fn mac(&self) -> bool {
        cfg!(target_os = "macos")
    }
}

/// The terminals, the processes' panes PANES, and a `run()` that starts nothing and says every program failed.
fn terms(panes: Arc<Panes>) -> Arc<Terms> {
    let run = |_argv: &[String], _timeout: u64, _env: Option<&Env>| Ran::new(1, "", "");
    let cache = sturnus_base::paths::cache();
    Arc::new(
        sturnus_terms::setup(
            Arc::new(|| json!({})),
            &cache,
            cache.join("none.wasm"),
            "0.0.0",
        )
        .with_procs(panes)
        .with_run(Arc::new(run)),
    )
}

/// No workspace, no project.
struct NoProjects;

impl api::Projects for NoProjects {
    fn known(&self) -> Obj {
        Obj::new()
    }
    fn known_of(&self, _key: &str) -> Option<Obj> {
        None
    }
    fn ws_channel(&self, _wkey: &str) -> Option<Obj> {
        None
    }
    fn r#where(&self, _p: &str) -> Obj {
        Obj::new()
    }
    fn attribute(&self, _s: &mut Obj) -> bool {
        false
    }
    fn workspace_paths(&self) -> Vec<String> {
        Vec::new()
    }
    fn holds_projects(&self, _p: &str) -> bool {
        false
    }
    fn places_clear(&self) {}
    fn settle(&self, _s: &mut Obj, _ws: &str, _how: &str) {}
    fn wpath(&self, _wkey: &str) -> Option<String> {
        None
    }
    fn facts_of(&self, _key: &str) -> Value {
        Value::Null
    }
    fn configured(&self) -> Vec<String> {
        Vec::new()
    }
    fn ever_has(&self, _ws: &str) -> bool {
        false
    }
    fn projects_in(&self, _ws: &str) -> Vec<Obj> {
        Vec::new()
    }
    fn set_manual(&self, _sid: &str, _value: &str) {}
}

/// The accounts as the test says them: {key: {limits: […]}}.
#[derive(Default)]
struct Limits(Mutex<Obj>);

impl Limits {
    fn set(&self, acct: &str, windows: Vec<Value>) {
        self.0
            .lock()
            .unwrap()
            .insert(acct.into(), json!({"kind": acct, "limits": windows}));
    }
}

impl api::Accounts for Limits {
    fn accounts_view(&self, _now: f64) -> Obj {
        self.0.lock().unwrap().clone()
    }
    fn agents_view(&self) -> Vec<Obj> {
        Vec::new()
    }
    fn meta_of(&self, _k: &Obj, _l: Option<&Obj>, _now: f64) -> Value {
        Value::Null
    }
    fn acct_confs_put(&self, _acct: &str, _conf: &str) {}
}

/// What the stand-in that types does while it types (a test's look at the deck meanwhile).
type During = Box<dyn Fn() + Send + Sync>;

/// The sessions that last: what is typed into a pane is written down, never done; what became of it is what the test
/// says (`gives`: the words stood alone and Enter went, unless it says otherwise).
#[derive(Default)]
struct Typer {
    typed: Mutex<Vec<(String, String, bool)>>,
    fails: std::sync::atomic::AtomicBool,
    gives: Mutex<Option<Typed>>,
    during: Mutex<Option<During>>,
}

impl api::Kept for Typer {
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        Ok((Vec::new(), Vec::new()))
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        Vec::new()
    }
    fn kept_refresh(&self) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn kept_words(&self, _args: &[String]) -> String {
        unimplemented!()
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
    fn type_in(&self, s: Option<&Obj>, text: &str, enter: bool) -> (bool, String) {
        let name = s
            .and_then(|s| s.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.typed.lock().unwrap().push((name, text.into(), enter));
        if let Some(f) = self.during.lock().unwrap().as_ref() {
            f();
        }
        if self.fails.load(Ordering::SeqCst) {
            (false, "Could not write to its pane (group work)".into())
        } else {
            (true, String::new())
        }
    }
    fn type_seen(&self, s: &Obj, text: &str) -> Typed {
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.typed.lock().unwrap().push((name, text.into(), true));
        if let Some(f) = self.during.lock().unwrap().as_ref() {
            f();
        }
        if self.fails.load(Ordering::SeqCst) {
            Typed::Failed
        } else {
            self.gives.lock().unwrap().unwrap_or(Typed::Sent)
        }
    }
    fn kept_page(&self, _kid: &str) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn kept(&self) -> Arc<Obj> {
        Arc::new(Obj::new())
    }
    fn kept_of(&self, _kid: &str) -> Option<Obj> {
        None
    }
}

/// The overview's switches, as the test says them.
#[derive(Default)]
struct Switches(Mutex<Option<&'static str>>);

impl api::Packs for Switches {
    fn hand_in(&self, _r: &Obj) -> anyhow::Result<String> {
        unimplemented!()
    }
    fn spend_why(&self, _mid: &str) -> anyhow::Result<Option<&'static str>> {
        Ok(*self.0.lock().unwrap())
    }
}

struct Made {
    hub: Arc<Hub>,
    limits: Arc<Limits>,
    typer: Arc<Typer>,
    switches: Arc<Switches>,
    book: Arc<Book>,
    panes: Arc<Panes>,
}

/// A deck on the world W; this process (the test's Claude Code session's, `claude_session`) in the pane its hooks
/// recorded, Zellij `work` pane 3.
fn made(w: &World) -> Made {
    let limits = Arc::new(Limits::default());
    let book = Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap());
    let panes = Arc::new(Panes::default());
    panes.put(i64::from(std::process::id()), Some(("work", "3")));
    let hub = Arc::new(Hub::new(With {
        cfg: Arc::new(Config::load()),
        terms: terms(panes.clone()),
        book: book.clone(),
        projects: Arc::new(NoProjects),
        accounts: limits.clone(),
        amail: vec!["/usr/bin/false".into()],
    }));
    let typer = Arc::new(Typer::default());
    hub.kept.set(Some(typer.clone() as Arc<dyn api::Kept>));
    let switches = Arc::new(Switches::default());
    hub.packs.set(Some(switches.clone() as Arc<dyn api::Packs>));
    Made {
        hub,
        limits,
        typer,
        switches,
        book,
        panes,
    }
}

/// Processes of the test's own, alive while it runs, that stand for sessions' processes; ended by their PIDs.
struct Sleepers(Vec<std::process::Child>);

impl Sleepers {
    fn new(n: usize) -> Sleepers {
        Sleepers(
            (0..n)
                .map(|_| {
                    std::process::Command::new("/bin/sleep")
                        .arg("600")
                        .spawn()
                        .unwrap()
                })
                .collect(),
        )
    }

    fn pid(&self, i: usize) -> i64 {
        i64::from(self.0[i].id())
    }
}

impl Drop for Sleepers {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

const SID: &str = "c0ffee00-0000-4000-8000-000000000001";
const NAME: &str = "claude-1";

/// A Claude Code session as its own registry lists it (this very process stands for it: it is alive) and as its
/// hooks left it on the board (in a Zellij pane), its conversation's last answer made by version VERSION; its board
/// entry with MORE laid over it.
fn claude_session(w: &World, status: &str, version: &str, more: Value) {
    let now = sturnus_base::now();
    let me = i64::from(std::process::id());
    let conv = w.p("home/conv.jsonl");
    std::fs::write(
        &conv,
        json!({"type": "assistant", "version": version, "timestamp": "2026-01-01T00:00:00.000Z",
               "message": {"role": "assistant", "model": "made-up", "content": [{"type": "text", "text": "working on it"}]}})
        .to_string()
            + "\n",
    )
    .unwrap();
    w.put(
        &format!("claude/{me}.json"),
        &json!({"pid": me, "sessionId": SID, "name": NAME, "cwd": w.p("repo"), "status": status, "kind": "interactive",
                "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 60.0) * 1000.0}),
    );
    let mut e = obj(
        json!({"name": NAME, "kind": "claude", "session": SID, "state": "idle", "since": now - 600.0, "at": now - 600.0,
               "cwd": w.p("repo"), "pid": me, "transcript": conv, "zellij": {"session": "work", "pane": "3"}, "person_at": now - 3600.0}),
    );
    e.extend(obj(more));
    w.put(&format!("mail/board/{NAME}.json"), &Value::Object(e));
}

fn row(m: &Made) -> Obj {
    m.hub
        .all()
        .iter()
        .find(|s| s["name"] == NAME)
        .cloned()
        .expect("its row")
}

fn stop_of(m: &Made) -> Obj {
    row(m)["stop"].as_object().cloned().unwrap_or_default()
}

fn typed(m: &Made) -> Vec<(String, String, bool)> {
    m.typer.typed.lock().unwrap().clone()
}

fn record(m: &Made) -> Vec<(String, String)> {
    m.book
        .read(|c| {
            let mut st = c.prepare("SELECT did, why FROM go_on ORDER BY id")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap_or_default()
}

fn said_rows(m: &Made) -> Vec<(String, String)> {
    m.book
        .read(|c| {
            let mut st = c.prepare("SELECT kind, head FROM deck_said ORDER BY id")?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap_or_default()
}

fn limit_stop(at: f64) -> Value {
    json!({"kind": "limit", "word": "rate_limit", "text": "API Error: Rate limit reached", "details": "429 Too Many Requests", "at": at})
}

#[test]
fn what_the_deck_shows_of_a_turn_ended_on_an_api_error_with_no_stop_failure_hook() {
    // (today's way, found by this test: Claude Code runs no Stop at an API error, so the board still says the turn
    // goes on. Its own registry is taken over the board for a session it lists: what that says is shown. Busy there,
    // the deck shows it at work, and nothing else corrects it; idle there, at rest, with nothing said of why)
    let w = world();
    let m = made(&w);
    for (status, shown) in [("busy", "working"), ("idle", "idle")] {
        claude_session(&w, status, "2.1.300", json!({"state": "working"}));
        m.hub.collect().unwrap();
        let r = row(&m);
        assert_eq!(r["state"], shown, "{status}");
        assert!(r.get("stop").is_none(), "{status}");
    }
}

#[test]
fn a_stop_is_shown_on_its_row_until_the_next_turn() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(
        &w,
        "idle",
        "2.1.300",
        json!({"stop": limit_stop(now - 60.0)}),
    );
    m.limits.set("claude", vec![window(100.0, now + 3600.0)]);
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(
        (
            s["kind"].as_str(),
            s["by"].as_str(),
            s["waits"].as_bool(),
            s["cancel"].as_bool()
        ),
        (Some("limit"), Some("agent"), Some(true), Some(false))
    );
    assert_eq!(s["resets"].as_f64(), Some(now + 3600.0));
    let zh = s["line"]["zh"].as_str().unwrap().to_string();
    assert!(
        zh.starts_with("额度用完，")
            && zh.ends_with("重置后自己接着做（不想让它接着做：在它的终端里按 Esc）"),
        "{zh}"
    );
    // (it is no "needs you": the standing is the agent's own)
    assert_eq!(row(&m)["state"], "idle");
    assert_eq!(sturnus_deck::util::standing(&row(&m)).0, "idle");
    // (in the state the page reads, and in the phone's view, in the asker's language)
    let state = m.hub.state();
    assert!(
        state["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["stop"]["kind"] == "limit")
    );
    assert_eq!(state["go_on"], json!({"on": true, "words": "continue"}));
    // (the next turn takes it away: the hook's own doing)
    let mut p = obj(
        json!({"session_id": SID, "hook_event_name": "UserPromptSubmit", "prompt": "go on now"}),
    );
    p.insert("cwd".into(), json!(w.p("repo")));
    sturnus_mail::on_event("claude", sturnus_mail::event_of("UserPromptSubmit"), &p).unwrap();
    m.hub.collect().unwrap();
    assert!(row(&m).get("stop").is_none());
}

#[test]
fn the_deck_has_an_older_claude_code_go_on_once_after_the_reset_and_the_margin() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.limits.set("claude", vec![window(100.0, now + 300.0)]);
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(
        (s["by"].as_str(), s["cancel"].as_bool(), s["due"].as_f64()),
        (Some("deck"), Some(true), Some(now + 300.0 + go_on::MARGIN))
    );
    // (before the reset and the margin: nothing)
    m.hub.go_on_pass_at(now).unwrap();
    m.hub
        .go_on_pass_at(now + 300.0 + go_on::MARGIN - 5.0)
        .unwrap();
    assert!(typed(&m).is_empty());
    // (the limits said again, the window still used up and starting anew later: it waits again)
    m.limits.set("claude", vec![window(100.0, now + 2000.0)]);
    m.hub
        .go_on_pass_at(now + 300.0 + go_on::MARGIN + 20.0)
        .unwrap();
    assert!(typed(&m).is_empty());
    // (it has started anew: the window is left out of the limits now, and what was known of it stands)
    m.limits.set("claude", vec![]);
    let t = now + 2000.0 + go_on::MARGIN + 1.0;
    m.hub.go_on_pass_at(t).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
    // (once: the record says it did)
    m.hub.go_on_pass_at(t + 60.0).unwrap();
    assert_eq!(typed(&m).len(), 1);
    assert_eq!(
        record(&m),
        vec![
            ("typing".to_string(), String::new()),
            ("typed".to_string(), String::new())
        ]
    );
    // (the deck's own words, and not the person's: the hook that hears them does not take them for the person)
    assert_eq!(
        said_rows(&m),
        vec![("go-on".to_string(), "continue".to_string())]
    );
    let before = sturnus_mail::guard::person_at(NAME);
    let mut p = obj(
        json!({"session_id": SID, "hook_event_name": "UserPromptSubmit", "prompt": "continue"}),
    );
    p.insert("cwd".into(), json!(w.p("repo")));
    sturnus_mail::on_event("claude", sturnus_mail::event_of("UserPromptSubmit"), &p).unwrap();
    assert_eq!(sturnus_mail::guard::person_at(NAME), before);
    m.hub.collect().unwrap();
    assert!(row(&m).get("stop").is_none());
    // (and the row said so meanwhile)
    let line = go_on::line(
        &obj(limit_stop(now - 600.0)),
        &Plan {
            resets: Some(now),
            by: By::Deck,
            due: None,
            not: "",
            did: Some(Did {
                session: "x".into(),
                kept: String::new(),
                stop: 0.0,
                at: now,
                did: "typed".into(),
                why: String::new(),
                place: String::new(),
            }),
            waits: false,
            until: None,
        },
        "",
        now,
    );
    assert!(line.1.starts_with("Sturnus had it go on after the reset"));
}

#[test]
fn the_settings_words_are_typed_and_a_failure_is_said_once() {
    let w = world();
    std::fs::write(
        w.dir.join("conf/config.json"),
        r#"{"pane_titles": false, "go_on_words": "please go on"}"#,
    )
    .unwrap();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    m.hub.collect().unwrap();
    m.typer.fails.store(true, Ordering::SeqCst);
    m.hub
        .go_on_pass_at(now + 10.0 + go_on::MARGIN + 1.0)
        .unwrap();
    m.hub
        .go_on_pass_at(now + 10.0 + go_on::MARGIN + 30.0)
        .unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "please go on".to_string(), true)]
    );
    assert_eq!(
        record(&m),
        vec![
            ("typing".to_string(), String::new()),
            ("no".to_string(), "failed".to_string())
        ]
    );
    assert!(said_rows(&m).is_empty());
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["not"], "failed");
}

#[test]
fn a_claude_code_that_goes_on_by_itself_is_left_to_it() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(
        &w,
        "idle",
        "2.1.300",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    m.hub.collect().unwrap();
    m.hub
        .go_on_pass_at(now + 10.0 + go_on::AGENT_AFTER - 30.0)
        .unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    // (it ended its wait without going on: nothing, and the row says it will not)
    let mut stop = limit_stop(now - 600.0);
    stop["agent"] = json!("disabled");
    stop["agent_at"] = json!(now);
    claude_session(&w, "idle", "2.1.300", json!({"stop": stop}));
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["not"], "disabled");
    assert!(
        stop_of(&m)["line"]["en"]
            .as_str()
            .unwrap()
            .ends_with("it will not go on by itself")
    );
    m.hub.go_on_pass_at(now + 7200.0).unwrap();
    assert!(typed(&m).is_empty());
    assert_eq!(record(&m), vec![("no".to_string(), "disabled".to_string())]);
    // (the limit started anew while the computer slept and it waits for the person: the deck has it go on with its
    // words, as one that has no wait of its own; no Enter alone)
    let mut stop = limit_stop(now - 500.0);
    stop["agent"] = json!("stale");
    stop["agent_at"] = json!(now);
    claude_session(&w, "idle", "2.1.300", json!({"stop": stop}));
    m.limits.set("claude", vec![]);
    m.hub.collect().unwrap();
    assert_eq!(
        (stop_of(&m)["by"].as_str(), stop_of(&m)["cancel"].as_bool()),
        (Some("deck"), Some(true))
    );
    assert!(stop_of(&m).get("enter").is_none());
    m.hub.go_on_pass_at(now + 8000.0).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
    assert_eq!(record(&m).last().unwrap().0, "typed");
    // (it went on by itself: the deck does nothing)
    let mut stop = limit_stop(now - 400.0);
    stop["agent"] = json!("fired");
    claude_session(&w, "idle", "2.1.300", json!({"stop": stop}));
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["by"], "agent");
    m.hub.go_on_pass_at(now + 9000.0).unwrap();
    assert_eq!(typed(&m).len(), 1);
}

#[test]
fn one_whose_version_is_not_known_is_given_a_grace_first() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(&w, "idle", "", json!({"stop": limit_stop(now - 600.0)}));
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["by"], "either");
    m.hub
        .go_on_pass_at(now + 10.0 + go_on::MARGIN + 1.0)
        .unwrap();
    assert!(typed(&m).is_empty());
    m.hub
        .go_on_pass_at(now + 10.0 + go_on::MARGIN + go_on::GRACE + 1.0)
        .unwrap();
    assert_eq!(typed(&m).len(), 1);
}

#[test]
fn none_after_the_person_spoke_at_a_prompt_for_an_ended_one_or_past_three_a_day() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let due = now + 10.0 + go_on::MARGIN + 1.0;
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    // (the person spoke to it since: by mail, which starts no turn)
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    sturnus_mail::guard::person_spoke(NAME, now - 30.0);
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(due).unwrap();
    assert!(typed(&m).is_empty());
    assert_eq!(record(&m), vec![("no".to_string(), "person".to_string())]);
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["not"], "person");
    drop(m);
    drop(w);

    // (at a prompt: it waits, and goes on once that is answered)
    let w = world();
    let m = made(&w);
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    claude_session(
        &w,
        "waiting",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0), "state": "waiting"}),
    );
    m.hub.collect().unwrap();
    assert_eq!(row(&m)["state"], "waiting");
    m.hub.go_on_pass_at(due).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["held"], "prompt");
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(due + 20.0).unwrap();
    assert_eq!(typed(&m).len(), 1);
    drop(m);
    drop(w);

    // (one that has ended: Claude Code's own list has it no more)
    let w = world();
    let m = made(&w);
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0), "state": "ended"}),
    );
    std::fs::remove_file(w.dir.join(format!("claude/{}.json", std::process::id()))).unwrap();
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(due).unwrap();
    assert!(typed(&m).is_empty());
    assert_eq!(record(&m), vec![("no".to_string(), "ended".to_string())]);
    drop(m);
    drop(w);

    // (three in a day: not a fourth)
    let w = world();
    let m = made(&w);
    m.limits.set("claude", vec![]);
    let mut t = now;
    for i in 0..4 {
        let at = t - 600.0 + f64::from(i);
        let mut stop = limit_stop(at);
        stop["text"] = json!("usage limit reached|0");
        stop["details"] = json!("try again in 1 minute");
        claude_session(&w, "idle", "2.1.100", json!({"stop": stop}));
        m.hub.collect().unwrap();
        t += 600.0;
        m.hub.go_on_pass_at(t).unwrap();
    }
    assert_eq!(typed(&m).len(), go_on::MOST);
    assert_eq!(
        record(&m).last().unwrap(),
        &("no".to_string(), "most".to_string())
    );
}

#[test]
fn none_while_switched_off_or_held_nor_after_the_row_s_no() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let due = now + 10.0 + go_on::MARGIN + 1.0;
    m.limits.set("claude", vec![window(100.0, now + 10.0)]);
    claude_session(
        &w,
        "idle",
        "2.1.100",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.hub.collect().unwrap();
    // (the overview's master switch off, then the project held: it waits; a day's count used up does not hold it)
    for (i, (why, held)) in [(Some("off"), "off"), (Some("held"), "held")]
        .into_iter()
        .enumerate()
    {
        *m.switches.0.lock().unwrap() = why;
        m.hub.go_on_pass_at(due + 11.0 * i as f64).unwrap();
        m.hub.collect().unwrap();
        assert!(typed(&m).is_empty(), "{why:?}");
        assert_eq!(stop_of(&m)["held"], held);
    }
    // (the settings switch it off: it waits, and says so)
    *m.switches.0.lock().unwrap() = Some("spent");
    let (ok, _) = m.hub.act("go_on", &obj(json!({"on": false}))).unwrap();
    assert!(ok);
    m.hub.collect().unwrap();
    assert_eq!(
        (
            stop_of(&m)["not"].as_str(),
            m.hub.state()["go_on"]["on"].as_bool()
        ),
        (Some("setting"), Some(false))
    );
    m.hub.go_on_pass_at(due + 30.0).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    // (on again; the person says no on its row: never for this stop)
    m.hub.act("go_on", &obj(json!({"on": true}))).unwrap();
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["cancel"], true);
    let at = stop_of(&m)["at"].clone();
    let (ok, _) = m
        .hub
        .act("go_on", &obj(json!({"id": row(&m)["id"], "stop": at})))
        .unwrap();
    assert!(ok);
    m.hub.go_on_pass_at(due + 50.0).unwrap();
    assert!(typed(&m).is_empty());
    assert_eq!(record(&m), vec![("cancelled".to_string(), String::new())]);
    m.hub.collect().unwrap();
    assert_eq!(
        (stop_of(&m)["not"].as_str(), stop_of(&m)["cancel"].as_bool()),
        (Some("cancelled"), Some(false))
    );
    // (a no for a stop that is over is said to be so)
    let (ok, _) = m
        .hub
        .act("go_on", &obj(json!({"id": row(&m)["id"], "stop": 1.0})))
        .unwrap();
    assert!(!ok);
    // (words of one line only, with no control character)
    for (words, ok) in [
        ("go on, please", true),
        ("two\nlines", false),
        ("", false),
        ("a\ttab", false),
        ("\u{1b}[A", false),
        ("bell\u{7}", false),
    ] {
        let (got, _) = m.hub.act("go_on", &obj(json!({"words": words}))).unwrap();
        assert_eq!(got, ok, "{words}");
    }
    m.hub.collect().unwrap();
    assert_eq!(m.hub.state()["go_on"]["words"], "go on, please");
}

#[test]
fn a_codex_turn_ended_on_an_error_is_read_from_its_file() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let thread = w.p("home/rollout-T-9.jsonl");
    let stamp = |t: f64| {
        // (UTC, as a conversation file writes it: the day from the days since 1970, by the civil calendar)
        let secs = t.floor() as i64;
        let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
            rest / 3600,
            rest % 3600 / 60,
            rest % 60
        )
    };
    let lines = [
        json!({"type": "session_meta", "timestamp": stamp(now - 900.0), "payload": {"id": "T-9", "cwd": w.p("repo"), "originator": "codex_exec"}}),
        json!({"type": "event_msg", "timestamp": stamp(now - 800.0), "payload": {"type": "user_message", "message": "fix it"}}),
        json!({"type": "event_msg", "timestamp": stamp(now - 700.0), "payload": {"type": "error", "message": "You've hit your usage limit. Try again in 2 hours.",
               "codex_error_info": "usage_limit_exceeded"}}),
    ];
    std::fs::write(
        &thread,
        lines.iter().map(|l| format!("{l}\n")).collect::<String>(),
    )
    .unwrap();
    // (its hook never said the turn was over: the board still says it works)
    w.put(
        "mail/board/codex-9.json",
        &json!({"name": "codex-9", "kind": "codex", "session": "T-9", "state": "working", "since": now - 800.0, "at": now - 800.0,
                "cwd": w.p("repo"), "pid": 4242, "transcript": thread}),
    );
    m.limits.set("codex", vec![]);
    m.hub.collect().unwrap();
    let r = m
        .hub
        .all()
        .iter()
        .find(|s| s["name"] == "codex-9")
        .cloned()
        .unwrap();
    assert_eq!(r["state"], "idle");
    let stop = &r["stop"];
    assert_eq!(
        (
            stop["kind"].as_str(),
            stop["word"].as_str(),
            stop["by"].as_str()
        ),
        (Some("limit"), Some("usage_limit_exceeded"), Some("deck"))
    );
    let at = stop["at"].as_f64().unwrap();
    assert!((at - (now - 700.0)).abs() < 1.5);
    assert!((stop["resets"].as_f64().unwrap() - (at + 7200.0)).abs() < 0.01);
    assert!(r["replied"].as_f64().unwrap() >= at);
    // (in no pane: its time come, it waits and says why)
    m.hub
        .go_on_pass_at(at + 7200.0 + go_on::MARGIN + 1.0)
        .unwrap();
    m.hub.collect().unwrap();
    let r = m
        .hub
        .all()
        .iter()
        .find(|s| s["name"] == "codex-9")
        .cloned()
        .unwrap();
    assert_eq!(r["stop"]["held"], "pane");
    assert!(typed(&m).is_empty());
    // (the person spoke again: its file says a new turn, and the stop is gone)
    std::fs::write(
        &thread,
        lines.iter().map(|l| format!("{l}\n")).collect::<String>()
            + &format!(
                "{}\n",
                json!({"type": "event_msg", "timestamp": stamp(now), "payload": {"type": "user_message", "message": "go on"}})
            ),
    )
    .unwrap();
    m.hub.collect().unwrap();
    let r = m
        .hub
        .all()
        .iter()
        .find(|s| s["name"] == "codex-9")
        .cloned()
        .unwrap();
    assert!(r.get("stop").is_none());
}

/// What the page's notices say now (a collect first), in both languages.
fn notices(m: &Made) -> Vec<String> {
    m.hub.collect().unwrap();
    m.hub.state()["events"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| e["text"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// A stop of the test's Claude Code session whose time to go on has come: an older Claude Code (the deck's to have
/// it go on), the time the error said an hour ago.
fn due_stop(w: &World, status: &str, more: Value) {
    let now = sturnus_base::now();
    let past = (now - 3000.0) as i64;
    let mut e = obj(
        json!({"stop": {"kind": "limit", "text": format!("usage limit reached|{past}"), "at": now - 100.0}}),
    );
    e.extend(obj(more));
    claude_session(w, status, "2.1.100", Value::Object(e));
}

#[test]
fn nothing_is_typed_that_the_record_does_not_hold_first() {
    // (the record cannot be written: a trigger stands in for a full disk or a database busy past its wait)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.book
        .tx(|c| {
            c.execute_batch(go_on::SCHEMA)?;
            c.execute_batch(
                "CREATE TRIGGER no_go_on BEFORE INSERT ON go_on BEGIN SELECT RAISE(FAIL, 'disk full'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    m.hub.collect().unwrap();
    for i in 0..6 {
        m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
    }
    assert!(typed(&m).is_empty());
    let said: Vec<String> = notices(&m)
        .into_iter()
        .filter(|t| t.contains("记录写不进去") || t.contains("record could not be written"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    // (written again: the words go in, once)
    m.book
        .tx(|c| Ok(c.execute_batch("DROP TRIGGER no_go_on;")?))
        .unwrap();
    m.hub.go_on_pass_at(now + 100.0).unwrap();
    m.hub.go_on_pass_at(now + 120.0).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
}

#[test]
fn every_wait_ends() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let at = now - 600.0;
    // (one that goes on by itself: waited for until the reset and a quarter of an hour; then it did not)
    claude_session(&w, "idle", "2.1.300", json!({"stop": limit_stop(at)}));
    m.limits.set("claude", vec![window(100.0, now + 600.0)]);
    m.hub.collect().unwrap();
    assert_eq!(
        (stop_of(&m)["by"].as_str(), stop_of(&m)["waits"].as_bool()),
        (Some("agent"), Some(true))
    );
    m.limits.set("claude", vec![]);
    m.hub
        .go_on_pass_at(now + 600.0 + go_on::AGENT_AFTER - 30.0)
        .unwrap();
    assert!(record(&m).is_empty());
    m.hub
        .go_on_pass_at(now + 600.0 + go_on::AGENT_AFTER + 30.0)
        .unwrap();
    assert_eq!(record(&m), vec![("no".to_string(), "itself".to_string())]);
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(
        (s["waits"].as_bool(), s["cancel"].as_bool()),
        (Some(false), Some(false))
    );
    assert!(
        s["line"]["en"]
            .as_str()
            .unwrap()
            .ends_with("it did not go on by itself after the reset")
    );
    assert!(typed(&m).is_empty());
    drop(m);
    drop(w);
    // (no time to start anew known, by itself or by the deck's hand; a time said that cannot be one is none known:
    // six hours after the stop, no longer; at work then, not yet)
    for (version, text, not) in [
        ("2.1.300", "API Error: Rate limit reached", "itself"),
        ("2.1.100", "API Error: Rate limit reached", "no_reset"),
        ("2.1.100", "usage limit reached|9999999999", "no_reset"),
    ] {
        let w = world();
        let m = made(&w);
        let mut stop = limit_stop(at);
        stop["text"] = json!(text);
        claude_session(&w, "busy", version, json!({"stop": stop}));
        m.hub.collect().unwrap();
        assert_eq!(stop_of(&m)["waits"], true, "{version} {text}");
        assert!(stop_of(&m)["resets"].is_null());
        m.hub.go_on_pass_at(at + go_on::NO_RESET + 30.0).unwrap();
        assert!(record(&m).is_empty(), "at work: {version} {text}");
        claude_session(&w, "idle", version, json!({"stop": stop}));
        m.hub.collect().unwrap();
        m.hub.go_on_pass_at(at + go_on::NO_RESET + 60.0).unwrap();
        assert_eq!(
            record(&m),
            vec![("no".to_string(), not.to_string())],
            "{version} {text}"
        );
        m.hub.collect().unwrap();
        assert_eq!(stop_of(&m)["waits"], false);
        assert!(typed(&m).is_empty());
    }
}

#[test]
fn a_stop_or_notice_another_process_wrote_has_nothing_typed() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    // (Claude Code's notice that its wait ended asleep, sent through the hook by a process the session did not start
    // (this one: its own list names this process, and a hook is under it only when started by it): nothing kept)
    claude_session(&w, "idle", "2.1.300", json!({}));
    let before = std::fs::read_to_string(w.dir.join(format!("mail/board/{NAME}.json"))).unwrap();
    let mut p = obj(json!({"session_id": SID, "hook_event_name": "Notification",
                            "notification_type": "quota_auto_resume_stale", "message": "x", "cwd": w.p("repo")}));
    sturnus_mail::on_event("claude", sturnus_mail::event_of("Notification"), &p).unwrap();
    p.insert("hook_event_name".into(), json!("StopFailure"));
    p.insert("error".into(), json!("rate_limit"));
    sturnus_mail::on_event("claude", sturnus_mail::event_of("StopFailure"), &p).unwrap();
    assert_eq!(
        std::fs::read_to_string(w.dir.join(format!("mail/board/{NAME}.json"))).unwrap(),
        before
    );
    m.hub.collect().unwrap();
    assert!(row(&m).get("stop").is_none());
    m.hub.go_on_pass_at(now + 1.0).unwrap();
    assert!(typed(&m).is_empty());
    // (a stop written into a Codex thread's entry: none; only its own file says one)
    w.put(
        "mail/board/codex-9.json",
        &json!({"name": "codex-9", "kind": "codex", "session": "T-9", "state": "idle", "since": now - 800.0,
                "at": now - 800.0, "cwd": w.p("repo"), "pid": 4242, "zellij": {"session": "work", "pane": "7"},
                "stop": {"kind": "limit", "text": "usage limit reached|1", "at": now - 100.0}}),
    );
    m.hub.collect().unwrap();
    let r = m
        .hub
        .all()
        .iter()
        .find(|s| s["name"] == "codex-9")
        .cloned()
        .unwrap();
    assert!(r.get("stop").is_none());
    m.hub.go_on_pass_at(now + 20.0).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
}

#[test]
fn only_into_a_session_the_deck_sees_idle() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    // (at work by its own list, a stop on the board all the same: nothing typed, and the row says why it waits)
    due_stop(&w, "busy", json!({}));
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now).unwrap();
    m.hub.collect().unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    assert_eq!(stop_of(&m)["held"], "busy");
    // (at a prompt: the same, and what it asks is kept)
    due_stop(
        &w,
        "waiting",
        json!({"state": "waiting", "waiting_for": "Bash: make", "asking": {"tool": "Bash", "input": {"command": "make"}}}),
    );
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now + 20.0).unwrap();
    m.hub.collect().unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    assert_eq!(stop_of(&m)["held"], "prompt");
    let e = sturnus_mail::get_obj(&w.dir.join(format!("mail/board/{NAME}.json"))).unwrap();
    assert_eq!(e["waiting_for"], "Bash: make");
    // (not in its own list any more by the time it would be typed into: nothing)
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    std::fs::remove_file(w.dir.join(format!("claude/{}.json", std::process::id()))).unwrap();
    m.hub.go_on_pass_at(now + 40.0).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    // (idle by its list: typed)
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now + 60.0).unwrap();
    assert_eq!(typed(&m).len(), 1);
}

#[test]
fn a_codex_at_an_approval_prompt_is_not_typed_into_and_its_prompt_stays() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let tid = "019b0000-0000-7000-8000-00000000abcd";
    let hook = |event: &str, more: Value| {
        let mut p = obj(more);
        p.insert("session_id".into(), json!(tid));
        p.insert("hook_event_name".into(), json!(event));
        p.insert("cwd".into(), json!(w.p("repo")));
        sturnus_mail::on_event("codex", sturnus_mail::event_of(event), &p).unwrap();
    };
    hook("SessionStart", json!({"source": "startup"}));
    hook("UserPromptSubmit", json!({"prompt": "clean the build"}));
    hook(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "rm -rf build"}}),
    );
    // (a StopFailure said for it: no word of Codex's, nothing changes)
    let past = (now - 3000.0) as i64;
    hook(
        "StopFailure",
        json!({"error": "rate_limit", "last_assistant_message": format!("usage limit reached|{past}")}),
    );
    let name = sturnus_mail::default_name("codex", tid);
    let e = sturnus_mail::get_obj(&sturnus_mail::board_file(&name).unwrap()).unwrap();
    assert_eq!(e["state"], "waiting");
    assert!(e.get("stop").is_none() && e.get("asking").is_some() && e.get("waiting_for").is_some());
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now + 1.0).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
}

#[test]
fn three_a_day_for_a_pane_and_twenty_for_the_machine() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let past = (now - 3000.0) as i64;
    // (sessions of names, ids and processes of their own, the first five in one pane, the others each in a pane of
    // its own)
    let procs = Sleepers::new(27);
    for i in 0..27 {
        let name = format!("one-{i:02}");
        let sid = format!("f0000000-0000-4000-8000-{i:012}");
        let pane = if i < 5 {
            "3".to_string()
        } else {
            format!("{}", 10 + i)
        };
        let pid = procs.pid(i);
        m.panes.put(pid, Some(("work", &pane)));
        w.put(
            &format!("claude/{}.json", 900 + i),
            &json!({"pid": pid, "sessionId": sid, "name": name, "cwd": w.p("repo"), "status": "idle", "kind": "interactive",
                    "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 60.0) * 1000.0}),
        );
        w.put(
            &format!("mail/board/{name}.json"),
            &json!({"name": name, "kind": "claude", "session": sid, "state": "idle", "since": now - 200.0,
                    "at": now - 200.0, "cwd": w.p("repo"), "pid": pid, "zellij": {"session": "work", "pane": pane},
                    "stop": {"kind": "limit", "text": format!("usage limit reached|{past}"), "at": now - 100.0}}),
        );
    }
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now).unwrap();
    let t = typed(&m);
    assert_eq!(t.len(), go_on::MOST_ALL);
    let in_pane_3 = t.iter().filter(|(n, _, _)| n.as_str() < "one-05").count();
    assert_eq!(in_pane_3, go_on::MOST);
    let nos: Vec<String> = record(&m)
        .into_iter()
        .filter(|(d, _)| d == "no")
        .map(|(_, why)| why)
        .collect();
    assert_eq!(
        (
            nos.iter().filter(|w| *w == "most_pane").count(),
            nos.iter().filter(|w| *w == "most_all").count()
        ),
        (2, 27 - 5 - (go_on::MOST_ALL - go_on::MOST))
    );
}

#[test]
fn no_note_for_its_hooks_no_words() {
    // (the note that the words are the deck's cannot be written: the mail home's `stops` is no folder)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    std::fs::write(w.dir.join("mail/stops"), "not a folder").unwrap();
    m.hub.collect().unwrap();
    for i in 0..3 {
        m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
    }
    assert!(typed(&m).is_empty());
    assert_eq!(
        record(&m),
        vec![
            ("typing".to_string(), String::new()),
            ("no".to_string(), "mark".to_string())
        ]
    );
    let said: Vec<String> = notices(&m)
        .into_iter()
        .filter(|t| t.contains("没能记下") || t.contains("could not be noted"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(stop_of(&m)["not"], "mark");
    assert!(said_rows(&m).is_empty());
}

#[test]
fn a_trial_types_nothing_and_writes_nothing_down_as_typed() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    // SAFETY: the tests of this file hold SERIAL while they run; the next world() takes it away again.
    unsafe { std::env::set_var("STURNUS_DRY", "1") };
    m.hub.go_on_pass_at(now).unwrap();
    m.hub.go_on_pass_at(now + 20.0).unwrap();
    let said = notices(&m);
    unsafe { std::env::remove_var("STURNUS_DRY") };
    assert!(typed(&m).is_empty());
    assert_eq!(record(&m), vec![("trial".to_string(), String::new())]);
    assert!(said_rows(&m).is_empty());
    assert!(
        !w.dir.join("mail/stops/typed").exists()
            || std::fs::read_dir(w.dir.join("mail/stops/typed"))
                .unwrap()
                .next()
                .is_none()
    );
    assert_eq!(
        said.iter()
            .filter(|t| t.contains("试用") || t.contains("trial"))
            .count(),
        1,
        "{said:?}"
    );
    assert!(
        stop_of(&m)["line"]["en"]
            .as_str()
            .unwrap()
            .starts_with("(trial)")
    );
}

#[test]
fn words_with_a_control_character_are_not_typed() {
    let w = world();
    std::fs::write(
        w.dir.join("conf/config.json"),
        r#"{"pane_titles": false, "go_on_words": "go\u001b[Aon"}"#,
    )
    .unwrap();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    assert_eq!(m.hub.state()["go_on"]["words"], "continue");
    m.hub.go_on_pass_at(now).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
}

#[test]
fn mail_to_everyone_is_no_word_to_this_session() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    sturnus_mail::guard::person_spoke("all", now - 30.0);
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now).unwrap();
    assert_eq!(typed(&m).len(), 1);
}

#[test]
fn an_older_claude_code_has_its_stop_failure_hook_taken_out_again() {
    for (last, out) in [("2.1.50", true), ("2.1.300", false)] {
        let w = world();
        let m = made(&w);
        let now = sturnus_base::now();
        let hook = json!([{"hooks": [{"type": "command", "command": "/made/up/bin/amail hook claude", "timeout": 10}]}]);
        w.put(
            "home/.claude/settings.json",
            &json!({"hooks": {"Stop": hook, "StopFailure": hook}}),
        );
        // (two status lines noted versions: the one noted last counts)
        let (a, b) = if last == "2.1.50" {
            (100.0, 200.0)
        } else {
            (200.0, 100.0)
        };
        w.put(
            "mail/limits/claude-a.json",
            &json!({"at": a, "config": "", "version": "2.1.300", "windows": {}}),
        );
        w.put(
            "mail/limits/claude-b.json",
            &json!({"at": b, "config": "", "version": "2.1.50", "windows": {}}),
        );
        m.hub.collect().unwrap();
        m.hub.go_on_pass_at(now).unwrap();
        let got: Value = serde_json::from_str(
            &std::fs::read_to_string(w.dir.join("home/.claude/settings.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(got["hooks"].get("StopFailure").is_none(), out, "{last}");
        assert!(got["hooks"]["Stop"].is_array());
        let said = notices(&m)
            .into_iter()
            .filter(|t| t.contains("StopFailure"))
            .count();
        assert_eq!(said, usize::from(out), "{last}");
    }
}

#[test]
fn the_person_s_no_only_where_the_deck_would_have_it_go_on() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    claude_session(
        &w,
        "idle",
        "2.1.300",
        json!({"stop": limit_stop(now - 600.0)}),
    );
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(
        (s["by"].as_str(), s["cancel"].as_bool()),
        (Some("agent"), Some(false))
    );
    assert!(
        s["line"]["en"]
            .as_str()
            .unwrap()
            .contains("Esc in its terminal")
    );
    let (ok, _) = m
        .hub
        .act(
            "go_on",
            &obj(json!({"id": row(&m)["id"], "stop": now - 600.0})),
        )
        .unwrap();
    assert!(!ok);
    assert!(record(&m).is_empty());
}

#[test]
fn the_lock_is_let_go_while_typing() {
    // (while the words go in, the person's no is answered at once: here, for the very stop being typed for)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    let at = stop_of(&m)["at"].clone();
    let id = row(&m)["id"].clone();
    let hub = Arc::downgrade(&m.hub);
    let answered: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
    let got = answered.clone();
    *m.typer.during.lock().unwrap() = Some(Box::new(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let (hub, b) = (hub.clone(), obj(json!({"id": id, "stop": at})));
        std::thread::spawn(move || {
            if let Some(h) = hub.upgrade() {
                let _ = tx.send(h.act("go_on", &b).map(|r| r.0).unwrap_or(false));
            }
        });
        *got.lock().unwrap() = rx.recv_timeout(std::time::Duration::from_secs(3)).ok();
    }));
    m.hub.go_on_pass_at(now).unwrap();
    assert_eq!(typed(&m).len(), 1);
    // (answered in time; and no: it is being had to go on already)
    assert_eq!(*answered.lock().unwrap(), Some(false));
}

// ---------- what the second independent review found (2026-12-11) ----------

/// A Claude Code session of name NAME, id SID, whose process PID is in Claude Code's own list as STATUS, and whose
/// board entry (its hooks' place: Zellij `work` pane PANE) has a stop whose time to go on has come.
fn due_session(w: &World, name: &str, sid: &str, pid: i64, pane: &str, status: &str) {
    let now = sturnus_base::now();
    let past = (now - 3000.0) as i64;
    w.put(
        &format!("claude/{pid}.json"),
        &json!({"pid": pid, "sessionId": sid, "name": name, "cwd": w.p("repo"), "status": status, "kind": "interactive",
                "entrypoint": "cli", "updatedAt": (now - 60.0) * 1000.0, "statusUpdatedAt": (now - 60.0) * 1000.0}),
    );
    w.put(
        &format!("mail/board/{name}.json"),
        &json!({"name": name, "kind": "claude", "session": sid, "state": "idle", "since": now - 200.0,
                "at": now - 200.0, "cwd": w.p("repo"), "pid": pid, "zellij": {"session": "work", "pane": pane},
                "stop": {"kind": "limit", "text": format!("usage limit reached|{past}"), "at": now - 100.0}}),
    );
}

/// When the deck's note for NAME's hooks was written (its file's time), if it is there.
fn mark_at(w: &World, name: &str) -> Option<f64> {
    let key = sturnus_mail::guard::key(name);
    let f = w.dir.join(format!("mail/stops/typed/{key}"));
    let t = std::fs::metadata(f).ok()?.modified().ok()?;
    Some(
        t.duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64(),
    )
}

#[test]
fn nothing_is_typed_into_a_pane_not_found_now_as_its_own() {
    // (a session left in a Zellij pane and taken up again elsewhere, in an IDE: the same id and row, its hooks' old
    // place on the board, its process in no pane now. That pane may hold a shell or another agent at a prompt by
    // now: nothing is typed there, and the row says the person continues it)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let me = i64::from(std::process::id());
    m.panes.put(me, None);
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    let r = row(&m);
    assert_eq!(
        (r["loc_live"].as_bool(), r["loc"]["pane"].as_str()),
        (Some(false), Some("3"))
    );
    assert!(!go_on::pane_live(&r));
    for i in 0..3 {
        m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
    }
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(s["held"], "pane");
    assert!(
        s["line"]["en"]
            .as_str()
            .unwrap()
            .ends_with("cannot type into it: continue it yourself"),
        "{s:?}"
    );
    assert!(
        s["line"]["zh"]
            .as_str()
            .unwrap()
            .ends_with("请你自己让它接着做")
    );
    // (in its own pane as the collect saw it, in another one by the look right before typing: nothing, and the
    // claim taken back)
    m.panes.put(me, Some(("work", "3")));
    m.hub.collect().unwrap();
    assert!(go_on::pane_live(&row(&m)));
    m.panes.put(me, Some(("work", "4")));
    m.hub.go_on_pass_at(now + 40.0).unwrap();
    assert!(typed(&m).is_empty() && record(&m).is_empty());
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["held"], "pane");
    // (back in it: typed, once)
    m.panes.put(me, Some(("work", "3")));
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now + 60.0).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
    // (a Codex row has a pane only from the window that shows it now; one a hook recorded is none)
    let codex = |more: Value| {
        let mut s = obj(
            json!({"id": "codex:t", "name": "codex-1", "kind": "codex", "state": "idle",
                               "loc": {"mux": "zellij", "session": "work", "pane": "7"}}),
        );
        s.extend(obj(more));
        s
    };
    assert!(go_on::pane_live(&codex(json!({"window_pid": 4242}))));
    assert!(!go_on::pane_live(&codex(json!({}))));
    assert!(!go_on::pane_live(&codex(
        json!({"window_pid": 4242, "loc": null})
    )));
    assert!(!go_on::pane_live(&obj(
        json!({"kind": "claude", "state": "idle", "loc": {"mux": "zellij", "session": "work", "pane": "3"}})
    )));
}

#[test]
fn each_session_is_judged_claimed_looked_at_marked_and_typed_into_by_itself() {
    // (three due in one pass. The first is typed into slowly; meanwhile the second comes to stand at a permission
    // prompt. Each is looked at again right before its own typing, and its note written then: the second is not typed
    // into, and the third's note is no older than its own typing)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let procs = Sleepers::new(3);
    for i in 0..3 {
        let pid = procs.pid(i);
        let pane = format!("{}", 10 + i);
        m.panes.put(pid, Some(("work", &pane)));
        due_session(
            &w,
            &format!("one-{i:02}"),
            &format!("f0000000-0000-4000-8000-{i:012}"),
            pid,
            &pane,
            "idle",
        );
    }
    m.hub.collect().unwrap();
    // (the order the loop takes them in: the second of it comes to stand at a prompt)
    let order: Vec<String> = m
        .hub
        .all()
        .iter()
        .filter(|s| s.get("stop").is_some())
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(order.len(), 3);
    let at_ = |n: &str| n[4..].parse::<usize>().unwrap();
    let (dir, second, second_name) = (w.dir.clone(), procs.pid(at_(&order[1])), order[1].clone());
    let calls = Arc::new(Mutex::new(Vec::<f64>::new()));
    let c2 = calls.clone();
    *m.typer.during.lock().unwrap() = Some(Box::new(move || {
        let mut c = c2.lock().unwrap();
        c.push(sturnus_base::now());
        if c.len() == 1 {
            let f = dir.join(format!("claude/{second}.json"));
            let mut r: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            r["status"] = json!("waiting");
            std::fs::write(&f, r.to_string()).unwrap();
            let b = dir.join(format!("mail/board/{second_name}.json"));
            let mut e: Value = serde_json::from_str(&std::fs::read_to_string(&b).unwrap()).unwrap();
            e["state"] = json!("waiting");
            e["waiting_for"] = json!("Bash: rm -rf build");
            std::fs::write(&b, e.to_string()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    }));
    m.hub.go_on_pass_at(now).unwrap();
    let names: Vec<String> = typed(&m).into_iter().map(|(n, _, _)| n).collect();
    assert_eq!(names, vec![order[0].clone(), order[2].clone()]);
    // (the second's claim was taken back: the record holds the first's and the third's)
    assert_eq!(
        record(&m),
        vec![
            ("typing".to_string(), String::new()),
            ("typed".to_string(), String::new()),
            ("typing".to_string(), String::new()),
            ("typed".to_string(), String::new()),
        ]
    );
    assert_eq!(mark_at(&w, &order[1]), None);
    let c = calls.lock().unwrap().clone();
    let third = mark_at(&w, &order[2]).unwrap();
    eprintln!(
        "the third's note: {:.2} s after the first typing began, {:.2} s before its own",
        third - c[0],
        c[1] - third
    );
    assert!(third >= c[0] + 1.4, "written before the first typing ended");
    assert!(c[1] - third < 0.5, "older than its own typing");
    m.hub.collect().unwrap();
    let held: Vec<Value> = m
        .hub
        .all()
        .iter()
        .filter(|s| s["name"] == order[1].as_str())
        .map(|s| s["stop"]["held"].clone())
        .collect();
    assert_eq!(held, vec![json!("prompt")]);
}

#[test]
fn enter_only_once_the_words_stand_alone_else_one_attempt_and_the_person_continues_it() {
    let now = sturnus_base::now();
    // (the words went in beside a draft, or into a search field, and were taken out again; they could not be taken
    // out; they did not show; they stood alone and Enter could not be pressed: no Enter, the note for the hooks taken
    // back, one notice that says what stands on its line now, never again for this stop)
    for (gives, why, said, line) in [
        (
            Typed::Mixed(true),
            "line",
            [
                "已经删掉，没有按 Enter",
                "was taken out again, and no Enter pressed",
            ],
            [
                "已经删掉、没有发出，请你自己让它接着做",
                "was taken out again, unsent; continue it yourself",
            ],
        ),
        (
            Typed::Mixed(false),
            "left",
            ["没能删掉", "could not be taken out again"],
            [
                "这些字可能还留在那里，请你自己看一下",
                "the words may stand there still; look at it yourself",
            ],
        ),
        (
            Typed::NotShown,
            "left",
            ["没有显示在它的屏幕上", "did not show on its screen"],
            [
                "这些字可能还留在那里，请你自己看一下",
                "the words may stand there still; look at it yourself",
            ],
        ),
        (
            Typed::Unsent,
            "unsent",
            ["没能按下 Enter", "Enter could not be pressed"],
            [
                "请你在它的终端里按 Enter，或把这些字删掉",
                "press Enter in its terminal yourself, or take the words out",
            ],
        ),
    ] {
        let w = world();
        let m = made(&w);
        due_stop(&w, "idle", json!({}));
        m.hub.collect().unwrap();
        *m.typer.gives.lock().unwrap() = Some(gives);
        for i in 0..4 {
            m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
        }
        assert_eq!(typed(&m).len(), 1, "{gives:?}");
        assert_eq!(
            record(&m),
            vec![
                ("typing".to_string(), String::new()),
                ("no".to_string(), why.to_string())
            ],
            "{gives:?}"
        );
        assert_eq!(mark_at(&w, NAME), None, "{gives:?}");
        assert!(said_rows(&m).is_empty());
        let notes: Vec<String> = notices(&m)
            .into_iter()
            .filter(|t| said.iter().any(|x| t.contains(x)))
            .collect();
        assert_eq!(notes.len(), 1, "{gives:?} {notes:?}");
        let s = stop_of(&m);
        assert_eq!(
            (s["not"].as_str(), s["waits"].as_bool()),
            (Some(why), Some(false))
        );
        let (zh, en) = (
            s["line"]["zh"].as_str().unwrap(),
            s["line"]["en"].as_str().unwrap(),
        );
        assert!(
            zh.ends_with(line[0]) && en.ends_with(line[1]),
            "{zh} / {en}"
        );
        // (nothing says that nothing was typed: the words went in each time)
        for t in notes.iter().map(String::as_str).chain([zh, en]) {
            assert!(
                !t.contains("没有替它输入") && !t.contains("typed nothing"),
                "{t}"
            );
        }
    }
    // (Claude Code's own wait ended asleep and a notice took the keys: it waits for Enter there; no bare Enter)
    let w = world();
    let m = made(&w);
    let mut stop = limit_stop(now - 500.0);
    stop["agent"] = json!("stale");
    stop["agent_at"] = json!(now - 100.0);
    claude_session(&w, "idle", "2.1.300", json!({"stop": stop}));
    m.hub.collect().unwrap();
    *m.typer.gives.lock().unwrap() = Some(Typed::NotShown);
    m.hub.go_on_pass_at(now + 30.0).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
    assert_eq!(
        record(&m).last().unwrap(),
        &("no".to_string(), "enter".to_string())
    );
    m.hub.collect().unwrap();
    assert!(
        stop_of(&m)["line"]["en"]
            .as_str()
            .unwrap()
            .ends_with("Claude Code waits for Enter in its terminal")
    );
    drop(m);
    drop(w);
    // (its screen could not be read: nothing was typed; the claim is taken back, it waits, and goes on later)
    let w = world();
    let m = made(&w);
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    *m.typer.gives.lock().unwrap() = Some(Typed::Unseen);
    m.hub.go_on_pass_at(now).unwrap();
    assert!(record(&m).is_empty());
    assert_eq!(mark_at(&w, NAME), None);
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(s["held"], "screen");
    assert!(
        s["line"]["en"]
            .as_str()
            .unwrap()
            .ends_with("Sturnus typed nothing; continue it yourself (Sturnus looks again later)"),
        "{s:?}"
    );
    *m.typer.gives.lock().unwrap() = None;
    m.hub.go_on_pass_at(now + 20.0).unwrap();
    assert_eq!(typed(&m).len(), 2);
    assert_eq!(record(&m).last().unwrap().0, "typed");
}

#[test]
fn a_screen_that_stays_unreadable_is_looked_at_less_often_and_said_once() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    *m.typer.gives.lock().unwrap() = Some(Typed::Unseen);
    let said = |m: &Made| {
        notices(m)
            .into_iter()
            .filter(|t| t.contains("its screen cannot be read") || t.contains("读不到它的屏幕"))
            .count()
    };
    // (three passes running, each a try; then none for ten minutes, whatever the passes)
    for i in 0..3 {
        m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
    }
    assert_eq!((typed(&m).len(), said(&m)), (3, 1));
    for i in 3..40 {
        m.hub.go_on_pass_at(now + 11.0 * f64::from(i)).unwrap();
    }
    assert_eq!(
        (typed(&m).len(), said(&m)),
        (3, 1),
        "tried within ten minutes"
    );
    assert!(record(&m).is_empty(), "{:?}", record(&m));
    assert_eq!(mark_at(&w, NAME), None);
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["held"], "screen");
    // (ten minutes on, one more try; and once its screen reads again it goes on)
    m.hub.go_on_pass_at(now + 22.0 + 601.0).unwrap();
    assert_eq!((typed(&m).len(), said(&m)), (4, 1));
    m.hub.go_on_pass_at(now + 22.0 + 620.0).unwrap();
    assert_eq!(typed(&m).len(), 4);
    *m.typer.gives.lock().unwrap() = None;
    m.hub.go_on_pass_at(now + 22.0 + 601.0 + 601.0).unwrap();
    assert_eq!(typed(&m).len(), 5);
    assert_eq!(record(&m).last().unwrap().0, "typed");
}

#[test]
fn a_line_of_claude_code_s_list_left_by_a_process_that_is_gone_is_not_typed_into() {
    // (a session that ended without taking its line out of Claude Code's list, and its number given to another
    // process since: here this test's own, which began long after the line says the session did. What runs in that
    // process's pane is not the session: nothing is typed there, and the row waits for a pane of its own)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    let f = w.p(&format!("claude/{}.json", std::process::id()));
    let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    c["startedAt"] = json!((now - 86400.0) * 1000.0);
    std::fs::write(&f, c.to_string()).unwrap();
    m.hub.collect().unwrap();
    assert_eq!(row(&m)["loc_live"], false);
    m.hub.go_on_pass_at(now).unwrap();
    assert!(typed(&m).is_empty(), "{:?}", typed(&m));
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["held"], "pane");
    // (the line the collect saw was the session's own, and is another's by the look right before typing)
    c["startedAt"] = json!(now * 1000.0);
    std::fs::write(&f, c.to_string()).unwrap();
    m.hub.collect().unwrap();
    assert_eq!(row(&m)["loc_live"], true);
    c["startedAt"] = json!((now - 86400.0) * 1000.0);
    std::fs::write(&f, c.to_string()).unwrap();
    m.hub.go_on_pass_at(now + 11.0).unwrap();
    assert!(typed(&m).is_empty(), "{:?}", typed(&m));
    assert!(record(&m).is_empty(), "{:?}", record(&m));
    // (its own line, written a moment after its process began: it goes on)
    c["startedAt"] = json!(now * 1000.0);
    std::fs::write(&f, c.to_string()).unwrap();
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now + 22.0).unwrap();
    assert_eq!(typed(&m).len(), 1);
    assert_eq!(record(&m).last().unwrap().0, "typed");
}

#[test]
fn two_decks_on_one_record_type_once() {
    let w = world();
    let a = made(&w);
    let b = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    b.hub.collect().unwrap(); // (its memory of the record read now: nothing done yet)
    a.hub.collect().unwrap();
    a.hub.go_on_pass_at(now).unwrap();
    b.hub.collect().unwrap();
    b.hub.go_on_pass_at(now + 1.0).unwrap();
    b.hub.go_on_pass_at(now + 20.0).unwrap();
    assert_eq!((typed(&a).len(), typed(&b).len()), (1, 0));
    assert_eq!(
        record(&a),
        vec![
            ("typing".to_string(), String::new()),
            ("typed".to_string(), String::new())
        ]
    );
    // (and the other deck says what the first did, having read it on finding the claim taken; nothing on its page)
    b.hub.collect().unwrap();
    assert_eq!(stop_of(&b)["did"], "typed");
    assert!(
        notices(&b)
            .iter()
            .all(|t| !t.contains("usage limit has reset") && !t.contains("额度重置了"))
    );
}

#[test]
fn an_older_table_gets_the_key_without_losing_rows() {
    // (the table as the first version made it, with no place and no claim; two decks of then typed twice for one
    // stop. Its rows all stay, still count for the day, and a claim is one a stop from now on)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    let sid = format!("claude:{SID}");
    m.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TABLE go_on (id INTEGER PRIMARY KEY, session TEXT NOT NULL, kept TEXT NOT NULL DEFAULT '',
                 stop REAL NOT NULL, at REAL NOT NULL, did TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', words TEXT NOT NULL DEFAULT '');",
            )?;
            for (stop, did) in [(1.0, "typing"), (1.0, "typing"), (1.0, "typed"), (2.0, "typing")] {
                c.execute(
                    "INSERT INTO go_on (session, kept, stop, at, did) VALUES (?, '', ?, ?, ?)",
                    rusqlite::params![sid, now - 5000.0 - stop, now - 5000.0, did],
                )?;
            }
            Ok(())
        })
        .unwrap();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    m.hub.go_on_pass_at(now).unwrap();
    assert!(typed(&m).is_empty());
    assert_eq!(
        record(&m),
        vec![
            ("typing".to_string(), String::new()),
            ("typing".to_string(), String::new()),
            ("typed".to_string(), String::new()),
            ("typing".to_string(), String::new()),
            ("no".to_string(), "most".to_string())
        ]
    );
    // (the key holds: a second claim on one stop changes no row)
    let (first, second) = m
        .book
        .tx(|c| {
            let put = |c: &rusqlite::Connection| {
                c.execute(
                    "INSERT INTO go_on (session, stop, at, did, claim) VALUES ('s', 9.0, 9.0, 'typing', 1) ON CONFLICT DO NOTHING",
                    [],
                )
            };
            Ok((put(c)?, put(c)?))
        })
        .unwrap();
    assert_eq!((first, second), (1, 0));
}

#[test]
fn a_clock_set_back_does_not_stop_the_loop() {
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    // (amail's StopFailure hook in Claude Code's settings, and a Claude Code too old for it: the loop takes it out)
    let hook = json!([{"hooks": [{"type": "command", "command": "/made/up/bin/amail hook claude", "timeout": 10}]}]);
    let settings = json!({"hooks": {"Stop": hook, "StopFailure": hook}});
    w.put("home/.claude/settings.json", &settings);
    w.put(
        "mail/limits/claude-a.json",
        &json!({"at": 100.0, "config": "", "version": "2.1.50", "windows": {}}),
    );
    let has_hook = || {
        let got: Value = serde_json::from_str(
            &std::fs::read_to_string(w.dir.join("home/.claude/settings.json")).unwrap(),
        )
        .unwrap();
        got["hooks"].get("StopFailure").is_some()
    };
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    // (a pass an hour ahead, held by the overview's switch; then the clock goes back an hour)
    *m.switches.0.lock().unwrap() = Some("off");
    m.hub.go_on_pass_at(now + 3600.0).unwrap();
    assert!(typed(&m).is_empty() && !has_hook());
    *m.switches.0.lock().unwrap() = None;
    w.put("home/.claude/settings.json", &settings);
    m.hub.go_on_pass_at(now).unwrap();
    m.hub.go_on_pass_at(now + go_on::EVERY + 1.0).unwrap();
    assert_eq!(typed(&m).len(), 1, "the loop waited for the clock");
    m.hub.go_on_pass_at(now + go_on::HOOKS_EVERY + 1.0).unwrap();
    assert!(!has_hook(), "the hooks' look waited for the clock");
}

#[test]
fn a_begun_typing_with_no_outcome_says_only_that_it_began() {
    // (the deck ended after its claim, or the outcome could not be written: the row says it began, not that it typed)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    let at = stop_of(&m)["at"].as_f64().unwrap();
    m.book
        .tx(|c| {
            c.execute_batch(go_on::SCHEMA)?;
            c.execute(
                "INSERT INTO go_on (session, kept, stop, at, did, claim) VALUES (?, '', ?, ?, 'typing', 1)",
                rusqlite::params![format!("claude:{SID}"), at, now - 30.0],
            )?;
            Ok(())
        })
        .unwrap();
    let m = made(&w);
    m.hub.collect().unwrap();
    let s = stop_of(&m);
    assert_eq!(
        (s["did"].as_str(), s["cancel"].as_bool()),
        (Some("typing"), Some(false))
    );
    let en = s["line"]["en"].as_str().unwrap();
    assert!(
        en.starts_with("Sturnus began to have it go on at ")
            && en.ends_with("whether the words went in is not recorded"),
        "{en}"
    );
    assert!(!en.contains("had it go on after"), "{en}");
    assert!(
        s["line"]["zh"]
            .as_str()
            .unwrap()
            .ends_with("没有记下话是否输进去了")
    );
    let (ok, said) = m
        .hub
        .act("go_on", &obj(json!({"id": row(&m)["id"], "stop": at})))
        .unwrap();
    assert!(!ok);
    let said = match said {
        sturnus_deck::web::Reply::Msg(t) => t,
        sturnus_deck::web::Reply::Data(d) => Value::Object(d).to_string(),
    };
    assert!(said.contains("开始") || said.contains("begun"), "{said}");
    m.hub.go_on_pass_at(now).unwrap();
    assert!(typed(&m).is_empty());
}

#[test]
fn a_trial_s_rows_are_a_trial_s() {
    // (three trial rows for the session today, and one for this very stop: a deck that is no trial types all the
    // same, and they count for no bound)
    let w = world();
    let m = made(&w);
    let now = sturnus_base::now();
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    let at = stop_of(&m)["at"].as_f64().unwrap();
    m.book
        .tx(|c| {
            c.execute_batch(go_on::SCHEMA)?;
            for stop in [at - 300.0, at - 200.0, at - 100.0, at] {
                c.execute(
                    "INSERT INTO go_on (session, kept, stop, at, did, place) VALUES (?, '', ?, ?, 'trial', ?)",
                    rusqlite::params![format!("claude:{SID}"), stop, now - 60.0, "zellij\u{0}\u{0}work\u{0}3"],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let m = made(&w);
    m.hub.collect().unwrap();
    assert_eq!(stop_of(&m)["did"], "");
    m.hub.go_on_pass_at(now).unwrap();
    assert_eq!(
        typed(&m),
        vec![(NAME.to_string(), "continue".to_string(), true)]
    );
    assert_eq!(record(&m).last().unwrap().0, "typed");
    drop(m);
    drop(w);
    // (in a trial, its own rows are what it did: it does not say the same again)
    let w = world();
    let m = made(&w);
    due_stop(&w, "idle", json!({}));
    m.hub.collect().unwrap();
    // SAFETY: the tests of this file hold SERIAL while they run; the next world() takes it away again.
    unsafe { std::env::set_var("STURNUS_DRY", "1") };
    m.hub.go_on_pass_at(now).unwrap();
    m.hub.go_on_pass_at(now + 20.0).unwrap();
    m.hub.collect().unwrap();
    let did = stop_of(&m)["did"].clone();
    unsafe { std::env::remove_var("STURNUS_DRY") };
    assert_eq!(record(&m), vec![("trial".to_string(), String::new())]);
    assert_eq!(did, "trial");
    assert!(typed(&m).is_empty());
}
