//! What the plugin keeps, in the sessions' record (tables beginning `nw_`, made as the plugin loads):
//!
//! - `nw_letters`: each newsletter, as JSON (`Letter::json`), by its id and when it was made;
//! - `nw_issues`: each issue, of a newsletter, by its number: how it was asked for (by the clock and for which slot,
//!   or by hand), where it stands (`making`, `done`, `failed`, `stopped`), the days it covers, its title and lead, why
//!   it failed, the steps of its making as last kept, and what it took;
//! - `nw_items`: each item of an issue, in its order, with the address its picture was fetched from (an email shows
//!   the picture by it: a mail reader cannot reach the deck's copy);
//! - `nw_seen`: the addresses (made comparable, `make::comparable`) a newsletter's issues carried, so that no later
//!   issue carries one again;
//! - `nw_ratings`: the person's rating of an item (赞 / 踩, a score, a line of why);
//! - `nw_slots`: each slot of the clock a newsletter was made for, kept across a restart so that a slot is made once;
//! - `nw_trust`: the person's own search files switched on, each by the SHA-256 of the bytes it was switched on for (a
//!   send file's as `send:ID`);
//! - `nw_sent`: each sending, one kind of an issue (or of a test) handed to one send service: by whom (`clock`, `hand`,
//!   `test`), where it stands (`sending`, `sent`, `partly`, `maybe`, `failed`, `skipped`), how many recipients, and what
//!   became of each (the recipient, taken, maybe taken, or why not);
//! - `nw_meta`: anything else the plugin keeps by a key (what a send service sends from, `send_from:ID`).
//!
//! No secret is kept here: a search or send service's key and account are in the secrets' own layer, and a text from
//! outside that could hold one is kept with it taken out.

use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use sturnus_store::Book;

use super::Letter;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS nw_letters (id TEXT PRIMARY KEY, made REAL NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS nw_issues (
  id TEXT PRIMARY KEY, letter TEXT NOT NULL, n INTEGER NOT NULL, slot TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL DEFAULT 'hand', state TEXT NOT NULL, begun REAL NOT NULL, ended REAL NOT NULL DEFAULT 0,
  since TEXT NOT NULL DEFAULT '', until TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '',
  lead TEXT NOT NULL DEFAULT '', why TEXT NOT NULL DEFAULT '', steps TEXT NOT NULL DEFAULT '{}',
  took TEXT NOT NULL DEFAULT '{}');
CREATE INDEX IF NOT EXISTS nw_issues_letter ON nw_issues (letter, begun);
CREATE TABLE IF NOT EXISTS nw_items (
  id TEXT PRIMARY KEY, issue TEXT NOT NULL, letter TEXT NOT NULL, pos INTEGER NOT NULL, topic TEXT NOT NULL,
  topic_name TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, why TEXT NOT NULL, url TEXT NOT NULL,
  host TEXT NOT NULL, site TEXT NOT NULL, said_when TEXT NOT NULL, image TEXT NOT NULL, checked INTEGER NOT NULL,
  at REAL NOT NULL, image_url TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS nw_items_issue ON nw_items (issue, pos);
CREATE TABLE IF NOT EXISTS nw_seen (letter TEXT NOT NULL, key TEXT NOT NULL, at REAL NOT NULL,
  PRIMARY KEY (letter, key));
CREATE TABLE IF NOT EXISTS nw_ratings (
  item TEXT PRIMARY KEY, letter TEXT NOT NULL, topic TEXT NOT NULL, host TEXT NOT NULL, thumb INTEGER NOT NULL,
  score INTEGER NOT NULL, why TEXT NOT NULL, at REAL NOT NULL);
CREATE INDEX IF NOT EXISTS nw_ratings_letter ON nw_ratings (letter, at);
CREATE TABLE IF NOT EXISTS nw_slots (letter TEXT NOT NULL, slot TEXT NOT NULL, at REAL NOT NULL,
  tries INTEGER NOT NULL, how TEXT NOT NULL, PRIMARY KEY (letter, slot));
CREATE TABLE IF NOT EXISTS nw_trust (id TEXT PRIMARY KEY, sha TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS nw_sent (
  id TEXT PRIMARY KEY, letter TEXT NOT NULL, issue TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL,
  service TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', by TEXT NOT NULL, state TEXT NOT NULL, begun REAL NOT NULL,
  ended REAL NOT NULL DEFAULT 0, count INTEGER NOT NULL DEFAULT 0, results TEXT NOT NULL DEFAULT '[]',
  why TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS nw_sent_letter ON nw_sent (letter, begun);
CREATE INDEX IF NOT EXISTS nw_sent_issue ON nw_sent (issue, by);
CREATE TABLE IF NOT EXISTS nw_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        // (a record made before the items kept their pictures' addresses: nothing was released so, but a trial's
        // record may be one)
        let has: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('nw_items') WHERE name = 'image_url')",
            [],
            |r| r.get(0),
        )?;
        if !has {
            c.execute(
                "ALTER TABLE nw_items ADD COLUMN image_url TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        Ok(())
    })
}

/// Every newsletter the record holds that can be read as one, in the order they were made.
pub fn letters(book: &Book) -> anyhow::Result<Vec<Letter>> {
    book.read(|c| {
        let mut st = c.prepare("SELECT body FROM nw_letters ORDER BY made, id")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = vec![];
        for r in rows {
            if let Some(l) = serde_json::from_str::<Value>(&r?)
                .ok()
                .as_ref()
                .and_then(Letter::of)
            {
                out.push(l);
            }
        }
        Ok(out)
    })
}

pub fn letter(book: &Book, id: &str) -> anyhow::Result<Option<Letter>> {
    let body: Option<String> = book.read(|c| {
        Ok(
            c.query_row("SELECT body FROM nw_letters WHERE id = ?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?,
        )
    })?;
    Ok(body
        .and_then(|b| serde_json::from_str::<Value>(&b).ok())
        .as_ref()
        .and_then(Letter::of)
        .filter(|l| l.id == id))
}

/// L kept, in the place of what was kept of it.
pub fn letter_put(book: &Book, l: &Letter) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO nw_letters (id, made, body) VALUES (?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET body = excluded.body",
            params![l.id, l.made, l.json().to_string()],
        )?;
        Ok(())
    })
}

/// The newsletter ID changed by CHANGE over what is kept of it now, read and kept in one step: nothing another action
/// kept in between is lost (a form saved from a copy read a moment earlier would otherwise put back, say, a sending
/// just changed), and one that was removed meanwhile (while a model was answering, say) stays removed. Every change
/// of a newsletter that is there goes through here. Whether there was one.
pub fn letter_change(
    book: &Book,
    id: &str,
    change: impl FnOnce(&mut Letter),
) -> anyhow::Result<bool> {
    book.tx(|c| {
        let body: Option<String> = c
            .query_row("SELECT body FROM nw_letters WHERE id = ?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        let Some(mut l) = body
            .and_then(|b| serde_json::from_str::<Value>(&b).ok())
            .as_ref()
            .and_then(Letter::of)
            .filter(|l| l.id == id)
        else {
            return Ok(false);
        };
        change(&mut l);
        c.execute(
            "UPDATE nw_letters SET body = ? WHERE id = ?",
            params![l.json().to_string(), l.id],
        )?;
        Ok(true)
    })
}

/// The newsletter ID taken away, with its issues, their items, its ratings, what it has seen, its slots and its
/// sendings. Whether there was one.
pub fn letter_drop(book: &Book, id: &str) -> anyhow::Result<bool> {
    book.tx(|c| {
        let had = c.execute("DELETE FROM nw_letters WHERE id = ?", [id])? > 0;
        for t in [
            "nw_items",
            "nw_issues",
            "nw_ratings",
            "nw_seen",
            "nw_slots",
            "nw_sent",
        ] {
            c.execute(&format!("DELETE FROM {t} WHERE letter = ?"), [id])?;
        }
        Ok(had)
    })
}

// ---------- issues and items ----------

/// An issue as kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Issue {
    pub id: String,
    pub letter: String,
    pub n: i64,
    /// The clock's slot it was made for ('' by hand), and how it was asked for: `clock` or `hand`.
    pub slot: String,
    pub by: String,
    /// `making`, `done`, `failed` or `stopped`.
    pub state: String,
    pub begun: f64,
    pub ended: f64,
    /// The days it covers, `YYYY-MM-DD`.
    pub since: String,
    pub until: String,
    pub title: String,
    pub lead: String,
    /// Why it failed or stopped, in Chinese and in English.
    pub why: Option<(String, String)>,
    /// Its steps as last kept, and what it took.
    pub steps: Value,
    pub took: Value,
}

/// An item as kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub issue: String,
    pub letter: String,
    pub pos: i64,
    pub topic: String,
    pub topic_name: String,
    pub title: String,
    pub summary: String,
    pub why: String,
    pub url: String,
    pub host: String,
    pub site: String,
    /// When it was published, as the search or the page said it ('' unknown).
    pub when: String,
    /// The kept picture's name ('' none), and the address it was fetched from ('' none).
    pub image: String,
    pub image_url: String,
    /// Whether its page was fetched and answered.
    pub checked: bool,
    pub at: f64,
}

const ISSUE_COLS: &str =
    "id, letter, n, slot, by, state, begun, ended, since, until, title, lead, why, steps, took";

fn issue_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Issue> {
    let json = |s: String| serde_json::from_str::<Value>(&s).unwrap_or(Value::Null);
    let why: String = r.get(12)?;
    Ok(Issue {
        id: r.get(0)?,
        letter: r.get(1)?,
        n: r.get(2)?,
        slot: r.get(3)?,
        by: r.get(4)?,
        state: r.get(5)?,
        begun: r.get(6)?,
        ended: r.get(7)?,
        since: r.get(8)?,
        until: r.get(9)?,
        title: r.get(10)?,
        lead: r.get(11)?,
        why: serde_json::from_str::<(String, String)>(&why).ok(),
        steps: json(r.get(13)?),
        took: json(r.get(14)?),
    })
}

const ITEM_COLS: &str = "id, issue, letter, pos, topic, topic_name, title, summary, why, url, host, site, said_when, image, checked, at, image_url";

fn item_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        issue: r.get(1)?,
        letter: r.get(2)?,
        pos: r.get(3)?,
        topic: r.get(4)?,
        topic_name: r.get(5)?,
        title: r.get(6)?,
        summary: r.get(7)?,
        why: r.get(8)?,
        url: r.get(9)?,
        host: r.get(10)?,
        site: r.get(11)?,
        when: r.get(12)?,
        image: r.get(13)?,
        checked: r.get::<_, i64>(14)? != 0,
        at: r.get(15)?,
        image_url: r.get(16)?,
    })
}

/// An issue begun for the newsletter LETTER: numbered one after its last, kept as being made. Its number.
pub fn issue_begin(book: &Book, i: &Issue) -> anyhow::Result<i64> {
    book.tx(|c| {
        let n: i64 = c.query_row(
            "SELECT COALESCE(MAX(n), 0) + 1 FROM nw_issues WHERE letter = ? AND state = 'done'",
            [&i.letter],
            |r| r.get(0),
        )?;
        c.execute(
            "INSERT INTO nw_issues (id, letter, n, slot, by, state, begun, since, until, steps)
             VALUES (?, ?, ?, ?, ?, 'making', ?, ?, ?, ?)",
            params![
                i.id,
                i.letter,
                n,
                i.slot,
                i.by,
                i.begun,
                i.since,
                i.until,
                i.steps.to_string()
            ],
        )?;
        Ok(n)
    })
}

/// Every newsletter's made issues numbered from 1 in the order they were made, once in the life of a record: until
/// 0.56.0 a run that failed took a number too, and the page, which shows none of those, went from 1 to 3. How many
/// numbers were changed.
pub fn renumber(book: &Book) -> anyhow::Result<usize> {
    if meta(book, "renumbered")?.is_some() {
        return Ok(0);
    }
    let n = book.tx(|c| {
        Ok(c.execute(
            "UPDATE nw_issues SET n = made.k
             FROM (SELECT id, ROW_NUMBER() OVER (PARTITION BY letter ORDER BY begun, n) AS k
                   FROM nw_issues WHERE state = 'done') AS made
             WHERE nw_issues.id = made.id AND nw_issues.n != made.k",
            [],
        )?)
    })?;
    meta_set(book, "renumbered", &serde_json::json!(true))?;
    Ok(n)
}

/// The steps of the issue ID as they stand now (kept so that a page asked anew, or a deck started anew, sees them).
pub fn issue_steps(book: &Book, id: &str, steps: &Value) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE nw_issues SET steps = ? WHERE id = ? AND state = 'making'",
            params![steps.to_string(), id],
        )?;
        Ok(())
    })
}

/// The issue ID ended as STATE (`failed`, `stopped`) at AT, for WHY.
pub fn issue_end(
    book: &Book,
    id: &str,
    state: &str,
    at: f64,
    why: &(String, String),
    took: &Value,
) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "UPDATE nw_issues SET state = ?, ended = ?, why = ?, took = ? WHERE id = ?",
            params![state, at, serde_json::to_string(why)?, took.to_string(), id],
        )?;
        Ok(())
    })
}

/// The issue I made: its title, lead and what it took, its ITEMS, and the addresses now seen (KEYS), in one step.
pub fn issue_done(book: &Book, i: &Issue, items: &[Item], keys: &[String]) -> anyhow::Result<()> {
    book.tx(|c| {
        // (its newsletter was removed while it was being made: nothing of it is kept)
        let there: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM nw_letters WHERE id = ?)",
            [&i.letter],
            |r| r.get(0),
        )?;
        if !there {
            c.execute("DELETE FROM nw_issues WHERE id = ?", [&i.id])?;
            return Ok(());
        }
        let mut st = c.prepare(&format!(
            "INSERT INTO nw_items ({ITEM_COLS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))?;
        for x in items {
            st.execute(params![
                x.id, x.issue, x.letter, x.pos, x.topic, x.topic_name, x.title, x.summary, x.why, x.url, x.host,
                x.site, x.when, x.image, x.checked as i64, x.at, x.image_url
            ])?;
        }
        let mut seen = c.prepare(
            "INSERT INTO nw_seen (letter, key, at) VALUES (?, ?, ?) ON CONFLICT (letter, key) DO UPDATE SET at = excluded.at",
        )?;
        for k in keys {
            seen.execute(params![i.letter, k, i.ended])?;
        }
        // (its number is the one after the last that was made, also where another was made since this one began)
        c.execute(
            "UPDATE nw_issues SET state = 'done', ended = ?, title = ?, lead = ?, why = '', took = ?, steps = ?,
             n = (SELECT COALESCE(MAX(d.n), 0) + 1 FROM nw_issues d WHERE d.letter = nw_issues.letter AND d.state = 'done')
             WHERE id = ?",
            params![i.ended, i.title, i.lead, i.took.to_string(), i.steps.to_string(), i.id],
        )?;
        Ok(())
    })
}

pub fn issue(book: &Book, id: &str) -> anyhow::Result<Option<Issue>> {
    book.read(|c| {
        Ok(c.query_row(
            &format!("SELECT {ISSUE_COLS} FROM nw_issues WHERE id = ?"),
            [id],
            issue_of,
        )
        .optional()?)
    })
}

/// The issues of LETTER, the newest first, MOST at most.
pub fn issues(book: &Book, letter: &str, most: usize) -> anyhow::Result<Vec<Issue>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {ISSUE_COLS} FROM nw_issues WHERE letter = ? ORDER BY begun DESC, n DESC LIMIT ?"
        ))?;
        let rows = st.query_map(params![letter, most as i64], issue_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// The issues of LETTER there is something to read of, and the one being made, the newest first, MOST at most.
pub fn issues_made(book: &Book, letter: &str, most: usize) -> anyhow::Result<Vec<Issue>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {ISSUE_COLS} FROM nw_issues WHERE letter = ? AND state IN ('done', 'making')
             ORDER BY begun DESC, n DESC LIMIT ?"
        ))?;
        let rows = st.query_map(params![letter, most as i64], issue_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// The newest issue of LETTER that the clock made.
pub fn last_by_clock(book: &Book, letter: &str) -> anyhow::Result<Option<Issue>> {
    book.read(|c| {
        Ok(c.query_row(
            &format!(
                "SELECT {ISSUE_COLS} FROM nw_issues WHERE letter = ? AND state = 'done' AND by = 'clock'
                 ORDER BY begun DESC, n DESC LIMIT 1"
            ),
            [letter],
            issue_of,
        )
        .optional()?)
    })
}

/// When the last issue of LETTER that was made began.
pub fn last_done(book: &Book, letter: &str) -> anyhow::Result<Option<f64>> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT MAX(begun) FROM nw_issues WHERE letter = ? AND state = 'done'",
            [letter],
            |r| r.get::<_, Option<f64>>(0),
        )?)
    })
}

/// How many issues of LETTER were asked for by hand since SINCE.
pub fn by_hand_since(book: &Book, letter: &str, since: f64) -> anyhow::Result<i64> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT COUNT(*) FROM nw_issues WHERE letter = ? AND by = 'hand' AND begun >= ?",
            params![letter, since],
            |r| r.get(0),
        )?)
    })
}

/// The items of the issue ISSUE, in their order.
pub fn items(book: &Book, issue: &str) -> anyhow::Result<Vec<Item>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM nw_items WHERE issue = ? ORDER BY pos, id"
        ))?;
        let rows = st.query_map([issue], item_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

pub fn item(book: &Book, id: &str) -> anyhow::Result<Option<Item>> {
    book.read(|c| {
        Ok(c.query_row(
            &format!("SELECT {ITEM_COLS} FROM nw_items WHERE id = ?"),
            [id],
            item_of,
        )
        .optional()?)
    })
}

/// The addresses an issue of LETTER carried (made comparable).
pub fn seen(book: &Book, letter: &str) -> anyhow::Result<std::collections::HashSet<String>> {
    book.read(|c| {
        let mut st = c.prepare("SELECT key FROM nw_seen WHERE letter = ?")?;
        let rows = st.query_map([letter], |r| r.get::<_, String>(0))?;
        // (as addresses are made comparable now: those kept by an earlier version may hold what is left out since)
        rows.map(|k| {
            let k = k?;
            Ok(super::make::comparable(&format!("https://{k}")).unwrap_or(k))
        })
        .collect()
    })
}

/// What a deck that ended left being made: those issues said as failed for WHY at AT, and the clock's slots they were
/// for as failed then (so that the one more try comes half an hour later). How many.
pub fn interrupted(book: &Book, why: &(String, String), at: f64) -> anyhow::Result<usize> {
    book.tx(|c| {
        // (its issue was made, and only that the slot is over was not written any more: not made again)
        c.execute(
            "UPDATE nw_slots SET how = 'done' WHERE how = 'queued' AND EXISTS
             (SELECT 1 FROM nw_issues i WHERE i.letter = nw_slots.letter AND i.slot = nw_slots.slot
              AND i.by = 'clock' AND i.state = 'done')",
            [],
        )?;
        // (the same of one the person stopped)
        c.execute(
            "UPDATE nw_slots SET how = 'stopped' WHERE how = 'queued' AND 'stopped' =
             (SELECT i.state FROM nw_issues i WHERE i.letter = nw_slots.letter AND i.slot = nw_slots.slot
              AND i.by = 'clock' ORDER BY i.begun DESC LIMIT 1)",
            [],
        )?;
        c.execute(
            "UPDATE nw_slots SET how = 'failed', at = ? WHERE how = 'queued'",
            [at],
        )?;
        Ok(c.execute(
            "UPDATE nw_issues SET state = 'failed', ended = ?, why = ? WHERE state = 'making'",
            params![at, serde_json::to_string(why)?],
        )?)
    })
}

// ---------- ratings ----------

const RATING_COLS: &str = "r.item, r.letter, r.topic, r.host, r.thumb, r.score, r.why, r.at, i.title, i.topic_name, i.site";

/// The ratings of the newsletter LETTER, with what each is of, the newest first.
pub fn ratings(book: &Book, letter: &str) -> anyhow::Result<Vec<crate::rate::Rating>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {RATING_COLS} FROM nw_ratings r LEFT JOIN nw_items i ON i.id = r.item WHERE r.letter = ? ORDER BY r.at DESC, r.item"
        ))?;
        let rows = st.query_map([letter], crate::rate::rating_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// The ratings of the items of the issue ISSUE, by the item's id.
pub fn ratings_of_issue(
    book: &Book,
    issue: &str,
) -> anyhow::Result<std::collections::HashMap<String, crate::rate::Rating>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {RATING_COLS} FROM nw_ratings r JOIN nw_items i ON i.id = r.item WHERE i.issue = ?"
        ))?;
        let rows = st.query_map([issue], crate::rate::rating_row)?;
        let mut out = std::collections::HashMap::new();
        for r in rows {
            let r = r?;
            out.insert(r.item.clone(), r);
        }
        Ok(out)
    })
}

pub fn rating_put(book: &Book, r: &crate::rate::Rating) -> anyhow::Result<()> {
    book.tx(|c| {
        crate::rate::put(c, r)?;
        Ok(())
    })
}

pub fn rating_drop(book: &Book, item: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute("DELETE FROM nw_ratings WHERE item = ?", [item])?;
        Ok(())
    })
}

// ---------- the clock's slots ----------

/// A slot of the clock as kept: when it was last dealt with, how many tries it had, and what became of it
/// (`queued`, `done`, `failed`, `stopped`).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub at: f64,
    pub tries: i64,
    pub how: String,
}

pub fn slot(book: &Book, letter: &str, slot: &str) -> anyhow::Result<Option<Slot>> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT at, tries, how FROM nw_slots WHERE letter = ? AND slot = ?",
            [letter, slot],
            |r| {
                Ok(Slot {
                    at: r.get(0)?,
                    tries: r.get(1)?,
                    how: r.get(2)?,
                })
            },
        )
        .optional()?)
    })
}

pub fn slot_put(book: &Book, letter: &str, slot: &str, s: &Slot) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO nw_slots (letter, slot, at, tries, how) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (letter, slot) DO UPDATE SET at = excluded.at, tries = excluded.tries, how = excluded.how",
            params![letter, slot, s.at, s.tries, s.how],
        )?;
        Ok(())
    })
}

/// The SHA-256 the person's own search file ID was switched on for, when it was.
pub fn trust(book: &Book, id: &str) -> anyhow::Result<Option<String>> {
    book.read(|c| {
        Ok(
            c.query_row("SELECT sha FROM nw_trust WHERE id = ?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?,
        )
    })
}

pub fn trust_put(book: &Book, id: &str, sha: &str, at: f64) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "INSERT INTO nw_trust (id, sha, at) VALUES (?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET sha = excluded.sha, at = excluded.at",
            params![id, sha, at],
        )?;
        Ok(())
    })
}

pub fn trust_drop(book: &Book, id: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute("DELETE FROM nw_trust WHERE id = ?", [id])?;
        Ok(())
    })
}

/// What the plugin keeps under KEY, read as JSON (none when it keeps nothing there, or what it keeps is no JSON).
pub fn meta(book: &Book, key: &str) -> anyhow::Result<Option<Value>> {
    let raw: Option<String> = book.read(|c| {
        Ok(
            c.query_row("SELECT value FROM nw_meta WHERE key = ?", [key], |r| {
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
            "INSERT INTO nw_meta (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )?;
        Ok(())
    })
}

// ---------- the sendings ----------

/// A sending as kept: one kind (`email`, `sms`) of an issue ('' for a test) of a newsletter, handed to one send
/// service (its id and name), by whom (`clock`, `hand`, `test`), where it stands (`sending`, `sent`, `partly`,
/// `maybe`: none known taken and some may have been, `failed`, `skipped`), when it began and ended, how many
/// recipients, what became of each (`[{to, ok, status, tries, maybe, why}]`), and why it failed, may have gone or was
/// skipped, in Chinese and in English.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sent {
    pub id: String,
    pub letter: String,
    pub issue: String,
    pub kind: String,
    pub service: String,
    pub name: String,
    pub by: String,
    pub state: String,
    pub begun: f64,
    pub ended: f64,
    pub count: i64,
    pub results: Value,
    pub why: Option<(String, String)>,
}

const SENT_COLS: &str =
    "id, letter, issue, kind, service, name, by, state, begun, ended, count, results, why";

fn sent_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Sent> {
    let why: String = r.get(12)?;
    Ok(Sent {
        id: r.get(0)?,
        letter: r.get(1)?,
        issue: r.get(2)?,
        kind: r.get(3)?,
        service: r.get(4)?,
        name: r.get(5)?,
        by: r.get(6)?,
        state: r.get(7)?,
        begun: r.get(8)?,
        ended: r.get(9)?,
        count: r.get(10)?,
        results: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or(Value::Null),
        why: serde_json::from_str::<(String, String)>(&why).ok(),
    })
}

/// The sendings ROWS kept, in one step. With CLOCK_ONCE, only when no sending of their issue is kept yet (by the clock
/// or by hand): an issue goes out by the clock once, whatever became of it, and not after the person sent it, also
/// when two passes meet. Whether they were.
pub fn sent_begin(book: &Book, rows: &[Sent], clock_once: bool) -> anyhow::Result<bool> {
    book.tx(|c| {
        if clock_once && let Some(r) = rows.first() {
            let had: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM nw_sent WHERE issue = ? AND issue != '')",
                [&r.issue],
                |r| r.get(0),
            )?;
            if had {
                return Ok(false);
            }
        }
        let mut st = c.prepare(&format!(
            "INSERT INTO nw_sent ({SENT_COLS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))?;
        for r in rows {
            let why = match &r.why {
                Some(w) => serde_json::to_string(w)?,
                None => String::new(),
            };
            st.execute(params![
                r.id,
                r.letter,
                r.issue,
                r.kind,
                r.service,
                r.name,
                r.by,
                r.state,
                r.begun,
                r.ended,
                r.count,
                r.results.to_string(),
                why
            ])?;
        }
        Ok(true)
    })
}

/// The sending ID ended as STATE at AT, with what became of each recipient (RESULTS) and WHY.
pub fn sent_end(
    book: &Book,
    id: &str,
    state: &str,
    at: f64,
    results: &Value,
    why: Option<&(String, String)>,
) -> anyhow::Result<()> {
    book.tx(|c| {
        let why = match why {
            Some(w) => serde_json::to_string(w)?,
            None => String::new(),
        };
        c.execute(
            "UPDATE nw_sent SET state = ?, ended = ?, results = ?, why = ? WHERE id = ?",
            params![state, at, results.to_string(), why, id],
        )?;
        Ok(())
    })
}

/// The sendings of the issue ISSUE, the newest first.
pub fn sent_of_issue(book: &Book, issue: &str) -> anyhow::Result<Vec<Sent>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {SENT_COLS} FROM nw_sent WHERE issue = ? AND issue != '' ORDER BY begun DESC, id LIMIT 40"
        ))?;
        let rows = st.query_map([issue], sent_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// The test messages of the newsletter LETTER, the newest first, MOST at most.
pub fn sent_tests(book: &Book, letter: &str, most: usize) -> anyhow::Result<Vec<Sent>> {
    book.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {SENT_COLS} FROM nw_sent WHERE letter = ? AND by = 'test' ORDER BY begun DESC, id LIMIT ?"
        ))?;
        let rows = st.query_map(params![letter, most as i64], sent_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// How many sendings of LETTER began since SINCE that were tried through a service: all but those skipped and those
/// known to have made no request (failed, and no recipient's result says a try was made: a service not ready, no
/// thread, the plugin switched off before the first message). One under way, or left under way, counts.
pub fn sent_since(book: &Book, letter: &str, since: f64) -> anyhow::Result<i64> {
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT state, results FROM nw_sent WHERE letter = ? AND begun >= ? AND state != 'skipped'",
        )?;
        let rows = st.query_map(params![letter, since], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut n = 0;
        for row in rows {
            let (state, results) = row?;
            let untried = state == "failed"
                && serde_json::from_str::<Value>(&results)
                    .ok()
                    .as_ref()
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.iter().all(|r| r["tries"].as_i64() == Some(0)));
            if !untried {
                n += 1;
            }
        }
        Ok(n)
    })
}

/// Whether the issue ISSUE has a sending kept, by the clock or by hand.
pub fn sent_any(book: &Book, issue: &str) -> anyhow::Result<bool> {
    book.read(|c| {
        Ok(c.query_row(
            "SELECT EXISTS (SELECT 1 FROM nw_sent WHERE issue = ? AND issue != '')",
            [issue],
            |r| r.get(0),
        )?)
    })
}

/// What a deck that ended left being sent: kept as maybe handed over (`maybe`: some of it may have gone) for WHY at
/// AT, and never sent again. How many.
pub fn sent_interrupted(book: &Book, why: &(String, String), at: f64) -> anyhow::Result<usize> {
    book.tx(|c| {
        Ok(c.execute(
            "UPDATE nw_sent SET state = 'maybe', ended = ?, why = ? WHERE state = 'sending'",
            params![at, serde_json::to_string(why)?],
        )?)
    })
}

/// A new id for one message: 32 hex digits of the system's random source.
pub fn once_id() -> String {
    format!(
        "{}{}",
        sturnus_publish::fill::frame_word(),
        sturnus_publish::fill::frame_word()
    )
}
