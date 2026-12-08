//! `summaries`: what the models write of the sessions, and the models themselves. (`sturnus`: the classes
//! `Summaries` 2190, `Reports` 2375, `Cuts` 2523, `Stories` 2594, `Digests` 2738 with their prompts and the functions
//! they stand on; voice input, 1499 to 2046; and of `Deck`: `assist` 3950, `recommend` 3986, `summarize_loop` 4250,
//! `review_cfg` 4293, `review_step` 4301, `report` 4321, `voice_view` 6822, `models_view` 6827, `model_from` 6837,
//! with the actions and routes `api.rs` lists for this part.)
//!
//! Each class keeps a JSON file in the cache folder, the same file in the same layout as the Python's, written as the
//! Python writes it. Their state is behind locks of their own, held only around a read or a write: never while a
//! model is asked.
//!
//! What the part takes of the world (the clock, the ids it makes, amail's tasks, the calls voice input makes to an
//! address) comes in as `World`, so that a test gives it another: the Python's tests put functions of their own in
//! `S.ask_model`'s and `S.http_json`'s place; here the struct is made with them.

pub mod cuts;
pub mod digests;
mod hub;
pub mod prompts;
pub mod reports;
mod routes;
pub mod stories;
pub mod sums;
pub mod voice;

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use regex::Regex;
use serde_json::Value;
use sturnus_base::{now, paths, py, py_slice};
use sturnus_mail::tasks::Closed;

use crate::api::Obj;

pub use cuts::{Cuts, Seg, cut_into, talk_of};
pub use digests::Digests;
pub use hub::{Hub, With, own_names, tasks_between};
pub use reports::Reports;
pub use routes::{ACTS, plugin, plugin_in};
pub use stories::{Stories, turn_at};
pub use sums::{Summaries, asked_in};
pub use voice::Voice;

/// `DAY` (7446).
pub const DAY: f64 = 86400.0;

/// The clock (`time.time()`).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// N random bytes as hex (`secrets.token_hex(n)`, `os.urandom(n).hex()`).
pub type Token = Arc<dyn Fn(usize) -> String + Send + Sync>;

/// amail's tasks, as this part reads and changes them (`A.tasks_query`, `A.tasks_gone`, `A.task_do`).
pub trait TaskStore: Send + Sync {
    /// `A.tasks_query(closed=CLOSED, archived=ARCHIVED, limit=LIMIT)`: tasks, newest change first, with their
    /// sessions.
    fn query(&self, closed: Closed, archived: Option<bool>, limit: i64)
    -> anyhow::Result<Vec<Obj>>;

    /// `A.tasks_gone(scope)`: the titles of a scope's ended and deleted tasks (twenty at most).
    fn gone(&self, scope: &str) -> anyhow::Result<Vec<String>>;

    /// `A.task_do(op)`: one change.
    fn task_do(&self, op: Value) -> anyhow::Result<()>;
}

/// amail's own store of tasks (`STURNUS_TASKS`).
pub struct AmailTasks;

impl TaskStore for AmailTasks {
    fn query(
        &self,
        closed: Closed,
        archived: Option<bool>,
        limit: i64,
    ) -> anyhow::Result<Vec<Obj>> {
        sturnus_mail::tasks::tasks_query(None, closed, None, limit, 5.0, archived)
    }

    fn gone(&self, scope: &str) -> anyhow::Result<Vec<String>> {
        sturnus_mail::tasks::tasks_gone(scope, 20)
    }

    fn task_do(&self, op: Value) -> anyhow::Result<()> {
        sturnus_mail::tasks::task_do(op).map(|_| ())
    }
}

/// What the part takes of the world.
#[derive(Clone)]
pub struct World {
    /// `time.time()`.
    pub clock: Clock,
    /// `secrets.token_hex(n)`: an ask's id (6), a flow's (3), a form's boundary (12).
    pub token: Token,
    /// `CACHE`: where each class keeps its file.
    pub cache: PathBuf,
    /// The settings file (`CONF`): `voice_key` reads it as it is on disk.
    pub conf: PathBuf,
    /// The keys kept apart from the settings (`SECRETS`).
    pub secrets: PathBuf,
    /// amail's tasks.
    pub tasks: Arc<dyn TaskStore>,
    /// What voice input asks of a service at an address, and the pauses between its askings.
    pub fetch: Arc<voice::Fetch>,
    pub sleep: Arc<dyn Fn(f64) + Send + Sync>,
}

impl World {
    /// This machine's.
    pub fn real() -> World {
        World {
            clock: Arc::new(now),
            token: Arc::new(token_hex),
            cache: paths::cache(),
            conf: paths::conf(),
            secrets: crate::config::secrets_path(),
            tasks: Arc::new(AmailTasks),
            fetch: Arc::new(voice::fetch),
            sleep: Arc::new(|s| std::thread::sleep(std::time::Duration::from_secs_f64(s.max(0.0)))),
        }
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }
}

/// N random bytes, as hex.
pub fn token_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---------- what the classes share ----------

/// A lock had whatever another thread did while holding it.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A key of a session or a row (`s.get(k)`): None when it is not there.
pub(crate) fn at<'a>(s: &'a Obj, k: &str) -> &'a Value {
    s.get(k).unwrap_or(&py::NULL)
}

/// `f'{type(e).__name__}: {e}'[:300]`: what a pass that failed is shown as.
pub(crate) fn described(e: &anyhow::Error) -> String {
    py_slice(&sturnus_store::py::described(e), 0, 300).to_string()
}

static JSON_IN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\{.*\}").unwrap());

/// What a model said, as JSON: from its first `{` to its last `}` (`re.search(r'\{.*\}', out, re.S)`), or None.
pub(crate) fn json_in(out: &str) -> Option<&str> {
    JSON_IN.find(out).map(|m| m.as_str())
}

/// `json.loads(re.search(r'\{.*\}', out, re.S).group(0))`: with Python's words for an answer with no JSON in it.
///
/// (Read with `py::loads_answer`: the first whole value of that stretch, what follows it let go, at the first of its
/// braces where one with a key begins. Fixed in 0.45.1: the Python read the whole stretch, and refused good JSON
/// followed by words holding a `}` with "Extra data"; and braces in the words before it made the answer no answer, or
/// `{}`.)
pub(crate) fn answer_of(out: &str) -> anyhow::Result<Value> {
    let Some(j) = json_in(out) else {
        return Err(py::raise(
            "AttributeError",
            "'NoneType' object has no attribute 'group'",
        ));
    };
    py::loads_answer(j)
}

/// `(d or {}).get(k)`: None for what is false, a dict's value, and for anything else Python's AttributeError.
pub(crate) fn get_of<'a>(d: &'a Value, k: &str) -> anyhow::Result<&'a Value> {
    match d {
        Value::Object(o) => Ok(o.get(k).unwrap_or(&py::NULL)),
        v if !py::truthy(v) => Ok(&py::NULL),
        v => Err(py::raise(
            "AttributeError",
            format!("'{}' object has no attribute 'get'", py::py_type(v)),
        )),
    }
}

/// `for x in (v or [])`: what iterating a value gives, with Python's TypeError for a number.
pub(crate) fn each(v: &Value) -> anyhow::Result<Vec<Value>> {
    if py::truthy(v) {
        py::iterate(v)
    } else {
        Ok(Vec::new())
    }
}

/// A JSON file read as the Python's `A.get(file, default)` reads it: None when it is not there or is no JSON.
pub(crate) fn read_json(file: &std::path::Path) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    py::loads(&text).ok()
}

/// `A.get(file, {}) or {}`: a dict kept in a file (anything else read as an empty one).
pub(crate) fn read_obj(file: &std::path::Path) -> Obj {
    match read_json(file) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    }
}

/// `A.get(file, []) or []`: a list of dicts kept in a file (what is no dict in it left out).
pub(crate) fn read_rows(file: &std::path::Path) -> Vec<Obj> {
    match read_json(file) {
        Some(Value::Array(a)) => a
            .into_iter()
            .filter_map(|v| match v {
                Value::Object(o) => Some(o),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// An error of the system as Python raises it: its name by its kind, its words as `OSError` has them.
pub(crate) fn io_raise(e: &std::io::Error, filename: Option<&str>) -> anyhow::Error {
    py::raise(py::os_error_kind(e), py::os_error(e, filename))
}

/// `A.put(file, obj)`: written whole or not at all, as the Python writes it (`json.dump(…, ensure_ascii=False)`).
pub(crate) fn write_json(file: &std::path::Path, v: &Value) -> anyhow::Result<()> {
    sturnus_mail::put(file, v, None).map_err(|e| {
        let tmp = format!("{}.{}.tmp", file.display(), std::process::id());
        io_raise(&e, Some(&tmp))
    })
}

/// `os.makedirs(CACHE, exist_ok=True)`.
pub(crate) fn makedirs(d: &std::path::Path) -> anyhow::Result<()> {
    py::makedirs(d, 0o777).map_err(|e| io_raise(&e, Some(&d.to_string_lossy())))
}

/// `-(x or 0)` of a key, for sorting the newest first.
pub(crate) fn newest(s: &Obj, k: &str) -> f64 {
    -py::num0(at(s, k))
}
