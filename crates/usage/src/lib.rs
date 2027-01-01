//! Usage (`docs/design/briefs/48-usage.md`): which parts of Sturnus are used, how often and for how long, so that the
//! person can see what to make better, simpler, or take away. Counted: the views of the page (times opened, and the
//! time they were before the person), the actions the page makes (by name and `do`), the `amail` words sessions use,
//! and how the sentences said to the bot ended. Only names of the program's own things and numbers: never a title, a
//! text, a path, an address, an id or anything a person or an agent wrote. What cannot be told from a fixed list of
//! names or a fixed pattern is counted as `other`.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): the deck's parts know nothing of it. It
//! brings its table (`us_counts`, in the sessions' record), its route (`GET /api/usage`), its action
//! (`POST /api/usage`: the page's batches of views, and the person's clearing), its loop, its page (`web/usage.js`,
//! `web/usage.css`: a section of 简报, the cost's of 统计, and its row's button in the settings), and its command (`amail usage`). What
//! the page makes is told to it through the web's general counter (`Web::counter`), which knows nothing of it.
//!
//! `amail` counts itself: while the plugin keeps a marker in the mail home (`usage/on`) fresh, each command appends
//! one line (the time, its words) to `usage/amail.log` there, which the plugin folds into its table and empties
//! (`cli`). The marker is a heartbeat: each pass touches it, and one not touched for `MARKER_FRESH` seconds counts
//! nothing, so that the marker of a deck that is gone, or of a plugin that is off, goes stale by itself.
//!
//! A view's name is one of the deck's own (`names::VIEWS`) or a registered built-in plugin's (its id, or its id and one
//! of the views its page has: `Builtin::views`, told to this plugin by the deck's part for built-in plugins). An
//! action's is the deck's action and the `do` the page sent when the pair is on `names::ACTIONS` (every `do` the page's
//! own scripts send, held whole by a test), or a built-in plugin's action and a `do` it declares (`Builtin::dos`);
//! another `do` is `<action>/other`, whatever the action answered, since most actions never read `do`. Anything else
//! is `other`, and no more than `NAMES_A_DAY` different names are kept on a day.
//!
//! Nothing leaves the machine: the plugin makes no request to anywhere. Switched off, the page is not given its script,
//! the marker is taken away, the counter is taken off the web's tables, and the route answers nothing; what was
//! counted stays, written by a thread of its own (`Usage::rest`: the kernel's thread does not wait on a busy record).
//! The person empties it from the plugin's row in the settings (「清空统计」).
//!
//! The plugin's work on the record (a pass, the switch-off's writes, a clearing) is done under one lock of its own,
//! shared by every part made over the same mail home (`Work`): a pass that finds the plugin switched off once it has
//! the lock writes nothing, and the next part's passes wait until the switch-off of the one before is written.
//!
//! **What the agents' work costs** (`docs/design/briefs/49-spend.md`, `spend`): the plugin also reads the agents' own
//! conversation files for the tokens their requests used, by day, agent, folder, session, model and sub-agent, and
//! prices them when asked at the API's list price (`prices`): the block 「费用」 of its section, `GET
//! /api/usage?spend=1`, and `amail usage spend`. Of a line only its figures, model, time, session and folder are taken.
//!
//! **How much of the day they work** (`docs/design/briefs/70-activity.md`, `active`): the same files read for when a
//! turn began and ended: the panel 「活动」 on 总览 (`web/active.js`), `GET /api/usage?active=1`, and `amail usage
//! active`. Of a line only its kind, time, session and folder are taken. Beside their hours the person's
//! (`docs/design/briefs/72-person-and-agents.md`, `active::person`): from when they said something, and from when a page
//! was before them.

pub mod active;
pub mod cli;
pub mod names;
pub mod prices;
pub mod routes;
pub mod spend;
pub mod store;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use sturnus_base::py;
use sturnus_deck::api::{self, Late};
use sturnus_deck::builtins::Registered;
use sturnus_store::Book;

pub use routes::{Parts, builtin, plugin};

/// The name the plugin is loaded and provided under, and its id among the built-in plugins.
pub const USAGE: &str = "usage";

/// Days kept: older ones are dropped.
pub const KEEP_DAYS: i64 = 400;
/// Characters of a name, at most.
pub const NAME_MOST: usize = 60;
/// Entries of a batch from the page taken; past them the rest is dropped.
pub const BATCH_MOST: usize = 100;
/// Seconds one stay in a view counts at most, and the seconds of one batch together; times one entry of a batch may say
/// a view was opened.
pub const STAY_MOST: f64 = 1800.0;
/// Seconds ago a stretch of a page's time that a batch tells of may have begun, at most (a tab that could not reach the
/// deck for a while tells of it later); and seconds ahead of the deck's clock it may end (a page knows that clock to a
/// second or two).
pub const THERE_AGO: f64 = 86400.0;
pub const THERE_AHEAD: f64 = 5.0;
pub const OPENED_MOST: i64 = 100;
/// Seconds a batch may hold in all beyond the time since its browser's batch before it (or since the part began).
pub const BATCH_SLACK: f64 = 60.0;
/// Batches taken from one browser (one sign-in, its tabs together) in a minute, and browsers remembered for that.
pub const BATCHES_A_MINUTE: usize = 8;
pub const BROWSERS_MOST: usize = 64;
/// Bytes of `amail`'s lines: past them nothing is appended, and no more is read.
pub const LINES_MOST: u64 = 1 << 20;
/// Rows of each list shown; a name used this often or less is shown as rarely used.
pub const TOP: usize = 12;
pub const RARE: i64 = 2;
/// Seconds between the passes of the loop (the page's batches come every 30 seconds while there is something).
pub const PASS: f64 = 30.0;
/// The folder of the mail home the marker and `amail`'s lines are in, and their names; and that of the file which says
/// when the person switched the plugin off, until it is on again.
pub const FOLDER: &str = "usage";
pub const MARKER: &str = "on";
pub const LINES: &str = "amail.log";
pub const OFF: &str = "off";
/// Seconds within which the marker must have been touched for `amail` to count itself (each pass touches it).
pub const MARKER_FRESH: u64 = 120;
/// Different names kept on one day, all kinds together: past them a new name is counted as its kind's `other`.
pub const NAMES_A_DAY: i64 = 600;
/// The days of the bot's sentences counted anew at each pass besides today (how one ended may change as it is worked
/// on); days before them keep what they hold.
pub const BOT_DAYS: i64 = 3;
/// How long the writes of a switch-off are tried for, on their own thread, while the record is busy: then they are
/// given up with a warning.
pub const REST_FOR: Duration = Duration::from_secs(60);
/// How long a deck that ends waits for a pass under way, which may have taken what was held and not written it yet.
pub const END_WAITS: Duration = Duration::from_secs(5);
/// Seconds after the last pass within which a part made anew goes on counting the bot's sentences where the last one
/// left off (a deck started anew, the plugin on all along). Past them, or once the person switched it off, it counts
/// from its own start: what was said while it was off is never counted.
pub const AWAY: f64 = 120.0;

/// Whether NAME is of the shape a name has: `[a-z0-9/_-]`, 1 to `NAME_MOST` characters.
pub fn a_name(name: &str) -> bool {
    (1..=NAME_MOST).contains(&name.len())
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'_' | b'-')
        })
}

/// NAME as it is kept: itself when it has a name's shape, else `other`.
pub fn named(name: &str) -> &str {
    if a_name(name) { name } else { "other" }
}

/// The person's day a moment falls in, as the rest of the program counts days (日报, 落实): a day begins at four by
/// the clock on the wall, also on the days the clocks change. `YYYY-MM-DD`.
pub fn day_of(t: f64) -> String {
    let lt = py::localtime(t);
    if lt.hour >= 4 {
        return format!("{:04}-{:02}-{:02}", lt.year, lt.mon, lt.mday);
    }
    let before = py::mktime(lt.year, lt.mon, lt.mday - 1, 12, 0, 0).unwrap_or(t - 86400.0);
    let b = py::localtime(before);
    format!("{:04}-{:02}-{:02}", b.year, b.mon, b.mday)
}

/// The day of the calendar a moment falls in, from midnight to midnight by the clock on the wall: the day the agents'
/// hours and what their work cost are counted by, so that the two of one day are of one time. `YYYY-MM-DD`.
pub fn clock_day(t: f64) -> String {
    let lt = py::localtime(t);
    format!("{:04}-{:02}-{:02}", lt.year, lt.mon, lt.mday)
}

/// The day N days before DAY (`YYYY-MM-DD`; a negative N is after it).
pub fn days_before(day: &str, n: i64) -> String {
    let p: Vec<i32> = day.split('-').filter_map(|x| x.parse().ok()).collect();
    let [y, m, d] = p[..] else {
        return day.to_string();
    };
    match py::mktime(y, m, d - n as i32, 12, 0, 0) {
        Some(t) => {
            let lt = py::localtime(t);
            format!("{:04}-{:02}-{:02}", lt.year, lt.mon, lt.mday)
        }
        None => day.to_string(),
    }
}

/// What the plugin keeps in memory between its passes: the actions counted since the last pass (by day and name), the
/// moments each browser's batches of the last minute came at, and when each browser's last batch taken came.
#[derive(Default)]
pub struct Held {
    pub actions: HashMap<(String, String), i64>,
    pub batches: HashMap<String, VecDeque<f64>>,
    pub lasts: HashMap<String, f64>,
}

/// The plugin's work on the record for one mail home: its lock (a pass, a try of a switch-off's writes, a clearing:
/// one at a time), how many switch-offs are being written (the passes of a part made since wait for them), and when the
/// one was that no part was made after yet; the reading of the agents' files (one pass at a time: it reads without the
/// lock, and writes under it), and how that stands.
#[derive(Default)]
pub struct Work {
    pub lock: Mutex<()>,
    pub resting: AtomicUsize,
    pub rested: Mutex<Option<f64>>,
    pub reading: Mutex<()>,
    pub spend: Mutex<spend::Status>,
    pub active: Mutex<spend::Status>,
}

impl Work {
    /// The work over the mail home HOME, the same for every part made over it in this process.
    pub fn of(home: &Path) -> Arc<Work> {
        static ALL: OnceLock<Mutex<HashMap<PathBuf, Arc<Work>>>> = OnceLock::new();
        ALL.get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(home.to_path_buf())
            .or_default()
            .clone()
    }

    pub fn rested(&self) -> MutexGuard<'_, Option<f64>> {
        self.rested.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The plugin: the record, the deck's clock, the mail home (where `amail` leaves its lines), the actions the deck
/// answers now (for what was never done), the built-in plugins registered (whose views are counted by name), and what
/// waits for the next pass.
#[derive(Clone)]
pub struct Usage {
    pub book: Arc<Book>,
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub home: PathBuf,
    pub actions: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    /// The built-in plugins registered: each its id, the views of its page, its actions and the `do` words they take
    /// (`sturnus_deck::builtins::registered`).
    pub builtins: Arc<Vec<Registered>>,
    pub held: Arc<Mutex<Held>>,
    /// Set when the person switches the plugin off (`rest`): from then on nothing is counted, held or written.
    pub off: Arc<AtomicBool>,
    /// When this part was made (the deck's clock): where it begins counting the bot's sentences when the last pass
    /// is long gone, or the plugin was off.
    pub born: f64,
    /// A pass of this part has run.
    pub passed: Arc<AtomicBool>,
    /// The work on the record over this mail home (`Work::of`).
    pub work: Arc<Work>,
    /// How long a switch-off's writes are tried for (`REST_FOR`).
    pub rest_for: Duration,
    /// Where the agents' conversation files are read from: None, this machine's (`spend::read::Sources::here`); a
    /// test gives its own.
    pub sources: Option<Arc<spend::read::Sources>>,
    /// Bytes of them read in one pass, at most (`spend::READ_MOST`).
    pub read_most: u64,
    /// The deck's matters, while they are loaded: what a folder's project is.
    pub matters: Arc<Late<dyn api::Matters>>,
    /// The agents' accounts, while they are loaded: how much of their allowance is used.
    pub accounts: Arc<Late<dyn api::Accounts>>,
}

impl Usage {
    /// The part over its record (its tables made where they are not yet), with the mail home HOME. Of the time the
    /// person had the plugin switched off before it nothing is taken (`active::store::make_tables`): of that this
    /// process knows, or the mail home does, or the record, once it is written there.
    pub fn new(
        book: Arc<Book>,
        clock: Arc<dyn Fn() -> f64 + Send + Sync>,
        home: PathBuf,
        actions: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    ) -> anyhow::Result<Usage> {
        store::make_tables(&book)?;
        spend::store::make_tables(&book)?;
        let work = Work::of(&home);
        let written = store::meta(&book, "bot_closed")?.and_then(|v| v.parse().ok());
        let off = [*work.rested(), cli::noted_off(&home), written];
        let off = off.into_iter().flatten().filter(|t| t.is_finite());
        active::store::make_tables(&book, clock(), off.reduce(f64::max))?;
        *work.rested() = None;
        let _ = cli::note_off(&home, None);
        Ok(Usage {
            born: clock(),
            work,
            book,
            clock,
            home,
            actions,
            builtins: Arc::default(),
            held: Arc::default(),
            off: Arc::default(),
            passed: Arc::default(),
            rest_for: REST_FOR,
            sources: None,
            read_most: spend::READ_MOST,
            matters: Late::new(),
            accounts: Late::new(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    pub(crate) fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The lock of the plugin's work on the record (`Work`), held for one pass, one try of a switch-off's writes, or a
    /// clearing: never while a try waits to be tried again.
    pub fn working(&self) -> MutexGuard<'_, ()> {
        self.work.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `working`, waited for as long as MOST: None when it is not free by then.
    pub fn working_within(&self, most: Duration) -> Option<MutexGuard<'_, ()>> {
        let until = Instant::now() + most;
        loop {
            match self.work.lock.try_lock() {
                Ok(held) => return Some(held),
                Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
                Err(TryLockError::WouldBlock) => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(left.min(Duration::from_millis(10)));
        }
    }

    /// Told by the web's tables that KIND NAME was used (`Web::counter`): an action is held until the next pass, under
    /// the name the tables give it (`names::action_name`: the `do` is the caller's word, kept only when it is on them);
    /// the plugin's own (the page's batches, the clearing) is not counted, nor anything once it is switched off.
    pub fn count(&self, kind: &str, name: &str) {
        if kind != "action" || name == USAGE || name.starts_with("usage/") {
            return;
        }
        let key = (day_of(self.now()), names::action_name(name, &self.builtins));
        let mut held = self.held();
        // (looked at under the lock `rest` writes what is held under: what comes after it is dropped)
        if self.is_off() {
            return;
        }
        // (a deck asked very many different things between two passes holds no more than this many of them)
        if held.actions.len() < 4096 || held.actions.contains_key(&key) {
            *held.actions.entry(key).or_insert(0) += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_lower_case_words_and_nothing_else() {
        for ok in [
            "desk",
            "intel/said",
            "matter/pack/arch",
            "a_b-c",
            &"x".repeat(60),
        ] {
            assert!(a_name(ok), "{ok}");
        }
        for bad in [
            "",
            "Desk",
            "m/<b>",
            "m/a b",
            "m/é",
            "m/a.b",
            "#/desk",
            &"x".repeat(61),
        ] {
            assert!(!a_name(bad), "{bad}");
            assert_eq!(named(bad), "other");
        }
    }

    #[test]
    fn a_day_begins_at_four() {
        let noon = py::mktime(2026, 3, 10, 12, 0, 0).unwrap();
        assert_eq!(day_of(noon), "2026-03-10");
        let late = py::mktime(2026, 3, 11, 3, 30, 0).unwrap();
        assert_eq!(day_of(late), "2026-03-10");
        let early = py::mktime(2026, 3, 11, 4, 0, 0).unwrap();
        assert_eq!(day_of(early), "2026-03-11");
        assert_eq!(days_before("2026-03-01", 1), "2026-02-28");
        assert_eq!(days_before("2026-01-01", 400), "2024-11-27");
        assert_eq!(days_before("2026-12-31", -1), "2027-01-01");
    }
}
