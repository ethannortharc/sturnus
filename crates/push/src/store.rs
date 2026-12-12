//! What the plugin keeps, in the sessions' record: each prompt it has dealt with (`pu_prompts`: its key, when, and
//! what became of it), so that no prompt is pushed twice, also once the deck has started anew; and beside it
//! (`pu_meta`) the last push or test as the settings show it (`last`), and when the last push for prompts went out
//! (`sent`), from which the minute between two is counted. A prompt's key is the session's id and the moment the prompt
//! began: nothing of what it asks. Rows older than `KEEP` are dropped.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use sturnus_store::Book;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pu_prompts (key TEXT PRIMARY KEY, at REAL NOT NULL, how TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS pu_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// What became of a prompt: being sent (kept so before the request goes out, so that a deck that ends in the middle
/// does not send it again), sent, not sent (`failed`), left as being sent by a deck that ended in the middle
/// (`interrupted`: said as not sent when the plugin next begins), come due in the quiet hours, or come due long before
/// the plugin was watching (`LATE`).
pub const HOWS: [&str; 6] = ["sending", "sent", "failed", "interrupted", "quiet", "late"];

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// Which of KEYS the record holds.
pub fn known(book: &Book, keys: &[&str]) -> anyhow::Result<HashSet<String>> {
    if keys.is_empty() {
        return Ok(HashSet::new());
    }
    book.read(|c| {
        let mut st = c.prepare("SELECT 1 FROM pu_prompts WHERE key = ?")?;
        let mut out = HashSet::new();
        for k in keys {
            if st.query_row([k], |_| Ok(())).optional()?.is_some() {
                out.insert(k.to_string());
            }
        }
        Ok(out)
    })
}

/// KEYS kept as having become HOW, at AT (in place of what they were).
pub fn mark(book: &Book, keys: &[&str], how: &str, at: f64) -> anyhow::Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    book.tx(|c| {
        let mut st = c.prepare(
            "INSERT INTO pu_prompts (key, at, how) VALUES (?, ?, ?)
             ON CONFLICT (key) DO UPDATE SET at = excluded.at, how = excluded.how",
        )?;
        for k in keys {
            st.execute(params![k, at, how])?;
        }
        Ok(())
    })
}

/// What became of KEY, when the record holds it.
pub fn how(book: &Book, key: &str) -> anyhow::Result<Option<String>> {
    book.read(|c| {
        Ok(
            c.query_row("SELECT how FROM pu_prompts WHERE key = ?", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?,
        )
    })
}

/// The prompts kept as being sent, each with when it was: what a deck that ended in the middle of a push left.
pub fn left_sending(book: &Book) -> anyhow::Result<Vec<(String, f64)>> {
    book.read(|c| {
        let mut st =
            c.prepare("SELECT key, at FROM pu_prompts WHERE how = 'sending' ORDER BY key")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

/// The prompts kept from before T dropped.
pub fn drop_before(book: &Book, t: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute("DELETE FROM pu_prompts WHERE at < ?", [t])?;
        Ok(())
    })
}

/// What the plugin keeps under KEY, read as JSON (none when it keeps nothing there, or what it keeps is no JSON).
pub fn meta(book: &Book, key: &str) -> anyhow::Result<Option<Value>> {
    let raw: Option<String> = book.read(|c| {
        Ok(
            c.query_row("SELECT value FROM pu_meta WHERE key = ?", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?,
        )
    })?;
    Ok(raw.and_then(|r| serde_json::from_str(&r).ok()))
}

pub fn meta_set(book: &Book, key: &str, value: &Value) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO pu_meta (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )?;
        Ok(())
    })
}
