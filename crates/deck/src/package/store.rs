//! The record of packages: each matter's package document kept item by item in the sessions' record, so that the page
//! can say what changed and when; the events of each package (put, stage, drop); and the stage of its life.
//!
//! An item is a row of one of the document's lists (`sturnus_package::LISTS`), kept by its own id; a link, which has
//! none in the format, by `"{from}>{to}:{kind}"`. An item's `at` is when it last changed: a document put again with
//! the item as it was leaves it be.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_package::{FORMAT, LISTS, check};
use sturnus_store::Book;

/// The stages of a package's life.
pub const STAGES: [&str; 5] = ["building", "done", "live", "paused", "retired"];
/// How a package that is done or retired came out ("" for not said).
pub const OUTCOMES: [&str; 3] = ["", "worked", "failed"];
/// Characters of a note on a stage that are kept: what is longer is cut.
pub const NOTE_MAX: usize = 400;
/// The most a package may be, as JSON, in bytes: what a file handed in whole may be (amail's own limit), so that no
/// patch grows a package past what can be handed in.
pub const DOC_BYTES: usize = 2 << 20;
/// The deepest a package may be nested, in levels (the document itself the first): the record reads its rows back
/// with a parser that gives up on deep nesting, and would hand the page an empty row.
pub const DEPTH_MAX: usize = 16;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pk_about (matter TEXT PRIMARY KEY, body TEXT NOT NULL, at REAL NOT NULL,
    by TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS pk_items (matter TEXT NOT NULL, list TEXT NOT NULL, id TEXT NOT NULL, pos INTEGER NOT NULL,
    body TEXT NOT NULL, at REAL NOT NULL, PRIMARY KEY (matter, list, id));
CREATE TABLE IF NOT EXISTS pk_events (n INTEGER PRIMARY KEY AUTOINCREMENT, matter TEXT NOT NULL, at REAL NOT NULL,
    kind TEXT NOT NULL, by TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '{}');
CREATE INDEX IF NOT EXISTS pk_events_matter ON pk_events (matter, n);
CREATE TABLE IF NOT EXISTS pk_life (matter TEXT PRIMARY KEY, stage TEXT NOT NULL, outcome TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '', at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS pk_unsure (matter TEXT NOT NULL, part TEXT NOT NULL, at REAL NOT NULL,
    PRIMARY KEY (matter, part));
CREATE TABLE IF NOT EXISTS pk_auto (matter TEXT PRIMARY KEY, rev TEXT NOT NULL, head TEXT NOT NULL, at REAL NOT NULL,
    why TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS pk_hold (matter TEXT PRIMARY KEY, at REAL NOT NULL, by TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS pk_sort (matter TEXT PRIMARY KEY, sort TEXT NOT NULL, by TEXT NOT NULL, at REAL NOT NULL,
    seen TEXT NOT NULL DEFAULT '{}');
CREATE TABLE IF NOT EXISTS pk_asked (n INTEGER PRIMARY KEY AUTOINCREMENT, matter TEXT NOT NULL, at REAL NOT NULL);
CREATE INDEX IF NOT EXISTS pk_asked_at ON pk_asked (at);
";

/// How long a row of `pk_asked` is kept: the day's counts look a day back at most.
const ASKED_KEPT: f64 = 3.0 * 86400.0;

/// What a matter can be sorted as on the overview: `software` (it has source, and so an architecture: a package says
/// it) or `other` (anything else: its files are listed when it has a folder, else it is a line of status).
pub const SORTS: [&str; 2] = ["software", "other"];
/// Who sorted a matter: the person (`you`: stands until they say otherwise) or the deck, from the folder (`folder`:
/// read again when it is old).
pub const SORTERS: [&str; 2] = ["you", "folder"];

/// The event a put writes when it is not the usual one (`put`, whose body is what changed, written only when something
/// did): its kind, and the body it is written with, into which the put sets `n` and `changed`. Written whether or not
/// anything changed.
pub struct Said {
    pub kind: String,
    pub body: Map<String, Value>,
}

/// What a put came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Put {
    /// The document is not as the format says: nothing was written. The checker's faults.
    Refused(Vec<String>),
    /// Taken. What changed (`{"about": bool, "<list>": {"added", "changed", "removed"}, …}`, only the lists that have
    /// something), and how many things that is (the about counting one).
    Taken { changed: Value, n: usize },
    /// The package is no longer the one the document put was made from (it was changed or dropped meanwhile): nothing
    /// was written.
    Moved,
}

/// A step of the deck's own that asked a model, as the record holds it: whose package, when the model was asked, and
/// the characters asked and answered.
#[derive(Debug, Clone, PartialEq)]
pub struct StepAsked {
    pub matter: String,
    pub at: f64,
    pub asked: f64,
    pub answered: f64,
}

/// A package as kept: the document put back together in its order, when each item last changed
/// (`{"about": t, "parts": {id: t}, "links": {"a>b:kind": t}, …}`), who last changed it, and the latest of the times.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub doc: Value,
    pub at: Value,
    pub by: String,
    pub newest: f64,
}

/// The packages' tables in the sessions' record.
#[derive(Clone)]
pub struct Store {
    pub book: Arc<Book>,
}

/// The id an item is kept by in its list: its own, or a link's made-up one.
pub use sturnus_package::item_id;

fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or(Value::Null)
}

fn text(s: &str) -> String {
    s.to_string()
}

impl Store {
    /// The tables made where they are not yet.
    pub fn open(book: Arc<Book>) -> anyhow::Result<Store> {
        book.tx(|c| {
            c.execute_batch(SCHEMA)?;
            Ok(())
        })?;
        Ok(Store { book })
    }

    /// A matter's package put: checked first (with any fault nothing is written, and the faults come back); else each
    /// item compared with the row it has, as JSON. One unchanged keeps its `at` (its place is brought up to date); one
    /// new or changed is written with `at = now`; a row the document no longer has is deleted. `about` likewise, and
    /// `by` (who sent it) is kept as who last changed the package. When anything changed, one event `put` says what.
    /// A part added, changed or removed is no longer marked unsure.
    /// A document of more than `DOC_BYTES` as JSON, or nested deeper than `DEPTH_MAX`, is refused as one with a fault
    /// is.
    pub fn put(&self, matter: &str, doc: &Value, by: &str, now: f64) -> anyhow::Result<Put> {
        self.put_as(matter, doc, by, now, None, &[], None)
    }

    /// `put`, with its event written as SAID says (None: the usual `put`), and then, in the same transaction, the
    /// parts UNSURE marked unsure (since NOW). A put said otherwise is a step that brought the package up to date by
    /// itself: the state it last failed at is let go.
    ///
    /// FROM: the package as it was read when DOC was made from it (a patch laid over it, a step's answer). The first
    /// thing the writing does is to read the package as it stands and compare the two: when it is no longer that one
    /// (someone put or dropped it meanwhile), nothing is written and the answer is `Put::Moved`, so that what was handed
    /// in meanwhile is not undone. That comes before any fault of DOC: a patch laid over a package that has just
    /// changed may make a fault only because it was laid over the old one (a link to a part the other hand-in added),
    /// and is to be laid again, not refused. None: DOC replaces whatever is there (a whole document handed in).
    #[allow(clippy::too_many_arguments)]
    pub fn put_as(
        &self,
        matter: &str,
        doc: &Value,
        by: &str,
        now: f64,
        said: Option<Said>,
        unsure: &[String],
        from: Option<&Value>,
    ) -> anyhow::Result<Put> {
        // (the faults are found before the writing begins, and said only once the package is known to be the one DOC
        // was made from)
        let faults = if deeper(doc, DEPTH_MAX) {
            vec![format!(
                "the package is nested deeper than {DEPTH_MAX} levels, more than a package may be"
            )]
        } else {
            let bytes = serde_json::to_string(doc)?.len();
            if bytes > DOC_BYTES {
                vec![format!(
                    "the package is {bytes} bytes of JSON, more than a package may be (2 MiB)"
                )]
            } else {
                check(doc).0
            }
        };
        if from.is_none() && !faults.is_empty() {
            return Ok(Put::Refused(faults));
        }
        let d = doc.as_object().cloned().unwrap_or_default();
        self.book.tx(|c| {
            if let Some(from) = from
                && get_c(c, matter)?.is_none_or(|k| k.doc != *from)
            {
                return Ok(Put::Moved);
            }
            if !faults.is_empty() {
                return Ok(Put::Refused(faults));
            }
            let about = d.get("about").cloned().unwrap_or(Value::Null);
            let had: Option<String> = c
                .query_row(
                    "SELECT body FROM pk_about WHERE matter = ?",
                    [matter],
                    |r| r.get(0),
                )
                .optional()?;
            let about_changed = had.is_none_or(|b| parsed(&b) != about);
            let mut changed = Map::new();
            changed.insert("about".into(), json!(about_changed));
            let mut n = usize::from(about_changed);
            for list in LISTS {
                let mut rows: HashMap<String, (i64, Value)> = HashMap::new();
                {
                    let mut st = c.prepare(
                        "SELECT id, pos, body FROM pk_items WHERE matter = ? AND list = ?",
                    )?;
                    let got = st.query_map(params![matter, list], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    })?;
                    for g in got {
                        let (id, pos, body) = g?;
                        rows.insert(id, (pos, parsed(&body)));
                    }
                }
                let items = d.get(list).and_then(Value::as_array).cloned().unwrap_or_default();
                let (mut added, mut altered) = (vec![], vec![]);
                let mut seen = HashSet::new();
                let mut stayed = vec![]; // (the ones that were there before, in the order they come now)
                for (pos, item) in items.iter().enumerate() {
                    let id = item_id(list, item);
                    let pos = pos as i64;
                    let body = serde_json::to_string(item)?;
                    match rows.get(&id) {
                        None => {
                            c.execute(
                                "INSERT INTO pk_items (matter, list, id, pos, body, at) VALUES (?, ?, ?, ?, ?, ?)",
                                params![matter, list, id, pos, body, now],
                            )?;
                            added.push(id.clone());
                        }
                        Some((was, old)) if old == item => {
                            if *was != pos {
                                c.execute(
                                    "UPDATE pk_items SET pos = ? WHERE matter = ? AND list = ? AND id = ?",
                                    params![pos, matter, list, id],
                                )?;
                            }
                        }
                        Some(_) => {
                            c.execute(
                                "UPDATE pk_items SET pos = ?, body = ?, at = ? WHERE matter = ? AND list = ? AND id = ?",
                                params![pos, body, now, matter, list, id],
                            )?;
                            altered.push(id.clone());
                        }
                    }
                    if rows.contains_key(&id) {
                        stayed.push(id.clone());
                    }
                    seen.insert(id);
                }
                // (the order is part of the document, and the page draws by it: the ones that stay standing in
                // another order is a change of the list, though no item changed and no item's time moves. Places
                // that only shift because others came or went are no new order)
                let mut before: Vec<(i64, &String)> = rows
                    .iter()
                    .filter(|(id, _)| seen.contains(*id))
                    .map(|(id, (pos, _))| (*pos, id))
                    .collect();
                before.sort();
                let moved = before.iter().map(|(_, id)| *id).ne(stayed.iter());
                let mut gone: Vec<(i64, String)> = rows
                    .iter()
                    .filter(|(id, _)| !seen.contains(*id))
                    .map(|(id, (pos, _))| (*pos, id.clone()))
                    .collect();
                gone.sort();
                let removed: Vec<String> = gone.into_iter().map(|(_, id)| id).collect();
                for id in &removed {
                    c.execute(
                        "DELETE FROM pk_items WHERE matter = ? AND list = ? AND id = ?",
                        params![matter, list, id],
                    )?;
                }
                let k = added.len() + altered.len() + removed.len() + usize::from(moved);
                if k > 0 {
                    n += k;
                    let mut what = json!({"added": added, "changed": altered, "removed": removed});
                    if moved {
                        what["moved"] = json!(true);
                    }
                    changed.insert(list.into(), what);
                }
            }
            if about_changed {
                c.execute(
                    "INSERT OR REPLACE INTO pk_about (matter, body, at, by) VALUES (?, ?, ?, ?)",
                    params![matter, serde_json::to_string(&about)?, now, by],
                )?;
            } else if n > 0 {
                c.execute(
                    "UPDATE pk_about SET by = ? WHERE matter = ?",
                    params![by, matter],
                )?;
            }
            // (what was added, changed or removed is no longer unsure: whoever put it looked at it)
            if let Some(Value::Object(parts)) = changed.get("parts") {
                for k in ["added", "changed", "removed"] {
                    for id in parts.get(k).and_then(Value::as_array).into_iter().flatten() {
                        c.execute(
                            "DELETE FROM pk_unsure WHERE matter = ? AND part = ?",
                            params![matter, id.as_str().unwrap_or("")],
                        )?;
                    }
                }
            }
            let changed = Value::Object(changed);
            match said {
                Some(Said { kind, mut body }) => {
                    body.insert("n".into(), json!(n));
                    body.insert("changed".into(), changed.clone());
                    event(c, matter, now, &kind, by, &Value::Object(body))?;
                    c.execute("DELETE FROM pk_auto WHERE matter = ?", [matter])?;
                }
                None if n > 0 => event(c, matter, now, "put", by, &changed)?,
                None => {}
            }
            for part in unsure {
                c.execute(
                    "INSERT OR REPLACE INTO pk_unsure (matter, part, at) VALUES (?, ?, ?)",
                    params![matter, part, now],
                )?;
            }
            Ok(Put::Taken { changed, n })
        })
    }

    /// A matter's package, or None when it has none.
    pub fn get(&self, matter: &str) -> anyhow::Result<Option<Kept>> {
        self.book.read(|c| {
            // (the document is read in several steps: inside one look at the record, so that a put that lands between
            // two of them is seen whole or not at all. The look ends with the connection)
            c.execute_batch("BEGIN")?;
            get_c(c, matter)
        })
    }

    /// The matters that have a package.
    pub fn matters(&self) -> anyhow::Result<HashSet<String>> {
        self.book.read(|c| {
            let mut st = c.prepare("SELECT matter FROM pk_about")?;
            let got = st.query_map([], |r| r.get::<_, String>(0))?;
            Ok(got.collect::<rusqlite::Result<HashSet<_>>>()?)
        })
    }

    /// A package's events, the newest first, LIMIT at most: `{"n", "at", "kind", "by", "body"}`.
    pub fn events(&self, matter: &str, limit: usize) -> anyhow::Result<Vec<Value>> {
        self.book.read(|c| {
            let mut st = c.prepare(
                "SELECT n, at, kind, by, body FROM pk_events WHERE matter = ? ORDER BY n DESC LIMIT ?",
            )?;
            let got = st.query_map(params![matter, limit as i64], |r| {
                Ok(json!({
                    "n": r.get::<_, i64>(0)?,
                    "at": r.get::<_, f64>(1)?,
                    "kind": r.get::<_, String>(2)?,
                    "by": r.get::<_, String>(3)?,
                    "body": parsed(&r.get::<_, String>(4)?),
                }))
            })?;
            Ok(got.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Where a package stands in its life: `{"stage", "outcome", "note", "at", "set"}`. Not set by anyone: `live` when
    /// the package has a deploy, else `building`.
    pub fn life(&self, matter: &str) -> anyhow::Result<Value> {
        self.book.read(|c| life_c(c, matter))
    }

    /// The stage of a package's life set, with how it came out and a note (cut at `NOTE_MAX` characters): written, with
    /// an event `stage` that says from what to what. Ok(false): it was already set so, and nothing was written. A stage
    /// or an outcome the format has not: refused, with the sentence that says why.
    pub fn set_life(
        &self,
        matter: &str,
        stage: &str,
        outcome: &str,
        note: &str,
        by: &str,
        now: f64,
    ) -> anyhow::Result<Result<bool, String>> {
        if !STAGES.contains(&stage) {
            return Ok(Err(text(tx(
                "状态只能是 building、done、live、paused、retired 中的一个",
                "The stage is one of building, done, live, paused, retired",
            ))));
        }
        if !OUTCOMES.contains(&outcome) {
            return Ok(Err(text(tx(
                "结果只能是空、worked 或 failed",
                "The outcome is empty, worked or failed",
            ))));
        }
        let note: String = note.chars().take(NOTE_MAX).collect();
        self.book.tx(|c| {
            let was = life_c(c, matter)?;
            // (a stage it was only taken to be in is not yet anyone's word: said by the person, it is written)
            let same = was["set"] == true
                && was["stage"] == stage
                && was["outcome"] == outcome
                && was["note"] == *note;
            if same {
                return Ok(Ok(false));
            }
            c.execute(
                "INSERT OR REPLACE INTO pk_life (matter, stage, outcome, note, at) VALUES (?, ?, ?, ?, ?)",
                params![matter, stage, outcome, note, now],
            )?;
            let body = json!({"from": was["stage"], "to": stage, "outcome": outcome, "note": note});
            event(c, matter, now, "stage", by, &body)?;
            Ok(Ok(true))
        })
    }

    /// A package put on the wrong matter taken off it: its document's rows gone, its life and its events kept, and an
    /// event `drop` written (`{"items": how many rows went}`). Ok(false): the matter has no package, and nothing was
    /// written.
    pub fn drop(&self, matter: &str, by: &str, now: f64) -> anyhow::Result<bool> {
        self.book.tx(|c| {
            c.execute("DELETE FROM pk_unsure WHERE matter = ?", [matter])?;
            c.execute("DELETE FROM pk_auto WHERE matter = ?", [matter])?;
            let about = c.execute("DELETE FROM pk_about WHERE matter = ?", [matter])?;
            let items = c.execute("DELETE FROM pk_items WHERE matter = ?", [matter])?;
            if about + items == 0 {
                return Ok(false);
            }
            event(c, matter, now, "drop", by, &json!({"items": items}))?;
            Ok(true)
        })
    }
}

impl Store {
    /// The parts of a matter's package marked unsure, each with since when: `{part: at}`, in the order they were
    /// marked.
    pub fn unsure(&self, matter: &str) -> anyhow::Result<Map<String, Value>> {
        self.book.read(|c| {
            let mut st =
                c.prepare("SELECT part, at FROM pk_unsure WHERE matter = ? ORDER BY at, part")?;
            let got = st.query_map([matter], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
            })?;
            let mut out = Map::new();
            for g in got {
                let (part, at) = g?;
                out.insert(part, json!(at));
            }
            Ok(out)
        })
    }

    /// A step that failed: its event (of kind `auto`, BODY), and the state it failed at (REV, HEAD) with WHY, so that it
    /// is not tried again by itself, in one transaction. FROM: the package as the step read it. When the package is no
    /// longer that one (a session handed in the repair while the model answered), the event is written alone, without
    /// the mark: the loop is not to be held off a state someone else has just changed. When it is gone, nothing is
    /// written. Ok(false) then, and when the mark was not written.
    #[allow(clippy::too_many_arguments)]
    pub fn failed(
        &self,
        matter: &str,
        now: f64,
        by: &str,
        body: &Value,
        rev: &str,
        head: &str,
        why: &str,
        from: &Value,
    ) -> anyhow::Result<bool> {
        self.book.tx(|c| {
            let Some(kept) = get_c(c, matter)? else {
                return Ok(false);
            };
            event(c, matter, now, "auto", by, body)?;
            if kept.doc != *from {
                return Ok(false);
            }
            c.execute(
                "INSERT OR REPLACE INTO pk_auto (matter, rev, head, at, why) VALUES (?, ?, ?, ?, ?)",
                params![matter, rev, head, now, why],
            )?;
            Ok(true)
        })
    }

    /// An event alone (of kind KIND, BODY), written only while the matter has a package: Ok(false) when it has none,
    /// and nothing was written. (A step whose package was changed meanwhile says so this way, without the mark that
    /// would keep the loop from looking again.)
    pub fn alone(
        &self,
        matter: &str,
        now: f64,
        kind: &str,
        by: &str,
        body: &Value,
    ) -> anyhow::Result<bool> {
        self.book.tx(|c| {
            let has: Option<i64> = c
                .query_row("SELECT 1 FROM pk_about WHERE matter = ?", [matter], |r| {
                    r.get(0)
                })
                .optional()?;
            if has.is_none() {
                return Ok(false);
            }
            event(c, matter, now, kind, by, body)?;
            Ok(true)
        })
    }

    /// The state a matter's package last failed to be brought up to date at: `(rev, head, at, why)`.
    pub fn tried(&self, matter: &str) -> anyhow::Result<Option<(String, String, f64, String)>> {
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT rev, head, at, why FROM pk_auto WHERE matter = ?",
                [matter],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?)
        })
    }

    /// The events of kind KIND of a matter's package since SINCE, the newest first: `(at, body)`.
    pub fn events_of(
        &self,
        matter: &str,
        kind: &str,
        since: f64,
    ) -> anyhow::Result<Vec<(f64, Value)>> {
        self.book.read(|c| {
            let mut st = c.prepare(
                "SELECT at, body FROM pk_events WHERE matter = ? AND kind = ? AND at >= ? ORDER BY n DESC",
            )?;
            let got = st.query_map(params![matter, kind, since], |r| {
                Ok((r.get::<_, f64>(0)?, parsed(&r.get::<_, String>(1)?)))
            })?;
            Ok(got.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// The matters the person holds: not analysed, not followed (no git read for them, no step taken).
    pub fn holds(&self) -> anyhow::Result<HashSet<String>> {
        self.book.read(|c| {
            let mut st = c.prepare("SELECT matter FROM pk_hold")?;
            let got = st.query_map([], |r| r.get::<_, String>(0))?;
            Ok(got.collect::<rusqlite::Result<HashSet<_>>>()?)
        })
    }

    /// Whether the person holds MATTER.
    pub fn held(&self, matter: &str) -> anyhow::Result<bool> {
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT 1 FROM pk_hold WHERE matter = ?",
                params![matter],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
        })
    }

    /// MATTER held (ON) or followed again. Ok(false): it was so already, and nothing was written. A matter with a
    /// package gets an event `hold` that says which way.
    pub fn hold(&self, matter: &str, on: bool, by: &str, now: f64) -> anyhow::Result<bool> {
        self.book.tx(|c| {
            let was = c
                .query_row(
                    "SELECT 1 FROM pk_hold WHERE matter = ?",
                    params![matter],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if was == on {
                return Ok(false);
            }
            if on {
                c.execute(
                    "INSERT INTO pk_hold (matter, at, by) VALUES (?, ?, ?)",
                    params![matter, now, by],
                )?;
            } else {
                c.execute("DELETE FROM pk_hold WHERE matter = ?", params![matter])?;
            }
            let has = c
                .query_row(
                    "SELECT 1 FROM pk_about WHERE matter = ?",
                    params![matter],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if has {
                event(c, matter, now, "hold", by, &json!({"on": on}))?;
            }
            Ok(true)
        })
    }

    /// How every sorted matter is sorted: `{matter: (sort, by, at, seen)}`; `seen` is what the folder showed when the
    /// deck sorted it (`{}` for the person's word).
    pub fn sorts(&self) -> anyhow::Result<HashMap<String, (String, String, f64, Value)>> {
        self.book.read(|c| {
            let mut st = c.prepare("SELECT matter, sort, by, at, seen FROM pk_sort")?;
            let got = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, f64>(3)?,
                        parsed(&r.get::<_, String>(4)?),
                    ),
                ))
            })?;
            Ok(got.collect::<rusqlite::Result<HashMap<_, _>>>()?)
        })
    }

    /// MATTER sorted as SORT by BY (`SORTS`, `SORTERS`), with what was SEEN. The deck's own sorting never writes over
    /// the person's: Ok(false) then, and for a sort or a sorter there is none of.
    pub fn sort(
        &self,
        matter: &str,
        sort: &str,
        by: &str,
        seen: &Value,
        now: f64,
    ) -> anyhow::Result<bool> {
        if !SORTS.contains(&sort) || !SORTERS.contains(&by) {
            return Ok(false);
        }
        self.book.tx(|c| {
            let was: Option<String> = c
                .query_row(
                    "SELECT by FROM pk_sort WHERE matter = ?",
                    params![matter],
                    |r| r.get(0),
                )
                .optional()?;
            if by == "folder" && was.as_deref() == Some("you") {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO pk_sort (matter, sort, by, at, seen) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(matter) DO UPDATE SET sort = excluded.sort, by = excluded.by, at = excluded.at,
                     seen = excluded.seen",
                params![matter, sort, by, now, seen.to_string()],
            )?;
            Ok(true)
        })
    }

    /// The person's sorting of MATTER taken back: the deck sorts it from the folder again. Ok(false): there was none.
    pub fn unsort(&self, matter: &str) -> anyhow::Result<bool> {
        self.book.tx(|c| {
            Ok(c.execute(
                "DELETE FROM pk_sort WHERE matter = ? AND by = 'you'",
                params![matter],
            )? > 0)
        })
    }

    /// Every step that asked a model since SINCE, of all matters, in the order they were recorded. A step is of the
    /// moment its model was asked (`asked_at` in its event), which is later than its event's own time (when the step
    /// began) by as long as it read the commits: so a step begun before a day turned is of the day its model was
    /// asked in. One recorded before steps wrote that moment is of its event's time.
    pub fn asked_since(&self, since: f64) -> anyhow::Result<Vec<StepAsked>> {
        self.book.read(|c| {
            // (no step reads commits for a day)
            let mut st = c.prepare(
                "SELECT matter, at, body FROM pk_events WHERE kind = 'auto' AND at >= ? ORDER BY n",
            )?;
            let got = st.query_map(params![since - 86400.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, f64>(1)?,
                    parsed(&r.get::<_, String>(2)?),
                ))
            })?;
            Ok(got
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .filter_map(|(matter, at, b)| {
                    let n = |i: usize| b["chars"][i].as_f64().unwrap_or(0.0);
                    let at = b["asked_at"].as_f64().filter(|t| *t > 0.0).unwrap_or(at);
                    (n(0) > 0.0 && at >= since).then(|| StepAsked {
                        matter,
                        at,
                        asked: n(0),
                        answered: n(1),
                    })
                })
                .collect())
        })
    }

    /// That a model is asked for MATTER at the moment AT: written before the model is asked, whatever comes of the
    /// asking, and of its own (not the package's: it stays when the package is dropped, and is there after the deck
    /// was started again while the model answered). What is older than `ASKED_KEPT` is let go. The asking's number:
    /// the step writes it into its event (`asked`), which says that this event's asking is counted here.
    pub fn asked_add(&self, matter: &str, at: f64) -> anyhow::Result<i64> {
        self.book.tx(|c| {
            c.execute(
                "DELETE FROM pk_asked WHERE at < ?",
                params![at - ASKED_KEPT],
            )?;
            c.execute(
                "INSERT INTO pk_asked (matter, at) VALUES (?, ?)",
                params![matter, at],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// The asking N is taken back: it was written for a moment that turned out not to be its own (`Pack::admit`,
    /// when the day turned while it was being written), and no model was asked for it.
    pub fn asked_drop(&self, n: i64) -> anyhow::Result<()> {
        self.book.tx(|c| {
            c.execute("DELETE FROM pk_asked WHERE n = ?", params![n])?;
            Ok(())
        })
    }

    /// How often a model was asked since SINCE, for MATTER or (None) for all matters: the askings written
    /// (`asked_add`), and the steps recorded before askings were written: an event that asked and names no asking
    /// (`asked`), those of a deck of before on the day it was replaced. Such a step is of the moment its event says
    /// its model was asked (`asked_at`), or of its event's own time when it says none.
    pub fn asked_n(&self, matter: Option<&str>, since: f64) -> anyhow::Result<i64> {
        self.book.read(|c| {
            let of = |m: &str| matter.is_none_or(|x| x == m);
            let mut st = c.prepare("SELECT matter FROM pk_asked WHERE at >= ?")?;
            let rows = st.query_map(params![since], |r| r.get::<_, String>(0))?;
            let mut n = rows
                .collect::<rusqlite::Result<Vec<_>>>()?
                .iter()
                .filter(|m| of(m))
                .count();
            // (no step reads commits for a day: an event begun the day before may have asked its model today)
            let mut st = c.prepare(
                "SELECT matter, at, body FROM pk_events WHERE kind = 'auto' AND at >= ?",
            )?;
            let rows = st.query_map(params![since - 86400.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, f64>(1)?,
                    parsed(&r.get::<_, String>(2)?),
                ))
            })?;
            n += rows
                .collect::<rusqlite::Result<Vec<_>>>()?
                .iter()
                .filter(|(m, at, b)| {
                    of(m)
                        && b["chars"][0].as_f64().unwrap_or(0.0) > 0.0
                        && b.get("asked").is_none()
                        && b["asked_at"].as_f64().filter(|t| *t > 0.0).unwrap_or(*at) >= since
                })
                .count();
            Ok(n as i64)
        })
    }

    /// The newest event of kind KIND of a matter's package: `(at, body)`.
    pub fn last_of(&self, matter: &str, kind: &str) -> anyhow::Result<Option<(f64, Value)>> {
        self.book.read(|c| {
            Ok(c.query_row(
                "SELECT at, body FROM pk_events WHERE matter = ? AND kind = ? ORDER BY n DESC LIMIT 1",
                params![matter, kind],
                |r| Ok((r.get::<_, f64>(0)?, parsed(&r.get::<_, String>(1)?))),
            )
            .optional()?)
        })
    }
}

/// Whether V is nested deeper than N levels (V itself, when it is a list or an object, the first). Goes no deeper than
/// N + 1 to say it.
fn deeper(v: &Value, n: usize) -> bool {
    let mut inside: Box<dyn Iterator<Item = &Value>> = match v {
        Value::Array(a) => Box::new(a.iter()),
        Value::Object(o) => Box::new(o.values()),
        _ => return false,
    };
    n == 0 || inside.any(|x| deeper(x, n - 1))
}

fn event(
    c: &Connection,
    matter: &str,
    at: f64,
    kind: &str,
    by: &str,
    body: &Value,
) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO pk_events (matter, at, kind, by, body) VALUES (?, ?, ?, ?, ?)",
        params![matter, at, kind, by, serde_json::to_string(body)?],
    )?;
    Ok(())
}

/// A matter's package as the connection C sees it (inside whatever look or transaction it is in), or None.
fn get_c(c: &Connection, matter: &str) -> anyhow::Result<Option<Kept>> {
    let about: Option<(String, f64, String)> = c
        .query_row(
            "SELECT body, at, by FROM pk_about WHERE matter = ?",
            [matter],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((body, about_at, by)) = about else {
        return Ok(None);
    };
    let mut doc = Map::new();
    doc.insert("format".into(), json!(FORMAT));
    doc.insert("about".into(), parsed(&body));
    let mut at = Map::new();
    at.insert("about".into(), json!(about_at));
    let mut newest = about_at;
    let mut st = c.prepare(
        "SELECT id, body, at FROM pk_items WHERE matter = ? AND list = ? ORDER BY pos, id",
    )?;
    for list in LISTS {
        let (mut items, mut times) = (vec![], Map::new());
        let got = st.query_map(params![matter, list], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?;
        for g in got {
            let (id, body, t) = g?;
            items.push(parsed(&body));
            times.insert(id, json!(t));
            newest = newest.max(t);
        }
        doc.insert(list.into(), Value::Array(items));
        at.insert(list.into(), Value::Object(times));
    }
    Ok(Some(Kept {
        doc: Value::Object(doc),
        at: Value::Object(at),
        by,
        newest,
    }))
}

fn life_c(c: &Connection, matter: &str) -> anyhow::Result<Value> {
    let row: Option<(String, String, String, f64)> = c
        .query_row(
            "SELECT stage, outcome, note, at FROM pk_life WHERE matter = ?",
            [matter],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if let Some((stage, outcome, note, at)) = row {
        return Ok(
            json!({"stage": stage, "outcome": outcome, "note": note, "at": at, "set": true}),
        );
    }
    let deployed: Option<i64> = c
        .query_row(
            "SELECT 1 FROM pk_items WHERE matter = ? AND list = 'deploys' LIMIT 1",
            [matter],
            |r| r.get(0),
        )
        .optional()?;
    let stage = if deployed.is_some() {
        "live"
    } else {
        "building"
    };
    Ok(json!({"stage": stage, "outcome": "", "note": "", "at": 0, "set": false}))
}
