//! Stand-ins for what the summaries' part takes: a model that gives the answers it is handed and keeps the prompts, the
//! sessions' part, the parts above it, amail's tasks, a service at an address, the clock and the ids. (The Python's
//! tests put functions of their own in the module's places; these are the same, given through the constructor.)

#![allow(dead_code)] // (each test binary uses its part)

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Ask, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::summaries::voice::{Call, Fetched};
use sturnus_deck::summaries::{TaskStore, World};
use sturnus_mail::tasks::Closed;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn obj(v: Value) -> Obj {
    v.as_object().cloned().expect("a dict")
}

/// An answer handed to a stand-in: `{say: text}`, or `{raise: [name, words]}`.
fn answer(a: &Value) -> anyhow::Result<String> {
    if let Some([name, words]) = a.get("raise").and_then(Value::as_array).map(Vec::as_slice) {
        return Err(py::raise(&py::py_str(name), py::py_str(words)));
    }
    Ok(py::py_str(&a["say"]))
}

/// A model: the answers it is handed, in turn (none left: a RuntimeError), and the prompts it was asked with their
/// role. It can search as the settings say (`can_search`).
pub struct Canned {
    pub answers: Mutex<VecDeque<Value>>,
    pub asked: Mutex<Vec<Value>>,
    pub cfg: Mutex<Option<Arc<Config>>>,
    /// How each was asked: `[role, timeout, search]`.
    pub hows: Mutex<Vec<Value>>,
}

impl Canned {
    pub fn new() -> Arc<Canned> {
        Arc::new(Canned {
            answers: Mutex::default(),
            asked: Mutex::default(),
            cfg: Mutex::default(),
            hows: Mutex::default(),
        })
    }

    pub fn hand(&self, list: &[Value]) {
        *lock(&self.answers) = list.iter().cloned().collect();
    }

    pub fn say(&self, text: &str) {
        lock(&self.answers).push_back(json!({"say": text}));
    }

    pub fn taken(&self) -> Vec<Value> {
        std::mem::take(&mut *lock(&self.asked))
    }
}

impl api::Model for Canned {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        lock(&self.asked).push(json!([role, prompt]));
        lock(&self.hows).push(json!([role, how.timeout, how.search]));
        let a = lock(&self.answers)
            .pop_front()
            .unwrap_or_else(|| json!({"raise": ["RuntimeError", "no answer left"]}));
        answer(&a)
    }

    fn can_search(&self, role: &str) -> bool {
        lock(&self.cfg)
            .as_ref()
            .is_some_and(|c| sturnus_deck::models::can_search(&c.all(), role))
    }
}

/// The workspaces and projects: only what this part reads of them.
pub struct Known(pub Mutex<Obj>);

impl api::Projects for Known {
    fn known(&self) -> Obj {
        lock(&self.0).clone()
    }
    fn known_of(&self, key: &str) -> Option<Obj> {
        lock(&self.0).get(key).and_then(Value::as_object).cloned()
    }
    fn ws_channel(&self, _: &str) -> Option<Obj> {
        None
    }
    fn r#where(&self, _: &str) -> Obj {
        Obj::new()
    }
    fn attribute(&self, _: &mut Obj) -> bool {
        false
    }
    fn workspace_paths(&self) -> Vec<String> {
        vec![]
    }
    fn holds_projects(&self, _: &str) -> bool {
        false
    }
    fn places_clear(&self) {}
    fn settle(&self, _: &mut Obj, _: &str, _: &str) {}
    fn wpath(&self, _: &str) -> Option<String> {
        None
    }
    fn facts_of(&self, _: &str) -> Value {
        Value::Null
    }
    fn configured(&self) -> Vec<String> {
        vec![]
    }
    fn ever_has(&self, _: &str) -> bool {
        false
    }
    fn projects_in(&self, _: &str) -> Vec<Obj> {
        vec![]
    }
    fn set_manual(&self, _: &str, _: &str) {}
}

/// The sessions' part: a state, the sessions of a collect, what they said to each other, the projects; the lines
/// noted on the page.
pub struct Desk {
    pub state: Mutex<Obj>,
    pub all: Mutex<Arc<Vec<Obj>>>,
    pub everyone: Mutex<Arc<Vec<Obj>>>,
    pub talk: Mutex<Vec<Obj>>,
    pub known: Arc<Known>,
    pub noted: Mutex<Vec<(String, bool)>>,
}

impl Desk {
    pub fn new() -> Arc<Desk> {
        Arc::new(Desk {
            state: Mutex::new(obj(json!({"sessions": [], "groups": {}}))),
            all: Mutex::default(),
            everyone: Mutex::default(),
            talk: Mutex::default(),
            known: Arc::new(Known(Mutex::default())),
            noted: Mutex::default(),
        })
    }
}

impl api::Sessions for Desk {
    fn find(&self, sid: &str) -> Option<Obj> {
        py::items(lock(&self.state).get("sessions").unwrap_or(&Value::Null))
            .into_iter()
            .filter_map(|s| s.as_object().cloned())
            .find(|s| s.get("id").and_then(Value::as_str) == Some(sid))
    }
    fn find_name(&self, _: &str) -> Option<Obj> {
        None
    }
    fn note(&self, text: &str, ok: bool) {
        lock(&self.noted).push((text.into(), ok));
    }
    fn say(&self, _: &Obj) -> anyhow::Result<api::Done> {
        anyhow::bail!("not here")
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        lock(&self.everyone).clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        lock(&self.all).clone()
    }
    fn everyone_update(&self, _: &str, _: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::new(lock(&self.state).clone())
    }
    fn state_put(&self, keys: Obj) {
        lock(&self.state).extend(keys);
    }
    fn changed_notify(&self) {}
    fn changed_wait(&self, _: f64) {}
    fn launched_put(&self, _: &str, _: Obj) {}
    fn launched_kept(&self, _: &str) -> bool {
        false
    }
    fn pending_put(&self, _: &str, _: &str) {}
    fn linking_put(&self, _: &str, _: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        self.known.clone()
    }
    fn talk_all(&self) -> Vec<Obj> {
        lock(&self.talk).clone()
    }
}

/// `mind`: where a project's new session goes, as `Deck.ws_group` (4017) says it, from the sessions' state.
pub struct Mind(pub Arc<Desk>);

impl api::Mind for Mind {
    fn wake(&self, _: &str, _: bool) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn ws_group(&self, proj: Option<&Obj>) -> Option<String> {
        let proj = proj?;
        let ws = proj.get("workspace").filter(|w| py::truthy(w))?;
        let key = sturnus_mail::key_of("w", &py::py_str(ws));
        let state = api::Sessions::state(self.0.as_ref());
        let w = py::items(state.get("workspaces").unwrap_or(&Value::Null))
            .into_iter()
            .find(|w| py::get(w, "key") == key.as_str())?;
        let groups = py::items(py::get(&w, "groups"));
        groups.first().and_then(Value::as_str).map(String::from)
    }
}

/// `queue`: what waits.
pub struct Queue(pub Mutex<Vec<Obj>>);

impl api::Queue for Queue {
    fn queue_act(&self, _: &Obj) -> anyhow::Result<api::Done> {
        anyhow::bail!("not here")
    }
    fn queue(&self) -> Vec<Obj> {
        lock(&self.0).clone()
    }
}

/// `tasks`: where a session's tasks are kept, by its id; the task lists looked over (counted).
pub struct Tasks {
    pub scopes: Mutex<Obj>,
    pub tidied: Mutex<u32>,
}

impl api::Tasks for Tasks {
    fn scope_at(&self, _: &str) -> Option<(String, String)> {
        None
    }
    fn scope_of(&self, s: &Obj) -> Option<(String, String)> {
        let sid = py::py_str(s.get("id").unwrap_or(&Value::Null));
        let sc = lock(&self.scopes).get(&sid).cloned()?;
        let sc = sc.as_array()?;
        Some((py::py_str(&sc[0]), py::py_str(&sc[1])))
    }
    fn task_brief(&self, _: &Obj) -> String {
        String::new()
    }
    fn tasks_tick(&self, _: &[Obj]) -> Vec<Obj> {
        vec![]
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        *lock(&self.tidied) += 1;
        Ok(())
    }
    fn tasks_current(&self) -> Obj {
        Obj::new()
    }
}

/// amail's tasks: the plan's open ones and gone titles; what was asked of them, kept.
#[derive(Default)]
pub struct Store {
    pub open: Mutex<Vec<Obj>>,
    pub gone: Mutex<Obj>,
    pub ops: Mutex<Vec<Value>>,
}

impl TaskStore for Store {
    fn query(
        &self,
        closed: Closed,
        archived: Option<bool>,
        limit: i64,
    ) -> anyhow::Result<Vec<Obj>> {
        let closed = match closed {
            Closed::No => json!(false),
            Closed::All => json!(true),
            Closed::Since(t) => json!(t),
        };
        lock(&self.ops).push(json!(["query", closed, archived, limit]));
        Ok(lock(&self.open).clone())
    }
    fn gone(&self, scope: &str) -> anyhow::Result<Vec<String>> {
        lock(&self.ops).push(json!(["gone", scope, 20]));
        Ok(
            py::items(lock(&self.gone).get(scope).unwrap_or(&Value::Null))
                .iter()
                .map(py::py_str)
                .collect(),
        )
    }
    fn task_do(&self, op: Value) -> anyhow::Result<()> {
        lock(&self.ops).push(json!(["do", op]));
        Ok(())
    }
}

/// A service at an address: the plan's answers in turn (`{json}`, `{raw}`, `{status, body}`, `{raise}`), and the
/// calls made, as `[url, data (latin-1), headers, method, timeout]`; nothing leaves the process.
#[derive(Default)]
pub struct Net {
    pub answers: Mutex<VecDeque<Value>>,
    pub calls: Mutex<Vec<Value>>,
    pub slept: Mutex<Vec<f64>>,
}

impl Net {
    pub fn fetch(&self, c: &Call) -> anyhow::Result<Fetched> {
        let data = c
            .data
            .map(|d| d.iter().map(|b| char::from(*b)).collect::<String>());
        let headers: Vec<Value> = c.headers.iter().map(|(k, v)| json!([k, v])).collect();
        // (the seconds as the Python's caller wrote them: 90, not 90.0)
        let timeout = if c.timeout.fract() == 0.0 {
            json!(c.timeout as i64)
        } else {
            json!(c.timeout)
        };
        lock(&self.calls).push(json!([c.url, data, headers, c.method, timeout]));
        let a = lock(&self.answers)
            .pop_front()
            .unwrap_or_else(|| json!({"raise": ["ConnectionRefusedError", "nothing there"]}));
        if let Some(r) = a.get("raise") {
            return Err(py::raise(&py::py_str(&r[0]), py::py_str(&r[1])));
        }
        if let Some(code) = a.get("status") {
            let body = py::py_str(&a["body"]).into_bytes();
            return Ok(Fetched::Status(code.as_u64().unwrap_or(500) as u16, body));
        }
        if let Some(raw) = a.get("raw") {
            return Ok(Fetched::Body(py::py_str(raw).into_bytes()));
        }
        Ok(Fetched::Body(py::dumps(&a["json"], true).into_bytes()))
    }
}

/// The ids as the Python's side makes them: a count, written as N bytes of hex; a form's boundary 'ab' twelve times.
pub fn counted() -> Arc<dyn Fn(usize) -> String + Send + Sync> {
    let n = Arc::new(Mutex::new(0u64));
    Arc::new(move |bytes| {
        if bytes == 12 {
            return "ab".repeat(12);
        }
        let mut n = lock(&n);
        *n += 1;
        format!("{:0width$x}", *n, width = 2 * bytes)
    })
}

/// A world of the test's: its own folders, the clock in CLOCK, counted ids, the stand-in store and service.
pub fn world(root: &Path, clock: Arc<Mutex<f64>>, store: Arc<Store>, net: Arc<Net>) -> World {
    let conf: PathBuf = root.join("conf/config.json");
    let n2 = net.clone();
    World {
        clock: Arc::new(move || *lock(&clock)),
        token: counted(),
        cache: root.join("cache"),
        secrets: conf.parent().unwrap().join("secrets.json"),
        conf,
        tasks: store,
        fetch: Arc::new(move |c| net.fetch(c)),
        sleep: Arc::new(move |s| lock(&n2.slept).push(s)),
    }
}

/// What a test's world asks of the system's: nothing beyond its folder.
pub fn env_of(root: &Path) -> Vec<(&'static str, String)> {
    let p = |x: &str| root.join(x).to_string_lossy().into_owned();
    vec![
        ("HOME", p("home")),
        ("AMAIL_HOME", p("mail")),
        ("STURNUS_CACHE", p("cache")),
        ("STURNUS_CONF", p("conf/config.json")),
        ("STURNUS_TASKS", p("tasks.db")),
        ("AMAIL_CLAUDE_SESSIONS", p("none")),
        ("CODEX_HOME", p("home/.codex")),
        ("STURNUS_DRY", "1".into()),
    ]
}

/// The folders of a test's world, made anew (what was there before is taken away).
pub fn fresh(root: &Path) {
    if root.exists() {
        std::fs::remove_dir_all(root).unwrap();
    }
    for d in ["home", "mail", "cache", "conf", "none", "t"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
}
