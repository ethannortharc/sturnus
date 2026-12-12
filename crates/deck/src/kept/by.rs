//! Sessions started at another session's word (`amail session start`, new after 0.49): which session asked for each,
//! kept in the record so that it is known again after a restart. The page's list says it on the session's row and
//! page (`kept_view` puts `by` on the row); the matters' part counts the starts against the person's limits, refuses
//! a session started so that asks for another (no chains), and lets a session stop one a session started, never one
//! the person started.
//!
//! A table beside the store's own (which are the Python's record too), as `kept_how` is, made when first there is
//! something to keep: `kept_by`: `kept` (the started session's id), `by` (the name the asking session gave), `by_kept`
//! (the asking session's own id, when the deck knew it then), `matter` (the matter of the repository it was started
//! on), `agent`, `place` (`here`: the asker's folder; `worktree`: a new worktree of the repository), `name` (the name
//! it was given), `at`, and `stopped` / `stopped_by` once a session stopped it. A row outlives its session (the
//! person may delete one): a day's starts are counted by the rows. Rows older than `KEEP_DAYS` go.

use serde_json::Value;
use sturnus_store::Book;

use crate::sessions::text_at;

const BY_TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_by (kept TEXT PRIMARY KEY, by TEXT NOT NULL, \
     by_kept TEXT NOT NULL DEFAULT '', matter TEXT NOT NULL DEFAULT '', agent TEXT NOT NULL, place TEXT NOT NULL, \
     name TEXT NOT NULL DEFAULT '', at REAL NOT NULL, stopped REAL, stopped_by TEXT NOT NULL DEFAULT '')";

/// How long a row is kept.
pub const KEEP_DAYS: f64 = 90.0;

/// A session started at another session's word, as the record keeps it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StartedBy {
    pub kept: String,
    pub by: String,
    pub by_kept: String,
    pub matter: String,
    pub agent: String,
    pub place: String,
    pub name: String,
    pub at: f64,
    pub stopped: Option<f64>,
    pub stopped_by: String,
}

impl StartedBy {
    fn of(r: &crate::api::Obj) -> StartedBy {
        StartedBy {
            kept: text_at(r, "kept").into(),
            by: text_at(r, "by").into(),
            by_kept: text_at(r, "by_kept").into(),
            matter: text_at(r, "matter").into(),
            agent: text_at(r, "agent").into(),
            place: text_at(r, "place").into(),
            name: text_at(r, "name").into(),
            at: r.get("at").and_then(Value::as_f64).unwrap_or(0.0),
            stopped: r.get("stopped").and_then(Value::as_f64),
            stopped_by: text_at(r, "stopped_by").into(),
        }
    }
}

/// Whether the table is there (a deck that never started a session so made none).
fn there(c: &rusqlite::Connection) -> anyhow::Result<bool> {
    Ok(sturnus_store::one(
        c,
        "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = 'kept_by'",
        [],
    )?
    .is_some())
}

/// S written down (in the place of a row of the same session), and rows past `KEEP_DAYS` let go.
pub fn by_put(book: &Book, s: &StartedBy) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(BY_TABLE, [])?;
        c.execute(
            "DELETE FROM kept_by WHERE at < ?",
            [s.at - KEEP_DAYS * 86400.0],
        )?;
        c.execute(
            "INSERT OR REPLACE INTO kept_by (kept, by, by_kept, matter, agent, place, name, at, stopped, stopped_by) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            rusqlite::params![
                s.kept,
                s.by,
                s.by_kept,
                s.matter,
                s.agent,
                s.place,
                s.name,
                s.at,
                s.stopped,
                s.stopped_by
            ],
        )?;
        Ok(())
    })
}

/// Who asked for the session KID, when a session did.
pub fn by_of(book: &Book, kid: &str) -> anyhow::Result<Option<StartedBy>> {
    book.read(|c| {
        if !there(c)? {
            return Ok(None);
        }
        Ok(
            sturnus_store::one(c, "SELECT * FROM kept_by WHERE kept = ?", [kid])?
                .map(|r| StartedBy::of(&r)),
        )
    })
}

/// Every session started at a session's word that the record still keeps a row of, the newest first.
pub fn by_all(book: &Book) -> anyhow::Result<Vec<StartedBy>> {
    book.read(|c| {
        if !there(c)? {
            return Ok(vec![]);
        }
        Ok(
            sturnus_store::dicts(c, "SELECT * FROM kept_by ORDER BY at DESC", [])?
                .iter()
                .map(StartedBy::of)
                .collect(),
        )
    })
}

/// The session KID marked stopped by the session WHO at AT.
pub fn by_stopped(book: &Book, kid: &str, who: &str, at: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(BY_TABLE, [])?;
        c.execute(
            "UPDATE kept_by SET stopped = ?, stopped_by = ? WHERE kept = ?",
            rusqlite::params![at, who, kid],
        )?;
        Ok(())
    })
}
