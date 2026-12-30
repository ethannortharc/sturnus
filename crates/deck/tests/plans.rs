//! What runs by the clock, and the add-ons (the part `plans`). The Python's test of the deck's side of the add-ons
//! (`tests/test_addons.py`: `test_the_deck_tells_the_page`), ported under its own name; the person's every word on what
//! runs by the clock, a run (what is asked of the sessions that last, what the record keeps, what the page is told), a
//! pass of the clock's loop with the clock given, the add-ons' action, the part as a plugin; and the same words gone
//! through by the Python and by this on the same record, every answer compared.
//!
//! Every test runs in folders of its own, named by the environment: no test reads the person's record or settings,
//! and the sessions that last are a stand-in that starts nothing. The one add-on is a made-up program of the test's.

mod p13;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Obj};
use sturnus_deck::plans::{self, Plans, With};
use sturnus_deck::web::Reply;
use sturnus_store::Book;

// ---------- the world of a test ----------

struct World {
    dir: PathBuf,
    _env: p13::EnvGuard,
    _tmp: tempfile::TempDir,
    _held: MutexGuard<'static, ()>,
}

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
        // (the system's own folders: python3 for the made-up add-on; neither Zellij nor tmux, nor any agent)
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    ]
}

fn world() -> World {
    let held = p13::serial();
    let (tmp, dir) = p13::root("plans");
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj", "keep",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let mut env = p13::EnvGuard::new();
    for (k, v) in env_of(&dir) {
        env.set(k, v);
    }
    for k in ["CLAUDE_CONFIG_DIR", "STURNUS_LANG", "STURNUS_ADDON_TICK"] {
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

// ---------- stand-ins for the other parts ----------

/// The sessions' part: the rows a test gives it, the state it was given, what it was told.
#[derive(Default)]
struct Rows {
    everyone: Mutex<Vec<Obj>>,
    state: Mutex<Obj>,
    notes: Mutex<Vec<(String, bool)>>,
    changed: Mutex<usize>,
}

impl Rows {
    fn take(&self) -> Vec<(String, bool)> {
        self.notes.lock().unwrap().drain(..).collect()
    }

    fn st(&self, k: &str) -> Value {
        self.state
            .lock()
            .unwrap()
            .get(k)
            .cloned()
            .unwrap_or(Value::Null)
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
        Arc::new(self.everyone.lock().unwrap().clone())
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::new(self.state.lock().unwrap().clone())
    }
    fn state_put(&self, keys: Obj) {
        self.state.lock().unwrap().extend(keys);
    }
    fn changed_notify(&self) {
        *self.changed.lock().unwrap() += 1;
    }
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, _marker: &str, _l: Obj) {}
    fn launched_kept(&self, _kid: &str) -> bool {
        false
    }
    fn pending_put(&self, _marker: &str, _name: &str) {}
    fn linking_put(&self, _marker: &str, _l: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        unimplemented!()
    }
    fn talk_all(&self) -> Vec<Obj> {
        Vec::new()
    }
}

/// What the stand-in for the sessions that last answers a new session with.
enum Says {
    Done(bool, Value),
    Raise(String),
}

/// The sessions that last: starts nothing; answers a new session as the test says, and keeps what it was asked.
#[derive(Default)]
struct Lasts {
    intercept: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    rows: Mutex<Obj>,
    says: Mutex<VecDeque<Says>>,
    asked: Mutex<Vec<Obj>>,
    rested: Mutex<Vec<Option<f64>>>,
    rest_fails: Mutex<bool>,
    /// When the setup commands were looked at, and whether that fails.
    setups: Mutex<Vec<f64>>,
    setups_fail: Mutex<bool>,
    stopped: Mutex<Vec<(String, Option<String>, String)>>,
    /// The session a command of which began since the deck's last look.
    runs: Mutex<String>,
}

impl api::Kept for Lasts {
    fn runs_now(&self, s: &Obj) -> bool {
        s["id"] == **self.runs.lock().unwrap()
    }
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        unimplemented!()
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        unimplemented!()
    }
    fn kept_refresh(&self) -> anyhow::Result<()> {
        unimplemented!()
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
    fn new_session(&self, b: &Obj) -> anyhow::Result<api::Done> {
        self.asked.lock().unwrap().push(b.clone());
        let hook = self.intercept.lock().unwrap().take();
        if let Some(f) = hook {
            f();
        }
        match self.says.lock().unwrap().pop_front() {
            Some(Says::Raise(text)) => Err(py::raise("RuntimeError", text)),
            Some(Says::Done(ok, Value::String(m))) => Ok((ok, Reply::Msg(m))),
            Some(Says::Done(ok, v)) => Ok((ok, Reply::Data(obj(v)))),
            None => Ok((
                true,
                Reply::Data(obj(
                    json!({"msg": "Started", "kept": "s-run", "marker": "m-run"}),
                )),
            )),
        }
    }
    fn rest_pass(&self, now: Option<f64>) -> anyhow::Result<Vec<String>> {
        self.rested.lock().unwrap().push(now);
        if *self.rest_fails.lock().unwrap() {
            return Err(py::raise("RuntimeError", "the record is locked"));
        }
        Ok(vec![])
    }
    fn setups_pass(&self, now: f64) -> anyhow::Result<Vec<String>> {
        self.setups.lock().unwrap().push(now);
        if *self.setups_fail.lock().unwrap() {
            return Err(py::raise("RuntimeError", "the setups could not be read"));
        }
        Ok(vec![])
    }
    fn stop(&self, s: &Obj, kid: Option<&str>, why: &str) -> anyhow::Result<bool> {
        self.stopped
            .lock()
            .unwrap()
            .push((py::text(&s["id"]), kid.map(String::from), why.into()));
        Ok(true)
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
    plans: Arc<Plans>,
    rows: Arc<Rows>,
    lasts: Arc<Lasts>,
    book: Arc<Book>,
    clock: Arc<Mutex<f64>>,
}

/// The part over the record of the world, the add-ons of its folder, its clock at NOW until a test moves it.
fn made(w: &World, now: f64) -> Made {
    let (rows, lasts) = (Arc::new(Rows::default()), Arc::new(Lasts::default()));
    let book = Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap());
    let clock = Arc::new(Mutex::new(now));
    let at = clock.clone();
    let plans = Arc::new(
        Plans::new(With {
            book: book.clone(),
            sessions: rows.clone(),
            kept: lasts.clone(),
            addons: plans::addons_setup(&w.dir.join("share")),
            clock: Arc::new(move || *at.lock().unwrap()),
        })
        .unwrap(),
    );
    Made {
        plans,
        rows,
        lasts,
        book,
        clock,
    }
}

fn answer(done: anyhow::Result<(bool, Reply)>) -> (bool, Value) {
    match done.unwrap() {
        (ok, Reply::Msg(m)) => (ok, Value::String(m)),
        (ok, Reply::Data(d)) => (ok, Value::Object(d)),
    }
}

fn act(m: &Made, b: Value) -> (bool, Value) {
    answer(m.plans.plan_act(&obj(b)))
}

fn plan_of(m: &Made, pid: &str) -> Option<Obj> {
    m.book
        .plans()
        .unwrap()
        .into_iter()
        .find(|p| p["id"] == json!(pid))
}

/// `time.strftime("%m-%d %H:%M")` at T.
fn stamp(t: f64) -> String {
    let t = py::localtime(t);
    format!("{:02}-{:02} {:02}:{:02}", t.mon, t.mday, t.hour, t.min)
}

// ---------- the made-up add-on ----------

/// A made-up add-on: it writes down every call, keeps what it is set to, and answers as addon.json promises. (The
/// Python tests' program, the part of it this file's tests reach; it writes beside the add-ons' folder, in `keep`.)
const PROGRAM: &str = r#"#!/usr/bin/env python3
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
keep, verb, arg = os.path.join(os.path.dirname(os.path.dirname(here)), 'keep'), sys.argv[1], (sys.argv[2:] + [''])[0]
data = json.loads(sys.stdin.read() or '{}')
with open(os.path.join(keep, 'calls.jsonl'), 'a') as f:
    f.write(json.dumps({'verb': verb, 'arg': arg, 'data': data}) + '\n')
f = os.path.join(keep, 'set.json')
have = json.load(open(f)) if os.path.exists(f) else {}
if verb == 'set':
    v = dict(have, **data['values'])
    if v.get('token') != 'good':
        print(json.dumps({'ok': False, 'note': 'the server did not take that token'}))
    else:
        json.dump(v, open(f, 'w'))
        print(json.dumps({'ok': True, 'note': {'zh': '已连上', 'en': 'Connected'}}))
elif verb == 'state':
    print(json.dumps({'ready': bool(have), 'status': {'zh': '已连上' if have else '还没连上', 'en': 'Connected' if have else 'Not connected'},
                      'settings': {'server': have.get('server', ''), 'token': have.get('token', '')}}))
else:
    print(json.dumps({'ok': True, 'note': f'{verb} {arg} done'}))
"#;

/// A folder to add the made-up add-on from.
fn source(w: &World) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let d = w.dir.join("src");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("run.py"), PROGRAM).unwrap();
    std::fs::set_permissions(d.join("run.py"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let m = json!({"id": "sample", "api": 1, "version": "1.2", "name": {"zh": "样例", "en": "Sample"}, "about": "A made-up add-on", "run": "run.py",
                   "events": ["turn_end", "session_end"], "tasks": [{"id": "scan", "every": 600, "name": {"zh": "扫描", "en": "Scan"}}],
                   "settings": [{"id": "server", "kind": "url", "name": "Server"}, {"id": "token", "kind": "secret", "name": "Token"}]});
    std::fs::write(d.join("addon.json"), py::dumps(&m, true)).unwrap();
    d
}

// ---------- the Python's test ----------

/// tests/test_addons.py
#[test]
fn test_the_deck_tells_the_page() {
    let w = world();
    sturnus_addons::add(&plans::addons_setup(&w.dir.join("share")), &source(&w))
        .unwrap()
        .unwrap();
    let m = made(&w, sturnus_base::now());
    let (ok, said) = answer(m.plans.act(
        "addon",
        &obj(json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}})),
    ));
    assert!(ok, "{said}");
    let shown: Vec<Value> = m
        .rows
        .st("addons")
        .as_array()
        .unwrap()
        .iter()
        .map(|v| json!([v["id"], v["ready"]]))
        .collect();
    assert_eq!(shown, vec![json!(["sample", true])]);
}

// ---------- beside it ----------

/// `plan_act`: one more, switched on or off, run now, deleted; and the words for what cannot be.
#[test]
fn what_runs_by_the_clock_is_added_switched_run_and_deleted() {
    let w = world();
    let app = w.folder("home/app");
    let m = made(&w, sturnus_base::now());
    let good = json!({"do": "add", "title": "Morning build", "prompt": "Look at the build", "kind": "codex", "folder": "~/app/", "every": " daily 09:30 ", "space": "w-1"});
    let with = |more: Value| {
        let mut b = obj(good.clone());
        b.extend(obj(more));
        Value::Object(b)
    };
    assert_eq!(
        act(&m, with(json!({"folder": "~/nowhere"}))),
        (false, json!("没有这个目录：~/nowhere"))
    );
    assert_eq!(
        act(&m, with(json!({"title": " \u{7} "}))),
        (false, json!("要有名字，和要做的事"))
    );
    assert_eq!(
        act(&m, with(json!({"prompt": null}))),
        (false, json!("要有名字，和要做的事"))
    );
    assert_eq!(
        act(&m, with(json!({"every": "monthly"}))),
        (false, json!("选一个 agent，和什么时候做"))
    );
    // (an agent named by anything but its name is none)
    assert_eq!(
        act(&m, with(json!({"kind": 5}))),
        (false, json!("选一个 agent，和什么时候做"))
    );
    // (nor is Cursor, which there is no more)
    assert_eq!(
        act(&m, with(json!({"kind": "cursor"}))),
        (false, json!("选一个 agent，和什么时候做"))
    );
    assert!(m.book.plans().unwrap().is_empty() && m.rows.st("plans").is_null());
    let (ok, got) = act(&m, good.clone());
    let pid = got["id"].as_str().unwrap().to_string();
    assert!(ok && pid.starts_with("p-"));
    let p = plan_of(&m, &pid).unwrap();
    assert_eq!(
        json!([
            p["title"],
            p["prompt"],
            p["kind"],
            p["folder"],
            p["every"],
            p["space"],
            p["live"]
        ]),
        json!([
            "Morning build",
            "Look at the build",
            "codex",
            app,
            "daily 09:30",
            "w-1",
            1
        ])
    );
    assert!(p["next"].as_f64().unwrap() > sturnus_base::now());
    // (the page's list as the record has it, at once)
    assert_eq!(m.rows.st("plans")[0]["id"], json!(pid));
    let (_, other) = act(
        &m,
        with(json!({"title": "Every two hours", "every": "hours 2", "space": ""})),
    );
    let other = other["id"].as_str().unwrap().to_string();
    assert_eq!(plan_of(&m, &other).unwrap()["space"], Value::Null);
    // switched off and on: on, its next time counts from now
    assert_eq!(
        act(&m, json!({"do": "set", "id": pid, "on": 0})),
        (true, json!({"id": pid}))
    );
    let p = plan_of(&m, &pid).unwrap();
    assert_eq!((&p["live"], &p["next"]), (&json!(0), &Value::Null));
    assert!(act(&m, json!({"do": "set", "id": other, "on": true})).0);
    let next = plan_of(&m, &other).unwrap()["next"].as_f64().unwrap();
    assert!((next - sturnus_base::now() - 7200.0).abs() < 60.0);
    // (one that is not there: said gone, as one run now is; fixed in 0.45.1, the Python gave the words of a plan
    // with no name)
    assert_eq!(
        act(&m, json!({"do": "set", "id": "p-none", "on": true})),
        (false, json!("没有这一项了"))
    );
    // run now: a session started through the sessions that last; its next time not moved
    let (ok, ran) = act(&m, json!({"do": "run", "id": other}));
    assert_eq!(
        (ok, ran),
        (true, json!({"kept": "s-run", "msg": "Started"}))
    );
    assert_eq!(plan_of(&m, &other).unwrap()["next"].as_f64(), Some(next));
    assert_eq!(
        act(&m, json!({"do": "run", "id": "p-none"})),
        (false, json!("没有这一项了"))
    );
    // deleted, its runs with it
    assert_eq!(
        act(&m, json!({"do": "delete", "id": other})),
        (true, json!({"id": other}))
    );
    assert!(plan_of(&m, &other).is_none());
    assert_eq!(m.rows.st("plans").as_array().unwrap().len(), 1);
    assert!(act(&m, json!({"do": "delete", "id": "p-none"})).0);
    // what is no word of this part's
    assert_eq!(
        act(&m, json!({"do": "fly"})),
        (false, json!("不认识的操作 fly"))
    );
    assert_eq!(act(&m, json!({})), (false, json!("不认识的操作 None")));
    assert!(m.rows.take().is_empty());
}

/// `plan_run`: what the sessions that last are asked, what the record keeps, what the page is told.
#[test]
fn a_run_starts_a_session_and_the_record_keeps_it() {
    let w = world();
    let app = w.folder("home/app");
    let t = 1_764_000_000.0; // (the clock of the title)
    let m = made(&w, t);
    let pid = m
        .book
        .plan_add(
            "Tidy",
            "Tidy the notes",
            "claude",
            &app,
            "hours 3",
            Some("w-1"),
            None,
        )
        .unwrap();
    let p = plan_of(&m, &pid).unwrap();
    let next = p["next"].as_f64().unwrap();
    // it starts: a new session with what it says, in its folder, its title with the time
    assert_eq!(
        answer(m.plans.plan_run(&p, false)),
        (true, json!({"kept": "s-run", "msg": "Started"}))
    );
    assert_eq!(
        Value::Object(m.lasts.asked.lock().unwrap()[0].clone()),
        json!({"kind": "claude", "cwd": app, "prompt": "Tidy the notes", "space": "w-1", "title": format!("Tidy · {}", stamp(t))})
    );
    let p = plan_of(&m, &pid).unwrap();
    assert_eq!(p["runs"][0]["kept"], "s-run");
    assert!((p["last"].as_f64().unwrap() - sturnus_base::now()).abs() < 60.0);
    // (and that the words were the clock's, which stays when the run and the plan are gone)
    let whose = |text: &str| {
        m.book
            .read(|c| Ok(sturnus_deck::deck_said::of_turn(c, "s-run", text, t + 2.0)))
            .unwrap()
    };
    assert_eq!(
        whose("Tidy the\n notes"),
        Some(sturnus_deck::deck_said::Kind::Clock)
    );
    assert_eq!(whose("Tidy the notes, please"), None);
    // (they open the session once: in the record as said there, the same words later on are the person's)
    m.book
        .tx(|c| {
            c.execute(
                "INSERT INTO said (kept, seg, n, who, text, at) VALUES ('s-run', 0, 0, 'user', 'Tidy the notes', ?)",
                [t + 1.0],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(whose("Tidy the\n notes"), None);
    // (not due: its next time stays; due: counted from now)
    assert_eq!(p["next"].as_f64(), Some(next));
    assert_eq!(m.rows.st("plans")[0]["runs"][0]["kept"], "s-run");
    m.plans.plan_run(&p, true).unwrap();
    let after = plan_of(&m, &pid).unwrap()["next"].as_f64().unwrap();
    assert!((after - sturnus_base::now() - 3.0 * 3600.0).abs() < 60.0);
    // one that is refused, one that fails, one that answers with data: no run kept, the page told
    m.lasts.says.lock().unwrap().extend([
        Says::Done(false, json!("No terminal can be opened")),
        Says::Raise("no such program".into()),
        Says::Done(false, json!({"ask": "which group", "n": 2})),
    ]);
    let runs = || plan_of(&m, &pid).unwrap()["runs"].as_array().unwrap().len();
    assert_eq!(
        answer(m.plans.plan_run(&p, false)),
        (false, json!("No terminal can be opened"))
    );
    assert_eq!(
        answer(m.plans.plan_run(&p, false)),
        (false, json!("RuntimeError('no such program')"))
    );
    assert_eq!(
        answer(m.plans.plan_run(&p, false)),
        (false, json!({"ask": "which group", "n": 2}))
    );
    assert_eq!(runs(), 2);
    assert_eq!(
        m.rows.take(),
        vec![
            (
                "定时的「Tidy」没开起来：No terminal can be opened".to_string(),
                false
            ),
            (
                "定时的「Tidy」没开起来：RuntimeError('no such program')".to_string(),
                false
            ),
            (
                "定时的「Tidy」没开起来：{'ask': 'which group', 'n': 2}".to_string(),
                false
            ),
        ]
    );
    // a session started, said in words and not as data: a run that failed (fixed in 0.45.1: Python's
    // AttributeError, after the run was noted)
    m.lasts
        .says
        .lock()
        .unwrap()
        .push_back(Says::Done(true, json!("started")));
    assert_eq!(
        answer(m.plans.plan_run(&p, false)),
        (false, json!("started"))
    );
    assert_eq!(runs(), 2);
    assert_eq!(
        m.rows.take(),
        vec![("定时的「Tidy」没开起来：started".to_string(), false)]
    );
}

/// Fixed in 0.45.1: a plan given no folder is refused, in the words for a folder that is not there. (It was set to
/// run in the deck's own working folder, `os.path.realpath('')`: `/` for the service.)
#[test]
fn a_plan_with_no_folder_is_refused() {
    let w = world();
    let m = made(&w, sturnus_base::now());
    let good = json!({"do": "add", "title": "Morning build", "prompt": "Look at the build", "kind": "codex", "every": "daily 09:30"});
    let with = |more: Value| {
        let mut b = obj(good.clone());
        b.extend(obj(more));
        Value::Object(b)
    };
    for b in [
        good.clone(),
        with(json!({"folder": ""})),
        with(json!({"folder": "  \t "})),
        with(json!({"folder": null})),
    ] {
        assert_eq!(act(&m, b.clone()), (false, json!("没有这个目录：")), "{b}");
    }
    let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        act(&m, with(json!({"folder": ""})))
    });
    assert_eq!(en, (false, json!("No such folder: ")));
    assert!(m.book.plans().unwrap().is_empty() && m.rows.st("plans").is_null());
}

/// Fixed in 0.45.1: a plan switched on or off that is gone is said to be gone, as one run now is. (It was answered
/// "It needs a name, and what to do": the record refuses both with the one code.)
#[test]
fn a_plan_that_is_gone_is_said_gone_when_switched() {
    let w = world();
    let m = made(&w, sturnus_base::now());
    for on in [json!(true), json!(false)] {
        assert_eq!(
            act(&m, json!({"do": "set", "id": "p-none", "on": on})),
            (false, json!("没有这一项了"))
        );
    }
    let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        act(&m, json!({"do": "set", "id": "p-none", "on": true}))
    });
    assert_eq!(en, (false, json!("That one is gone")));
    assert!(m.rows.st("plans").is_null() && m.rows.take().is_empty());
}

/// Fixed in 0.45.1: a session said to be started in words, not as data, is a run that failed, said as the others
/// are; nothing is raised. (Python's AttributeError, after the run was noted.)
#[test]
fn a_run_answered_in_words_is_a_run_that_failed() {
    let w = world();
    let app = w.folder("home/app");
    let m = made(&w, 1_764_000_000.0);
    let pid = m
        .book
        .plan_add(
            "Tidy",
            "Tidy the notes",
            "claude",
            &app,
            "hours 3",
            None,
            None,
        )
        .unwrap();
    let p = plan_of(&m, &pid).unwrap();
    m.lasts
        .says
        .lock()
        .unwrap()
        .push_back(Says::Done(true, json!("started")));
    assert_eq!(
        answer(m.plans.plan_run(&p, true)),
        (false, json!("started"))
    );
    assert_eq!(
        m.rows.take(),
        vec![("定时的「Tidy」没开起来：started".to_string(), false)]
    );
    // (no run kept, and its next time set: one that fails is not tried again every half minute; the page told)
    let after = plan_of(&m, &pid).unwrap();
    assert_eq!(after["runs"], json!([]));
    assert!((after["next"].as_f64().unwrap() - sturnus_base::now() - 3.0 * 3600.0).abs() < 60.0);
    assert_eq!(m.rows.st("plans")[0]["id"], json!(pid));
}

/// A pass of `plan_loop` with the clock given: what is due runs (one failing holds up no other), the sessions it
/// started are looked at for rest a minute after the first pass and then every REST_EVERY, and one the clock started
/// that has rested long enough, with nobody else's word in it, is stopped.
#[test]
fn a_pass_of_the_clock_runs_what_is_due_and_stops_what_it_started_and_left_at_rest() {
    let w = world();
    let app = w.folder("home/app");
    let t0 = sturnus_base::now();
    let m = made(&w, t0);
    let every = *plans::REST_EVERY;
    let ago = |h: f64| Some(t0 - h * 3600.0);
    // (made in this order: the one whose run fails comes first)
    let fails = m
        .book
        .plan_add("Fails", "x", "claude", &app, "hours 1", None, ago(2.0))
        .unwrap();
    let due = m
        .book
        .plan_add("Due", "y", "codex", &app, "hours 1", None, ago(2.0))
        .unwrap();
    let later = m
        .book
        .plan_add("Later", "z", "codex", &app, "hours 5", None, ago(1.0))
        .unwrap();
    let off = m
        .book
        .plan_add("Off", "w", "codex", &app, "hours 1", None, ago(2.0))
        .unwrap();
    m.book.plan_set(&off, Some(false), None).unwrap();
    m.lasts.says.lock().unwrap().extend([
        Says::Done(true, json!("words, not data")),
        Says::Done(true, json!({"kept": "s-due", "msg": "Started"})),
    ]);
    m.plans.plan_pass(t0).unwrap();
    let asked: Vec<String> = m
        .lasts
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|b| py::text(&b["prompt"]))
        .collect();
    assert_eq!(asked, ["x", "y"]);
    // (a session said started in words: a run that failed; fixed in 0.45.1, the Python's AttributeError was the
    // loop's to say)
    let notes = m.rows.take();
    assert_eq!(
        notes,
        vec![(
            "定时的「Fails」没开起来：words, not data".to_string(),
            false
        )]
    );
    // (each run is noted, the failed one too, its next time from now: not tried again every half minute)
    for pid in [&fails, &due] {
        let p = plan_of(&m, pid).unwrap();
        assert!(p["next"].as_f64().unwrap() > t0, "{pid}");
    }
    assert_eq!(plan_of(&m, &due).unwrap()["runs"][0]["kept"], "s-due");
    assert_eq!(plan_of(&m, &later).unwrap()["runs"], json!([]));
    assert_eq!(plan_of(&m, &off).unwrap()["runs"], json!([]));
    // the first look at the sessions for rest: a minute after the first pass, then every REST_EVERY
    assert!(m.lasts.rested.lock().unwrap().is_empty());
    m.plans.plan_pass(t0 + every.min(60.0) - 1.0).unwrap();
    assert!(m.lasts.rested.lock().unwrap().is_empty());
    m.plans.plan_pass(t0 + every.min(60.0)).unwrap();
    assert_eq!(
        *m.lasts.rested.lock().unwrap(),
        vec![Some(t0 + every.min(60.0))]
    );
    m.plans
        .plan_pass(t0 + every.min(60.0) + every - 1.0)
        .unwrap();
    assert_eq!(m.lasts.rested.lock().unwrap().len(), 1);
    // the sessions the clock started (in the last three days) that rest long enough are stopped; not one pinned, at
    // work, starting, spoken in by the person, looked at in its window by another row, quiet for too short a time, with
    // something of its own still running, or one the clock did not start
    let rest = *plans::PLAN_REST;
    let now = t0 + 2.0 * every;
    let kid = |name: &str| m.book.add(name, &app, "claude", None, name, None).unwrap();
    let ks: Vec<String> = [
        "rests",
        "pinned",
        "works",
        "starting",
        "spoken",
        "elsewhere",
        "short",
        "mine",
        "builds",
    ]
    .iter()
    .map(|n| kid(n))
    .collect();
    for k in ks[..7].iter().chain(&ks[8..]) {
        m.book
            .plan_ran(&due, Some(k), Some(now - 60.0), false)
            .unwrap();
    }
    m.book
        .plan_ran(&due, Some("s-old"), Some(now - 4.0 * 86400.0), false)
        .unwrap();
    let said = |who: &str| json!({"who": who, "text": "hello", "at": "2026-11-28T10:00:00.000Z"});
    m.book
        .say(
            &ks[4],
            1,
            &w.p("home/c.jsonl"),
            10,
            &[said("user"), said("assistant"), said("user")],
            0,
            false,
        )
        .unwrap();
    m.book
        .say(
            &ks[0],
            1,
            &w.p("home/d.jsonl"),
            10,
            &[said("user"), said("assistant")],
            0,
            false,
        )
        .unwrap();
    let mut pages = Obj::new();
    for (i, k) in ks.iter().enumerate() {
        pages.insert(
            k.clone(),
            json!({"id": k, "pinned": i == 1, "live": if i == 5 { "claude:other".to_string() } else { format!("claude:{i}") }}),
        );
    }
    pages.insert(
        "s-old".into(),
        json!({"id": "s-old", "pinned": false, "live": "claude:old"}),
    );
    *m.lasts.rows.lock().unwrap() = pages;
    let row = |i: usize, kept: &str, more: Value| {
        let mut s = obj(
            json!({"id": format!("claude:{i}"), "kept": kept, "state": "idle", "since": now - rest - 1.0}),
        );
        s.extend(obj(more));
        s
    };
    *m.rows.everyone.lock().unwrap() = vec![
        row(0, &ks[0], json!({})),
        row(1, &ks[1], json!({})),
        row(2, &ks[2], json!({"state": "working"})),
        row(3, &ks[3], json!({"starting": true})),
        row(4, &ks[4], json!({})),
        row(5, &ks[5], json!({})),
        row(6, &ks[6], json!({"since": now - rest + 1.0})),
        row(7, &ks[7], json!({})),
        row(8, "s-old", json!({"id": "claude:old"})),
        row(9, "", json!({})),
        // (its turn is over, and what it started would end with it)
        row(
            8,
            &ks[8],
            json!({"busy_back": true, "jobs": [{"id": "b1"}]}),
        ),
    ];
    // (a command left on for more than a day is no work going on, and would end with it all the same; so would one
    // that the deck's last look did not see yet)
    m.rows.everyone.lock().unwrap()[10].shift_remove("busy_back");
    *m.lasts.runs.lock().unwrap() = "claude:0".into();
    m.plans.plan_pass(now).unwrap();
    assert!(m.lasts.stopped.lock().unwrap().is_empty());
    m.lasts.runs.lock().unwrap().clear();
    m.rows.everyone.lock().unwrap()[10].remove("jobs");
    m.rows.everyone.lock().unwrap()[10].insert("busy_back".into(), true.into());
    m.plans.plan_pass(now).unwrap();
    assert_eq!(
        *m.lasts.stopped.lock().unwrap(),
        vec![(
            "claude:0".to_string(),
            Some(ks[0].clone()),
            "stopped".to_string()
        )]
    );
    // a pass that fails says so, and does nothing more that time (the loop's own words)
    *m.lasts.rest_fails.lock().unwrap() = true;
    *m.clock.lock().unwrap() = now + every;
    let asked_before = m.lasts.asked.lock().unwrap().len();
    assert_eq!(m.plans.plan_loop(), every.min(30.0));
    assert_eq!(
        m.rows.take(),
        vec![(
            "定时任务出错：RuntimeError('the record is locked')".to_string(),
            false
        )]
    );
    assert_eq!(m.lasts.asked.lock().unwrap().len(), asked_before);
}

/// Fixed in the second review: the setup commands run before an agent are looked at at every pass, whatever came of
/// the look for rest before them (its failure returned before they were); a failure of theirs holds up no plan, and is
/// the one the loop says when nothing failed before it.
#[test]
fn the_setup_commands_are_looked_at_at_every_pass_whatever_came_before() {
    let w = world();
    let app = w.folder("home/app");
    let t0 = sturnus_base::now();
    let m = made(&w, t0);
    let every = *plans::REST_EVERY;
    m.plans.plan_pass(t0).unwrap();
    assert_eq!(*m.lasts.setups.lock().unwrap(), [t0]);
    // (the look for rest, due a minute on, fails: the setups are looked at all the same, and the rest's failure said)
    *m.lasts.rest_fails.lock().unwrap() = true;
    let first = t0 + every.min(60.0);
    *m.clock.lock().unwrap() = first;
    assert_eq!(m.plans.plan_loop(), every.min(30.0));
    assert_eq!(*m.lasts.rested.lock().unwrap(), [Some(first)]);
    assert_eq!(*m.lasts.setups.lock().unwrap(), [t0, first]);
    assert_eq!(
        m.rows.take(),
        vec![(
            "定时任务出错：RuntimeError('the record is locked')".to_string(),
            false
        )]
    );
    // (the setups fail, nothing before them: what is due is started all the same, and the setups' failure is said)
    *m.lasts.rest_fails.lock().unwrap() = false;
    *m.lasts.setups_fail.lock().unwrap() = true;
    let due = m
        .book
        .plan_add(
            "Due",
            "y",
            "codex",
            &app,
            "hours 1",
            None,
            Some(first - 2.0 * 3600.0),
        )
        .unwrap();
    m.lasts
        .says
        .lock()
        .unwrap()
        .push_back(Says::Done(true, json!({"kept": "s-due", "msg": "Started"})));
    *m.clock.lock().unwrap() = first + 1.0;
    m.plans.plan_loop();
    assert_eq!(m.lasts.setups.lock().unwrap().len(), 3);
    assert_eq!(plan_of(&m, &due).unwrap()["runs"][0]["kept"], "s-due");
    assert_eq!(
        m.rows.take(),
        vec![(
            "定时任务出错：RuntimeError('the setups could not be read')".to_string(),
            false
        )]
    );
}

/// The add-ons' action and how the page is told: at once, whatever the action said.
#[test]
fn the_add_ons_are_acted_on_and_the_page_told_at_once() {
    let w = world();
    let m = made(&w, sturnus_base::now());
    assert!(m.rows.st("addons").is_null());
    assert_eq!(
        answer(
            m.plans
                .act("addon", &obj(json!({"addon": "nobody", "on": true})))
        ),
        (false, json!("没有这个插件"))
    );
    assert_eq!(
        (m.rows.st("addons"), *m.rows.changed.lock().unwrap()),
        (json!([]), 1)
    );
    sturnus_addons::add(&plans::addons_setup(&w.dir.join("share")), &source(&w))
        .unwrap()
        .unwrap();
    // (looked at again: the one put in since is read, asked how it stands, and shown)
    assert_eq!(
        answer(m.plans.act("addon", &obj(json!({"look": true})))),
        (true, json!(""))
    );
    let shown = m.rows.st("addons");
    assert_eq!(
        json!([
            shown[0]["id"],
            shown[0]["looked"],
            shown[0]["ready"],
            shown[0]["status"]["en"]
        ]),
        json!(["sample", true, false, "Not connected"])
    );
    assert_eq!(*m.rows.changed.lock().unwrap(), 2);
    use sturnus_deck::api::Plans as _;
    assert_eq!(m.plans.addons_view(), shown.as_array().unwrap().clone());
    // the add-ons' loop: one look, then the seconds to rest; what fails there is said on the page
    assert_eq!(m.plans.addons_step(), *sturnus_addons::TICK);
    assert!(m.rows.take().is_empty());
    let calls = std::fs::read_to_string(w.dir.join("keep/calls.jsonl")).unwrap();
    assert!(calls.lines().all(|l| l.contains("\"state\"")), "{calls}");
}

// ---------- the part as a plugin ----------

#[test]
fn the_plugin_puts_on_its_actions_and_takes_them_off() {
    use sturnus_deck::access::Access;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let app = w.folder("home/app");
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
    let (rows, lasts) = (Arc::new(Rows::default()), Arc::new(Lasts::default()));
    let book = Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap());
    let cfg = Arc::new(sturnus_deck::config::Config::load());
    let share = w.dir.join("share");
    let seen = lasts.clone();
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
        let (web_, book_, rows_, lasts_) = (web.clone(), book.clone(), rows.clone(), lasts.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone())?;
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::SESSIONS, Arc::new(rows_.clone() as Arc<dyn api::Sessions>))?;
            ctx.provide(api::KEPT, Arc::new(lasts_.clone() as Arc<dyn api::Kept>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null).unwrap().settled().await.unwrap();
        let part = plans::plugin(plans::Parts {
            clock: Arc::new(sturnus_base::now),
            share,
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let had = root.get::<Arc<dyn api::Plans>>(api::PLANS).unwrap();
        assert!(had.addons_view().is_empty());
        // what runs by the clock, through the web side
        let got = post(
            "plan",
            json!({"do": "add", "title": "Look", "prompt": "Look at it", "kind": "claude", "folder": app, "every": "weekdays 08:00"}),
        );
        let pid = got["id"].as_str().unwrap().to_string();
        assert_eq!(got["ok"], true);
        assert_eq!(
            post("plan", json!({"do": "run", "id": pid})),
            json!({"ok": true, "kept": "s-run", "msg": "Started"})
        );
        assert_eq!(
            post("plan", json!({"do": "every"})),
            json!({"ok": false, "msg": "不认识的操作 every"})
        );
        assert_eq!(rows.st("plans")[0]["runs"][0]["kept"], "s-run");
        // an add-on
        assert_eq!(
            post("addon", json!({"addon": "nobody", "on": true})),
            json!({"ok": false, "msg": "没有这个插件"})
        );
        assert_eq!(rows.st("addons"), json!([]));
        // gone with its plugin: its actions too
        fiber.dispose().await;
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            post("plan", json!({"do": "run", "id": pid})),
            json!({"ok": false, "msg": "不认识的操作 plan"})
        );
    }));
    // (the loops never got past their first rest: nothing was run by the clock)
    assert_eq!(seen.asked.lock().unwrap().len(), 1);
    assert!(seen.rested.lock().unwrap().is_empty());
}

// ---------- the same words gone through by the Python and by this ----------

const SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, re, sys, threading, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
K = S.K
root = sys.argv[2]
notes, asked, says = [], [], []


def new_session(b):
    """The sessions that last, as a stand-in: what it is asked is kept, it answers as the plan says, starts nothing."""
    asked.append(b)
    if not says:
        return True, {'msg': 'Started', 'kept': 's-run', 'marker': 'm-run'}
    s = says.pop(0)
    if 'raise' in s:
        raise RuntimeError(s['raise'])
    return s['ok'], s['r']


D = type('D', (), {n: S.Deck.__dict__[n] for n in ('plan_act', 'plan_run')})
d = D()
d.book = K.Book(os.path.join(root, 'state', 'sessions.db'))
d.lock, d.state = threading.Lock(), {}
d.note = lambda text, ok=True: notes.append([text, ok])
d.new_session = new_session
known = {}


def tags():
    """Every plan of the record not met before gets a name both sides give alike."""
    for p in sorted((x for x in d.book.plans() if x['id'] not in known), key=lambda x: x['title']):
        known[p['id']] = f'<P{sum(1 for v in known.values() if v.startswith("<P")) + 1}>'


def near(v, now):
    """A time that is now, or so many hours from now, said so (both sides read the clock at their own moment)."""
    if isinstance(v, dict):
        return {k: near(x, now) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [near(x, now) for x in v]
    if isinstance(v, (int, float)) and not isinstance(v, bool):
        if abs(v - now) < 3600:
            return 'now'
        for h in range(1, 25):
            if abs(v - now - h * 3600) < 120:
                return f'now+{h}h'
    return v


def said_of(r):
    text = json.dumps(near(r, time.time()))
    text = text.replace(json.dumps(root)[1:-1], '<R>')
    for real, tag in known.items():
        text = text.replace(real, tag)
    return json.loads(re.sub(r'\d\d-\d\d \d\d:\d\d', '<T>', text))  # (the time a run's title is given)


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
    elif do == 'says':
        says.extend(st['says'])
    elif do == 'plan_act':
        r = [d.plan_act(st['b']), d.state.get('plans'), notes[:], asked[:]]
        notes.clear(), asked.clear()
    elif do == 'plans':
        r = d.book.plans()
    else:
        raise SystemExit(f'no such step: {do}')
    tags()
    out.append(said_of(r))
sys.stdout.write(json.dumps(out))
"#;

fn plan_tags(book: &Book, known: &mut Vec<(String, String)>) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut new: Vec<Obj> = book
        .plans()
        .unwrap()
        .into_iter()
        .filter(|p| !known.iter().any(|(id, _)| *id == text(&p["id"])))
        .collect();
    new.sort_by_key(|p| text(&p["title"]));
    for p in new {
        let n = known.iter().filter(|(_, t)| t.starts_with("<P")).count() + 1;
        known.push((text(&p["id"]), format!("<P{n}>")));
    }
}

fn said_of(r: Value, root: &str, known: &[(String, String)]) -> Value {
    fn near(v: Value, now: f64) -> Value {
        match v {
            Value::Object(o) => {
                Value::Object(o.into_iter().map(|(k, x)| (k, near(x, now))).collect())
            }
            Value::Array(a) => Value::Array(a.into_iter().map(|x| near(x, now)).collect()),
            Value::Number(n) => {
                let x = n.as_f64().unwrap_or(f64::NAN);
                if (x - now).abs() < 3600.0 {
                    return "now".into();
                }
                match (1..25).find(|h| (x - now - f64::from(*h) * 3600.0).abs() < 120.0) {
                    Some(h) => format!("now+{h}h").into(),
                    None => Value::Number(n),
                }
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
    let text = regex::Regex::new(r"\d\d-\d\d \d\d:\d\d")
        .unwrap()
        .replace_all(&text, "<T>");
    py::loads(&text).unwrap()
}

fn step(m: &Made, st: &Value) -> Value {
    let s = |k: &str| st[k].as_str().unwrap_or_else(|| panic!("{k} of {st}"));
    match s("do") {
        "mkdir" => {
            std::fs::create_dir_all(s("p")).unwrap();
            Value::Null
        }
        "says" => {
            for x in st["says"].as_array().unwrap() {
                m.lasts
                    .says
                    .lock()
                    .unwrap()
                    .push_back(match x.get("raise") {
                        Some(text) => Says::Raise(text.as_str().unwrap().into()),
                        None => Says::Done(x["ok"].as_bool().unwrap(), x["r"].clone()),
                    });
            }
            Value::Null
        }
        "plan_act" => {
            let (ok, r) = answer(m.plans.plan_act(&obj(st["b"].clone())));
            let notes: Vec<Value> = m
                .rows
                .take()
                .into_iter()
                .map(|(t, ok)| json!([t, ok]))
                .collect();
            let asked: Vec<Obj> = m.lasts.asked.lock().unwrap().drain(..).collect();
            json!([[ok, r], m.rows.st("plans"), notes, asked])
        }
        "plans" => json!(m.book.plans().unwrap()),
        other => panic!("no such step: {other}"),
    }
}

fn both_sides(plan: Vec<Value>) {
    let held = p13::serial();
    let (_py_tmp, py_root) = p13::root("plans-py");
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
    let m = made(&w, sturnus_base::now());
    let root = w.dir.to_string_lossy().into_owned();
    let inside = |s: &str| {
        let text = py::dumps(&json!(s), true);
        text[1..text.len() - 1].to_string()
    };
    let mine: Value = py::loads(&plan_text.replace("<R>", &inside(&root))).unwrap();
    let (mut known, mut rust_side): (Vec<(String, String)>, Vec<Value>) = (vec![], vec![]);
    for st in mine.as_array().unwrap() {
        let mut text = py::dumps(st, true);
        for (real, tag) in &known {
            text = text.replace(tag, real);
        }
        let r = step(&m, &py::loads(&text).unwrap());
        plan_tags(&m.book, &mut known);
        rust_side.push(said_of(r, &root, &known));
    }
    // (a step with `fixed`, [what the Python answers, what this answers]: the answer, and nothing else of that step,
    // differs by decision; the Python's is checked to be what it was, then levelled)
    let mut py_side: Value = py::loads(&py_side).unwrap();
    for (i, st) in plan.iter().enumerate() {
        if let Some([was, now]) = st.get("fixed").and_then(Value::as_array).map(Vec::as_slice) {
            let said = &mut py_side[i][0][1];
            assert_eq!(
                said, was,
                "step {i}: the Python's answer is no longer the one levelled"
            );
            *said = now.clone();
        }
    }
    p13::same(&plan, &py::dumps(&py_side, true), &rust_side);
}

#[test]
fn what_runs_by_the_clock_as_the_python_s_does() {
    // (a time of day half a day off, and off the hour from now: the next one is the same moment for both sides,
    // whichever runs first)
    let t = py::localtime(sturnus_base::now() + 11.5 * 3600.0);
    let (daily, weekdays) = (
        format!("daily {:02}:{:02}", t.hour, t.min),
        format!(" weekdays {}:{:02} ", t.hour, t.min),
    );
    let add = |more: Value| {
        let mut b = obj(
            json!({"do": "add", "title": "Morning build", "prompt": "Look at the build", "kind": "codex", "folder": "<R>/home/app", "every": daily, "space": "w-1"}),
        );
        b.extend(obj(more));
        json!({"do": "plan_act", "b": b})
    };
    let act = |b: Value| json!({"do": "plan_act", "b": b});
    both_sides(vec![
        json!({"do": "mkdir", "p": "<R>/home/app"}),
        json!({"do": "mkdir", "p": "<R>/home/lib"}),
        // what cannot be
        add(json!({"folder": "~/nowhere"})),
        add(json!({"folder": "<R>/home/app/README"})),
        add(json!({"title": "  \u{1}\t "})),
        add(json!({"title": 0})),
        add(json!({"prompt": "   "})),
        add(json!({"every": "daily 25:00"})),
        add(json!({"every": "hours 0"})),
        add(json!({"kind": "vim"})),
        add(json!({"kind": null})),
        add(json!({"kind": ["codex"]})),
        // what can: by the day, on weekdays, every so many hours; with and without a workspace; the folder as the
        // person writes it; titles and words as the record keeps them
        add(json!({})),
        add(
            json!({"title": "  Nightly \u{7}tidy\n of notes ", "prompt": format!("  {}  ", "x".repeat(8100)), "kind": "claude", "folder": "~/lib/", "every": weekdays, "space": ""}),
        ),
        add(json!({"title": "Hourly", "every": "hours 12", "space": null, "kind": "claude"})),
        // (fixed in 0.45.1: an empty folder is refused, no longer the deck's own working folder; held by
        // `a_plan_with_no_folder_is_refused`)
        add(json!({"title": "Here"})),
        json!({"do": "plans"}),
        // switched off and on
        act(json!({"do": "set", "id": "<P1>", "on": false})),
        act(json!({"do": "set", "id": "<P1>", "on": "yes"})),
        act(json!({"do": "set", "id": "<P3>"})),
        // (fixed in 0.45.1: one that is gone is said gone; held by `a_plan_that_is_gone_is_said_gone_when_switched`)
        {
            let mut st = act(json!({"do": "set", "id": "p-none", "on": true}));
            st["fixed"] = json!(["要有名字，和要做的事", "没有这一项了"]);
            st
        },
        // run now: started; refused; failed; answered with data; with words where data was meant
        act(json!({"do": "run", "id": "<P1>"})),
        json!({"do": "says", "says": [
            {"ok": false, "r": "No terminal can be opened"},
            {"raise": "no such program"},
            {"ok": false, "r": {"ask": "which group", "n": 2}},
            {"ok": true, "r": {"msg": "Started", "kept": "s-two", "marker": "m-2", "more": 1}},
        ]}),
        act(json!({"do": "run", "id": "<P2>"})),
        act(json!({"do": "run", "id": "<P2>"})),
        act(json!({"do": "run", "id": "<P2>"})),
        act(json!({"do": "run", "id": "<P4>"})),
        act(json!({"do": "run", "id": "p-none"})),
        json!({"do": "plans"}),
        // deleted, and what is no word of this part's
        act(json!({"do": "delete", "id": "<P2>"})),
        act(json!({"do": "delete", "id": "p-none"})),
        act(json!({"do": "pause", "id": "<P1>"})),
        act(json!({"do": null})),
        act(json!({"do": ["run"]})),
        json!({"do": "plans"}),
    ]);
}

#[test]
fn review_switch_off_during_prior_launch() {
    let w = world();
    let t = sturnus_base::now();
    let m = made(&w, t);
    let app = w.folder("home/app");
    m.book
        .plan_add(
            "A",
            "first",
            "claude",
            &app,
            "hours 1",
            None,
            Some(t - 8000.0),
        )
        .unwrap();
    let second = m
        .book
        .plan_add(
            "B",
            "second",
            "claude",
            &app,
            "hours 1",
            None,
            Some(t - 7000.0),
        )
        .unwrap();
    let b = m.book.clone();
    *m.lasts.intercept.lock().unwrap() = Some(Box::new(move || {
        b.plan_set(&second, Some(false), None).unwrap();
    }));
    m.plans.plan_pass(t).unwrap();
    let asked = m.lasts.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
}
