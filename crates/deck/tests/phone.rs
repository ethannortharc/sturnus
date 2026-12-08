//! The phone's side (the part `phone`). The Python's tests of it, ported under their own names (`tests/test_phone.py`:
//! `Items`, `Answers`, `Hooks`; `tests/test_app.py`: `View`, `Keys`); its routes through the web side with the plugin
//! loaded in the kernel; and every view and answer gone through by the Python and by this on the same made-up state, in
//! both languages (`phone_cross/side.py`).
//!
//! Every test runs in folders of its own, named by the environment as a trial deck's are: no test reads the person's
//! record, mailbox, registry or conversations, and nothing is typed into a pane: the sessions that last are a stand-in
//! that records what it was asked to type.

#![recursion_limit = "512"] // (the made-up state of the cross test is one `json!`)

mod p13;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sturnus_base::{Lang, py, with_lang};
use sturnus_deck::access::Access;
use sturnus_deck::api::{self, Obj};
use sturnus_deck::phone::{self, PhoneSide, With};
use sturnus_deck::tailnet::Tailnet;
use sturnus_deck::web::Reply;
use sturnus_store::Book;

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
        ("AMAIL_NAME", "phone-test".into()),
        // (the system's own folders: python3; neither Zellij nor tmux, nor any agent, nor Tailscale)
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    ]
}

fn world() -> World {
    let held = p13::serial();
    let (tmp, dir) = p13::root("phone");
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
        "STURNUS_NEW",
        "STURNUS_SESSION",
        "X_LANG",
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
}

fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

/// `{**a, **b}`
fn over(mut a: Obj, b: Value) -> Obj {
    a.extend(obj(b));
    a
}

// ---------- stand-ins for the other parts ----------

/// The projects: only their names, by key (`deck.projects.known`).
#[derive(Default)]
struct Known(Mutex<Obj>);

impl api::Projects for Known {
    fn known(&self) -> Obj {
        unimplemented!()
    }
    fn known_of(&self, key: &str) -> Option<Obj> {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .and_then(Value::as_object)
            .cloned()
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
        unimplemented!()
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

/// The sessions' part: the state a test gives it, what it was told, the words said through it (`act('say', …)`), and
/// its telling of news.
struct Deck {
    state: Mutex<Arc<Obj>>,
    known: Arc<Known>,
    notes: Mutex<Vec<(String, bool)>>,
    said: Mutex<Vec<Obj>>,
    /// What `say` answers: (ok, a line or a dict).
    say_back: Mutex<(bool, Value)>,
    changed: (Mutex<u64>, Condvar),
}

impl Default for Deck {
    fn default() -> Deck {
        Deck {
            state: Mutex::new(Arc::new(obj(json!({"sessions": []})))),
            known: Arc::default(),
            notes: Mutex::default(),
            said: Mutex::default(),
            say_back: Mutex::new((true, json!("said"))),
            changed: (Mutex::new(0), Condvar::new()),
        }
    }
}

impl Deck {
    fn set_state(&self, st: Obj) {
        *self.state.lock().unwrap() = Arc::new(st);
    }

    /// `deck.state.update(…)`
    fn update(&self, more: Obj) {
        let mut st = self.state.lock().unwrap();
        let mut now = (**st).clone();
        now.extend(more);
        *st = Arc::new(now);
    }
}

impl api::Sessions for Deck {
    fn find(&self, sid: &str) -> Option<Obj> {
        let st = self.state.lock().unwrap().clone();
        st["sessions"]
            .as_array()?
            .iter()
            .filter_map(Value::as_object)
            .find(|s| s.get("id").and_then(Value::as_str) == Some(sid))
            .cloned()
    }
    fn find_name(&self, _name: &str) -> Option<Obj> {
        unimplemented!()
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn say(&self, b: &Obj) -> anyhow::Result<api::Done> {
        self.said.lock().unwrap().push(b.clone());
        let (ok, back) = self.say_back.lock().unwrap().clone();
        Ok(match back {
            Value::Object(d) => (ok, Reply::Data(d)),
            v => (ok, Reply::Msg(v.as_str().unwrap_or("").to_string())),
        })
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        unimplemented!()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        unimplemented!()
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
        *self.changed.0.lock().unwrap() += 1;
        self.changed.1.notify_all();
    }
    fn changed_wait(&self, secs: f64) {
        let told = self.changed.0.lock().unwrap();
        let was = *told;
        let wait = Duration::try_from_secs_f64(secs).unwrap_or(Duration::ZERO);
        let _unused = self
            .changed
            .1
            .wait_timeout_while(told, wait, |n| *n == was)
            .unwrap();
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
        self.known.clone()
    }
    fn talk_all(&self) -> Vec<Obj> {
        unimplemented!()
    }
}

/// The sessions' stories (`deck.stories`): what a test gives as written, what was asked for, and each one's view as
/// the tests' stand-in has it.
#[derive(Default)]
struct Told {
    data: Mutex<Obj>,
    asked: Mutex<Vec<String>>,
}

impl Told {
    fn asked(&self) -> Vec<String> {
        let mut a = self.asked.lock().unwrap().clone();
        a.sort();
        a
    }
}

impl api::Stories for Told {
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
        Told::asked(self)
    }
    fn asked_add(&self, sid: &str) {
        let mut a = self.asked.lock().unwrap();
        if !a.iter().any(|x| x == sid) {
            a.push(sid.into());
        }
    }
    fn busy(&self) -> Option<String> {
        unimplemented!()
    }
    fn latest(&self, _n: usize) -> Vec<Obj> {
        unimplemented!()
    }
    fn view(&self, sid: &str) -> Obj {
        obj(json!({"turns": [], "topics": [], "for": sid}))
    }
}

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

/// The tasks' part: the task each session is on (`deck.tasks_current`).
#[derive(Default)]
struct Current(Mutex<Obj>);

impl api::Tasks for Current {
    fn scope_at(&self, _folder: &str) -> Option<(String, String)> {
        unimplemented!()
    }
    fn scope_of(&self, _s: &Obj) -> Option<(String, String)> {
        unimplemented!()
    }
    fn task_brief(&self, _t: &Obj) -> String {
        unimplemented!()
    }
    fn tasks_tick(&self, _sessions: &[Obj]) -> Vec<Obj> {
        unimplemented!()
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn tasks_current(&self) -> Obj {
        self.0.lock().unwrap().clone()
    }
}

/// The sessions that last: their pages as a test gives them (`deck.kept_page`), what the page lists of each
/// (`deck.kept`), and what it was asked to type (into no pane).
struct Lasting {
    pages: Mutex<Obj>,
    meta: Mutex<Obj>,
    typed: Mutex<Vec<(String, String, bool)>>,
    type_back: Mutex<(bool, String)>,
    refreshed: Mutex<usize>,
}

impl Default for Lasting {
    fn default() -> Lasting {
        Lasting {
            pages: Mutex::default(),
            meta: Mutex::default(),
            typed: Mutex::default(),
            type_back: Mutex::new((true, "typed".into())),
            refreshed: Mutex::default(),
        }
    }
}

impl api::Kept for Lasting {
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
        let sid = s
            .and_then(|s| s.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.typed
            .lock()
            .unwrap()
            .push((sid, text.to_string(), enter));
        self.type_back.lock().unwrap().clone()
    }
    fn kept_page(&self, kid: &str) -> anyhow::Result<Option<Obj>> {
        Ok(self
            .pages
            .lock()
            .unwrap()
            .get(kid)
            .and_then(Value::as_object)
            .cloned())
    }
    fn kept(&self) -> Arc<Obj> {
        Arc::new(self.meta.lock().unwrap().clone())
    }
    fn kept_of(&self, kid: &str) -> Option<Obj> {
        self.meta
            .lock()
            .unwrap()
            .get(kid)
            .and_then(Value::as_object)
            .cloned()
    }
}

/// This machine on its tailnet: the name a test gives it.
#[derive(Default)]
struct Named(Mutex<Option<String>>);

impl Tailnet for Named {
    fn this(&self) -> (Option<String>, Option<String>) {
        (self.0.lock().unwrap().clone(), None)
    }
    fn ips(&self) -> Vec<String> {
        vec![]
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// What Claude Code's registry and amail's board say this moment, as a test says (`S.phone_now = lambda s: …`).
type Moment = Arc<Mutex<(Option<Obj>, Obj)>>;

// ---------- the part, made for a test ----------

struct Made {
    side: Arc<PhoneSide>,
    deck: Arc<Deck>,
    told: Arc<Told>,
    current: Arc<Current>,
    lasting: Arc<Lasting>,
    book: Arc<Book>,
    access: Arc<Access>,
    named: Arc<Named>,
    moment: Moment,
}

/// The part over stand-ins, the record of the world, and `phone_now` as the test says (or, with REAL, the one that
/// reads the world's registry and board).
fn made_with(w: &World, real: bool) -> Made {
    let (deck, told, current, lasting, named) = (
        Arc::new(Deck::default()),
        Arc::new(Told::default()),
        Arc::new(Current::default()),
        Arc::new(Lasting::default()),
        Arc::new(Named::default()),
    );
    let book = Arc::new(Book::new(Some(&w.dir.join("state/sessions.db"))).unwrap());
    let access = Arc::new(Access::open(&w.dir.join("conf/access.json")).unwrap());
    let moment: Moment = Arc::default();
    let m = moment.clone();
    let now: phone::Now = if real {
        Arc::new(phone::phone_now)
    } else {
        Arc::new(move |_s: &Obj| Ok(m.lock().unwrap().clone()))
    };
    let side = Arc::new(PhoneSide::new(With {
        book: book.clone(),
        access: access.clone(),
        tailnet: named.clone(),
        sessions: deck.clone(),
        summaries: Arc::new(Summed(told.clone())),
        tasks: current.clone(),
        kept: lasting.clone(),
        now,
        version: "0.0.0-test".into(),
    }));
    Made {
        side,
        deck,
        told,
        current,
        lasting,
        book,
        access,
        named,
        moment,
    }
}

fn made(w: &World) -> Made {
    made_with(w, false)
}

/// A session in the record (as `book.learn` makes one): its id.
fn record(book: &Book, name: &str) -> String {
    book.learn(
        &[json!({"kind": "claude", "conv": format!("conv-{name}"), "path": "", "folder": "/r/x", "began": 1_700_000_000,
                 "at": 1_700_000_400, "title": "T", "name": name})],
        None,
    )
    .unwrap();
    book.all()
        .unwrap()
        .into_iter()
        .find(|k| k["name"] == name)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Whether the person has looked at a session of the record since its last reply (`seen` set).
fn seen(book: &Book, kid: &str) -> bool {
    book.get(kid).unwrap().unwrap()["seen"].is_number()
}

fn rows(v: &[Obj]) -> Vec<Value> {
    v.iter().cloned().map(Value::Object).collect()
}

fn ids(items: &[Obj], k: &str) -> Vec<Value> {
    items.iter().map(|i| i[k].clone()).collect()
}

// ---------- tests/test_phone.py ----------

const PANE: &str = r#"{"mux": "zellij", "session": "work", "pane": "3"}"#;

fn pane() -> Value {
    serde_json::from_str(PANE).unwrap()
}

fn bash() -> Value {
    json!({"tool": "Bash", "input": {"command": "touch columba-one.txt", "description": "Create empty file"}, "use": "toolu_1", "at": 100})
}

fn question() -> Value {
    json!({"tool": "AskUserQuestion", "use": "toolu_2", "at": 200, "input": {"questions": [
        {"question": "Which colour?", "header": "Colour", "multiSelect": false,
         "options": [{"label": "Red"}, {"label": "Green"}, {"label": "Blue"}]}]}})
}

fn groups() -> Obj {
    obj(json!({"work": {"clients": 1}}))
}

/// `session(**kw)` of tests/test_phone.py.
fn session(kw: Value) -> Obj {
    let mut s = obj(json!({
        "id": "claude:abc", "name": "work-1", "kind": "claude", "state": "idle", "since": 50, "at": 60, "loc": pane(),
        "title": "", "needs_you": "", "asks": [], "tool": null, "tool_at": null, "tool_end": null,
    }));
    if kw["state"] == "waiting" {
        // (as collect leaves one Claude Code says waits, in a pane found now)
        s.extend(obj(
            json!({"prompting": true, "cc_status": "waiting", "cc_since": 90, "loc_live": true}),
        ));
    }
    s.extend(obj(kw));
    s
}

fn items(sessions: &[Obj]) -> Vec<Obj> {
    phone::phone_items(&rows(sessions), &|_| String::new(), &groups())
}

fn action_ids(it: &Obj) -> Vec<String> {
    it["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_string())
        .collect()
}

// ----- class Items -----

#[test]
fn test_a_permission_prompt_says_what_it_is_for_and_offers_yes_and_no() {
    let _w = world();
    let [it]: [Obj; 1] = items(&[session(
        json!({"state": "waiting", "asking": bash(), "title": "Fix the build"}),
    )])
    .try_into()
    .unwrap();
    assert_eq!(it["kind"], "permission");
    assert_eq!(it["level"], "urgent");
    assert!(
        it["body"]
            .as_str()
            .unwrap()
            .contains("touch columba-one.txt")
    );
    assert_eq!(action_ids(&it), ["allow", "deny"]);
    assert_eq!(it["open_url"], "/#/s/claude%3Aabc");
    assert_eq!(it["meta"], "work-1");
}

#[test]
fn test_the_id_names_the_prompt_so_a_later_prompt_is_another_item() {
    let _w = world();
    let id = |asking: Value| {
        items(&[session(json!({"state": "waiting", "asking": asking}))])[0]["id"].clone()
    };
    let a = id(bash());
    let again = id(bash().clone());
    let mut later = bash();
    later["use"] = json!("toolu_9");
    assert_eq!(a, again);
    assert_ne!(a, id(later));
}

#[test]
fn test_one_question_with_one_answer_offers_its_options() {
    let _w = world();
    let [it]: [Obj; 1] = items(&[session(json!({"state": "waiting", "asking": question()}))])
        .try_into()
        .unwrap();
    assert_eq!(it["kind"], "question");
    assert_eq!(it["body"], "Which colour?");
    let acts: Vec<(Value, Value)> = it["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["id"].clone(), a["label"].clone()))
        .collect();
    assert_eq!(
        acts,
        [
            (json!("o1"), json!("Red")),
            (json!("o2"), json!("Green")),
            (json!("o3"), json!("Blue"))
        ]
    );
}

#[test]
fn test_several_questions_or_several_answers_are_only_opened() {
    let _w = world();
    let mut many = question();
    let q = many["input"]["questions"][0].clone();
    many["input"]["questions"] = json!([q, q]);
    let mut multi = question();
    multi["input"]["questions"][0]["multiSelect"] = json!(true);
    for asking in [many, multi] {
        let [it]: [Obj; 1] = items(&[session(json!({"state": "waiting", "asking": asking}))])
            .try_into()
            .unwrap();
        assert_eq!((&it["kind"], &it["actions"]), (&json!("menu"), &json!([])));
        assert!(it["body"].as_str().unwrap().contains("Which colour?"));
    }
}

#[test]
fn test_a_plan_is_shown_not_approved() {
    let _w = world();
    let [it]: [Obj; 1] = items(&[session(
        json!({"state": "waiting", "asking": {"tool": "ExitPlanMode", "input": {"plan": "Step one"}, "use": "u", "at": 1}}),
    )])
    .try_into()
    .unwrap();
    assert_eq!(
        (&it["kind"], &it["body"], &it["actions"]),
        (&json!("menu"), &json!("Step one"), &json!([]))
    );
}

#[test]
fn test_codex_at_a_prompt_and_a_prompt_with_no_details_are_only_opened() {
    let _w = world();
    for s in [
        session(
            json!({"kind": "codex", "id": "codex:x", "state": "waiting", "waiting_for": "Bash"}),
        ),
        session(json!({"state": "waiting", "waiting_for": "Claude needs your permission"})),
    ] {
        let [it]: [Obj; 1] = items(&[s]).try_into().unwrap();
        assert_eq!(it["actions"], json!([]));
    }
}

#[test]
fn test_a_codex_prompt_says_what_it_is_for_though_it_is_not_answered_from_here() {
    let _w = world();
    let [it]: [Obj; 1] = items(&[session(
        json!({"kind": "codex", "id": "codex:x", "state": "waiting", "waiting_for": "Bash", "asking": bash()}),
    )])
    .try_into()
    .unwrap();
    assert_eq!((&it["kind"], &it["actions"]), (&json!("menu"), &json!([])));
    assert!(
        it["body"]
            .as_str()
            .unwrap()
            .contains("touch columba-one.txt")
    );
}

#[test]
fn test_keys_are_offered_only_where_they_would_reach_this_prompt() {
    let _w = world();
    let acts = |kw: Value| {
        let s = session(Value::Object(over(
            obj(json!({"state": "waiting", "asking": bash()})),
            kw,
        )));
        action_ids(&items(&[s])[0])
    };
    assert_eq!(acts(json!({})), ["allow", "deny"]);
    assert!(
        acts(json!({"loc": null, "loc_live": false})).is_empty(),
        "no pane"
    );
    assert!(
        acts(json!({"loc_live": false})).is_empty(),
        "only the pane amail saw, not one found now"
    );
    assert!(
        acts(json!({"cc_status": "busy"})).is_empty(),
        "Claude Code says it is working: answered in the terminal"
    );
    assert!(
        acts(json!({"cc_status": null})).is_empty(),
        "not in Claude Code's registry"
    );
    let mut many = bash();
    many["many"] = json!(true);
    assert!(
        acts(json!({"asking": many})).is_empty(),
        "more than one prompt open"
    );
    assert!(
        acts(json!({"cc_since": 200})).is_empty(),
        "the prompt on record is older than this wait"
    );
    let mut other = pane();
    other["session"] = json!("other");
    assert!(
        acts(json!({"loc": other})).is_empty(),
        "a Zellij group with no client"
    );
    assert_eq!(
        acts(json!({"loc": {"mux": "tmux", "sock": "/tmp/x", "pane": "%1"}})),
        ["allow", "deny"]
    );
}

#[test]
fn test_the_id_changes_with_what_the_prompt_is_for() {
    let _w = world();
    let a = items(&[session(json!({"state": "waiting", "asking": bash()}))])[0]["id"].clone();
    let mut other = bash();
    other["input"] = json!({"command": "rm -rf build"});
    let b = items(&[session(json!({"state": "waiting", "asking": other}))])[0]["id"].clone();
    assert_ne!(a, b);
}

#[test]
fn test_a_reply_not_read_yet_is_there_to_answer_or_to_mark_read() {
    let _w = world();
    let [it]: [Obj; 1] = items(&[session(
        json!({"unseen": true, "replied": 70, "summary": "The build is green", "title": "Fix the build"}),
    )])
    .try_into()
    .unwrap();
    assert_eq!(
        (&it["kind"], &it["level"], &it["title"], &it["body"]),
        (
            &json!("reply"),
            &json!("attention"),
            &json!("Fix the build 回复了"),
            &json!("The build is green")
        )
    );
    assert_eq!(action_ids(&it), ["reply", "done"]);
    assert!(it["actions"][0].get("text").is_some());
    let later = items(&[session(
        json!({"unseen": true, "replied": 80, "summary": "The build is green"}),
    )])[0]["id"]
        .clone();
    assert_ne!(it["id"], later, "its next reply is another item");
}

#[test]
fn test_what_a_summary_reads_into_its_last_words_is_no_item() {
    let _w = world();
    // (half of all sessions end on a line that reads like a request: that waits on nobody, and stays after the person
    // has moved on)
    assert!(
        items(&[
            session(
                json!({"needs_you": "Pick a name", "asks": [{"id": "k1", "what": "Pick a name"}], "status": "waiting_user"})
            ),
            session(json!({"id": "claude:r", "status": "review"})),
            session(json!({"id": "claude:b", "status": "blocked"})),
            session(json!({"id": "claude:w", "state": "working", "needs_you": "Look at the result"})),
        ])
        .is_empty()
    );
    assert!(
        items(&[session(json!({"unseen": true, "parent_id": "claude:abc"}))]).is_empty(),
        "a sub-agent's words are its starter's to read"
    );
}

#[test]
fn test_ended_hidden_and_quiet_sessions_are_left_out_and_prompts_come_first() {
    let _w = world();
    let out = items(&[
        session(json!({"state": "ended", "unseen": true})),
        session(json!({"hidden": true, "unseen": true})),
        session(json!({"id": "claude:q"})),
        session(json!({"id": "claude:n", "unseen": true, "replied": 999})),
        session(json!({"id": "claude:p", "state": "waiting", "asking": bash()})),
    ]);
    assert_eq!(ids(&out, "session"), [json!("claude:p"), json!("claude:n")]);
}

#[test]
fn test_the_summary_counts_what_waits_and_what_works() {
    let _w = world();
    let sessions = [
        session(json!({"id": "claude:p", "state": "waiting", "asking": bash()})),
        session(json!({"id": "claude:w", "state": "working"})),
        session(json!({"id": "claude:i"})),
    ];
    let sm = phone::phone_summary(&rows(&sessions), &items(&sessions));
    assert_eq!(
        (&sm["status"], &sm["needs_me"]),
        (&json!("attention"), &json!(1))
    );
    let values: Vec<Value> = sm["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["value"].clone())
        .collect();
    assert_eq!(values, [json!("1"), json!("1"), json!("3")]);
    assert_eq!(
        phone::phone_summary(&rows(&[session(json!({}))]), &[])["status"],
        "ok"
    );
    let read = [session(json!({"unseen": true, "replied": 70}))];
    let sm = phone::phone_summary(&rows(&read), &items(&read));
    assert_eq!(
        (&sm["status"], &sm["needs_me"], &sm["headline"]),
        (&json!("ok"), &json!(0), &json!("1 条新回复")),
        "a reply to read waits on nobody"
    );
}

// ----- class Answers -----

/// `Deck(sessions, registry, board)` of tests/test_phone.py: the part over the sessions given, with Claude Code's
/// registry and amail's board saying, this moment, what the test says, in the world's own folders where the real
/// `phone_now` reads them. A session whose `kept` is "s-1" is given a session of the record in its place.
fn answering(
    w: &World,
    mut sessions: Vec<Obj>,
    registry: Option<&str>,
    board: Option<Value>,
) -> (Made, String) {
    let m = made_with(w, true);
    let kid = record(&m.book, "lasting-1");
    for s in &mut sessions {
        if s.get("kept") == Some(&json!("s-1")) {
            s.insert("kept".into(), kid.clone().into());
        }
    }
    let s = sessions[0].clone();
    let name = s["name"].as_str().unwrap();
    let reg = Path::new(&w.p("claude")).join(format!("{}.json", std::process::id()));
    match registry {
        Some(status) => sturnus_base::put(
            &reg,
            &json!({"pid": std::process::id(), "name": name, "status": status}),
            false,
        )
        .unwrap(),
        None => {
            let _ = std::fs::remove_file(&reg);
        }
    }
    let mut entry = board.unwrap_or_else(|| {
        json!({"state": if s["state"] == "waiting" { "waiting" } else { "idle" }, "asking": s.get("asking")})
    });
    entry["name"] = json!(name);
    let f = sturnus_mail::path(&["board", &format!("{name}.json")]).unwrap();
    sturnus_base::put(&f, &entry, false).unwrap();
    m.deck.set_state(obj(
        json!({"sessions": rows(&sessions), "groups": groups()}),
    ));
    (m, kid)
}

/// `self.answer(deck, choice, text)`: the answer to the first item there is.
fn answer(m: &Made, choice: &str, text: &str) -> (u16, Value) {
    let st = m.deck.state.lock().unwrap().clone();
    let first = phone::phone_items(
        st["sessions"].as_array().unwrap(),
        &|_| String::new(),
        &Obj::new(),
    );
    m.side
        .phone_answer(first[0]["id"].as_str().unwrap(), choice, text)
        .unwrap()
}

fn typed(m: &Made) -> Vec<(String, String, bool)> {
    m.lasting.typed.lock().unwrap().clone()
}

#[test]
fn test_yes_is_key_1_and_no_is_escape() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": bash()}))],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "allow", "").0, 200);
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": bash()}))],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "deny", "").0, 200);
    assert_eq!(typed(&d), [("claude:abc".into(), "\x1b".into(), false)]);
}

#[test]
fn test_a_second_answer_to_the_same_item_types_nothing() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": bash()}))],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "allow", "").0, 200);
    assert_eq!(
        answer(&d, "allow", "").0,
        409,
        "before the next collect has seen the first"
    );
    assert_eq!(typed(&d), [("claude:abc".into(), "1".into(), false)]);
}

#[test]
fn test_keys_wait_for_this_moment_to_agree() {
    let w = world();
    let mut later = bash();
    later["use"] = json!("toolu_9");
    for (registry, board) in [
        (Some("busy"), None),
        (None, None),
        (Some("waiting"), Some(json!({"state": "working"}))),
        (
            Some("waiting"),
            Some(json!({"state": "waiting", "asking": later})),
        ),
    ] {
        let (d, _) = answering(
            &w,
            vec![session(json!({"state": "waiting", "asking": bash()}))],
            registry,
            board.clone(),
        );
        assert_eq!(answer(&d, "allow", "").0, 409, "{registry:?} {board:?}");
        assert!(typed(&d).is_empty());
    }
}

#[test]
fn test_an_option_is_its_number() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": question()}))],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "o2", ""), (200, json!("已选「Green」")));
    assert_eq!(typed(&d), [("claude:abc".into(), "2".into(), false)]);
}

#[test]
fn test_an_answer_to_a_prompt_that_has_gone_types_nothing() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": bash()}))],
        Some("waiting"),
        None,
    );
    let old = items(&[session(json!({"state": "waiting", "asking": bash()}))])[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut later = bash();
    later["use"] = json!("toolu_9");
    d.deck.update(obj(
        json!({"sessions": [session(json!({"state": "waiting", "asking": later}))]}),
    ));
    assert_eq!(d.side.phone_answer(&old, "allow", "").unwrap().0, 409);
    d.deck.update(obj(
        json!({"sessions": [session(json!({"state": "working"}))]}),
    ));
    assert_eq!(d.side.phone_answer(&old, "allow", "").unwrap().0, 409);
    assert!(typed(&d).is_empty());
}

#[test]
fn test_a_choice_the_item_does_not_offer_is_refused() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(json!({"state": "waiting", "asking": bash()}))],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "o1", "").0, 400);
    let (d, _) = answering(
        &w,
        vec![session(
            json!({"state": "waiting", "asking": bash(), "loc": null, "loc_live": false}),
        )],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "allow", "").0, 400);
    assert!(typed(&d).is_empty());
}

#[test]
fn test_words_go_the_way_the_page_sends_them_and_an_answered_reply_is_read() {
    let w = world();
    let (d, kid) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-1"}),
        )],
        Some("idle"),
        None,
    );
    assert_eq!(answer(&d, "reply", "  ").0, 400);
    assert_eq!(answer(&d, "reply", "Call it Columba"), (200, json!("said")));
    assert_eq!(
        *d.deck.said.lock().unwrap(),
        [obj(json!({"id": "claude:abc", "text": "Call it Columba"}))]
    );
    assert!(seen(&d.book, &kid));
    assert!(typed(&d).is_empty());
}

/// Fixed in 0.45.1: words sent to a session whose row is gone from the record are said to have gone; marking it read
/// cannot be done and is let go. (The phone got a 500 with the record's error, for words that had gone.)
#[test]
fn a_reply_to_a_session_gone_from_the_record_is_said_to_have_gone() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-gone"}),
        )],
        Some("idle"),
        None,
    );
    assert!(d.book.get("s-gone").unwrap().is_none());
    assert_eq!(answer(&d, "reply", "Call it Columba"), (200, json!("said")));
    assert_eq!(
        *d.deck.said.lock().unwrap(),
        [obj(json!({"id": "claude:abc", "text": "Call it Columba"}))]
    );
    assert_eq!(answer(&d, "reply", "Again").0, 409, "answered once");
    assert_eq!(d.deck.said.lock().unwrap().len(), 1);
}

#[test]
fn test_read_marks_its_record_and_types_nothing() {
    let w = world();
    let (d, kid) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-1"}),
        )],
        Some("idle"),
        None,
    );
    assert!(!seen(&d.book, &kid));
    assert_eq!(answer(&d, "done", ""), (200, json!("记下了：已读")));
    assert!(seen(&d.book, &kid));
    assert_eq!(*d.lasting.refreshed.lock().unwrap(), 1);
    assert!(typed(&d).is_empty() && d.deck.said.lock().unwrap().is_empty());
    assert_eq!(answer(&d, "done", "").0, 409, "once");
}

/// Fixed in 0.45.1: marking as read a session whose row is gone from the record says that the thing has changed, as
/// for any row that is no longer what the phone shows. (The phone got a 500 with the record's error.)
#[test]
fn read_on_a_session_gone_from_the_record_says_it_has_changed() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-gone"}),
        )],
        Some("idle"),
        None,
    );
    assert!(d.book.get("s-gone").unwrap().is_none());
    let changed = (409, json!("这件事已经变了，刷新看看现在的样子"));
    assert_eq!(answer(&d, "done", ""), changed);
    assert_eq!(*d.lasting.refreshed.lock().unwrap(), 0);
    // (not taken for answered: the same word again, not "answered already")
    assert_eq!(answer(&d, "done", ""), changed);
}

#[test]
fn test_words_wait_while_it_has_just_stopped_at_a_prompt() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-1"}),
        )],
        Some("waiting"),
        None,
    );
    assert_eq!(answer(&d, "reply", "2").0, 409);
    assert!(d.deck.said.lock().unwrap().is_empty());
}

#[test]
fn test_after_a_deny_words_go_though_amails_record_still_says_waiting() {
    let w = world();
    let (d, _) = answering(
        &w,
        vec![session(
            json!({"unseen": true, "replied": 70, "kept": "s-1"}),
        )],
        Some("idle"),
        Some(json!({"state": "waiting", "asking": bash()})),
    );
    assert_eq!(answer(&d, "reply", "Use the other folder").0, 200);
}

// ----- class Screen -----
//
// (`test_a_pane_is_read_with_its_colours_and_width` reads a pane of a tmux server of its own with the terminals'
// `pane_screen`: ported with the terminals, crates/terms/tests/test_app.rs, under the same name.)

// ----- class Hooks -----

/// "amail keeps what a permission prompt is for, and lets go of it once the prompt is answered." `self.event(name,
/// **p)`: the hook as Claude Code calls it, and the board's entry after it.
fn event(name: &str, more: Value) -> Obj {
    let home = std::env::var("HOME").unwrap();
    let mut p = obj(json!({"session_id": "s-1", "hook_event_name": name, "cwd": home}));
    p.extend(obj(more));
    sturnus_mail::on_event("claude", sturnus_mail::event_of(name), &p).unwrap();
    sturnus_mail::get(&sturnus_mail::path(&["board", "phone-test.json"]).unwrap())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

#[test]
fn test_a_prompt_keeps_its_tool_call_until_it_is_answered() {
    let _w = world();
    event(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_7"}),
    );
    let e = event(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
    );
    assert_eq!(
        (
            &e["state"],
            &e["asking"]["tool"],
            &e["asking"]["use"],
            &e["asking"]["input"]
        ),
        (
            &json!("waiting"),
            &json!("Bash"),
            &json!("toolu_7"),
            &json!({"command": "ls"})
        )
    );
    let e = event(
        "Notification",
        json!({"message": "Claude needs your permission to use Bash"}),
    );
    assert_eq!(e["asking"]["use"], "toolu_7");
    assert!(!py::truthy(&e["asking"]["many"]));
    let e = event(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_7"}),
    );
    assert!(!e.contains_key("asking"));
    assert_eq!(e["state"], "working");
}

#[test]
fn test_another_call_starting_leaves_an_open_prompt_and_a_second_one_is_marked() {
    let _w = world();
    event("UserPromptSubmit", json!({"prompt": "go"}));
    event(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "a"}, "tool_use_id": "toolu_a"}),
    );
    event(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "a"}}),
    );
    let e = event(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "b"}, "tool_use_id": "toolu_b"}),
    );
    assert_eq!(
        e["asking"]["input"],
        json!({"command": "a"}),
        "a sub-agent starting a call does not answer the prompt"
    );
    let e = event(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "b"}}),
    );
    assert!(
        py::truthy(&e["asking"]["many"]),
        "two open: which one the terminal shows is not known here"
    );
    let e = event(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "a"}, "tool_use_id": "toolu_a"}),
    );
    assert!(
        e.contains_key("asking"),
        "the end of another call leaves this one"
    );
    let e = event("Stop", json!({}));
    assert!(!e.contains_key("asking"));
}

#[test]
fn test_the_end_of_a_turn_is_noted_and_nothing_else_is() {
    let _w = world();
    event("UserPromptSubmit", json!({"prompt": "go"}));
    event(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_1"}),
    );
    let e = event(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_1"}),
    );
    let was = py::num0(e.get("turn_end").unwrap_or(&Value::Null));
    let e = event("Stop", json!({}));
    assert!(
        py::num0(&e["turn_end"]) > was,
        "its own Stop hook says the turn is over: words to read"
    );
    let at = e["turn_end"].clone();
    let e = event("UserPromptSubmit", json!({"prompt": "and again"}));
    assert_eq!(e["turn_end"], at, "a turn beginning is no reply");
}

#[test]
fn test_a_question_ends_by_its_call_though_its_end_carries_the_answers() {
    let _w = world();
    event("UserPromptSubmit", json!({"prompt": "ask me"}));
    let q =
        json!({"questions": [{"question": "Which?", "options": [{"label": "A"}, {"label": "B"}]}]});
    event(
        "PreToolUse",
        json!({"tool_name": "AskUserQuestion", "tool_input": q, "tool_use_id": "toolu_q"}),
    );
    event(
        "PermissionRequest",
        json!({"tool_name": "AskUserQuestion", "tool_input": q}),
    );
    let mut answered = q.clone();
    answered["answers"] = json!({"Which?": "B"});
    let e = event(
        "PostToolUse",
        json!({"tool_name": "AskUserQuestion", "tool_input": answered, "tool_use_id": "toolu_q"}),
    );
    assert!(!e.contains_key("asking"));
    event(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_n"}),
    );
    let e = event(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
    );
    assert!(
        !py::truthy(&e["asking"]["many"]),
        "the next prompt in the turn is the only one open"
    );
}

#[test]
fn test_long_input_is_cut_and_a_huge_one_kept_small() {
    let _w = world();
    let cut = sturnus_mail::clip_input(&json!({"command": "x".repeat(5000)}), 6000);
    assert_eq!(sturnus_base::py_len(cut["command"].as_str().unwrap()), 1501);
    let huge: Obj = (0..30)
        .map(|i| (format!("k{i}"), json!("y".repeat(1400))))
        .collect();
    let huge = sturnus_mail::clip_input(&Value::Object(huge), 6000);
    assert_eq!(
        huge.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["clipped"]
    );
    assert!(sturnus_base::py_len(huge["clipped"].as_str().unwrap()) < 6100);
}

// ---------- tests/test_app.py ----------

/// `session(**kw)` of tests/test_app.py.
fn row(kw: Value) -> Obj {
    let mut s = obj(json!({
        "id": "claude:abc", "name": "work-1", "kind": "claude", "state": "idle", "since": 50, "at": 60, "loc": pane(),
        "title": "", "summary": "", "needs_you": "", "asks": [], "tool": null, "tool_at": null, "tool_end": null, "born": 10,
    }));
    s.extend(obj(kw));
    s
}

/// `FakeDeck(sessions)`: workspace w1 named software, project p1 named sturnus, a Zellij group with a client.
fn fake(m: &Made, sessions: Vec<Obj>) {
    m.deck.set_state(obj(json!({
        "sessions": rows(&sessions), "groups": {"work": {"clients": 1}}, "workspaces": [{"key": "w1", "name": "software"}],
    })));
    *m.deck.known.0.lock().unwrap() = obj(json!({"p1": {"name": "sturnus"}}));
}

/// "A deck's state beyond its sessions, as a collect leaves it: workspace w1 with projects p1 and p2, a channel,
/// tasks."
fn places(kw: Value) -> Obj {
    let works = json!([
        {"path": "/r/sturnus", "branch": "main", "main": true, "dirty": 0, "at": 100, "subject": "Release 0.22"},
        {"path": "/r/wt/old", "branch": "old", "main": false, "dirty": 0, "ahead": 1, "behind": 9, "at": 50, "subject": "Old"},
        {"path": "/r/wt/app", "branch": "app-workspaces", "main": false, "dirty": 2, "ahead": 3, "behind": 0, "at": 200, "subject": "A view"},
    ]);
    let st = obj(json!({
        "workspaces": [{"key": "w1", "name": "software", "live": 1, "at": 300, "projects": ["p2", "p1"]}],
        "projects": {"p1": {"key": "p1", "name": "sturnus", "git": true, "live": 1, "at": 300, "facts": {"main": "main", "tag": "v0.21.1", "works": works}},
                     "p2": {"key": "p2", "name": "columba", "git": true, "live": 0, "at": 10, "facts": null}},
        "digests": {"w1": {"at": 290, "headline": "One thing moves", "items": [{"thing": "Phone app", "now": "a view", "sessions": ["claude:abc", "gone:1"]},
                                                                               {"thing": "Old", "now": "", "sessions": ["gone:2"]}]}},
        "boards": {"p1": {"key": "p1", "name": "sturnus", "kind": "project", "unread": 2, "calls": 1, "last": {"from": "x", "text": "hi", "at": 280},
                          "topics": [{"id": "t1", "title": "Pairing", "closed": false, "n": 4, "at": 270}, {"id": "t2", "title": "Done", "closed": true}]}},
        "tasks": [{"id": "t-1", "scope": "p1", "scope_name": "sturnus", "title": "Phone app", "status": "doing", "shown": "working", "now": "n", "next": "x",
                   "at": 300, "sessions": [{"name": "work-1", "sid": "claude:abc", "live": true, "st": "working", "title": "T"}]},
                  {"id": "t-2", "scope": "p1", "scope_name": "sturnus", "title": "Shipped", "status": "done", "at": 10, "closed": 20, "sessions": []}],
        "inbox": [{"id": "abcdef123456", "from": "work-1", "to": "ethan", "text": "Look at this", "at": 250}],
        "lock_issues": [{"key": "0123456789ab", "holder": "gone-1", "branch": "main", "repo": "/r/sturnus", "since": 100, "why": "gone-1 已经退出"}],
    }));
    over(st, kw)
}

/// "A deck's sessions that last, as kept_view leaves them in its state: k1 running in the row claude:abc, k2 stopped
/// by a restart; workspace s1 over /r (s2 archived); one thing by the clock."
fn lasting(kw: Value) -> Obj {
    let st = obj(json!({
        "kept": [{"id": "k2", "title": "Old work", "space": "s1", "spaced": 0, "show": "/r/sturnus", "kind": "codex", "name": "", "branch": "old",
                  "made": 50, "at": 200, "pinned": null, "archived": null, "state": "stopped", "note": "It had stopped here", "nsegs": 1, "nterms": 1,
                  "live": null, "conv": "c2", "wt": "", "model": {}, "term": null, "ended": {"at": 190, "why": "restart"}},
                 {"id": "k1", "title": "", "space": "s1", "spaced": 0, "show": "/r/sturnus", "kind": "claude", "name": "work-1", "branch": "main",
                  "made": 100, "at": 300, "pinned": null, "archived": null, "state": "running", "note": "", "nsegs": 1, "nterms": 1,
                  "live": "claude:abc", "conv": "c1", "wt": "/r/sturnus/.claude/worktrees/x", "model": {"model": "claude-opus-5-5", "effort": "high"},
                  "term": {"n": 1, "mux": "zellij", "grp": "work", "pane": "3", "origin": "", "began": 40}, "ended": null}],
        "spaces": [{"id": "s1", "name": "Software", "grp": "", "archived": null, "made": 1, "group": "work", "n": 2, "live": 1,
                    "places": [{"path": "/r", "show": "/r", "main": 1, "there": true}]},
                   {"id": "s2", "name": "Put away", "grp": "", "archived": 9, "made": 2, "group": "", "n": 0, "live": 0, "places": []}],
        "plans": [{"id": "p-1", "title": "Morning build", "prompt": "Look at the build", "kind": "codex", "folder": "/r", "space": "s1",
                   "every": "daily 09:00", "live": 1, "made": 1, "last": null, "next": 400, "runs": [{"kept": "k2", "at": 100}]}],
        "recover": ["k2"], "launch": {"claude": ["claude"], "codex": ["codex"], "cursor": ["cursor-agent"]}, "terminal": {"way": "zellij-tab"},
        "projects": {"p1": {"key": "p1", "name": "sturnus", "path": "/r/sturnus", "git": true, "live": 1, "at": 300, "facts": null},
                     "p2": {"key": "p2", "name": "columba", "path": "/x/columba", "git": true, "live": 0, "at": 10, "facts": null}},
        "workspaces": [{"key": "w1", "name": "software", "path": "/r", "live": 1, "at": 300, "projects": ["p1"]}],
    }));
    over(st, kw)
}

// ----- class View -----

fn view(m: &Made, sessions: Vec<Obj>) -> Obj {
    fake(m, sessions);
    m.side.app_view()
}

fn list(v: &Obj, k: &str) -> Vec<Obj> {
    v[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_object().unwrap().clone())
        .collect()
}

#[test]
fn test_standing_follows_the_page() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![
            row(json!({"id": "a", "state": "waiting", "prompting": true})),
            row(json!({"id": "b", "state": "working", "needs_you": "Which colour?"})),
            row(
                json!({"id": "c", "state": "working", "tool": "AskUserQuestion", "tool_at": 5, "tool_end": 1}),
            ),
            row(json!({"id": "d", "state": "working"})),
            row(json!({"id": "e", "state": "idle", "status": "review"})),
            row(json!({"id": "f", "state": "idle"})),
            row(
                json!({"id": "g", "state": "idle", "status": "waiting_user", "needs_you": "Pick a name", "asks": [{"id": "k", "what": "Pick a name"}]}),
            ),
            row(json!({"id": "h", "state": "idle", "status": "blocked"})),
        ],
    );
    let standing: Obj = list(&v, "sessions")
        .iter()
        .map(|r| (r["id"].as_str().unwrap().to_string(), r["standing"].clone()))
        .collect();
    // (it waits on the person only when stopped at a prompt of its own: what a summary reads into its last words is no
    // standing)
    assert_eq!(
        Value::Object(standing),
        json!({"a": "waiting", "b": "working", "c": "waiting", "d": "working", "e": "idle", "f": "idle", "g": "idle", "h": "idle"})
    );
}

#[test]
fn test_a_row_says_the_prompt_the_summarys_words_and_whether_it_is_read() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![
            row(
                json!({"id": "a", "state": "waiting", "prompting": true, "waiting_for": "Bash", "needs_you": "Allow the command"}),
            ),
            row(json!({"id": "g", "state": "idle", "needs_you": "Pick a name", "unseen": true})),
        ],
    );
    let rows = list(&v, "sessions");
    let by = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap().clone();
    let (a, g) = (by("a"), by("g"));
    assert_eq!(
        (&a["need"], &a["asked"], &a["unseen"]),
        (&json!("Bash"), &json!("Allow the command"), &json!(false))
    );
    assert_eq!(
        (&g["need"], &g["asked"], &g["unseen"]),
        (&json!(""), &json!("Pick a name"), &json!(true))
    );
}

#[test]
fn test_most_pressing_first_and_otherwise_in_the_order_they_began() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![
            row(json!({"id": "late-idle", "born": 30})),
            row(json!({"id": "early-idle", "born": 1})),
            row(json!({"id": "working", "state": "working", "born": 20})),
            row(json!({"id": "waits", "state": "waiting", "prompting": true, "born": 40})),
        ],
    );
    assert_eq!(
        ids(&list(&v, "sessions"), "id"),
        [
            json!("waits"),
            json!("working"),
            json!("early-idle"),
            json!("late-idle")
        ]
    );
}

#[test]
fn test_ended_gone_and_hidden_are_left_out_and_a_sub_agent_names_its_parent() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![
            row(json!({"id": "a"})),
            row(json!({"id": "b", "state": "ended"})),
            row(json!({"id": "c", "state": "gone"})),
            row(json!({"id": "d", "hidden": true})),
            row(json!({"id": "e", "parent_id": "a", "born": 20})),
            row(json!({"id": "f", "stale": true})),
        ],
    );
    let got: Vec<Value> = list(&v, "sessions")
        .iter()
        .map(|r| json!([r["id"], r["parent"], r["kids"]]))
        .collect();
    assert_eq!(got, [json!(["a", "", 1]), json!(["e", "a", 0])]);
}

#[test]
fn test_a_sub_agent_at_a_prompt_is_in_the_list_its_card_opens() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![
            row(json!({"id": "a"})),
            row(json!({"id": "e", "parent_id": "a", "state": "waiting", "prompting": true})),
        ],
    );
    assert!(list(&v, "sessions").iter().any(|r| r["id"] == "e"));
    assert_eq!(ids(&list(&v, "inbox"), "session"), [json!("e")]);
}

#[test]
fn test_names_of_project_and_workspace_and_how_words_get_there() {
    let w = world();
    let m = made(&w);
    let v = view(
        &m,
        vec![row(
            json!({"project": "p1", "workspace": "w1", "state": "working"}),
        )],
    );
    let [r]: [Obj; 1] = list(&v, "sessions").try_into().unwrap();
    // (at work: typed into its terminal all the same, where its own command line takes it mid-turn)
    assert_eq!(
        (&r["project"], &r["workspace"], &r["say"], &r["pane"]),
        (
            &json!("sturnus"),
            &json!("software"),
            &json!("type"),
            &json!(true)
        )
    );
}

#[test]
fn test_groups_are_named_as_a_new_session_takes_them() {
    let w = world();
    let m = made(&w);
    fake(
        &m,
        vec![row(
            json!({"loc": {"mux": "tmux", "session": "tmux:t", "pane": "%0"}}),
        )],
    );
    m.deck.update(obj(
        json!({"groups": {"work": {"mux": "zellij"}, "tmux:t": {"mux": "tmux", "name": "t"}}}),
    ));
    let v = m.side.app_view();
    assert_eq!(
        (&v["groups"], &list(&v, "sessions")[0]["group"]),
        (&json!(["tmux:t", "work"]), &json!("tmux:t"))
    );
}

#[test]
fn test_a_prompt_comes_with_its_answers_and_its_session() {
    let w = world();
    let m = made(&w);
    let bash =
        json!({"tool": "Bash", "input": {"command": "touch x"}, "use": "toolu_1", "at": 100});
    let v = view(
        &m,
        vec![row(
            json!({"state": "waiting", "prompting": true, "asking": bash, "cc_status": "waiting", "loc_live": true}),
        )],
    );
    let [it]: [Obj; 1] = list(&v, "inbox").try_into().unwrap();
    assert_eq!(
        (&it["kind"], &it["session"], action_ids(&it)),
        (
            &json!("permission"),
            &json!("claude:abc"),
            vec!["allow".to_string(), "deny".to_string()]
        )
    );
    assert!(!it.contains_key("asks"));
}

#[test]
fn test_rev_changes_with_what_is_shown_and_only_then() {
    let w = world();
    let m = made(&w);
    let rev = |sessions: Vec<Obj>| view(&m, sessions)["rev"].clone();
    let a = rev(vec![row(json!({"at": 60}))]);
    assert_eq!(a, rev(vec![row(json!({"at": 61}))])); // (its last stir alone is no news)
    assert_eq!(a, rev(vec![row(json!({"at": 9999}))]));
    assert_ne!(a, rev(vec![row(json!({"state": "working"}))]));
    assert_ne!(a, rev(vec![row(json!({"title": "Fix the build"}))]));
    // (a window no hook saw has its file's time as `since`, moving while it works; the recent folders reorder)
    assert_eq!(a, rev(vec![row(json!({"since": 51}))]));
    fake(&m, vec![row(json!({}))]);
    m.deck.update(obj(json!({"dirs": ["~/b", "~/a"]})));
    assert_eq!(a, m.side.app_view()["rev"]);
}

#[test]
fn test_a_wait_ends_at_news_or_at_its_time() {
    let w = world();
    let m = made(&w);
    fake(&m, vec![row(json!({}))]);
    let rev = m.side.app_view()["rev"].as_str().unwrap().to_string();
    let t = Instant::now();
    assert_eq!(m.side.app_state(&rev, 1.0)["rev"], json!(rev));
    assert!(t.elapsed() >= Duration::from_millis(900));

    let deck = m.deck.clone();
    let change = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        deck.update(obj(json!({"sessions": [row(json!({"state": "working"}))]})));
        api::Sessions::changed_notify(&*deck);
    });
    let t = Instant::now();
    let v = m.side.app_state(&rev, 20.0);
    change.join().unwrap();
    assert_ne!(v["rev"], json!(rev));
    assert!(t.elapsed() < Duration::from_secs(3));
    // (a phone behind gets it at once)
    assert_eq!(m.side.app_state("old", 20.0)["rev"], v["rev"]);
}

/// `self.placed(sessions, **kw)`
fn placed(m: &Made, sessions: Vec<Obj>, kw: Value) -> Obj {
    fake(m, sessions);
    m.deck.update(places(kw));
    *m.current.0.lock().unwrap() = obj(json!({"work-1": "t-1"}));
    m.side.app_view()
}

#[test]
fn test_a_workspace_comes_with_its_projects_their_work_items_and_its_overview() {
    let w = world();
    let m = made(&w);
    let v = placed(
        &m,
        vec![row(
            json!({"project": "p1", "workspace": "w1", "state": "working", "branch": "app-workspaces"}),
        )],
        json!({}),
    );
    let [ws]: [Obj; 1] = list(&v, "workspaces").try_into().unwrap();
    assert_eq!(
        (&ws["key"], &ws["name"], &ws["headline"]),
        (&json!("w1"), &json!("software"), &json!("One thing moves"))
    );
    assert_eq!(
        ids(&list(&ws, "things"), "thing"),
        [json!("Phone app")],
        "an overview names only sessions the phone is shown"
    );
    assert_eq!(ws["things"][0]["sessions"], json!(["claude:abc"]));
    assert_eq!(
        ids(&list(&ws, "projects"), "name"),
        [json!("sturnus"), json!("columba")],
        "the one with sessions on it first"
    );
    let p = list(&ws, "projects")[0].clone();
    assert_eq!(
        ids(&list(&p, "works"), "branch"),
        [json!("main"), json!("app-workspaces"), json!("old")],
        "main, then the newest worktrees"
    );
    assert_eq!(
        (&p["tag"], &p["works"][1]["ahead"], &p["works"][1]["dirty"]),
        (&json!("v0.21.1"), &json!(3), &json!(2))
    );
    assert_eq!(p["board"], json!({"unread": 2, "calls": 1, "open": 1}));
    assert_eq!(ws["projects"][1]["works"], json!([]));
    let [r]: [Obj; 1] = list(&v, "sessions").try_into().unwrap();
    assert_eq!(
        (&r["pkey"], &r["wkey"], &r["task"], &r["branch"]),
        (
            &json!("p1"),
            &json!("w1"),
            &json!("t-1"),
            &json!("app-workspaces")
        )
    );
}

#[test]
fn test_tasks_channels_mail_and_locks() {
    let w = world();
    let m = made(&w);
    let v = placed(&m, vec![row(json!({}))], json!({}));
    let shown: Vec<Value> = list(&v, "tasks")
        .iter()
        .map(|t| json!([t["id"], t["shown"]]))
        .collect();
    assert_eq!(
        shown,
        [json!(["t-1", "working"]), json!(["t-2", "done"])],
        "open first, then the closed"
    );
    assert_eq!(
        v["tasks"][0]["sessions"],
        json!([{"name": "work-1", "sid": "claude:abc", "live": true, "st": "working"}])
    );
    let [b]: [Obj; 1] = list(&v, "boards").try_into().unwrap();
    assert_eq!(
        (&b["key"], &b["unread"], ids(&list(&b, "topics"), "title")),
        (&json!("p1"), &json!(2), vec![json!("Pairing")]),
        "open discussions only"
    );
    let mail: Vec<Value> = list(&v, "mail")
        .iter()
        .map(|x| json!([x["id"], x["from"]]))
        .collect();
    assert_eq!(mail, [json!(["abcdef123456", "work-1"])]);
    let locks: Vec<Value> = list(&v, "locks")
        .iter()
        .map(|x| json!([x["key"], x["repo"]]))
        .collect();
    assert_eq!(locks, [json!(["0123456789ab", "sturnus"])]);
}

#[test]
fn test_the_newest_letters_when_there_are_many() {
    let w = world();
    let m = made(&w);
    let letters: Vec<Value> = (0..40)
        .map(|i| json!({"id": format!("{i:012x}"), "from": "x", "text": i.to_string(), "at": i}))
        .collect();
    let v = placed(&m, vec![row(json!({}))], json!({"inbox": letters}));
    let mail = list(&v, "mail");
    assert_eq!(mail.last().unwrap()["text"], "39");
    assert_eq!(mail.len(), 30);
}

// (`test_a_lock_that_changed_hands_is_not_let_go` asks the sessions' part's action `unlock`: not this part's.)

#[test]
fn test_a_project_stirring_is_no_news_but_a_new_commit_is() {
    let w = world();
    let m = made(&w);
    let a = placed(&m, vec![row(json!({}))], json!({}))["rev"].clone();
    let mut projects = places(json!({}))["projects"].clone();
    projects["p1"]["at"] = json!(301);
    assert_eq!(
        a,
        placed(&m, vec![row(json!({}))], json!({"projects": projects}))["rev"]
    );
    let mut projects = places(json!({}))["projects"].clone();
    projects["p1"]["facts"]["works"][2]["ahead"] = json!(4);
    projects["p1"]["facts"]["works"][2]["subject"] = json!("More");
    assert_ne!(
        a,
        placed(&m, vec![row(json!({}))], json!({"projects": projects}))["rev"]
    );
    assert_ne!(
        a,
        placed(&m, vec![row(json!({}))], json!({"inbox": []}))["rev"]
    );
}

#[test]
fn test_a_state_without_places_still_makes_a_view() {
    let w = world();
    let m = made(&w);
    let v = view(&m, vec![row(json!({}))]);
    assert_eq!(
        (&v["tasks"], &v["boards"], &v["mail"], &v["locks"]),
        (&json!([]), &json!([]), &json!([]), &json!([]))
    );
    let ws: Vec<Value> = list(&v, "workspaces")
        .iter()
        .map(|w| json!([w["key"], w["projects"]]))
        .collect();
    assert_eq!(ws, [json!(["w1", []])]);
}

/// `self.kept_view(sessions, **kw)`
fn kept_view(m: &Made, sessions: Vec<Obj>, kw: Value) -> Obj {
    fake(m, sessions);
    m.deck.update(lasting(kw));
    m.side.app_view()
}

#[test]
fn test_sessions_that_last_come_with_how_they_stand_and_the_workspaces_they_are_in() {
    let w = world();
    let m = made(&w);
    let v = kept_view(
        &m,
        vec![row(
            json!({"kept": "k1", "title": "Phone app", "state": "working"}),
        )],
        json!({}),
    );
    let kept = list(&v, "kept");
    assert_eq!(
        ids(&kept, "id"),
        [json!("k1"), json!("k2")],
        "the newest made first"
    );
    let (k1, k2) = (&kept[0], &kept[1]);
    assert_eq!(
        (
            &k1["title"],
            &k1["live"],
            &k1["standing"],
            &k1["wt"],
            &k1["term"]["grp"]
        ),
        (
            &json!("Phone app"),
            &json!("claude:abc"),
            &json!("working"),
            &json!(true),
            &json!("work")
        )
    );
    assert_eq!(
        (
            &k2["title"],
            &k2["live"],
            &k2["standing"],
            &k2["ended"]["why"],
            &k2["term"]
        ),
        (
            &json!("Old work"),
            &json!(""),
            &json!("stopped"),
            &json!("restart"),
            &Value::Null
        )
    );
    assert_eq!(v["sessions"][0]["kept"], "k1");
    let [sp]: [Obj; 1] = list(&v, "spaces").try_into().unwrap();
    assert_eq!(
        (
            &sp["id"],
            &sp["name"],
            &sp["places"][0]["main"],
            &sp["dash"]
        ),
        (
            &json!("s1"),
            &json!("Software"),
            &json!(true),
            &json!(false)
        ),
        "the archived one is left out"
    );
    assert_eq!(
        sp["scopes"],
        json!(["s1", "p1", "w1"]),
        "its own key, and those of the project and the old workspace in its folder"
    );
    let plans: Vec<Value> = list(&v, "plans")
        .iter()
        .map(|p| json!([p["id"], p["live"], p["next"], p["runs"][0]["kept"]]))
        .collect();
    assert_eq!(plans, [json!(["p-1", true, 400, "k2"])]);
    assert_eq!(
        (&v["recover"], &v["kinds"], &v["terminal"]),
        (
            &json!(["k2"]),
            &json!(["claude", "codex", "cursor"]),
            &json!("zellij-tab")
        )
    );
}

#[test]
fn test_a_sub_agent_names_no_lasting_session_and_a_quiet_lasting_one_keeps_its_row() {
    let w = world();
    let m = made(&w);
    let v = kept_view(
        &m,
        vec![
            row(json!({"kept": "k1", "stale": true})),
            row(json!({"id": "e", "parent_id": "claude:abc", "kept": "k1"})),
            row(json!({"id": "f", "stale": true})),
        ],
        json!({}),
    );
    let got: Vec<Value> = list(&v, "sessions")
        .iter()
        .map(|r| json!([r["id"], r["kept"]]))
        .collect();
    assert_eq!(got, [json!(["claude:abc", "k1"]), json!(["e", ""])]);
}

#[test]
fn test_a_lasting_session_moving_up_the_record_is_no_news() {
    let w = world();
    let m = made(&w);
    let a = kept_view(&m, vec![row(json!({"kept": "k1"}))], json!({}))["rev"].clone();
    let st = lasting(json!({}));
    let mut moved1 = st["kept"][1].clone();
    moved1["at"] = json!(999);
    let moved = json!([moved1, st["kept"][0]]);
    assert_eq!(
        a,
        kept_view(&m, vec![row(json!({"kept": "k1"}))], json!({"kept": moved}))["rev"]
    );
    let mut pinned = st["kept"][0].clone();
    pinned["pinned"] = json!(5);
    assert_ne!(
        a,
        kept_view(
            &m,
            vec![row(json!({"kept": "k1"}))],
            json!({"kept": [pinned, st["kept"][1]]})
        )["rev"]
    );
    assert_ne!(
        a,
        kept_view(&m, vec![row(json!({"kept": "k1"}))], json!({"recover": []}))["rev"]
    );
}

#[test]
fn test_what_was_put_aside_comes_after_what_is_still_to_do() {
    let w = world();
    let m = made(&w);
    let t = |i: &str, status: &str, kw: Value| {
        let shown = kw.get("shown").cloned().unwrap_or(json!(status));
        let mut t = obj(
            json!({"id": i, "scope": "p1", "scope_name": "sturnus", "title": i, "status": status, "shown": shown, "at": 1, "sessions": []}),
        );
        let mut kw = obj(kw);
        kw.remove("shown");
        t.extend(kw);
        Value::Object(t)
    };
    let v = placed(
        &m,
        vec![row(json!({}))],
        json!({"tasks": [t("a", "backlog", json!({})), t("b", "done", json!({"closed": 5})),
                         t("c", "waiting", json!({"shown": "needs", "orphan": true})), t("d", "todo", json!({}))]}),
    );
    let got: Vec<Value> = list(&v, "tasks")
        .iter()
        .map(|x| json!([x["id"], x["orphan"]]))
        .collect();
    assert_eq!(
        got,
        [
            json!(["c", true]),
            json!(["d", false]),
            json!(["a", false]),
            json!(["b", false])
        ]
    );
}

#[test]
fn test_a_lasting_session_s_page_running_or_stopped() {
    let w = world();
    let m = made(&w);
    fake(
        &m,
        vec![row(json!({
            "kept": "k1", "asks": [{"id": "a1", "what": "Pick", "at": 5}], "summary": "Doing it",
            "subs": [{"id": "ag1", "task": "Look", "state": "working", "at": 7}],
        }))],
    );
    m.deck.update(lasting(json!({
        "reports": {"codex:c2": {"at": 9, "r": {"goal": "Old goal"}}, "claude:abc": {"at": 8, "r": {"goal": "Now"}}},
        "reporting": ["claude:abc"],
    })));
    let mut rec: Obj = lasting(json!({}))["kept"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["id"].as_str().unwrap().to_string(), k.clone()))
        .collect();
    rec["k1"].as_object_mut().unwrap().extend(obj(json!({
        "segs": [{"n": 1, "kind": "claude", "conv": "c1", "how": ""}],
        "terms": [{"n": 1, "mux": "zellij", "grp": "work", "pane": "3", "began": 40, "ended": null, "why": "", "words": "zellij attach work"}],
    })));
    rec["k2"].as_object_mut().unwrap().extend(obj(json!({
        "live": null, "segs": [{"n": 1, "kind": "codex", "conv": "c2", "how": ""}],
        "terms": [{"n": 1, "mux": "tmux", "grp": "tmux:t", "pane": "%1", "began": 10, "ended": 190, "why": "restart"}],
    })));
    *m.lasting.pages.lock().unwrap() = rec
        .iter()
        .map(|(k, r)| (k.clone(), json!({"ok": true, "kept": r})))
        .collect();
    *m.lasting.meta.lock().unwrap() = obj(json!({"k1": {"model": {"model": "claude-opus-5-5"}}}));
    *m.told.data.lock().unwrap() = obj(json!({"codex:c2": {}}));

    let v = m.side.app_kept_page("k2").unwrap().unwrap();
    assert_eq!(
        (
            &v["rid"],
            &v["report"]["goal"],
            &v["reporting"],
            &v["asks"],
            &v["summary"]
        ),
        (
            &json!("codex:c2"),
            &json!("Old goal"),
            &json!(false),
            &json!([]),
            &json!("It had stopped here")
        )
    );
    assert_eq!(
        (
            &v["kept"]["live"],
            &v["kept"]["conv"],
            &v["kept"]["terms"][0]["grp"],
            &v["kept"]["terms"][0]["why"]
        ),
        (&json!(""), &json!("c2"), &json!("t"), &json!("restart"))
    );
    assert_eq!(v["story"]["for"], "codex:c2");
    assert!(
        m.told.asked().is_empty(),
        "a stopped one's story is not made anew"
    );
    let v = m.side.app_kept_page("k1").unwrap().unwrap();
    let asks: Vec<Value> = list(&v, "asks").iter().map(|a| a["id"].clone()).collect();
    assert_eq!(
        (
            &v["rid"],
            &v["report"]["goal"],
            &v["reporting"],
            asks,
            &v["summary"]
        ),
        (
            &json!("claude:abc"),
            &json!("Now"),
            &json!(true),
            vec![json!("a1")],
            &json!("Doing it")
        )
    );
    assert_eq!(
        (
            &v["kept"]["model"]["model"],
            &v["kept"]["terms"][0]["words"],
            &v["subs"][0]["what"]
        ),
        (
            &json!("claude-opus-5-5"),
            &json!("zellij attach work"),
            &json!("Look")
        )
    );
    assert_eq!(
        m.told.asked(),
        ["claude:abc"],
        "a running one without a story gets one"
    );
    assert!(m.side.app_kept_page("nobody").unwrap().is_none());
}

#[test]
fn test_a_session_page_has_its_asks_report_tasks_kids_and_messages() {
    let w = world();
    let m = made(&w);
    let home = w.p("home");
    fake(
        &m,
        vec![
            row(
                json!({"asks": [{"id": "a1", "what": "Pick a colour", "quote": "red or blue?", "at": 5}], "home": format!("{home}/x")}),
            ),
            row(
                json!({"id": "claude:kid", "name": "kid-1", "parent_id": "claude:abc", "pid": 42, "state": "working", "title": "Review"}),
            ),
        ],
    );
    m.deck.update(places(json!({
        "reports": {"claude:abc": {"at": 9, "r": {"goal": "Ship it", "next": ["test"]}}}, "reporting": [],
        "talk": [{"from": "work-1", "to": "other", "text": "later", "at": 3}, {"from": "x", "to": "y", "text": "no", "at": 2},
                 {"from": "other", "to": "work-1", "text": "first", "at": 1}],
    })));
    let v = m.side.app_session("claude:abc").unwrap();
    assert_eq!(ids(&list(&v, "asks"), "id"), [json!("a1")]);
    assert_eq!(
        (&v["report"]["goal"], &v["reporting"], &v["cwd"]),
        (&json!("Ship it"), &json!(false), &json!("~/x"))
    );
    assert_eq!(ids(&list(&v, "tasks"), "id"), [json!("t-1")]);
    let kids: Vec<Value> = list(&v, "kids")
        .iter()
        .map(|k| json!([k["name"], k["running"], k["standing"]]))
        .collect();
    assert_eq!(kids, [json!(["kid-1", true, "working"])]);
    assert_eq!(
        ids(&list(&v, "msgs"), "text"),
        [json!("first"), json!("later")],
        "its own, oldest first"
    );
    assert_eq!(ids(&list(&v, "mail"), "id"), [json!("abcdef123456")]);
    assert!(m.side.app_session("nobody").is_none());
}

// ----- class Keys -----
//
// "A phone's keys reach only the prompt it was shown, or a session at none when it was shown none."

fn keys_bash() -> Value {
    json!({"tool": "Bash", "input": {"command": "touch x"}, "use": "toolu_1", "at": 100})
}

/// `self.now(reg, raw)`
fn moment(m: &Made, reg: Value, raw: Value) {
    *m.moment.lock().unwrap() = (reg.as_object().cloned(), obj(raw));
}

fn at_prompt(asking: Option<Value>) -> Obj {
    row(
        json!({"state": "waiting", "prompting": true, "asking": asking.unwrap_or_else(keys_bash),
               "cc_status": "waiting", "loc_live": true}),
    )
}

#[test]
fn test_the_prompt_it_saw() {
    let w = world();
    let m = made(&w);
    let s = at_prompt(None);
    fake(&m, vec![s.clone()]);
    moment(
        &m,
        json!({"status": "waiting"}),
        json!({"state": "waiting", "asking": keys_bash()}),
    );
    let [it]: [Obj; 1] = list(&m.side.app_view(), "inbox").try_into().unwrap();
    assert_eq!(json!(m.side.phone_prompt(&s)), it["id"]);
}

#[test]
fn test_another_prompt_since_is_not_the_one_it_saw() {
    let w = world();
    let m = made(&w);
    let s = at_prompt(None);
    fake(&m, vec![s.clone()]);
    let [it]: [Obj; 1] = list(&m.side.app_view(), "inbox").try_into().unwrap();
    let other =
        json!({"tool": "Bash", "input": {"command": "rm -rf build"}, "use": "toolu_2", "at": 200});
    // (the records moved on before the look round)
    moment(
        &m,
        json!({"status": "waiting"}),
        json!({"state": "waiting", "asking": other}),
    );
    assert_eq!(m.side.phone_prompt(&s), "?");
    let s2 = at_prompt(Some(other.clone()));
    fake(&m, vec![s2.clone()]);
    moment(
        &m,
        json!({"status": "waiting"}),
        json!({"state": "waiting", "asking": other}),
    );
    assert_ne!(json!(m.side.phone_prompt(&s2)), it["id"]);
}

#[test]
fn test_no_prompt_and_none_coming() {
    let w = world();
    let m = made(&w);
    let s = row(json!({"state": "idle"}));
    fake(&m, vec![s.clone()]);
    moment(&m, json!({"status": "idle"}), json!({"state": "idle"}));
    assert_eq!(m.side.phone_prompt(&s), "");
}

#[test]
fn test_a_prompt_that_came_up_after_the_look_round() {
    let w = world();
    let m = made(&w);
    let s = row(json!({"state": "idle"}));
    fake(&m, vec![s.clone()]);
    moment(
        &m,
        json!({"status": "waiting"}),
        json!({"state": "waiting", "asking": keys_bash()}),
    );
    assert_eq!(m.side.phone_prompt(&s), "?");
}

/// (not the Python's: where amail's board cannot be read this moment, the Python raises, and neither a phone's keys
/// nor its answer go anywhere; here neither do they)
#[test]
fn a_board_that_cannot_be_read_lets_no_keys_through() {
    let w = world();
    let m = made_with(&w, true);
    let s = at_prompt(None);
    fake(&m, vec![s.clone()]);
    // (a file where the board's folder should be)
    std::fs::write(w.dir.join("mail/board"), "not a folder").unwrap();
    assert_eq!(m.side.phone_prompt(&s), "?");
    let it = phone::phone_items(
        &rows(std::slice::from_ref(&s)),
        &|_| String::new(),
        &groups(),
    );
    assert!(
        m.side
            .phone_answer(it[0]["id"].as_str().unwrap(), "allow", "")
            .is_err()
    );
    assert!(typed(&m).is_empty());
}

// ---------- the part as a plugin: its routes through the web side ----------

#[test]
fn the_plugin_answers_the_phone_with_its_routes() {
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let m = made_with(&w, true);
    let page = w.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    *m.named.0.lock().unwrap() = Some("deck-box.tail0.example.invalid".into());
    let web = Arc::new(Web::new(m.access.clone(), m.named.clone(), page));
    // a session at a permission prompt, in Claude Code's registry and on amail's board as waiting at it
    let s = row(
        json!({"state": "waiting", "prompting": true, "asking": keys_bash(), "cc_status": "waiting", "loc_live": true,
                       "project": "p1", "title": "Fix the build"}),
    );
    fake(&m, vec![s.clone()]);
    sturnus_base::put(
        Path::new(&w.p("claude")).join(format!("{}.json", std::process::id())),
        &json!({"pid": std::process::id(), "name": "work-1", "status": "waiting"}),
        false,
    )
    .unwrap();
    sturnus_base::put(
        sturnus_mail::path(&["board", "work-1.json"]).unwrap(),
        &json!({"name": "work-1", "state": "waiting", "asking": keys_bash()}),
        false,
    )
    .unwrap();
    let (deck, told, current, lasting, book, access) = (
        m.deck.clone(),
        m.told.clone(),
        m.current.clone(),
        m.lasting.clone(),
        m.book.clone(),
        m.access.clone(),
    );
    let (pairs, typed_in) = (m.access.clone(), m.lasting.clone());
    drop(m);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask =
            |method: &str, path: &str, body: Option<Value>, with: &[(&str, &str)]| -> Answer {
                let mut h = vec![("Host", "127.0.0.1:7788"), ("X-Deck", "1")];
                h.extend_from_slice(with);
                let mut req = Req::new(method, path, "127.0.0.1", &h);
                req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
                web.handle(&req)
            };
        let json_of = |a: &Answer| -> Value {
            serde_json::from_slice(&a.body)
                .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&a.body)))
        };

        let (web_, deck_, lasting_) = (web.clone(), deck.clone(), lasting.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::ACCESS, access.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(deck_.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(Summed(told.clone())) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(api::TASKS, Arc::new(current.clone() as Arc<dyn api::Tasks>))?;
            ctx.provide(api::KEPT, Arc::new(lasting_.clone() as Arc<dyn api::Kept>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let fiber = root
            .plugin(&phone::plugin(phone::Parts::real()), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();

        // nobody signed in gets nothing; a wrong code pairs nothing
        assert_eq!(ask("GET", "/api/app/state", None, &[]).status, 401);
        assert_eq!(
            ask(
                "GET",
                "/api/phone/inbox",
                None,
                &[("Authorization", "Bearer wrong")]
            )
            .status,
            401
        );
        let no = ask(
            "POST",
            "/api/app/pair",
            Some(json!({"code": "ZZZZZZZZ", "device": "x"})),
            &[],
        );
        assert_eq!((no.status, json_of(&no)["ok"].clone()), (401, json!(false)));

        // pair then read and answer with the key
        let code = pairs.pair_code();
        let paired = ask(
            "POST",
            "/api/app/pair",
            Some(json!({"code": code, "device": "Test iPhone"})),
            &[],
        );
        let j = json_of(&paired);
        assert_eq!(paired.status, 200, "{j}");
        assert_eq!(
            j["machine"],
            json!({"name": "deck-box", "version": sturnus_deck::VERSION, "me": "user"})
        );
        assert_eq!(
            deck.notes.lock().unwrap().last().unwrap(),
            &("手机 App 配对了：Test iPhone（本机）".to_string(), true)
        );
        let bearer = format!("Bearer {}", j["key"].as_str().unwrap());
        let key: &[(&str, &str)] = &[("Authorization", bearer.as_str())];
        let st = ask("GET", "/api/app/state", None, key);
        let v = json_of(&st);
        assert_eq!(st.status, 200);
        let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        keys.sort();
        let mut want = vec![
            "machine",
            "sessions",
            "inbox",
            "rev",
            "groups",
            "dirs",
            "workspaces",
            "tasks",
            "boards",
            "mail",
            "locks",
            "accounts",
            "kept",
            "spaces",
            "plans",
            "recover",
            "kinds",
            "terminal",
        ];
        want.sort();
        assert_eq!(keys, want);
        // (a session's page: none by that id, nor a session that lasts by that id; and nothing without a key)
        for path in [
            "/api/app/session?id=claude:none",
            "/api/app/session?kept=k-none",
        ] {
            let a = ask("GET", path, None, key);
            assert_eq!(
                (a.status, json_of(&a)),
                (404, json!({"ok": false, "msg": "这个会话已经不在了"}))
            );
        }
        assert_eq!(
            ask("GET", "/api/app/session?id=claude:none", None, &[]).status,
            401
        );
        let a = ask("GET", "/api/app/session?id=claude:abc", None, key);
        assert_eq!(
            (a.status, json_of(&a)["id"].clone()),
            (200, json!("claude:abc"))
        );
        // (a wait for news that does not come ends at its time, with the view as it was)
        let rev = v["rev"].as_str().unwrap();
        let t = Instant::now();
        let a = ask(
            "GET",
            &format!("/api/app/state?after={rev}&wait=1"),
            None,
            key,
        );
        assert_eq!((a.status, json_of(&a)["rev"].clone()), (200, json!(rev)));
        assert!(t.elapsed() >= Duration::from_millis(900));
        // (the words go by the request's language)
        let sum = json_of(&ask("GET", "/api/phone/summary", None, key));
        assert_eq!(
            (&sum["headline"], &sum["status"]),
            (&json!("1 件事在等你"), &json!("attention"))
        );
        let en: Vec<(&str, &str)> = [key, &[("X-Lang", "en")]].concat();
        assert_eq!(
            json_of(&ask("GET", "/api/phone/summary", None, &en))["headline"],
            "1 waiting for you"
        );
        assert_eq!(ask("GET", "/api/phone/summaryx", None, key).status, 404); // (one path exactly: else a file of the page)
        let inbox = json_of(&ask("GET", "/api/phone/inbox?x=1", None, key));
        let [it]: [Value; 1] = inbox["items"]
            .as_array()
            .unwrap()
            .clone()
            .try_into()
            .unwrap();
        assert_eq!(
            (&it["title"], &it["meta"], it.get("session"), it.get("kind")),
            (
                &json!("Fix the build 要你确认"),
                &json!("sturnus · work-1"),
                None,
                None
            )
        );
        // (an answer to the item shown: typed once, said on the page's line; the same again is refused)
        let iid = it["id"].as_str().unwrap();
        let a = ask(
            "POST",
            &format!("/api/phone/actions/{iid}"),
            Some(json!({"choice": "allow"})),
            key,
        );
        assert_eq!(
            (a.status, json_of(&a)),
            (200, json!({"ok": true, "msg": "已允许"}))
        );
        assert_eq!(
            typed_in.typed.lock().unwrap().clone(),
            [("claude:abc".to_string(), "1".to_string(), false)]
        );
        assert_eq!(
            deck.notes.lock().unwrap().last().unwrap(),
            &("手机上：已允许".to_string(), true)
        );
        let a = ask(
            "POST",
            &format!("/api/phone/actions/{iid}?x"),
            Some(json!({"choice": "allow"})),
            &en,
        );
        assert_eq!(
            (a.status, json_of(&a)),
            (
                409,
                json!({"ok": false, "msg": "This has been answered already"})
            )
        );
        let a = ask(
            "POST",
            "/api/phone/actions/0000000000000000",
            Some(json!({"choice": "allow"})),
            key,
        );
        assert_eq!(a.status, 409);
        assert_eq!(typed_in.typed.lock().unwrap().len(), 1);
        // (the part `kept` asks which prompt a session is at: the one the phone was shown)
        let phone = root.get::<Arc<dyn api::Phone>>(api::PHONE).unwrap();
        assert_eq!(phone.phone_prompt(&s), iid);

        // the part goes: its routes with it
        fiber.dispose().await;
        assert_eq!(ask("GET", "/api/phone/inbox", None, key).status, 404);
        assert_eq!(
            ask(
                "POST",
                "/api/phone/actions/x",
                Some(json!({"choice": "allow"})),
                key
            )
            .status,
            404
        );
        assert!(!root.has(api::PHONE));
    }));
}

// ---------- the same views and answers gone through by the Python and by this ----------

const SIDE: &str = include_str!("phone_cross/side.py");

/// The made-up state: sessions with every way of standing (at a permission prompt, at a question, at a plan, Codex at
/// a prompt, a question asked while working, working, replied and unread, quiet, quiet and lasting, ended, gone,
/// sub-agents, starting, unknown, hidden, two prompts open, in no pane), and everything beyond them a collect leaves.
/// TAG makes the prompts and replies of one pass other than another's (their items are other items).
fn cross_state(tag: &str, kids: &[String]) -> Value {
    let (kid, kid2) = (&kids[0], &kids[1]);
    let off = if tag.is_empty() { 0.0 } else { 1.0 };
    let bash = json!({"tool": "Bash", "input": {"command": "touch columba-one.txt", "description": "Create empty file"},
                      "use": format!("toolu_1{tag}"), "at": 100});
    let rm = json!({"tool": "Bash", "input": {"command": "rm -rf build", "description": "清掉构建"}, "use": format!("toolu_3{tag}"), "at": 150.5});
    let mut many = bash.clone();
    many["many"] = json!(true);
    let question = json!({"tool": "AskUserQuestion", "use": format!("toolu_2{tag}"), "at": 200, "input": {"questions": [
        {"question": "Which colour?", "header": "Colour", "multiSelect": false,
         "options": [{"label": "Red"}, {"label": "绿色"}, {"label": "Blue"}]}]}});
    let plan = format!("Step one\n{}", "a long plan, ".repeat(60));
    let long = "一句很长的话，".repeat(70);
    let ats = [
        json!(50),
        json!(200),
        json!(7),
        json!(300.5),
        json!(100),
        json!(0),
        json!(120),
        json!(120),
        json!(90),
    ];
    let works: Vec<Value> = (0..9)
        .map(|i| json!({"path": format!("/r/wt/{i}"), "branch": format!("b{i}"), "main": i == 4, "dirty": i % 3, "ahead": i, "behind": null,
                       "at": ats[i], "subject": format!("Commit {i}")}))
        .collect();
    let letters: Vec<Value> = (0..33)
        .map(|i| json!({"id": format!("{i:012x}"), "from": if i % 2 == 0 { "work-1" } else { "replier" }, "to": "user",
                       "text": if i == 32 { "很长的信".repeat(500) } else { format!("letter {i}") }, "at": 1000 + i}))
        .collect();
    let dirs: Vec<Value> = (0..35).map(|i| json!(format!("~/d{i}"))).collect();
    json!({
        "sessions": [
            {"id": "claude:perm", "name": "work-1", "kind": "claude", "state": "waiting", "since": 50, "at": 60,
             "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "title": "Fix the build", "summary": "修好构建，然后发布",
             "needs_you": "Allow the command", "asks": [{"id": "a1", "what": "Pick", "quote": "red?", "at": 5, "more": 1}],
             "tool": null, "tool_at": null, "tool_end": null, "born": 10, "prompting": true, "cc_status": "waiting", "cc_since": 90,
             "loc_live": true, "asking": bash, "waiting_for": "Bash", "project": "p1", "workspace": "w1", "branch": "main",
             "home": "<H>/r/sturnus", "pid": 4242, "origin": "deck",
             "subs": [{"id": "ag1", "task": "Look", "state": "working", "at": 7}, {"id": "ag2", "type": "Explore", "state": "", "at": 0}]},
            {"id": "claude:perm2", "name": "work-3", "kind": "claude", "state": "waiting", "since": 55, "at": 65,
             "loc": {"mux": "tmux", "session": "tmux:t", "pane": "%3", "sock": "/tmp/x"}, "prompting": true, "cc_status": "waiting",
             "cc_since": 150, "loc_live": true, "asking": rm, "born": 11, "kept": "k7"},
            {"id": "claude:ask", "name": "work-2", "kind": "claude", "state": "waiting", "since": 51, "at": 61,
             "loc": {"mux": "zellij", "session": "work", "pane": "4"}, "title": "", "summary": "Picking a colour: three to choose from",
             "prompting": true, "cc_status": "waiting", "cc_since": 90, "loc_live": true, "asking": question, "born": 12, "project": "p2",
             "cwd": "/elsewhere/x"},
            {"id": "claude:plan", "name": "planner", "kind": "claude", "state": "waiting", "since": 52, "at": 62, "prompting": true,
             "asking": {"tool": "ExitPlanMode", "input": {"plan": plan}, "use": format!("u{tag}"), "at": 1},
             "loc": {"mux": "tmux", "session": "tmux:t", "pane": "%1", "sock": "/tmp/x"}, "born": 13, "title": "", "summary": ""},
            {"id": "codex:x", "name": "cx-1", "kind": "codex", "state": "waiting", "since": 53, "at": 63, "waiting_for": "Bash", "prompting": true,
             "asking": bash, "born": 14, "loc": {"mux": "tmux", "session": "tmux:t", "pane": "%2"}, "summary": "Codex; at work"},
            {"id": "claude:tool", "name": "asker", "kind": "claude", "state": "working", "tool": "AskUserQuestion", "tool_at": 5,
             "tool_end": 1, "born": 15, "summary": "", "since": 54, "at": 64, "loc": {"mux": "zellij", "session": "lonely", "pane": "9"}},
            {"id": "claude:busy", "name": "builder", "kind": "claude", "state": "working", "title": "", "summary": long,
             "needs_you": long, "born": 5, "workspace": "w1", "project": "p1", "branch": "app-workspaces", "since": 40, "at": 99,
             "loc": {"mux": "zellij", "session": "work", "pane": "5"}},
            {"id": "claude:reply", "name": "replier", "kind": "claude", "state": "idle", "unseen": true, "replied": 70.0 + off,
             "summary": "The build is green", "needs_you": "", "said": "done", "kept": kid, "born": 8, "title": "Ship it",
             "loc": {"mux": "zellij", "session": "work", "pane": "6"}, "since": 30, "at": 70},
            {"id": "claude:stale", "name": "old", "kind": "claude", "state": "idle", "stale": true, "born": 1, "unseen": true, "replied": 1.0 + off},
            {"id": "claude:stalekept", "name": "old-kept", "kind": "claude", "state": "idle", "stale": true, "kept": kid2, "born": 2,
             "unseen": true, "replied": 30.25 + off, "summary": "Old words: kept"},
            {"id": "claude:ended", "name": "done-1", "kind": "claude", "state": "ended", "unseen": true, "born": 3},
            {"id": "codex:gone", "name": "gone-1", "kind": "codex", "state": "gone", "born": 4},
            {"id": "claude:kid", "name": "kid-1", "kind": "claude", "state": "working", "parent_id": "claude:perm", "pid": 42,
             "title": "Review", "born": 20, "kept": "k9", "summary": "Reading"},
            {"id": "claude:kid2", "name": "kid-2", "kind": "claude", "state": "idle", "parent_id": "claude:perm", "unseen": true, "born": 21},
            {"id": "codex:new", "name": "new-1", "kind": "codex", "state": "idle", "unknown": true, "starting": true, "born": 22},
            {"id": "codex:unk", "name": "unk", "kind": "codex", "state": "waiting", "unknown": true, "born": 23},
            {"id": "claude:hidden", "name": "hid", "kind": "claude", "state": "waiting", "hidden": true, "prompting": true},
            {"id": "claude:many", "name": "many", "kind": "claude", "state": "waiting", "prompting": true, "cc_status": "waiting",
             "cc_since": 90, "loc_live": true, "asking": many, "loc": {"mux": "zellij", "session": "lonely", "pane": "4"}, "born": 24},
            {"id": "claude:会话 1/2", "name": "会话一", "kind": "claude", "state": "idle", "unseen": true, "replied": 75.5 + off,
             "summary": "  多行\n文字  ", "born": 25, "loc": null},
            {"id": "claude:quiet2", "name": "quiet-2", "kind": "claude", "state": "idle", "unseen": true, "replied": 40.0 + off,
             "needs_you": "Pick a name", "born": 27, "loc": {"mux": "zellij", "session": "work", "pane": "8"}},
            {"id": "codex:mail", "name": "mailer", "kind": "codex", "state": "waiting", "waiting_for": "x".repeat(500), "born": 26, "loc": null},
        ],
        "groups": {"work": {"clients": 1, "mux": "zellij"}, "tmux:t": {"mux": "tmux", "name": "t"}, "lonely": {"clients": 0}},
        "workspaces": [
            {"key": "w1", "name": "software", "path": "<H>/r", "live": 1, "at": 300, "projects": ["p2", "p1", "p3", "nope", 5]},
            {"key": "w2", "name": "Zebra", "path": "/x", "live": 0, "at": 7300, "projects": []},
            {"key": "w3", "name": "alpha", "live": 0, "at": 7200.5, "projects": ["p3"]},
        ],
        "projects": {
            "p1": {"key": "p1", "name": "sturnus", "path": "<H>/r/sturnus", "git": true, "live": 1, "at": 300,
                   "facts": {"main": "main", "tag": "v0.21.1", "ahead": 0, "behind": 2, "works": works}},
            "p2": {"key": "p2", "name": "columba", "path": "/x/columba", "git": true, "live": 0, "at": 10, "facts": null},
            "p3": {"key": "p3", "name": "Beta", "path": "<H>/r/beta", "git": false, "live": 0, "at": 3599.9999, "facts": {}},
        },
        "digests": {"w1": {"at": 290, "headline": "One thing moves", "items": [
                        {"thing": "Phone app", "now": "a view", "sessions": ["claude:perm", "gone:1", "claude:stale", "claude:stalekept"]},
                        {"thing": "Old", "now": "", "sessions": ["gone:2"]}, {"thing": "", "sessions": ["claude:kid"]}]},
                    "w3": {"headline": "", "items": []}},
        "boards": {
            "p1": {"key": "p1", "name": "sturnus", "kind": "project", "unread": 2, "calls": 1, "last": {"from": "x", "text": "hi", "at": 280},
                   "topics": [{"id": "t1", "title": "Pairing", "closed": false, "n": 4, "at": 270}, {"id": "t2", "title": "Done", "closed": true}]},
            "w1": {"key": "w1", "name": "software", "kind": "workspace", "unread": 0, "calls": 0,
                   "last": {"from": "a", "text": "y".repeat(300), "at": 290}, "topics": []},
            "w9": {"unread": 0},
            "p2": {"name": "", "unread": 1, "last": {"at": 5}},
        },
        "tasks": [
            {"id": "t-1", "scope": "p1", "scope_name": "sturnus", "title": "Phone app", "status": "doing", "shown": "working",
             "now": "n".repeat(350), "next": "x", "at": 300,
             "sessions": [{"name": "work-1", "sid": "claude:perm", "live": true, "st": "working", "title": "T"}]},
            {"id": "t-2", "scope": "p1", "scope_name": "sturnus", "title": "Shipped", "status": "done", "at": 10, "closed": 20, "sessions": []},
            {"id": "t-3", "title": "Later", "status": "backlog", "at": 5, "sessions": [{"name": "replier"}]},
            {"id": "t-4", "title": "Dropped", "status": "dropped", "closed": 30},
            {"id": "t-5", "title": "Waits", "status": "waiting", "shown": "needs", "orphan": true,
             "sessions": [{"name": "work-1"}, {"sid": "claude:other", "name": "work-1"}]},
        ],
        "inbox": letters,
        "lock_issues": [{"key": "0123456789ab", "holder": "gone-1", "branch": "main", "repo": "/r/sturnus", "since": 100,
                         "why": "gone-1 已经退出", "waiters": ["a", "b"]}, {"key": "x"}],
        "kept": [
            {"id": "k2", "title": "Old work", "space": "s1", "spaced": 0, "show": "/r/sturnus", "kind": "codex", "name": "", "branch": "old",
             "made": 50, "at": 200, "pinned": null, "live": null, "conv": "c2", "wt": "", "model": {}, "term": null,
             "ended": {"at": 190, "why": "restart"}, "note": "n".repeat(320)},
            {"id": kid, "title": "", "space": "s1", "spaced": 1, "show": "/r/sturnus", "kind": "claude", "name": "replier", "branch": "main",
             "made": 100, "at": 300, "pinned": 7, "live": "claude:reply", "wt": "/r/sturnus/.claude/worktrees/x",
             "model": {"model": "claude-opus-5-5", "effort": "high"}, "acct": "a1",
             "term": {"n": 1, "mux": "zellij", "grp": "work", "pane": "6", "origin": "", "began": 40}, "ended": null},
            {"id": "k9", "title": null, "kind": "claude", "made": 100, "live": "claude:kid", "name": "kid-1"},
            {"id": "k3", "title": null, "made": 100, "live": "claude:gone-away", "name": ""},
            {"id": "k0", "made": null},
        ],
        "spaces": [
            {"id": "s1", "name": "Software", "grp": "", "archived": null, "made": 1, "group": "work", "n": 2, "live": 1,
             "places": [{"path": "<H>/r", "show": "", "main": 1, "there": true}, {"path": "/x/", "main": 0}, {"path": "/gone", "there": null}]},
            {"id": "s2", "name": "Put away", "archived": 9, "places": []},
            {"id": "s3", "name": "", "places": [{"path": "<H>/r/sturnus/"}]},
            {"id": "w3"},
        ],
        "plans": [
            {"id": "p-1", "title": "Morning build", "prompt": "Look at the build", "kind": "codex", "folder": "<H>/r", "space": "s1",
             "every": "daily 09:00", "live": 1, "made": 1, "last": null, "next": 400, "runs": [{"kept": "k2", "at": 100}]},
            {"id": "p-2", "prompt": "p".repeat(450), "live": 0, "next": 500,
             "runs": [{"kept": "a"}, {"at": 1}, {}, {}, {}, {}, {"kept": "z", "at": 9}]},
        ],
        "recover": ["k2"],
        "launch": {"claude": ["claude"], "pi": ["pi"], "codex": ["codex"], "cursor": ["cursor-agent"]},
        "terminal": {"way": "zellij-tab"},
        "accounts": {"a1": {"kind": "claude", "who": "someone@example.invalid"}},
        "reports": {"claude:perm": {"at": 9, "r": {"goal": "Ship it"}}, "codex:c2": {"at": 8, "r": {"goal": "Old"}},
                    "claude:reply": {"r": {"goal": "Green"}}},
        "reporting": ["claude:perm", "claude:reply"],
        "talk": [{"from": "work-1", "to": "other", "text": "later", "at": 3}, {"from": "x", "to": "y", "text": "no", "at": 2},
                 {"from": "other", "to": "work-1", "text": "t".repeat(2100), "at": 1}, {"from": "work-1", "to": "work-1", "text": "self"}],
        "dirs": dirs,
    })
}

/// The steps of one pass in one language: the state set, every view, each function on its edge cases, the prompt a
/// session is at, and answers of every kind.
fn cross_pass(lang: &str, tag: &str, kids: &[String]) -> Vec<Value> {
    let kid = kids[0].as_str();
    let mut plan: Vec<Value> = vec![];
    let mut put = |st: Value| {
        let mut st = st;
        st["lang"] = json!(lang);
        plan.push(st);
    };
    let state = cross_state(tag, kids);
    put(json!({"do": "state", "state": state}));
    put(
        json!({"do": "known", "known": {"p1": {"name": "sturnus"}, "p2": {"name": "columba"}, "p3": {}}}),
    );
    put(json!({"do": "current", "current": {"work-1": "t-1", "builder": "", "replier": "t-3"}}));
    let page = |rec: Value| json!({"ok": true, "kept": rec});
    put(json!({"do": "pages", "pages": {
        kid: page(json!({"id": kid, "title": "", "kind": "claude", "space": "s1", "show": "/r/sturnus", "name": "replier", "note": "",
                          "made": 100, "at": 300, "pinned": 7, "live": "claude:reply", "wt": "/w",
                          "segs": [{"n": 1, "kind": "claude", "conv": "c1", "how": ""}, {"n": 2, "kind": "claude", "conv": "c3", "how": "clear"}],
                          "terms": [{"n": 1, "mux": "zellij", "grp": "work", "pane": "6", "began": 40, "ended": null, "why": "", "words": "zellij attach work"}]})),
        "k2": page(json!({"id": "k2", "title": "Old work", "kind": "codex", "note": "It had stopped here", "live": null, "archived": 1,
                          "segs": [{"n": 1, "kind": "codex", "conv": "c2", "how": ""}],
                          "terms": [{"n": 1, "mux": "tmux", "grp": "tmux:t", "pane": "%1", "began": 10, "ended": 190, "why": "restart"}]})),
        "k9": page(json!({"id": "k9", "kind": "claude", "live": "claude:kid", "segs": [{"n": 1, "conv": "c9"}]})),
        "k0": page(json!({"id": "k0", "kind": null, "segs": [], "terms": null})),
        "k3": page(json!({"id": "k3", "kind": "cursor", "live": "claude:gone-away", "note": "n".repeat(1600)})),
        "kx": {"ok": true, "kept": {}},
    }, "meta": {kid: {"model": {"model": "claude-opus-5-5"}}, "k9": {"model": null}}}));
    put(json!({"do": "stories", "data": {"codex:c2": {}, "claude:kid": {"turns": []}}}));
    put(json!({"do": "tailnet", "name": "deck-box.tail0.example.invalid"}));
    // every view
    put(json!({"do": "phone_items"}));
    put(json!({"do": "phone_summary"}));
    put(json!({"do": "phone_view", "what": "summary"}));
    put(json!({"do": "phone_view", "what": "inbox"}));
    put(json!({"do": "app_view"}));
    put(json!({"do": "app_places", "on": ["claude:perm", "claude:stalekept", "claude:kid"]}));
    put(
        json!({"do": "app_lasting", "rows": [{"id": "claude:reply", "title": "Row title", "standing": "idle"},
                                             {"id": "claude:kid", "title": null, "standing": "working"}]}),
    );
    for sid in [
        "claude:perm",
        "claude:kid",
        "claude:会话 1/2",
        "codex:mail",
        "nobody",
        "",
    ] {
        put(json!({"do": "app_session", "sid": sid}));
    }
    for k in [kid, "k2", "k9", "k0", "k3", "kx", "nobody"] {
        put(json!({"do": "app_kept_page", "kid": k}));
    }
    put(json!({"do": "app_state", "after": "", "wait": 0}));
    put(json!({"do": "app_state", "after": "x", "wait": 0}));
    // a state of little: what is usual stands in for what is not there
    put(
        json!({"do": "state", "state": {"sessions": [{"id": "claude:one", "name": "one", "kind": "claude", "state": "idle", "unknown": true}]}}),
    );
    put(json!({"do": "tailnet", "name": null}));
    put(json!({"do": "app_view"}));
    put(json!({"do": "phone_view", "what": "summary"}));
    put(json!({"do": "app_places", "on": []}));
    put(json!({"do": "app_lasting", "rows": []}));
    put(json!({"do": "state", "state": cross_state(tag, kids)}));
    put(json!({"do": "tailnet", "name": "deck-box"}));
    // what a prompt is for, and the question a phone can answer
    for (tool, inp) in [
        (
            json!("Bash"),
            json!({"command": "make build", "description": "Build it"}),
        ),
        (json!("Bash"), json!({"command": "c".repeat(1300)})),
        (
            json!("Edit"),
            json!({"file_path": "/r/a.txt", "new_string": "n".repeat(320)}),
        ),
        (json!("MultiEdit"), json!({"file_path": "/r/b.txt"})),
        (
            json!("NotebookEdit"),
            json!({"notebook_path": "/r/n.ipynb", "new_string": 7}),
        ),
        (
            json!("Write"),
            json!({"file_path": "/r/c.txt", "content": "x"}),
        ),
        (json!("WebFetch"), json!({"url": "http://192.0.2.1/x"})),
        (json!("Read"), json!({"file_path": "/r/d.txt"})),
        (json!("WebSearch"), json!({"query": "herons"})),
        (json!("Glob"), json!({"pattern": "**/*.rs"})),
        (json!("Grep"), json!({})),
        (
            json!("mcp__x__y"),
            json!({"text": "说点什么", "n": 1.5, "list": [1, null, true]}),
        ),
        (json!("mcp__x__y"), json!({"": "the empty key"})),
        (json!("Task"), json!({})),
        (json!(""), json!([1, 2])),
        (json!("Mystery"), json!({"blob": "b".repeat(500)})),
    ] {
        put(json!({"do": "phone_said", "tool": tool, "inp": inp}));
    }
    let opts =
        |n: usize| -> Vec<Value> { (0..n).map(|i| json!({"label": format!("O{i}")})).collect() };
    for inp in [
        json!({"questions": [{"question": "Which?", "options": opts(2)}]}),
        json!({"questions": [{"question": "Which?", "options": opts(9)}]}),
        json!({"questions": [{"question": "Which?", "options": opts(10)}]}),
        json!({"questions": [{"question": "Which?", "options": opts(1)}]}),
        json!({"questions": [{"options": [{"label": "A"}, {"label": ""}]}]}),
        json!({"questions": [{"options": [{"label": "A"}, {}, 3, {"label": 5}]}]}),
        json!({"questions": [{"question": 7, "options": [{"label": "A"}, {"label": "B"}], "multiSelect": 0}]}),
        json!({"questions": [{"question": "Q", "options": {"a": 1}}]}),
        json!({"questions": ["Q"]}),
        json!({"questions": {}}),
        json!({}),
        json!(null),
        json!("questions"),
    ] {
        put(json!({"do": "phone_question", "inp": inp}));
    }
    let reach = json!({"kind": "claude", "cc_status": "waiting", "loc_live": true, "asking": {"at": 85}, "cc_since": 90,
                       "loc": {"mux": "zellij", "session": "work"}});
    for (more, groups) in [
        (json!({}), json!({"work": {"clients": 1}})),
        (json!({}), json!({"work": {"clients": 0}})),
        (json!({}), json!({})),
        (
            json!({"asking": {"at": 84.5}}),
            json!({"work": {"clients": 2}}),
        ),
        (json!({"asking": {}}), json!({"work": {"clients": 1}})),
        (
            json!({"asking": {"many": 1, "at": 99}}),
            json!({"work": {"clients": 1}}),
        ),
        (json!({"loc": {"mux": "tmux"}}), json!({})),
        (json!({"loc": null, "cc_since": null}), json!({})),
        (json!({"kind": "codex"}), json!({"work": {"clients": 1}})),
    ] {
        let mut s = reach.clone();
        s.as_object_mut().unwrap().extend(obj(more));
        put(json!({"do": "phone_keys_reach", "s": s, "groups": groups}));
    }
    // the prompt a session is at, as its records say this moment
    let state = cross_state(tag, kids);
    let s_of = |sid: &str| {
        state["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == sid)
            .unwrap()
            .clone()
    };
    for (sid, reg, raw) in [
        (
            "claude:perm",
            json!({"status": "waiting"}),
            json!({"state": "waiting", "asking": s_of("claude:perm")["asking"]}),
        ),
        (
            "claude:perm",
            json!({"status": "busy"}),
            json!({"state": "waiting", "asking": s_of("claude:perm")["asking"]}),
        ),
        (
            "claude:perm",
            json!(null),
            json!({"state": "waiting", "asking": {"tool": "Bash"}}),
        ),
        (
            "claude:perm",
            json!({}),
            json!({"state": "waiting", "asking": s_of("claude:perm")["asking"]}),
        ),
        ("codex:x", json!(null), json!({"state": "idle"})),
        (
            "claude:reply",
            json!({"status": "idle"}),
            json!({"state": "waiting"}),
        ),
        ("claude:reply", json!(null), json!({"state": "waiting"})),
        ("claude:reply", json!({"status": "waiting"}), json!({})),
        (
            "claude:many",
            json!({"status": "waiting"}),
            json!({"state": "waiting", "asking": s_of("claude:many")["asking"]}),
        ),
    ] {
        put(json!({"do": "now", "reg": reg, "raw": raw}));
        put(json!({"do": "phone_prompt", "s": s_of(sid)}));
    }
    // answers of every kind
    let backs = |t: Value, s: Value| json!({"do": "backs", "type": t, "say": s});
    let answer = |sid: &str, choice: &str, text: &str| json!({"do": "phone_answer", "session": sid, "choice": choice, "text": text});
    put(backs(json!([true, "typed"]), json!([true, "said"])));
    put(
        json!({"do": "now", "reg": {"status": "waiting"}, "raw": {"state": "waiting", "asking": s_of("claude:perm")["asking"]}}),
    );
    put(answer("claude:perm", "o1", ""));
    put(answer("claude:perm", "allow", ""));
    put(answer("claude:perm", "allow", ""));
    put(
        json!({"do": "now", "reg": {"status": "waiting"}, "raw": {"state": "waiting", "asking": s_of("claude:perm2")["asking"]}}),
    );
    put(answer("claude:perm2", "deny", ""));
    put(json!({"do": "phone_answer", "iid": "0000000000000000", "choice": "allow"}));
    put(
        json!({"do": "now", "reg": {"status": "waiting"}, "raw": {"state": "waiting", "asking": s_of("claude:ask")["asking"]}}),
    );
    put(backs(
        json!([false, "the pane is gone"]),
        json!([true, "said"]),
    ));
    put(answer("claude:ask", "o3", ""));
    put(backs(json!([true, "typed"]), json!([true, "said"])));
    put(answer("claude:ask", "o2", ""));
    put(
        json!({"do": "now", "reg": {"status": "waiting"}, "raw": {"state": "waiting", "asking": s_of("codex:x")["asking"]}}),
    );
    put(answer("codex:x", "allow", ""));
    put(answer("claude:many", "deny", ""));
    put(
        json!({"do": "now", "reg": {"status": "waiting"}, "raw": {"state": "working", "asking": s_of("claude:tool")["asking"]}}),
    );
    put(answer("claude:tool", "allow", ""));
    put(json!({"do": "now", "reg": null, "raw": {"state": "waiting", "asking": null}}));
    put(answer("claude:reply", "reply", "Call it Columba"));
    put(
        json!({"do": "now", "reg": {"status": "idle"}, "raw": {"state": "waiting", "asking": null}}),
    );
    put(answer("claude:reply", "reply", " \u{3000} "));
    put(answer("claude:reply", "nope", "x"));
    put(answer("claude:reply", "reply", "  Call it Columba  "));
    put(answer("claude:reply", "done", ""));
    put(answer("claude:会话 1/2", "done", ""));
    put(answer("claude:stalekept", "done", ""));
    put(backs(
        json!([true, "typed"]),
        json!([false, {"msg": "not now"}]),
    ));
    put(answer("claude:stale", "reply", "later"));
    put(backs(
        json!([true, "typed"]),
        json!([true, {"how": "type"}]),
    ));
    put(answer("claude:会话 1/2", "reply", "说吧"));
    put(backs(json!([true, "typed"]), json!([false, ""])));
    put(answer("claude:quiet2", "reply", "anyone?"));
    put(backs(
        json!([true, "typed"]),
        json!([true, {"msg": {"not": "text"}, "how": "mail"}]),
    ));
    put(answer("claude:quiet2", "reply", "again"));
    plan
}

/// What this side gives for one step of the plan.
fn cross_step(m: &Made, st: &Value, kids: &[String]) -> Value {
    let s = |k: &str| st[k].as_str().unwrap_or_else(|| panic!("{k} of {st}"));
    let state = m.deck.state.lock().unwrap().clone();
    let sessions = state["sessions"].as_array().cloned().unwrap_or_default();
    let groups = state
        .get("groups")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let known = m.deck.known.clone();
    let pname = move |s: &Obj| {
        s.get("project")
            .and_then(Value::as_str)
            .and_then(|k| api::Projects::known_of(&*known, k))
            .map(|p| py::text(p.get("name").unwrap_or(&Value::Null)))
            .unwrap_or_default()
    };
    match s("do") {
        "state" => {
            m.deck.set_state(obj(st["state"].clone()));
            Value::Null
        }
        "known" => {
            *m.deck.known.0.lock().unwrap() = obj(st["known"].clone());
            Value::Null
        }
        "current" => {
            *m.current.0.lock().unwrap() = obj(st["current"].clone());
            Value::Null
        }
        "pages" => {
            *m.lasting.pages.lock().unwrap() = obj(st["pages"].clone());
            *m.lasting.meta.lock().unwrap() = obj(st["meta"].clone());
            Value::Null
        }
        "stories" => {
            *m.told.data.lock().unwrap() = obj(st["data"].clone());
            m.told.asked.lock().unwrap().clear();
            Value::Null
        }
        "tailnet" => {
            *m.named.0.lock().unwrap() = st["name"].as_str().map(str::to_string);
            Value::Null
        }
        "now" => {
            *m.moment.lock().unwrap() = (st["reg"].as_object().cloned(), obj(st["raw"].clone()));
            Value::Null
        }
        "backs" => {
            let (t, sy) = (&st["type"], &st["say"]);
            *m.lasting.type_back.lock().unwrap() =
                (t[0].as_bool().unwrap(), t[1].as_str().unwrap().to_string());
            *m.deck.say_back.lock().unwrap() = (sy[0].as_bool().unwrap(), sy[1].clone());
            Value::Null
        }
        "phone_said" => json!(phone::phone_said(&st["tool"], &st["inp"])),
        "phone_question" => match phone::phone_question(&st["inp"]) {
            Some((q, opts)) => json!({"question": q, "options": opts}),
            None => Value::Null,
        },
        "phone_keys_reach" => json!(phone::phone_keys_reach(
            st["s"].as_object().unwrap(),
            st["groups"].as_object().unwrap()
        )),
        "phone_items" => json!(phone::phone_items(&sessions, &pname, &groups)),
        "phone_summary" => {
            let items = phone::phone_items(&sessions, &|_| String::new(), &groups);
            json!(phone::phone_summary(&sessions, &items))
        }
        "phone_view" => m.side.phone_view(s("what")),
        "app_view" => json!(m.side.app_view()),
        "app_places" => {
            let on = st["on"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect();
            json!(phone::app_places(&state, &on))
        }
        "app_lasting" => {
            let rows: Vec<Obj> = st["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| obj(r.clone()))
                .collect();
            json!(phone::app_lasting(&state, &rows))
        }
        "app_session" => json!(m.side.app_session(s("sid"))),
        "app_kept_page" => json!([m.side.app_kept_page(s("kid")).unwrap(), m.told.asked()]),
        "app_state" => json!(m.side.app_state(s("after"), st["wait"].as_f64().unwrap())),
        "phone_prompt" => json!(m.side.phone_prompt(st["s"].as_object().unwrap())),
        "phone_answer" => {
            let iid = match st.get("iid").and_then(Value::as_str) {
                Some(iid) => iid.to_string(),
                None => phone::phone_items(&sessions, &|_| String::new(), &groups)
                    .into_iter()
                    .find(|i| i["session"] == st["session"])
                    .unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            };
            let seen_now = || -> Vec<Value> {
                kids.iter()
                    .map(|k| m.book.get(k).unwrap().unwrap()["seen"].clone())
                    .collect()
            };
            let before = seen_now();
            let (code, msg) = m
                .side
                .phone_answer(&iid, s("choice"), st["text"].as_str().unwrap_or(""))
                .unwrap();
            let read: Vec<Value> = kids
                .iter()
                .zip(before.iter().zip(seen_now()))
                .filter(|(_, (a, b))| *a != b)
                .map(|(k, _)| json!([k, {"seen": true}]))
                .collect();
            let typed: Vec<Value> = m
                .lasting
                .typed
                .lock()
                .unwrap()
                .drain(..)
                .map(|(sid, text, enter)| json!([sid, text, enter]))
                .collect();
            let said: Vec<Value> = m
                .deck
                .said
                .lock()
                .unwrap()
                .drain(..)
                .map(|b| json!(["say", b]))
                .collect();
            json!([[code, msg], typed, said, read])
        }
        other => panic!("no such step: {other}"),
    }
}

#[test]
fn the_views_and_answers_as_the_python_s_are() {
    let w = world();
    let m = made(&w);
    let kids = [record(&m.book, "replier"), record(&m.book, "old-kept")];
    let mut plan = cross_pass("zh", "", &kids);
    plan.extend(cross_pass("en", "-en", &kids));
    let plan_text = py::dumps(&json!(plan), true);
    // the Python's side, in folders of its own
    let (_py_tmp, py_root) = p13::root("phone-py");
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj",
    ] {
        std::fs::create_dir_all(py_root.join(d)).unwrap();
    }
    let plan_file = py_root.join("plan.json");
    std::fs::write(&plan_file, &plan_text).unwrap();
    // (the home folder is this side's, which the Python only reads: a view names folders under it as they are, and
    // its mark is made of them)
    let home = w.p("home");
    let mut env = env_of(&py_root);
    env.retain(|(k, _)| *k != "HOME");
    env.push(("HOME", home.clone()));
    let py_side = p13::python(&py_root, SIDE, &[&home, &plan_file.to_string_lossy()], &env);
    // this side
    let inside = |s: &str| {
        let text = py::dumps(&json!(s), true);
        text[1..text.len() - 1].to_string()
    };
    let mine: Value = py::loads(&plan_text.replace("<H>", &inside(&home))).unwrap();
    let mut rust_side = vec![];
    for st in mine.as_array().unwrap() {
        let lang = if st["lang"] == "en" {
            Lang::En
        } else {
            Lang::Zh
        };
        let r = with_lang(Some(lang), || cross_step(&m, st, &kids));
        let text = py::dumps(&r, true).replace(&inside(&home), "<H>");
        rust_side.push(py::loads(&text).unwrap());
    }
    p13::same(&plan, &py_side, &rust_side);
}
