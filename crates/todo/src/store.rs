//! The person's tasks in the sessions' record: the table `td_tasks`.
//!
//! A row is a task: its id (`d-` and ten hex digits), its title and note; when (`day` as `YYYY-MM-DD` with `span` `day`
//! or `week`, a week by its Monday; both '' for none) and how often (`every`, of a month the day `on_`); the project it
//! is of (`matter`, a matter's id) or a list of the person's own (`list`, its name), or neither; its place among its like
//! (`pos`); who put it there (`by`: '' the person, else a session's name) and out of what (`src`: a session's kept id, or
//! a task the agents noted, `t-…`); the session it was given to (`kept`), when, and what that one says there is to look
//! at (`ready`, `ready_at`); when it was done and by whom (`done_by`: '' the person), by which tick of a page's (`tick`: the
//! mark the page gave it), and for what was done of one that comes back, which one (`of`); when it was deleted (`gone`: it
//! can be brought back until `trim`).

use rusqlite::{Connection, OptionalExtension, Row, params};
use sturnus_store::Book;

use super::when::{Every, When};
use super::{DONE_DAYS, DONE_MOST, GONE_DAYS};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS td_tasks (id TEXT PRIMARY KEY, title TEXT NOT NULL, note TEXT NOT NULL DEFAULT '',
    day TEXT NOT NULL DEFAULT '', span TEXT NOT NULL DEFAULT '', every TEXT NOT NULL DEFAULT '',
    on_ INTEGER NOT NULL DEFAULT 0, matter TEXT NOT NULL DEFAULT '', list TEXT NOT NULL DEFAULT '',
    pos REAL NOT NULL, by TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', kept TEXT NOT NULL DEFAULT '',
    given REAL NOT NULL DEFAULT 0, ready TEXT NOT NULL DEFAULT '', ready_at REAL NOT NULL DEFAULT 0,
    made REAL NOT NULL, at REAL NOT NULL, done REAL NOT NULL DEFAULT 0, done_by TEXT NOT NULL DEFAULT '',
    tick TEXT NOT NULL DEFAULT '', of TEXT NOT NULL DEFAULT '', gone REAL NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS td_tasks_done ON td_tasks (done);
CREATE INDEX IF NOT EXISTS td_tasks_kept ON td_tasks (kept) WHERE kept != '';
";

/// The table made in the record where it is not yet.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| Ok(c.execute_batch(SCHEMA)?))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub note: String,
    pub when: When,
    pub every: Every,
    pub matter: String,
    pub list: String,
    pub pos: f64,
    pub by: String,
    pub src: String,
    pub kept: String,
    pub given: f64,
    pub ready: String,
    pub ready_at: f64,
    pub made: f64,
    pub at: f64,
    pub done: f64,
    pub done_by: String,
    pub tick: String,
    pub of: String,
    pub gone: f64,
}

impl Task {
    fn read(r: &Row<'_>) -> rusqlite::Result<Task> {
        let (day, span): (String, String) = (r.get("day")?, r.get("span")?);
        let (every, on): (String, i64) = (r.get("every")?, r.get("on_")?);
        Ok(Task {
            id: r.get("id")?,
            title: r.get("title")?,
            note: r.get("note")?,
            // (what no version of this wrote is no day and no rule, not a task that cannot be read)
            when: When::of(&day, &span).unwrap_or_default(),
            every: Every::of(&every, on).unwrap_or_default(),
            matter: r.get("matter")?,
            list: r.get("list")?,
            pos: r.get("pos")?,
            by: r.get("by")?,
            src: r.get("src")?,
            kept: r.get("kept")?,
            given: r.get("given")?,
            ready: r.get("ready")?,
            ready_at: r.get("ready_at")?,
            made: r.get("made")?,
            at: r.get("at")?,
            done: r.get("done")?,
            done_by: r.get("done_by")?,
            tick: r.get("tick")?,
            of: r.get("of")?,
            gone: r.get("gone")?,
        })
    }
}

/// The task as it stands, written whole.
pub fn put(c: &Connection, t: &Task) -> anyhow::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO td_tasks (id, title, note, day, span, every, on_, matter, list, pos, by, src, kept,
             given, ready, ready_at, made, at, done, done_by, tick, of, gone)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            t.id, t.title, t.note, t.when.text(), t.when.span(), t.every.word(), t.every.on(), t.matter, t.list,
            t.pos, t.by, t.src, t.kept, t.given, t.ready, t.ready_at, t.made, t.at, t.done, t.done_by, t.tick, t.of,
            t.gone,
        ],
    )?;
    Ok(())
}

pub fn get(c: &Connection, id: &str) -> anyhow::Result<Option<Task>> {
    Ok(
        c.query_row("SELECT * FROM td_tasks WHERE id = ?", [id], Task::read)
            .optional()?,
    )
}

/// The open one made out of SRC.
pub fn open_of(c: &Connection, src: &str) -> anyhow::Result<Option<Task>> {
    let sql =
        "SELECT * FROM td_tasks WHERE src = ? AND done = 0 AND gone = 0 ORDER BY made LIMIT 1";
    Ok(c.query_row(sql, [src], Task::read).optional()?)
}

/// What was done last of the one that comes back ID.
pub fn last_of(c: &Connection, id: &str) -> anyhow::Result<Option<Task>> {
    let sql = "SELECT * FROM td_tasks WHERE of = ? AND done > 0 ORDER BY done DESC, id LIMIT 1";
    Ok(c.query_row(sql, [id], Task::read).optional()?)
}

/// What was done of the task ID by the tick one of MARKS stands for: itself, or the row of that time of one that comes back.
pub fn ticked(c: &Connection, id: &str, marks: &[&str]) -> anyhow::Result<Option<Task>> {
    let sql = "SELECT * FROM td_tasks WHERE (id = ?1 OR of = ?1) AND tick = ?2 AND done > 0";
    for m in marks.iter().filter(|m| !m.is_empty()) {
        if let Some(t) = c.query_row(sql, [id, m], Task::read).optional()? {
            return Ok(Some(t));
        }
    }
    Ok(None)
}

fn list(c: &Connection, sql: &str, args: impl rusqlite::Params) -> anyhow::Result<Vec<Task>> {
    let mut st = c.prepare(sql)?;
    let rows = st.query_map(args, Task::read)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

/// What is not done, in the order of its places.
pub fn open(c: &Connection) -> anyhow::Result<Vec<Task>> {
    list(
        c,
        "SELECT * FROM td_tasks WHERE done = 0 AND gone = 0 ORDER BY pos, made, id",
        [],
    )
}

pub fn count_open(c: &Connection) -> anyhow::Result<i64> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM td_tasks WHERE done = 0 AND gone = 0",
        [],
        |r| r.get(0),
    )?)
}

/// What was done since the moment SINCE, the latest first, MOST at most.
pub fn done(c: &Connection, since: f64, most: usize) -> anyhow::Result<Vec<Task>> {
    list(
        c,
        "SELECT * FROM td_tasks WHERE done > ? AND done > 0 AND gone = 0 ORDER BY done DESC, id LIMIT ?",
        params![since, most as i64],
    )
}

pub fn count_done(c: &Connection, since: f64) -> anyhow::Result<i64> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM td_tasks WHERE done > ? AND done > 0 AND gone = 0",
        [since],
        |r| r.get(0),
    )?)
}

/// The names of the person's own lists: those of what is open, then those of what was done, each by its latest.
pub fn lists(c: &Connection) -> anyhow::Result<Vec<String>> {
    let mut st = c.prepare(
        "SELECT list FROM td_tasks WHERE list != '' AND gone = 0 GROUP BY list
         ORDER BY SUM(done = 0) > 0 DESC, MAX(at) DESC, list LIMIT 60",
    )?;
    let rows = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(rows)
}

/// What sessions put there since the moment SINCE.
pub fn count_by_sessions(c: &Connection, since: f64) -> anyhow::Result<i64> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM td_tasks WHERE made > ? AND by != '' AND of = ''",
        [since],
        |r| r.get(0),
    )?)
}

/// What is let go of: what was deleted `GONE_DAYS` ago, and of what was done all but the newest `DONE_MOST` and the last
/// `DONE_DAYS`. How many.
pub fn trim(c: &Connection, now: f64) -> anyhow::Result<usize> {
    let gone = c.execute(
        "DELETE FROM td_tasks WHERE gone > 0 AND gone < ?",
        [now - GONE_DAYS * 86400.0],
    )?;
    let old = c.execute(
        "DELETE FROM td_tasks WHERE done > 0 AND (done < ?1 OR id IN
             (SELECT id FROM td_tasks WHERE done > 0 ORDER BY done DESC, id LIMIT -1 OFFSET ?2))",
        params![now - DONE_DAYS * 86400.0, DONE_MOST as i64],
    )?;
    Ok(gone + old)
}
