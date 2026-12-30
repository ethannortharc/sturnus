//! What is kept of when the agents were at work, in the sessions' record beside the plugin's other tables:
//!
//! - `us_work`: a row a stretch: agent, session, sub-agent's file ('' the session itself), from and to in whole
//!   milliseconds, and the folder it began in. Keyed by where it began, so that a file read again writes the same rows,
//!   and a stretch that goes on is the same row made longer.
//! - `us_work_files`: where each conversation file was read to, and how it stood there (`read::Mark`; in `back` what it
//!   left running and the quiet times since). Places of its own, not the tokens' (`us_files`): those stand where the
//!   tokens were read to.
//! - `us_there`: when a page of Sturnus was before the person (`docs/design/briefs/72-person-and-agents.md`): from and to
//!   in milliseconds, a row a stretch. Which page it was is not kept with it.
//!
//! And five of `us_meta`: `work_since`, the moment from which the record is whole (seconds): Claude Code takes a
//! conversation away `GONE_AFTER` days after its last line, so of the time before that, as reading began, there may
//! have been more, and of the time before the counts were cleared nothing is read; `work_at`, when a pass last ended;
//! `work_behind`, 1 while there is more to read than that pass did; `there_since`, from when `us_there` is kept; and
//! `there_off`, when since then the person had the plugin switched off: `[[from, to], …]`, in milliseconds.

use std::cmp::Reverse;
use std::collections::HashMap;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sturnus_store::Book;

use super::read::{Mark, PAUSE, Span, Turn};
use super::report::Time;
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
CREATE TABLE IF NOT EXISTS us_there (start INTEGER NOT NULL, stop INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS us_there_stop ON us_there (stop);
";

/// Milliseconds from one time a page was before the person to the next, at most, that are kept as one stretch: a page
/// knows the deck's clock, by which it tells its times, to a second or two.
const SAME: i64 = 2 * 1000;

/// Days after its last line Claude Code takes a conversation away, unless it is told otherwise.
pub const GONE_AFTER: f64 = 30.0;

/// Times the plugin was switched off that are kept, the latest (a page tells of no more than the last day).
const OFF_MOST: usize = 200;

/// The tables, made where they are not yet; NOW (seconds) is from when `us_there` is kept, the first time. OFF: when
/// the person last switched the plugin off, should they ever have: of the time from then until now nothing is kept,
/// unless a part was made after it already (it is known by when it began), or the counts were cleared since.
pub fn make_tables(book: &Book, now: f64, off: Option<f64>) -> anyhow::Result<()> {
    let ms = |s: f64| (s * 1000.0).round() as i64;
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        c.execute(
            "INSERT OR IGNORE INTO us_meta (key, value) VALUES ('there_since', ?)",
            [format!("{now}")],
        )?;
        let Some(from) = off.map(ms) else {
            return Ok(());
        };
        let (since, mut offs) = kept_from(c)?;
        if from > since && offs.iter().all(|x| x.0 != from) {
            offs.push((from, ms(now).max(from)));
            offs.sort_unstable();
            offs.drain(..offs.len().saturating_sub(OFF_MOST));
            text_put(c, "there_off", &serde_json::to_string(&offs)?)?;
        }
        Ok(())
    })
}

/// From when the times a page was before the person are kept, and when since then the plugin was switched off, in order
/// (milliseconds).
fn kept_from(c: &Connection) -> anyhow::Result<(i64, Vec<Time>)> {
    let of = |key: &str| {
        c.query_row("SELECT value FROM us_meta WHERE key = ?", [key], |r| {
            r.get::<_, String>(0)
        })
        .optional()
    };
    let since = of("there_since")?.and_then(|v| v.parse::<f64>().ok());
    let offs: Vec<Time> = of("there_off")?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    Ok((since.map_or(0, |s| (s * 1000.0).round() as i64), offs))
}

/// Through C, that a page was before the person in the times LIST (milliseconds): each makes the stretch it goes on from
/// longer, or is a new one. Nothing of before the counts were last cleared, nor of a time the plugin was switched off: a
/// tab left open counts on through both, and tells of it later. Nor does a stretch go over such a time.
pub fn there_in(c: &Connection, list: &[Time]) -> anyhow::Result<()> {
    if list.is_empty() {
        return Ok(());
    }
    let (since, mut offs) = kept_from(c)?;
    offs.push((i64::MAX, i64::MAX));
    let since = since.max(1);
    for &(start, stop) in list {
        // (what of it lies between one such time and the next: AFTER to OFF)
        let (mut from, mut after) = (start.max(since), since);
        for &(off, on) in &offs {
            let to = stop.min(off);
            if from < to {
                there_put(c, (from, to), (after, off))?;
            }
            (from, after) = (from.max(on), after.max(on));
        }
    }
    Ok(())
}

/// The stretch START to STOP put in: to one that lies in the time WITHIN and is no more than `SAME` away, or by itself.
fn there_put(c: &Connection, (start, stop): Time, within: Time) -> anyhow::Result<()> {
    let had: Option<i64> = c
        .query_row(
            "SELECT rowid FROM us_there WHERE stop >= ? AND start <= ? AND stop > ? AND start < ?
             ORDER BY stop DESC LIMIT 1",
            params![
                start.saturating_sub(SAME),
                stop.saturating_add(SAME),
                within.0,
                within.1
            ],
            |r| r.get(0),
        )
        .optional()?;
    match had {
        Some(row) => c.execute(
            "UPDATE us_there SET start = MIN(start, ?), stop = MAX(stop, ?) WHERE rowid = ?",
            params![start, stop, row],
        )?,
        None => c.execute(
            "INSERT INTO us_there (start, stop) VALUES (?, ?)",
            params![start, stop],
        )?,
    };
    Ok(())
}

/// The times a page was before the person that reach into FROM to TO (milliseconds).
pub fn there(book: &Book, from: i64, to: i64) -> anyhow::Result<Vec<(i64, i64)>> {
    book.read(|c| {
        let mut st = c.prepare("SELECT start, stop FROM us_there WHERE stop > ? AND start < ?")?;
        let rows = st
            .query_map(params![from, to], |r| {
                Ok((moment(r.get_ref(0)?), moment(r.get_ref(1)?)))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().filter(|t| 0 < t.0 && t.0 < t.1).collect())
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
            // (a day less than the files, which are looked for from a day earlier than the counts are kept)
            c.execute(
                "DELETE FROM us_there WHERE stop < ?",
                [before + 86_400_000],
            )?;
            c.execute(
                "DELETE FROM us_work_files WHERE mtime < ? AND size > 0",
                [files_before],
            )?;
        }
        Ok(())
    })
}

fn meta_put(c: &Connection, key: &str, v: f64) -> anyhow::Result<()> {
    text_put(c, key, &format!("{v}"))
}

fn text_put(c: &Connection, key: &str, v: &str) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO us_meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, v],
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

/// When the first stretch kept began, in milliseconds: an agent's at work, or the person's with a page before them (on
/// a day nobody worked they may have been there all the same).
pub fn first(book: &Book) -> anyhow::Result<Option<i64>> {
    book.read(|c| {
        let of = |table: &str| {
            c.query_row(
                &format!(
                    "SELECT start FROM {table} WHERE typeof(start) = 'integer' AND start > 0 ORDER BY start LIMIT 1"
                ),
                [],
                |r| r.get::<_, i64>(0),
            )
            .optional()
        };
        Ok(of("us_work")?.into_iter().chain(of("us_there")?).min())
    })
}

/// Through C the stretches taken away, the person's too, and the files' marks set to MARKS, all at their ends; the
/// record whole from SINCE (seconds) on, which is now.
pub fn clear_in(c: &Connection, marks: &[Mark], since: f64) -> anyhow::Result<()> {
    c.execute("DELETE FROM us_work", [])?;
    c.execute("DELETE FROM us_work_files", [])?;
    c.execute("DELETE FROM us_there", [])?;
    meta_put(c, "there_since", since)?;
    text_put(c, "there_off", "[]")?;
    meta_put(c, "work_since", since)?;
    meta_put(c, "work_at", since)?;
    meta_put(c, "work_behind", 0.0)?;
    put_marks(c, marks)
}
