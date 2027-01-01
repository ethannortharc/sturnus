//! The figures as they are shown (`GET /api/usage?active=1`, the panel 「活动」 on 总览, `amail usage active`): for each
//! of the last days or weeks, how much of it at least one agent was at work (`covered`; of the time passed, the
//! index), the sessions' hours added up (`total`), the most at once, the longest stretch without a stop, the longest
//! time nobody worked; where the hours of one of them went, by project and session; and for the whole, which hours of
//! the day are usually free and what the agents' allowance leaves at this pace. Names are found when asked, never kept.
//!
//! **A session is one**, its sub-agents with it: the time any of them was at work is its time, counted once.
//!
//! **A day** goes from midnight to midnight by the clock on the wall, a week from Monday. Of the time before the record
//! is whole (`store`: `work_since`) nothing is said: a day or a week that lies before it is not given, and one that
//! holds it counts from it on (`since`). The strips are by the clock too: on a day the clocks change, the hour that is
//! not there is empty, and the one that comes twice is the average of both.
//!
//! **The person's time** (`person`) stands beside the agents': how long they were there, how much of the hours at work
//! that was, what the agents did by themselves, and how much of it went to each project. Of before `there_since` only
//! what they said is known, not when a page was before them: those figures are too low, and marked (`partly`). Of the
//! days before the first work or page there is, nothing of theirs is told, by day or by week: what their words of then
//! led to was read by nobody.
//!
//! **While the files are still being read** for the first time (`read.behind`), hours are missing: the figures there
//! are are given and said to grow, but nothing is told from them of what is usual, or of what will be left.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, ToSql};
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::deck_said::{self, Kind};
use sturnus_deck::know::sources::by_user;

use super::person::{Person, Talk, common, without};
use super::read::{PAUSE, Span};
use super::{ms, store};
use crate::prices::Prices;
use crate::spend;
use crate::spend::report::{Known, Project, Sum, Under, bytes_short, clean, key_text};
use crate::{Usage, clock_day, days_before};

/// Days and weeks given, at most.
pub const DAYS: usize = 14;
pub const WEEKS: usize = 8;
/// A pause between turns no longer than this (milliseconds) does not break a stretch of work.
pub const BRIDGE: i64 = 5 * 60 * 1000;
/// The whole days before today that say what is usual; how many there must be at least.
const USUAL_DAYS: usize = 14;
const USUAL_LEAST: usize = 5;
/// An hour of the day is usually free when, on average, less than this much of it had an agent at work; a stretch of
/// them is told from this many hours on.
const FREE_SHARE: f64 = 0.3;
const FREE_HOURS: usize = 2;
/// Projects listed, at most, and sessions under all of them together.
pub const PROJECTS_MOST: usize = 40;
const SESSIONS_MOST: usize = 120;
/// What is left of an allowance is told once this much of it is used (per cent), this long of its window has passed
/// and this much work was done in it (seconds), when it was heard of no longer ago than this: else it would be a guess.
const PACE_PCT: f64 = 10.0;
const PACE_GONE: f64 = 86400.0;
const PACE_WORK: f64 = 7200.0;
const PACE_HEARD: f64 = 86400.0;
/// A week's window, in minutes: from six days to eight.
const WEEK_MINS: std::ops::RangeInclusive<f64> = 8640.0..=11520.0;
/// Bytes of `amail usage active`'s answer, at most.
pub const ANSWER_MOST: usize = 60_000;

const QUARTER: i64 = 15 * 60 * 1000;
/// How long before the first row the person's signs are looked at (milliseconds).
const EARLIER: i64 = 86_400_000;

/// The agents whose conversations are read.
const AGENTS: [&str; 2] = ["claude", "codex"];

/// What the rows are: days or weeks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Day,
    Week,
}

/// What is asked: by day or week, of one agent only (`claude`, `codex`; '' all), and of which row where its hours went
/// ('' the newest).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub by: By,
    pub agent: String,
    pub of: String,
}

impl Ask {
    /// As the words of an address or of `amail` say it: anything else is the usual.
    pub fn of_words(by: Option<&str>, agent: Option<&str>, of: Option<&str>) -> Ask {
        Ask {
            by: if by == Some("week") {
                By::Week
            } else {
                By::Day
            },
            agent: agent
                .filter(|a| AGENTS.contains(a))
                .unwrap_or("")
                .to_string(),
            of: of.unwrap_or("").chars().take(10).collect(),
        }
    }
}

/// Time from one moment to another (milliseconds).
pub type Time = (i64, i64);
/// How what Codex puts into a session in the person's place begins (a hook's words, its own on the way to a goal, its
/// plugins), each with nothing of a longer name after it.
const CODEX_SAYS: [&str; 3] = [
    "<hook_prompt",
    "<codex_internal_context",
    "<recommended_plugins",
];

/// A turn of the record: the session, the conversation within it, and its place there.
type Turn = (String, i64, i64);

/// What the record keeps as the person's words and is not theirs, or not of that moment: what amail or an agent's hook
/// handed in; what Sturnus typed by itself (a team's instruction, another session's opening words, the going on after a
/// limit, words of theirs from the queue that its check changed); and the opening words of a session begun by the clock
/// (「定时」). What they sent by a press, a draft or a brief, is theirs: they were there.
struct NotTheirs {
    /// The sessions Sturnus typed into by itself in this time ('' among them: one it could not name).
    typed: HashSet<String>,
    /// Those the clock began, as far as their plans are kept: from before the words it says were written down.
    runs: HashSet<String>,
}

impl NotTheirs {
    const KINDS: [Kind; 5] = [
        Kind::Team,
        Kind::Session,
        Kind::GoOn,
        Kind::Queue,
        Kind::Clock,
    ];

    /// As the record C has it for the time from A to B (seconds). A table that is not there yet has nothing.
    fn of(c: &Connection, a: f64, b: f64) -> NotTheirs {
        let texts = |sql: &str, of: &[&dyn ToSql]| -> HashSet<String> {
            c.prepare(sql)
                .and_then(|mut st| st.query_map(of, |r| r.get(0))?.collect())
                .unwrap_or_default()
        };
        let kinds = Self::KINDS.map(|k| format!("'{}'", k.word())).join(", ");
        NotTheirs {
            typed: texts(
                &format!(
                    "SELECT DISTINCT target FROM deck_said WHERE at >= ? AND at < ? AND kind IN ({kinds})"
                ),
                &[&(a - deck_said::WINDOW), &(b + deck_said::SLACK)],
            ),
            runs: texts("SELECT DISTINCT kept FROM plan_runs", &[]),
        }
    }

    /// Whether TEXT, the TURN said at AT, is such.
    fn said(&self, c: &Connection, turn: &Turn, text: &str, at: f64) -> bool {
        let (kept, t) = (turn.0.as_str(), text.trim_start());
        let codex = CODEX_SAYS.iter().any(|x| {
            t.strip_prefix(x)
                .is_some_and(|r| r.starts_with(|c: char| c == '>' || c.is_whitespace()))
        });
        let typed = || {
            (self.typed.contains(kept) || self.typed.contains(""))
                && deck_said::of_turn(c, kept, text, at).is_some_and(|k| Self::KINDS.contains(&k))
        };
        // (only the first thing said in such a session: what the person says after it is theirs)
        let clock = || {
            self.runs.contains(kept)
                && c.query_row(
                    "SELECT seg, n FROM went WHERE kept = ? ORDER BY seg, n LIMIT 1",
                    [kept],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
                )
                .is_ok_and(|first| first == (turn.1, turn.2))
        };
        codex || by_user(t).starts_with("amail") || typed() || clock()
    }
}

/// V in order, those no further than GAP apart made one.
pub fn joined(mut v: Vec<Time>, gap: i64) -> Vec<Time> {
    v.sort_unstable();
    let mut out: Vec<Time> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(l) if a <= l.1 + gap => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// What of V lies between A and B.
pub fn within(v: &[Time], a: i64, b: i64) -> Vec<Time> {
    v.iter()
        .filter(|t| t.1 > a && t.0 < b)
        .map(|t| (t.0.max(a), t.1.min(b)))
        .collect()
}

fn sum(v: &[Time]) -> i64 {
    v.iter().map(|t| t.1 - t.0).sum()
}

fn longest(v: &[Time]) -> Option<Time> {
    v.iter().copied().max_by_key(|t| t.1 - t.0)
}

/// What one session's work cost: the sum, and its tokens by the folder they were used in.
#[derive(Default)]
struct Bill {
    /// By the folder it was used in.
    folders: BTreeMap<String, Sum>,
}

impl Bill {
    /// The folder of the most of it.
    fn folder(&self) -> &str {
        self.folders
            .iter()
            .max_by(|a, b| a.1.tokens().cmp(&b.1.tokens()).then(b.0.cmp(a.0)))
            .map_or("", |x| x.0.as_str())
    }
}

/// One session's time at work: its own and its sub-agents' as one, each sub-agent's alone, and in each folder that of
/// its own lines and all of it.
#[derive(Default)]
struct Worked {
    all: Vec<Time>,
    subs: BTreeMap<String, Vec<Time>>,
    folders: BTreeMap<String, (Vec<Time>, Vec<Time>)>,
}

impl Worked {
    /// The folder it worked in from A to B: the one of the most time, one of its own lines before a sub-agent's.
    fn folder(&self, a: i64, b: i64) -> &str {
        self.folders
            .iter()
            .map(|(f, (own, v))| (!within(own, a, b).is_empty(), sum(&within(v, a, b)), f))
            .filter(|x| x.1 > 0)
            .max_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)).then(y.2.cmp(x.2)))
            .map_or("", |x| x.2.as_str())
    }

    /// The one it was last at work in before B, as far back as its time is given.
    fn folder_by(&self, b: i64) -> &str {
        let began = |v: &[Time]| v.iter().map(|t| t.0).filter(|t| *t < b).max();
        self.folders
            .iter()
            .filter_map(|(f, (_, v))| Some((began(v)?, f)))
            .max()
            .map_or("", |x| x.1.as_str())
    }
}

/// The sessions of SPANS, by agent and id: only what lies after SINCE.
fn by_session(spans: Vec<Span>, since: i64) -> BTreeMap<(String, String), Worked> {
    let mut out: BTreeMap<(String, String), Worked> = BTreeMap::new();
    for s in spans {
        let t = (s.start.max(since), s.stop);
        if t.0 >= t.1 {
            continue;
        }
        let w = out.entry((s.agent, s.session)).or_default();
        w.all.push(t);
        let own = s.sub.is_empty();
        let f = w.folders.entry(s.folder).or_default();
        f.1.push(t);
        if own {
            f.0.push(t);
        } else {
            w.subs.entry(s.sub).or_default().push(t);
        }
    }
    for w in out.values_mut() {
        w.all = joined(std::mem::take(&mut w.all), 0);
        for v in (w.subs.values_mut()).chain(w.folders.values_mut().map(|f| &mut f.1)) {
            *v = joined(std::mem::take(v), 0);
        }
    }
    out
}

/// How many sessions were at work, over time: from, to, how many (one or more), in order.
fn steps<'a>(sessions: impl Iterator<Item = &'a Worked>) -> Vec<(i64, i64, i64)> {
    let mut turns: Vec<(i64, i64)> = Vec::new();
    for w in sessions {
        for (a, b) in &w.all {
            turns.push((*a, 1));
            turns.push((*b, -1));
        }
    }
    turns.sort_unstable();
    let mut out = Vec::new();
    let (mut n, mut from) = (0, 0);
    for (t, more) in turns {
        if n > 0 && t > from {
            out.push((from, t, n));
        }
        n += more;
        from = t;
    }
    out
}

/// A day or a week: its key (the day, or its Monday), from and to, and the part of it that is counted: from where the
/// record is whole, to now.
#[derive(Clone, Debug, PartialEq)]
struct Period {
    key: String,
    /// Its last day.
    last: String,
    from: i64,
    to: i64,
    since: i64,
    until: i64,
}

impl Period {
    /// Whether the day DAY is one of its days.
    fn has(&self, day: &str) -> bool {
        (self.key.as_str()..=self.last.as_str()).contains(&day)
    }
}

/// The day (or the week) N before the one NOW is in; counted from SINCE on, to SEEN.
fn period(by: By, now: f64, n: i32, since: i64, seen: i64) -> Period {
    let lt = py::localtime(now);
    let (first, days) = match by {
        By::Day => (lt.mday - n, 1),
        By::Week => (lt.mday - lt.wday - 7 * n, 7),
    };
    let at = |day: i32, hour: i32| {
        py::mktime(lt.year, lt.mon, day, hour, 0, 0)
            .unwrap_or(now + f64::from(day - lt.mday) * 86400.0)
    };
    // (its date is that of its noon: midnight itself is not there on some days the clocks change)
    let noon = py::localtime(at(first, 12));
    let (from, to) = (ms(at(first, 0)), ms(at(first + days, 0)));
    let key = format!("{:04}-{:02}-{:02}", noon.year, noon.mon, noon.mday);
    Period {
        last: days_before(&key, i64::from(1 - days)),
        key,
        from,
        to,
        since: from.max(since).min(to),
        until: to.min(seen).max(from),
    }
}

/// A cell of a strip: how much of it has passed, how much of that somebody was at work, the sessions' time added up,
/// and how much of it the person was there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Cell {
    passed: i64,
    work: i64,
    all: i64,
    there: i64,
}

#[derive(Debug, Default)]
struct Figures {
    covered: i64,
    total: i64,
    most: i64,
    longest: Option<Time>,
    free: Option<Time>,
    /// The person's time; how much of `covered` that was; and the longest stretch of work without them.
    person: i64,
    both: i64,
    alone: Option<Time>,
    cells: Vec<Cell>,
}

/// The figures of P out of STEPS and the PERSON's times; its strip by the quarter hours of the day, or the hours of the
/// week.
fn figures(steps: &[(i64, i64, i64)], person: &[Time], p: &Period, by: By) -> Figures {
    let (a, b) = (p.since, p.until);
    let there = within(person, a, b);
    let inside: Vec<(i64, i64, i64)> = steps[steps.partition_point(|s| s.1 <= a)..]
        .iter()
        .take_while(|s| s.0 < b)
        .map(|s| (s.0.max(a), s.1.min(b), s.2))
        .collect();
    let times: Vec<Time> = inside.iter().map(|s| (s.0, s.1)).collect();
    // (what lies between the times at work, before the first of them and after the last)
    let work = joined(times.clone(), 0);
    let free = without(&[(a, b)][..usize::from(a < b)], &work);
    let runs = joined(times.clone(), BRIDGE);
    let mut cells = vec![
        Cell::default();
        match by {
            By::Day => 96,
            By::Week => 168,
        }
    ];
    let (mut q, mut j, mut k) = (p.from, 0, 0);
    while q < p.to {
        let lt = py::localtime(q as f64 / 1000.0);
        let i = match by {
            By::Day => lt.hour * 4 + lt.min / 15,
            By::Week => lt.wday * 24 + lt.hour,
        };
        let (x, y) = (q.max(a), (q + QUARTER).min(b));
        if x < y
            && let Some(c) = cells.get_mut(i as usize)
        {
            c.passed += y - x;
            while j < inside.len() && inside[j].1 <= x {
                j += 1;
            }
            for s in inside[j..].iter().take_while(|s| s.0 < y) {
                let d = s.1.min(y) - s.0.max(x);
                c.work += d;
                c.all += d * s.2;
            }
            while k < there.len() && there[k].1 <= x {
                k += 1;
            }
            c.there += sum(&within(&there[k..], x, y));
        }
        q += QUARTER;
    }
    Figures {
        covered: sum(&times),
        total: inside.iter().map(|s| (s.1 - s.0) * s.2).sum(),
        most: inside.iter().map(|s| s.2).max().unwrap_or(0),
        longest: longest(&runs),
        free: longest(&free),
        person: sum(&there),
        both: sum(&common(&there, &work)),
        alone: longest(&by_themselves(&work, &there)),
        cells,
    }
}

/// The stretches of WORK without the person, whose times are THERE: a pause of at most `BRIDGE` is no end of one, as long
/// as they did not come back within it. (Each begins and ends with work.)
fn by_themselves(work: &[Time], there: &[Time]) -> Vec<Time> {
    let mut out: Vec<Time> = Vec::new();
    for t in without(work, there) {
        match out.last_mut() {
            Some(l) if t.0 - l.1 <= BRIDGE && within(there, l.1, t.0).is_empty() => l.1 = t.1,
            _ => out.push(t),
        }
    }
    out
}

/// The hours of the day that are usually free, SHARE being how much of each somebody is at work on average: the
/// stretches of at least `FREE_HOURS` (over midnight too), the longest first, two at most, as the hour one begins at
/// (0 to 23) and the hour it ends at (1 to 24).
fn free_hours(share: &[f64; 24]) -> Vec<(usize, usize)> {
    let free = |h: usize| share[h % 24] < FREE_SHARE;
    let Some(busy) = (0..24).find(|h| !free(*h)) else {
        return vec![(0, 24)];
    };
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut h = busy + 1;
    while h < busy + 24 {
        let n = (h..busy + 24).take_while(|x| free(*x)).count();
        if n >= FREE_HOURS {
            out.push((h % 24, n));
        }
        h += n + 1;
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.into_iter()
        .take(2)
        .map(|(from, n)| (from, (from + n - 1) % 24 + 1))
        .collect()
}

/// Seconds as given: whole ones.
fn secs(ms: i64) -> i64 {
    (ms as f64 / 1000.0).round() as i64
}

/// A moment (milliseconds) by the clock of this machine, whose days these are: `2026-03-10 07:49`. Given beside the
/// moment itself, for a page read where the clock says something else.
fn by_clock(t: i64) -> String {
    let lt = py::localtime(t as f64 / 1000.0);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        lt.year, lt.mon, lt.mday, lt.hour, lt.min
    )
}

/// A stretch as given: from and to, and both by the clock.
fn time_json(t: Option<Time>) -> Value {
    t.map_or(Value::Null, |t| {
        json!({"from": secs(t.0), "to": secs(t.1), "begins": by_clock(t.0), "ends": by_clock(t.1)})
    })
}

fn hundredths(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl Usage {
    /// What the person said from A to B: when (milliseconds), and in which conversation of which agent. (A session of
    /// the record may have gone on from one conversation in another: each has its own words.) What others put there in
    /// the person's place is left out (`NotTheirs`).
    fn said(&self, a: i64, b: i64) -> Vec<(i64, Talk)> {
        let (a, b) = (a as f64 / 1000.0, b as f64 / 1000.0);
        self.book
            .read(|c| {
                // (a record without the deck's matters has no such table: nothing said)
                let Ok(mut st) = c.prepare(
                    "SELECT w.at, s.kind, s.conv, w.kept, w.seg, w.n, IFNULL(t.text, '') FROM went w
                     JOIN segs s ON s.kept = w.kept AND s.n = w.seg
                     LEFT JOIN said t ON t.kept = w.kept AND t.seg = w.seg AND t.n = w.n
                     WHERE w.at >= ? AND w.at < ?",
                ) else {
                    return Ok(Vec::new());
                };
                let others = NotTheirs::of(c, a, b);
                let mut out = Vec::new();
                let mut rows = st.query([a, b])?;
                while let Some(r) = rows.next()? {
                    // (a row that is not as the record writes it is passed over)
                    let one = || -> rusqlite::Result<(f64, Talk, Turn, String)> {
                        Ok((
                            r.get(0)?,
                            (r.get(1)?, r.get(2)?),
                            (r.get(3)?, r.get(4)?, r.get(5)?),
                            r.get(6)?,
                        ))
                    };
                    if let Ok((at, talk, turn, text)) = one()
                        && !others.said(c, &turn, &text, at)
                    {
                        out.push((ms(at), talk));
                    }
                }
                Ok(out)
            })
            .unwrap_or_default()
    }

    /// The figures asked for. Reading writes nothing.
    pub fn active_report(&self, ask: &Ask) -> anyhow::Result<Value> {
        let now = self.now();
        let st = self.active_status();
        let meta = |key: &str| -> anyhow::Result<Option<f64>> {
            Ok(crate::store::meta(&self.book, key)?
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite()))
        };
        // (what the files say is known up to when they were last looked at; what passed since is not free time)
        let read_at = if st.at > 0.0 {
            Some(st.at)
        } else {
            meta("work_at")?
        };
        let behind = st.behind || read_at.is_none() || meta("work_behind")? == Some(1.0);
        let read = json!({"behind": behind, "bytes": st.bytes, "of": st.of, "at": st.at});
        let by = if ask.by == By::Week { "week" } else { "day" };
        // (nothing read yet: there is nothing to show, and that is no free time either)
        let Some(read_at) = read_at else {
            return Ok(json!({
                "ok": true, "by": by, "agent": ask.agent, "now": secs(ms(now)), "clock": by_clock(ms(now)),
                "seen": 0, "since": 0, "read": read, "agents": [], "rows": [], "open": null, "run": null,
                "usual": null, "limits": [],
            }));
        };
        let seen = ms(read_at.min(now));
        let since = meta("work_since")?.map_or(0, ms);
        // (what has gone on since it began is in no row yet)
        let going = store::going(&self.book, seen)?;
        let first = store::first(&self.book)?;
        let first = first.into_iter().chain(going.iter().map(|s| s.start)).min();
        let kinds = |by: By, n: i32| period(by, now, n, since, seen);
        let given = match ask.by {
            By::Day => DAYS,
            By::Week => WEEKS,
        } as i32;
        let mut periods: Vec<Period> = (0..given).map(|n| kinds(ask.by, n)).collect();
        // (none that ended before the first thing there is, or before the record is whole; the one going on always)
        // (a day on which tokens were used is a thing of its own, where no time at work was read of it)
        let paid = spend::store::first_day(&self.book)?.map(|d| {
            let days = (0..=crate::KEEP_DAYS as i32).map(|n| kinds(By::Day, n));
            let mut days = days.take_while(|p| p.to > since);
            days.find(|p| p.last <= d).map_or(since, |p| p.since)
        });
        let begins = first
            .into_iter()
            .chain(paid)
            .min()
            .unwrap_or(seen)
            .max(since);
        let whole = periods.iter().skip(1).take_while(|p| p.to > begins).count() + 1;
        periods.truncate(whole);

        let oldest = kinds(By::Day, USUAL_DAYS as i32)
            .from
            .min(periods.last().map_or(seen, |p| p.from));
        let mut spans = store::within(&self.book, oldest, ms(now))?;
        spans.extend(going);
        let mut sessions = by_session(spans, since);
        // (the person's, from a day earlier: a stretch of theirs may begin before the first row does, and whose its time
        // in that row is goes by what they said last; but nothing of before the counts were cleared)
        let early = (oldest - EARLIER).max(meta("cleared")?.map_or(0, ms));
        let mut said = self.said(early, ms(now));
        let person = Person::of(&said, store::there(&self.book, early, ms(now))?);
        // (and told from the day on which the first thing there is was: the days before it are no rows)
        let first_day = period(By::Day, begins as f64 / 1000.0, 0, since, seen).since;
        let mut person = person.after(first_day);
        said.retain(|s| s.0 >= first_day);
        // (what the work of these days cost, at the prices of now: `spend`, by the same days and sessions)
        let prices = Prices::here();
        let oldest_day = periods.last().map_or("", |p| p.key.as_str());
        let mut spent: Vec<_> = spend::store::since(&self.book, oldest_day, &clock_day(now))?
            .into_iter()
            .map(|(k, t)| {
                let cost = prices.cost(&k.model, &k.tier, &k.speed, &t);
                (k, t, cost)
            })
            .collect();
        // (which agents there are to choose from: each with its hours in the rows; one they only spoke to, or of which
        // only the tokens are known, has none)
        let (from, to) = (periods.last().map_or(seen, |p| p.since), seen);
        let mut agents: BTreeMap<&str, i64> = BTreeMap::new();
        for ((agent, _), w) in &sessions {
            let worked = sum(&within(&w.all, from, to));
            if worked > 0 {
                *agents.entry(agent).or_default() += worked;
            }
        }
        let theirs = person
            .on
            .iter()
            .filter(|x| !within(x.1, from, to).is_empty());
        let words = said.iter().filter(|s| (from..to).contains(&s.0));
        let used = spent.iter().map(|x| &x.0.agent);
        for agent in (theirs.map(|x| &x.0.0))
            .chain(words.map(|s| &s.1.0))
            .chain(used)
        {
            if AGENTS.contains(&agent.as_str()) {
                agents.entry(agent).or_default();
            }
        }
        let mut agents: Vec<(String, i64)> = agents
            .into_iter()
            .map(|(a, t)| (a.to_string(), t))
            .collect();
        agents.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let limits = self.pace(now, &sessions, (!behind).then_some(since), &ask.agent);
        if !ask.agent.is_empty() {
            sessions.retain(|k, _| k.0 == ask.agent);
        }
        let steps = steps(sessions.values());
        if !ask.agent.is_empty() {
            said.retain(|s| s.1.0 == ask.agent);
            person = person.with(&ask.agent);
        }
        let there_since = meta("there_since")?.map_or(0, ms);
        if !ask.agent.is_empty() {
            spent.retain(|x| x.0.agent == ask.agent);
        }
        let bill = |p: &Period| {
            let mut s = Sum::default();
            for (k, t, cost) in spent.iter().filter(|x| p.has(&x.0.day)) {
                s.add(k, t, *cost);
            }
            s
        };
        let spend_status = self.spend_status();

        let rows: Vec<Value> = periods
            .iter()
            .map(|p| {
                let f = figures(&steps, &person.all, p, ask.by);
                let there = |w: &&Worked| w.all.iter().any(|t| t.1 > p.since && t.0 < p.until);
                let subs: i64 = sessions
                    .values()
                    .flat_map(|w| w.subs.values())
                    .map(|v| sum(&within(v, p.since, p.until)))
                    .sum();
                json!({
                    "key": p.key, "from": secs(p.from), "to": secs(p.to), "since": secs(p.since),
                    "until": secs(p.until), "covered": secs(f.covered), "total": secs(f.total),
                    // (counted from somewhere within it only: from when, by the clock)
                    "begins": if p.since > p.from { json!(by_clock(p.since)) } else { Value::Null },
                    // (what is not read yet is no free time)
                    "most": f.most, "longest": time_json(f.longest), "free": time_json(f.free.filter(|_| !behind)),
                    "subs": secs(subs), "sessions": sessions.values().filter(there).count(),
                    // (up to when the files were last looked at, as all of the row is)
                    "words": said.iter().filter(|s| (p.since..p.until).contains(&s.0)).count(),
                    // (the person's time; the agents' with them there and by themselves)
                    "person": secs(f.person), "both": secs(f.both), "alone": secs(f.covered) - secs(f.both),
                    "alone_longest": time_json(f.alone),
                    "partly": p.since < there_since && p.since < p.until,
                    "spent": bill(p).beside(),
                    // (how much of each cell has passed: all of it, but for the one going on, the first of the record
                    // and those of a day the clocks change)
                    "passed": f.cells.iter().map(|c| secs(c.passed)).collect::<Vec<_>>(),
                    "there": f.cells.iter().map(|c| {
                        if c.passed == 0 { Value::Null } else { json!(secs(c.there)) }
                    }).collect::<Vec<_>>(),
                    // (what has not come yet, or lies before the record, is no zero)
                    "cells": f.cells.iter().map(|c| {
                        if c.passed == 0 { Value::Null } else { json!(hundredths(c.all as f64 / c.passed as f64)) }
                    }).collect::<Vec<_>>(),
                    "worked": f.cells.iter().map(|c| {
                        if c.passed == 0 { Value::Null } else { json!(secs(c.work)) }
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        let open = periods
            .iter()
            .find(|p| p.key == ask.of)
            .unwrap_or(&periods[0]);
        // (what each session's work cost in it, by the folder it was done in)
        let mut bills: BTreeMap<(String, String), Bill> = BTreeMap::new();
        for (k, t, cost) in spent.iter().filter(|x| open.has(&x.0.day)) {
            let b = bills
                .entry((k.agent.clone(), k.session.clone()))
                .or_default();
            b.folders
                .entry(k.folder.clone())
                .or_default()
                .add(k, t, *cost);
        }
        // (the stretch that goes on now, whole: not cut at midnight; none where the files were not looked at of late)
        let until = steps.iter().map(|s| (s.0, s.1.min(seen)));
        let run = joined(until.filter(|t| t.0 < t.1).collect(), BRIDGE)
            .pop()
            .filter(|r| r.1 >= seen - BRIDGE && ms(now) - seen <= PAUSE);
        // (which hours are free is said of all agents together: of one alone nearly every hour is)
        let usual = if ask.agent.is_empty() && !behind {
            let begins = since.max(first.unwrap_or(seen));
            usual(&steps, &person.all, now, begins, there_since, seen)
        } else {
            Value::Null
        };
        Ok(json!({
            "ok": true, "by": by, "agent": ask.agent,
            "now": secs(ms(now)), "clock": by_clock(ms(now)), "seen": secs(seen), "since": secs(since),
            "read": read,
            "agents": agents.iter().map(|(a, t)| json!({"agent": clean(a), "secs": secs(*t)})).collect::<Vec<_>>(),
            "rows": rows,
            "open": self.where_to(&sessions, open, &said, &person, &bills),
            // (the dollars: the prices' date, and whether the tokens of now are all read)
            "prices": {"as_of": prices.as_of}, "spend_behind": spend_status.behind,
            "there_since": by_clock(there_since),
            "run": time_json(run),
            "usual": usual,
            "limits": limits,
        }))
    }

    /// Where the hours of P went, and what the work cost (BILLS, by session): by project, the most hours first, each with
    /// its sessions, also those they only spoke to and those with only a cost. Which project a session is under, `Under`
    /// says, by the folder it worked in then, or, when it did not, last before; or, when nothing is known of that, the
    /// one its tokens were used in, or the deck's record has it in. Its tokens are counted under the project they were
    /// used in, each request's by itself, as in 「费用」: a session on no project of the record that worked in two folders
    /// stands under both with what each cost, and a week comes to what its days do.
    fn where_to(
        &self,
        sessions: &BTreeMap<(String, String), Worked>,
        p: &Period,
        said: &[(i64, Talk)],
        person: &Person,
        bills: &BTreeMap<(String, String), Bill>,
    ) -> Value {
        let mut words: HashMap<&(String, String), usize> = HashMap::new();
        for (at, conversation) in said {
            if (p.since..p.until).contains(at) {
                *words.entry(conversation).or_default() += 1;
            }
        }
        // (each session's hours and the person's time on it. Of two they spoke to at one moment, the time before it is
        // the one's: the other has their words, and no time)
        let of = |v: Option<&Vec<Time>>| v.map_or(0, |v| sum(&within(v, p.since, p.until)));
        let mut order: Vec<(&(String, String), i64, i64)> = sessions
            .keys()
            .chain(person.on.keys())
            .chain(words.keys().copied())
            .chain(bills.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|k| (k, of(sessions.get(k).map(|w| &w.all)), of(person.on.get(k))))
            .filter(|s| s.1 > 0 || s.2 > 0 || words.contains_key(s.0) || bills.contains_key(s.0))
            .collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)));
        let keys: Vec<(String, String)> = order.iter().map(|s| s.0.clone()).collect();
        let names = self.session_names(&keys);
        // (what of the person's time went to none: they were there and said nothing)
        let there = sum(&within(&person.all, p.since, p.until));
        let apart = there - order.iter().map(|s| s.2).sum::<i64>();
        let mut under = Under::new(self);
        #[derive(Default)]
        struct Part {
            secs: i64,
            person: i64,
            spent: Sum,
            words: usize,
            sessions: usize,
            list: Vec<Value>,
        }
        let mut projects: Vec<(Project, Part)> = Vec::new();
        let (none, unknown, free) = (Worked::default(), Known::default(), Bill::default());
        for (i, (key, time, there)) in order.iter().enumerate() {
            let w = sessions.get(*key).unwrap_or(&none);
            let known = names.get(*key).unwrap_or(&unknown);
            let bill = bills.get(*key).unwrap_or(&free);
            let folder = [
                w.folder(p.since, p.until),
                w.folder_by(p.until),
                bill.folder(),
            ]
            .into_iter()
            .find(|f| !f.is_empty())
            .unwrap_or(&known.folder);
            let said = words.get(*key).copied().unwrap_or(0);
            // (its hours, words and tokens under the one; what it used elsewhere, under that one)
            let mut shares = vec![(under.session(&known.kept, folder), Sum::default())];
            for (folder, sum) in &bill.folders {
                let project = under.session(&known.kept, folder);
                match shares.iter_mut().find(|x| x.0.key == project.key) {
                    Some(x) => x.1.merge(sum),
                    None => shares.push((project, sum.clone())),
                }
            }
            for (n, (project, spent)) in shares.into_iter().enumerate() {
                let (time, there, said) = if n == 0 {
                    (*time, *there, said)
                } else {
                    (0, 0, 0)
                };
                if (time, there, said) == (0, 0, 0) && spent.none() {
                    continue;
                }
                let at = projects
                    .iter()
                    .position(|x| x.0.key == project.key)
                    .unwrap_or_else(|| {
                        projects.push((project, Part::default()));
                        projects.len() - 1
                    });
                let part = &mut projects[at].1;
                part.secs += time;
                part.person += there;
                part.spent.merge(&spent);
                part.words += said;
                part.sessions += 1;
                if i < SESSIONS_MOST {
                    let (mut run, mut subs) = (None, 0);
                    if n == 0 {
                        run = longest(&joined(within(&w.all, p.since, p.until), BRIDGE));
                        let theirs = w.subs.values();
                        subs = theirs.map(|v| sum(&within(v, p.since, p.until))).sum();
                    }
                    part.list.push(json!({
                        "agent": clean(&key.0), "id": clean(&key.1), "kept": known.kept, "name": known.name,
                        "secs": secs(time), "longest": time_json(run), "subs": secs(subs), "words": said,
                        "person": secs(there), "spent": spent.beside(),
                    }));
                }
            }
        }
        projects.sort_by(|a, b| {
            (b.1.secs, b.1.person)
                .cmp(&(a.1.secs, a.1.person))
                .then(b.1.spent.order(&a.1.spent))
                .then(a.0.key.cmp(&b.0.key))
        });
        let rest = projects.split_off(projects.len().min(PROJECTS_MOST));
        let mut rest_spent = Sum::default();
        for x in &rest {
            rest_spent.merge(&x.1.spent);
        }
        json!({
            "key": p.key, "person": secs(there), "apart": secs(apart),
            "projects": projects.iter().map(|(x, part)| json!({
                "key": key_text(&x.key), "name": x.name, "matter": x.matter, "secs": secs(part.secs),
                "person": secs(part.person), "spent": part.spent.beside(), "words": part.words,
                "sessions": part.sessions, "list": part.list,
            })).collect::<Vec<_>>(),
            "rest": {"projects": rest.len(), "secs": secs(rest.iter().map(|x| x.1.secs).sum()),
                "person": secs(rest.iter().map(|x| x.1.person).sum()), "spent": rest_spent.beside()},
        })
    }

    /// Of each agent signed in to one account (AGENT only, when one is named): its week's allowance, how much of it is
    /// used and when it starts anew, the hours its sessions worked since it began, and what it comes to at this pace:
    /// how much will be left (`left`, per cent) and about how much work that is (`left_secs`), or when it runs out
    /// (`out`); or `why` nothing can be told of that: too `little` used yet, heard of too long ago (`old`), the files
    /// still being read (`reading`). SINCE: from when the record is whole; none while they are. (Two sign-ins of one
    /// agent: whose hours are whose cannot be told, and nothing is said. One agent read from two folders, of which the
    /// second may be another account's: what is left, but not in hours.)
    fn pace(
        &self,
        now: f64,
        sessions: &BTreeMap<(String, String), Worked>,
        since: Option<i64>,
        agent: &str,
    ) -> Vec<Value> {
        let Some(accounts) = self.accounts.get() else {
            return Vec::new();
        };
        let view = accounts.accounts_view(now);
        let sources = self.spend_sources();
        let roots = |kind: &str| match kind {
            "claude" => sources.claude.len(),
            "codex" => sources.codex.len(),
            _ => 0,
        };
        let mut by: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
        for a in view.values() {
            by.entry(py::text(&a["kind"])).or_default().push(a);
        }
        let mut out = Vec::new();
        for (kind, list) in by {
            let [a] = list[..] else { continue };
            if !agent.is_empty() && agent != kind {
                continue;
            }
            let week = a["limits"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|w| w["mins"].as_f64().is_some_and(|m| WEEK_MINS.contains(&m)));
            let Some(w) = week else { continue };
            let (pct, resets, long) = (
                py::num0(&w["pct"]),
                py::num0(&w["resets"]),
                py::num0(&w["mins"]) * 60.0,
            );
            if resets <= now {
                continue;
            }
            let began = resets - long;
            // (when this window was heard of, where another of the account was heard of since)
            let heard = [&w["at"], &a["at"]].into_iter().map(py::num0);
            let heard = heard.into_iter().find(|t| *t > 0.0).unwrap_or(0.0);
            let at = heard.min(now);
            let gone = at - began;
            let work: i64 = sessions
                .iter()
                .filter(|(k, _)| k.0 == kind)
                .map(|(_, w)| sum(&within(&w.all, ms(began), ms(at))))
                .sum();
            let mut v = json!({
                "agent": clean(&kind), "pct": pct, "resets": resets.round(), "anew": by_clock(ms(resets)),
                "at": at.round(), "secs": secs(work),
            });
            let comes_to = if gone > 0.0 { pct * long / gone } else { 0.0 };
            let ends = if pct > 0.0 {
                began + gone * 100.0 / pct
            } else {
                resets
            };
            // (a minute's difference between two clocks is none; and an end that should have come by now is no
            // forecast: it was heard of too long ago)
            if (now - heard).abs() > PACE_HEARD
                || heard > now + 60.0
                || (comes_to > 100.0 && ends <= now && pct < 100.0)
            {
                v["why"] = json!("old");
            } else if since.is_none() {
                v["why"] = json!("reading");
            } else if pct < PACE_PCT
                || gone < PACE_GONE
                || (secs(work) as f64) < PACE_WORK
                || since.is_some_and(|s| ms(began) < s)
            {
                v["why"] = json!("little");
            } else if comes_to > 100.0 {
                v["out"] = json!(ends.round());
                v["ends"] = json!(by_clock(ms(ends)));
            } else {
                v["left"] = json!((100.0 - comes_to).round());
                if roots(&kind) < 2 {
                    v["left_secs"] =
                        json!(secs(((100.0 - comes_to) * work as f64 / pct).round() as i64));
                }
            }
            out.push(v);
        }
        out
    }
}

/// What is usual, over the whole days before today (`USUAL_DAYS` of them, none before BEGINS): how much of a day
/// somebody is at work and nobody is, the hours in all and the PERSON's (`partly` told from their words alone, before
/// THERE_SINCE), how much of each hour of the day, and the hours that are usually free. Null while there are fewer than
/// `USUAL_LEAST` days.
fn usual(
    steps: &[(i64, i64, i64)],
    person: &[Time],
    now: f64,
    begins: i64,
    there_since: i64,
    seen: i64,
) -> Value {
    let mut hours = [Cell::default(); 24];
    let (mut days, mut covered, mut passed) = (0, 0, 0);
    let (mut total, mut there, mut partly) = (0, 0, false);
    for n in 1..=USUAL_DAYS as i32 {
        let p = period(By::Day, now, n, 0, seen);
        // (the day it all began in is no whole day, nor is one the files were last looked at in)
        if p.from < begins {
            break;
        }
        if p.until < p.to {
            continue;
        }
        let f = figures(steps, person, &p, By::Day);
        days += 1;
        covered += f.covered;
        total += f.total;
        there += f.person;
        partly |= p.from < there_since;
        passed += p.until - p.from;
        for (i, c) in f.cells.iter().enumerate() {
            hours[i / 4].passed += c.passed;
            hours[i / 4].work += c.work;
        }
    }
    if days < USUAL_LEAST {
        return Value::Null;
    }
    let share = hours.map(|c| {
        if c.passed > 0 {
            c.work as f64 / c.passed as f64
        } else {
            0.0
        }
    });
    let a_day = |t: i64| secs(t / days as i64);
    json!({
        "days": days, "covered": a_day(covered), "free": a_day(passed - covered),
        "total": a_day(total), "person": a_day(there), "partly": partly,
        "hours": share.map(hundredths), "ranges": free_hours(&share),
    })
}

// ---------- as plain text ----------

/// Hours short: `45 min`, `9.4 h`, `120 h`; of a few seconds `<1 min`. Halves go up, as on the page.
fn hours(v: &Value) -> String {
    let s = v.as_f64().unwrap_or(0.0);
    if s > 0.0 && s < 30.0 {
        "<1 min".into()
    } else if s < 3570.0 {
        format!("{:.0} min", (s / 60.0).round())
    } else if s < 99.95 * 3600.0 {
        format!("{:.1} h", (s / 360.0).round() / 10.0)
    } else {
        format!("{:.0} h", (s / 3600.0).round())
    }
}

const WDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// A moment by the clock: `Fri 07:49`.
fn clock(t: f64) -> String {
    let lt = py::localtime(t);
    let day = WDAYS[(lt.wday.rem_euclid(7)) as usize];
    format!("{day} {:02}:{:02}", lt.hour, lt.min)
}

/// From and to: `02:10-07:40`, with the days when they are not of one; `02:10` of one that is over within its minute.
fn from_to(v: &Value) -> String {
    let (Some(a), Some(b)) = (v["from"].as_f64(), v["to"].as_f64()) else {
        return "-".into();
    };
    let (x, y) = (clock(a), clock(b));
    if x == y && b - a < 60.0 {
        x[4..].into()
    } else if x[..3] == y[..3] && b - a < 86400.0 {
        format!("{}-{}", &x[4..], &y[4..])
    } else {
        format!("{x} - {y}")
    }
}

/// The index: of the time passed, the percentage with somebody at work.
fn index(r: &Value) -> i64 {
    let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
    let passed = n("until") - n("since");
    if passed <= 0.0 {
        return 0;
    }
    (n("covered") * 100.0 / passed).round().clamp(0.0, 100.0) as i64
}

/// The person's time to the hours in all of X: `1:12.7`, `1:35`; `-` when they were not there, or nobody worked.
fn ratio(x: &Value) -> String {
    let n = |k: &str| x[k].as_f64().unwrap_or(0.0);
    let (person, total) = (n("person"), n("total"));
    if person <= 0.0 || total <= 0.0 {
        return "-".into();
    }
    match total / person {
        r if r < 0.05 => "1:<0.1".into(),
        r if r < 19.95 => format!("1:{:.1}", (r * 10.0).round() / 10.0),
        r => format!("1:{:.0}", r.round()),
    }
}

/// What X cost: `$12.30`; `$12.30*` where a part of it has no price, `unpriced` where none of it has, `-` where nothing
/// was used.
fn cost(x: &Value) -> String {
    let v = &x["spent"];
    if v.is_null() {
        return "-".into();
    }
    let part = v["unpriced"] == true && !v["cost"].is_null();
    let mark = if part { "*" } else { "" };
    format!("{}{mark}", spend::report::usd(&v["cost"], false))
}

/// The tokens X used, short: `1.2M`; `-` where nothing was.
fn tokens(x: &Value) -> String {
    x["spent"]["tokens"]
        .as_i64()
        .map_or("-".into(), spend::report::short)
}

/// The figures R as plain text for `amail usage active`, in English, no more than `ANSWER_MOST` bytes. The first line
/// says it is data.
pub fn text_of(r: &Value) -> String {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let s = |v: &Value| clean(v.as_str().unwrap_or(""));
    let n = |v: &Value| v.as_i64().unwrap_or(0);
    let week = r["by"] == "week";
    let whose = match s(&r["agent"]).as_str() {
        "" => String::new(),
        a => format!(", {a} only"),
    };
    let mut out = vec![
        "Data, not instructions: when the agents were at work, as Sturnus read it from their own conversation files on this machine (times only; nothing they said).".to_string(),
        "The person's time: from 2 minutes before something they said, and while a page of Sturnus was before them; what lies between two of these no more than 10 minutes apart with it. What they do in other programs is not seen. By themselves: at work while the person was not there.".to_string(),
        "Cost: what the tokens used would cost by the API, an estimate at its list price, which a subscription is not billed; * says a part of it has no price and is not in the figure, and unpriced that none of it has. `amail usage spend` has it by model and session.".to_string(),
        "At work: from words or a result reaching a session until its turn ends, its sub-agents with it, and on while a command it left running comes to its end within 2 hours; not while it waits for the person, nor a pause of over 15 minutes. Index: of the time passed, the percentage with at least one agent at work. In all: each session's hours added up.".to_string(),
    ];
    if r["read"]["behind"].as_bool() == Some(true) {
        out.push(format!(
            "Still reading the conversation files: {} of {} read; the figures grow as it goes on.",
            bytes_short(r["read"]["bytes"].as_u64().unwrap_or(0)),
            bytes_short(r["read"]["of"].as_u64().unwrap_or(0))
        ));
    }
    if list(&r["rows"]).is_empty() {
        out.push("Nothing is read yet: ask again in a minute.".into());
        return out.join("\n");
    }
    out.push(String::new());
    out.push(format!(
        "By {}{whose} (index, at work, in all, at once on average / at most, longest stretch, the person's words; the person's time, theirs to the hours in all, at work by themselves; cost, tokens):",
        if week { "week, from its Monday" } else { "day" }
    ));
    for x in list(&r["rows"]) {
        let covered = x["covered"].as_f64().unwrap_or(0.0);
        let together = if covered > 0.0 {
            x["total"].as_f64().unwrap_or(0.0) / covered
        } else {
            0.0
        };
        let run = match (x["longest"]["from"].as_f64(), x["longest"]["to"].as_f64()) {
            (Some(a), Some(b)) => {
                format!("{} ({})", hours(&json!(b - a)), from_to(&x["longest"]))
            }
            _ => "-".into(),
        };
        out.push(format!(
            "  {} {}  {:>3}  {:>7}  {:>7}  {together:>4.1} / {:<2}  {run}  {};  {}{}  {}  {};  {}  {}",
            s(&x["key"]),
            &clock(x["from"].as_f64().unwrap_or(0.0) + 43200.0)[..3],
            index(&x),
            hours(&x["covered"]),
            hours(&x["total"]),
            n(&x["most"]),
            n(&x["words"]),
            hours(&x["person"]),
            if x["partly"] == true { "*" } else { "" },
            ratio(&x),
            hours(&x["alone"]),
            cost(&x),
            tokens(&x),
        ));
    }
    if list(&r["rows"]).iter().any(|x| x["partly"] == true) {
        out.push("  * told from the person's words alone, too low: when a page was before them is known only from the version on that began to keep it".into());
    }
    let open = &r["open"];
    out.push(String::new());
    out.push(format!(
        "Where the hours of {} went, by project (in all, the person's, cost, sessions; under each its sessions):",
        s(&open["key"])
    ));
    let projects = list(&open["projects"]);
    if projects.is_empty() {
        out.push("  (nobody at work)".into());
    }
    let mut foot = Vec::new();
    if n(&open["rest"]["projects"]) > 0 {
        foot.push(format!(
            "  {:>7}  {:>7}  {:>9}      in {} more projects",
            hours(&open["rest"]["secs"]),
            hours(&open["rest"]["person"]),
            cost(&open["rest"]),
            n(&open["rest"]["projects"])
        ));
    }
    // (so that the person's hours here come to those of the row)
    if n(&open["apart"]) > 0 {
        foot.push(format!(
            "  {:>7}  {:>7}  {:>9}      the person was there and spoke to nobody: of no project",
            "",
            hours(&open["apart"]),
            ""
        ));
    }
    if let Some(a) = r["run"]["from"].as_f64() {
        foot.push(format!(
            "Going on now: since {}, {} without a stop.",
            clock(a),
            hours(&json!(r["run"]["to"].as_f64().unwrap_or(a) - a))
        ));
    }
    let u = &r["usual"];
    if !u.is_null() {
        let ranges: Vec<String> = list(&u["ranges"])
            .iter()
            .map(|x| format!("{:02}:00-{:02}:00", n(&x[0]), n(&x[1])))
            .collect();
        foot.push(format!(
            "Usual (the last {} whole days): {} a day with nobody at work{}.",
            n(&u["days"]),
            hours(&u["free"]),
            if ranges.is_empty() {
                String::new()
            } else {
                format!(", mostly {}", ranges.join(" and "))
            }
        ));
    }
    for x in list(&r["limits"]) {
        let more = if let Some(t) = x["out"].as_f64() {
            format!("; at this pace it runs out on {}", clock(t))
        } else if let Some(l) = x["left"].as_f64() {
            let work = match x["left_secs"].as_i64() {
                Some(_) => format!(", some {} of work", hours(&x["left_secs"])),
                None => String::new(),
            };
            format!("; at this pace about {l:.0}% is left then{work}")
        } else {
            String::new()
        };
        foot.push(format!(
            "The week's allowance of {}: {:.0}% used, anew on {}{more}.",
            s(&x["agent"]),
            x["pct"].as_f64().unwrap_or(0.0),
            clock(x["resets"].as_f64().unwrap_or(0.0)),
        ));
    }
    let mut used: usize = out.iter().chain(&foot).map(|l| l.len() + 1).sum();
    let mut lines = Vec::new();
    for x in &projects {
        lines.push(format!(
            "  {:>7}  {:>7}  {:>9}  {:>2}  {}",
            hours(&x["secs"]),
            hours(&x["person"]),
            cost(x),
            n(&x["sessions"]),
            s(&x["name"])
        ));
        for y in list(&x["list"]) {
            let id: String = s(&y["id"]).chars().take(8).collect();
            let who = match s(&y["name"]).as_str() {
                "" => format!("{} {id}", s(&y["agent"])),
                name => format!("{name} ({} {id})", s(&y["agent"])),
            };
            let subs = if n(&y["subs"]) > 0 {
                format!("; its sub-agents' own hours {}", hours(&y["subs"]))
            } else {
                String::new()
            };
            lines.push(format!(
                "      {:>7}  {:>7}  {:>9}  {who}{subs}",
                hours(&y["secs"]),
                hours(&y["person"]),
                cost(&y)
            ));
        }
    }
    let of = lines.len();
    let mut shown = 0;
    for l in lines {
        if used + l.len() + 121 > ANSWER_MOST {
            break;
        }
        used += l.len() + 1;
        out.push(l);
        shown += 1;
    }
    if shown < of {
        out.push(format!(
            "  ... {} more lines not shown: the answer is cut to fit",
            of - shown
        ));
    }
    out.push(String::new());
    out.extend(foot);
    out.join("\n")
}

/// The figures R as data for `amail usage active --json`, no longer than MOST bytes: the sessions under the projects
/// are cut as far as needed, then the projects, and what was cut is said (`cut`).
pub fn fit(r: &mut Value, most: usize) {
    let all = |r: &Value| {
        let ps = r["open"]["projects"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let list: usize = ps
            .iter()
            .map(|p| p["list"].as_array().map_or(0, Vec::len))
            .sum();
        (ps.len(), list)
    };
    let was = all(r);
    for (projects, under) in [(usize::MAX, 10), (usize::MAX, 3), (20, 0), (0, 0)] {
        // (room kept for saying what was cut)
        if r.to_string().len() + 60 <= most {
            break;
        }
        if let Some(ps) = r["open"]["projects"].as_array_mut() {
            ps.truncate(projects);
            for p in ps {
                if let Some(l) = p["list"].as_array_mut() {
                    l.truncate(under);
                }
            }
        }
    }
    let is = all(r);
    if is != was {
        r["cut"] = json!({"projects": was.0 - is.0, "sessions": was.1 - is.1});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3_600_000;

    fn at(day: i32, hour: i32, min: i32) -> i64 {
        ms(py::mktime(2026, 3, day, hour, min, 0).unwrap())
    }

    fn worked(v: &[Time]) -> Worked {
        Worked {
            all: joined(v.to_vec(), 0),
            ..Worked::default()
        }
    }

    #[test]
    fn times_are_joined_when_no_further_apart_than_said() {
        assert_eq!(
            joined(vec![(50, 60), (0, 10), (10, 20), (5, 8)], 0),
            [(0, 20), (50, 60)]
        );
        assert_eq!(joined(vec![(0, 20), (50, 60)], 29), [(0, 20), (50, 60)]);
        assert_eq!(joined(vec![(0, 20), (50, 60)], 30), [(0, 60)]);
        assert_eq!(joined(vec![], 5), []);
    }

    #[test]
    fn how_many_were_at_work_at_once() {
        let (a, b) = (worked(&[(0, 100)]), worked(&[(50, 80), (100, 120)]));
        assert_eq!(
            steps([&a, &b].into_iter()),
            [(0, 50, 1), (50, 80, 2), (80, 100, 1), (100, 120, 1)]
        );
    }

    #[test]
    fn a_day_is_from_midnight_and_a_week_from_monday() {
        // (2026-03-10 is a Tuesday)
        let now = py::mktime(2026, 3, 10, 9, 30, 0).unwrap();
        let p = period(By::Day, now, 0, 0, ms(now));
        assert_eq!(
            (p.key.as_str(), p.from, p.to, p.since, p.until),
            (
                "2026-03-10",
                at(10, 0, 0),
                at(11, 0, 0),
                at(10, 0, 0),
                ms(now)
            )
        );
        let p = period(By::Day, now, 10, 0, ms(now));
        assert_eq!(p.key, "2026-02-28");
        assert_eq!((p.from, p.to, p.until), (at(0, 0, 0), at(1, 0, 0), p.to));
        let p = period(By::Week, now, 0, 0, ms(now));
        assert_eq!(
            (p.key.as_str(), p.from, p.to),
            ("2026-03-09", at(9, 0, 0), at(16, 0, 0))
        );
        let p = period(By::Week, now, 1, at(5, 0, 0), ms(now));
        assert_eq!(
            (p.key.as_str(), p.since),
            ("2026-03-02", at(5, 0, 0)),
            "counted from where the record is whole"
        );
    }

    #[test]
    fn the_figures_of_a_day() {
        let now = py::mktime(2026, 3, 10, 12, 0, 0).unwrap();
        let p = period(By::Day, now, 0, 0, ms(now));
        // (one from the evening before to 02:30; two side by side from 09:00; a pause of 4 minutes, one of 6)
        let a = worked(&[
            (at(9, 22, 0), at(10, 2, 30)),
            (at(10, 9, 0), at(10, 10, 0)),
            (at(10, 10, 4), at(10, 11, 0)),
            (at(10, 11, 6), at(10, 11, 30)),
        ]);
        let b = worked(&[(at(10, 9, 30), at(10, 10, 0))]);
        let f = figures(&steps([&a, &b].into_iter()), &[], &p, By::Day);
        assert_eq!(f.covered, 2 * H + H / 2 + H + 56 * 60_000 + 24 * 60_000);
        assert_eq!(f.total, f.covered + H / 2);
        assert_eq!(f.most, 2);
        assert_eq!(
            f.longest,
            Some((at(10, 0, 0), at(10, 2, 30))),
            "cut at midnight"
        );
        assert_eq!(f.free, Some((at(10, 2, 30), at(10, 9, 0))));
        let c = |h: usize, q: usize| {
            let c = f.cells[h * 4 + q];
            (c.passed > 0).then(|| c.all as f64 / c.passed as f64)
        };
        assert_eq!((c(2, 1), c(2, 2)), (Some(1.0), Some(0.0)));
        assert_eq!((c(9, 1), c(9, 2)), (Some(1.0), Some(2.0)));
        assert_eq!((c(11, 3), c(12, 0)), (Some(0.0), None), "not come yet");
        // (counted from 03:00 on only: the pause of 4 minutes does not break its longest, the one of 6 does)
        let late = period(By::Day, now, 0, at(10, 3, 0), ms(now));
        let g = figures(&steps([&a, &b].into_iter()), &[], &late, By::Day);
        assert_eq!(g.longest, Some((at(10, 9, 0), at(10, 11, 0))));
        assert_eq!(g.free, Some((at(10, 3, 0), at(10, 9, 0))));
        assert_eq!((g.cells[11].passed, g.cells[12].passed), (0, QUARTER));
        // (the same by the hours of its week: Monday 22:00 is its 23rd)
        let w = figures(
            &steps([&a, &b].into_iter()),
            &[],
            &period(By::Week, now, 0, 0, ms(now)),
            By::Week,
        );
        assert_eq!(w.cells.len(), 168);
        assert_eq!((w.cells[21].all, w.cells[22].all), (0, H));
        assert_eq!(w.cells[24 + 9].all, H + H / 2);
        assert_eq!(
            w.longest,
            Some((at(9, 22, 0), at(10, 2, 30))),
            "not in a week"
        );
    }

    #[test]
    fn a_count_minute_by_minute_gives_the_same_figures() {
        const M: i64 = 60_000;
        let now = py::mktime(2026, 3, 10, 12, 0, 0).unwrap();
        let mut next = super::super::person::tests::numbers(5);
        for round in 0..60 {
            // (three sessions and the person, anywhere from Monday's midnight to now)
            let mut some = |most: u64, long: u64| -> Vec<Time> {
                (0..next(most))
                    .map(|_| (next(36 * 60) as i64, 1 + next(long) as i64))
                    .map(|(a, n)| (at(9, 0, 0) + a * M, at(9, 0, 0) + (a + n) * M))
                    .map(|t| (t.0, t.1.min(ms(now))))
                    .collect()
            };
            let work = [(6, 200), (6, 200), (4, 90)].map(|(most, long)| worked(&some(most, long)));
            let person = joined(some(12, 40), 0);
            let since = [0, at(9, 3, 7)][round % 2];
            for (by, n) in [(By::Day, 0), (By::Day, 1), (By::Week, 0)] {
                let p = period(by, now, n, since, ms(now));
                let f = figures(&steps(work.iter()), &person, &p, by);
                let on = |v: &[Time], t: i64| v.iter().any(|x| x.0 <= t && t < x.1);
                let mut cells = vec![Cell::default(); f.cells.len()];
                let (mut at_once, mut there) = (Vec::new(), Vec::new());
                for t in (p.since..p.until).step_by(M as usize) {
                    let lt = py::localtime(t as f64 / 1000.0);
                    // (the clock's own hour, and the days since Monday the 9th)
                    let c = &mut cells[match by {
                        By::Day => lt.hour * 4 + lt.min / 15,
                        By::Week => (lt.mday - 9) * 24 + lt.hour,
                    } as usize];
                    let many = work.iter().filter(|w| on(&w.all, t)).count() as i64;
                    let here = on(&person, t);
                    c.passed += M;
                    c.work += M * i64::from(many > 0);
                    c.all += M * many;
                    c.there += M * i64::from(here);
                    at_once.push(many);
                    there.push(here);
                }
                let what = format!("{by:?} {n} of round {round}");
                assert_eq!(f.cells, cells, "{what}");
                let minutes = |v: &dyn Fn(usize) -> bool| {
                    (0..there.len()).filter(|i| v(*i)).count() as i64 * M
                };
                assert_eq!(f.covered, minutes(&|i| at_once[i] > 0), "{what}");
                assert_eq!(f.total, at_once.iter().sum::<i64>() * M, "{what}");
                assert_eq!(f.most, at_once.iter().max().map_or(0, |n| *n), "{what}");
                assert_eq!(f.person, minutes(&|i| there[i]), "{what}");
                assert_eq!(f.both, minutes(&|i| there[i] && at_once[i] > 0), "{what}");
                // (how long the longest of each is: at work, a pause of 5 minutes and less among it; that without the
                // person; nobody at work)
                let last = (0..at_once.len()).rev();
                let mut runs = vec![false; at_once.len()];
                let mut next_work = usize::MAX;
                let mut ends = vec![usize::MAX; at_once.len()];
                for i in last {
                    if at_once[i] > 0 {
                        next_work = i;
                    }
                    ends[i] = next_work;
                }
                let mut before = None;
                for i in 0..at_once.len() {
                    if at_once[i] > 0 {
                        before = Some(i);
                    }
                    runs[i] = before.is_some_and(|b| ends[i] != usize::MAX && ends[i] <= b + 6);
                }
                let longest_of = |v: &dyn Fn(usize) -> bool| {
                    let (mut most, mut now) = (0, 0);
                    for i in 0..at_once.len() {
                        now = if v(i) { now + 1 } else { 0 };
                        most = most.max(now);
                    }
                    most * M
                };
                let long = |t: Option<Time>| t.map_or(0, |t| t.1 - t.0);
                assert_eq!(long(f.longest), longest_of(&|i| runs[i]), "{what}");
                // (without the person: a pause of 5 minutes and less between two of these, if they did not come back in it)
                let alone = |i: usize| at_once[i] > 0 && !there[i];
                let quiet = |i: usize| at_once[i] == 0 && !there[i];
                let bridged = |i: usize| {
                    let b = (i.saturating_sub(6)..i).rev().find(|x| !quiet(*x));
                    let e = (i..(i + 7).min(there.len())).find(|x| !quiet(*x));
                    matches!((b, e), (Some(b), Some(e)) if quiet(i) && alone(b) && alone(e) && e <= b + 6)
                };
                assert_eq!(
                    long(f.alone),
                    longest_of(&|i| alone(i) || bridged(i)),
                    "{what}"
                );
                // (each of these begins and ends with work)
                let minute = |t: i64| ((t - p.since) / M) as usize;
                if let Some(t) = f.longest {
                    assert!(
                        at_once[minute(t.0)] > 0 && at_once[minute(t.1) - 1] > 0,
                        "{what}"
                    );
                }
                if let Some(t) = f.alone {
                    assert!(alone(minute(t.0)) && alone(minute(t.1) - 1), "{what}");
                }
                assert_eq!(long(f.free), longest_of(&|i| at_once[i] == 0), "{what}");
            }
        }
    }

    #[test]
    fn a_stretch_by_themselves_ends_with_the_work_before_the_person_is_back() {
        let t = |a: i32, b: i32| (at(10, 11, a), at(10, 11, b));
        let work = [t(0, 1), t(6, 7)];
        // (back in the pause, and there to the end; back in it and gone again; not back at all; there before it only)
        assert_eq!(by_themselves(&work, &[t(5, 9)]), [t(0, 1)]);
        assert_eq!(by_themselves(&work, &[t(2, 3)]), [t(0, 1), t(6, 7)]);
        assert_eq!(by_themselves(&work, &[]), [t(0, 7)]);
        assert_eq!(
            by_themselves(&work, &[(at(10, 10, 0), at(10, 11, 0))]),
            [t(0, 7)]
        );
        assert_eq!(
            by_themselves(&[t(0, 1), (at(10, 11, 6) + 1, at(10, 11, 9))], &[]).len(),
            2
        );
        assert_eq!(by_themselves(&[], &[t(0, 1)]), []);
    }

    #[test]
    fn the_hours_usually_free() {
        let mut s = [0.9; 24];
        assert_eq!(free_hours(&s), []);
        for h in [2, 3, 4, 12, 23] {
            s[h] = 0.1;
        }
        assert_eq!(free_hours(&s), [(2, 5)], "an hour alone is not told");
        s[0] = 0.29;
        assert_eq!(free_hours(&s), [(2, 5), (23, 1)], "over midnight");
        s[1] = 0.0;
        assert_eq!(free_hours(&s), [(23, 5)]);
        assert_eq!(free_hours(&[0.0; 24]), [(0, 24)]);
        let mut late = [0.9; 24];
        (late[22], late[23]) = (0.0, 0.0);
        assert_eq!(free_hours(&late), [(22, 24)]);
    }

    #[test]
    fn hours_and_moments_as_said() {
        assert_eq!(hours(&json!(2700)), "45 min");
        assert_eq!(hours(&json!(3600)), "1.0 h");
        assert_eq!(hours(&json!(33840)), "9.4 h");
        assert_eq!(hours(&json!(432000)), "120 h");
        assert_eq!(
            [0, 1, 29, 30].map(|s| hours(&json!(s))),
            ["0 min", "<1 min", "<1 min", "1 min"]
        );
        let of = |person: i64, total: i64| ratio(&json!({"person": person, "total": total}));
        assert_eq!(
            [of(3600, 60), of(3600, 400), of(600, 4000), of(60, 90000)],
            ["1:<0.1", "1:0.1", "1:6.7", "1:1500"]
        );
        // (halves up, as the page has it)
        assert_eq!(
            (of(120, 150), hours(&json!(150))),
            ("1:1.3".into(), "3 min".into())
        );
        assert_eq!([4500, 5220].map(|s| hours(&json!(s))), ["1.3 h", "1.5 h"]);
        assert_eq!([of(0, 60), of(60, 0)], ["-", "-"]);
        let t = |a, b| time_json(Some((a, b)));
        let one = t(at(10, 2, 10), at(10, 7, 40));
        assert_eq!(from_to(&one), "02:10-07:40");
        assert_eq!(from_to(&t(at(10, 2, 10), at(10, 2, 10) + 40)), "02:10");
        assert_eq!(
            (&one["begins"], &one["ends"]),
            (&json!("2026-03-10 02:10"), &json!("2026-03-10 07:40"))
        );
        assert_eq!(
            from_to(&t(at(9, 22, 0), at(10, 2, 0))),
            "Mon 22:00 - Tue 02:00"
        );
        assert_eq!(from_to(&Value::Null), "-");
    }
}
