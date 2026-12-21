//! A session started to go on from another one (new after 0.52: brief 59): which one, kept in the record. The page
//! starts such a session from a session's own page (another agent beside it, with a note of where it stands); the
//! list says it on the new session's row (`kept_view` puts `after` there).
//!
//! A table beside the store's own (which are the Python's record too), as `kept_by` is, made when first there is
//! something to keep: `kept_after`: `kept` (the new session's id), `after` (the id of the session it goes on from),
//! `at`. A row lasts as long as both its sessions: one whose session, or the session it goes on from, is no longer in
//! the record is not shown, and goes when a row is written.

use std::collections::HashMap;

use sturnus_store::Book;

use crate::sessions::text_at;

const AFTER_TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_after (kept TEXT PRIMARY KEY, after TEXT NOT NULL, at REAL NOT NULL)";

/// KEPT goes on from AFTER, written down at AT.
pub fn after_put(book: &Book, kept: &str, after: &str, at: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(AFTER_TABLE, [])?;
        c.execute(
            "DELETE FROM kept_after WHERE kept NOT IN (SELECT id FROM kept) OR after NOT IN (SELECT id FROM kept)",
            [],
        )?;
        c.execute(
            "INSERT OR REPLACE INTO kept_after (kept, after, at) VALUES (?, ?, ?)",
            rusqlite::params![kept, after, at],
        )?;
        Ok(())
    })
}

/// Every session that goes on from another: its id -> the other's.
pub fn after_all(book: &Book) -> anyhow::Result<HashMap<String, String>> {
    book.read(|c| {
        let there = sturnus_store::one(
            c,
            "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = 'kept_after'",
            [],
        )?
        .is_some();
        if !there {
            return Ok(HashMap::new());
        }
        Ok(
            sturnus_store::dicts(c, "SELECT kept, after FROM kept_after", [])?
                .iter()
                .map(|r| {
                    (
                        text_at(r, "kept").to_string(),
                        text_at(r, "after").to_string(),
                    )
                })
                .collect(),
        )
    })
}
