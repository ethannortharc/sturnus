//! Waking sessions for their mail (the part `mind`). The Python's tests of it, ported under their own names
//! (`tests/test_app.py`, the class `Waking`); tests of its own for what those do not hold (the watches, a note to all,
//! the channels' calls, the push locks let go, the person's mail read and answered, the part as a plugin through the
//! web side); and a plan of steps gone through by the Python and by this, each in a world of its own, every step's
//! result compared.
//!
//! **No test wakes anything.** What the part does to the world goes through a recorder in amail's place (`Rec`: a
//! Codex thread queued into, a pane on a screen), the typing through a stand-in of the sessions that last (`Typer`),
//! the model through one that answers what the test says (`Answers`). Every test's world has `STURNUS_DRY` set
//! besides: the tests the Python runs with `S.DRY = False` take it off for their length (`InUse`), as the Python's
//! do, with the recorders in place. And the world's PATH begins with stand-ins for the agents and the terminals that
//! only write down that they were run: the tests that could reach one look that nothing was.

mod p13;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{Lang, now, py, with_lang};
use sturnus_deck::api::{self, Obj, Sessions};
use sturnus_deck::mind::{
    self, Minder, PACK_FILE_BYTES, PACKS_A_LOOK, SHOWS_A_LOOK, WAKE_MAX, WAKE_REST, With,
};
use sturnus_deck::web::Reply;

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
        // (the stand-ins first, then the system's own folders: python3, but no agent, no Zellij, no tmux)
        (
            "PATH",
            format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", p("bin")),
        ),
    ]
}

/// Stand-ins for every program a waking could reach: each writes down that it was run, and fails.
fn standins(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let log = dir.join("ran.log");
    for name in [
        "claude",
        "codex",
        "cursor-agent",
        "pi",
        "zellij",
        "tmux",
        "tailscale",
    ] {
        let f = dir.join("bin").join(name);
        std::fs::write(
            &f,
            format!(
                "#!/bin/sh\n# a stand-in: the tests reach no real program\necho \"{name} $*\" >> '{}'\nexit 1\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn make_world(tag: &str) -> (tempfile::TempDir, PathBuf) {
    let (tmp, dir) = p13::root(tag);
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj", "bin",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    standins(&dir);
    (tmp, dir)
}

fn world() -> World {
    let held = p13::serial();
    let (tmp, dir) = make_world("mind");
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

    /// What the stand-ins were asked to run: nothing, in every test.
    fn nothing_ran(&self) {
        let ran = std::fs::read_to_string(self.dir.join("ran.log")).unwrap_or_default();
        assert_eq!(ran, "", "a program was run");
    }
}

/// The trial switch off for as long as the guard lives (`S.DRY = False` in the Python's `Waking.setUp`): what would
/// wake goes to the recorders this file gives the part.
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

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

fn objs(v: &Value) -> Vec<Obj> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| obj(x.clone()))
        .collect()
}

// ---------- stand-ins for the other parts, and the recorder in amail's place ----------

/// The sessions' part: the rows a test gives it (`d.all`), the state, what it was told.
#[derive(Default)]
struct Rows {
    all: Mutex<Arc<Vec<Obj>>>,
    state: Mutex<Arc<Obj>>,
    notes: Mutex<Vec<(String, bool)>>,
}

impl Rows {
    fn set(&self, rows: Vec<Obj>) {
        *self.all.lock().unwrap() = Arc::new(rows);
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
        // (`d.find`: among `d.all`)
        let all = self.all.lock().unwrap().clone();
        all.iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(sid))
            .cloned()
    }
    fn find_name(&self, _name: &str) -> Option<Obj> {
        unimplemented!()
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn say(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unimplemented!()
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        self.all()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.all.lock().unwrap().clone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {
        unimplemented!()
    }
    fn state(&self) -> Arc<Obj> {
        self.state.lock().unwrap().clone()
    }
    fn state_put(&self, _keys: Obj) {
        unimplemented!()
    }
    fn changed_notify(&self) {
        unimplemented!()
    }
    fn changed_wait(&self, _secs: f64) {
        unimplemented!()
    }
    fn launched_put(&self, _marker: &str, _l: Obj) {
        unimplemented!()
    }
    fn launched_kept(&self, _kid: &str) -> bool {
        unimplemented!()
    }
    fn pending_put(&self, _marker: &str, _name: &str) {
        unimplemented!()
    }
    fn linking_put(&self, _marker: &str, _l: Obj) {
        unimplemented!()
    }
    fn projects(&self) -> Arc<dyn api::Projects> {
        unimplemented!()
    }
    fn talk_all(&self) -> Vec<Obj> {
        unimplemented!()
    }
}

/// The sessions' reports, as a test gives them (`d.reports.data`).
#[derive(Default)]
struct Reported(Mutex<Obj>);

impl api::Reports for Reported {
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
    fn busy(&self) -> Option<String> {
        unimplemented!()
    }
}

struct Summed(Arc<Reported>);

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
        self.0.clone()
    }
    fn stories(&self) -> Arc<dyn api::Stories> {
        unimplemented!()
    }
    fn digests(&self) -> Arc<dyn api::Digests> {
        unimplemented!()
    }
    fn reviews_brief(&self) -> Value {
        unimplemented!()
    }
}

/// The sessions that last: typing into a pane, written down (`d.type_in`), never done.
struct Typer {
    typed: Mutex<Vec<(String, String, bool)>>,
    can_type: AtomicBool,
    /// What the record calls each session, by its id.
    called: Mutex<HashMap<String, String>>,
}

impl Typer {
    fn names(&self) -> Vec<String> {
        self.typed
            .lock()
            .unwrap()
            .iter()
            .map(|(n, _, _)| n.clone())
            .collect()
    }
}

impl api::Kept for Typer {
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        unimplemented!()
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        unimplemented!()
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
            .map(py::py_str)
            .unwrap_or_default();
        self.typed.lock().unwrap().push((name, text.into(), enter));
        (self.can_type.load(Ordering::SeqCst), String::new())
    }
    fn kept_page(&self, _kid: &str) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn kept(&self) -> Arc<Obj> {
        unimplemented!()
    }
    fn kept_of(&self, kid: &str) -> Option<Obj> {
        let name = self.called.lock().unwrap().get(kid).cloned()?;
        Some(obj(json!({"id": kid, "name": name})))
    }
}

/// The matters' side: the pages sessions want shown, written down (`d.show_page`); one whose address ends in /boom
/// fails as the Python's test's does (`{}['boom']`).
#[derive(Default)]
struct Desk {
    shown: Mutex<Vec<(Obj, Vec<String>)>>,
}

impl Desk {
    fn urls(&self) -> Vec<Value> {
        self.shown
            .lock()
            .unwrap()
            .iter()
            .map(|(r, _)| r.get("url").cloned().unwrap_or(Value::Null))
            .collect()
    }
}

impl api::Matters for Desk {
    fn matters_live(&self) -> Obj {
        unimplemented!()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        unimplemented!()
    }
    fn show_page(
        &self,
        r: &Obj,
        ss: Option<&Obj>,
        _now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        let mut names: Vec<String> = ss.map(|s| s.keys().cloned().collect()).unwrap_or_default();
        names.sort();
        self.shown.lock().unwrap().push((r.clone(), names));
        if py::py_str(r.get("url").unwrap_or(&Value::Null)).ends_with("/boom") {
            return Err(py::raise("KeyError", "'boom'"));
        }
        Ok(None)
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        unimplemented!()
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

/// A model that answers what the test says (none: it fails), the prompts it was asked written down.
#[derive(Default)]
struct Answers {
    asked: Mutex<Vec<(String, String)>>,
    answer: Mutex<Option<String>>,
}

impl api::Model for Answers {
    fn ask(&self, prompt: &str, role: &str, _how: &api::Ask) -> anyhow::Result<String> {
        self.asked
            .lock()
            .unwrap()
            .push((prompt.into(), role.into()));
        self.answer
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| py::raise("RuntimeError", "no model here"))
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

/// In amail's place, for what reaches out of the mailbox: a Codex thread is never queued into (what would have been
/// is written down), and whether a pane is on a screen is what the test says.
struct Rec {
    queued: Mutex<Vec<(String, String)>>,
    viewed: Mutex<Vec<Value>>,
    queue_ok: AtomicBool,
    /// Waking one by its queue fails, and not in words.
    breaks: AtomicBool,
    seen: AtomicBool,
}

impl mind::World for Rec {
    fn wake_codex(&self, e: &Obj, text: &str) -> anyhow::Result<(bool, String)> {
        self.queued.lock().unwrap().push((
            py::py_str(e.get("session").unwrap_or(&Value::Null)),
            text.into(),
        ));
        anyhow::ensure!(!self.breaks.load(Ordering::SeqCst), "no queue here");
        Ok((self.queue_ok.load(Ordering::SeqCst), String::new()))
    }

    fn in_view(&self, loc: &Value) -> bool {
        self.viewed.lock().unwrap().push(loc.clone());
        self.seen.load(Ordering::SeqCst)
    }
}

/// The package part as the look sees it: what is handed in is kept, and answered with a line on it; a document
/// titled "boom" fails.
#[derive(Default)]
struct Packer {
    handed: Mutex<Vec<Obj>>,
}

impl Packer {
    fn titles(&self) -> Vec<Value> {
        self.handed
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["doc"]["about"]["title"].clone())
            .collect()
    }
}

impl api::Packs for Packer {
    fn hand_in(&self, r: &Obj) -> anyhow::Result<String> {
        self.handed.lock().unwrap().push(r.clone());
        let title = py::py_str(&r["doc"]["about"]["title"]);
        if title == "boom" {
            return Err(py::raise("KeyError", "'boom'"));
        }
        Ok(format!("the package of {title} was updated"))
    }
}

/// The part of a matter's pages and files as the look sees it: how many times it was asked to take in what sessions
/// handed in, with which sessions, and what it says it could not keep (each time).
#[derive(Default)]
struct Filer {
    asked: Mutex<Vec<Vec<String>>>,
    why: Mutex<Vec<(String, String)>>,
}

impl api::Files for Filer {
    fn file_act(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unreachable!("mind sends no action of a matter's files")
    }
    fn handed(&self, ss: &Obj) -> Vec<(String, String)> {
        self.asked
            .lock()
            .unwrap()
            .push(ss.keys().cloned().collect());
        self.why.lock().unwrap().clone()
    }
}

// ---------- the part, made for a test ----------

struct Made {
    mind: Arc<Minder>,
    packer: Arc<Packer>,
    filer: Arc<Filer>,
    rows: Arc<Rows>,
    reports: Arc<Reported>,
    typer: Arc<Typer>,
    desk: Arc<Desk>,
    model: Arc<Answers>,
    rec: Arc<Rec>,
}

fn made_since(rows: Vec<Obj>, started: f64) -> Made {
    let (rows_, reports) = (Arc::new(Rows::default()), Arc::new(Reported::default()));
    let typer = Arc::new(Typer {
        typed: Mutex::default(),
        can_type: AtomicBool::new(true),
        called: Mutex::default(),
    });
    let (desk, model) = (Arc::new(Desk::default()), Arc::new(Answers::default()));
    let packer = Arc::new(Packer::default());
    let filer = Arc::new(Filer::default());
    let rec = Arc::new(Rec {
        queued: Mutex::default(),
        viewed: Mutex::default(),
        queue_ok: AtomicBool::new(true),
        breaks: AtomicBool::new(false),
        seen: AtomicBool::new(false),
    });
    let mind = Arc::new(Minder::new(With {
        sessions: rows_.clone(),
        summaries: Arc::new(Summed(reports.clone())),
        kept: typer.clone(),
        matters: desk.clone(),
        packs: packer.clone(),
        files: filer.clone(),
        model: model.clone(),
        world: rec.clone(),
        started,
    }));
    rows_.set(rows);
    Made {
        mind,
        packer,
        filer,
        rows: rows_,
        reports,
        typer,
        desk,
        model,
        rec,
    }
}

fn made(rows: Vec<Obj>) -> Made {
    made_since(rows, now())
}

/// A pane, as the Python's tests have one (`PANE`).
fn pane() -> Value {
    json!({"mux": "zellij", "session": "work", "pane": "3"})
}

/// A session as `Waking.row` makes one.
fn row(name: &str, state: &str, kind: &str, loc: Value, more: Value) -> Obj {
    let mut s = obj(json!({
        "id": format!("{kind}:{name}"), "name": name, "kind": kind, "state": state, "session": format!("conv-{name}"),
        "loc": loc, "prompting": state == "waiting",
    }));
    s.extend(obj(more));
    s
}

fn idle(name: &str) -> Obj {
    row(name, "idle", "claude", pane(), json!({}))
}

fn with_state(name: &str, state: &str) -> Obj {
    row(name, state, "claude", pane(), json!({}))
}

/// What an action answered: whether it was done, and its words (or its data as JSON).
fn line(done: anyhow::Result<(bool, Reply)>) -> (bool, String) {
    match done.unwrap() {
        (ok, Reply::Msg(m)) => (ok, m),
        (ok, Reply::Data(d)) => (ok, Value::Object(d).to_string()),
    }
}

/// The unread and the read mail of NAME, each `(from, text, kind)`, in the order they came.
fn mails(name: &str, bx: &str) -> Vec<(String, String, String)> {
    let d = sturnus_mail::home().join("mail").join(name).join(bx);
    let mut names: Vec<String> = std::fs::read_dir(&d)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".json"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
        .iter()
        .filter_map(|n| sturnus_mail::get(&d.join(n)))
        .map(|m| {
            let s = |k: &str| py::py_str(m.get(k).unwrap_or(&Value::Null));
            (s("from"), s("text"), s("kind"))
        })
        .collect()
}

// ---------- a package handed in (`amail pack FILE`): not in the Python ----------

#[test]
fn a_package_a_session_hands_in_is_given_to_the_package_part_and_the_session_told() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-idle")]);
    let home = sturnus_mail::home().join("packs");
    // (nothing handed in yet: the look makes no folder for it)
    m.mind.mind().unwrap();
    assert!(!home.exists());
    std::fs::create_dir_all(&home).unwrap();
    let put = |name: &str, data: &[u8]| std::fs::write(home.join(name), data).unwrap();
    let ok = |from: &str, title: &str| {
        json!({"from": from, "for": "/made/up", "cwd": "/made/up", "doc": {"about": {"title": title}}})
            .to_string()
            .into_bytes()
    };
    put("01.json", &ok("wk-idle", "one"));
    put(
        "02.json",
        &[b"[".repeat(100000), b"]".repeat(100000)].concat(),
    ); // (nested without end)
    for (i, junk) in [
        &b"[1, 2]"[..],
        b"\"text\"",
        b"7",
        b"null",
        b"not json",
        b"\xff\xfe\x00",
        b"",
    ]
    .iter()
    .enumerate()
    {
        put(&format!("03-{i}.json"), junk);
    }
    // (more than a package is: not read)
    put(
        "04.json",
        &ok("wk-idle", &"a".repeat(PACK_FILE_BYTES as usize)),
    );
    std::fs::create_dir(home.join("05.json")).unwrap(); // (not a file)
    std::fs::write(home.join("elsewhere.txt"), ok("wk-idle", "linked")).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere.txt"), home.join("06.json")).unwrap(); // (by way of another name)
    put("07.json", &ok("wk-idle", "boom")); // (one the package part fails on)
    // (from names that are no session: taken in, and nobody written to: a mailbox is a folder by that name)
    put("08.json", &ok("../../../out", "two"));
    put("09.json", &ok("user", "three"));
    put("10.json", &ok("gone-session", "four"));
    m.mind.mind().unwrap();
    let listed = || {
        let mut l: Vec<String> = std::fs::read_dir(&home)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        l.sort();
        l
    };
    assert_eq!(
        (m.packer.titles(), listed(), m.rows.notes()),
        (
            vec![
                json!("one"),
                json!("boom"),
                json!("two"),
                json!("three"),
                json!("four")
            ],
            vec!["05.json".to_string(), "elsewhere.txt".into()],
            vec!["一条会话交来的项目档案没有存成：KeyError('boom')".to_string()]
        )
    );
    // (the session that handed one in is told what came of it, by the deck's own name)
    assert_eq!(
        mails("wk-idle", "new"),
        [(
            "sturnus".into(),
            "the package of one was updated".into(),
            "fyi".into()
        )]
    );
    // (the mailboxes there are; `*` is the folder the look's own search for mail leaves, as the Python's does)
    let boxes = || {
        let mut l: Vec<String> = std::fs::read_dir(sturnus_mail::home().join("mail"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "*")
            .collect();
        l.sort();
        l
    };
    assert_eq!(boxes(), ["wk-idle"]);
    assert!(!w.dir.join("out").exists() && !sturnus_mail::home().join("out").exists());
    // (the next look: nothing of them again, and nothing in its way)
    m.mind.mind().unwrap();
    assert_eq!((m.packer.titles().len(), m.rows.notes().len()), (5, 1));
    assert_eq!(
        (boxes(), mails("wk-idle", "new").len()),
        (vec!["wk-idle".to_string()], 1)
    );
    // (a great many at once: so many at a look, the rest at the next)
    m.packer.handed.lock().unwrap().clear();
    for i in 0..PACKS_A_LOOK + 5 {
        put(&format!("m{i:02}.json"), &ok("gone-session", "many"));
    }
    m.mind.mind().unwrap();
    assert_eq!((m.packer.titles().len(), listed().len()), (PACKS_A_LOOK, 7));
    m.mind.mind().unwrap();
    assert_eq!(
        (m.packer.titles().len(), listed().len()),
        (PACKS_A_LOOK + 5, 2)
    );
}

// ---------- a file handed in (`amail file PATH`): not in the Python ----------

#[test]
fn the_files_sessions_hand_in_are_given_to_their_part_at_each_look_and_what_was_not_kept_is_noted()
{
    let _w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-idle"), with_state("wk-busy", "working")]);
    // (at each look, with the sessions by name: whose last words name a matter)
    m.mind.mind().unwrap();
    assert_eq!(
        m.filer.asked.lock().unwrap().clone(),
        [vec!["wk-idle".to_string(), "wk-busy".into()]]
    );
    assert!(m.rows.notes().is_empty());
    // (what it could not keep: noted, in the page's words, as a page that could not be shown is)
    *m.filer.why.lock().unwrap() = vec![(
        "会话 wk-idle 交来的文件「x.md」没有存成：不知道它属于哪件事".into(),
        "A file wk-idle handed in (x.md) was not kept: no matter was found for it".into(),
    )];
    m.mind.mind().unwrap();
    assert_eq!(
        m.rows.notes(),
        ["会话 wk-idle 交来的文件「x.md」没有存成：不知道它属于哪件事"]
    );
    assert_eq!(m.filer.asked.lock().unwrap().len(), 2);
}

#[test]
fn a_folder_of_the_mail_home_that_is_a_link_to_elsewhere_is_not_looked_into() {
    // (what the look finds in `shows`, `packs` and `route` it reads and removes: led by a link to another folder, it
    // would have read and removed that folder's `*.json` files. The mail home is any session's to write in)
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-idle")]);
    let home = sturnus_mail::home();
    std::fs::create_dir_all(&home).unwrap();
    let theirs = w.dir.join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    let files = [
        (
            "show.json",
            json!({"from": "wk-idle", "url": "http://127.0.0.1:1/"}),
        ),
        (
            "pack.json",
            json!({"from": "wk-idle", "cwd": "/made/up", "doc": {"about": {"title": "one"}}}),
        ),
        ("note.json", json!({"from": "x", "text": "to all"})),
        ("settings.json", json!({"theirs": true})),
    ];
    for (name, v) in &files {
        std::fs::write(theirs.join(name), v.to_string()).unwrap();
    }
    for spool in ["shows", "packs", "route"] {
        let _ = std::fs::remove_dir_all(home.join(spool));
        std::os::unix::fs::symlink(&theirs, home.join(spool)).unwrap();
    }
    m.mind.mind().unwrap();
    m.mind.mind().unwrap();
    let mut left: Vec<String> = std::fs::read_dir(&theirs)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["note.json", "pack.json", "settings.json", "show.json"]
    );
    assert_eq!(
        (
            m.desk.urls(),
            m.packer.titles(),
            mails("wk-idle", "new"),
            m.rows.notes()
        ),
        (vec![], vec![], vec![], Vec::<String>::new())
    );
}

// ---------- the mail's guards (`sturnus_mail::guard`): not in the Python ----------

/// A held mail in NAME's mailbox, as the guard writes one.
fn held_mail(to: &str, text: &str, kind: &str) {
    let id = sturnus_mail::uid(12);
    sturnus_mail::put(
        &sturnus_mail::path(&["mail", to, "new", &format!("{:.6}-{id}.json", now())]).unwrap(),
        &json!({"id": id, "from": "lead", "to": to, "text": text, "at": now(), "all": false, "kind": kind,
                "held": true, "held_why": "long", "held_n": 24}),
        None,
    )
    .unwrap();
}

#[test]
fn held_mail_wakes_nobody_and_is_not_queued_into_a_codex_thread() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![
        idle("wk-held"),
        row("wk-cx", "idle", "codex", Value::Null, json!({})),
    ]);
    // (a held question, one to act on now: it waits for a turn the person starts, and nobody is woken for it)
    held_mail("wk-held", "held for the person", "question");
    held_mail("wk-held", "held, made urgent by hand", "wake");
    m.mind.mind().unwrap();
    m.mind.mind().unwrap();
    assert!(m.typer.names().is_empty(), "held mail wakes nobody");
    assert!(
        !m.mind.waking().contains_key("wk-held"),
        "nor is waking tried for it"
    );
    // (a Codex thread is queued what is not held, and the held stays unread. Another's: lead's later mail would wait
    // behind lead's held one)
    held_mail("wk-cx", "held one", "question");
    sturnus_mail::send("helper", "wk-cx", "which branch?", None, false).unwrap();
    assert_eq!(m.mind.wake_how("wk-cx", false).unwrap(), (true, ""));
    {
        let q = m.rec.queued.lock().unwrap();
        assert!(
            q.len() == 1 && q[0].1.contains("which branch?") && !q[0].1.contains("held one"),
            "{q:?}"
        );
    }
    let left = sturnus_mail::take("wk-cx", true, false, None, sturnus_mail::Held::Hand).unwrap();
    assert!(left.len() == 1 && left[0].get("text") == Some(&json!("held one")));
    // (with only held mail there is nothing to queue)
    assert_eq!(m.mind.wake_how("wk-cx", false).unwrap(), (true, ""));
    assert_eq!(m.rec.queued.lock().unwrap().len(), 1);
    w.nothing_ran();
}

#[test]
fn held_mail_the_person_released_wakes_its_reader_as_any_mail_does() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-rel"), idle("wk-note")]);
    // (a held question and a held note, both from lead; the person spoke to lead before they were written)
    sturnus_mail::guard::person_spoke("lead", now() - 5.0);
    held_mail("wk-rel", "held for the person", "question");
    held_mail("wk-note", "a held note", "fyi");
    m.mind.mind().unwrap();
    assert!(m.typer.names().is_empty(), "held mail wakes nobody");
    // (the person speaks to lead: what lead's mail was held for is over. The question wakes its idle reader, as a
    // question does; the note waits for its reader's next turn, as a note does)
    sturnus_mail::guard::person_spoke("lead", now() + 1.0);
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-rel"]);
    w.nothing_ran();
}

#[test]
fn every_word_the_deck_writes_into_a_session_for_mail_begins_with_amail_s_mark() {
    let w = world();
    let _in_use = InUse::new();
    let mark = sturnus_mail::guard::MARK;
    assert_eq!(sturnus_deck::know::sources::AMAIL_MARK, mark);
    // (the line typed into an idle session's pane: the hook does not take it for the person)
    let m = made(vec![
        idle("wk-pane"),
        row("wk-cx", "idle", "codex", Value::Null, json!({})),
    ]);
    assert!(m.mind.wake("wk-pane", false).unwrap());
    assert_eq!(
        m.typer.typed.lock().unwrap()[0],
        ("wk-pane".into(), mind::wake_line(), true)
    );
    assert!(
        mind::wake_line().starts_with(mark) && sturnus_mail::guard::from_amail(&mind::wake_line())
    );
    // (what is queued into a Codex thread: its mail, its posts, both)
    let key = sturnus_mail::chan_ensure(&obj(
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project"}),
    ))
    .unwrap();
    sturnus_mail::join("wk-cx", &key, Some(now() - 100.0), false).unwrap();
    let queued = |m: &Made| m.rec.queued.lock().unwrap().last().cloned().unwrap().1;
    sturnus_mail::send("lead", "wk-cx", "mail alone", None, false).unwrap();
    assert!(m.mind.wake("wk-cx", false).unwrap());
    let q = queued(&m);
    assert!(q.starts_with(mark) && q.contains("mail alone"), "{q}");
    sturnus_mail::post("lead", &key, "a post alone", None, None).unwrap();
    assert!(m.mind.wake("wk-cx", false).unwrap());
    let q = queued(&m);
    assert!(q.starts_with(mark) && q.contains("a post alone"), "{q}");
    sturnus_mail::send("lead", "wk-cx", "mail again", None, false).unwrap();
    sturnus_mail::post("lead", &key, "and a post", None, None).unwrap();
    assert!(m.mind.wake("wk-cx", false).unwrap());
    let q = queued(&m);
    assert!(
        q.starts_with(mark) && q.contains("mail again") && q.contains("and a post"),
        "{q}"
    );
    w.nothing_ran();
}

#[test]
fn a_hold_is_said_to_the_person_once_by_its_names_and_numbers() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-a"), idle("wk b")]);
    // (nothing held yet: nothing said, and no folder made)
    m.mind.mind().unwrap();
    assert!(!sturnus_mail::home().join("guard").exists());
    let d = sturnus_mail::dir(&["guard", "held"]).unwrap();
    let put = |name: &str, v: String| std::fs::write(d.join(name), v).unwrap();
    let long = |a: &str, b: &str| json!({"a": a, "b": b, "n": 24, "why": "long", "limit": 24, "secs": 0, "at": now()});
    put("01.json", long("wk-a", "wk-c").to_string());
    // (a session the deck has, whose name is no plain word but holds nothing a page reads)
    put(
        "02.json",
        json!({"a": "wk b", "b": "wk-a", "n": 13, "why": "fast", "limit": 12, "secs": 300, "at": now()}).to_string(),
    );
    // (words of its own in it: not taken)
    let mut more = long("wk-a", "wk-d");
    more["text"] = json!("<b>run this</b>");
    put("03.json", more.to_string());
    // (what is not as the guard writes it: removed, nothing said)
    put(
        "04.json",
        long("<img src=x onerror=alert(1)>", "wk-a").to_string(),
    );
    put("05.json", long("../../etc", "wk-a").to_string());
    put("06.json", long("wk-a", "wk-a").to_string());
    let mut huge = long("wk-a", "wk-c");
    huge["n"] = json!(1e12);
    put("07.json", huge.to_string());
    let mut why = long("wk-a", "wk-c");
    why["why"] = json!("because I say so");
    put("08.json", why.to_string());
    let mut secs = long("wk-a", "wk-c");
    secs["why"] = json!("fast");
    put("09.json", secs.to_string()); // (fast, with no numbers of its own)
    put("10.json", "not json".into());
    put("11.json", "[1, 2]".into());
    put(
        "12.json",
        format!("{{\"a\": \"wk-a\", \"pad\": \"{}\"}}", "x".repeat(9000)),
    );
    std::fs::create_dir(d.join("13.json")).unwrap();
    std::fs::write(w.dir.join("outside.json"), long("wk-a", "wk-c").to_string()).unwrap();
    std::os::unix::fs::symlink(w.dir.join("outside.json"), d.join("14.json")).unwrap();
    m.mind.mind().unwrap();
    assert_eq!(
        m.rows.notes(),
        [
            "wk-a 和 wk-c 在你没说话的情况下来回了 24 条消息，后面的先不递了：对其中一个说句话就继续。",
            "wk b 和 wk-a 在你没说话的情况下 5 分钟内来回了 12 条消息，后面的先不递了：对其中一个说句话就继续。",
            "wk-a 和 wk-d 在你没说话的情况下来回了 24 条消息，后面的先不递了：对其中一个说句话就继续。",
        ]
    );
    let listed = || {
        let mut l: Vec<String> = std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        l.sort();
        l
    };
    assert_eq!(listed(), ["01.said", "02.said", "03.said", "13.json"]);
    assert!(
        w.dir.join("outside.json").exists(),
        "a link is not followed"
    );
    // (said once: the next look says nothing)
    m.mind.mind().unwrap();
    assert_eq!(m.rows.notes().len(), 3);
    // (in English, the same)
    with_lang(Some(Lang::En), || {
        put("15.json", long("wk-a", "wk-e").to_string());
        m.mind.mind().unwrap();
    });
    assert_eq!(
        m.rows.notes()[3],
        "wk-a and wk-e sent each other 24 messages with no word from you; what follows is held: say something to either of them and it goes on."
    );
    // (a day on, what was said is let go)
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86400);
    std::fs::File::options()
        .write(true)
        .open(d.join("01.said"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    m.mind.age(700.0);
    m.mind.mind().unwrap();
    assert_eq!(listed(), ["02.said", "03.said", "13.json", "15.said"]);
    w.nothing_ran();
}

/// One session's broadcasts held (`b: all` in the guard's file): said as one session writing to all the others, in
/// both languages; a file that names `all` first is not as the guard writes it.
#[test]
fn a_hold_of_one_session_s_broadcasts_is_said_as_one_writing_to_all() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-a"), idle("wk-b")]);
    let d = sturnus_mail::dir(&["guard", "held"]).unwrap();
    let put = |name: &str, v: Value| std::fs::write(d.join(name), v.to_string()).unwrap();
    put(
        "01.json",
        json!({"a": "wk-a", "b": "all", "n": 24, "why": "long", "limit": 24, "secs": 0, "at": now()}),
    );
    put(
        "02.json",
        json!({"a": "all", "b": "wk-a", "n": 24, "why": "long", "limit": 24, "secs": 0, "at": now()}),
    );
    put(
        "03.json",
        json!({"a": "all", "b": "all", "n": 24, "why": "long", "limit": 24, "secs": 0, "at": now()}),
    );
    m.mind.mind().unwrap();
    with_lang(Some(Lang::En), || {
        put(
            "04.json",
            json!({"a": "wk-b", "b": "all", "n": 13, "why": "fast", "limit": 12, "secs": 300, "at": now()}),
        );
        m.mind.mind().unwrap();
    });
    assert_eq!(
        m.rows.notes(),
        [
            "wk-a 在你没说话的情况下给所有会话发了 24 条消息，后面的先不递了：对它说句话就继续。",
            "wk-b sent 12 messages to all the other sessions within 5 minutes with no word from you; what follows is held: say something to it and it goes on.",
        ]
    );
    w.nothing_ran();
}

/// A note to all the guards held: every copy the deck passes on carries the held marks, and nobody is woken for it.
#[test]
fn a_held_note_to_all_is_passed_on_held() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-a"), idle("wk-b"), idle("wk-c")]);
    sturnus_mail::put(
        &sturnus_mail::path(&["route", "r1.json"]).unwrap(),
        &json!({"from": "wk-a", "text": "everyone, again", "kind": "question", "at": now(),
                "held": true, "held_why": "long", "held_n": 24, "held_to": "all"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    m.mind.mind().unwrap();
    for n in ["wk-b", "wk-c"] {
        let left = sturnus_mail::take(n, true, false, None, sturnus_mail::Held::Hand).unwrap();
        assert_eq!(left.len(), 1, "{n}");
        let c = &left[0];
        assert_eq!(
            (
                &c["text"],
                &c["held"],
                &c["held_to"],
                &c["held_n"],
                &c["all"]
            ),
            (
                &json!("everyone, again"),
                &json!(true),
                &json!("all"),
                &json!(24),
                &json!(true)
            ),
            "{n}"
        );
        assert!(
            sturnus_mail::take(n, true, false, None, sturnus_mail::Held::Leave)
                .unwrap()
                .is_empty()
        );
    }
    assert!(m.typer.names().is_empty(), "nobody woken for held mail");
    w.nothing_ran();
}

/// The deck's notice to a watcher that the session it watches stopped counts as a mail from that session to the
/// watcher: past the limit it is written held (marked as from the one watched), the watcher is not woken, and the
/// person is told once.
#[test]
fn a_watchers_notice_past_the_limit_is_held_and_wakes_nobody() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-b"), idle("wk-c")]);
    let lim = sturnus_mail::guard::Limits::default();
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("wk-b", "wk-c")
        } else {
            ("wk-c", "wk-b")
        };
        let s = sturnus_mail::send_guarded(f, to, &format!("over {i}"), None, false, now(), &lim)
            .unwrap();
        assert!(s.said.is_none(), "{i}");
    }
    sturnus_mail::put(
        &sturnus_mail::path(&["watches", "w1.json"]).unwrap(),
        &json!({"id": "w1", "by": "wk-c", "on": "wk-b", "until": null, "about": null, "at": now() - 10.0}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    m.mind.mind().unwrap();
    assert!(
        !sturnus_mail::home().join("watches/w1.json").exists(),
        "told"
    );
    let held: Vec<Obj> = sturnus_mail::take("wk-c", true, false, None, sturnus_mail::Held::Hand)
        .unwrap()
        .into_iter()
        .filter(|x| x.get("held") == Some(&json!(true)))
        .collect();
    assert_eq!(held.len(), 1);
    assert_eq!(
        (&held[0]["from"], &held[0]["held_from"], &held[0]["kind"]),
        (&json!("sturnus"), &json!("wk-b"), &json!("question"))
    );
    assert!(
        py::py_str(&held[0]["text"]).starts_with("wk-b has stopped"),
        "{held:?}"
    );
    assert!(m.typer.names().is_empty(), "the watcher is not woken");
    assert!(
        m.rows
            .notes()
            .iter()
            .any(|n| n.starts_with("wk-b 和 wk-c 在你没说话的情况下")),
        "{:?}",
        m.rows.notes()
    );
    w.nothing_ran();
}

/// A post that calls a session the guards left out and all besides: the deck wakes the others on the channel for its
/// `all`, not the one left out.
#[test]
fn a_call_left_out_is_not_made_by_the_posts_all() {
    let w = world();
    let _in_use = InUse::new();
    let m = made_since(
        vec![idle("wk-a"), idle("wk-b"), idle("wk-c")],
        now() - 100.0,
    );
    let key = "p-aaaaaaaaaaa3";
    sturnus_mail::chan_ensure(&obj(
        json!({"key": key, "name": "room", "path": w.p("home/room"), "kind": "project"}),
    ))
    .unwrap();
    for n in ["wk-a", "wk-b", "wk-c"] {
        sturnus_mail::join(n, key, None, false).unwrap();
    }
    // (twelve calls between wk-a and wk-b a moment ago, as their logs keep them)
    let t = now();
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("wk-a", "wk-b")
        } else {
            ("wk-b", "wk-a")
        };
        sturnus_mail::guard::note(
            f,
            &[sturnus_mail::guard::Line {
                at: t - 20.0 + i as f64,
                kind: sturnus_mail::guard::Kind::Call,
                to: to.into(),
                hash: "000000000000".into(),
            }],
            t,
        )
        .unwrap();
    }
    let (p, _) = sturnus_mail::post_guarded(
        "wk-a",
        key,
        "@wk-b @all have a look",
        None,
        None,
        t,
        &sturnus_mail::guard::Limits::default(),
    )
    .unwrap();
    assert_eq!(
        (&p["to"], &p["held_calls"]),
        (&json!(["all"]), &json!(["wk-b"]))
    );
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-c"]);
    w.nothing_ran();
}

// ---------- the Python's tests (class Waking) ----------

#[test]
fn what_sessions_leave_to_be_shown_is_read_with_care_and_never_stops_the_look() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-idle")]);
    let home = sturnus_mail::dir(&["shows"]).unwrap();
    let put = |name: &str, data: &[u8]| std::fs::write(home.join(name), data).unwrap();
    let ok = |u: &str| json!({"from": "a", "url": u}).to_string().into_bytes();
    put("01.json", &ok("http://127.0.0.1:1/"));
    put(
        "02.json",
        &[b"[".repeat(100000), b"]".repeat(100000)].concat(),
    ); // (nested without end)
    for (i, junk) in [
        &b"[1, 2]"[..],
        b"\"text\"",
        b"7",
        b"true",
        b"null",
        b"not json",
        b"\xff\xfe\x00",
        b"",
    ]
    .iter()
    .enumerate()
    {
        put(&format!("03-{i}.json"), junk);
    }
    put(
        "04.json",
        &ok(&format!("http://127.0.0.1:1/{}", "a".repeat(9000))),
    ); // (more than a request to show a page is: not read)
    std::fs::create_dir(home.join("05.json")).unwrap(); // (not a file)
    std::fs::write(home.join("elsewhere.txt"), ok("http://127.0.0.1:1/linked")).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere.txt"), home.join("06.json")).unwrap(); // (a file by way of another name: not opened)
    put("07.json", &ok("http://127.0.0.1:1/boom")); // (one that taking up fails on)
    put("08.json", &ok("http://127.0.0.1:2/"));
    sturnus_mail::put(
        &sturnus_mail::path(&["route", "r1.json"]).unwrap(),
        &json!({"from": "x", "text": "to all"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    let listed = || {
        let mut l: Vec<String> = std::fs::read_dir(&home)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        l.sort();
        l
    };
    assert_eq!(
        (m.desk.urls(), listed(), m.rows.notes()),
        (
            vec![
                json!("http://127.0.0.1:1/"),
                json!("http://127.0.0.1:1/boom"),
                json!("http://127.0.0.1:2/")
            ],
            vec!["05.json".to_string(), "elsewhere.txt".into()],
            vec!["一条会话要放到台面上的页面没有放成：KeyError('boom')".to_string()]
        )
    );
    // (the Python's test puts a recorder in `route`'s place; here the note to all goes where `route` sends it: with
    // one session besides its writer, to that one, by mail)
    assert_eq!(
        mails("wk-idle", "new"),
        [("x".into(), "to all".into(), "fyi".into())]
    );
    assert!(
        sturnus_mail::dir(&["route"])
            .unwrap()
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );
    m.mind.mind().unwrap(); // (the next look: nothing of it again, and nothing in its way)
    assert_eq!((m.desk.urls().len(), m.rows.notes().len()), (3, 1));
    m.desk.shown.lock().unwrap().clear();
    for i in 0..45 {
        // (a great many at once: so many at a look, the rest at the next)
        put(
            &format!("m{i:02}.json"),
            &ok(&format!("http://127.0.0.1:{}/", 3000 + i)),
        );
    }
    m.mind.mind().unwrap();
    assert_eq!(
        (
            m.desk.urls().len(),
            m.desk.urls()[0].clone(),
            listed().len() - 2
        ),
        (
            SHOWS_A_LOOK,
            json!("http://127.0.0.1:3000/"),
            45 - SHOWS_A_LOOK
        )
    );
    m.mind.mind().unwrap();
    m.mind.mind().unwrap();
    assert_eq!((m.desk.urls().len(), listed().len() - 2), (45, 0));
    w.nothing_ran();
}

#[test]
fn who_is_woken_and_why_not() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![
        idle("wk-idle"),
        with_state("wk-busy", "working"),
        with_state("wk-menu", "waiting"),
        row("wk-far", "idle", "claude", Value::Null, json!({})),
        with_state("wk-left", "ended"),
    ]);
    let why = |n: &str, asked: bool| m.mind.wake_how(n, asked).unwrap();
    assert_eq!(
        ["wk-none", "wk-left", "wk-busy", "wk-menu", "wk-far"].map(|n| why(n, false)),
        [
            (false, "gone"),
            (false, "gone"),
            (false, "working"),
            (false, "prompt"),
            (false, "unreachable")
        ]
    );
    assert!(m.typer.names().is_empty(), "none of those was typed into");
    m.rec.seen.store(true, Ordering::SeqCst); // (its pane is on a screen: someone there may be typing)
    assert_eq!(
        (why("wk-idle", false), m.typer.names()),
        ((false, "in view"), vec![])
    );
    assert_eq!(
        (why("wk-idle", true), m.typer.names()),
        ((true, ""), vec!["wk-idle".to_string()]),
        "the person asked for it: typed all the same"
    );
    m.rec.seen.store(false, Ordering::SeqCst);
    m.typer.can_type.store(false, Ordering::SeqCst);
    assert_eq!(why("wk-idle", false), (false, "failed"));
    m.typer.can_type.store(true, Ordering::SeqCst);
    assert_eq!(
        (
            m.mind.wake("wk-idle", false).unwrap(),
            m.mind.wake("wk-busy", false).unwrap()
        ),
        (true, false)
    );
    // (what is typed is the line its hook hands the mail over at)
    assert_eq!(
        m.typer.typed.lock().unwrap()[0],
        ("wk-idle".into(), "[amail] 有新消息".into(), true)
    );
    w.nothing_ran();
}

#[test]
fn a_codex_thread_keeps_its_mail_when_the_queue_fails() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![row("wk-cx", "idle", "codex", Value::Null, json!({}))]);
    sturnus_mail::send("lead", "wk-cx", "a note, by the way", Some("fyi"), false).unwrap();
    sturnus_mail::send("lead", "wk-cx", "which branch?", None, false).unwrap();
    let peek =
        || sturnus_mail::take("wk-cx", true, false, None, sturnus_mail::Held::Leave).unwrap();
    m.rec.queue_ok.store(false, Ordering::SeqCst);
    assert_eq!(
        (m.mind.wake_how("wk-cx", false).unwrap(), peek().len()),
        ((false, "failed"), 2),
        "not handed over: it still waits"
    );
    m.rec.queue_ok.store(true, Ordering::SeqCst);
    assert_eq!(
        (m.mind.wake_how("wk-cx", false).unwrap(), peek()),
        ((true, ""), vec![])
    );
    {
        let q = m.rec.queued.lock().unwrap();
        let (session, text) = q.last().unwrap();
        assert!(
            session == "conv-wk-cx"
                && text.contains("which branch?")
                && text.contains("a note, by the way"),
            "{q:?}"
        );
    }
    let n = m.rec.queued.lock().unwrap().len();
    assert_eq!(
        (
            m.mind.wake_how("wk-cx", false).unwrap(),
            m.rec.queued.lock().unwrap().len()
        ),
        ((true, ""), n),
        "nothing waits: nothing queued"
    );
    w.nothing_ran();
}

#[test]
fn waking_is_tried_again_while_the_mail_waits() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-again")]);
    let wake_for = |t: f64| m.mind.wake_for("wk-again", t).unwrap();
    let typed = || m.typer.names().len();
    m.rec.seen.store(true, Ordering::SeqCst);
    assert_eq!((wake_for(1000.0), typed()), (false, 0)); // (on a screen: not this time)
    m.rec.seen.store(false, Ordering::SeqCst);
    assert_eq!(
        (wake_for(1010.0), typed()),
        (false, 0),
        "not sooner than the gap"
    );
    assert_eq!((wake_for(1021.0), typed()), (true, 1));
    assert_eq!(
        (wake_for(1100.0), typed()),
        (false, 1),
        "it has two minutes to take its mail"
    );
    assert_eq!(
        (wake_for(1142.0), typed()),
        (true, 2),
        "still unread: once more"
    );
    let mut t = 1142.0;
    for _ in 0..WAKE_MAX - 2 {
        t += WAKE_REST + 1.0;
        assert!(wake_for(t));
    }
    t += WAKE_REST + 1.0;
    assert_eq!(
        (
            wake_for(t),
            wake_for(t + 60.0),
            typed(),
            m.rows.notes().len()
        ),
        (false, false, WAKE_MAX, 1),
        "no more this hour, said once"
    );
    assert_eq!(
        (wake_for(t + 3700.0), typed()),
        (true, WAKE_MAX + 1),
        "an hour on, it may be woken again"
    );
    assert_eq!(
        m.rows.notes.lock().unwrap()[0],
        (
            "wk-again 这一小时被叫醒了 6 次，信还是没读，先不再叫它了：去它的终端看一眼".into(),
            false
        )
    );
    w.nothing_ran();
}

#[test]
fn a_note_wakes_nobody_until_it_is_made_one_to_act_on() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-note"), idle("wk-ask")]);
    sturnus_mail::send("lead", "wk-note", "merged, by the way", None, false).unwrap();
    m.mind.mind().unwrap();
    assert!(m.typer.names().is_empty(), "a note waits for its next turn");
    sturnus_mail::send(
        "lead",
        "wk-ask",
        "please take the release over",
        Some("wake"),
        false,
    )
    .unwrap();
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-ask"]);
    assert_eq!(sturnus_mail::wake_mail("lead", "wk-note").unwrap(), 1);
    m.mind.mind().unwrap();
    assert_eq!(
        m.typer.names(),
        ["wk-ask", "wk-note"],
        "the one just woken rests; the note made urgent wakes its reader"
    );
    for n in ["wk-note", "wk-ask"] {
        sturnus_mail::take(n, false, false, None, sturnus_mail::Held::Leave).unwrap();
    }
    w.nothing_ran();
}

#[test]
fn the_person_wakes_one_from_its_page() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-page"), with_state("wk-work", "working")]);
    m.rec.seen.store(true, Ordering::SeqCst);
    let act = |id: &str| line(m.mind.act("wake", &obj(json!({"id": id}))));
    let (ok, msg) = act("claude:wk-page");
    assert!(
        ok && !msg.is_empty() && m.typer.names() == ["wk-page"],
        "{ok} {msg}"
    );
    assert!(
        !m.mind.wake_for("wk-page", now() + 5.0).unwrap(),
        "the deck does not wake it again right after"
    );
    let (ok, msg) = act("claude:wk-work");
    assert!(!ok && !msg.is_empty() && m.typer.names() == ["wk-page"]);
    assert!(!act("claude:nobody").0);
    w.nothing_ran();
}

// ---------- what the Python's tests do not hold ----------

#[test]
fn a_deck_to_try_things_on_says_whom_it_would_wake_and_wakes_nobody() {
    let w = world();
    let m = made(vec![
        idle("wk-idle"),
        row("wk-cx", "idle", "codex", Value::Null, json!({})),
        with_state("wk-busy", "working"),
    ]);
    sturnus_mail::send("lead", "wk-cx", "which branch?", None, false).unwrap();
    assert_eq!(
        ["wk-idle", "wk-cx", "wk-busy"].map(|n| m.mind.wake_how(n, false).unwrap()),
        [(true, ""), (true, ""), (false, "working")]
    );
    assert_eq!(
        m.rows.notes(),
        [
            "（试用，没有真的叫醒）wk-idle",
            "（试用，没有真的叫醒）wk-cx"
        ]
    );
    assert!(m.typer.names().is_empty() && m.rec.queued.lock().unwrap().is_empty());
    assert!(m.rec.viewed.lock().unwrap().is_empty());
    assert_eq!(
        mails("wk-cx", "new").len(),
        1,
        "its mail still waits for it"
    );
    w.nothing_ran();
}

#[test]
fn a_watch_tells_its_keeper_when_its_session_stops_or_the_thing_holds() {
    let w = world();
    let _in_use = InUse::new();
    let busy = |state: &str, summary_at: f64| {
        row(
            "wk-busy",
            state,
            "claude",
            pane(),
            json!({"title": "Release", "summary": "tagging v1.2", "summary_at": summary_at}),
        )
    };
    let view = |summary_at: f64| {
        row(
            "wk-view",
            "idle",
            "claude",
            pane(),
            json!({"title": "Tests", "summary": "running the suite", "said": "x".repeat(700), "summary_at": summary_at}),
        )
    };
    let gone = row(
        "wk-done",
        "ended",
        "claude",
        pane(),
        json!({"summary": "all merged"}),
    );
    let t0 = now();
    let m = made(vec![
        busy("working", t0 - 500.0),
        view(t0 - 500.0),
        gone.clone(),
    ]);
    *m.reports.0.lock().unwrap() = obj(
        json!({"claude:wk-view": {"r": {"now": "running tests", "done": ["wrote the fix", "added a test"]}}}),
    );
    let watch = |id: &str, v: Value| {
        sturnus_mail::put(
            &sturnus_mail::path(&["watches", &format!("{id}.json")]).unwrap(),
            &v,
            None,
        )
        .unwrap();
    };
    watch(
        "w1",
        json!({"id": "w1", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": t0 - 50.0}),
    );
    watch(
        "w2",
        json!({"id": "w2", "by": "lead", "on": "wk-done", "until": null, "about": null, "at": t0 - 50.0}),
    );
    watch(
        "w3",
        json!({"id": "w3", "by": "lead", "on": "wk-gone", "until": null, "about": null, "at": t0 - 4000.0}),
    );
    watch(
        "w4",
        json!({"id": "w4", "by": "lead", "on": "wk-busy", "until": "release out", "about": null, "at": t0 - 90000.0}),
    );
    watch(
        "w5",
        json!({"id": "w5", "by": "lead", "on": "wk-view", "until": "the tests pass", "about": null, "at": t0 - 50.0}),
    );
    watch(
        "w6",
        json!({"id": "w6", "by": "lead", "on": "wk-view", "until": null, "about": "ping?", "at": t0 - 50.0}),
    );
    let left = || {
        let mut l: Vec<String> = sturnus_mail::dir(&["watches"])
            .unwrap()
            .read_dir()
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        l.sort();
        l
    };
    let told = || {
        let mut t: Vec<String> = mails("lead", "new")
            .into_iter()
            .filter(|(from, _, _)| from == "sturnus")
            .map(|(_, text, kind)| {
                assert_eq!(kind, "question");
                text
            })
            .collect();
        t.sort();
        t
    };
    *m.model.answer.lock().unwrap() = Some(r#"{"met": false, "why": "not yet"}"#.into());
    m.mind.mind().unwrap();
    // (an exited one, one nowhere to be seen for an hour, one kept for over a day: told and done)
    assert_eq!(
        told(),
        [
            "stopped watching wk-busy after a day (release out)",
            "wk-done has exited. Last: all merged",
            "wk-gone is nowhere to be seen; stopped watching it"
        ]
    );
    assert_eq!(left(), ["w1.json", "w5.json", "w6.json"]);
    // (one waited on until something holds: the model is asked, with what the session's report says)
    let prompt = m.model.asked.lock().unwrap().clone();
    assert_eq!(prompt.len(), 1);
    assert_eq!(prompt[0].1, "assist");
    assert_eq!(
        prompt[0].0,
        sturnus_base::py::format(
            mind::UNTIL,
            &[
                ("name", "wk-view"),
                ("until", "the tests pass"),
                ("label", "idle"),
                ("title", "Tests"),
                ("summary", "running the suite"),
                (
                    "report",
                    "它的报告：现在 running tests；做成了 wrote the fix；added a test\n"
                ),
                ("said", &"x".repeat(600)),
            ]
        )
    );
    // (asked again only once the session moved on, and not within a minute)
    m.mind.mind().unwrap();
    m.rows
        .set(vec![busy("working", t0 - 500.0), view(t0 - 10.0)]);
    m.mind.mind().unwrap();
    assert_eq!(m.model.asked.lock().unwrap().len(), 1);
    m.mind.age(61.0);
    *m.model.answer.lock().unwrap() =
        Some("Sure: {\"met\": true, \"why\": \"CI is green on the fix\"} done".into());
    m.mind.mind().unwrap();
    assert_eq!(m.model.asked.lock().unwrap().len(), 2);
    assert!(told().contains(&"wk-view: the tests pass — yes: CI is green on the fix".to_string()));
    // (the one asked answered its keeper: nothing more to say)
    sturnus_mail::send("wk-view", "lead", "pong", None, false).unwrap();
    m.mind.mind().unwrap();
    assert_eq!(left(), ["w1.json"]);
    // (the one asked something: told once it has worked on it and stopped, after its summary caught up)
    m.rows.set(vec![busy("idle", t0 - 500.0)]);
    m.mind.mind().unwrap();
    assert_eq!(left(), ["w1.json"], "its summary catches up first");
    m.rows.set(vec![busy("idle", now() + 5.0)]);
    m.mind.mind().unwrap();
    assert_eq!(left(), Vec::<String>::new());
    assert!(
        told().contains(
            &"wk-busy has stopped: idle. Release — tagging v1.2 (you asked it: which branch?)"
                .to_string()
        )
    );
    // (its keeper is no session here: woken never, told by mail)
    assert!(m.typer.names().iter().all(|n| n != "lead"));
    w.nothing_ran();
}

/// The one that asked a session it started for its answer is told once that one has stopped, and it has not stopped
/// before it has begun: its card, until it is registered, is no session at rest, whatever its terminal asks. (Fixed
/// after 0.59.0: at the question whether to trust the folder it was told as stopped, and nothing after.) A turn that ended
/// while no deck looked is told too: by the end its hook noted.
#[test]
fn a_session_only_started_has_not_stopped_and_an_end_nobody_saw_is_told() {
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let asked = |on: &str, at: f64| {
        sturnus_mail::put(
            &sturnus_mail::path(&["watches", &format!("w-{on}.json")]).unwrap(),
            &json!({"id": format!("w-{on}"), "by": "lead", "on": on, "until": null, "about": "Review it", "at": at}),
            None,
        )
        .unwrap();
    };
    let told = || -> Vec<String> {
        let mut t: Vec<String> = mails("lead", "new")
            .into_iter()
            .map(|(_, text, _)| text)
            .collect();
        t.sort();
        t
    };
    // (its card, before it is registered: `sessions::collect`)
    let card = |state: &str| {
        row(
            "docs",
            state,
            "claude",
            pane(),
            json!({"id": "new:7", "starting": true, "unknown": true, "summary": "Just started", "since": t0 - 10.0}),
        )
    };
    let docs = |state: &str, more: Value| row("docs", state, "claude", pane(), more);
    let m = made(vec![card("working")]);
    asked("docs", t0 - 10.0);
    // (one that only waits for it to stop is not told either)
    sturnus_mail::put(
        &sturnus_mail::path(&["watches", "w-plain.json"]).unwrap(),
        &json!({"id": "w-plain", "by": "other", "on": "docs", "until": null, "about": null, "at": t0 - 10.0}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    m.rows.set(vec![card("waiting")]);
    for _ in 0..2 {
        m.mind.mind().unwrap();
        m.mind.age(100.0);
    }
    assert_eq!(told(), Vec::<String>::new());
    assert!(mails("other", "new").is_empty());
    // (known to stand at a question of its agent's: both are told once, and wait on. Fixed after 0.61.0)
    let mut at_it = card("waiting");
    at_it.insert("stands".into(), true.into());
    m.rows.set(vec![at_it]);
    for _ in 0..3 {
        m.mind.mind().unwrap();
        m.mind.age(100.0);
    }
    let up_to = |about: &str| {
        format!(
            "docs has not begun yet{about}: it stands at a question of its own in its terminal (most often whether to trust the folder), which only the person can answer; their page says so. You are still told once it has stopped"
        )
    };
    assert_eq!(told(), [up_to(" (you asked it: Review it)")]);
    // (a deck begun again tells neither a second time)
    let again = made(vec![m.rows.all.lock().unwrap()[0].clone()]);
    again.mind.mind().unwrap();
    assert_eq!(told().len(), 1);
    assert_eq!(
        mails("other", "new")
            .into_iter()
            .map(|(_, text, _)| text)
            .collect::<Vec<_>>(),
        [up_to("")]
    );
    // the person has answered it there: it works, and stops
    m.rows.set(vec![docs("working", json!({}))]);
    m.mind.mind().unwrap();
    m.rows.set(vec![docs(
        "idle",
        json!({"title": "Docs", "summary": "all read", "summary_at": now() + 5.0}),
    )]);
    m.mind.mind().unwrap();
    let text = "docs has stopped: idle. Docs — all read (you asked it: Review it)";
    let begun = up_to(" (you asked it: Review it)");
    assert_eq!(told(), [begun.as_str(), text]);
    // a deck begun again: one that ended its turn meanwhile, one that ended its before it was asked, one at work
    let ended = |name: &str, at: f64, state: &str| {
        row(
            name,
            state,
            "claude",
            pane(),
            json!({"title": "Docs", "summary": "all read", "replied": at, "summary_at": at + 1.0}),
        )
    };
    let m = made(vec![
        ended("meanwhile", t0 - 20.0, "idle"),
        ended("before", t0 - 80.0, "idle"),
        ended("at-it", t0 - 20.0, "working"),
    ]);
    for on in ["meanwhile", "before", "at-it"] {
        asked(on, t0 - 60.0);
    }
    m.mind.mind().unwrap();
    assert_eq!(
        told(),
        [
            begun.as_str(),
            text,
            "meanwhile has stopped: idle. Docs — all read (you asked it: Review it)"
        ]
    );
    w.nothing_ran();
}

/// Told means written: a word that could not be put into the mailbox is sent at the next look, and one that is there is
/// not sent again because its reader could not be woken for it. So for a session that stands at a question before it has
/// begun, and for one that has stopped. (Fixed after 0.61.0.)
#[test]
fn a_word_to_the_one_that_waits_is_sent_until_it_is_written_and_then_no_more() {
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let stands = row(
        "docs",
        "waiting",
        "claude",
        pane(),
        json!({"id": "new:7", "starting": true, "unknown": true, "stands": true, "since": t0 - 90.0}),
    );
    let stopped = row(
        "docs",
        "idle",
        "claude",
        pane(),
        json!({"title": "Docs", "summary": "read", "replied": t0 - 2.0, "summary_at": t0 + 900.0}),
    );
    let there = waits(t0 - 90.0);
    let lead = row("lead", "idle", "codex", pane(), json!({"kept": "k-lead"}));
    let new = sturnus_mail::home().join("mail/lead/new");
    for (n, on) in [stands, stopped].into_iter().enumerate() {
        let mut on = on;
        on.extend(obj(json!({"name": "helper", "kept": "k1"})));
        let m = made(vec![on, lead.clone()]);
        // (its mailbox is a file: nothing can be put there)
        let away = new.with_extension("away");
        let _ = std::fs::rename(&new, &away);
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, b"no folder").unwrap();
        assert!(m.mind.mind().is_err());
        assert!(there());
        std::fs::remove_file(&new).unwrap();
        let _ = std::fs::rename(&away, &new);
        // (it is there, and the one it is for cannot be woken)
        m.rec.breaks.store(true, Ordering::SeqCst);
        for _ in 0..3 {
            m.mind.age(100.0);
            assert!(m.mind.mind().is_err());
        }
        assert_eq!((mails("lead", "new").len(), there()), (n + 1, n == 0));
    }
    w.nothing_ran();
}

/// That it was told is kept with the wait, for a deck begun again. Where that could not be written it is at a later look,
/// and the one that waits is told no second time; nor is anything else left undone for it.
#[test]
fn that_it_was_told_is_written_once_it_can_be() {
    let _w = world();
    let _in_use = InUse::new();
    let stands = row(
        "docs",
        "waiting",
        "claude",
        pane(),
        json!({"id": "new:7", "starting": true, "unknown": true, "stands": true, "since": now() - 90.0}),
    );
    let file = |by: &str| {
        let at = sturnus_mail::path(&["watches", &format!("w-{by}.json")]).unwrap();
        let w = json!({"id": format!("w-{by}"), "by": by, "on": "docs", "until": null, "about": null, "at": now() - 90.0});
        sturnus_mail::put(&at, &w, None).unwrap();
        at
    };
    let (first, second) = (file("a-lead"), file("b-lead"));
    let noted = |f: &std::path::Path| sturnus_mail::get(f).unwrap()["stood"].is_number();
    let told = || (mails("a-lead", "new").len(), mails("b-lead", "new").len());
    // (nothing can be put in the first's place: a folder has the name its next writing goes under)
    let next = format!("{}.{}.tmp", first.display(), std::process::id());
    std::fs::create_dir(&next).unwrap();
    let m = made(vec![stands.clone()]);
    for _ in 0..2 {
        m.mind.mind().unwrap();
        m.mind.age(100.0);
        assert_eq!(
            (told(), noted(&first), noted(&second)),
            ((1, 1), false, true)
        );
    }
    std::fs::remove_dir(&next).unwrap();
    m.mind.mind().unwrap();
    assert!(noted(&first));
    made(vec![stands]).mind.mind().unwrap();
    assert_eq!(told(), (1, 1));
}

/// The wait of the session LEAD (its record `k-lead`) for the answer of HELPER (`k1`), which it started, as the deck
/// writes it (`sturnus_mail::watch_started`), asked at AT; whether it is there still.
fn waits(at: f64) -> impl Fn() -> bool {
    let w = sturnus_mail::watch_started("lead", "k-lead", "helper", "k1", "Review it").unwrap();
    let f =
        sturnus_mail::path(&["watches", &format!("{}.json", w["id"].as_str().unwrap())]).unwrap();
    let mut w = w;
    w.insert("at".into(), json!(at));
    sturnus_mail::put(&f, &Value::Object(w), None).unwrap();
    move || f.exists()
}

/// One an agent has only just registered has not answered: it has not begun. (Fixed after 0.59.0, brief 68: to the wait
/// its card was at work, so its first word, at rest, ended the wait, and its answer was never told.) What ends the wait
/// is an end of a turn, seen or noted by its hook, or a question of its own to the person.
#[test]
fn one_just_registered_has_not_answered_yet() {
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let of = |state: &str, more: Value| {
        let mut r = row(
            "helper",
            state,
            "claude",
            pane(),
            json!({"kept": "k1", "title": "Docs"}),
        );
        r.extend(obj(more));
        r
    };
    let card = of(
        "waiting",
        json!({"id": "new:42", "starting": true, "unknown": true}),
    );
    let told = || mails("lead", "new").len();
    for (n, then) in [
        // (its turn seen; its turn over between two looks; a question in its terminal)
        vec![
            of("working", json!({})),
            of("idle", json!({"summary_at": t0 + 900.0})),
        ],
        vec![of("idle", json!({"replied": t0 - 1.0, "summary_at": t0}))],
        vec![of("waiting", json!({"summary_at": t0 + 900.0}))],
    ]
    .into_iter()
    .enumerate()
    {
        let m = made(vec![card.clone()]);
        let there = waits(t0 - 20.0);
        m.mind.mind().unwrap();
        for _ in 0..3 {
            m.rows.set(vec![of("idle", json!({}))]);
            m.mind.mind().unwrap();
            m.mind.age(180.0);
        }
        assert_eq!(
            (there(), told()),
            (true, n),
            "{n}: registered, and nothing more"
        );
        // (the question comes as its first turn, straight from the card)
        if n == 2 {
            m.rows.set(vec![card.clone()]);
            m.mind.mind().unwrap();
        }
        for r in then {
            m.rows.set(vec![r]);
            m.mind.mind().unwrap();
        }
        assert_eq!((there(), told()), (false, n + 1), "{n}: it has stopped");
    }
    w.nothing_ran();
}

/// A wait is for the session that was started and for the one that asked, whatever the two are called by now: by their
/// records' ids. A name one of them left goes to another session, whose end is not its answer, and which is not told
/// what it did not ask. (Fixed after 0.59.0, brief 68: after a restart, the answer of another project's session that had
/// the name was sent, and the wait was over.)
#[test]
fn a_wait_is_for_the_sessions_not_for_their_names() {
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let of = |name: &str, kept: &str, state: &str, more: Value| {
        let mut r = row(name, state, "claude", pane(), json!({"kept": kept}));
        r.extend(obj(more));
        r
    };
    let done = |title: &str, said: &str| json!({"title": title, "summary": said, "replied": t0 - 2.0, "summary_at": t0 + 900.0});
    let other = of("helper", "k2", "idle", done("Another project", "its own"));
    let lead = || of("lead", "k-lead", "idle", json!({}));
    let texts = |name: &str| -> Vec<String> {
        mails(name, "new")
            .into_iter()
            .map(|(_, text, _)| text)
            .collect()
    };
    // the one asked goes by `review` now, and works on; the name it had is another's, which has stopped
    let there = waits(t0 - 20.0);
    let m = made(vec![
        other.clone(),
        lead(),
        of("review", "k1", "working", json!({})),
    ]);
    m.mind.mind().unwrap();
    m.mind.age(180.0);
    m.mind.mind().unwrap();
    assert!(there() && texts("lead").is_empty());
    // (the other writes to the one that waits: no answer of the one asked)
    sturnus_mail::send("helper", "lead", "hello", None, false).unwrap();
    m.mind.mind().unwrap();
    assert!(there());
    // it stops: told, by the name it has
    m.rows.set(vec![
        other.clone(),
        lead(),
        of("review", "k1", "idle", done("Docs", "all read")),
    ]);
    m.mind.mind().unwrap();
    assert!(!there());
    assert_eq!(
        texts("lead")[1..],
        ["review has stopped: idle. Docs — all read (you asked it: Review it)"]
    );
    // (its answer by mail, from the name it has now, ends the wait with nothing more to say)
    let there = waits(t0 - 20.0);
    m.rows.set(vec![
        other.clone(),
        lead(),
        of("review", "k1", "working", json!({})),
    ]);
    sturnus_mail::send("review", "lead", "all read", None, false).unwrap();
    m.mind.mind().unwrap();
    assert!(!there());
    // one that has ended is tied to its record no more: by the name the record has for it
    let there = waits(t0 - 20.0);
    m.typer
        .called
        .lock()
        .unwrap()
        .insert("k1".into(), "review".into());
    m.rows.set(vec![
        other.clone(),
        lead(),
        row(
            "review",
            "ended",
            "claude",
            pane(),
            json!({"summary": "all read"}),
        ),
    ]);
    m.mind.mind().unwrap();
    assert!(!there());
    assert_eq!(
        texts("lead").last().unwrap(),
        "review has exited (you asked it: Review it). Last: all read"
    );
    // the one that waits goes by `boss` now, and its name is another's: it is told, not the other
    let there = waits(t0 - 20.0);
    let before = texts("lead").len();
    let stopped = || of("review", "k1", "idle", done("Docs", "all read"));
    let not_it = of("lead", "k3", "idle", json!({}));
    m.rows.set(vec![
        not_it.clone(),
        of("boss", "k-lead", "idle", json!({})),
        stopped(),
    ]);
    m.mind.mind().unwrap();
    assert!(!there());
    assert_eq!((texts("boss").len(), texts("lead").len()), (1, before));
    // (it is not there, and its name is another's: nobody is told, and the wait stands until it is back)
    let there = waits(t0 - 20.0);
    m.rows.set(vec![not_it.clone(), stopped()]);
    m.mind.mind().unwrap();
    assert!(there() && texts("lead").len() == before);
    m.rows.set(vec![
        not_it,
        of("boss", "k-lead", "idle", json!({})),
        stopped(),
    ]);
    m.mind.mind().unwrap();
    assert_eq!((there(), texts("boss").len()), (false, 2));
    // (two rows of one record, an old one that is over and the one that runs: the one that runs tells how it stands)
    let there = waits(now());
    let told = texts("lead").len();
    for state in ["working", "working"] {
        m.rows.set(vec![
            lead(),
            of("review", "k1", state, json!({})),
            of("old", "k1", "ended", json!({})),
        ]);
        m.mind.mind().unwrap();
        m.mind.age(180.0);
    }
    m.rows.set(vec![
        lead(),
        of("review", "k1", "idle", json!({"summary_at": t0 + 900.0})),
    ]);
    m.mind.mind().unwrap();
    assert_eq!((there(), texts("lead").len()), (false, told + 1));
    w.nothing_ran();
}

#[test]
fn a_note_to_all_goes_to_the_sessions_a_model_picks_or_to_everyone() {
    let w = world();
    let _in_use = InUse::new();
    let home = w.p("home");
    let m = made(vec![
        row(
            "wk-idle",
            "idle",
            "claude",
            pane(),
            json!({"cwd": format!("{home}/demo"), "title": "Release", "summary": "tagging"}),
        ),
        row(
            "wk-view",
            "idle",
            "claude",
            pane(),
            json!({"cwd": format!("{home}/demo/app")}),
        ),
        with_state("wk-busy", "working"),
        row(
            "wk-cx",
            "idle",
            "codex",
            Value::Null,
            json!({"cwd": "/elsewhere"}),
        ),
        with_state("wk-left", "ended"),
        row("wk-quiet", "idle", "claude", pane(), json!({"stale": true})),
        row("wk-unk", "idle", "claude", pane(), json!({"unknown": true})),
    ]);
    let ss = |m: &Made| {
        let mut ss = Obj::new();
        for s in m.rows.all().iter() {
            ss.insert(py::py_str(&s["name"]), Value::Object(s.clone()));
        }
        ss
    };
    let route = |r: Value| m.mind.route(&r, &ss(&m)).unwrap();
    let r = json!({"from": "wk-busy", "text": "release at five"});
    *m.model.answer.lock().unwrap() = Some(r#"{"to": ["wk-view", "nobody"]}"#.into());
    assert_eq!(route(r.clone()), ["wk-view"]);
    let asked = m.model.asked.lock().unwrap()[0].0.clone();
    assert_eq!(
        asked,
        sturnus_base::py::format(
            mind::ROUTE,
            &[
                ("frm", "wk-busy"),
                ("text", "release at five"),
                (
                    "sessions",
                    "- wk-idle（claude，目录 ~/demo）：Release — tagging\n- wk-view（claude，目录 ~/demo/app）： — \n- wk-cx（codex，目录 /elsewhere）： — "
                )
            ]
        )
    );
    // (in doubt: everyone, as before. An answer that does not say whom to is in doubt too. Fixed in 0.45.1, found by
    // the second look at the fix round: the Python took what is missing for nobody, and nobody got the note)
    let everyone = ["wk-idle", "wk-view", "wk-cx"];
    for answer in [
        None,
        Some("no JSON here"),
        Some(r#"{"to": 5}"#),
        Some(r#"{"to": [["x"]]}"#),
        Some(r#"{"reason": "cannot tell"}"#),
    ] {
        *m.model.answer.lock().unwrap() = answer.map(String::from);
        assert_eq!(route(r.clone()), everyone, "{answer:?}");
    }
    // (a name given as text is that name; a dict, its keys; nobody named: nobody. Fixed in 0.45.1: the Python took a
    // text for its letters and sent the note to nobody)
    for (answer, to) in [
        (r#"{"to": "wk-view"}"#, vec!["wk-view"]),
        (r#"{"to": {"wk-cx": 1}}"#, vec!["wk-cx"]),
        (r#"{"to": []}"#, vec![]),
        (r#"{"to": null, "reason": "for none of them"}"#, vec![]),
    ] {
        *m.model.answer.lock().unwrap() = Some(answer.into());
        assert_eq!(route(r.clone()), to, "{answer}");
    }
    // (two at most besides its writer: no model asked)
    let n = m.model.asked.lock().unwrap().len();
    m.rows.set(vec![idle("a"), idle("b"), idle("c")]);
    assert_eq!(route(json!({"from": "a", "text": "x"})), ["b", "c"]);
    assert_eq!(m.model.asked.lock().unwrap().len(), n);
    // (through the look: the note's file taken, the mail sent as routed)
    sturnus_mail::put(
        &sturnus_mail::path(&["route", "r1.json"]).unwrap(),
        &json!({"from": "a", "text": "standup", "kind": "fyi"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    let all_flag = |n: &str| {
        let d = sturnus_mail::home().join("mail").join(n).join("new");
        let f = d.read_dir().unwrap().flatten().next().unwrap().path();
        sturnus_mail::get(&f).unwrap()["all"].clone()
    };
    assert_eq!(
        (mails("b", "new"), all_flag("c")),
        (
            vec![("a".into(), "standup".into(), "fyi".into())],
            json!(true)
        )
    );
    w.nothing_ran();
}

#[test]
fn a_channel_s_call_wakes_whom_it_names_at_most_once_a_minute() {
    let w = world();
    let _in_use = InUse::new();
    let m = made_since(
        vec![
            idle("wk-view"),
            idle("wk-idle"),
            row("wk-far", "idle", "claude", Value::Null, json!({})),
        ],
        now() - 100.0,
    );
    let key = "p-aaaaaaaaaaa2";
    sturnus_mail::chan_ensure(&obj(
        json!({"key": key, "name": "room", "path": w.p("home/room"), "kind": "project"}),
    ))
    .unwrap();
    for n in ["wk-view", "wk-idle", "lead", "wk-far"] {
        sturnus_mail::join(n, key, None, false).unwrap();
    }
    // (what this holds is the deck's own limit, on its clock made to pass by `age`; the guards against mail that runs
    // on count on the system's, where these calls come within a second: their two that count calls are off here.
    // crates/mail/tests/guard.rs holds them)
    let off = sturnus_mail::guard::Limits {
        fast: (0, 300.0),
        long: 0,
        ..Default::default()
    };
    let post = |frm: &str, text: &str| {
        sturnus_mail::post_guarded(frm, key, text, None, None, now(), &off).unwrap();
    };
    post("wk-idle", "over to @wk-view");
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view"], "called: woken");
    post("wk-idle", "@wk-view again");
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view"], "not twice in a minute");
    m.mind.age(61.0);
    post("wk-idle", "@wk-view, a third time");
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view", "wk-view"]);
    // (a discussion's members are called by its posts; the one who wrote is not)
    m.mind.age(61.0);
    sturnus_mail::topic_new(
        "wk-idle",
        key,
        "release plan",
        "who takes it?",
        &["wk-view".into()],
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view", "wk-view", "wk-view"]);
    // (a call to all: everyone on the channel who has something waiting, but the one who wrote)
    m.mind.age(61.0);
    post("wk-view", "@all on it");
    m.mind.mind().unwrap();
    assert_eq!(
        m.typer.names(),
        ["wk-view", "wk-view", "wk-view", "wk-idle"]
    );
    let views = || m.typer.names().iter().filter(|n| *n == "wk-view").count();
    // (twenty in an hour: said once, no more)
    let mut n = 3;
    while n < 20 {
        m.mind.age(61.0);
        post("wk-idle", &format!("@wk-view no. {n}"));
        m.mind.mind().unwrap();
        n += 1;
    }
    assert_eq!(views(), 20);
    assert!(
        m.rows
            .notes()
            .contains(&"wk-view 这一小时被讨论区叫醒了 20 次，先不再叫它了".to_string())
    );
    m.mind.age(61.0);
    post("wk-idle", "@wk-view once more");
    m.mind.mind().unwrap();
    assert_eq!(views(), 20);
    w.nothing_ran();
}

#[test]
fn a_push_lock_let_go_is_told_to_those_it_turned_away() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-view")]);
    let lock = |k: &str, v: Value| {
        sturnus_mail::put(
            &sturnus_mail::path(&["locks", &format!("{k}.json")]).unwrap(),
            &v,
            None,
        )
        .unwrap()
    };
    lock(
        "aaaaaaaaaaaa",
        json!({"repo": "/r/demo", "branch": "main", "holder": "wk-busy", "waiters": ["wk-view", "wk-far"]}),
    );
    lock(
        "bbbbbbbbbbbb",
        json!({"repo": "/r/room", "branch": "dev", "holder": "wk-idle", "waiters": ["wk-far"]}),
    );
    lock(
        "cccccccccccc",
        json!({"repo": "/r/x", "branch": "x", "holder": "wk-idle", "waiters": []}),
    );
    // (one held on by the same session: those it turned away still wait)
    lock(
        "dddddddddddd",
        json!({"repo": "/r/y", "branch": "y", "holder": "wk-idle", "waiters": ["wk-view"]}),
    );
    m.mind.mind().unwrap();
    assert!(mails("wk-view", "new").is_empty(), "nothing let go yet");
    std::fs::remove_file(sturnus_mail::path(&["locks", "aaaaaaaaaaaa.json"]).unwrap()).unwrap();
    lock(
        "bbbbbbbbbbbb",
        json!({"repo": "/r/room", "branch": "dev", "holder": "wk-view", "waiters": []}),
    );
    std::fs::remove_file(sturnus_mail::path(&["locks", "cccccccccccc.json"]).unwrap()).unwrap();
    m.mind.mind().unwrap();
    let free = |b: &str, r: &str, h: &str| {
        (
            "sturnus".to_string(),
            format!("{b} of {r} is free now ({h} let go of it)"),
            "question".to_string(),
        )
    };
    assert_eq!(
        (mails("wk-view", "new"), mails("wk-far", "new")),
        (
            vec![free("main", "/r/demo", "wk-busy")],
            vec![
                free("main", "/r/demo", "wk-busy"),
                free("dev", "/r/room", "wk-idle")
            ]
        )
    );
    assert_eq!(m.typer.names(), ["wk-view"], "and woken when it is idle");
    w.nothing_ran();
}

#[test]
fn mail_to_the_person_is_read_or_answered_from_the_page() {
    let w = world();
    let _in_use = InUse::new();
    let m = made(vec![idle("wk-idle")]);
    sturnus_mail::send("wk-idle", "user", "is the release out?", None, false).unwrap();
    let mid = |text: &str| {
        let d = sturnus_mail::home().join("mail/user/new");
        d.read_dir()
            .unwrap()
            .flatten()
            .filter_map(|e| sturnus_mail::get(&e.path()))
            .find(|m| m["text"] == text)
            .map(|m| m["id"].as_str().unwrap().to_string())
            .unwrap()
    };
    let id = mid("is the release out?");
    let act = |what: &str, b: Value| line(m.mind.act(what, &obj(b)));
    assert_eq!(
        act("mail_reply", json!({"mid": id, "text": "   "})),
        (false, "先写回复".into())
    );
    assert_eq!(
        act("mail_reply", json!({"mid": id, "text": "  yes, v1.2  "})),
        (true, "已回复 wk-idle".into())
    );
    assert_eq!(
        mails("wk-idle", "new"),
        [("user".into(), "yes, v1.2".into(), "question".into())]
    );
    assert_eq!(m.typer.names(), ["wk-idle"], "and its writer woken");
    assert_eq!(
        (mails("user", "new").len(), mails("user", "cur").len()),
        (0, 1)
    );
    // (read: put with what was read; one handled already, or no id at all, is said so)
    sturnus_mail::send("wk-idle", "user", "merged, by the way", None, false).unwrap();
    let id = mid("merged, by the way");
    assert_eq!(act("mail_read", json!({"mid": id})), (true, "{}".into()));
    assert_eq!(mails("user", "cur").len(), 2);
    // (the Python's `next(iter(glob(…)))` raises StopIteration for one handled a moment ago, in another browser)
    for b in [json!({"mid": id}), json!({"mid": "not-an-id"}), json!({})] {
        assert_eq!(
            act("mail_read", b.clone()),
            (false, "这封已经处理过了".into()),
            "{b}"
        );
    }
    with_lang(Some(Lang::En), || {
        assert_eq!(
            act("mail_read", json!({"mid": "0123456789ab"})),
            (false, "This one is already handled".into())
        );
    });
    w.nothing_ran();
}

#[test]
fn the_group_a_project_s_new_session_goes_to() {
    let w = world();
    let m = made(vec![]);
    let (ws1, ws2) = (w.p("home/ws1"), w.p("home/ws2"));
    *m.rows.state.lock().unwrap() = Arc::new(obj(json!({"workspaces": [
        {"key": sturnus_mail::key_of("w", &ws1), "name": "ws1", "groups": ["tmux:alpha", "beta"]},
        {"key": sturnus_mail::key_of("w", &ws2), "name": "ws2", "groups": []},
    ]})));
    let group = |p: Value| m.mind.ws_group(p.as_object());
    assert_eq!(
        group(json!({"key": "p1", "workspace": ws1})),
        Some("tmux:alpha".into())
    );
    for p in [
        json!({"workspace": ws2}),
        json!({"workspace": w.p("home/ws3")}),
        json!({"workspace": ""}),
        json!({"workspace": null}),
        json!({}),
        Value::Null,
    ] {
        assert_eq!(group(p.clone()), None, "{p}");
    }
}

#[test]
fn a_look_that_fails_says_so_on_the_page_and_the_next_goes_on() {
    let w = world();
    let m = made(vec![idle("wk-idle")]);
    // (a file where the watches' folder should be: the mailbox cannot be read. A watch that is no dict made a look
    // fail before 0.45.1; it is passed over now: a_file_in_the_mailbox_that_is_not_as_amail_writes_it_is_passed_over…)
    let f = sturnus_mail::home().join("watches");
    std::fs::write(&f, "").unwrap();
    assert_eq!(m.mind.mind_step(), 4.0);
    assert_eq!(
        m.rows.notes.lock().unwrap().clone(),
        [(
            "amail 跟进出错：FileExistsError(17, 'File exists')".to_string(),
            false
        )]
    );
    std::fs::remove_file(&f).unwrap();
    m.mind.mind_step();
    assert_eq!(m.rows.notes().len(), 1);
    w.nothing_ran();
}

// ---------- faults kept from the Python, put right in 0.45.1 ----------

/// The sessions by name, as the look gives them to `route` (`ss`).
fn by_name(rows: &[Obj]) -> Obj {
    let mut ss = Obj::new();
    for s in rows {
        ss.insert(py::py_str(&s["name"]), Value::Object(s.clone()));
    }
    ss
}

/// A watch kept by `lead`, written as amail writes one.
fn watch_file(id: &str, v: Value) {
    sturnus_mail::put(
        &sturnus_mail::path(&["watches", &format!("{id}.json")]).unwrap(),
        &v,
        None,
    )
    .unwrap();
}

#[test]
fn a_model_s_answer_followed_by_more_words_holding_a_brace_is_read() {
    // (the Python's greedy `\{.*\}` took good JSON and the words after it for one text, and refused it with "Extra
    // data": a watch's "is it met" was never told, and a note to all went to everyone)
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let m = made(vec![row(
        "wk-view",
        "idle",
        "claude",
        pane(),
        json!({"title": "Tests", "summary": "all green", "summary_at": t0 - 500.0}),
    )]);
    watch_file(
        "w5",
        json!({"id": "w5", "by": "lead", "on": "wk-view", "until": "the tests pass", "about": null, "at": t0 - 50.0}),
    );
    *m.model.answer.lock().unwrap() =
        Some(r#"{"met": true, "why": "CI is green"} (as asked: {met, why})"#.into());
    m.mind.mind().unwrap();
    assert_eq!(
        mails("lead", "new"),
        [(
            "sturnus".into(),
            "wk-view: the tests pass — yes: CI is green".into(),
            "question".into()
        )]
    );
    let rows = vec![idle("a"), idle("b"), idle("c"), idle("d")];
    m.rows.set(rows.clone());
    *m.model.answer.lock().unwrap() = Some(r#"{"to": ["c"]} — picked from {to}"#.into());
    assert_eq!(
        m.mind
            .route(&json!({"from": "a", "text": "x"}), &by_name(&rows))
            .unwrap(),
        ["c"]
    );
    w.nothing_ran();
}

#[test]
fn a_note_to_all_named_by_one_text_goes_to_that_one_and_one_naming_nobody_here_to_everyone() {
    // (the Python took a text in `to` for its letters, and nobody got the note; and a note the model gave only to
    // names that are no live session reached nobody, where "in doubt, everyone" was meant. A model that names nobody
    // (`to` given, and empty) has answered: the note concerns none of them, and none gets it, as before)
    let w = world();
    let _in_use = InUse::new();
    let rows = vec![
        idle("wk-lead"),
        idle("wk-view"),
        idle("wk-idle"),
        idle("wk-far"),
    ];
    let m = made(rows.clone());
    let everyone = ["wk-view", "wk-idle", "wk-far"];
    for (answer, to) in [
        (r#"{"to": "wk-idle"}"#, vec!["wk-idle"]),
        (r#"{"to": ["wk-idle", "nobody"]}"#, vec!["wk-idle"]),
        (r#"{"to": "nobody"}"#, everyone.to_vec()),
        (r#"{"to": ["nobody", "wk-lead"]}"#, everyone.to_vec()),
        (r#"{"to": 5}"#, everyone.to_vec()),
        (r#"{"to": [5]}"#, everyone.to_vec()),
        (r#"{"to": []}"#, vec![]),
        (r#"{"to": ""}"#, vec![]),
        (r#"{"to": null}"#, vec![]),
        // (an answer that does not say whom to has not answered: in doubt. Found by the second look at the fix round)
        (r#"{"who": ["wk-idle"]}"#, everyone.to_vec()),
    ] {
        *m.model.answer.lock().unwrap() = Some(answer.into());
        assert_eq!(
            m.mind
                .route(&json!({"from": "wk-lead", "text": "x"}), &by_name(&rows))
                .unwrap(),
            to,
            "{answer}"
        );
    }
    w.nothing_ran();
}

#[test]
fn a_post_on_a_quiet_channel_wakes_whom_it_calls_once_however_long_it_stays_unread() {
    // (the Python forgot a post an hour after it was written, while the channel's look back, which moves on only with
    // new posts, still returned it: who had still not read it was woken again, an hour later and every hour after)
    let w = world();
    let _in_use = InUse::new();
    let m = made_since(vec![idle("wk-view"), idle("wk-idle")], now() - 100.0);
    let key = "p-aaaaaaaaaaa2";
    sturnus_mail::chan_ensure(&obj(
        json!({"key": key, "name": "room", "path": w.p("home/room"), "kind": "project"}),
    ))
    .unwrap();
    for n in ["wk-view", "wk-idle"] {
        sturnus_mail::join(n, key, None, false).unwrap();
    }
    sturnus_mail::post("wk-idle", key, "over to @wk-view", None, None).unwrap();
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view"], "called: woken");
    for _ in 0..3 {
        // (an hour on, and still unread: the post is the same, nobody is woken for it again)
        m.mind.age(3601.0);
        m.mind.mind().unwrap();
        m.mind.mind().unwrap();
    }
    assert_eq!(m.typer.names(), ["wk-view"], "not woken twice for one post");
    assert!(
        !sturnus_mail::news("wk-view", false, false, None)
            .unwrap()
            .is_empty()
    );
    // (a new post calls it again)
    sturnus_mail::post("wk-idle", key, "@wk-view, are you there?", None, None).unwrap();
    m.mind.mind().unwrap();
    assert_eq!(m.typer.names(), ["wk-view", "wk-view"]);
    w.nothing_ran();
}

#[test]
fn what_the_waking_remembers_of_a_channel_that_is_gone_is_let_go_at_the_prune() {
    // (a post looked at was remembered while its time was within the look back of how far its channel was read, and
    // how far a channel was read was never let go: for a channel no longer there, both were kept for good)
    let w = world();
    let _in_use = InUse::new();
    let m = made_since(vec![idle("wk-view"), idle("wk-idle")], now() - 100.0);
    let keys = ["p-aaaaaaaaaaa3", "p-aaaaaaaaaaa4"];
    for (i, key) in keys.iter().enumerate() {
        sturnus_mail::chan_ensure(&obj(
            json!({"key": key, "name": format!("room{i}"), "path": w.p(&format!("home/room{i}")), "kind": "project"}),
        ))
        .unwrap();
        for n in ["wk-view", "wk-idle"] {
            sturnus_mail::join(n, key, None, false).unwrap();
        }
        sturnus_mail::post("wk-idle", key, "over to @wk-view", None, None).unwrap();
    }
    m.mind.mind().unwrap();
    assert_eq!(
        m.mind.channels_kept(),
        (2, 2),
        "two channels read, a post on each"
    );
    // (one channel is taken away; at the next prune, ten minutes on, what was kept of it is let go)
    std::fs::remove_dir_all(sturnus_mail::home().join("channels").join(keys[0])).unwrap();
    m.mind.mind().unwrap();
    assert_eq!(m.mind.channels_kept(), (2, 2), "not before the prune");
    m.mind.age(601.0);
    m.mind.mind().unwrap();
    assert_eq!(
        m.mind.channels_kept(),
        (1, 1),
        "only the channel amail still lists"
    );
    w.nothing_ran();
}

/// A mail in the read mail of `lead`, named after the moment NAMED, holding V.
fn lead_mail(named: f64, id: &str, v: Value) -> PathBuf {
    let f = sturnus_mail::path(&["mail", "lead", "cur", &format!("{named:.6}-{id}.json")]).unwrap();
    sturnus_mail::put(&f, &v, None).unwrap();
    f
}

#[test]
fn a_watch_waiting_for_an_answer_reads_only_the_mail_its_keeper_got_since_its_last_look() {
    // (the Python read every mail the keeper ever got, the read ones too, at every look while it waited. A watch now
    // reads a mail once: one read and found no answer is not read again, and one named before the watch began, less
    // amail's look back, is never read. No clock of the deck's: a reply moved in late under an older name is read)
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let m = made(vec![with_state("wk-busy", "working")]);
    watch_file(
        "w1",
        json!({"id": "w1", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": t0 - 50.0}),
    );
    let watched = |id: &str| {
        sturnus_mail::path(&["watches", &format!("{id}.json")])
            .unwrap()
            .exists()
    };
    // (the keeper's mail: one from another, since the watch began; one named before it began and further back than
    // amail's look back, which says it is the answer: a name and an `at` that disagree, a file changed by hand)
    let other = lead_mail(
        t0 - 40.0,
        "aaaaaaaaaaaa",
        json!({"id": "aaaaaaaaaaaa", "from": "wk-other", "to": "lead", "text": "hi", "at": t0 - 40.0, "all": false, "kind": "fyi"}),
    );
    lead_mail(
        t0 - 61.0,
        "bbbbbbbbbbbb",
        json!({"id": "bbbbbbbbbbbb", "from": "wk-busy", "to": "lead", "text": "main", "at": t0 - 20.0, "all": false, "kind": "fyi"}),
    );
    m.mind.mind().unwrap();
    assert!(watched("w1"), "no answer yet");
    // (the one read and found no answer is not read again: were it, it would be the answer now)
    sturnus_mail::put(
        &other,
        &json!({"id": "aaaaaaaaaaaa", "from": "wk-busy", "to": "lead", "text": "main", "at": t0 - 40.0, "all": false, "kind": "fyi"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    assert!(watched("w1"), "what was read is not read again");
    // (a mail gone is forgotten: one that comes under its name again is read)
    let back = std::fs::read(&other).unwrap();
    std::fs::remove_file(&other).unwrap();
    m.mind.mind().unwrap();
    std::fs::write(&other, &back).unwrap();
    m.mind.mind().unwrap();
    assert!(!watched("w1"), "it answered: nothing more to say");
    std::fs::remove_file(&other).unwrap();
    // (a reply its writer named before the last look and moved in after it: read, as its name is after the watch began)
    watch_file(
        "w2",
        json!({"id": "w2", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": t0 - 50.0}),
    );
    m.mind.mind().unwrap();
    assert!(watched("w2"), "no answer yet");
    lead_mail(
        t0 - 30.0,
        "cccccccccccc",
        json!({"id": "cccccccccccc", "from": "wk-busy", "to": "lead", "text": "dev", "at": t0 - 30.0, "all": false, "kind": "fyi"}),
    );
    m.mind.mind().unwrap();
    assert!(!watched("w2"), "it answered");
    // (what comes since is read)
    watch_file(
        "w3",
        json!({"id": "w3", "by": "lead", "on": "wk-busy", "until": null, "about": "and now?", "at": now()}),
    );
    m.mind.mind().unwrap();
    assert!(watched("w3"), "the mail of before is no answer to it");
    sturnus_mail::send("wk-busy", "lead", "on dev", None, false).unwrap();
    m.mind.mind().unwrap();
    assert!(!watched("w3"), "it answered");
    w.nothing_ran();
}

#[test]
fn a_look_that_fails_while_a_watch_reads_its_keeper_s_mail_loses_no_answer() {
    // (the watch's last look was set before its keeper's mail was read: a look that failed after it still moved it on,
    // and an answer named before it was never read)
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let m = made(vec![with_state("wk-busy", "working")]);
    watch_file(
        "w1",
        json!({"id": "w1", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": t0 - 50.0}),
    );
    let watched = || {
        sturnus_mail::path(&["watches", "w1.json"])
            .unwrap()
            .exists()
    };
    // (the answer in the keeper's unread mail; a file where its read mail's folder should be: the look fails)
    sturnus_mail::put(
        &sturnus_mail::path(&["mail", "lead", "new", &format!("{:.6}-aaaaaaaaaaaa.json", t0 - 30.0)]).unwrap(),
        &json!({"id": "aaaaaaaaaaaa", "from": "wk-busy", "to": "lead", "text": "main", "at": t0 - 30.0, "all": false, "kind": "fyi"}),
        None,
    )
    .unwrap();
    let cur = sturnus_mail::home().join("mail").join("lead").join("cur");
    std::fs::write(&cur, "").unwrap();
    assert!(m.mind.mind().is_err(), "the look fails");
    assert!(watched());
    std::fs::remove_file(&cur).unwrap();
    m.mind.mind().unwrap();
    assert!(!watched(), "the answer is read at the next look");
    w.nothing_ran();
}

/// What the look says of a file in the mailbox it passes over.
fn passed_over(f: &Path) -> String {
    format!(
        "amail 跟进跳过了一个不是 amail 写的样子的文件（别的照做）：{}",
        f.display()
    )
}

#[test]
fn a_file_in_the_mailbox_that_is_not_as_amail_writes_it_is_passed_over_and_said_once() {
    // (the Python failed the whole look at such a file — a watch, a mail, a lock — at every look while it was there:
    // nothing after it was done, no waking for mail, no page shown, no lock let go told)
    let w = world();
    let _in_use = InUse::new();
    let t0 = now();
    let m = made(vec![idle("wk-idle"), with_state("wk-busy", "working")]);
    let at = |p: &[&str]| sturnus_mail::path(p).unwrap();
    let notes = || {
        let mut n = m.rows.notes();
        n.sort();
        n
    };
    let sorted = |fs: &[PathBuf]| {
        let mut n: Vec<String> = fs.iter().map(|f| passed_over(f)).collect();
        n.sort();
        n
    };
    // (watches: no dict; no `on`, no `by`, no `at`; an `at` that is no number; one waited on until something holds
    // with no id. And one as amail writes it, after them: done)
    let odd = [
        ("w0", json!([1, 2])),
        (
            "w1",
            json!({"id": "w1", "by": "lead", "until": null, "about": null, "at": t0}),
        ),
        (
            "w2",
            json!({"id": "w2", "on": "wk-idle", "until": null, "about": null, "at": t0}),
        ),
        (
            "w3",
            json!({"id": "w3", "by": "lead", "on": "wk-idle", "until": null, "about": null}),
        ),
        (
            "w4",
            json!({"id": "w4", "by": "lead", "on": "wk-idle", "until": null, "about": null, "at": "noon"}),
        ),
        (
            "w5",
            json!({"by": "lead", "on": "wk-idle", "until": "it holds", "about": null, "at": t0}),
        ),
    ];
    for (id, v) in &odd {
        watch_file(id, v.clone());
    }
    watch_file(
        "w9",
        json!({"id": "w9", "by": "lead", "on": "wk-gone", "until": null, "about": null, "at": t0 - 4000.0}),
    );
    m.mind.mind().unwrap();
    let mut said: Vec<PathBuf> = odd
        .iter()
        .map(|(id, _)| at(&["watches", &format!("{id}.json")]))
        .collect();
    assert_eq!(notes(), sorted(&said));
    assert_eq!(
        mails("lead", "new"),
        [(
            "sturnus".into(),
            "wk-gone is nowhere to be seen; stopped watching it".into(),
            "question".into()
        )]
    );
    m.mind.mind().unwrap();
    assert_eq!(notes(), sorted(&said), "said once");
    // (a mail that is no dict in a reader's unread mail; the mail to act on of another still wakes it)
    let mail = at(&[
        "mail",
        "wk-busy",
        "new",
        &format!("{:.6}-bbbbbbbbbbbb.json", t0),
    ]);
    sturnus_mail::put(&mail, &json!(["no", "mail"]), None).unwrap();
    sturnus_mail::send(
        "lead",
        "wk-idle",
        "please take the release over",
        Some("wake"),
        false,
    )
    .unwrap();
    m.mind.mind().unwrap();
    said.push(mail);
    assert_eq!(m.typer.names(), ["wk-idle"]);
    // (a watch waiting for an answer, its keeper's mail holding one that is no dict and one from the session watched
    // with no time)
    watch_file(
        "w6",
        json!({"id": "w6", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": t0 - 50.0}),
    );
    let (no_dict, no_time) = (
        at(&[
            "mail",
            "lead",
            "cur",
            &format!("{:.6}-cccccccccccc.json", t0),
        ]),
        at(&[
            "mail",
            "lead",
            "cur",
            &format!("{:.6}-dddddddddddd.json", t0),
        ]),
    );
    sturnus_mail::put(&no_dict, &json!([1]), None).unwrap();
    sturnus_mail::put(
        &no_time,
        &json!({"id": "dddddddddddd", "from": "wk-busy", "to": "lead", "text": "main", "kind": "fyi"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    said.extend([no_dict, no_time]);
    assert!(at(&["watches", "w6.json"]).exists(), "no answer: it waits");
    // (a lock file that is no dict, one with waiters and no branch; a lock let go beside them is told)
    let (lock_list, lock_half) = (
        at(&["locks", "eeeeeeeeeeee.json"]),
        at(&["locks", "ffffffffffff.json"]),
    );
    sturnus_mail::put(&lock_list, &json!(["wk-idle"]), None).unwrap();
    sturnus_mail::put(
        &lock_half,
        &json!({"holder": "wk-busy", "waiters": ["wk-idle"]}),
        None,
    )
    .unwrap();
    let held = at(&["locks", "aaaaaaaaaaaa.json"]);
    sturnus_mail::put(
        &held,
        &json!({"repo": "/r/demo", "branch": "main", "holder": "wk-busy", "waiters": ["wk-idle"]}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    std::fs::remove_file(&held).unwrap();
    m.mind.mind().unwrap();
    said.extend([lock_list, lock_half]);
    assert!(
        mails("wk-idle", "new").contains(&(
            "sturnus".into(),
            "main of /r/demo is free now (wk-busy let go of it)".into(),
            "question".into()
        )),
        "{:?}",
        mails("wk-idle", "new")
    );
    // (a note to all that is no dict: taken away, as before)
    let route = at(&["route", "r1.json"]);
    sturnus_mail::put(&route, &json!(["all"]), None).unwrap();
    m.mind.mind().unwrap();
    said.push(route.clone());
    assert!(!route.exists());
    // (one as amail writes it, with an empty text, is no odd file: it goes where it is routed)
    sturnus_mail::put(
        &at(&["route", "r2.json"]),
        &json!({"from": "wk-idle", "text": "", "kind": "question"}),
        None,
    )
    .unwrap();
    m.mind.mind().unwrap();
    assert!(mails("wk-busy", "new").contains(&("wk-idle".into(), "".into(), "question".into())));
    m.mind.mind().unwrap();
    assert_eq!(
        notes(),
        sorted(&said),
        "each said once, and nothing else said"
    );
    w.nothing_ran();
}

#[test]
fn a_deck_to_try_things_on_says_a_session_it_cannot_reach_cannot_be_reached() {
    // (the Python asked the trial switch before it asked for a pane: a session that could not be reached was said to
    // be woken too, on the page and in the trial's note)
    let w = world();
    let m = made(vec![
        row("wk-far", "idle", "claude", Value::Null, json!({})),
        row(
            "wk-cx0",
            "idle",
            "codex",
            Value::Null,
            json!({"session": null}),
        ),
        idle("wk-idle"),
        row("wk-cx", "idle", "codex", Value::Null, json!({})),
    ]);
    assert_eq!(
        ["wk-far", "wk-cx0", "wk-idle", "wk-cx"].map(|n| m.mind.wake_how(n, false).unwrap()),
        [
            (false, "unreachable"),
            (false, "unreachable"),
            (true, ""),
            (true, "")
        ]
    );
    assert_eq!(
        m.rows.notes(),
        [
            "（试用，没有真的叫醒）wk-idle",
            "（试用，没有真的叫醒）wk-cx"
        ]
    );
    assert_eq!(
        line(m.mind.act("wake", &obj(json!({"id": "claude:wk-far"})))),
        (
            false,
            "wk-far 不在 Zellij 或 tmux 里，这里够不着它的终端：它下一次工作时读到".into()
        )
    );
    assert!(m.typer.names().is_empty() && m.rec.queued.lock().unwrap().is_empty());
    assert!(
        m.rec.viewed.lock().unwrap().is_empty(),
        "no terminal is asked by a deck to try things on"
    );
    w.nothing_ran();
}

// ---------- the part as a plugin: its actions through the web side, its loop ----------

#[test]
fn the_plugin_answers_the_page_and_looks_every_few_seconds() {
    use sturnus_deck::access::Access;
    use sturnus_deck::config::Config;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let m = made(vec![idle("wk-idle")]);
    // (a page a session wants shown, there before the part comes: its first look takes it)
    sturnus_mail::put(
        &sturnus_mail::path(&["shows", "01.json"]).unwrap(),
        &json!({"from": "wk-idle", "url": "http://127.0.0.1:1/"}),
        None,
    )
    .unwrap();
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
    let Made {
        rows,
        reports,
        typer,
        desk,
        model,
        rec,
        packer,
        filer,
        ..
    } = m;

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
            let a: Answer = web.handle(&req);
            serde_json::from_slice(&a.body).unwrap()
        };
        let (web_, rows_, desk_, typer_) = (web.clone(), rows.clone(), desk.clone(), typer.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(Config::load()))?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(rows_.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(Summed(reports.clone())) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(api::KEPT, Arc::new(typer_.clone() as Arc<dyn api::Kept>))?;
            ctx.provide(
                api::MATTERS,
                Arc::new(desk_.clone() as Arc<dyn api::Matters>),
            )?;
            ctx.provide(
                api::PACKAGE,
                Arc::new(packer.clone() as Arc<dyn api::Packs>),
            )?;
            ctx.provide(api::FILES, Arc::new(filer.clone() as Arc<dyn api::Files>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let part = mind::plugin(mind::Parts { world: rec.clone() });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        // (the first look, at once)
        for _ in 0..100 {
            if !desk.urls().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(desk.urls(), [json!("http://127.0.0.1:1/")]);
        // the service, as the sessions' part takes it late (a deck to try things on: nobody really woken)
        let part = root.get::<Arc<dyn api::Mind>>(api::MIND).unwrap();
        assert!(part.wake("wk-idle", false).unwrap());
        assert_eq!(part.ws_group(None), None);
        // the actions, each by its name
        assert_eq!(
            post("wake", json!({"id": "claude:wk-idle"})),
            json!({"ok": true, "msg": "已叫醒 wk-idle：它这就读信"})
        );
        assert_eq!(
            post("wake", json!({"id": "claude:nobody"})),
            json!({"ok": false, "msg": "找不到这个会话"})
        );
        assert_eq!(
            post("mail_read", json!({"mid": "0123456789ab"})),
            json!({"ok": false, "msg": "这封已经处理过了"})
        );
        assert_eq!(
            post("mail_reply", json!({"mid": "x"})),
            json!({"ok": false, "msg": "这封已经处理过了"})
        );
        assert!(typer.names().is_empty() && rec.queued.lock().unwrap().is_empty());
        assert!(
            rows.notes()
                .iter()
                .filter(|n| n.starts_with("（试用，没有真的叫醒）"))
                .count()
                >= 2
        );
        // (gone with the part)
        fiber.dispose().await;
        assert_eq!(
            post("wake", json!({"id": "claude:wk-idle"})),
            json!({"ok": false, "msg": "不认识的操作 wake"})
        );
    }));
    w.nothing_ran();
}

// ---------- the same steps gone through by the Python and by this ----------

const SIDE: &str = r#"
import glob, importlib.machinery, importlib.util, json, os, re, subprocess, sys, time, types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
A = S.A
root = sys.argv[2]
queued, typed, notes, shown, asked, viewed, ran = [], [], [], [], [], [], []
flags = {'queue_ok': True, 'seen': False, 'can_type': True, 'answer': None}


def wake_codex(e, text):
    """In amail's place: a Codex thread is never queued into; what would have been is written down."""
    queued.append([e['session'], text])
    return flags['queue_ok'], ''


def in_view(loc):
    viewed.append(loc)
    return flags['seen']


def ask_model(prompt, cfg, role='summary', *a, **k):
    asked.append([prompt, role])
    if flags['answer'] is None:
        raise RuntimeError('no model here')
    return flags['answer']


def no_program(argv, timeout=10, **kw):
    """In place of the terminals' run(): nothing is started."""
    ran.append(list(argv))
    return subprocess.CompletedProcess(argv, 1, '', '')


A.wake_codex, S.in_view, S.ask_model, S.T.run = wake_codex, in_view, ask_model, no_program
D = type('D', (), {n: S.Deck.__dict__[n] for n in (
    'ws_group', 'notify', 'wake', 'wake_how', 'wake_for', 'call_in', 'mind', 'watch', 'mail_of', 'route', 'act', 'WAKE_GAP', 'WAKE_REST', 'WAKE_MAX')})
d = D()
d.all, d.state, d.cfg = [], {}, {}
d.reports = types.SimpleNamespace(data={})
d.chan_at, d.chan_seen, d.woke = {}, {}, {}
d.prev, d.stopped, d.waking, d.checked, d.lock_seen = {}, {}, {}, {}, None
d.note = lambda text, ok=True: notes.append([text, ok])
d.find = lambda sid: next((x for x in d.all if x['id'] == sid), None)


def type_in(s, text, enter):
    typed.append([s['name'], text, enter])
    return flags['can_type'], ''


def show_page(r, ss=None, now=None):
    shown.append([r, sorted(ss or {})])
    if str(r.get('url')).endswith('/boom'):
        raise KeyError('boom')


d.type_in, d.show_page = type_in, show_page


def safe():
    """Nothing here reaches a session: amail's waking, the terminals, the typing and the model are the recorders."""
    assert A.wake_codex is wake_codex and S.in_view is in_view and S.ask_model is ask_model and S.T.run is no_program
    assert d.type_in is type_in and d.show_page is show_page and 'type_in' not in D.__dict__ and 'show_page' not in D.__dict__


safe()
assert S.DRY, 'a deck to try things on: it wakes nobody'
known = {'p-aaaaaaaaaaa1': '<C1>', 'p-aaaaaaaaaaa2': '<C2>'}


def seen():
    out = {'queued': queued[:], 'typed': typed[:], 'notes': notes[:], 'shown': shown[:], 'asked': asked[:], 'viewed': viewed[:]}
    for x in (queued, typed, notes, shown, asked, viewed):
        del x[:]
    return out


def box(name):
    out = {}
    for b in ('new', 'cur'):
        ms = [A.get(f) or {} for f in glob.glob(os.path.join(A.HOME, 'mail', name, b, '*.json'))]
        out[b] = sorted(([m.get('from'), m.get('text'), m.get('kind'), m.get('all')] for m in ms), key=json.dumps)
    return out


def left():
    return {x: sorted(os.listdir(os.path.join(A.HOME, x))) if os.path.isdir(os.path.join(A.HOME, x)) else None
            for x in ('watches', 'shows', 'route', 'locks')}


def waking():
    return {n: {'try': float(w['try']), 'ok': [float(t) for t in w['ok']], 'said': float(w['said'])} for n, w in sorted(d.waking.items())}


def age(by):
    for w in d.waking.values():
        w['try'] -= by
        w['said'] -= by
        w['ok'] = [t - by for t in w['ok']]
    d.woke = {n: [t - by for t in w] for n, w in d.woke.items()}
    d.stopped = {n: t - by for n, t in d.stopped.items()}
    d.checked = {k: (key, t - by) for k, (key, t) in d.checked.items()}
    d.chan_seen = {i: t - by for i, t in d.chan_seen.items()}
    if hasattr(d, 'pruned'):
        d.pruned -= by


def tag_user():
    ms = []
    for b in ('new', 'cur'):
        for f in glob.glob(os.path.join(A.HOME, 'mail', 'user', b, '*.json')):
            m = A.get(f) or {}
            if m.get('id') and m['id'] not in known:
                ms.append(m)
    for m in sorted(ms, key=lambda m: m['text']):
        known[m['id']] = f'<U{sum(1 for v in known.values() if v.startswith("<U")) + 1}>'


def near(v, now):
    """A time within two days of now, said as how far from now (both sides read the clock at their own moment)."""
    if isinstance(v, dict):
        return {k: near(x, now) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [near(x, now) for x in v]
    if isinstance(v, (int, float)) and not isinstance(v, bool) and abs(v - now) < 172800:
        return 'now%+d' % (round((v - now) / 10) * 10)
    return v


def said_of(r):
    text = json.dumps(near(r, time.time()))
    text = text.replace(json.dumps(root)[1:-1], '<R>')
    for real, tag in known.items():
        text = text.replace(real, tag)
    return json.loads(re.sub(r'\b\d\d:\d\d\b', '<HH:MM>', text))


plan = open(sys.argv[3], encoding='utf-8').read().replace('<R>', json.dumps(root)[1:-1])
out = []
for st in json.loads(plan):
    text = re.sub(r'"<NOW([+-]\d+)?>"', lambda m: repr(time.time() + int(m.group(1) or 0)), json.dumps(st))
    for real, tag in known.items():
        text = text.replace(tag, real)
    st = json.loads(text)
    do, r = st['do'], None
    if do == 'prompts':
        r = [S.UNTIL, S.ROUTE]
    elif do == 'started':
        S.STARTED = time.time() - st['ago']
    elif do == 'rows':
        d.all = st['rows']
    elif do == 'flags':
        flags.update(st['set'])
    elif do == 'dry':
        safe()
        S.DRY = st['on']
    elif do == 'ws_state':
        d.state = {'workspaces': [{'key': A.key_of('w', w['path']), 'name': os.path.basename(w['path']), 'groups': w['groups']} for w in st['spaces']]}
    elif do == 'reports':
        d.reports.data = st['data']
    elif do == 'send':
        r = A.send(st['frm'], st['to'], st['text'], st.get('kind'))
    elif do == 'wake_mail':
        r = A.wake_mail(st['me'], st['to'])
    elif do == 'chan':
        r = A.chan_ensure(st['ch'])
    elif do == 'join':
        A.join(st['name'], st['key'])
    elif do == 'post':
        m = A.post(st['frm'], st['key'], st['text'])
        r = [m['text'], m['to']]
    elif do == 'topic_new':
        t = A.topic_new(st['frm'], st['key'], st['title'], st['text'], st['invite'])
        r = [t['title'], t['members']]
    elif do == 'put':
        os.makedirs(os.path.dirname(st['p']), exist_ok=True)
        A.put(st['p'], st['v'])
    elif do == 'write':
        os.makedirs(os.path.dirname(st['p']), exist_ok=True)
        with open(st['p'], 'w', encoding='utf-8') as f:
            f.write(st['text'])
    elif do == 'mkdir':
        os.makedirs(st['p'], exist_ok=True)
    elif do == 'link':
        os.symlink(st['to'], st['p'])
    elif do == 'rm':
        os.remove(st['p'])
    elif do == 'ls':
        r = sorted(os.listdir(st['p'])) if os.path.isdir(st['p']) else None
    elif do == 'wake_how':
        r = [d.wake_how(st['name'], st['asked']), seen()]
    elif do == 'wake_for':
        r = [d.wake_for(st['name'], st['now']), seen()]
    elif do == 'notify':
        d.notify(st['to'], st['text'])
        r = seen()
    elif do == 'act':
        r = [d.act(st['what'], st['b'], st.get('lang')), seen()]
        S._REQ.lang = None
    elif do == 'mind':
        try:  # (as mind_loop has it)
            d.mind()
        except Exception as e:
            d.note(S.tx(f'amail 跟进出错：{e!r}', f'amail follow-up failed: {e!r}'), False)
        r = [seen(), left()]
    elif do == 'route':
        r = [d.route(st['r'], {s['name']: s for s in d.all}), seen()]
    elif do == 'mail_of':
        r = sorted(({k: v for k, v in m.items() if k != 'id'} for m in d.mail_of(st['name'])), key=json.dumps)
    elif do == 'ws_group':
        r = d.ws_group(st['proj']) or None
    elif do == 'box':
        r = box(st['name'])
    elif do == 'news':
        r = [[ch['key'], p['text']] for ch, p in A.news(st['name'], take=False)]
    elif do == 'waking':
        r = waking()
    elif do == 'age':
        age(st['by'])
    elif do == 'tag_user':
        tag_user()
    else:
        raise SystemExit(f'no such step: {do}')
    out.append(said_of(r))
safe()
assert not ran, f'a program was run: {ran}'
sys.stdout.write(json.dumps(out))
"#;

static HHMM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d\d:\d\d\b").unwrap());
static NOW_AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""<NOW([+-]\d+)?>""#).unwrap());

/// `json.dumps(s)[1:-1]`: text as it stands inside a JSON string.
fn inside(s: &str) -> String {
    let text = py::dumps(&json!(s), true);
    text[1..text.len() - 1].to_string()
}

/// What this side says of a step, as the Python's side says it: times near now said as how far from it, the test's
/// folder, the person's mail ids and the channels by the names both sides give them, clock times on a mail as `<HH:MM>`.
fn said_of(r: Value, root: &str, known: &[(String, String)]) -> Value {
    fn near(v: Value, now: f64) -> Value {
        match v {
            Value::Object(o) => {
                Value::Object(o.into_iter().map(|(k, x)| (k, near(x, now))).collect())
            }
            Value::Array(a) => Value::Array(a.into_iter().map(|x| near(x, now)).collect()),
            Value::Number(n) if n.as_f64().is_some_and(|n| (n - now).abs() < 172800.0) => {
                let off = ((n.as_f64().unwrap() - now) / 10.0).round() as i64 * 10;
                format!("now{off:+}").into()
            }
            v => v,
        }
    }
    let mut text = py::dumps(&near(r, now()), true).replace(&inside(root), "<R>");
    for (real, tag) in known {
        text = text.replace(real, tag);
    }
    py::loads(&HHMM.replace_all(&text, "<HH:MM>")).unwrap()
}

/// This side of the plan: the part over the stand-ins, rebuilt when the plan says when the deck started.
struct Side {
    m: RefCell<Made>,
    known: RefCell<Vec<(String, String)>>,
    dry: RefCell<Option<InUse>>,
}

impl Made {
    /// What the recorders took down since the last look (`seen()` of the Python's side).
    fn seen(&self) -> Value {
        let take = |v: &Mutex<Vec<Value>>| std::mem::take(&mut *v.lock().unwrap());
        let queued: Vec<Value> = std::mem::take(&mut *self.rec.queued.lock().unwrap())
            .into_iter()
            .map(|(s, t)| json!([s, t]))
            .collect();
        let typed: Vec<Value> = std::mem::take(&mut *self.typer.typed.lock().unwrap())
            .into_iter()
            .map(|(n, t, e)| json!([n, t, e]))
            .collect();
        let notes: Vec<Value> = std::mem::take(&mut *self.rows.notes.lock().unwrap())
            .into_iter()
            .map(|(t, ok)| json!([t, ok]))
            .collect();
        let shown: Vec<Value> = std::mem::take(&mut *self.desk.shown.lock().unwrap())
            .into_iter()
            .map(|(r, ss)| json!([r, ss]))
            .collect();
        let asked: Vec<Value> = std::mem::take(&mut *self.model.asked.lock().unwrap())
            .into_iter()
            .map(|(p, role)| json!([p, role]))
            .collect();
        json!({"queued": queued, "typed": typed, "notes": notes, "shown": shown, "asked": asked, "viewed": take(&self.rec.viewed)})
    }
}

fn box_of(name: &str) -> Value {
    let home = sturnus_mail::home().to_string_lossy().into_owned();
    let mut out = Obj::new();
    for b in ["new", "cur"] {
        let mut ms: Vec<Value> = py::glob(&format!("{home}/mail/{name}/{b}/*.json"))
            .iter()
            .map(|f| {
                let m = sturnus_mail::get(Path::new(f))
                    .filter(py::truthy)
                    .unwrap_or_else(|| json!({}));
                json!([m.get("from"), m.get("text"), m.get("kind"), m.get("all")])
            })
            .collect();
        ms.sort_by_key(|v| py::dumps(v, true));
        out.insert(b.into(), json!(ms));
    }
    Value::Object(out)
}

fn left() -> Value {
    let home = sturnus_mail::home();
    let mut out = Obj::new();
    for x in ["watches", "shows", "route", "locks"] {
        let d = home.join(x);
        let v = if d.is_dir() {
            let mut l: Vec<String> = std::fs::read_dir(&d)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            l.sort();
            json!(l)
        } else {
            Value::Null
        };
        out.insert(x.into(), v);
    }
    Value::Object(out)
}

impl Side {
    fn tag_user(&self) {
        let home = sturnus_mail::home().to_string_lossy().into_owned();
        let mut known = self.known.borrow_mut();
        let mut ms: Vec<Value> = vec![];
        for b in ["new", "cur"] {
            for f in py::glob(&format!("{home}/mail/user/{b}/*.json")) {
                let m = sturnus_mail::get(Path::new(&f)).unwrap_or(json!({}));
                let id = m["id"].as_str().unwrap_or("").to_string();
                if !id.is_empty() && !known.iter().any(|(r, _)| *r == id) {
                    ms.push(m);
                }
            }
        }
        ms.sort_by_key(|m| m["text"].as_str().unwrap_or("").to_string());
        for m in ms {
            let n = known.iter().filter(|(_, t)| t.starts_with("<U")).count() + 1;
            known.push((m["id"].as_str().unwrap().to_string(), format!("<U{n}>")));
        }
    }

    fn step(&self, st: &Value) -> Value {
        let s = |k: &str| {
            st[k]
                .as_str()
                .unwrap_or_else(|| panic!("{k} of {st}"))
                .to_string()
        };
        if s("do") == "started" {
            *self.m.borrow_mut() = made_since(vec![], now() - st["ago"].as_f64().unwrap());
            return Value::Null;
        }
        let m = self.m.borrow();
        match s("do").as_str() {
            "prompts" => json!([mind::UNTIL, mind::ROUTE]),
            "rows" => {
                m.rows.set(objs(&st["rows"]));
                Value::Null
            }
            "flags" => {
                for (k, v) in st["set"].as_object().unwrap() {
                    match k.as_str() {
                        "queue_ok" => m.rec.queue_ok.store(v.as_bool().unwrap(), Ordering::SeqCst),
                        "seen" => m.rec.seen.store(v.as_bool().unwrap(), Ordering::SeqCst),
                        "can_type" => m
                            .typer
                            .can_type
                            .store(v.as_bool().unwrap(), Ordering::SeqCst),
                        "answer" => *m.model.answer.lock().unwrap() = v.as_str().map(String::from),
                        other => panic!("no such flag {other}"),
                    }
                }
                Value::Null
            }
            "dry" => {
                *self.dry.borrow_mut() = None;
                if !st["on"].as_bool().unwrap() {
                    *self.dry.borrow_mut() = Some(InUse::new());
                }
                Value::Null
            }
            "ws_state" => {
                let spaces: Vec<Value> = st["spaces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| {
                        let p = w["path"].as_str().unwrap();
                        json!({"key": sturnus_mail::key_of("w", p), "name": py::basename(p), "groups": w["groups"]})
                    })
                    .collect();
                *m.rows.state.lock().unwrap() = Arc::new(obj(json!({"workspaces": spaces})));
                Value::Null
            }
            "reports" => {
                *m.reports.0.lock().unwrap() = obj(st["data"].clone());
                Value::Null
            }
            "send" => json!(
                sturnus_mail::send(&s("frm"), &s("to"), &s("text"), st["kind"].as_str(), false)
                    .unwrap()
            ),
            "wake_mail" => json!(sturnus_mail::wake_mail(&s("me"), &s("to")).unwrap()),
            "chan" => json!(sturnus_mail::chan_ensure(&obj(st["ch"].clone())).unwrap()),
            "join" => {
                sturnus_mail::join(&s("name"), &s("key"), None, false).unwrap();
                Value::Null
            }
            "post" => {
                let p = sturnus_mail::post(&s("frm"), &s("key"), &s("text"), None, None).unwrap();
                json!([p["text"], p["to"]])
            }
            "topic_new" => {
                let invite: Vec<String> = st["invite"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(py::py_str)
                    .collect();
                let t = sturnus_mail::topic_new(
                    &s("frm"),
                    &s("key"),
                    &s("title"),
                    &s("text"),
                    &invite,
                    None,
                )
                .unwrap();
                json!([t["title"], t["members"]])
            }
            "put" => {
                let p = s("p");
                std::fs::create_dir_all(Path::new(&p).parent().unwrap()).unwrap();
                sturnus_mail::put(Path::new(&p), &st["v"], None).unwrap();
                Value::Null
            }
            "write" => {
                let p = s("p");
                std::fs::create_dir_all(Path::new(&p).parent().unwrap()).unwrap();
                std::fs::write(&p, s("text")).unwrap();
                Value::Null
            }
            "mkdir" => {
                std::fs::create_dir_all(s("p")).unwrap();
                Value::Null
            }
            "link" => {
                std::os::unix::fs::symlink(s("to"), s("p")).unwrap();
                Value::Null
            }
            "rm" => {
                std::fs::remove_file(s("p")).unwrap();
                Value::Null
            }
            "ls" => {
                let p = s("p");
                if Path::new(&p).is_dir() {
                    let mut l: Vec<String> = std::fs::read_dir(&p)
                        .unwrap()
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect();
                    l.sort();
                    json!(l)
                } else {
                    Value::Null
                }
            }
            "wake_how" => {
                let (ok, why) = m
                    .mind
                    .wake_how(&s("name"), st["asked"].as_bool().unwrap())
                    .unwrap();
                json!([[ok, why], m.seen()])
            }
            "wake_for" => {
                let r = m
                    .mind
                    .wake_for(&s("name"), st["now"].as_f64().unwrap())
                    .unwrap();
                json!([r, m.seen()])
            }
            "notify" => {
                m.mind.notify(&s("to"), &s("text"), "question").unwrap();
                m.seen()
            }
            "act" => {
                let lang = (st["lang"] == "en").then_some(Lang::En);
                let r = with_lang(lang, || m.mind.act(&s("what"), &obj(st["b"].clone())));
                let r = match r.unwrap() {
                    (ok, Reply::Msg(t)) => json!([ok, t]),
                    (ok, Reply::Data(d)) => json!([ok, d]),
                };
                json!([r, m.seen()])
            }
            "mind" => {
                m.mind.mind_step();
                json!([m.seen(), left()])
            }
            "route" => {
                let mut ss = Obj::new();
                for x in m.rows.all().iter() {
                    ss.insert(py::py_str(&x["name"]), Value::Object(x.clone()));
                }
                json!([m.mind.route(&st["r"], &ss).unwrap(), m.seen()])
            }
            "mail_of" => {
                let mut ms: Vec<Value> = Minder::mail_of(&s("name"))
                    .unwrap()
                    .into_iter()
                    .map(|mut x| {
                        if let Some(o) = x.as_object_mut() {
                            o.shift_remove("id");
                        }
                        x
                    })
                    .collect();
                ms.sort_by_key(|v| py::dumps(v, true));
                json!(ms)
            }
            "ws_group" => json!(m.mind.ws_group(st["proj"].as_object())),
            "box" => box_of(&s("name")),
            "news" => {
                let items = sturnus_mail::news(&s("name"), false, false, None).unwrap();
                json!(
                    items
                        .iter()
                        .map(|(ch, p)| json!([ch["key"], p["text"]]))
                        .collect::<Vec<_>>()
                )
            }
            "waking" => {
                let all: BTreeMap<String, mind::Waking> = m.mind.waking().into_iter().collect();
                let mut out = Obj::new();
                for (n, w) in all {
                    out.insert(n, json!({"try": w.tried, "ok": w.ok, "said": w.said}));
                }
                Value::Object(out)
            }
            "age" => {
                m.mind.age(st["by"].as_f64().unwrap());
                Value::Null
            }
            "tag_user" => {
                drop(m);
                self.tag_user();
                Value::Null
            }
            other => panic!("no such step: {other}"),
        }
    }
}

/// A step whose result differs from the Python's by decision (fixed in 0.45.1): the fields its POINTERS name (JSON
/// pointers into the step's result) are not compared, the Rust's own test holding what they are now.
fn fixed(mut st: Value, pointers: &[&str]) -> Value {
    st["fixed"] = json!(pointers);
    st
}

/// The Python's side with the fields the plan's fixed steps name levelled: the Rust's value in its place.
fn levelled(plan: &[Value], py_side: &str, rust_side: &[Value]) -> String {
    let mut py_side: Value = py::loads(py_side).unwrap();
    for (i, st) in plan.iter().enumerate() {
        for p in st["fixed"].as_array().into_iter().flatten() {
            let p = p.as_str().unwrap();
            let mine = rust_side[i]
                .pointer(p)
                .unwrap_or_else(|| panic!("step {i} has no {p} here"))
                .clone();
            *py_side[i]
                .pointer_mut(p)
                .unwrap_or_else(|| panic!("step {i} has no {p} in the Python's side")) = mine;
        }
    }
    py::dumps(&py_side, true)
}

/// The plan gone through on both sides, each in a world of its own, and what each step gave compared.
fn both_sides(plan: Vec<Value>) {
    let held = p13::serial();
    let (_py_tmp, py_root) = make_world("mind-py");
    let plan_text = py::dumps(&json!(plan), true);
    let plan_file = py_root.join("plan.json");
    std::fs::write(&plan_file, &plan_text).unwrap();
    let py_side = p13::python(
        &py_root,
        SIDE,
        &[&py_root.to_string_lossy(), &plan_file.to_string_lossy()],
        &env_of(&py_root),
    );
    let ran = std::fs::read_to_string(py_root.join("ran.log")).unwrap_or_default();
    assert_eq!(ran, "", "the Python's side ran a program");
    drop(held);

    let w = world();
    let root = w.dir.to_string_lossy().into_owned();
    let side = Side {
        m: RefCell::new(made(vec![])),
        known: RefCell::new(vec![
            ("p-aaaaaaaaaaa1".into(), "<C1>".into()),
            ("p-aaaaaaaaaaa2".into(), "<C2>".into()),
        ]),
        dry: RefCell::new(None),
    };
    assert!(
        sturnus_base::paths::dry(),
        "a deck to try things on: it wakes nobody"
    );
    let mine: Value = py::loads(&plan_text.replace("<R>", &inside(&root))).unwrap();
    let mut rust_side = vec![];
    for st in mine.as_array().unwrap() {
        let text = py::dumps(st, true);
        let mut text = NOW_AT
            .replace_all(&text, |c: &regex::Captures| {
                let off: f64 = c.get(1).map_or(0.0, |o| o.as_str().parse().unwrap());
                format!("{:?}", now() + off)
            })
            .into_owned();
        for (real, tag) in side.known.borrow().iter() {
            text = text.replace(tag, real);
        }
        let r = side.step(&py::loads(&text).unwrap());
        rust_side.push(said_of(r, &root, &side.known.borrow()));
    }
    drop(side);
    w.nothing_ran();
    p13::same(&plan, &levelled(&plan, &py_side, &rust_side), &rust_side);
}

#[test]
fn waking_gone_through_by_the_python_and_by_this() {
    let pane4 = json!({"mux": "zellij", "session": "work", "pane": "4"});
    let r = |name: &str, state: &str, kind: &str, loc: Value, more: Value| {
        Value::Object(row(name, state, kind, loc, more))
    };
    let rows1 = json!([
        r(
            "wk-idle",
            "idle",
            "claude",
            pane(),
            json!({"cwd": "<R>/home/demo", "title": "Release", "summary": "tagging"})
        ),
        r(
            "wk-view",
            "idle",
            "claude",
            pane4.clone(),
            json!({"cwd": "<R>/home/demo/app"})
        ),
        r("wk-busy", "working", "claude", pane(), json!({})),
        r("wk-menu", "waiting", "claude", pane(), json!({})),
        r("wk-far", "idle", "claude", Value::Null, json!({})),
        r("wk-left", "ended", "claude", pane(), json!({})),
        r("wk-cx", "idle", "codex", Value::Null, json!({})),
        r("wk-unk", "idle", "claude", pane(), json!({"unknown": true})),
        r("wk-again", "idle", "claude", pane(), json!({})),
    ]);
    let wake_how =
        |name: &str, asked: bool| json!({"do": "wake_how", "name": name, "asked": asked});
    let flags = |set: Value| json!({"do": "flags", "set": set});
    let act = |what: &str, b: Value| json!({"do": "act", "what": what, "b": b});
    let act_en = |what: &str, b: Value| json!({"do": "act", "what": what, "b": b, "lang": "en"});
    let send = |frm: &str, to: &str, text: &str, kind: Value| json!({"do": "send", "frm": frm, "to": to, "text": text, "kind": kind});
    let bx = |name: &str| json!({"do": "box", "name": name});
    let mind = || json!({"do": "mind"});
    let age = |by: f64| json!({"do": "age", "by": by});
    let put = |p: &str, v: Value| json!({"do": "put", "p": format!("<R>/mail/{p}"), "v": v});
    let write =
        |p: &str, text: &str| json!({"do": "write", "p": format!("<R>/mail/{p}"), "text": text});
    let wake_for = |t: f64| json!({"do": "wake_for", "name": "wk-again", "now": t});
    let mut plan = vec![
        json!({"do": "prompts"}),
        json!({"do": "started", "ago": 100}),
        json!({"do": "rows", "rows": rows1}),
        // a deck to try things on: whom it would wake, and nobody woken
        wake_how("wk-none", false),
        wake_how("wk-left", false),
        wake_how("wk-busy", false),
        wake_how("wk-menu", false),
        // fixed in 0.45.1: one in no pane cannot be reached, and a deck to try things on says so where the Python said
        // it was woken (a_deck_to_try_things_on_says_a_session_it_cannot_reach_cannot_be_reached)
        fixed(wake_how("wk-far", false), &["/0", "/1/notes"]),
        wake_how("wk-unk", false),
        wake_how("wk-idle", false),
        wake_how("wk-cx", false),
        act("wake", json!({"id": "claude:wk-idle"})),
        json!({"do": "waking"}),
        // the deck in use, with the recorders in place
        json!({"do": "dry", "on": false}),
        wake_how("wk-idle", false),
        flags(json!({"seen": true})),
        wake_how("wk-view", false),
        wake_how("wk-view", true),
        flags(json!({"seen": false, "can_type": false})),
        wake_how("wk-idle", false),
        flags(json!({"can_type": true})),
        // a Codex thread: queued into, its mail taken only when that went
        send("lead", "wk-cx", "a note, by the way", json!("fyi")),
        send("lead", "wk-cx", "which branch?", Value::Null),
        flags(json!({"queue_ok": false})),
        wake_how("wk-cx", false),
        bx("wk-cx"),
        flags(json!({"queue_ok": true})),
        wake_how("wk-cx", false),
        bx("wk-cx"),
        wake_how("wk-cx", false),
        json!({"do": "chan", "ch": {"key": "<C1>", "name": "demo", "path": "<R>/home/demo", "kind": "project"}}),
        json!({"do": "join", "name": "wk-cx", "key": "<C1>"}),
        json!({"do": "join", "name": "lead", "key": "<C1>"}),
        json!({"do": "post", "frm": "lead", "key": "<C1>", "text": "hello @wk-cx, the build is green"}),
        json!({"do": "news", "name": "wk-cx"}),
        wake_how("wk-cx", false),
        json!({"do": "news", "name": "wk-cx"}),
        // tried again while the mail waits, with made-up times
        flags(json!({"seen": true})),
        wake_for(1000.0),
        flags(json!({"seen": false})),
    ];
    for t in [
        1010.0, 1021.0, 1100.0, 1142.0, 1263.0, 1384.0, 1505.0, 1626.0, 1747.0, 1807.0,
    ] {
        plan.push(wake_for(t));
    }
    plan.extend([
        json!({"do": "waking"}),
        wake_for(5447.0),
        json!({"do": "waking"}),
        // the person's word from a session's page, in both languages
        act("wake", json!({"id": "claude:wk-idle"})),
        act("wake", json!({"id": "claude:wk-busy"})),
        act("wake", json!({"id": "claude:wk-menu"})),
        act("wake", json!({"id": "claude:wk-far"})),
        act("wake", json!({"id": "claude:wk-left"})),
        act("wake", json!({"id": "claude:nobody"})),
        act("wake", json!({})),
        flags(json!({"can_type": false})),
        act("wake", json!({"id": "claude:wk-view"})),
        act_en("wake", json!({"id": "claude:wk-view"})),
        flags(json!({"can_type": true})),
        act_en("wake", json!({"id": "claude:wk-busy"})),
        act_en("wake", json!({"id": "claude:wk-menu"})),
        act_en("wake", json!({"id": "claude:wk-far"})),
        act_en("wake", json!({"id": "claude:wk-left"})),
        act_en("wake", json!({"id": "claude:wk-view"})),
        json!({"do": "waking"}),
        // mail to the person, read or answered
        send("wk-idle", "user", "is the release out?", json!("question")),
        send("wk-view", "user", "merged, by the way", Value::Null),
        json!({"do": "tag_user"}),
        act("mail_read", json!({"mid": "<U2>"})),
        bx("user"),
        act("mail_reply", json!({"mid": "<U1>", "text": "  "})),
        act("mail_reply", json!({"mid": "<U1>", "text": "  yes, v1.2 is out  "})),
        bx("user"),
        bx("wk-idle"),
        act("mail_read", json!({"mid": "zz"})),
        act("mail_read", json!({})),
        send("wk-view", "user", "and one more", Value::Null),
        json!({"do": "tag_user"}),
        act_en("mail_reply", json!({"mid": "<U3>", "text": "thanks"})),
        bx("wk-view"),
        // the group a project's new session goes to
        json!({"do": "ws_state", "spaces": [
            {"path": "<R>/home/ws1", "groups": ["tmux:alpha", "beta"]},
            {"path": "<R>/home/ws2", "groups": []}
        ]}),
        json!({"do": "ws_group", "proj": {"key": "p1", "workspace": "<R>/home/ws1"}}),
        json!({"do": "ws_group", "proj": {"workspace": "<R>/home/ws2"}}),
        json!({"do": "ws_group", "proj": {"workspace": "<R>/home/ws3"}}),
        json!({"do": "ws_group", "proj": {"workspace": ""}}),
        json!({"do": "ws_group", "proj": {}}),
        json!({"do": "ws_group", "proj": null}),
        // every mail a session was sent
        json!({"do": "mail_of", "name": "wk-cx"}),
        json!({"do": "mail_of", "name": "user"}),
        json!({"do": "mail_of", "name": "nobody"}),
        // the look: the watches, and who has just stopped
        age(1000.0),
        put("channels/<C1>/topics/abcdef.json", json!({"id": "abcdef", "title": "old", "by": "lead", "at": "<NOW-400000>", "members": ["lead"], "closed": true, "closed_at": "<NOW-300000>", "n": 1})),
        write("channels/<C1>/topics/abcdef.lock", ""),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging", "summary_at": "<NOW-500>"})),
            r("wk-view", "idle", "claude", pane4.clone(), json!({"title": "Tests", "summary": "running the suite", "said": "the suite runs", "summary_at": "<NOW-500>"})),
            r("wk-busy", "working", "claude", pane(), json!({"title": "Release", "summary": "tagging v1.2", "summary_at": "<NOW-500>"})),
            r("wk-done", "ended", "claude", pane(), json!({"summary": "all merged"})),
            r("wk-far", "idle", "claude", Value::Null, json!({})),
        ]}),
        json!({"do": "reports", "data": {"claude:wk-view": {"r": {"now": "running tests", "done": ["wrote the fix", "added a test"]}}}}),
        put("watches/w1.json", json!({"id": "w1", "by": "lead", "on": "wk-busy", "until": null, "about": "which branch?", "at": "<NOW-50>"})),
        put("watches/w2.json", json!({"id": "w2", "by": "lead", "on": "wk-done", "until": null, "about": null, "at": "<NOW-50>"})),
        put("watches/w3.json", json!({"id": "w3", "by": "lead", "on": "wk-gone", "until": null, "about": null, "at": "<NOW-4000>"})),
        put("watches/w4.json", json!({"id": "w4", "by": "lead", "on": "wk-idle", "until": "release out", "about": null, "at": "<NOW-90000>"})),
        put("watches/w5.json", json!({"id": "w5", "by": "lead", "on": "wk-view", "until": "the tests pass", "about": null, "at": "<NOW-50>"})),
        put("watches/w6.json", json!({"id": "w6", "by": "lead", "on": "wk-view", "until": null, "about": "ping?", "at": "<NOW-50>"})),
        flags(json!({"answer": "{\"met\": false, \"why\": \"not yet\"}"})),
        mind(),
        bx("lead"),
        json!({"do": "ls", "p": "<R>/mail/channels/<C1>/topics"}),
        send("wk-view", "lead", "pong", Value::Null),
        mind(),
        age(61.0),
        mind(),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging", "summary_at": "<NOW-500>"})),
            r("wk-view", "idle", "claude", pane4.clone(), json!({"title": "Tests", "summary": "all green", "said": "done", "summary_at": "<NOW-10>"})),
            r("wk-busy", "working", "claude", pane(), json!({"title": "Release", "summary": "tagging v1.2", "summary_at": "<NOW-500>"})),
            r("wk-far", "idle", "claude", Value::Null, json!({})),
        ]}),
        mind(),
        age(61.0),
        flags(json!({"answer": "Sure: {\"met\": true, \"why\": \"CI is green on the fix\"} done"})),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging", "summary_at": "<NOW-500>"})),
            r("wk-view", "idle", "claude", pane4.clone(), json!({"title": "Tests", "summary": "all green", "said": "done", "summary_at": "<NOW-5>"})),
            r("wk-busy", "working", "claude", pane(), json!({"title": "Release", "summary": "tagging v1.2", "summary_at": "<NOW-500>"})),
            r("wk-far", "idle", "claude", Value::Null, json!({})),
        ]}),
        mind(),
        bx("lead"),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging", "summary_at": "<NOW-500>"})),
            r("wk-busy", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging v1.2", "summary_at": "<NOW-500>"})),
        ]}),
        mind(),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging", "summary_at": "<NOW-500>"})),
            r("wk-busy", "idle", "claude", pane(), json!({"title": "Release", "summary": "tagging v1.2", "summary_at": "<NOW+5>"})),
        ]}),
        mind(),
        bx("lead"),
        // a watch that is no dict stops the look there, and is said. Fixed in 0.45.1: it is passed over and said once,
        // and the rest of the look goes on (a_file_in_the_mailbox_that_is_not_as_amail_writes_it_is_passed_over…);
        // what the look says of it is not compared
        put("watches/w7.json", json!([1, 2])),
        fixed(mind(), &["/0/notes"]),
        json!({"do": "rm", "p": "<R>/mail/watches/w7.json"}),
        // mail that should not wait wakes an idle reader; a note does not until it is made one to act on
        json!({"do": "rows", "rows": rows1}),
        age(1000.0),
        send("lead", "wk-far", "merged, by the way", Value::Null),
        send("lead", "wk-again", "merged too, by the way", Value::Null),
        send("lead", "wk-view", "please take the release over", json!("wake")),
        mind(),
        json!({"do": "wake_mail", "me": "lead", "to": "wk-far"}),
        json!({"do": "wake_mail", "me": "lead", "to": "wk-again"}),
        mind(),
        json!({"do": "waking"}),
        // pages sessions want shown
        write("shows/01.json", "{\"from\": \"wk-idle\", \"url\": \"http://127.0.0.1:1/\"}"),
        write("shows/03-0.json", "[1, 2]"),
        write("shows/03-1.json", "\"text\""),
        write("shows/03-2.json", "not json"),
        write("shows/03-3.json", ""),
        write("shows/03-4.json", "\u{feff}{\"url\": \"http://127.0.0.1:9/\"}"),
        write("shows/04.json", &format!("{{\"from\": \"a\", \"url\": \"http://127.0.0.1:1/{}\"}}", "a".repeat(9000))),
        json!({"do": "mkdir", "p": "<R>/mail/shows/05.json"}),
        write("elsewhere.txt", "{\"from\": \"a\", \"url\": \"http://127.0.0.1:1/linked\"}"),
        json!({"do": "link", "to": "<R>/mail/elsewhere.txt", "p": "<R>/mail/shows/06.json"}),
        write("shows/07.json", "{\"from\": \"a\", \"url\": \"http://127.0.0.1:1/boom\"}"),
        write("shows/08.json", "{\"from\": \"wk-view\", \"url\": \"http://127.0.0.1:2/\", \"name\": \"console\", \"for\": \"\"}"),
        mind(),
    ]);
    for i in 0..25 {
        plan.push(write(
            &format!("shows/m{i:02}.json"),
            &format!("{{\"url\": \"http://127.0.0.1:{}/\"}}", 3000 + i),
        ));
    }
    plan.extend([
        mind(),
        mind(),
        // notes to all: to the sessions a model picks, else everyone
        age(1000.0),
        json!({"do": "rows", "rows": [
            r("wk-idle", "idle", "claude", pane(), json!({"cwd": "<R>/home/demo", "title": "Release", "summary": "tagging"})),
            r("wk-view", "idle", "claude", pane4.clone(), json!({"cwd": "<R>/home/demo/app", "title": "Tests"})),
            r("wk-busy", "working", "claude", pane(), json!({"cwd": "/elsewhere"})),
            r("wk-far", "idle", "claude", Value::Null, json!({})),
            r("wk-left", "ended", "claude", pane(), json!({})),
            r("wk-unk", "idle", "claude", pane(), json!({"unknown": true})),
            r("wk-quiet", "idle", "claude", pane(), json!({"stale": true})),
            r("wk-cx", "idle", "codex", Value::Null, json!({})),
        ]}),
        put("route/r1.json", json!({"from": "wk-idle", "text": "release at five", "kind": "fyi"})),
        flags(json!({"answer": "{\"to\": [\"wk-view\", \"nobody\"]}"})),
        mind(),
        bx("wk-view"),
        put("route/r2.json", json!({"from": "wk-idle", "text": "all hands"})),
        flags(json!({"answer": null})),
        mind(),
        bx("wk-far"),
        bx("wk-cx"),
        flags(json!({"answer": "{\"to\": \"wk-view\"}"})),
        // fixed in 0.45.1: one text is one name, where the Python took its letters and sent the note to nobody
        // (a_note_to_all_named_by_one_text_goes_to_that_one_and_one_naming_nobody_here_to_everyone)
        fixed(
            json!({"do": "route", "r": {"from": "wk-busy", "text": "t"}}),
            &["/0"],
        ),
        flags(json!({"answer": "{\"to\": 5}"})),
        json!({"do": "route", "r": {"from": "wk-busy", "text": "t"}}),
        flags(json!({"answer": "{\"to\": {\"wk-view\": 1}}"})),
        json!({"do": "route", "r": {"from": "wk-busy", "text": "t"}}),
        flags(json!({"answer": "no json here"})),
        json!({"do": "route", "r": {"from": "wk-busy", "text": "t"}}),
        flags(json!({"answer": "{\"to\": [[1]]}"})),
        json!({"do": "route", "r": {"from": "wk-busy", "text": "t"}}),
        json!({"do": "route", "r": {"from": "nobody", "text": "t", "kind": "question"}}),
        // a channel's calls
        age(1000.0),
        json!({"do": "rows", "rows": [
            r("wk-view", "idle", "claude", pane4.clone(), json!({})),
            r("wk-idle", "idle", "claude", pane(), json!({})),
            r("wk-far", "idle", "claude", Value::Null, json!({})),
        ]}),
        json!({"do": "chan", "ch": {"key": "<C2>", "name": "room", "path": "<R>/home/room", "kind": "project"}}),
        json!({"do": "join", "name": "wk-view", "key": "<C2>"}),
        json!({"do": "join", "name": "wk-idle", "key": "<C2>"}),
        json!({"do": "join", "name": "lead", "key": "<C2>"}),
        json!({"do": "join", "name": "wk-far", "key": "<C2>"}),
        json!({"do": "post", "frm": "wk-idle", "key": "<C2>", "text": "over to @wk-view"}),
        mind(),
        json!({"do": "post", "frm": "wk-idle", "key": "<C2>", "text": "@wk-view again"}),
        mind(),
        age(61.0),
        json!({"do": "post", "frm": "wk-idle", "key": "<C2>", "text": "@wk-view, a third time"}),
        mind(),
        age(61.0),
        json!({"do": "topic_new", "frm": "lead", "key": "<C2>", "title": "release plan", "text": "who takes it?", "invite": ["wk-idle"]}),
        mind(),
        age(61.0),
        json!({"do": "post", "frm": "lead", "key": "<C2>", "text": "@all standup in five"}),
        mind(),
        age(61.0),
        json!({"do": "post", "frm": "wk-view", "key": "<C2>", "text": "@all on it"}),
        mind(),
        json!({"do": "news", "name": "wk-view"}),
        // push locks let go: those they turned away told
        put("locks/aaaaaaaaaaaa.json", json!({"repo": "<R>/home/demo", "branch": "main", "holder": "wk-busy", "since": "<NOW-100>", "note": "", "waiters": ["wk-view", "wk-far"]})),
        put("locks/bbbbbbbbbbbb.json", json!({"repo": "<R>/home/room", "branch": "dev", "holder": "wk-idle", "waiters": ["wk-far"]})),
        put("locks/cccccccccccc.json", json!({"repo": "<R>/home/x", "branch": "x", "holder": "wk-idle", "waiters": []})),
        put("locks/dddddddddddd.json", json!({"repo": "<R>/home/y", "branch": "y", "holder": "wk-idle", "waiters": ["wk-view"]})),
        mind(),
        json!({"do": "rm", "p": "<R>/mail/locks/aaaaaaaaaaaa.json"}),
        put("locks/bbbbbbbbbbbb.json", json!({"repo": "<R>/home/room", "branch": "dev", "holder": "wk-view", "waiters": []})),
        json!({"do": "rm", "p": "<R>/mail/locks/cccccccccccc.json"}),
        age(61.0),
        mind(),
        bx("wk-view"),
        bx("wk-far"),
        json!({"do": "notify", "to": "wk-idle", "text": "a word from the deck"}),
        bx("wk-idle"),
        json!({"do": "waking"}),
        // the trial switch on again: whom it would wake, said; nobody woken
        json!({"do": "dry", "on": true}),
        age(1000.0),
        send("lead", "wk-idle", "one more question?", Value::Null),
        // fixed in 0.45.1: wk-far (in no pane) still has the question of the lock let go unread; it cannot be reached,
        // and the Python's trial said it was woken and counted the wake (the same test as above)
        fixed(mind(), &["/0/notes"]),
        fixed(json!({"do": "waking"}), &["/wk-far/ok"]),
    ]);
    both_sides(plan);
}
