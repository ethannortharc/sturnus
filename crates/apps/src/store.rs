//! The record of the apps, in the sessions' record (tables beginning `ap_`).
//!
//! - `ap_apps`: an app: its id, its name (and the name as it is compared, one app a name), its folder, its commands
//!   (`run`, `build`, `test`), its port and the path its page opens at, its address (for one that is only an
//!   address), whether it is wanted running, who added it (`''`: the person) and which session is told of its
//!   alerts; then what the deck knows of its run and keeps across its own restarts (the process and the moment it
//!   began, when it was started, the commit the folder was at, what was started, whether the deck stopped trying),
//!   what the app last said, and how the last deploy went.
//! - `ap_events`: what an app said and what happened to it, the newest `EVENTS_KEPT` an app.
//!
//! What the deck itself says of an app (how a deploy went, how a program ended) is kept in both languages (`text`
//! and `en`, `dep_what` and `dep_en`) and shown in the reader's; what an app says is kept as it said it (`en` empty).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};
use sturnus_store::Book;

use super::EVENTS_KEPT;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ap_apps (id TEXT PRIMARY KEY, name TEXT NOT NULL, key TEXT NOT NULL UNIQUE,
    folder TEXT NOT NULL DEFAULT '', run TEXT NOT NULL DEFAULT '', build TEXT NOT NULL DEFAULT '',
    test TEXT NOT NULL DEFAULT '', port INTEGER NOT NULL DEFAULT 0, path TEXT NOT NULL DEFAULT '/',
    url TEXT NOT NULL DEFAULT '', wanted INTEGER NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT '',
    tell TEXT NOT NULL DEFAULT '', made REAL NOT NULL, at REAL NOT NULL,
    pid INTEGER NOT NULL DEFAULT 0, born REAL NOT NULL DEFAULT 0, started REAL NOT NULL DEFAULT 0,
    rev TEXT NOT NULL DEFAULT '', ran TEXT NOT NULL DEFAULT '', failing INTEGER NOT NULL DEFAULT 0,
    say TEXT NOT NULL DEFAULT '', level TEXT NOT NULL DEFAULT '', said_at REAL NOT NULL DEFAULT 0,
    dep_at REAL NOT NULL DEFAULT 0, dep_ok INTEGER NOT NULL DEFAULT 0, dep_what TEXT NOT NULL DEFAULT '',
    dep_en TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS ap_events (n INTEGER PRIMARY KEY AUTOINCREMENT, app TEXT NOT NULL, at REAL NOT NULL,
    level TEXT NOT NULL, text TEXT NOT NULL, en TEXT NOT NULL DEFAULT '', by TEXT NOT NULL DEFAULT '',
    seen INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS ap_events_app ON ap_events (app, n);
";

/// The part's tables made in the record where they are not yet.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// An app, as `ap_apps` keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    /// '' for an app that is only an address.
    pub folder: String,
    /// '' for an app that is only an address.
    pub run: String,
    pub build: String,
    pub test: String,
    /// 0: it has no page.
    pub port: u16,
    pub path: String,
    /// The address of an app that is only an address.
    pub url: String,
    pub wanted: bool,
    /// '' the person, else the session that added it.
    pub by: String,
    /// The session told of its alerts ('' none).
    pub tell: String,
    pub made: f64,
    pub at: f64,
    /// The program started last, while it is taken to run (0: none), and the moment it began as the system has it.
    pub pid: i64,
    pub born: f64,
    pub started: f64,
    /// The commit the folder was at when it was started (`+` after it: with changes not committed).
    pub rev: String,
    /// What was started (`ran_of`).
    pub ran: String,
    /// The deck stopped trying to start it.
    pub failing: bool,
    pub say: String,
    pub level: String,
    pub said_at: f64,
    pub dep_at: f64,
    pub dep_ok: bool,
    pub dep_what: String,
    pub dep_en: String,
}

impl App {
    /// Whether the deck runs it (else it is only an address).
    pub fn runs(&self) -> bool {
        !self.run.is_empty()
    }

    /// What a start of it starts, as one text: the row was changed since the start when this differs from `ran`.
    pub fn ran_of(&self) -> String {
        format!("{}\n{}\n{}", self.run, self.port, self.folder)
    }
}

const COLS: &str = "id, name, folder, run, build, test, port, path, url, wanted, by, tell, made, at, pid, born, \
                    started, rev, ran, failing, say, level, said_at, dep_at, dep_ok, dep_what, dep_en";

fn app_of(r: &Row) -> rusqlite::Result<App> {
    Ok(App {
        id: r.get(0)?,
        name: r.get(1)?,
        folder: r.get(2)?,
        run: r.get(3)?,
        build: r.get(4)?,
        test: r.get(5)?,
        port: r.get::<_, i64>(6)?.clamp(0, 65535) as u16,
        path: r.get(7)?,
        url: r.get(8)?,
        wanted: r.get::<_, i64>(9)? != 0,
        by: r.get(10)?,
        tell: r.get(11)?,
        made: r.get(12)?,
        at: r.get(13)?,
        pid: r.get(14)?,
        born: r.get(15)?,
        started: r.get(16)?,
        rev: r.get(17)?,
        ran: r.get(18)?,
        failing: r.get::<_, i64>(19)? != 0,
        say: r.get(20)?,
        level: r.get(21)?,
        said_at: r.get(22)?,
        dep_at: r.get(23)?,
        dep_ok: r.get::<_, i64>(24)? != 0,
        dep_what: r.get(25)?,
        dep_en: r.get(26)?,
    })
}

/// Every app, in the order they were made.
pub fn all_in(c: &Connection) -> anyhow::Result<Vec<App>> {
    let mut q = c.prepare(&format!("SELECT {COLS} FROM ap_apps ORDER BY made, id"))?;
    let rows = q.query_map([], app_of)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all(book: &Book) -> anyhow::Result<Vec<App>> {
    book.read(all_in)
}

pub fn get_in(c: &Connection, id: &str) -> anyhow::Result<Option<App>> {
    Ok(c.query_row(
        &format!("SELECT {COLS} FROM ap_apps WHERE id = ?1"),
        params![id],
        app_of,
    )
    .optional()?)
}

pub fn get(book: &Book, id: &str) -> anyhow::Result<Option<App>> {
    book.read(|c| get_in(c, id))
}

/// The app of this name, as names are compared.
pub fn named_in(c: &Connection, name: &str) -> anyhow::Result<Option<App>> {
    Ok(c.query_row(
        &format!("SELECT {COLS} FROM ap_apps WHERE key = ?1"),
        params![super::name_key(name)],
        app_of,
    )
    .optional()?)
}

pub fn named(book: &Book, name: &str) -> anyhow::Result<Option<App>> {
    book.read(|c| named_in(c, name))
}

/// A new app written (what the deck knows of a run is as a new app's: nothing).
pub fn add_in(c: &Connection, a: &App) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO ap_apps (id, name, key, folder, run, build, test, port, path, url, wanted, by, tell, made, at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            a.id,
            a.name,
            super::name_key(&a.name),
            a.folder,
            a.run,
            a.build,
            a.test,
            a.port as i64,
            a.path,
            a.url,
            a.wanted as i64,
            a.by,
            a.tell,
            a.made,
            a.at
        ],
    )?;
    Ok(())
}

/// What a person or a session may change of an app, written: its name, folder, commands, port, path, address, who
/// has it and who is told.
pub fn set_in(c: &Connection, a: &App) -> anyhow::Result<()> {
    c.execute(
        "UPDATE ap_apps SET name = ?2, key = ?3, folder = ?4, run = ?5, build = ?6, test = ?7, port = ?8, path = ?9, \
         url = ?10, by = ?11, tell = ?12, at = ?13 WHERE id = ?1",
        params![
            a.id,
            a.name,
            super::name_key(&a.name),
            a.folder,
            a.run,
            a.build,
            a.test,
            a.port as i64,
            a.path,
            a.url,
            a.by,
            a.tell,
            a.at
        ],
    )?;
    Ok(())
}

/// Whether the app is wanted running; wanting it running is also trying again.
pub fn want(book: &Book, id: &str, wanted: bool) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_apps SET wanted = ?2, failing = CASE WHEN ?2 THEN 0 ELSE failing END WHERE id = ?1",
            params![id, wanted as i64],
        )?;
        Ok(())
    })
}

/// A start noted: the process and the moment it began, when, at which commit, and what was started. Only on a row
/// that is there and holds no process: an app taken away meanwhile, or one started by another hand, is an error
/// (the caller ends what it started: nothing is left running that the record does not know of).
pub fn started(book: &Book, a: &App) -> anyhow::Result<()> {
    book.tx(|c| {
        let n = c.execute(
            "UPDATE ap_apps SET pid = ?2, born = ?3, started = ?4, rev = ?5, ran = ?6 WHERE id = ?1 AND pid = 0",
            params![a.id, a.pid, a.born, a.started, a.rev, a.ran],
        )?;
        anyhow::ensure!(
            n == 1,
            "the app is gone, or a program of it runs already"
        );
        Ok(())
    })
}

/// An end noted: no process is taken to run; FAILING when the deck stops trying. Only where the record still holds
/// PID, the process seen to have ended: whoever looked at an older state of the app takes nothing that was started
/// since out of the record. Whether it was noted.
pub fn ended(book: &Book, id: &str, pid: i64, failing: bool) -> anyhow::Result<bool> {
    book.tx(|c| {
        let n = c.execute(
            "UPDATE ap_apps SET pid = 0, born = 0, failing = ?3 WHERE id = ?1 AND pid = ?2",
            params![id, pid, failing as i64],
        )?;
        Ok(n == 1)
    })
}

/// The deck stops trying to start an app that does not run.
pub fn gave_up(book: &Book, id: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_apps SET failing = 1 WHERE id = ?1 AND pid = 0",
            params![id],
        )?;
        Ok(())
    })
}

/// How a deploy went, in both languages.
pub fn deployed(
    book: &Book,
    id: &str,
    at: f64,
    ok: bool,
    zh: &str,
    en: &str,
) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_apps SET dep_at = ?2, dep_ok = ?3, dep_what = ?4, dep_en = ?5 WHERE id = ?1",
            params![id, at, ok as i64, zh, en],
        )?;
        Ok(())
    })
}

/// An event of an app, the oldest past `EVENTS_KEPT` taken away. TEXT and EN are the deck's words in both
/// languages; for the app's own word EN is empty and SAID is set: it is then the app's status too.
#[allow(clippy::too_many_arguments)]
pub fn event(
    book: &Book,
    app: &str,
    at: f64,
    level: &str,
    text: &str,
    en: &str,
    by: &str,
    said: bool,
) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO ap_events (app, at, level, text, en, by) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![app, at, level, text, en, by],
        )?;
        c.execute(
            "DELETE FROM ap_events WHERE app = ?1 AND n <= \
             (SELECT n FROM ap_events WHERE app = ?1 ORDER BY n DESC LIMIT 1 OFFSET ?2)",
            params![app, EVENTS_KEPT as i64],
        )?;
        if said {
            c.execute(
                "UPDATE ap_apps SET say = ?2, level = ?3, said_at = ?4 WHERE id = ?1",
                params![app, text, level, at],
            )?;
        }
        Ok(())
    })
}

/// An event as the page is given it.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: f64,
    pub level: String,
    pub text: String,
    /// The same in English, for what the deck said; '' for what the app said.
    pub en: String,
    pub by: String,
}

impl Event {
    /// The event's words in the reader's language.
    pub fn said(&self) -> &str {
        if self.en.is_empty() {
            &self.text
        } else {
            sturnus_base::tx(&self.text, &self.en)
        }
    }
}

/// The newest N events of an app, the newest first.
pub fn events(book: &Book, app: &str, n: usize) -> anyhow::Result<Vec<Event>> {
    book.read(|c| {
        let mut q = c.prepare(
            "SELECT at, level, text, en, by FROM ap_events WHERE app = ?1 ORDER BY n DESC LIMIT ?2",
        )?;
        let rows = q.query_map(params![app, n as i64], |r| {
            Ok(Event {
                at: r.get(0)?,
                level: r.get(1)?,
                text: r.get(2)?,
                en: r.get(3)?,
                by: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// The alerts not yet looked at, by app.
pub fn unseen(book: &Book) -> anyhow::Result<HashMap<String, i64>> {
    book.read(|c| {
        let mut q = c.prepare(
            "SELECT app, COUNT(*) FROM ap_events WHERE level = 'alert' AND seen = 0 GROUP BY app",
        )?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
    })
}

/// An app's alerts looked at.
pub fn seen(book: &Book, app: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_events SET seen = 1 WHERE app = ?1 AND seen = 0",
            params![app],
        )?;
        Ok(())
    })
}

/// An app taken out of the record, with its events.
pub fn drop_in(c: &Connection, id: &str) -> anyhow::Result<()> {
    c.execute("DELETE FROM ap_events WHERE app = ?1", params![id])?;
    c.execute("DELETE FROM ap_apps WHERE id = ?1", params![id])?;
    Ok(())
}
