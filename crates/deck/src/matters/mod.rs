//! `matters`: the matters' side of the deck, and the teams on them. (`sturnus`, in `Deck`: the fields 3401 to 3415,
//! `team_start` to `team_act` (3856 to 3911), `matters_live`, `matters_tasks`, `show_page`, `matter_say`,
//! `matter_session`, `shown`, `reads` (5151 to 5473), `card_called` to `matter_act` (5653 to 6046); the action `matter`
//! (4681) and the routes of `Handler.do_GET` 8300 to 8361.)
//!
//! The record of matters (`sturnus_matters::Matters`) and the teams (`sturnus_teams::Teams`) are ported crates of
//! their own: this part owns one of each and puts the sessions, the models and the page round them. What it needs of
//! the world comes in through `World`: the clock, amail's tasks, the look at whether a page lets itself be shown, and
//! which agents a job with tools may run on.

mod act;
pub mod asker;
pub mod flows_cli;
mod live;
pub mod pass_cli;
mod routes;
mod secretary;
pub mod session_cli;
pub mod team_cli;
mod teams;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use serde_json::{Map, Value, json};
use sturnus_base::py;
use sturnus_matters::{Matters, Remembered};
use sturnus_store::Book;
use sturnus_teams::Teams;

use crate::api::{self, Done, Late, Obj};
use crate::config::Config;
use crate::tailnet::Tailnet;
use crate::web::Reply;

pub use routes::{Parts, plugin};
pub use teams::how_words;

/// `web_probe(url, origin, verify, owns)`.
pub type Probe = dyn Fn(&str, &str, bool, &[String]) -> Obj + Send + Sync;

/// What the part takes of the world, so that a test gives it another. (The Python's tests put functions in the place
/// of `time.time`, `A.tasks_query`, `A.task_do`, `web_probe` and `AG.RUNNERS`.)
#[derive(Clone)]
pub struct World {
    /// `time.time()`
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    /// `A.tasks_query(closed=True, limit=20000, archived=None)`: every task there is.
    pub tasks_query: Arc<dyn Fn() -> anyhow::Result<Vec<Value>> + Send + Sync>,
    /// `A.task_do(op)`: the id of the task added, when one was.
    pub task_do: Arc<dyn Fn(Value) -> anyhow::Result<Option<String>> + Send + Sync>,
    /// `web_probe(url, origin, verify=…, owns=…)`: whether a page answers and lets itself be shown inside the deck.
    pub probe: Arc<Probe>,
    /// `source in AG.RUNNERS`: whether a job with tools may run on the agent of that source.
    pub runner: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl World {
    /// This machine's.
    pub fn real() -> World {
        World {
            clock: Arc::new(sturnus_base::now),
            tasks_query: Arc::new(|| {
                let ts = sturnus_mail::tasks_query(
                    None,
                    sturnus_mail::Closed::All,
                    None,
                    20000,
                    5.0,
                    None,
                )?;
                Ok(ts.into_iter().map(Value::Object).collect())
            }),
            task_do: Arc::new(sturnus_mail::task_do),
            probe: Arc::new(|url, origin, verify, owns| {
                crate::pages::web_probe(
                    &json!(url),
                    &json!(origin),
                    verify,
                    owns,
                    &crate::pages::near::system_resolve(),
                )
            }),
            runner: Arc::new(|source| sturnus_agents::runner_of(source).is_some()),
        }
    }
}

/// What the part is made with: the settings, the parts below it, the world, and where the teams keep their files.
pub struct With {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    pub book: Arc<Book>,
    pub sessions: Arc<dyn api::Sessions>,
    pub pages: Arc<dyn api::Pages>,
    pub tasks: Arc<dyn api::Tasks>,
    pub kept: Arc<dyn api::Kept>,
    /// The tailnet as the web side knows it (`_tailnet`): what `deck_origins` names the deck by.
    pub tailnet: Arc<dyn Tailnet>,
    /// The record of matters, when a test gives one of its own (on other roots); else it is made on the book as the
    /// deck makes it.
    pub matters: Option<Arc<Matters>>,
    /// What is remembered (`MT.Remembered()`).
    pub remembered: Remembered,
    /// Where each job keeps its files, and the person's own workflows and skills ('' for none): `Teams`' `home` and
    /// `own`.
    pub teams_home: String,
    pub teams_own: String,
    /// The folder whose `teams/` holds the workflows and skills the program ships.
    pub teams_here: String,
    pub world: World,
}

/// The matters' side of the deck.
pub struct Desk {
    pub(crate) cfg: Arc<Config>,
    pub(crate) model: Arc<dyn api::Model>,
    pub(crate) book: Arc<Book>,
    pub(crate) sessions: Arc<dyn api::Sessions>,
    pub(crate) pages: Arc<dyn api::Pages>,
    pub(crate) tasks: Arc<dyn api::Tasks>,
    pub(crate) kept: Arc<dyn api::Kept>,
    pub(crate) tailnet: Arc<dyn Tailnet>,
    pub(crate) world: World,
    /// `self.matters`
    pub matters: Arc<Matters>,
    /// `self.remembered`
    pub remembered: Remembered,
    /// `self.teams`
    pub teams: Arc<Teams>,
    /// The bot, taken late: it looks things up before what was said at the line is judged.
    pub bot: Arc<Late<dyn api::Bot>>,
    /// A matter's pages and files, taken late: the person's actions on an item come with this part's action
    /// (`file_*`), and are that part's.
    pub files: Arc<Late<dyn api::Files>>,
    /// The packages, taken late: the overview's switches over what the deck spends by itself, which a team a session
    /// asks for obeys (`team_cli`). While the part is not loaded no such team is started.
    pub packs: Arc<Late<dyn api::Packs>>,
    /// When the questions of the teams' kinds were asked in the last minute (`team_cli`).
    pub(crate) team_asks: Mutex<VecDeque<f64>>,
    /// When the questions of the kinds of sessions started by sessions were asked in the last minute, and by whom (its
    /// record's id, else its name: `session_cli`).
    pub(crate) session_asks: Mutex<VecDeque<(f64, String)>>,
    /// When the questions of those kinds refused for their asker were asked in the last minute: counted apart, so that
    /// they spend nothing of the others' (`session_cli`).
    pub(crate) session_refused: Mutex<VecDeque<f64>>,
    /// The questions of those kinds that take a start, in the order they came, each with when it was taken: a loop of
    /// its own starts them, one after the other (`session_cli::session_starts_pass`).
    pub(crate) session_starts: Mutex<VecDeque<(f64, sturnus_mail::answered::Asked)>>,
    /// Sessions started at a session's word whose start could not be written down: stopped as soon as they are seen
    /// running, and until they are, by their record's id (`session_cli`). Kept in the cache's
    /// `sessions-unwanted.json` too, so that a restart does not lose them: None until it is first read there.
    pub(crate) session_unwanted: Mutex<Option<HashMap<String, session_cli::Unwanted>>>,
    /// `self.matters_tasks_at, self.matters_tasks_got`
    tasks_got: Mutex<(f64, Arc<Vec<Value>>)>,
    /// `self.matter_lock`: one sending at a time.
    pub matter_lock: Mutex<()>,
    /// `self.shows`: "the web pages sessions asked to have shown, the latest last: what the bot's page puts on the desk
    /// as cards"
    pub(crate) shows: Mutex<Vec<Obj>>,
    /// `self.team_began`, `self.team_seen`: when each team's session was started; those seen in a terminal since.
    pub team_began: Mutex<HashMap<String, f64>>,
    pub team_seen: Mutex<HashSet<String>>,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A JSON object as a dict (`{}` for anything else).
pub(crate) fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// `r if isinstance(r, dict) else {'msg': r}`
pub(crate) fn r_obj(r: &Reply) -> Obj {
    match r {
        Reply::Data(d) => d.clone(),
        Reply::Msg(m) => {
            let mut o = Obj::new();
            o.insert("msg".into(), json!(m));
            o
        }
    }
}

/// `(ok, msg)` with a line to show.
pub(crate) fn said(ok: bool, text: impl Into<String>) -> Done {
    (ok, Reply::Msg(text.into()))
}

/// `(ok, {...})` with data for the page.
pub(crate) fn data(ok: bool, v: Value) -> Done {
    (ok, Reply::Data(obj(v)))
}

/// `str(b.get(k) or '')`
pub(crate) fn word(b: &Obj, k: &str) -> String {
    py::text(py::at(b, k))
}

/// `(v or '').strip()` of a value the page sent: what is no text and not empty has no `strip` (AttributeError).
pub(crate) fn stripped(v: &Value) -> anyhow::Result<String> {
    match v {
        Value::String(s) => Ok(py::strip(s).to_string()),
        v if !py::truthy(v) => Ok(String::new()),
        v => Err(py::raise(
            "AttributeError",
            format!("'{}' object has no attribute 'strip'", py::py_type(v)),
        )),
    }
}

/// `except sqlite3.Error`: an error of the record.
pub(crate) fn sqlite_error(e: &anyhow::Error) -> bool {
    e.downcast_ref::<rusqlite::Error>().is_some()
        || matches!(
            sturnus_store::py::name_of(e).as_str(),
            "OperationalError"
                | "IntegrityError"
                | "DatabaseError"
                | "ProgrammingError"
                | "DataError"
                | "InterfaceError"
                | "InternalError"
                | "NotSupportedError"
        )
}

/// The part as the teams call it back: held weakly, so that the teams keep nothing alive.
type Me = Arc<OnceLock<Weak<Desk>>>;

fn me(cell: &Me) -> anyhow::Result<Arc<Desk>> {
    cell.get()
        .and_then(Weak::upgrade)
        .ok_or_else(|| py::raise("RuntimeError", "the matters' part is gone"))
}

impl Desk {
    /// The part, with its record of matters settled (`self.matters.settle()`, 3407) and its teams, whose four
    /// functions call back into it.
    pub fn new(with: With) -> anyhow::Result<Arc<Desk>> {
        let matters = match with.matters {
            Some(m) => m,
            None => Arc::new(Matters::new(
                with.book.clone(),
                None,
                None,
                Some(Box::new(|root: &str| {
                    sturnus_mail::key_of("p", &py::pjoin(root, ".git"))
                })),
            )?),
        };
        matters.settle()?;
        let cell: Me = Arc::new(OnceLock::new());
        let (a, b, c, d, e) = (
            cell.clone(),
            cell.clone(),
            cell.clone(),
            cell.clone(),
            cell.clone(),
        );
        let teams = Teams::open(
            with.book.clone(),
            move |kind, cwd, prompt, title| me(&a)?.team_start(kind, cwd, prompt, title),
            move |kid, text| me(&b)?.team_say(kid, text),
            move |kid| me(&c)?.team_standing(kid),
            move |kid| me(&d)?.team_stop(kid),
            &with.teams_home,
            &with.teams_own,
        )?
        .with_here(&with.teams_here)
        .with_start_how(move |kind, cwd, prompt, title, how| {
            me(&e)?.team_start_how(kind, cwd, prompt, title, how)
        });
        let desk = Arc::new(Desk {
            cfg: with.cfg,
            model: with.model,
            book: with.book,
            sessions: with.sessions,
            pages: with.pages,
            tasks: with.tasks,
            kept: with.kept,
            tailnet: with.tailnet,
            world: with.world,
            matters,
            remembered: with.remembered,
            teams: Arc::new(teams),
            bot: Late::new(),
            files: Late::new(),
            packs: Late::new(),
            team_asks: Mutex::new(VecDeque::new()),
            session_asks: Mutex::new(VecDeque::new()),
            session_refused: Mutex::new(VecDeque::new()),
            session_starts: Mutex::new(VecDeque::new()),
            session_unwanted: Mutex::new(None),
            tasks_got: Mutex::new((0.0, Arc::new(Vec::new()))),
            matter_lock: Mutex::new(()),
            shows: Mutex::new(Vec::new()),
            team_began: Mutex::new(HashMap::new()),
            team_seen: Mutex::new(HashSet::new()),
        });
        let _ = cell.set(Arc::downgrade(&desk));
        Ok(desk)
    }

    /// `time.time()`
    pub fn now(&self) -> f64 {
        (self.world.clock)()
    }

    /// `self.matters_tasks_at = 0`: the tasks are read anew at the next asking.
    pub fn tasks_anew(&self) {
        lock(&self.tasks_got).0 = 0.0;
    }

    /// `self.shows` as it is now.
    pub fn shows_now(&self) -> Vec<Obj> {
        lock(&self.shows).clone()
    }

    /// `self.note(text, ok)`
    pub(crate) fn note(&self, text: &str, ok: bool) {
        self.sessions.note(text, ok);
    }

    /// `M.remembered(self.matters_tasks(), self.remembered)`
    pub fn remembered_of(&self, tasks: &[Value]) -> anyhow::Result<Value> {
        self.matters
            .remembered(tasks, &self.remembered, Some(self.now()))
    }
}

impl api::Matters for Desk {
    fn matters_live(&self) -> Obj {
        Desk::matters_live(self)
    }

    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        Desk::matters_tasks(self)
    }

    fn show_page(
        &self,
        r: &Obj,
        ss: Option<&Obj>,
        now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        Desk::show_page(self, r, ss, now)
    }

    fn record(&self) -> Arc<Matters> {
        self.matters.clone()
    }

    fn remembered_view(&self) -> anyhow::Result<Value> {
        self.remembered_of(&self.matters_tasks())
    }

    fn teams_tick(&self) -> anyhow::Result<()> {
        self.teams.tick(Some(self.now()), false)
    }

    fn matters_tasks_anew(&self) {
        self.tasks_anew();
    }
}

/// `{**a, k: v, …}`: A with more keys laid over it.
pub(crate) fn with(mut a: Obj, more: &[(&str, Value)]) -> Obj {
    for (k, v) in more {
        a.insert((*k).to_string(), v.clone());
    }
    a
}

/// A dict of keys and values, in that order.
pub(crate) fn dict(pairs: &[(&str, Value)]) -> Obj {
    with(Map::new(), pairs)
}

/// The page's address of the matter MID (`dkHref`): `#/m/` and its id, each byte that is not a letter, a digit or one
/// of `-_.!~*'()` written as `%XX`, as `encodeURIComponent` writes it.
pub(crate) fn dk_href(mid: &str) -> String {
    let mut out = String::from("#/m/");
    for b in mid.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
