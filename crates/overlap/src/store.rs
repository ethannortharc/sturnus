//! What was told, in the sessions' record (one table, `ol_told`): for each repository (the project's key) and pair of
//! sessions (their ids, the smaller first), when the last note about the pair went (`at`), when the first did
//! (`first`), how many notes went (`times`), how many files the last one spoke of (`files`), whether a note said that
//! the two would conflict (`conflict`: a pair is told again only for that, once, so it is kept across a restart), and
//! the session whose note could not be written while the other's was (`owed`: its id, '' none). Rows whose last note
//! is older than `KEEP_DAYS` are let go, and no more than `ROWS_MOST` are kept (the oldest go first).

use rusqlite::{OptionalExtension, params};
use sturnus_store::Book;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ol_told (repo TEXT NOT NULL, a TEXT NOT NULL, b TEXT NOT NULL, at REAL NOT NULL,
    first REAL NOT NULL, times INTEGER NOT NULL DEFAULT 1, files INTEGER NOT NULL DEFAULT 0,
    conflict INTEGER NOT NULL DEFAULT 0, owed TEXT NOT NULL DEFAULT '', PRIMARY KEY (repo, a, b));
";

/// Rows kept at most.
pub const ROWS_MOST: i64 = 5000;

/// What a pair of sessions was told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub at: f64,
    pub first: f64,
    pub times: i64,
    pub files: i64,
    pub conflict: bool,
    pub owed: String,
}

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// What the pair A, B (A the smaller id) of REPO was told, if anything.
pub fn told(book: &Book, repo: &str, a: &str, b: &str) -> anyhow::Result<Option<Told>> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT at, first, times, files, conflict, owed FROM ol_told WHERE repo = ? AND a = ? AND b = ?",
            params![repo, a, b],
            |r| {
                Ok(Told {
                    at: r.get(0)?,
                    first: r.get(1)?,
                    times: r.get(2)?,
                    files: r.get(3)?,
                    conflict: r.get(4)?,
                    owed: r.get(5)?,
                })
            },
        )
        .optional()?)
    })
}

/// That the pair A, B of REPO was told T (its first note's time kept from before, or T's own time for the first).
pub fn put(book: &Book, repo: &str, a: &str, b: &str, t: &Told) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO ol_told (repo, a, b, at, first, times, files, conflict, owed) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (repo, a, b) DO UPDATE SET at = excluded.at, times = excluded.times,
             files = excluded.files, conflict = excluded.conflict, owed = excluded.owed",
            params![
                repo,
                a,
                b,
                t.at,
                if t.first > 0.0 { t.first } else { t.at },
                t.times,
                t.files,
                t.conflict,
                t.owed
            ],
        )?;
        Ok(())
    })
}

/// What the pair A, B of REPO was told, forgotten (a note that could not be written after all).
pub fn forget(book: &Book, repo: &str, a: &str, b: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "DELETE FROM ol_told WHERE repo = ? AND a = ? AND b = ?",
            params![repo, a, b],
        )?;
        Ok(())
    })
}

/// Rows whose last note is before T let go, and the oldest past `ROWS_MOST`.
pub fn drop_before(book: &Book, t: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute("DELETE FROM ol_told WHERE at < ?", [t])?;
        c.execute(
            "DELETE FROM ol_told WHERE rowid IN (SELECT rowid FROM ol_told ORDER BY at DESC LIMIT -1 OFFSET ?)",
            [ROWS_MOST],
        )?;
        Ok(())
    })
}

/// Every row, for a test: (repo, a, b, what was told).
pub fn all(book: &Book) -> anyhow::Result<Vec<(String, String, String, Told)>> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT repo, a, b, at, first, times, files, conflict, owed FROM ol_told ORDER BY repo, a, b",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                Told {
                    at: r.get(3)?,
                    first: r.get(4)?,
                    times: r.get(5)?,
                    files: r.get(6)?,
                    conflict: r.get(7)?,
                    owed: r.get(8)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}
