//! The person's own tasks (`docs/design/briefs/73-person-tasks.md`): what they mean to get done today, this week and
//! later, of a project or not; what of it an agent can do is given to one from there, and stays theirs.
//!
//! **Whose it is.** The person's, whoever does the work: a session says that there is something to look at, and the
//! person ticks it off. A session puts a task down or ticks one only when the person asks it to, and the row says so; it
//! changes nothing the person wrote, and deletes nothing (`asked`).
//!
//! **When** is a day, a week or nothing (`when`), and the lists follow from it: nothing is moved by the program.
//!
//! **What is not said to others.** The words of a task leave this machine only where the person sends them: to the
//! session it is given to. `usage` counts the names of the actions, never a word.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): its table (`td_tasks`, `store`), its
//! route (`GET /api/todo`), its action (`POST /api/todo`) and its loop for the sessions' questions (`routes`, `asked`),
//! its page (`web/todo.js`, `web/todo.css`: the list at `#/tasks`), and its command (`amail todo …`, `cli`). The tasks
//! agents note of their own work (`amail task`) are another thing, and stay where they are.

pub mod asked;
pub mod cli;
pub mod routes;
pub mod store;
pub mod when;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sturnus_base::{py, tx};
use sturnus_deck::know::index::plain_text;
use sturnus_store::Book;

pub use routes::{Parts, builtin, plugin};
use store::Task;
use when::{At, Day, Every, When};

/// The name the plugin is loaded under, its id among the built-in plugins, and its action.
pub const TODO: &str = "todo";

/// Tasks open at once; characters of a title, a note, a list's name, and of what a session says there is to look at.
pub const OPEN_MOST: i64 = 2000;
pub const TITLE_MOST: usize = 300;
pub const NOTE_MOST: usize = 8000;
pub const LIST_MOST: usize = 40;
pub const READY_MOST: usize = 500;
/// How long what was done is kept (days), and how much of it at most; how long what was deleted can be brought back.
pub const DONE_DAYS: f64 = 400.0;
pub const DONE_MOST: usize = 5000;
pub const GONE_DAYS: f64 = 30.0;
/// Of what was done, what the page is given: of the last days, and at most so many.
pub const SHOWN_DAYS: i64 = 14;
pub const SHOWN_MOST: usize = 200;
/// Tasks all sessions together put down in a day, and questions they ask in a minute.
pub const BY_SESSIONS_A_DAY: i64 = 60;
pub const ASKS_A_MINUTE: usize = 120;

/// The deck's clock (a test gives its own).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// A project of the deck's, as a task names it: its matter, its name, and its folder ('' when it has none).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// A task the agents noted (`amail task`), as one of the person's is made of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Noted {
    pub title: String,
    pub note: String,
    pub matter: String,
}

/// What the list needs of the deck beside the record: the deck's own (`routes::Real`), or a test's stand-in.
pub trait Around: Send + Sync {
    /// Every project that is not put away nor made one with another, in the desk's order.
    fn places(&self) -> Vec<Place>;
    /// The project an id names (one made one with another: that one); None for none.
    fn place(&self, id: &str) -> Option<Place>;
    /// The project the folder FOLDER is in.
    fn place_of_folder(&self, folder: &str) -> Option<Place>;
    /// The session that lasts whose name among the sessions is NAME, while it runs.
    fn kept_of(&self, name: &str) -> Option<String>;
    /// Words for the session KEPT, as the person's (SELF: Sturnus composed them): refused with why when they cannot go.
    fn say(&self, kept: &str, text: &str, by_deck: bool) -> Result<(), String>;
    /// The task the agents noted under ID.
    fn noted(&self, id: &str) -> Option<Noted>;
}

/// Whether what is SET of a task is no more than its words: that one is done changes nothing about them.
pub(crate) fn only_words(set: &Map<String, Value>) -> bool {
    let words = ["do", "id", "from", "n", "title", "note"];
    set.keys().all(|k| words.contains(&k.as_str()))
}

/// Why something was not done, in both languages.
#[derive(Clone, Debug, PartialEq)]
pub struct No {
    pub zh: String,
    pub en: String,
}

impl No {
    pub fn said(&self) -> String {
        tx(&self.zh, &self.en).to_string()
    }
}

pub fn no(zh: impl Into<String>, en: impl Into<String>) -> No {
    No {
        zh: zh.into(),
        en: en.into(),
    }
}

impl From<anyhow::Error> for No {
    fn from(e: anyhow::Error) -> No {
        no(
            format!("记录现在读写不了，这次没有保存：{e}"),
            format!("The record cannot be read or written just now; this was not saved: {e}"),
        )
    }
}

fn none_such() -> No {
    no(
        "没有这个任务，可能已经删了",
        "There is no such task: it may have been deleted",
    )
}

/// The person's day at the moment T: it begins at four by the clock on the wall, as on the desk.
pub fn today_of(t: f64) -> Day {
    let l = py::localtime(t);
    let d = sturnus_mail::zone::days_from_civil(l.year.into(), l.mon.into(), l.mday.into());
    d - i64::from(l.hour < 4)
}

/// When the day D begins (four in the morning by the clock on the wall).
pub fn begins(d: Day) -> f64 {
    let (y, m, day) = sturnus_mail::zone::civil_from_days(d);
    py::mktime(y as i32, m as i32, day as i32, 4, 0, 0).unwrap_or(d as f64 * 86400.0)
}

pub fn is_id(s: &str) -> bool {
    s.len() == 12
        && s.starts_with("d-")
        && s[2..]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A task's name as it is kept: of one line (sent twice, it is the same name).
fn one_line(s: &str) -> String {
    let one: Vec<&str> = s.split_whitespace().collect();
    sturnus_store::line(&plain_text(&one.join(" "), NOTE_MOST), TITLE_MOST)
}

/// A title of one line and the note under it, from what was written: past the first line, or past what a title holds,
/// it is the note's, and nothing of it is lost.
pub fn title_and_note(title: &str, note: &str) -> (String, String) {
    let whole = plain_text(title, NOTE_MOST);
    let first = sturnus_store::line(whole.lines().next().unwrap_or(""), NOTE_MOST);
    let rest = whole.split_once('\n').map_or("", |x| x.1).trim();
    let long = first.chars().count() > TITLE_MOST;
    let title = if long {
        format!("{}…", sturnus_store::line(&first, 120))
    } else {
        first.clone()
    };
    let parts = [if long { first.as_str() } else { "" }, rest, note.trim()];
    let note: Vec<&str> = parts.into_iter().filter(|x| !x.is_empty()).collect();
    (title, plain_text(&note.join("\n\n"), NOTE_MOST))
}

/// What was shown of a task where something was asked of it, as far as that is said. An act is for what the person had in
/// front of them: of a task that is another one by then (its next time, someone else's, in other words) it is refused, and
/// they look again. What is not said is not looked at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen<'a> {
    /// The day of the time it was shown for; '' for one that was not shown as coming back.
    pub day: Option<&'a str>,
    /// The session it was given to.
    pub had: Option<&'a str>,
    pub matter: Option<&'a str>,
    pub title: Option<&'a str>,
    pub note: Option<&'a str>,
    /// When it was ticked off.
    pub done: Option<f64>,
}

impl<'a> Seen<'a> {
    pub fn of(b: &'a Map<String, Value>) -> Seen<'a> {
        Seen {
            day: text(b, "day"),
            had: text(b, "had"),
            matter: text(b, "matter"),
            title: text(b, "title"),
            note: text(b, "note"),
            done: b.get("done").and_then(Value::as_f64),
        }
    }

    /// Shown for the time DAY, and nothing else said.
    pub fn on(day: &'a str) -> Seen<'a> {
        Seen {
            day: Some(day),
            ..Seen::default()
        }
    }

    /// The time it was shown for is the one it stands on: ticked for a day it is once, also when that is sent twice, or
    /// from two windows. (One that was made to come back since, or no more, is not the one that was shown either.)
    fn same_time(&self, t: &Task) -> Result<(), No> {
        let is = match t.every {
            Every::Once => String::new(),
            _ => t.when.text(),
        };
        match self.day {
            Some(d) if d != is && (d.is_empty() || is.is_empty()) => Err(no(
                "它的日子刚在别的地方改过：看一眼再来",
                "Its day was changed elsewhere just now: look at it again",
            )),
            Some(d) if d != is => Err(no(
                "这一次已经过去了：它在下一次的日子里",
                "That time is over: it stands on its next day",
            )),
            _ => Ok(()),
        }
    }
}

/// What a page asked of a task last (`routes`): the page's own mark, the task, the number it gave the act, and what it was
/// answered when the act was done.
pub(crate) struct Act {
    from: String,
    id: String,
    n: u64,
    did: Option<Value>,
}

/// So many of them are kept.
const ACTS_KEPT: usize = 500;

/// So many marks of ticks that were taken back are kept.
const OFF_KEPT: usize = 2000;

/// A tick of a session's: whose, of which task, the day that stood for, and when.
struct By {
    who: String,
    id: String,
    day: String,
    at: f64,
}

/// The list's own state: when sessions asked lately, when it was last tidied, how often it was changed since it was loaded,
/// what the pages asked last, which of their ticks were taken back, and what sessions ticked off lately.
#[derive(Default)]
pub(crate) struct Live {
    pub(crate) asks: VecDeque<f64>,
    trimmed: f64,
    changes: u64,
    acts: VecDeque<Act>,
    off: VecDeque<String>,
    by: VecDeque<By>,
}

impl Live {
    /// The ticks MARKS stand for are over: taken back, or another one stands for them.
    fn take_off(&mut self, marks: &[&str]) {
        for m in marks.iter().filter(|m| !m.is_empty()) {
            if self.off.len() >= OFF_KEPT {
                self.off.pop_front();
            }
            self.off.push_back(m.to_string());
        }
    }

    fn is_off(&self, mark: &str) -> bool {
        self.off.iter().any(|m| m == mark)
    }

    /// The days of the task ID the session WHO has ticked off since the moment SINCE (what is older is let go of).
    pub(crate) fn ticked_by(&mut self, who: &str, id: &str, since: f64) -> Vec<String> {
        self.by.retain(|b| b.at > since);
        let of = self.by.iter().filter(|b| b.who == who && b.id == id);
        of.map(|b| b.day.clone()).collect()
    }

    pub(crate) fn keep_ticked(&mut self, who: &str, id: &str, day: &str, at: f64) {
        self.by.push_back(By {
            who: who.to_string(),
            id: id.to_string(),
            day: day.to_string(),
            at,
        });
    }

    /// What the page FROM asked last of the task ID: the number it gave that, and what it was answered.
    pub(crate) fn asked_last(&self, from: &str, id: &str) -> Option<(u64, Option<Value>)> {
        let of = self.acts.iter().find(|a| a.from == from && a.id == id);
        of.map(|a| (a.n, a.did.clone()))
    }

    pub(crate) fn keep_asked(&mut self, from: &str, id: &str, n: u64, did: Option<Value>) {
        self.acts.retain(|a| a.from != from || a.id != id);
        if self.acts.len() >= ACTS_KEPT {
            self.acts.pop_front();
        }
        self.acts.push_back(Act {
            from: from.to_string(),
            id: id.to_string(),
            n,
            did,
        });
    }
}

/// The tasks something is being asked of just now: what the pages ask of one task is done one after another. (Words for a
/// session take their time to get there, and the page may have asked again by then.)
#[derive(Default)]
struct Turns {
    now: Mutex<Vec<String>>,
    over: Condvar,
}

pub(crate) struct Turn {
    of: Arc<Turns>,
    id: String,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut now = self.of.now.lock().unwrap_or_else(|e| e.into_inner());
        now.retain(|x| *x != self.id);
        self.of.over.notify_all();
    }
}

#[derive(Clone)]
pub struct Todo {
    pub(crate) book: Arc<Book>,
    clock: Clock,
    pub(crate) around: Arc<dyn Around>,
    live: Arc<Mutex<Live>>,
    turns: Arc<Turns>,
    /// Told apart from another loading of the plugin, whose changes are counted from nothing too.
    born: String,
}

fn text<'a>(f: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    f.get(k).and_then(Value::as_str)
}

impl Todo {
    pub fn new(book: Arc<Book>, clock: Clock, around: Arc<dyn Around>) -> anyhow::Result<Todo> {
        store::make_tables(&book)?;
        Ok(Todo {
            book,
            clock,
            around,
            live: Arc::default(),
            turns: Arc::default(),
            born: sturnus_mail::uuid4()[..8].to_string(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    pub fn today(&self) -> Day {
        today_of(self.now())
    }

    pub(crate) fn with<T>(&self, f: impl FnOnce(&mut Live) -> T) -> T {
        f(&mut self.live.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Waits until nothing else is being asked of the task ID; what is given is held as long as this one is.
    pub(crate) fn turn(&self, id: &str) -> Turn {
        let lock = self.turns.now.lock();
        let mut now = lock.unwrap_or_else(|e| e.into_inner());
        while now.iter().any(|x| x == id) {
            now = self.turns.over.wait(now).unwrap_or_else(|e| e.into_inner());
        }
        now.push(id.to_string());
        Turn {
            of: self.turns.clone(),
            id: id.to_string(),
        }
    }

    fn touch(&self) {
        self.with(|l| l.changes += 1);
    }

    /// What the list is known by as it stands: another word once anything of it changed, or a new day began. A page asks
    /// often, and is given the list only when this is not what it has. The number in the middle goes up with every change
    /// since the deck started (`born`): by it a page tells which of two lists is the newer one, whichever came first.
    pub fn rev(&self) -> String {
        let n = self.with(|l| l.changes);
        format!("{}.{n}.{}", self.born, self.today())
    }

    // ---------- what the person does ----------

    /// What is read and written in one go: refused, nothing of it is written.
    fn at_once<T>(&self, f: impl FnOnce(&Connection) -> Result<T, No>) -> Result<T, No> {
        let mut said = None;
        let got = self.book.tx(|c| {
            f(c).map_err(|n| {
                said = Some(n);
                anyhow::anyhow!("refused")
            })
        });
        let v = got.map_err(|e| said.unwrap_or_else(|| e.into()))?;
        self.touch();
        Ok(v)
    }

    /// A change of the task ID, given as it stands; the task as it is then.
    fn change(
        &self,
        id: &str,
        f: impl FnOnce(&Connection, &mut Task) -> Result<(), No>,
    ) -> Result<Task, No> {
        self.at_once(|c| {
            let mut t = store::get(c, id)?.ok_or_else(none_such)?;
            f(c, &mut t)?;
            t.at = self.now();
            store::put(c, &t)?;
            Ok(t)
        })
    }

    /// Only one that is open is changed: what was done and what was deleted stand as they were.
    fn open_only(t: &Task) -> Result<(), No> {
        if t.gone > 0.0 {
            Err(none_such())
        } else if t.done > 0.0 {
            Err(no(
                "这件已经做完了：先取消勾选，再改",
                "This one is done: take the tick back first, then change it",
            ))
        } else {
            Ok(())
        }
    }

    /// When and how often, of what F says of it, for the task T.
    fn time_of(&self, t: &mut Task, f: &Map<String, Value>) -> Result<(), No> {
        let bad = || no("这个日期看不懂", "That is no day");
        let had = t.when;
        if let Some(to) = text(f, "to") {
            // (今天, 这周, 以后 by one press: of one that comes back the day is its rule's)
            if t.every != Every::Once && !f.contains_key("every") {
                return Err(no(
                    "会重复的任务按它自己的日子来：可以跳过这一次，或者改它的日期",
                    "One that comes back goes by its own days: skip it this once, or change its day",
                ));
            }
            t.when = when::moved(to, self.today()).ok_or_else(bad)?;
        } else if f.contains_key("day") || f.contains_key("span") {
            let (d, s) = (text(f, "day").unwrap_or(""), text(f, "span"));
            let span = s.unwrap_or(if d.is_empty() { "" } else { "day" });
            t.when = When::of(d, span).ok_or_else(bad)?;
        }
        if let Some(e) = text(f, "every") {
            let on = f.get("on").and_then(Value::as_i64).unwrap_or(0);
            let on = if on > 0 { on } else { 1 };
            t.every = Every::of(e, on).ok_or_else(bad)?;
            // (a rule with no day begins today, or on its first day after)
            if t.every != Every::Once && t.when == When::None {
                t.when = When::Day(match t.every {
                    Every::Month(_) if !f.contains_key("on") => self.today(),
                    e => e.first(self.today()),
                });
            }
        } else if t.every != Every::Once && t.when == When::None {
            // (no day any more: it does not come back either)
            t.every = Every::Once;
        }
        // (a month's rule goes by the day it is set for, unless it says which; by today when it was for this week)
        if let (Every::Month(_), Some(d)) = (t.every, t.when.day())
            && !f.contains_key("on")
            && (t.when != had || f.contains_key("every"))
        {
            let d = match t.when {
                When::Week(d) => d.max(self.today()),
                _ => d,
            };
            t.every = Every::Month(sturnus_mail::zone::civil_from_days(d).2);
        }
        if matches!(t.every, Every::Day | Every::Weekday | Every::Month(_))
            && let When::Week(d) = t.when
        {
            t.when = When::Day(t.every.first(d.max(self.today())));
        }
        Ok(())
    }

    /// The project or the list, of what F says of it.
    fn place_of(&self, t: &mut Task, f: &Map<String, Value>) -> Result<(), No> {
        if let Some(m) = text(f, "matter") {
            t.matter = if m.is_empty() {
                String::new()
            } else {
                let p = self.around.place(m);
                p.ok_or_else(|| no("没有这个项目了", "There is no such project"))?
                    .id
            };
            if !t.matter.is_empty() {
                t.list = String::new();
            }
        }
        if let Some(l) = text(f, "list") {
            t.list = sturnus_store::line(&plain_text(l, 200), LIST_MOST);
            if !t.list.is_empty() {
                t.matter = String::new();
            }
        }
        Ok(())
    }

    /// A task put down: F holds `title` (what is past its first line is the note's), `note`, `to` or `day` and `span`,
    /// `every` and `on`, `matter` or `list`, and `src`. BY: '' the person, else a session's name. With an `id` of the
    /// page's making it is put down once, however often it is sent: the page sends it again when no answer came.
    pub fn add(&self, f: &Map<String, Value>, by: &str) -> Result<Task, No> {
        let now = self.now();
        let own = text(f, "id").filter(|i| by.is_empty() && is_id(i));
        // (sent again: it is there, whatever has become of its project meanwhile)
        if let Some(id) = own
            && let Some(there) = self.book.read(|c| store::get(c, id))?
        {
            return Ok(there);
        }
        let mut t = Task {
            id: new_id(),
            by: by.to_string(),
            pos: now,
            made: now,
            at: now,
            ..Task::default()
        };
        let mut written = text(f, "title").unwrap_or("").to_string();
        let mut note = text(f, "note").unwrap_or("").to_string();
        if let Some(src) = text(f, "src").filter(|s| s.len() <= 80) {
            // (out of a task the agents noted: its words, unless others are given)
            if src.starts_with("t-") {
                let n = self
                    .around
                    .noted(src)
                    .ok_or_else(|| no("没有这条记录了", "There is no such note"))?;
                if written.trim().is_empty() {
                    written = n.title;
                }
                if note.trim().is_empty() {
                    note = n.note;
                }
                t.matter = n.matter;
            }
            t.src = src.to_string();
        }
        (t.title, t.note) = title_and_note(&written, &note);
        if t.title.is_empty() {
            return Err(no("先写要做什么", "Write what is to be done first"));
        }
        self.place_of(&mut t, f)?;
        self.time_of(&mut t, f)?;
        if let Some(id) = own {
            t.id = id.to_string();
        }
        let mut said = None;
        self.book.tx(|c| {
            // (sent again, or pressed twice: what the agents noted stands on the list once, while it is open)
            let there = match store::get(c, &t.id)? {
                None if t.src.starts_with("t-") => store::open_of(c, &t.src)?,
                there => there,
            };
            if let Some(there) = there {
                t = there;
                return Ok(());
            }
            if store::count_open(c)? >= OPEN_MOST {
                said = Some(no(
                    format!("没做完的已经有 {OPEN_MOST} 件，放不下了：先清掉一些"),
                    format!("There are {OPEN_MOST} open tasks already: clear some first"),
                ));
                return Ok(());
            }
            if !by.is_empty() && store::count_by_sessions(c, now - 86400.0)? >= BY_SESSIONS_A_DAY {
                said = Some(no(
                    format!("会话一天最多记 {BY_SESSIONS_A_DAY} 件"),
                    format!("sessions put down {BY_SESSIONS_A_DAY} tasks a day at most"),
                ));
                return Ok(());
            }
            store::put(c, &t)
        })?;
        if let Some(n) = said {
            return Err(n);
        }
        self.touch();
        Ok(t)
    }

    /// What F names of the task ID, changed; the rest stays. Its words also of one that was ticked off or deleted
    /// meanwhile, in another window or by a session: what the person wrote before they knew is kept with it.
    pub fn set(&self, id: &str, f: &Map<String, Value>) -> Result<Task, No> {
        self.change(id, |_, t| {
            if !only_words(f) {
                Self::open_only(t)?;
            }
            if let Some(x) = text(f, "title") {
                let title = one_line(x);
                if title.is_empty() {
                    return Err(no("任务名不能空着", "A task needs its words"));
                }
                t.title = title;
            }
            if let Some(x) = text(f, "note") {
                t.note = plain_text(x, NOTE_MOST);
            }
            let had = t.when;
            self.place_of(t, f)?;
            self.time_of(t, f)?;
            // (put on another list, it stands at that one's end)
            if when::at(had, t.every, self.today()).0 != when::at(t.when, t.every, self.today()).0 {
                t.pos = self.now();
            }
            Ok(())
        })
    }

    /// Ticked by WHO ('' the person): done. Of one that comes back, what was done is kept as a row of its own (that one
    /// is given), and the task goes on to its next day.
    pub fn done(&self, id: &str, who: &str) -> Result<Task, No> {
        self.done_for(id, &Seen::default(), who)
    }

    pub fn done_for(&self, id: &str, seen: &Seen, who: &str) -> Result<Task, No> {
        self.at_once(|c| self.tick_off(c, id, seen, who, ""))
    }

    /// The same by the person on a page, which knows this tick by MARK; INSTEAD: the marks of those of its ticks that this
    /// one stands for (it took them back, or never heard of them). What becomes of a mark is final, whichever of the
    /// requests that name it is here first: it is done once, and never again once it was taken back. None: this one was.
    pub fn tick(
        &self,
        id: &str,
        seen: &Seen,
        mark: &str,
        instead: &[&str],
    ) -> Result<Option<Task>, No> {
        self.at_once(|c| {
            if let Some(t) = store::ticked(c, id, &[mark])? {
                return Ok(Some(t));
            }
            if self.with(|l| l.is_off(mark)) {
                return Ok(None);
            }
            let was = store::ticked(c, id, instead)?;
            self.with(|l| l.take_off(instead));
            if let Some(mut t) = was {
                t.tick = mark.to_string();
                store::put(c, &t)?;
                return Ok(Some(t));
            }
            self.tick_off(c, id, seen, "", mark).map(Some)
        })
    }

    fn tick_off(
        &self,
        c: &Connection,
        id: &str,
        seen: &Seen,
        who: &str,
        mark: &str,
    ) -> Result<Task, No> {
        let now = self.now();
        let mut t = store::get(c, id)?.ok_or_else(none_such)?;
        Self::open_only(&t)?;
        seen.same_time(&t)?;
        t.at = now;
        let mut did = Task {
            done: now,
            done_by: who.to_string(),
            tick: mark.to_string(),
            ..t.clone()
        };
        if t.every != Every::Once {
            (did.id, did.of, did.every) = (new_id(), t.id.clone(), Every::Once);
            t.when = t.every.next(t.when, self.today());
            // (whoever had it had it this once)
            (t.kept, t.given, t.ready, t.ready_at) = Default::default();
            store::put(c, &t)?;
        }
        store::put(c, &did)?;
        Ok(did)
    }

    /// The tick taken back. Of one that comes back: the day it was done for is its day again, if it has gone on to the
    /// next one only, and comes back still. (Deleted since, it comes back no more: what was ticked of it is there again by
    /// itself.)
    pub fn undone(&self, id: &str, seen: &Seen) -> Result<Task, No> {
        self.at_once(|c| {
            let t = store::get(c, id)?.filter(|t| t.gone == 0.0);
            let t = t.ok_or_else(none_such)?;
            if t.done == 0.0 {
                return Ok(t);
            }
            // (a time may have come back a bit off from the page)
            if seen.done.is_some_and(|d| (d - t.done).abs() > 1e-3) {
                return Err(no(
                    "它后来又勾过一次：看一眼再取消",
                    "It was ticked off again since: look at it before you take the tick back",
                ));
            }
            Ok(self.take_back(c, t)?)
        })
    }

    /// The same of a page's ticks of the task ID that it knows by MARKS: the one of them that is there is taken back, and
    /// none of them is done any more, however late it comes. None: there was none.
    pub fn untick(&self, id: &str, marks: &[&str]) -> Result<Option<Task>, No> {
        self.at_once(|c| {
            let was = store::ticked(c, id, marks)?;
            self.with(|l| l.take_off(marks));
            Ok(was.map(|t| self.take_back(c, t)).transpose()?)
        })
    }

    /// The tick of T, which is done, taken back: the task as it stands then.
    fn take_back(&self, c: &Connection, mut t: Task) -> anyhow::Result<Task> {
        let now = self.now();
        self.with(|l| l.take_off(&[&t.tick]));
        let own = store::get(c, &t.of)?.filter(|o| o.gone == 0.0);
        let Some(mut own) = own else {
            (t.of, t.done, t.done_by, t.tick) = Default::default();
            t.at = now;
            store::put(c, &t)?;
            return Ok(t);
        };
        c.execute("DELETE FROM td_tasks WHERE id = ?", [&t.id])?;
        if own.every != Every::Once && own.when == own.every.next(t.when, today_of(t.done)) {
            own.when = t.when;
            // (given on since, for that next day: whoever has it now has it)
            if own.kept.is_empty() {
                (own.kept, own.given, own.ready, own.ready_at) =
                    (t.kept, t.given, t.ready, t.ready_at);
            }
            own.at = now;
            store::put(c, &own)?;
        }
        Ok(own)
    }

    /// One that comes back passed over this once.
    pub fn skip(&self, id: &str, seen: &Seen) -> Result<Task, No> {
        let today = self.today();
        self.change(id, |_, t| {
            Self::open_only(t)?;
            if t.every == Every::Once {
                return Err(no(
                    "它不会重复，没有下一次",
                    "It does not come back: there is no next time",
                ));
            }
            seen.same_time(t)?;
            t.when = t.every.next(t.when, today);
            (t.kept, t.given, t.ready, t.ready_at) = Default::default();
            Ok(())
        })
    }

    /// Those of IDS that are open and do not come back put under 以后, together. What each had before, to be put back
    /// (`back`).
    pub fn later(&self, ids: &[String]) -> Result<Vec<Value>, No> {
        let mut was = Vec::new();
        self.book.tx(|c| {
            for id in ids {
                let Some(mut t) = store::get(c, id)? else {
                    continue;
                };
                if Self::open_only(&t).is_err() || t.every != Every::Once || t.when == When::None {
                    continue;
                }
                was.push(json!({"id": t.id, "day": t.when.text(), "span": t.when.span()}));
                (t.when, t.at) = (When::None, self.now());
                store::put(c, &t)?;
            }
            Ok(())
        })?;
        self.touch();
        Ok(was)
    }

    /// What `later` moved put back: each that still has no day.
    pub fn back(&self, was: &[Value]) -> Result<usize, No> {
        let mut n = 0;
        self.book.tx(|c| {
            for w in was {
                let of = |k: &str| w.get(k).and_then(Value::as_str).unwrap_or("");
                let (Some(when), Some(mut t)) =
                    (When::of(of("day"), of("span")), store::get(c, of("id"))?)
                else {
                    continue;
                };
                if Self::open_only(&t).is_err() || t.when != When::None {
                    continue;
                }
                (t.when, t.at) = (when, self.now());
                store::put(c, &t)?;
                n += 1;
            }
            Ok(())
        })?;
        self.touch();
        Ok(n)
    }

    /// Deleted: one that is open. (Ticked off in another window meanwhile, it stays among what was done.)
    pub fn delete(&self, id: &str, seen: &Seen) -> Result<Task, No> {
        self.change(id, |_, t| {
            if t.gone == 0.0 {
                Self::open_only(t)?;
                seen.same_time(t)?;
                t.gone = self.now();
            }
            Ok(())
        })
    }

    pub fn restore(&self, id: &str) -> Result<Task, No> {
        self.change(id, |_, t| {
            t.gone = 0.0;
            Ok(())
        })
    }

    // ---------- an agent's part ----------

    /// What a session is told of the task T: the person's words, and how it says that there is something to look at.
    pub fn brief(t: &Task) -> String {
        let end = tx(
            &format!(
                "（这是我任务清单里的一件。有东西可以给我看了，就运行：amail todo ready {} \"一句话说明看什么\"）",
                t.id
            ),
            &format!(
                "(This is on my list of tasks. When there is something for me to look at, run: amail todo ready {} \"what to look at, in a line\")",
                t.id
            ),
        )
        .to_string();
        let parts = [t.title.as_str(), t.note.as_str(), end.as_str()];
        let parts: Vec<&str> = parts.into_iter().filter(|x| !x.is_empty()).collect();
        parts.join("\n\n")
    }

    /// The task ID as a new session is to be given it: one that is open, what is said of it (`brief`), the project it is
    /// of, and the day it stands for when it comes back.
    pub fn brief_of(&self, id: &str) -> Result<Value, No> {
        let t = self.task(id)?;
        Self::open_only(&t)?;
        let day = match t.every {
            Every::Once => String::new(),
            _ => t.when.text(),
        };
        let matter = self.matter_of(&t);
        Ok(json!({"id": t.id, "brief": Self::brief(&t), "matter": matter, "day": day}))
    }

    pub fn task(&self, id: &str) -> Result<Task, No> {
        self.book
            .read(|c| store::get(c, id))?
            .filter(|t| t.gone == 0.0)
            .ok_or_else(none_such)
    }

    /// Whether KEPT may have T, which nobody has or that one has already.
    fn may_have(t: &Task, kept: &str) -> Result<(), No> {
        Self::open_only(t)?;
        if t.kept.is_empty() || t.kept == kept {
            Ok(())
        } else {
            Err(no(
                "这件已经交给另一条会话了：先收回来，再交出去",
                "This one was given to another session: take it back first, then give it away",
            ))
        }
    }

    /// The task ID given to the session KEPT; TELL: its words are sent there first (they did not get there: nothing has
    /// changed), and only those that were shown: a note written for others meanwhile is not sent by a press that did not
    /// see it. Given to the one that has it, nothing is told or changed.
    pub fn give(&self, id: &str, kept: &str, tell: bool, seen: &Seen) -> Result<Task, No> {
        let t = self.task(id)?;
        Self::open_only(&t)?;
        if kept.is_empty() || kept.len() > 80 {
            return Err(no("先选一条会话", "Pick a session first"));
        }
        seen.same_time(&t)?;
        Self::may_have(&t, kept)?;
        if t.kept == kept {
            return Ok(t);
        }
        if tell {
            let matter = |m: &str| self.around.place(m).map_or(m.to_string(), |p| p.id);
            let as_shown = seen.matter.is_none_or(|m| matter(m) == self.matter_of(&t))
                && seen.title.is_none_or(|x| one_line(x) == t.title)
                && seen.note.is_none_or(|x| plain_text(x, NOTE_MOST) == t.note);
            if !as_shown {
                return Err(no(
                    "这件刚在别的地方改过：看一眼再交",
                    "This one was changed elsewhere just now: look at it before you give it away",
                ));
            }
            // (words an agent put down are not the person's, whoever sends them on)
            self.around
                .say(kept, &Self::brief(&t), !t.by.is_empty())
                .map_err(|e| no(e.clone(), e))?;
        }
        self.change(id, |_, t| {
            Self::may_have(t, kept)?;
            seen.same_time(t)?;
            (t.kept, t.given) = (kept.to_string(), self.now());
            (t.ready, t.ready_at) = Default::default();
            Ok(())
        })
    }

    /// Taken back from the session it was given to. (That one is told nothing.)
    pub fn take(&self, id: &str, seen: &Seen) -> Result<Task, No> {
        self.change(id, |_, t| {
            Self::open_only(t)?;
            seen.same_time(t)?;
            if !t.kept.is_empty() && seen.had.is_some_and(|k| k != t.kept) {
                return Err(no(
                    "它已经换给另一条会话了：看一眼再收回",
                    "It was given to another session since: look at it before you take it back",
                ));
            }
            (t.kept, t.given, t.ready, t.ready_at) = Default::default();
            Ok(())
        })
    }

    /// The session KEPT says that there is something to look at of the task ID it was given.
    pub fn ready(&self, id: &str, kept: &str, words: &str) -> Result<Task, No> {
        self.change(id, |_, t| {
            Self::open_only(t)?;
            if t.kept.is_empty() || t.kept != kept {
                return Err(no(
                    "这件没有交给这条会话",
                    "this task was not given to this session",
                ));
            }
            t.ready = sturnus_store::line(&plain_text(words, 4 * READY_MOST), READY_MOST);
            t.ready_at = self.now();
            Ok(())
        })
    }

    // ---------- what the page is given ----------

    /// The open tasks with the list each is on today, in the order they are shown in.
    pub fn listed(&self) -> anyhow::Result<Vec<(Task, At, bool)>> {
        let today = self.today();
        let mut v: Vec<(Task, At, bool)> = self
            .book
            .read(store::open)?
            .into_iter()
            .map(|t| {
                let (at, left) = when::at(t.when, t.every, today);
                (t, at, left)
            })
            .collect();
        // (今天 by its places; the others by their day, then what has none: of 以后 the last put down first)
        v.sort_by(|(a, x, _), (b, y, _)| {
            let day = |t: &Task| match (t.when, t.when.day()) {
                (When::Day(_), Some(d)) => d,
                // (what is of a week stands after its days)
                (_, Some(d)) => d + 6,
                _ => Day::MAX,
            };
            let by_pos = || a.pos.total_cmp(&b.pos).then_with(|| a.id.cmp(&b.id));
            x.cmp(y).then_with(|| match x {
                At::Today => by_pos(),
                At::Later if a.when == When::None && b.when == When::None => by_pos().reverse(),
                _ => day(a).cmp(&day(b)).then_with(by_pos),
            })
        });
        Ok(v)
    }

    /// The project of each of TASKS, by the id the task has: the one it is now, when it was made one with another since.
    pub(crate) fn places_of<'a>(
        &self,
        tasks: impl Iterator<Item = &'a Task>,
    ) -> HashMap<String, Place> {
        let places = self.around.places();
        let mut of: HashMap<String, Place> =
            places.into_iter().map(|p| (p.id.clone(), p)).collect();
        for t in tasks {
            if !t.matter.is_empty() && !of.contains_key(&t.matter) {
                // (put away since, or made one with another; a project that is no more has no name)
                let p = self.around.place(&t.matter).unwrap_or_else(|| Place {
                    id: t.matter.clone(),
                    name: String::new(),
                    folder: String::new(),
                });
                of.insert(t.matter.clone(), p);
            }
        }
        of
    }

    /// The project T is of now, by its id.
    fn matter_of(&self, t: &Task) -> String {
        let p = Some(&t.matter).filter(|m| !m.is_empty());
        let p = p.and_then(|m| self.around.place(m));
        p.map_or(t.matter.clone(), |p| p.id)
    }

    fn row(&self, t: &Task, of: &HashMap<String, Place>) -> Value {
        let mut v = when::json_of(t.when, t.every);
        let (matter, place) = where_of(t, of);
        let more = json!({
            "id": t.id, "title": t.title, "note": t.note, "matter": matter, "list": t.list,
            "where": place, "by": t.by, "src": t.src, "kept": t.kept, "given": t.given,
            "ready": t.ready, "ready_at": t.ready_at, "made": t.made, "changed": t.at,
        });
        if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
            v.extend(more);
        }
        v
    }

    /// `GET /api/todo`. With the clock it goes by (`now`) and when its day is over (`until`): a page that hears nothing
    /// more knows by them what day it is.
    pub fn view(&self) -> anyhow::Result<Value> {
        let now = self.now();
        let today = today_of(now);
        self.tidy(now)?;
        // (read before the list is: a change that comes between is asked for again, not missed)
        let rev = self.rev();
        let open = self.listed()?;
        let since = begins(today - SHOWN_DAYS + 1);
        let (done, lists, counts) = self.book.read(|c| {
            let n = |d: Day| store::count_done(c, begins(d));
            let counts = (
                n(today)?,
                n(when::monday(today))?,
                store::count_done(c, since)?,
            );
            Ok((store::done(c, since, SHOWN_MOST)?, store::lists(c)?, counts))
        })?;
        let of = self.places_of(open.iter().map(|x| &x.0).chain(&done));
        let rows: Vec<Value> = open
            .iter()
            .map(|(t, at, left)| {
                let mut v = self.row(t, &of);
                v["at"] = json!(at.word());
                v["left"] = json!(left);
                v
            })
            .collect();
        let done: Vec<Value> = done
            .iter()
            .map(|t| {
                let (matter, place) = where_of(t, &of);
                json!({
                    "id": t.id, "title": t.title, "note": t.note, "matter": matter, "list": t.list,
                    "where": place, "done": t.done, "day": when::text(today_of(t.done)),
                    "was": t.when.text(), "done_by": t.done_by, "tick": t.tick, "of": t.of, "kept": t.kept,
                })
            })
            .collect();
        let places = self.around.places();
        Ok(json!({
            "ok": true, "rev": rev, "now": now, "today": when::text(today), "until": begins(today + 1),
            "week": when::text(when::monday(today)), "rows": rows, "done": done,
            "done_today": counts.0, "done_week": counts.1, "done_shown_of": counts.2,
            "places": places.iter().map(|p| json!({"matter": p.id, "name": p.name})).collect::<Vec<_>>(),
            "lists": lists,
        }))
    }

    /// Once a day, what is long done or long deleted is let go of.
    fn tidy(&self, now: f64) -> anyhow::Result<()> {
        let due = self.with(|l| {
            let due = now - l.trimmed >= 86400.0;
            if due {
                l.trimmed = now;
            }
            due
        });
        if due {
            self.book.tx(|c| store::trim(c, now))?;
        }
        Ok(())
    }
}

/// The project T is of now, by its id, and the name of that project or of T's list, as OF has them (`places_of`).
pub(crate) fn where_of(t: &Task, of: &HashMap<String, Place>) -> (String, String) {
    match of.get(&t.matter) {
        Some(p) => (p.id.clone(), p.name.clone()),
        None => (t.matter.clone(), t.list.clone()),
    }
}

/// A new task's id: `d-` and ten hex digits.
fn new_id() -> String {
    format!("d-{}", &sturnus_mail::uuid4().replace('-', "")[..10])
}
