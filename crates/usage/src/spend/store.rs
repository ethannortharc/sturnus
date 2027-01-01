//! What is kept of the agents' tokens, in the sessions' record beside the plugin's other tables:
//!
//! - `us_spend`: the counts, by day of the calendar, agent, folder, session, model, sub-agent's kind ('' the session itself), tier
//!   (`long` or '') and speed (`fast` or ''): requests, input not from the cache, cache writes (5 minutes, 1 hour),
//!   cache read, output, web searches.
//! - `us_files`: where each conversation file was read to (and which file it was: its device and inode), and what its
//!   lines said that later lines need.
//! - `us_ids`: the answers counted (Claude Code's: 64 bits of their id, with their day as `YYYYMMDD`), so that one seen
//!   again in another file is not counted again; dropped with their days.
//!
//! A count never passes `prices::MOST` and never becomes a REAL: each sum saturates in SQL as in Rust. Read back, a
//! count that is a REAL, below 0, past `MOST` or no number at all is taken as `MOST`, and a row whose names are no
//! text is passed over: one odd row never fails a report.

use std::collections::{HashMap, HashSet};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, params};
use sturnus_store::Book;

use super::read::{Key, Place};
use crate::prices::{MOST, Tokens};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS us_spend (day TEXT NOT NULL, agent TEXT NOT NULL, folder TEXT NOT NULL,
    session TEXT NOT NULL, model TEXT NOT NULL, sub TEXT NOT NULL DEFAULT '', tier TEXT NOT NULL DEFAULT '',
    speed TEXT NOT NULL DEFAULT '', requests INTEGER NOT NULL DEFAULT 0, uncached INTEGER NOT NULL DEFAULT 0,
    write_5m INTEGER NOT NULL DEFAULT 0, write_1h INTEGER NOT NULL DEFAULT 0, cache_read INTEGER NOT NULL DEFAULT 0,
    output INTEGER NOT NULL DEFAULT 0, searches INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, agent, folder, session, model, sub, tier, speed));
CREATE TABLE IF NOT EXISTS us_files (path TEXT PRIMARY KEY, agent TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0,
    mtime REAL NOT NULL DEFAULT 0, place INTEGER NOT NULL DEFAULT 0, session TEXT NOT NULL DEFAULT '',
    folder TEXT NOT NULL DEFAULT '', sub TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
    speed TEXT NOT NULL DEFAULT '', total TEXT NOT NULL DEFAULT '', begun INTEGER NOT NULL DEFAULT 0,
    dev INTEGER NOT NULL DEFAULT 0, ino INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS us_ids (h INTEGER PRIMARY KEY, day INTEGER NOT NULL);
";

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        // (a table made before files were told apart by their device and inode: the two columns added)
        let mut have = HashSet::new();
        {
            let mut st = c.prepare("PRAGMA table_info(us_files)")?;
            for name in st.query_map([], |r| r.get::<_, String>(1))? {
                have.insert(name?);
            }
        }
        for col in ["dev", "ino"] {
            if !have.contains(col) {
                c.execute_batch(&format!(
                    "ALTER TABLE us_files ADD COLUMN {col} INTEGER NOT NULL DEFAULT 0"
                ))?;
            }
        }
        Ok(())
    })
}

/// A count as it is read back: a whole number of 0 to `MOST`; anything else (a REAL, one below 0 or past `MOST`, no
/// number) is `MOST`.
fn count(v: ValueRef) -> i64 {
    match v {
        ValueRef::Integer(i) if (0..=MOST).contains(&i) => i,
        _ => MOST,
    }
}

/// A whole number as a file's place is read back: one of 0 or more, else 0.
pub(crate) fn place_of(v: ValueRef) -> u64 {
    match v {
        ValueRef::Integer(i) if i >= 0 => i as u64,
        _ => 0,
    }
}

/// A device's or an inode's number as it is kept and read back: its 64 bits as they are (a file system may use them
/// all; cut to what a signed column holds, the number read back would never be the file's again, and the file would
/// be taken for another at every pass). Anything that is no whole number reads as 0, "not known".
pub(crate) fn bits_in(n: u64) -> i64 {
    i64::from_ne_bytes(n.to_ne_bytes())
}
pub(crate) fn bits_of(v: ValueRef) -> u64 {
    match v {
        ValueRef::Integer(i) => u64::from_ne_bytes(i.to_ne_bytes()),
        _ => 0,
    }
}

/// Text as a name is read back, or None.
pub(crate) fn text(v: ValueRef) -> Option<String> {
    match v {
        ValueRef::Text(t) => std::str::from_utf8(t).ok().map(str::to_string),
        _ => None,
    }
}

/// A count as it is written: between 0 and `MOST`.
fn bound(n: i64) -> i64 {
    n.clamp(0, MOST)
}

/// A day `YYYY-MM-DD` as `us_ids` keeps it.
pub fn day_number(day: &str) -> i64 {
    day.replace('-', "").parse().unwrap_or(0)
}

/// Every file's place, by its path.
pub fn places(book: &Book) -> anyhow::Result<HashMap<String, Place>> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT path, agent, size, mtime, place, session, folder, sub, model, speed, total, begun, dev, ino
             FROM us_files",
        )?;
        // (a row that is not as it is written is passed over: its file is read anew)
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
                Ok(Some(Place {
                    path,
                    agent,
                    size: place_of(r.get_ref(2)?),
                    mtime,
                    at: place_of(r.get_ref(4)?),
                    dev: bits_of(r.get_ref(12)?),
                    ino: bits_of(r.get_ref(13)?),
                    session: t(5)?.unwrap_or_default(),
                    folder: t(6)?.unwrap_or_default(),
                    sub: t(7)?.unwrap_or_default(),
                    model: t(8)?.unwrap_or_default(),
                    speed: t(9)?.unwrap_or_default(),
                    total: t(10)?.and_then(|t| serde_json::from_str::<[i64; 6]>(&t).ok()),
                    begun: place_of(r.get_ref(11)?) != 0,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .flatten()
            .map(|p| (p.path.clone(), p))
            .collect())
    })
}

/// Which of IDS are kept already.
pub fn known_ids(book: &Book, ids: &[i64]) -> anyhow::Result<HashSet<i64>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    book.read(|c| {
        let mut st = c.prepare("SELECT 1 FROM us_ids WHERE h = ?")?;
        let mut out = HashSet::new();
        for h in ids {
            if st.exists([h])? {
                out.insert(*h);
            }
        }
        Ok(out)
    })
}

/// What a pass found, written in one step: ROWS added to the counts, IDS kept, PLACES put in place of what was kept
/// of them, GONE taken away; and, when DROP names a first day kept, every count, id and file of before it (FILES_BEFORE:
/// a file last written before then) dropped.
pub fn write(
    book: &Book,
    rows: &HashMap<Key, Tokens>,
    ids: &[(i64, i64)],
    places: &[Place],
    gone: &[String],
    drop: Option<(&str, f64)>,
) -> anyhow::Result<()> {
    book.tx(|c| write_in(c, rows, ids, places, gone, drop))
}

fn write_in(
    c: &Connection,
    rows: &HashMap<Key, Tokens>,
    ids: &[(i64, i64)],
    places: &[Place],
    gone: &[String],
    drop: Option<(&str, f64)>,
) -> anyhow::Result<()> {
    {
        // (each sum saturates at MOST: what is kept never passes it and never becomes a REAL; one kept that is not a
        // whole number of 0 to MOST is taken as MOST, as it is read back)
        let sums = COUNTS
            .iter()
            .map(|c| {
                format!(
                    "{c} = CASE WHEN typeof({c}) <> 'integer' OR {c} < 0 OR {c} > {MOST} - excluded.{c} \
                     THEN {MOST} ELSE {c} + excluded.{c} END"
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut add = c.prepare(&format!(
            "INSERT INTO us_spend (day, agent, folder, session, model, sub, tier, speed, {}) VALUES
             (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (day, agent, folder, session, model, sub, tier, speed) DO UPDATE SET {sums}",
            COUNTS.join(", ")
        ))?;
        for (k, t) in rows {
            add.execute(params![
                k.day,
                k.agent,
                k.folder,
                k.session,
                k.model,
                k.sub,
                k.tier,
                k.speed,
                bound(t.requests),
                bound(t.input),
                bound(t.write_5m),
                bound(t.write_1h),
                bound(t.read),
                bound(t.output),
                bound(t.searches)
            ])?;
        }
        let mut keep = c.prepare("INSERT OR IGNORE INTO us_ids (h, day) VALUES (?, ?)")?;
        for (h, day) in ids {
            keep.execute(params![h, day])?;
        }
        let mut put = c.prepare(
            "INSERT OR REPLACE INTO us_files (path, agent, size, mtime, place, session, folder, sub, model, speed,
             total, begun, dev, ino) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )?;
        for p in places {
            let total = p
                .total
                .map(|t| serde_json::to_string(&t).unwrap_or_default())
                .unwrap_or_default();
            put.execute(params![
                p.path,
                p.agent,
                p.size.min(i64::MAX as u64) as i64,
                p.mtime,
                p.at.min(i64::MAX as u64) as i64,
                p.session,
                p.folder,
                p.sub,
                p.model,
                p.speed,
                total,
                p.begun as i64,
                bits_in(p.dev),
                bits_in(p.ino)
            ])?;
        }
        let mut away = c.prepare("DELETE FROM us_files WHERE path = ?")?;
        for g in gone {
            away.execute([g])?;
        }
        if let Some((day, files_before)) = drop {
            c.execute("DELETE FROM us_spend WHERE day < ?", [day])?;
            c.execute("DELETE FROM us_ids WHERE day < ?", [day_number(day)])?;
            c.execute(
                "DELETE FROM us_files WHERE mtime < ? AND size > 0",
                [files_before],
            )?;
        }
    }
    Ok(())
}

/// The counts' columns, in the order a row holds them.
const COUNTS: [&str; 7] = [
    "requests",
    "uncached",
    "write_5m",
    "write_1h",
    "cache_read",
    "output",
    "searches",
];

/// The counts of the days FROM to TO as read back: each its key and its tokens. A count that is not a whole number of
/// 0 to `MOST` is taken as `MOST`; a row whose names are no text is passed over.
pub fn since(book: &Book, from: &str, to: &str) -> anyhow::Result<Vec<(Key, Tokens)>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT day, agent, folder, session, model, sub, tier, speed, {} FROM us_spend
             WHERE day >= ? AND day <= ?",
            COUNTS.join(", ")
        ))?;
        let rows = st
            .query_map(params![from, to], |r| {
                let mut names = Vec::with_capacity(8);
                for i in 0..8 {
                    match text(r.get_ref(i)?) {
                        Some(t) => names.push(t),
                        None => return Ok(None),
                    }
                }
                let n = |i: usize| r.get_ref(i).map(count);
                let t = Tokens {
                    requests: n(8)?,
                    input: n(9)?,
                    write_5m: n(10)?,
                    write_1h: n(11)?,
                    read: n(12)?,
                    output: n(13)?,
                    searches: n(14)?,
                };
                let mut names = names.into_iter();
                let mut next = || names.next().unwrap_or_default();
                Ok(Some((
                    Key {
                        day: next(),
                        agent: next(),
                        folder: next(),
                        session: next(),
                        model: next(),
                        sub: next(),
                        tier: next(),
                        speed: next(),
                    },
                    t,
                )))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().flatten().collect())
    })
}

/// The first day any tokens were counted on.
pub fn first_day(book: &Book) -> anyhow::Result<Option<String>> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT MIN(day) FROM us_spend WHERE typeof(day) = 'text'",
            [],
            |r| r.get_ref(0).map(text),
        )?)
    })
}

/// Through C the counts and the ids taken away, and the files' places set to PLACES (each at its end).
pub fn clear_in(c: &Connection, places: &[Place]) -> anyhow::Result<()> {
    c.execute("DELETE FROM us_spend", [])?;
    c.execute("DELETE FROM us_ids", [])?;
    c.execute("DELETE FROM us_files", [])?;
    write_in(c, &HashMap::new(), &[], places, &[], None)
}
