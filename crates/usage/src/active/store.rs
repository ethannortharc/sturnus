//! What is kept of when the agents were at work, in the sessions' record beside the plugin's other tables:
//!
//! - `us_work`: a row a stretch: agent, session, sub-agent's file ('' the session itself), from and to in whole
//!   milliseconds, and the folder it began in. Keyed by where it began, so that a file read again writes the same rows,
//!   and a stretch that goes on is the same row made longer.
//! - `us_work_files`: where each conversation file was read to, and how it stood there (`read::Mark`; in `back` what it
//!   left running and the quiet times since). Places of its own, not the tokens' (`us_files`): those stand where the
//!   tokens were read to.
//!
//! And three of `us_meta`: `work_since`, the moment from which the record is whole (seconds): Claude Code takes a
//! conversation away `GONE_AFTER` days after its last line, so of the time before that, as reading began, there may
//! have been more, and of the time before the counts were cleared nothing is read; `work_at`, when a pass last ended;
//! and `work_behind`, 1 while there is more to read than that pass did.

use std::cmp::Reverse;
use std::collections::HashMap;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sturnus_store::Book;

use super::read::{Mark, PAUSE, Span, Turn};
use crate::spend::read::Place;
use crate::spend::store::{bits_in, bits_of, place_of, text};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS us_work (agent TEXT NOT NULL, session TEXT NOT NULL, sub TEXT NOT NULL DEFAULT '',
    start INTEGER NOT NULL, stop INTEGER NOT NULL, folder TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (agent, session, sub, start));
CREATE INDEX IF NOT EXISTS us_work_stop ON us_work (stop);
CREATE INDEX IF NOT EXISTS us_work_start ON us_work (start);
CREATE TABLE IF NOT EXISTS us_work_files (path TEXT PRIMARY KEY, agent TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0,
    mtime REAL NOT NULL DEFAULT 0, place INTEGER NOT NULL DEFAULT 0, dev INTEGER NOT NULL DEFAULT 0,
    ino INTEGER NOT NULL DEFAULT 0, session TEXT NOT NULL DEFAULT '', folder TEXT NOT NULL DEFAULT '',
    sub TEXT NOT NULL DEFAULT '', begun INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL DEFAULT 0,
    turn INTEGER NOT NULL DEFAULT 0, start INTEGER NOT NULL DEFAULT 0, start_session TEXT NOT NULL DEFAULT '',
    start_folder TEXT NOT NULL DEFAULT '', ask TEXT NOT NULL DEFAULT '', back TEXT NOT NULL DEFAULT '');
";

/// Days after its last line Claude Code takes a conversation away, unless it is told otherwise.
pub const GONE_AFTER: f64 = 30.0;

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// A moment as it is read back: a whole number of 0 or more.
fn moment(v: ValueRef) -> i64 {
    match v {
        ValueRef::Integer(i) if i >= 0 => i,
        _ => 0,
    }
}

/// What a file left running, and its quiet times since, as they are kept: '' when there is nothing.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Back {
    runs: Vec<(String, i64)>,
    idle: Vec<(i64, i64)>,
}

impl Back {
    fn text(m: &Mark) -> String {
        if m.runs.is_empty() {
            return String::new();
        }
        let b = Back {
            runs: m.runs.clone(),
            idle: m.idle.clone(),
        };
        serde_json::to_string(&b).unwrap_or_default()
    }

    /// (one that is not as it is written: as if nothing ran)
    fn of(text: Option<String>) -> Back {
        let mut b: Back = text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        b.runs.retain(|r| r.1 > 0);
        b.idle.retain(|t| 0 < t.0 && t.0 < t.1);
        b
    }
}

/// How each file was left, by its path.
pub fn marks(book: &Book) -> anyhow::Result<HashMap<String, Mark>> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT path, agent, size, mtime, place, dev, ino, session, folder, sub, begun, last, turn, start,
             start_session, start_folder, ask, back FROM us_work_files",
        )?;
        // (a row that is not as it is written is passed over: its file is read anew, into the same stretches)
        let rows = st
            .query_map([], |r| {
                let t = |i: usize| r.get_ref(i).map(text);
                let (Some(path), Some(agent)) = (t(0)?, t(1)?) else {
                    return Ok(None);
                };
                let mtime = match r.get_ref(3)? {
                    ValueRef::Real(f) if f.is_finite() => f,
                    ValueRef::Integer(i) => i as f64,
                    _ => 0.0,
                };
                let back = Back::of(t(17)?);
                Ok(Some(Mark {
                    place: Place {
                        path,
                        agent,
                        size: place_of(r.get_ref(2)?),
                        mtime,
                        at: place_of(r.get_ref(4)?),
                        dev: bits_of(r.get_ref(5)?),
                        ino: bits_of(r.get_ref(6)?),
                        session: t(7)?.unwrap_or_default(),
                        folder: t(8)?.unwrap_or_default(),
                        sub: t(9)?.unwrap_or_default(),
                        begun: place_of(r.get_ref(10)?) != 0,
                        ..Place::default()
                    },
                    last: moment(r.get_ref(11)?),
                    turn: match r.get_ref(12)? {
                        ValueRef::Integer(1) => Turn::On,
                        ValueRef::Integer(2) => Turn::Waits,
                        _ => Turn::Off,
                    },
                    start: moment(r.get_ref(13)?),
                    session: t(14)?.unwrap_or_default(),
                    folder: t(15)?.unwrap_or_default(),
                    ask: t(16)?.unwrap_or_default(),
                    runs: back.runs,
                    idle: back.idle,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .flatten()
            .map(|m| (m.place.path.clone(), m))
            .collect())
    })
}

/// What a pass writes: the stretches it read, how it left the files it read, the files that are gone; when days are to
/// be dropped, the moment before which stretches go (milliseconds) and before which a file last written goes (seconds);
/// from when on it counted (seconds), when it ended, and whether it left something unread.
pub struct Pass<'a> {
    pub spans: &'a [Span],
    pub marks: &'a [Mark],
    pub gone: &'a [String],
    pub drop: Option<(i64, f64)>,
    pub from: f64,
    pub at: f64,
    pub behind: bool,
}

/// P written, in one step.
pub fn write(book: &Book, p: &Pass) -> anyhow::Result<()> {
    book.tx(|c| {
        // (from when the record is whole: as the first pass finds it; anew after so long without a pass that
        // conversations may have come and gone unread)
        let whole = |k: &str| -> anyhow::Result<Option<f64>> {
            let v: Option<String> = c
                .query_row("SELECT value FROM us_meta WHERE key = ?", [k], |r| r.get(0))
                .optional()?;
            Ok(v.and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite()))
        };
        let days = GONE_AFTER * 86400.0;
        if whole("work_since")?.is_none() || whole("work_at")?.is_some_and(|was| p.at - was > days)
        {
            meta_put(c, "work_since", p.from.max(p.at - days))?;
        }
        meta_put(c, "work_at", p.at)?;
        meta_put(c, "work_behind", if p.behind { 1.0 } else { 0.0 })?;
        let mut add = c.prepare(
            "INSERT INTO us_work (agent, session, sub, start, stop, folder) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (agent, session, sub, start) DO UPDATE SET stop = MAX(stop, excluded.stop)",
        )?;
        for s in p.spans {
            add.execute(params![s.agent, s.session, s.sub, s.start, s.stop, s.folder])?;
        }
        put_marks(c, p.marks)?;
        let mut away = c.prepare("DELETE FROM us_work_files WHERE path = ?")?;
        for g in p.gone {
            away.execute([g])?;
        }
        if let Some((before, files_before)) = p.drop {
            c.execute("DELETE FROM us_work WHERE stop < ?", [before])?;
            c.execute(
                "DELETE FROM us_work_files WHERE mtime < ? AND size > 0",
                [files_before],
            )?;
        }
        Ok(())
    })
}

fn meta_put(c: &Connection, key: &str, v: f64) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO us_meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, format!("{v}")],
    )?;
    Ok(())
}

fn put_marks(c: &Connection, marks: &[Mark]) -> anyhow::Result<()> {
    let mut put = c.prepare(
        "INSERT OR REPLACE INTO us_work_files (path, agent, size, mtime, place, dev, ino, session, folder, sub, begun,
         last, turn, start, start_session, start_folder, ask, back)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )?;
    for m in marks {
        let p = &m.place;
        put.execute(params![
            p.path,
            p.agent,
            p.size.min(i64::MAX as u64) as i64,
            p.mtime,
            p.at.min(i64::MAX as u64) as i64,
            bits_in(p.dev),
            bits_in(p.ino),
            p.session,
            p.folder,
            p.sub,
            p.begun as i64,
            m.last,
            match m.turn {
                Turn::Off => 0,
                Turn::On => 1,
                Turn::Waits => 2,
            },
            m.start,
            m.session,
            m.folder,
            m.ask,
            Back::text(m),
        ])?;
    }
    Ok(())
}

/// The stretches that reach into FROM to TO (milliseconds). A row that is not as it is written is passed over.
pub fn within(book: &Book, from: i64, to: i64) -> anyhow::Result<Vec<Span>> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT agent, session, sub, start, stop, folder FROM us_work WHERE stop > ? AND start < ?",
        )?;
        let rows = st
            .query_map(params![from, to], |r| {
                let t = |i: usize| r.get_ref(i).map(text);
                let (Some(agent), Some(session), Some(sub)) = (t(0)?, t(1)?, t(2)?) else {
                    return Ok(None);
                };
                let (start, stop) = (moment(r.get_ref(3)?), moment(r.get_ref(4)?));
                Ok((0 < start && start < stop).then_some(Span {
                    agent,
                    session,
                    sub,
                    folder: t(5)?.unwrap_or_default(),
                    start,
                    stop,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().flatten().collect())
    })
}

/// What is at work at NOW (milliseconds) and in no file yet: the time since the last line of each file whose turn goes
/// on (a command that runs, an answer being thought about), and the quiet times of one that waits for what it left
/// running. What comes next may say otherwise: it is given, not kept.
pub fn going(book: &Book, now: i64) -> anyhow::Result<Vec<Span>> {
    // (of two files with the lines of one session, a copy and what went on: the one that knows more: a later line, or
    // that something it left running has ended, which has no moment of its own)
    let knows = |m: &Mark| (m.last, Reverse(m.runs.len()), m.place.path.clone());
    let mut newest: HashMap<(String, String, String), Mark> = HashMap::new();
    for m in marks(book)?.into_values() {
        let p = &m.place;
        let of = if p.session.is_empty() {
            &p.path
        } else {
            &p.session
        };
        let key = (p.agent.clone(), of.clone(), super::read::sub_name(p));
        if newest.get(&key).is_none_or(|had| knows(had) < knows(&m)) {
            newest.insert(key, m);
        }
    }
    let mut out = Vec::new();
    for m in newest.into_values() {
        let mut times = m.waits_for(now);
        if m.turn == Turn::On && m.last > 0 && (1..=PAUSE).contains(&(now - m.last)) {
            times.push((m.last, now));
        }
        if times.is_empty() {
            continue;
        }
        let own = |a: &str, b: &str| if a.is_empty() { b } else { a }.to_string();
        let sub = super::read::sub_name(&m.place);
        let session = own(&own(&m.session, &m.place.session), &sub);
        out.extend(times.into_iter().map(|(start, stop)| Span {
            agent: m.place.agent.clone(),
            session: session.clone(),
            sub: sub.clone(),
            folder: own(&m.folder, &m.place.folder),
            start,
            stop,
        }));
    }
    Ok(out)
}

/// When the first stretch kept began, in milliseconds.
pub fn first(book: &Book) -> anyhow::Result<Option<i64>> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT start FROM us_work WHERE typeof(start) = 'integer' AND start > 0 ORDER BY start LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
    })
}

/// Through C the stretches taken away, and the files' marks set to MARKS, all at their ends; the record whole from
/// SINCE (seconds) on, which is now.
pub fn clear_in(c: &Connection, marks: &[Mark], since: f64) -> anyhow::Result<()> {
    c.execute("DELETE FROM us_work", [])?;
    c.execute("DELETE FROM us_work_files", [])?;
    meta_put(c, "work_since", since)?;
    meta_put(c, "work_at", since)?;
    meta_put(c, "work_behind", 0.0)?;
    put_marks(c, marks)
}
