//! The record of the apps, in the sessions' record (tables beginning `ap_`).
//!
//! - `ap_apps`: an app: its id, its name (and the name as it is compared, one app a name), its folder, its commands
//!   (`run`, `build`, `test`), its port and the path its page opens at, its address (for one that is only an
//!   address), whether it is wanted running, who added it (`''`: the person) and which session is told of its
//!   alerts; then what the deck knows of its run and keeps across its own restarts (the process and the moment it
//!   began, when it was started, the commit the folder was at, what was started, whether the deck stopped trying),
//!   what the app last said, and how the last deploy went.
//! - `ap_events`: what an app said and what happened to it, the newest `EVENTS_KEPT` an app.
//! - `ap_tools`: the tools an app offers agents, as it last said them (`tools.rs`): the name, the sentence, the
//!   arguments' schema, the kind said now and the kind the tool is **held** at (the strongest ever said), whether the
//!   person opened it to sessions, whether it was in the last list. A tool no longer listed keeps its row, so that
//!   what it was held at outlives its absence; the rows go with their app.
//! - `ap_calls`: the calls of an app's tools, the newest `CALLS_KEPT` an app, apart from its events so that calls do
//!   not push out what the app said: who asked, the tool, its kind as held, the first characters of the arguments,
//!   whether it ran, why not, how long it took.
//!
//! What the deck itself says of an app (how a deploy went, how a program ended) is kept in both languages (`text`
//! and `en`, `dep_what` and `dep_en`) and shown in the reader's; what an app says is kept as it said it (`en` empty).
//!
//! The columns `agent` and `only_read` of `ap_apps` came after 0.45.2: a record of that version gains them as it is
//! opened. A 0.45.2 program still reads a record this one wrote, as it names every column it reads (`COLS`) and
//! writes a new row by the columns it names, leaving the new ones at their defaults.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};
use sturnus_store::Book;

use super::{CALLS_KEPT, EVENTS_KEPT};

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
CREATE TABLE IF NOT EXISTS ap_tools (app TEXT NOT NULL, name TEXT NOT NULL, about TEXT NOT NULL DEFAULT '',
    args TEXT NOT NULL DEFAULT '', heads TEXT NOT NULL DEFAULT '', said INTEGER NOT NULL DEFAULT 2,
    held INTEGER NOT NULL DEFAULT 2, open INTEGER NOT NULL DEFAULT 0, listed INTEGER NOT NULL DEFAULT 1,
    at REAL NOT NULL DEFAULT 0, PRIMARY KEY (app, name));
CREATE TABLE IF NOT EXISTS ap_calls (n INTEGER PRIMARY KEY AUTOINCREMENT, app TEXT NOT NULL, at REAL NOT NULL,
    by TEXT NOT NULL DEFAULT '', tool TEXT NOT NULL, kind INTEGER NOT NULL DEFAULT 2, args TEXT NOT NULL DEFAULT '',
    ran INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0, why TEXT NOT NULL DEFAULT '',
    en TEXT NOT NULL DEFAULT '', ms INTEGER NOT NULL DEFAULT 0, sent INTEGER NOT NULL DEFAULT 1);
CREATE INDEX IF NOT EXISTS ap_calls_app ON ap_calls (app, n);
";

/// The columns that came after 0.45.2 (or after a table was first made), as they are added to a record of before
/// them. `agent`: `?` is an app nobody said a tools' path of (`/mcp` is tried once it is up), '' one that has none.
/// `bound`: where the app's key, the tools kept and the person's switches belong (`agent::bound_of`; '' not yet
/// known). `sent`: a call kept went to the app (0: refused by the rules, nothing sent).
const ADDED: [(&str, &str, &str); 5] = [
    ("ap_apps", "agent", "agent TEXT NOT NULL DEFAULT '?'"),
    (
        "ap_apps",
        "only_read",
        "only_read INTEGER NOT NULL DEFAULT 0",
    ),
    (
        "ap_apps",
        "away_open",
        "away_open INTEGER NOT NULL DEFAULT 0",
    ),
    ("ap_apps", "bound", "bound TEXT NOT NULL DEFAULT ''"),
    ("ap_calls", "sent", "sent INTEGER NOT NULL DEFAULT 1"),
];
/// Calls kept of an app, three kinds apart so that many of one kind push out none of another: those that changed or
/// could have changed something, or that the person made (`CALLS_KEPT`); a session's reads (`READS_KEPT`); those
/// refused with nothing sent (`REFUSED_KEPT`). A session that asks for many reads or refusals under names it makes
/// up does not wipe out what was done.
pub const READS_KEPT: usize = 300;
pub const REFUSED_KEPT: usize = 200;
/// Which of the three a call kept is, as SQL says it of a row of `ap_calls` (`Kind::Reads` is 0).
const CALL_CLASS: &str = "(CASE WHEN sent = 0 THEN 0 WHEN kind = 0 AND by != '' THEN 1 ELSE 2 END)";

/// The names of the columns of TABLE.
fn columns(c: &Connection, table: &str) -> anyhow::Result<Vec<String>> {
    let mut q = c.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = q.query_map([], |r| r.get::<_, String>(1))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The part's tables made in the record where they are not yet, and what a record of before them lacks added.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        for (table, name, how) in ADDED {
            if !columns(c, table)?.iter().any(|h| h == name) {
                c.execute(&format!("ALTER TABLE {table} ADD COLUMN {how}"), [])?;
                if name == "away_open" {
                    // (what the person added before there was this switch they had opened by adding it: an address
                    // elsewhere is looked at as before. What sessions added waits for the person)
                    c.execute("UPDATE ap_apps SET away_open = 1 WHERE by = ''", [])?;
                }
            }
        }
        // (what an app that is gone left: 0.45.2 takes an app away without its tools and calls)
        c.execute(
            "DELETE FROM ap_tools WHERE app NOT IN (SELECT id FROM ap_apps)",
            [],
        )?;
        c.execute(
            "DELETE FROM ap_calls WHERE app NOT IN (SELECT id FROM ap_apps)",
            [],
        )?;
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
    /// The path of its tools' address (`/mcp`), '' when it has none, `?` while nobody said (tried once it is up).
    pub agent: String,
    /// Sessions only read: its tools that change something are the person's alone.
    pub only_read: bool,
    /// For an app that is not on this machine: the person opened it, and the deck sends its requests there. Until
    /// then nothing is sent to it.
    pub away_open: bool,
    /// Where its key, the tools kept and the person's switches belong (`agent::bound_of` when they were last its
    /// own; '' not yet known): an address changed where this program did not see it (by 0.45.2, between two runs of
    /// this one) is told by it.
    pub bound: String,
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

    /// The path of its tools' address, when it has one that was said or found.
    pub fn tools_path(&self) -> Option<&str> {
        self.agent.starts_with('/').then_some(self.agent.as_str())
    }
}

const COLS: &str = "id, name, folder, run, build, test, port, path, url, wanted, by, tell, made, at, pid, born, \
                    started, rev, ran, failing, say, level, said_at, dep_at, dep_ok, dep_what, dep_en, agent, \
                    only_read, away_open, bound";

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
        agent: r.get(27)?,
        only_read: r.get::<_, i64>(28)? != 0,
        away_open: r.get::<_, i64>(29)? != 0,
        bound: r.get(30)?,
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
        "INSERT INTO ap_apps (id, name, key, folder, run, build, test, port, path, url, wanted, by, tell, made, at, \
         agent, bound) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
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
            a.at,
            a.agent,
            a.bound
        ],
    )?;
    Ok(())
}

/// What a person or a session may change of an app, written: its name, folder, commands, port, path, address, the
/// path of its tools, who has it and who is told. (Whether sessions only read is the person's alone: `only_read`.)
pub fn set_in(c: &Connection, a: &App) -> anyhow::Result<()> {
    c.execute(
        "UPDATE ap_apps SET name = ?2, key = ?3, folder = ?4, run = ?5, build = ?6, test = ?7, port = ?8, path = ?9, \
         url = ?10, by = ?11, tell = ?12, at = ?13, agent = ?14, bound = ?15 WHERE id = ?1",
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
            a.at,
            a.agent,
            a.bound
        ],
    )?;
    Ok(())
}

/// Where the app's key, the tools kept and the person's switches belong from here on (`App::bound`).
pub fn set_bound_in(c: &Connection, id: &str, bound: &str) -> anyhow::Result<()> {
    c.execute(
        "UPDATE ap_apps SET bound = ?2 WHERE id = ?1",
        params![id, bound],
    )?;
    Ok(())
}

/// The tools kept of the app forgotten, and with them what the person opened to sessions: its tools' path changed,
/// and what answers at the new one may be another app of the same server.
pub fn tools_anew_in(c: &Connection, id: &str) -> anyhow::Result<()> {
    c.execute("DELETE FROM ap_tools WHERE app = ?1", params![id])?;
    Ok(())
}

/// The path of the app's tools' address: '' none, `?` not said.
pub fn set_agent(book: &Book, id: &str, agent: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_apps SET agent = ?2 WHERE id = ?1",
            params![id, agent],
        )?;
        Ok(())
    })
}

/// The path `?` (not said) becomes PATH, found to answer: only where nobody said another meanwhile.
pub fn found_agent(book: &Book, id: &str, path: &str) -> anyhow::Result<bool> {
    book.tx(|c| {
        let n = c.execute(
            "UPDATE ap_apps SET agent = ?2 WHERE id = ?1 AND agent = '?'",
            params![id, path],
        )?;
        Ok(n == 1)
    })
}

/// Whether sessions only read the app's tools (the person's switch).
pub fn set_only_read(book: &Book, id: &str, on: bool) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE ap_apps SET only_read = ?2 WHERE id = ?1",
            params![id, on as i64],
        )?;
        Ok(())
    })
}

/// Whether the deck sends anything to an app that is not on this machine (the person's switch).
pub fn set_away_open(book: &Book, id: &str, on: bool) -> anyhow::Result<()> {
    book.tx(|c| away_open_in(c, id, on))
}

pub fn away_open_in(c: &Connection, id: &str, on: bool) -> anyhow::Result<()> {
    c.execute(
        "UPDATE ap_apps SET away_open = ?2 WHERE id = ?1",
        params![id, on as i64],
    )?;
    Ok(())
}

/// An app whose address is no longer the one it had begins anew: what was kept of the tools at the old address goes
/// (the kinds held, what the person opened to sessions), and one that is elsewhere is closed until the person opens
/// it again. Its calls stay: they were made.
pub fn anew_in(c: &Connection, id: &str) -> anyhow::Result<()> {
    c.execute("DELETE FROM ap_tools WHERE app = ?1", params![id])?;
    c.execute(
        "UPDATE ap_apps SET away_open = 0 WHERE id = ?1",
        params![id],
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

/// An app taken out of the record, with its events, its tools and its calls.
pub fn drop_in(c: &Connection, id: &str) -> anyhow::Result<()> {
    c.execute("DELETE FROM ap_events WHERE app = ?1", params![id])?;
    c.execute("DELETE FROM ap_tools WHERE app = ?1", params![id])?;
    c.execute("DELETE FROM ap_calls WHERE app = ?1", params![id])?;
    c.execute("DELETE FROM ap_apps WHERE id = ?1", params![id])?;
    Ok(())
}

// ---------- the tools of an app, and its calls ----------

/// A tool of an app as it is kept. Kinds are 0 reads, 1 changes, 2 cannot be undone (`tools::Kind`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    /// Its sentence, one line, cut.
    pub about: String,
    /// The schema of its arguments, as JSON text (cut where it is too large: then no JSON).
    pub args: String,
    /// The arguments it asks to see as headers of a call (`x-mcp-header`): JSON `[[name, [path…]]…]`.
    pub heads: String,
    pub said: i64,
    pub held: i64,
    /// The person opened it to sessions (for one that cannot be undone).
    pub open: bool,
    /// In the app's last list.
    pub listed: bool,
    pub at: f64,
}

fn tool_of(r: &Row) -> rusqlite::Result<Tool> {
    Ok(Tool {
        name: r.get(0)?,
        about: r.get(1)?,
        args: r.get(2)?,
        heads: r.get(3)?,
        said: r.get(4)?,
        held: r.get(5)?,
        open: r.get::<_, i64>(6)? != 0,
        listed: r.get::<_, i64>(7)? != 0,
        at: r.get(8)?,
    })
}

const TOOL_COLS: &str = "name, about, args, heads, said, held, open, listed, at";

/// The tools of an app: those listed last first, each in the order of its row.
pub fn tools(book: &Book, app: &str) -> anyhow::Result<Vec<Tool>> {
    book.read(|c| {
        let mut q = c.prepare(&format!(
            "SELECT {TOOL_COLS} FROM ap_tools WHERE app = ?1 ORDER BY listed DESC, rowid"
        ))?;
        let rows = q.query_map(params![app], tool_of)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

pub fn tool(book: &Book, app: &str, name: &str) -> anyhow::Result<Option<Tool>> {
    book.read(|c| {
        Ok(c.query_row(
            &format!("SELECT {TOOL_COLS} FROM ap_tools WHERE app = ?1 AND name = ?2"),
            params![app, name],
            tool_of,
        )
        .optional()?)
    })
}

/// How many tools each app had in its last list.
pub fn tools_listed(book: &Book) -> anyhow::Result<HashMap<String, i64>> {
    book.read(|c| {
        let mut q =
            c.prepare("SELECT app, COUNT(*) FROM ap_tools WHERE listed = 1 GROUP BY app")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
    })
}

/// A tool as the app said it now: what is said, with the kind it is held at raised to what it says where that is
/// stronger (a tool that is new is taken at its word); listed. Only where the app is still there.
pub fn tool_said(c: &Connection, app: &str, t: &Tool) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO ap_tools (app, name, about, args, heads, said, held, open, listed, at) \
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?6, 0, 1, ?7 WHERE EXISTS (SELECT 1 FROM ap_apps WHERE id = ?1) \
         ON CONFLICT (app, name) DO UPDATE SET about = excluded.about, args = excluded.args, \
         heads = excluded.heads, said = excluded.said, held = MAX(held, excluded.said), listed = 1, at = excluded.at",
        params![app, t.name, t.about, t.args, t.heads, t.said, t.at],
    )?;
    Ok(())
}

/// The tools of an app that are not in NAMES are no longer listed (their rows stay: what they are held at too).
pub fn tools_unlisted(c: &Connection, app: &str, names: &[String]) -> anyhow::Result<()> {
    let listed = serde_json::to_string(names)?;
    c.execute(
        "UPDATE ap_tools SET listed = 0 WHERE app = ?1 AND name NOT IN (SELECT value FROM json_each(?2))",
        params![app, listed],
    )?;
    Ok(())
}

/// Rows of tools an app no longer lists that are held at what reads only, past MOST rows of the app, the oldest
/// first: what such a tool was held at is no stronger than what a tool that comes back is taken at. Rows held at
/// more are never dropped while the app is there. How many rows the app has after.
pub fn tools_thinned(c: &Connection, app: &str, most: usize) -> anyhow::Result<usize> {
    let n: i64 = c.query_row(
        "SELECT COUNT(*) FROM ap_tools WHERE app = ?1",
        params![app],
        |r| r.get(0),
    )?;
    let over = (n as usize).saturating_sub(most);
    if over > 0 {
        c.execute(
            "DELETE FROM ap_tools WHERE rowid IN (SELECT rowid FROM ap_tools WHERE app = ?1 AND listed = 0 \
             AND held = 0 ORDER BY at, rowid LIMIT ?2)",
            params![app, over as i64],
        )?;
    }
    let n: i64 = c.query_row(
        "SELECT COUNT(*) FROM ap_tools WHERE app = ?1",
        params![app],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

/// Whether sessions may use the tool (one that cannot be undone): the person's switch. Whether there is such a tool.
pub fn tool_open(book: &Book, app: &str, name: &str, on: bool) -> anyhow::Result<bool> {
    book.tx(|c| {
        let n = c.execute(
            "UPDATE ap_tools SET open = ?3 WHERE app = ?1 AND name = ?2",
            params![app, name, on as i64],
        )?;
        Ok(n == 1)
    })
}

/// The person takes the tool's weaker word: it is held from now on at what it says now. Whether there is such a
/// tool.
pub fn kind_taken(book: &Book, app: &str, name: &str) -> anyhow::Result<bool> {
    book.tx(|c| {
        let n = c.execute(
            "UPDATE ap_tools SET held = said WHERE app = ?1 AND name = ?2",
            params![app, name],
        )?;
        Ok(n == 1)
    })
}

/// A call of a tool, as it is kept.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Call {
    pub at: f64,
    /// Who asked: the session's name, as it said it.
    pub by: String,
    pub tool: String,
    /// The kind it was held at when it was asked.
    pub kind: i64,
    /// The first `CALL_ARGS_KEPT` characters of the arguments, as JSON.
    pub args: String,
    /// The app ran the tool (whether the tool then said it failed or not).
    pub ran: bool,
    /// The tool said it failed.
    pub failed: bool,
    /// Why it did not run (or what went wrong), in both languages.
    pub why: String,
    pub en: String,
    pub ms: i64,
    /// It went to the app (false: refused by the rules or the limits, nothing sent).
    pub sent: bool,
}

/// A call kept, the oldest of its kind past what is kept of it taken away (`CALL_CLASS`). Only where the app is
/// still there.
pub fn call_kept(book: &Book, app: &str, k: &Call) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO ap_calls (app, at, by, tool, kind, args, ran, failed, why, en, ms, sent) \
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12 WHERE EXISTS (SELECT 1 FROM ap_apps WHERE id = ?1)",
            params![
                app,
                k.at,
                k.by,
                k.tool,
                k.kind,
                k.args,
                k.ran as i64,
                k.failed as i64,
                k.why,
                k.en,
                k.ms,
                k.sent as i64
            ],
        )?;
        let (class, most) = match (k.sent, k.kind == 0 && !k.by.is_empty()) {
            (false, _) => (0, REFUSED_KEPT),
            (true, true) => (1, READS_KEPT),
            (true, false) => (2, CALLS_KEPT),
        };
        c.execute(
            &format!(
                "DELETE FROM ap_calls WHERE app = ?1 AND {CALL_CLASS} = ?3 AND n <= \
                 (SELECT n FROM ap_calls WHERE app = ?1 AND {CALL_CLASS} = ?3 ORDER BY n DESC LIMIT 1 OFFSET ?2)"
            ),
            params![app, most as i64, class],
        )?;
        Ok(())
    })
}

/// The newest N calls of an app, the newest first.
pub fn calls(book: &Book, app: &str, n: usize) -> anyhow::Result<Vec<Call>> {
    book.read(|c| {
        let mut q = c.prepare(
            "SELECT at, by, tool, kind, args, ran, failed, why, en, ms, sent FROM ap_calls WHERE app = ?1 \
             ORDER BY n DESC LIMIT ?2",
        )?;
        let rows = q.query_map(params![app, n as i64], |r| {
            Ok(Call {
                at: r.get(0)?,
                by: r.get(1)?,
                tool: r.get(2)?,
                kind: r.get(3)?,
                args: r.get(4)?,
                ran: r.get::<_, i64>(5)? != 0,
                failed: r.get::<_, i64>(6)? != 0,
                why: r.get(7)?,
                en: r.get(8)?,
                ms: r.get(9)?,
                sent: r.get::<_, i64>(10)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}
