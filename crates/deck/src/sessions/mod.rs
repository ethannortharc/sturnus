//! `sessions`: the live sessions, collected every two seconds, and the state the page polls. (`sturnus`: the class
//! `Deck`'s `collect`, `layout`, `boards_view`, `window`, `retitle`, `loop`, `publish`, `lock_issues`, `find`, `note`,
//! `rename`, `_ask`, with `Talk` and the functions they stand on; the actions and routes `api.rs` lists for this
//! part.)
//!
//! The hub owns what the page is shown: every collect makes a new state and puts it where the readers take it,
//! whole. A session is an `Obj`, as it is a dict in the Python; within a collect the sessions are one `Vec`, and
//! where the Python goes by which dict it is (`p is not s`), this goes by its place in the list.
//!
//! The parts above this one in the load order are taken late (`api::LATE`): while one is not loaded, the collect
//! leaves out what it would have said.

mod acts;
pub(crate) mod back;
mod collect;
pub mod go_on;
mod launched;
mod routes;
pub mod talk;
mod views;
pub mod world;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_base::{now, py};
use sturnus_store::Book;
use sturnus_terms::Terms;

use crate::api::{self, Late, Obj};
use crate::config::Config;
use talk::Talk;
use world::Here;

pub use routes::{ACTS, MakeProjects, Parts, plugin};
pub use views::{lock_issues, window};

/// (who the person is on amail when writing from this page)
pub const ME_NAME: &str = "user";
/// The key of a part's `say` that says what Sturnus composed of the words (`deck_said::Offer::to_json`).
pub const SAID_KEY: &str = "deck_said";

/// `ORDER_RANK`: how pressing a state is.
pub fn order_rank(state: &str) -> i64 {
    match state {
        "waiting" => 0,
        "working" => 1,
        "idle" => 2,
        _ => 9,
    }
}

/// A key of a session, or None (`s.get(k)`).
pub(crate) fn at<'a>(s: &'a Obj, k: &str) -> &'a Value {
    s.get(k).unwrap_or(&Value::Null)
}

/// Whether a key of a session is there and true (`if s.get(k)`).
pub(crate) fn has(s: &Obj, k: &str) -> bool {
    py::truthy(at(s, k))
}

/// A key of a session that is text; "" for anything else.
pub(crate) fn text_at<'a>(s: &'a Obj, k: &str) -> &'a str {
    at(s, k).as_str().unwrap_or("")
}

/// `s['state'] in ('gone', 'ended')`
pub(crate) fn over(s: &Obj) -> bool {
    matches!(text_at(s, "state"), "gone" | "ended")
}

/// A process's number as a session carries it (`s.get('pid')`), when it is one.
pub(crate) fn pid_at(s: &Obj, k: &str) -> Option<i64> {
    Some(at(s, k))
        .filter(|v| py::truthy(v))
        .and_then(py::int_of)
}

/// The state and the sessions, changed together under the Python's `self.lock`.
struct Shown {
    /// The state the page polls.
    state: Arc<Obj>,
    encoded: Arc<std::sync::OnceLock<crate::web::answer::JsonSnapshot>>,
    /// All the sessions, the ended ones too; the state holds those on the page.
    everyone: Arc<Vec<Obj>>,
}

impl Shown {
    fn replace(&mut self, state: Obj) {
        self.state = Arc::new(state);
        self.encoded = Default::default();
    }
}

/// What only a collect reads and writes, from one to the next.
#[derive(Default)]
pub(crate) struct Own {
    /// (pid -> how it was started: the process tree above it does not change)
    pub origins: HashMap<Option<i64>, String>,
    /// (a session's id -> its name: a Claude session renamed takes its channel places along)
    pub names: HashMap<String, String>,
    /// (a Codex window, by its process and when that started -> the id of the thread it showed: it keeps it)
    pub held: HashMap<(i64, u64), String>,
    /// (a session's id -> when it began: found once, so the column's order holds still)
    pub born_at: HashMap<String, f64>,
    /// (a pane -> when to try its title again)
    pub failed: HashMap<String, f64>,
    /// (where sessions were opened, for picking where a new one runs; when that was last put together)
    pub dirs: Vec<String>,
    pub dirs_at: f64,
    /// (the cards an earlier run of this deck left are among `launched` again)
    pub again: bool,
    /// (the page's view of the channels: channel -> (what its folders said then, the view))
    pub boards_at: HashMap<String, (Value, Obj)>,
    /// (a Codex thread's file -> its size and time when read, and the error its last turn ended on: `go_on::mark`)
    #[allow(clippy::type_complexity)]
    pub errors: HashMap<String, ((u64, Option<std::time::SystemTime>), Option<(f64, Obj)>)>,
}

/// What the hub is made with: the settings, the world, the parts below it.
pub struct With {
    pub cfg: Arc<Config>,
    pub terms: Arc<Terms>,
    pub book: Arc<Book>,
    pub projects: Arc<dyn api::Projects>,
    pub accounts: Arc<dyn api::Accounts>,
    /// How amail is run as a program (`[sys.executable, APP/amail]`): for a rename.
    pub amail: Vec<String>,
}

pub struct Hub {
    pub cfg: Arc<Config>,
    /// The processes and the terminals.
    pub terms: Arc<Terms>,
    pub here: Here,
    /// (the sessions that last, and their workspaces)
    pub book: Arc<Book>,
    pub projects: Arc<dyn api::Projects>,
    pub accounts: Arc<dyn api::Accounts>,
    pub(crate) amail: Vec<String>,
    // (the parts above this one, had while they are loaded)
    pub spaces: Arc<Late<dyn api::Spaces>>,
    pub kept: Arc<Late<dyn api::Kept>>,
    pub tasks: Arc<Late<dyn api::Tasks>>,
    pub summaries: Arc<Late<dyn api::Summaries>>,
    pub queue: Arc<Late<dyn api::Queue>>,
    pub plans: Arc<Late<dyn api::Plans>>,
    pub matters: Arc<Late<dyn api::Matters>>,
    pub mind: Arc<Late<dyn api::Mind>>,
    /// The packages, taken late: the overview's switches, which hold a session's going on after a usage limit too
    /// (`go_on`).
    pub packs: Arc<Late<dyn api::Packs>>,
    /// What going on after a usage limit keeps in memory (`go_on::Memo`).
    pub(crate) go_on: Mutex<go_on::Memo>,
    shown: Mutex<Shown>,
    /// The sessions as a collect has them a moment before the state is put together.
    all: RwLock<Arc<Vec<Obj>>>,
    /// (told after every collect: the phone app's calls wait on it for news)
    changed: (Mutex<u64>, Condvar),
    events: Mutex<VecDeque<Value>>,
    pub(crate) talk: Mutex<Talk>,
    /// A pane -> the title it was given.
    pub(crate) titles: Mutex<Obj>,
    /// marker -> the name a Codex thread started from this page takes once it shows up
    pending: Mutex<Obj>,
    /// marker -> what was started from this page, until its session shows up
    launched: Mutex<Obj>,
    /// marker -> the task a session started from this page is for, until it is a session
    linking: Mutex<Obj>,
    /// a Codex thread's id -> when the deck ended the window that showed it
    windows_ended: Mutex<HashMap<String, f64>>,
    pub(crate) own: Mutex<Own>,
    /// The projects the page shows (`projects_shown`): none before the first collect.
    shown_projects: RwLock<Option<HashSet<String>>>,
    /// When the teams were last moved on.
    teams_at: Mutex<f64>,
    /// When the record was last asked to go through what was said since; what the last going-through failed with
    /// ('' when it went well), and what the page was last told of that.
    record_at: Mutex<f64>,
    record_err: Arc<Mutex<String>>,
    record_said: Mutex<String>,
    /// When this deck started (`STARTED`).
    pub started: f64,
}

fn empty_state() -> Obj {
    let Value::Object(o) = json!({"sessions": [], "talk": [], "groups": {}, "locks": [], "at": 0})
    else {
        unreachable!()
    };
    o
}

impl Hub {
    pub fn new(with: With) -> Hub {
        let titles = match sturnus_base::get(sturnus_base::paths::cache().join("titles.json")) {
            Some(Value::Object(t)) => t,
            _ => Obj::new(),
        };
        Hub {
            here: Here::new(with.terms.clone()),
            cfg: with.cfg,
            terms: with.terms,
            book: with.book,
            projects: with.projects,
            accounts: with.accounts,
            amail: with.amail,
            spaces: Late::new(),
            kept: Late::new(),
            tasks: Late::new(),
            summaries: Late::new(),
            queue: Late::new(),
            plans: Late::new(),
            matters: Late::new(),
            mind: Late::new(),
            packs: Late::new(),
            go_on: Mutex::new(go_on::Memo::default()),
            shown: Mutex::new(Shown {
                state: Arc::new(empty_state()),
                encoded: Default::default(),
                everyone: Arc::new(Vec::new()),
            }),
            all: RwLock::new(Arc::new(Vec::new())),
            changed: (Mutex::new(0), Condvar::new()),
            events: Mutex::new(VecDeque::new()),
            talk: Mutex::new(Talk::new()),
            titles: Mutex::new(titles),
            pending: Mutex::new(Obj::new()),
            launched: Mutex::new(Obj::new()),
            linking: Mutex::new(Obj::new()),
            windows_ended: Default::default(),
            own: Mutex::new(Own::default()),
            shown_projects: RwLock::new(None),
            teams_at: Mutex::new(0.0),
            record_at: Mutex::new(0.0),
            record_err: Arc::default(),
            record_said: Mutex::default(),
            started: now(),
        }
    }

    /// The cards of what is not awaited any more (`launched_over`) taken off SHOWN; whether there was one.
    fn cards_off(&self, shown: &mut Shown) -> bool {
        let launched = self.launched.lock().unwrap();
        let awaited = |id: &str| {
            let mark = id.strip_prefix("new:");
            mark.is_some_and(|m| launched.contains_key(m))
        };
        let stands = |s: &Obj| !has(s, "starting") || awaited(text_at(s, "id"));
        if shown.everyone.iter().all(stands) {
            return false;
        }
        let everyone = shown.everyone.iter().filter(|s| stands(s)).cloned();
        shown.everyone = Arc::new(everyone.collect());
        let mut state = (*shown.state).clone();
        if let Some(Value::Array(rows)) = state.get_mut("sessions") {
            rows.retain(|s| s.as_object().is_none_or(stands));
        }
        shown.replace(state);
        true
    }

    /// The projects the page shows, for the loop that reads their git facts (`getattr(deck, 'projects_shown', busy)`:
    /// none before the first collect).
    pub fn projects_shown(&self) -> Option<HashSet<String>> {
        self.shown_projects.read().unwrap().clone()
    }

    /// The page's events, the newest first (`list(self.events)`).
    pub(crate) fn events(&self) -> Vec<Value> {
        self.events.lock().unwrap().iter().cloned().collect()
    }

    /// One pass of the Python's `loop`: a collect, then the teams moved on by what their sessions did since ("every
    /// few seconds, and only after a look at the sessions that went well: without one, every session would seem
    /// gone"), and two seconds of rest.
    pub fn step(&self) -> f64 {
        use api::Sessions;
        use sturnus_base::tx;
        let mut parts = sturnus_base::pace::Parts::of("step");
        let seen = match self.collect() {
            Ok(()) => true,
            Err(e) => {
                let e = crate::util::repr_of(&e);
                self.note(
                    tx(
                        &format!("收集出错：{e}"),
                        &format!("Collecting failed: {e}"),
                    ),
                    false,
                );
                false
            }
        };
        parts.done("collect");
        let due = {
            let mut at = self.teams_at.lock().unwrap();
            let due = seen && now() - *at > 6.0;
            if due {
                *at = now();
            }
            due
        };
        if due
            && let Some(matters) = self.matters.get()
            && let Err(e) = matters.teams_tick()
        {
            let e = crate::util::repr_of(&e);
            self.note(
                tx(
                    &format!("队伍推进出错：{e}"),
                    &format!("Moving the teams on failed: {e}"),
                ),
                false,
            );
        }
        if due {
            parts.done("teams");
        }
        if seen {
            self.record_tick(RECORD_EVERY);
        }
        // (sessions whose usage limit has reset go on: on what this collect saw, every few seconds)
        if seen && let Err(e) = self.go_on_pass() {
            let e = crate::util::repr_of(&e);
            self.note(
                tx(
                    &format!("额度重置后让会话接着做时出错：{e}"),
                    &format!("Having sessions go on after a usage limit failed: {e}"),
                ),
                false,
            );
        }
        parts.done("go on");
        2.0
    }
}

/// Seconds between two times the loop has the record go through what was said since (new after 0.52: brief 59).
const RECORD_EVERY: f64 = 15.0;

impl Hub {
    /// The record goes through what was said since, when that was last asked more than EVERY seconds ago: the
    /// sessions' list says which project each session's work is on from it, and with the desk not open nothing else
    /// goes through it. Off the loop, which does not wait for a long session; one going-through at a time, which the
    /// record's own lock sees to; a session just gone through rests, as for the desk. One that failed is said on the
    /// page by the next call, once for as long as it fails the same way.
    pub fn record_tick(&self, every: f64) {
        use api::Sessions;
        use sturnus_base::tx;
        let e = self.record_err.lock().unwrap().clone();
        {
            let mut said = self.record_said.lock().unwrap();
            if *said != e {
                if !e.is_empty() {
                    self.note(
                        tx(
                            &format!("整理会话记录时出错：{e}"),
                            &format!("Going through the record failed: {e}"),
                        ),
                        false,
                    );
                }
                *said = e;
            }
        }
        {
            let mut at = self.record_at.lock().unwrap();
            if now() - *at <= every {
                return;
            }
            *at = now();
        }
        let Some(matters) = self.matters.get() else {
            return;
        };
        let (record, err, cfg) = (matters.record(), self.record_err.clone(), self.cfg.clone());
        let spawned = std::thread::Builder::new()
            .name("record".into())
            .spawn(move || {
                let _at = sturnus_base::pace::on("record");
                let gone = record.index(false, None, false, false);
                // (and what the projects' sessions are told is in line with which of them are one now)
                let e = match gone.and_then(|_| crate::prefs::in_line(&cfg, &record)) {
                    Ok(()) => String::new(),
                    Err(e) => crate::util::repr_of(&e),
                };
                *err.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = e;
            });
        if let Err(e) = spawned {
            *self.record_err.lock().unwrap() = e.to_string();
        }
    }
}

impl api::Sessions for Hub {
    fn collect(&self) -> anyhow::Result<()> {
        Hub::collect(self)
    }

    fn find(&self, sid: &str) -> Option<Obj> {
        let state = self.state();
        at(&state, "sessions")
            .as_array()?
            .iter()
            .filter_map(Value::as_object)
            .find(|s| at(s, "id").as_str() == Some(sid))
            .cloned()
    }

    fn find_name(&self, name: &str) -> Option<Obj> {
        if name.is_empty() {
            return None;
        }
        let state = self.state();
        at(&state, "sessions")
            .as_array()?
            .iter()
            .filter_map(Value::as_object)
            .find(|x| at(x, "name").as_str() == Some(name) && !has(x, "unknown"))
            .cloned()
    }

    fn note(&self, text: &str, ok: bool) {
        let mut events = self.events.lock().unwrap();
        events.push_front(json!({"at": now(), "text": text, "ok": ok}));
        events.truncate(50);
    }

    /// (the parts' words: B's `deck_said`, when given, says what Sturnus composed of them, `deck_said::Offer`. The
    /// page's own action `say` never takes it from what the page sends)
    fn say(&self, b: &Obj) -> anyhow::Result<api::Done> {
        let given = b.get(SAID_KEY).and_then(crate::deck_said::Offer::of_json);
        self.act_say_as(b, given)
    }

    fn everyone(&self) -> Arc<Vec<Obj>> {
        self.shown.lock().unwrap().everyone.clone()
    }

    fn all(&self) -> Arc<Vec<Obj>> {
        self.all.read().unwrap().clone()
    }

    fn everyone_update(&self, sid: &str, fields: Obj) {
        // (in the Python `everyone`, `all` and the state's rows are the same dicts: what is laid over one shows in
        // each)
        let lay = |rows: &mut Vec<Obj>| {
            for s in rows
                .iter_mut()
                .filter(|s| at(s, "id").as_str() == Some(sid))
            {
                s.extend(fields.clone());
            }
        };
        let mut shown = self.shown.lock().unwrap();
        let mut everyone = (*shown.everyone).clone();
        lay(&mut everyone);
        let mut state = (*shown.state).clone();
        if let Some(Value::Array(rows)) = state.get_mut("sessions") {
            for s in rows.iter_mut().filter_map(Value::as_object_mut) {
                if at(s, "id").as_str() == Some(sid) {
                    s.extend(fields.clone());
                }
            }
        }
        shown.everyone = Arc::new(everyone);
        shown.replace(state);
        *self.all.write().unwrap() = shown.everyone.clone();
    }

    fn state(&self) -> Arc<Obj> {
        self.shown.lock().unwrap().state.clone()
    }

    fn state_put(&self, keys: Obj) {
        let mut shown = self.shown.lock().unwrap();
        let mut state = (*shown.state).clone();
        state.extend(keys);
        shown.replace(state);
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

    fn launched_put(&self, marker: &str, l: Obj) {
        // (where it cannot be kept, a deck begun again has no card for it)
        let _ = launched::put(&self.book, marker, &l);
        self.launched
            .lock()
            .unwrap()
            .insert(marker.into(), Value::Object(l));
    }

    fn launched_kept(&self, kid: &str) -> bool {
        self.launched
            .lock()
            .unwrap()
            .values()
            .filter_map(Value::as_object)
            .any(|l| at(l, "kept").as_str() == Some(kid))
    }

    fn launched_of(&self, kid: &str) -> Vec<(String, Obj)> {
        let launched = self.launched.lock().unwrap();
        let its = launched
            .iter()
            .filter(|(_, l)| py::get(l, "kept").as_str() == Some(kid));
        its.filter_map(|(m, l)| Some((m.clone(), l.as_object()?.clone())))
            .collect()
    }

    fn launched_over(&self, marker: &str) {
        self.launched.lock().unwrap().shift_remove(marker);
        // (one still kept is let go of at the first look of a deck begun again)
        let _ = launched::gone(&self.book, marker);
        self.pending.lock().unwrap().shift_remove(marker);
        self.linking.lock().unwrap().shift_remove(marker);
        // (off the page now, not at the next look)
        let mut shown = self.shown.lock().unwrap();
        self.cards_off(&mut shown);
        *self.all.write().unwrap() = shown.everyone.clone();
    }

    fn window_ended(&self, id: &str) {
        let mut ended = self.windows_ended.lock().unwrap();
        ended.insert(id.into(), now());
    }

    fn pending_put(&self, marker: &str, name: &str) {
        self.pending
            .lock()
            .unwrap()
            .insert(marker.into(), name.into());
    }

    fn linking_put(&self, marker: &str, l: Obj) {
        self.linking
            .lock()
            .unwrap()
            .insert(marker.into(), Value::Object(l));
    }

    fn projects(&self) -> Arc<dyn api::Projects> {
        self.projects.clone()
    }

    fn talk_all(&self) -> Vec<Obj> {
        self.talk.lock().unwrap().all()
    }
}
