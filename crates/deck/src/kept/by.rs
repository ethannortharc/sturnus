//! Sessions started at another session's word (`amail session start`, new after 0.49; `amail pass`): which session
//! asked for each, kept in the record so that it is known again after a restart. The page's list says it on the
//! session's row and page (`kept_view` puts `by` on the row); the matters' part counts the starts against the person's
//! limits, holds one started so to what it may start itself (`Desk::chain_of`), and lets a session stop one a session
//! started, never one the person started.
//!
//! A table beside the store's own (which are the Python's record too), as `kept_how` is, made when first there is
//! something to keep: `kept_by`: `kept` (the started session's id), `by` (the name the asking session gave), `by_kept`
//! (the asking session's own id, when the deck knew it then), `matter` (the matter of the project it was started
//! on), `agent`, `place` (`here`: the asker's folder; `folder`: the project's own; `worktree`: a new worktree of its
//! repository; `pass`: the project's own folder, for work passed on to it), `name` (the name it was given), `at`,
//! `stopped` / `stopped_by` once a session stopped it, and `own` (new after 0.59, put into a table made before: 1, the
//! work was handed over to it and it goes on by itself; 0, it answers the one that asked, or it is of `pass`). A row
//! outlives its session (the person may delete one): a day's starts are counted by the rows. Rows older than
//! `KEEP_DAYS` go, once their session is gone too.
//!
//! And `kept_asked` (new after 0.66.1): every session opened at a session's word and not the person's, a team's steps
//! among them, which have no row above (they would count against what sessions may start). It lasts as long as the
//! session does: what it may do is still a session's word when it is gone on with later (`trust`). The steps of a team
//! that a session began under an older deck are told by the team's own tables (`OF_TEAM`).

use std::collections::HashMap;

use serde_json::Value;
use sturnus_base::py;
use sturnus_store::Book;

use crate::sessions::text_at;

const BY_TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_by (kept TEXT PRIMARY KEY, by TEXT NOT NULL, \
     by_kept TEXT NOT NULL DEFAULT '', matter TEXT NOT NULL DEFAULT '', agent TEXT NOT NULL, place TEXT NOT NULL, \
     name TEXT NOT NULL DEFAULT '', at REAL NOT NULL, stopped REAL, stopped_by TEXT NOT NULL DEFAULT '', \
     own INTEGER NOT NULL DEFAULT 0)";
/// `own` in a table an older deck made.
const BY_OWN: &str = "ALTER TABLE kept_by ADD COLUMN own INTEGER NOT NULL DEFAULT 0";

const ASKED_TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_asked (kept TEXT PRIMARY KEY)";
/// Whether a session is, or was, at work for a team a session began (`job_by`, `sturnus_teams`): on its plan or its
/// acceptance, by its log, or on one of its pieces, by the piece or, where another took that up since, its folder.
const OF_TEAM: &str = "SELECT 1 AS there FROM job_by b JOIN jobs j ON j.id = b.job WHERE j.lead = ?1 \
     OR EXISTS (SELECT 1 FROM job_log l WHERE l.job = j.id AND l.text = ?1) \
     OR EXISTS (SELECT 1 FROM pieces p WHERE p.job = j.id AND (p.by = ?1 \
         OR p.wt <> '' AND p.wt = (SELECT folder FROM kept WHERE id = ?1)))";

/// How long a row is kept whose session is gone.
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
    /// The work was handed over to it: it goes on by itself.
    pub own: bool,
}

impl StartedBy {
    /// How it was started, in a word: `answer` (it does what it was asked and answers the one that asked), `own` (the
    /// work was handed over to it), `pass` (for work passed on to its project).
    pub fn how(&self) -> &'static str {
        match (self.place.as_str(), self.own) {
            ("pass", _) => "pass",
            (_, true) => "own",
            _ => "answer",
        }
    }

    /// Whether it works for the session that asked, which waits for its answer; else it goes on by itself.
    pub fn answers(&self) -> bool {
        self.how() == "answer"
    }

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
            own: r.get("own").and_then(Value::as_i64).unwrap_or(0) != 0,
        }
    }
}

/// Whether the TABLE is there (a deck that never started a session so made none).
fn there(c: &rusqlite::Connection, table: &str) -> anyhow::Result<bool> {
    Ok(sturnus_store::one(
        c,
        "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = ?",
        [table],
    )?
    .is_some())
}

/// The table made, or one an older deck made given what it lacks.
fn made(c: &rusqlite::Connection) -> anyhow::Result<()> {
    c.execute(BY_TABLE, [])?;
    let has = sturnus_store::one(
        c,
        "SELECT 1 AS there FROM pragma_table_info('kept_by') WHERE name = 'own'",
        [],
    )?;
    if has.is_none() {
        c.execute(BY_OWN, [])?;
    }
    Ok(())
}

/// The session KID written down as opened at a session's word.
pub(super) fn asked_put(book: &Book, kid: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(ASKED_TABLE, [])?;
        c.execute(
            "DELETE FROM kept_asked WHERE kept NOT IN (SELECT id FROM kept)",
            [],
        )?;
        c.execute("INSERT OR REPLACE INTO kept_asked (kept) VALUES (?)", [kid])?;
        Ok(())
    })
}

/// Whether the session KID was opened at a session's word, and not the person's.
pub(super) fn asked(book: &Book, kid: &str) -> anyhow::Result<bool> {
    if by_of(book, kid)?.is_some() {
        return Ok(true); // (one an older deck opened has this row alone)
    }
    book.read(|c| {
        let row = "SELECT 1 AS there FROM kept_asked WHERE kept = ?";
        for (table, row) in [("kept_asked", row), ("job_by", OF_TEAM)] {
            if there(c, table)? && sturnus_store::one(c, row, [kid])?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    })
}

/// S written down (in the place of a row of the same session), and rows past `KEEP_DAYS` whose session is gone let go.
pub fn by_put(book: &Book, s: &StartedBy) -> anyhow::Result<()> {
    book.tx(|c| {
        made(c)?;
        c.execute(
            "DELETE FROM kept_by WHERE at < ? AND kept NOT IN (SELECT id FROM kept)",
            [s.at - KEEP_DAYS * 86400.0],
        )?;
        c.execute(
            "INSERT OR REPLACE INTO kept_by (kept, by, by_kept, matter, agent, place, name, at, stopped, stopped_by, own) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
                s.stopped_by,
                s.own as i64
            ],
        )?;
        Ok(())
    })
}

/// Who asked for the session KID, when a session did.
pub fn by_of(book: &Book, kid: &str) -> anyhow::Result<Option<StartedBy>> {
    book.read(|c| {
        if !there(c, "kept_by")? {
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
        if !there(c, "kept_by")? {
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

/// The sessions started to answer the one that asked, while that one is still to be told of their answer: the deck keeps
/// its watch on them (`sturnus_mail::watch`: made at the start, and by `amail ask` and `amail wait` after it; one that
/// waits for something to be reached, `until`, is no wait for an answer). One it stopped is waited for only when it was
/// asked again since: the person may go on with it, and then it answers as before.
pub fn waited_for(book: &Book) -> anyhow::Result<Vec<StartedBy>> {
    let dir = sturnus_mail::home().join("watches");
    // (who waits for whom, since when at the latest)
    let mut waits: HashMap<(String, String), f64> = HashMap::new();
    for w in py::glob(&format!("{}/*.json", dir.to_string_lossy()))
        .iter()
        .filter_map(sturnus_base::get)
        .filter(|w| !py::truthy(py::get(w, "until")))
    {
        let word = |k: &str| py::text(py::get(&w, k));
        let since = waits.entry((word("by"), word("on"))).or_default();
        *since = since.max(py::num0(py::get(&w, "at")));
    }
    if waits.is_empty() {
        return Ok(vec![]);
    }
    let mut all = by_all(book)?;
    all.retain(|b| {
        b.answers()
            && waits
                .get(&(b.by.clone(), b.name.clone()))
                .is_some_and(|since| b.stopped.is_none_or(|t| *since > t))
    });
    Ok(all)
}

/// The session KID marked stopped by the session WHO at AT.
pub fn by_stopped(book: &Book, kid: &str, who: &str, at: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        made(c)?;
        c.execute(
            "UPDATE kept_by SET stopped = ?, stopped_by = ? WHERE kept = ?",
            rusqlite::params![at, who, kid],
        )?;
        Ok(())
    })
}
