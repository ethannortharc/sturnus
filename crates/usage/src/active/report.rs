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
//! **While the files are still being read** for the first time (`read.behind`), hours are missing: the figures there
//! are are given and said to grow, but nothing is told from them of what is usual, or of what will be left.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use sturnus_base::py;

use super::read::{PAUSE, Span};
use super::{ms, store};
use crate::Usage;
use crate::spend::report::{Project, bytes_short, clean, key_text};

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
const PROJECTS_MOST: usize = 40;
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
                .filter(|a| ["claude", "codex"].contains(a))
                .unwrap_or("")
                .to_string(),
            of: of.unwrap_or("").chars().take(10).collect(),
        }
    }
}

/// Time from one moment to another (milliseconds).
type Time = (i64, i64);

/// V in order, those no further than GAP apart made one.
fn joined(mut v: Vec<Time>, gap: i64) -> Vec<Time> {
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
fn within(v: &[Time], a: i64, b: i64) -> Vec<Time> {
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
    from: i64,
    to: i64,
    since: i64,
    until: i64,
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
    Period {
        key: format!("{:04}-{:02}-{:02}", noon.year, noon.mon, noon.mday),
        from,
        to,
        since: from.max(since).min(to),
        until: to.min(seen).max(from),
    }
}

/// A cell of a strip: how much of it has passed, how much of that somebody was at work, and the sessions' time added
/// up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Cell {
    passed: i64,
    work: i64,
    all: i64,
}

#[derive(Debug, Default)]
struct Figures {
    covered: i64,
    total: i64,
    most: i64,
    longest: Option<Time>,
    free: Option<Time>,
    cells: Vec<Cell>,
}

/// The figures of P out of STEPS; its strip by the quarter hours of the day, or the hours of the week.
fn figures(steps: &[(i64, i64, i64)], p: &Period, by: By) -> Figures {
    let (a, b) = (p.since, p.until);
    let inside: Vec<(i64, i64, i64)> = steps[steps.partition_point(|s| s.1 <= a)..]
        .iter()
        .take_while(|s| s.0 < b)
        .map(|s| (s.0.max(a), s.1.min(b), s.2))
        .collect();
    let times: Vec<Time> = inside.iter().map(|s| (s.0, s.1)).collect();
    // (what lies between the times at work, before the first of them and after the last)
    let mut free = Vec::new();
    let mut from = a;
    for (x, y) in joined(times.clone(), 0) {
        if x > from {
            free.push((from, x));
        }
        from = y;
    }
    if b > from {
        free.push((from, b));
    }
    let mut cells = vec![
        Cell::default();
        match by {
            By::Day => 96,
            By::Week => 168,
        }
    ];
    let (mut q, mut j) = (p.from, 0);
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
        }
        q += QUARTER;
    }
    Figures {
        covered: sum(&times),
        total: inside.iter().map(|s| (s.1 - s.0) * s.2).sum(),
        most: inside.iter().map(|s| s.2).max().unwrap_or(0),
        longest: longest(&joined(times, BRIDGE)),
        free: longest(&free),
        cells,
    }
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
    /// the record may have gone on from one conversation in another: each has its own words.)
    fn said(&self, a: i64, b: i64) -> Vec<(i64, (String, String))> {
        self.book
            .read(|c| {
                // (a record without the deck's matters has no such table: nothing said)
                let Ok(mut st) = c.prepare(
                    "SELECT w.at, s.kind, s.conv FROM went w JOIN segs s ON s.kept = w.kept AND s.n = w.seg
                     WHERE w.at >= ? AND w.at < ?",
                ) else {
                    return Ok(Vec::new());
                };
                let rows = st
                    .query_map([a as f64 / 1000.0, b as f64 / 1000.0], |r| {
                        Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                    })?
                    .filter_map(Result::ok)
                    .map(|(at, kind, conv)| (ms(at), (kind, conv)))
                    .collect();
                Ok(rows)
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
        let first = store::first(&self.book)?;
        let kinds = |by: By, n: i32| period(by, now, n, since, seen);
        let given = match ask.by {
            By::Day => DAYS,
            By::Week => WEEKS,
        } as i32;
        let mut periods: Vec<Period> = (0..given).map(|n| kinds(ask.by, n)).collect();
        // (none that ended before the first thing there is, or before the record is whole; the one going on always)
        let begins = first.unwrap_or(seen).max(since);
        let whole = periods.iter().skip(1).take_while(|p| p.to > begins).count() + 1;
        periods.truncate(whole);

        let oldest = kinds(By::Day, USUAL_DAYS as i32)
            .from
            .min(periods.last().map_or(seen, |p| p.from));
        let mut spans = store::within(&self.book, oldest, ms(now))?;
        spans.extend(store::going(&self.book, seen)?);
        let mut sessions = by_session(spans, since);
        // (each agent's hours in the rows: which there are to choose from)
        let (from, to) = (periods.last().map_or(seen, |p| p.since), seen);
        let mut agents: BTreeMap<String, i64> = BTreeMap::new();
        for ((agent, _), w) in &sessions {
            *agents.entry(agent.clone()).or_default() += sum(&within(&w.all, from, to));
        }
        let mut agents: Vec<(String, i64)> = agents.into_iter().filter(|a| a.1 > 0).collect();
        agents.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let limits = self.pace(now, &sessions, (!behind).then_some(since), &ask.agent);
        if !ask.agent.is_empty() {
            sessions.retain(|k, _| k.0 == ask.agent);
        }
        let steps = steps(sessions.values());
        let mut said = self.said(from, ms(now));
        said.retain(|s| ask.agent.is_empty() || s.1.0 == ask.agent);

        let rows: Vec<Value> = periods
            .iter()
            .map(|p| {
                let f = figures(&steps, p, ask.by);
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
                    "words": said.iter().filter(|s| (p.since..p.to).contains(&s.0)).count(),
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
        // (the stretch that goes on now, whole: not cut at midnight; none where the files were not looked at of late)
        let until = steps.iter().map(|s| (s.0, s.1.min(seen)));
        let run = joined(until.filter(|t| t.0 < t.1).collect(), BRIDGE)
            .pop()
            .filter(|r| r.1 >= seen - BRIDGE && ms(now) - seen <= PAUSE);
        // (which hours are free is said of all agents together: of one alone nearly every hour is)
        let usual = if ask.agent.is_empty() && !behind {
            usual(&steps, now, since.max(first.unwrap_or(seen)), seen)
        } else {
            Value::Null
        };
        Ok(json!({
            "ok": true, "by": by, "agent": ask.agent,
            "now": secs(ms(now)), "clock": by_clock(ms(now)), "seen": secs(seen), "since": secs(since),
            "read": read,
            "agents": agents.iter().map(|(a, t)| json!({"agent": clean(a), "secs": secs(*t)})).collect::<Vec<_>>(),
            "rows": rows,
            "open": self.where_to(&sessions, open, &said),
            "run": time_json(run),
            "usual": usual,
            "limits": limits,
        }))
    }

    /// Where the hours of P went: by project, the most first, each with its sessions. A session's project is the one
    /// the deck's list has it under; one the deck does not know, or that is on no project, is under its folder's.
    fn where_to(
        &self,
        sessions: &BTreeMap<(String, String), Worked>,
        p: &Period,
        said: &[(i64, (String, String))],
    ) -> Value {
        let mut order: Vec<(&(String, String), i64)> = sessions
            .iter()
            .map(|(k, w)| (k, sum(&within(&w.all, p.since, p.until))))
            .filter(|s| s.1 > 0)
            .collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let keys: Vec<(String, String)> = order.iter().map(|s| s.0.clone()).collect();
        let names = self.session_names(&keys);
        let mut words: HashMap<&(String, String), usize> = HashMap::new();
        for (at, conversation) in said {
            if (p.since..p.to).contains(at) {
                *words.entry(conversation).or_default() += 1;
            }
        }
        let matters = self.matters.get();
        let rec = matters.as_ref().map(|m| m.record());
        let mrows = rec.as_ref().and_then(|r| r.rows().ok());
        let listed = rec
            .as_ref()
            .and_then(|r| r.of_sessions().ok())
            .unwrap_or_default();
        let mut folders: HashMap<&str, Project> = HashMap::new();
        #[derive(Default)]
        struct Part {
            secs: i64,
            words: usize,
            sessions: usize,
            list: Vec<Value>,
        }
        let mut projects: Vec<(Project, Part)> = Vec::new();
        for (i, (key, time)) in order.iter().enumerate() {
            let w = &sessions[*key];
            let folder = w.folder(p.since, p.until);
            let (kept, name) = names.get(*key).cloned().unwrap_or_default();
            let project = match listed.get(&kept) {
                Some(m) => {
                    let id = py::text(&m["id"]);
                    Project {
                        key: id.clone(),
                        name: clean(&py::text(&m["title"])),
                        matter: Some(id),
                    }
                }
                None => folders
                    .entry(folder)
                    .or_insert_with(|| self.project_of(rec.as_deref(), mrows.as_ref(), folder))
                    .clone(),
            };
            let at = projects
                .iter()
                .position(|x| x.0.key == project.key)
                .unwrap_or_else(|| {
                    projects.push((project, Part::default()));
                    projects.len() - 1
                });
            let part = &mut projects[at].1;
            let said = words.get(*key).copied().unwrap_or(0);
            part.secs += time;
            part.words += said;
            part.sessions += 1;
            if i < SESSIONS_MOST {
                let run = longest(&joined(within(&w.all, p.since, p.until), BRIDGE));
                let subs: i64 = w
                    .subs
                    .values()
                    .map(|v| sum(&within(v, p.since, p.until)))
                    .sum();
                part.list.push(json!({
                    "agent": clean(&key.0), "id": clean(&key.1), "kept": kept, "name": name,
                    "secs": secs(*time), "longest": time_json(run), "subs": secs(subs), "words": said,
                }));
            }
        }
        projects.sort_by(|a, b| b.1.secs.cmp(&a.1.secs).then(a.0.key.cmp(&b.0.key)));
        let rest = projects.split_off(projects.len().min(PROJECTS_MOST));
        json!({
            "key": p.key,
            "projects": projects.iter().map(|(x, part)| json!({
                "key": key_text(&x.key), "name": x.name, "matter": x.matter, "secs": secs(part.secs),
                "words": part.words, "sessions": part.sessions, "list": part.list,
            })).collect::<Vec<_>>(),
            "rest": {"projects": rest.len(), "secs": secs(rest.iter().map(|x| x.1.secs).sum())},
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
/// somebody is at work and nobody is, how much of each hour of the day, and the hours that are usually free. Null
/// while there are fewer than `USUAL_LEAST` days.
fn usual(steps: &[(i64, i64, i64)], now: f64, begins: i64, seen: i64) -> Value {
    let mut hours = [Cell::default(); 24];
    let (mut days, mut covered, mut passed) = (0, 0, 0);
    for n in 1..=USUAL_DAYS as i32 {
        let p = period(By::Day, now, n, 0, seen);
        // (the day it all began in is no whole day, nor is one the files were last looked at in)
        if p.from < begins {
            break;
        }
        if p.until < p.to {
            continue;
        }
        let f = figures(steps, &p, By::Day);
        days += 1;
        covered += f.covered;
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
        "hours": share.map(hundredths), "ranges": free_hours(&share),
    })
}

// ---------- as plain text ----------

/// Hours short: `45 min`, `9.4 h`, `120 h`.
fn hours(v: &Value) -> String {
    let s = v.as_f64().unwrap_or(0.0);
    if s < 3570.0 {
        format!("{:.0} min", s / 60.0)
    } else if s < 99.95 * 3600.0 {
        format!("{:.1} h", s / 3600.0)
    } else {
        format!("{:.0} h", s / 3600.0)
    }
}

const WDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// A moment by the clock: `Fri 07:49`.
fn clock(t: f64) -> String {
    let lt = py::localtime(t);
    let day = WDAYS[(lt.wday.rem_euclid(7)) as usize];
    format!("{day} {:02}:{:02}", lt.hour, lt.min)
}

/// From and to: `02:10-07:40`, with the days when they are not of one.
fn from_to(v: &Value) -> String {
    let (Some(a), Some(b)) = (v["from"].as_f64(), v["to"].as_f64()) else {
        return "-".into();
    };
    let (x, y) = (clock(a), clock(b));
    if x[..3] == y[..3] && b - a < 86400.0 {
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
        "By {}{whose} (index, at work, in all, at once on average / at most, longest stretch, the person's words):",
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
            "  {} {}  {:>3}  {:>7}  {:>7}  {together:>4.1} / {:<2}  {run}  {}",
            s(&x["key"]),
            &clock(x["from"].as_f64().unwrap_or(0.0) + 43200.0)[..3],
            index(&x),
            hours(&x["covered"]),
            hours(&x["total"]),
            n(&x["most"]),
            n(&x["words"]),
        ));
    }
    let open = &r["open"];
    out.push(String::new());
    out.push(format!(
        "Where the hours of {} went, by project (in all, sessions; under each its sessions):",
        s(&open["key"])
    ));
    let projects = list(&open["projects"]);
    if projects.is_empty() {
        out.push("  (nobody at work)".into());
    }
    let mut foot = Vec::new();
    if n(&open["rest"]["projects"]) > 0 {
        foot.push(format!(
            "  {:>7}  in {} more projects",
            hours(&open["rest"]["secs"]),
            n(&open["rest"]["projects"])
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
            "  {:>7}  {:>2}  {}",
            hours(&x["secs"]),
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
            lines.push(format!("      {:>7}  {who}{subs}", hours(&y["secs"])));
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
        let f = figures(&steps([&a, &b].into_iter()), &p, By::Day);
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
        let g = figures(&steps([&a, &b].into_iter()), &late, By::Day);
        assert_eq!(g.longest, Some((at(10, 9, 0), at(10, 11, 0))));
        assert_eq!(g.free, Some((at(10, 3, 0), at(10, 9, 0))));
        assert_eq!((g.cells[11].passed, g.cells[12].passed), (0, QUARTER));
        // (the same by the hours of its week: Monday 22:00 is its 23rd)
        let w = figures(
            &steps([&a, &b].into_iter()),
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
        let t = |a, b| time_json(Some((a, b)));
        let one = t(at(10, 2, 10), at(10, 7, 40));
        assert_eq!(from_to(&one), "02:10-07:40");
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
