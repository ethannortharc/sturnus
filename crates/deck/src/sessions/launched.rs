//! What was started from this page and is no session yet, kept in the record: a deck begun again has the same cards. The
//! name it is to go by, whether its first words went with it and since when it is awaited stand nowhere else.
//!
//! A table beside the store's own (which are the Python's record too), made when first there is something to keep:
//! `kept_launched`: `mark` (its terminal's), `card` (its card's makings, as `Sessions::launched_put` has them). A row
//! goes with its card: once it is a session, or its terminal is closed. (Fixed after 0.61.0: one that stood at a question
//! of its agent's own was, once the deck had been begun again, an idle window without a name.)

use serde_json::Value;
use sturnus_store::Book;

use super::text_at;
use crate::api::Obj;

const TABLE: &str =
    "CREATE TABLE IF NOT EXISTS kept_launched (mark TEXT PRIMARY KEY, card TEXT NOT NULL)";

pub(super) fn put(book: &Book, mark: &str, card: &Obj) -> anyhow::Result<()> {
    let card = Value::Object(card.clone()).to_string();
    book.tx(|c| {
        c.execute(TABLE, [])?;
        c.execute(
            "INSERT OR REPLACE INTO kept_launched (mark, card) VALUES (?, ?)",
            [mark, &card],
        )?;
        Ok(())
    })
}

pub(super) fn gone(book: &Book, mark: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(TABLE, [])?;
        c.execute("DELETE FROM kept_launched WHERE mark = ?", [mark])?;
        Ok(())
    })
}

/// All that are kept, by their marks.
pub(super) fn all(book: &Book) -> anyhow::Result<Vec<(String, Obj)>> {
    book.read(|c| {
        let there = "SELECT 1 AS there FROM sqlite_master WHERE name = 'kept_launched'";
        if sturnus_store::one(c, there, [])?.is_none() {
            return Ok(vec![]);
        }
        let rows = sturnus_store::dicts(c, "SELECT mark, card FROM kept_launched", [])?;
        let card = |r: &Obj| {
            let card = serde_json::from_str(text_at(r, "card")).ok()?;
            Some((text_at(r, "mark").to_string(), card))
        };
        Ok(rows.iter().filter_map(card).collect())
    })
}
