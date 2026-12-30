//! The record of what was used, in the sessions' record (one table, `us_counts`): by the person's day, the kind
//! (`view`, `action`, `amail`, `bot`), the name and the kind of device (`wide`, `phone`; '' where there is none), how
//! many times and how many seconds. A day's rows are added to as the day goes; the bot's are counted anew from the
//! record of what was said to it. Days older than `KEEP_DAYS` are dropped, and no day keeps more than `NAMES_A_DAY`
//! different names. Beside it, `us_meta`: when the counts were last cleared (`cleared`), before which the bot's
//! sentences are not counted again; when the plugin was last seen running (`seen`, its last pass); the spans of time
//! it was running in, within which the bot's sentences are counted (`bot_spans`); and whether the last of them was
//! ended by the person switching it off (`bot_closed`).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use sturnus_store::Book;

use super::NAMES_A_DAY;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS us_counts (day TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL,
    device TEXT NOT NULL DEFAULT '', times INTEGER NOT NULL DEFAULT 0, secs REAL NOT NULL DEFAULT 0,
    PRIMARY KEY (day, kind, name, device));
CREATE TABLE IF NOT EXISTS us_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// The kinds of what is counted.
pub const KINDS: [&str; 4] = ["view", "action", "amail", "bot"];

/// A row: what was used on a day, how often and for how long.
#[derive(Clone, Debug, PartialEq)]
pub struct Count {
    pub day: String,
    pub kind: String,
    pub name: String,
    pub device: String,
    pub times: i64,
    pub secs: f64,
}

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// ROWS added to what their days hold. A name a day does not hold yet, once the day holds `NAMES_A_DAY` different
/// names (all kinds together), is added as its kind's `other`.
pub fn add(book: &Book, rows: &[Count]) -> anyhow::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    add_with(book, rows, |_| Ok(()))
}

/// `add`, and in the same step what MORE writes.
pub fn add_with(
    book: &Book,
    rows: &[Count],
    more: impl FnOnce(&Connection) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    book.tx(|c| {
        more(c)?;
        let mut st = c.prepare(
            "INSERT INTO us_counts (day, kind, name, device, times, secs) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (day, kind, name, device) DO UPDATE SET times = times + excluded.times,
             secs = secs + excluded.secs",
        )?;
        let mut there =
            c.prepare("SELECT 1 FROM us_counts WHERE day = ? AND kind = ? AND name = ? LIMIT 1")?;
        let mut names = c.prepare(
            "SELECT COUNT(*) FROM (SELECT DISTINCT kind, name FROM us_counts WHERE day = ?)",
        )?;
        // (the different names each day holds, as rows are added)
        let mut held: HashMap<&str, i64> = HashMap::new();
        for r in rows {
            let mut name = r.name.as_str();
            if name != "other"
                && there
                    .query_row(params![r.day, r.kind, name], |_| Ok(()))
                    .optional()?
                    .is_none()
            {
                let n = match held.get(r.day.as_str()) {
                    Some(n) => *n,
                    None => names.query_row([&r.day], |x| x.get::<_, i64>(0))?,
                };
                if n >= NAMES_A_DAY {
                    name = "other";
                } else {
                    held.insert(&r.day, n + 1);
                }
            }
            st.execute(params![r.day, r.kind, name, r.device, r.times, r.secs])?;
        }
        Ok(())
    })
}

/// The rows of KIND from the day FROM on ('' every day) put in place of what those days held of it: the bot's,
/// counted anew for whole days. Days before FROM keep what they hold.
pub fn replace_since(book: &Book, kind: &str, from: &str, rows: &[Count]) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "DELETE FROM us_counts WHERE kind = ? AND day >= ?",
            params![kind, from],
        )?;
        let mut st = c.prepare(
            "INSERT OR REPLACE INTO us_counts (day, kind, name, device, times, secs) VALUES (?, ?, ?, ?, ?, ?)",
        )?;
        for r in rows.iter().filter(|r| r.day.as_str() >= from) {
            st.execute(params![r.day, kind, r.name, r.device, r.times, r.secs])?;
        }
        Ok(())
    })
}

/// Every row from the day FROM on ('' every row).
pub fn since(book: &Book, from: &str) -> anyhow::Result<Vec<Count>> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT day, kind, name, device, times, secs FROM us_counts WHERE day >= ? ORDER BY day",
        )?;
        let rows = st
            .query_map([from], |r| {
                Ok(Count {
                    day: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    device: r.get(3)?,
                    times: r.get(4)?,
                    secs: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

/// The first day anything was counted on, when anything was.
pub fn first_day(book: &Book) -> anyhow::Result<Option<String>> {
    book.read(|c| {
        Ok(c.query_row("SELECT MIN(day) FROM us_counts", [], |r| {
            r.get::<_, Option<String>>(0)
        })?)
    })
}

/// The days before DAY dropped: how many rows went.
pub fn drop_before(book: &Book, day: &str) -> anyhow::Result<usize> {
    book.tx(|c| Ok(c.execute("DELETE FROM us_counts WHERE day < ?", [day])?))
}

/// Everything counted taken away, through C.
pub fn clear_in(c: &Connection) -> anyhow::Result<()> {
    c.execute("DELETE FROM us_counts", [])?;
    Ok(())
}

/// A value of the plugin's own kept under KEY.
pub fn meta(book: &Book, key: &str) -> anyhow::Result<Option<String>> {
    book.read(|c| {
        let mut st = c.prepare("SELECT value FROM us_meta WHERE key = ?")?;
        let mut rows = st.query([key])?;
        Ok(match rows.next()? {
            Some(r) => Some(r.get(0)?),
            None => None,
        })
    })
}

pub fn meta_set(book: &Book, key: &str, value: &str) -> anyhow::Result<()> {
    book.tx(|c| meta_in(c, key, value))
}

/// VALUE kept under KEY, through C.
pub fn meta_in(c: &Connection, key: &str, value: &str) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO us_meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
