//! The matters themselves: the index of where each word went, and the person's own changes.

mod asks;
mod product;
mod sync;
mod views;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, TryLockError};

use anyhow::Result;
use regex::Regex;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use sturnus_store::Book;
use sturnus_store::py::{Arg, Row, dicts, one};
use sturnus_transcripts::made_in;

use crate::py::{
    basename, clip, dumps, get, lower, normpath, pjoin, realpath, sha1_hex, squash, strip, text,
    truthy, urandom_hex,
};
use crate::repo::Repo;
use crate::roots::Roots;
use crate::words::{
    CARD_ANY, CARD_RE, CardMatch, Counter, MATTER_CARDS, card_match, card_needs_matter, card_of,
    esc, fre, pages_re, re,
};
use crate::{IDEA_MAX, SCHEMA, fp, temp_dirs, walk_rest};

pub use asks::{ASK_FROM, Unread};
pub use sync::Stand;
pub use views::Gathered;

/// The matters by id, each a row as the record has it (a dict), in the record's order.
pub type Rows = Map<String, Value>;
/// The names pages were given, by matter: [(matter, [name, …])], in the order they were made.
pub type Pages = Vec<(String, Vec<String>)>;
/// How a repository's tasks are told apart: the scope amail gives the tasks of a repository's folder.
pub type KeyOf = Box<dyn Fn(&str) -> String + Send + Sync>;

/// Something too long to be kept (the Python's `ValueError('long')`): it is refused whole, never cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong;

impl std::fmt::Display for TooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("long")
    }
}

impl std::error::Error for TooLong {}

/// A whole session placed: where the person put it (`said`), or what it was opened for (`start`). A table beside
/// the record's own (which are the Python's too), made when first there is something to keep.
// (a session placed whole: by the person's word (`said`), and what it was opened for (`start`). One row for each
// way, so that the person's word taken back leaves what the session was opened for)
/// The rules a session's words are traced by, as the record says which it was gone through by (`meta`, the key
/// `TRACED_KEY`): changed whenever `_trace` would say something else of words already gone through, so that a deck
/// that comes up with new rules goes through every session again by itself. (2: a project kept without git, paths
/// from the session's folder in any step, what a session's steps touched in all. 5: a project outside the session's
/// workspace counts only where the session changed something in it. 4 was a rule that never came into use.)
pub const TRACED_BY: &str = "5";
pub const TRACED_KEY: &str = "traced_by";
/// The record's mark (`meta`) that the person's merges of sessions' own matters were kept as placings: done once
/// for a record, when it is first opened by a program that reads a session's project from all its steps (brief 60).
pub const MERGES_KEY: &str = "merges_placed";

// (a step that changes a file: it says more of whose work a session does than one that reads or runs something)
static WRITES: LazyLock<Regex> = LazyLock::new(|| {
    crate::words::re(
        r"^(?:Write|Edit|MultiEdit|NotebookEdit|StrReplace)\(|\*\*\* (?:Update|Add|Delete) File:",
    )
});

/// What each session's steps touched in all, by project (`_walk` writes it, `_of_c` reads the session's project from
/// it): the matter, its weight, and the first word (`seg * 1000000 + n`) that touched it. Only of the projects that count
/// for the session (`only_its_own`). New after 0.53 (brief 60), and so not in `SCHEMA`, which is the Python's.
const SUM_TABLE: &str = "CREATE TABLE IF NOT EXISTS went_sum (kept TEXT NOT NULL, matter TEXT NOT NULL, hits INTEGER NOT NULL, first INTEGER NOT NULL, PRIMARY KEY (kept, matter))";

const PLACED_TABLE: &str = "CREATE TABLE IF NOT EXISTS placed (kept TEXT NOT NULL, how TEXT NOT NULL, matter TEXT NOT NULL, at REAL NOT NULL, PRIMARY KEY (kept, how))";

fn placed_there(c: &Connection) -> Result<bool> {
    Ok(one(
        c,
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'placed'",
        [],
    )?
    .is_some())
}

/// Where one session was placed whole, and how: the person's word before what it was opened for, and only a matter
/// that is there.
pub(crate) fn placed_of(c: &Connection, kept: &str) -> Result<Option<(String, String)>> {
    if !placed_there(c)? {
        return Ok(None);
    }
    Ok(one(
        c,
        "SELECT p.matter, p.how FROM placed p JOIN matters m ON m.id = p.matter WHERE p.kept = ? ORDER BY p.how = 'said' DESC LIMIT 1",
        [kept],
    )?
    .map(|r| {
        (
            text(crate::py::at(&r, "matter")),
            text(crate::py::at(&r, "how")),
        )
    }))
}

/// Every session placed whole: kept id -> (matter, how), the person's word before what it was opened for.
pub(crate) fn placed_all(c: &Connection) -> Result<HashMap<String, (String, String)>> {
    if !placed_there(c)? {
        return Ok(HashMap::new());
    }
    Ok(dicts(
        c,
        "SELECT p.kept, p.matter, p.how FROM placed p JOIN matters m ON m.id = p.matter ORDER BY p.how = 'said'",
        [],
    )?
    .into_iter()
    .map(|r| {
        (
            text(crate::py::at(&r, "kept")),
            (
                text(crate::py::at(&r, "matter")),
                text(crate::py::at(&r, "how")),
            ),
        )
    })
    .collect())
}

/// Where a word went, as it was traced: a repository, the session itself, or a matter the person named.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Tgt {
    R(String),
    T(String),
    M(String),
}

/// One word traced: (seg, n, at, target, how, why); no target for a trial's.
#[derive(Debug, Clone)]
pub(crate) struct Traced {
    pub seg: i64,
    pub n: i64,
    pub at: Value,
    pub tgt: Option<Tgt>,
    pub how: &'static str,
    pub why: String,
}

struct Turn {
    seg: i64,
    n: i64,
    at: Value,
    said_at: Value,
    fp: String,
    hits: Counter,
}

/// A session's words traced, and what its steps touched in all: each project's folder, its weight (a changed file
/// and a path in the person's own words three, any other step one; a step that names no file of any project counts
/// one for the project of the session's own folder, where it stands in one), and the first line
/// (`seg * 1000000 + n`) that touched it. Only of the projects that count for it (`only_its_own`), and nothing for a
/// trial's, nor for a session the person placed whole: that one is where they put it.
pub(crate) struct Trace {
    pub rows: Vec<Traced>,
    pub sums: Vec<(String, i64, i64)>,
}

/// What the reading of a session's steps rests on beside its words and the disk (`place_roots` reads it).
pub struct Ground {
    /// The workspaces, with their folders.
    spaces: Vec<Row>,
    /// The matters there are: whose folder each is, and which the person made one.
    known: Rows,
    /// All that of it which has a say, in short.
    mark: String,
}

impl Ground {
    fn new(spaces: Vec<Row>, known: Rows) -> Ground {
        let mut all: Vec<String> = Vec::new();
        for sp in &spaces {
            let (id, away) = (crate::py::at(sp, "id"), crate::py::at(sp, "archived"));
            for p in crate::py::at(sp, "places").as_array().into_iter().flatten() {
                all.push(format!("{id} {} {}", truthy(away), get(p, "path")));
            }
        }
        // (a session's own matter put into a project makes no two projects one)
        let made_one = (known.iter())
            .filter(|(_, m)| at(m, "kind") != "talk" && truthy(at(m, "into_")))
            .map(|(id, m)| format!("{id} {}", at(m, "into_")));
        all.extend(made_one);
        all.sort();
        let mark = sha1_hex(&all.join("\n"))[..12].to_string();
        Ground {
            spaces,
            known,
            mark,
        }
    }

    /// What the session K was gone through by: the workspace it is in, and all this. Another one later (it was moved to
    /// another workspace, one's folders have changed, two projects were made one), and it is gone through again. '' for
    /// one in no workspace, which is read the same whatever there is.
    fn of(&self, k: &Value) -> String {
        match text(at(k, "space")) {
            s if s.is_empty() => s,
            s => format!("{s} {}", self.mark),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `d[k]` of a row that is a dict.
pub(crate) fn at<'a>(d: &'a Value, k: &str) -> &'a Value {
    get(d, k)
}

/// `x or time.time()`.
pub(crate) fn or_now(x: Option<f64>) -> f64 {
    x.filter(|t| *t != 0.0).unwrap_or_else(sturnus_base::now)
}

fn columns(c: &Connection, table: &str) -> Result<HashSet<String>> {
    Ok(dicts(c, &format!("PRAGMA table_info({table})"), [])?
        .iter()
        .map(|r| text(crate::py::at(r, "name")))
        .collect())
}

/// Where in LOW a name stands, as `re.search(r'(?<![a-z0-9_-])' + re.escape(t) + r'(?![a-z0-9_-])', low)` finds an
/// ASCII one and `low.find(t)` any other: (start, end), as places in LOW.
fn name_at(t: &str, low: &str) -> Option<(usize, usize)> {
    if t.is_ascii() {
        let r = fre(&format!(r"(?<![a-z0-9_-]){}(?![a-z0-9_-])", esc(t)));
        r.find(low).ok().flatten().map(|m| (m.start(), m.end()))
    } else {
        low.find(t).map(|i| (i, i + t.len()))
    }
}

/// The words with the part between A and B taken out, white space run together: what is left once a name is.
fn without(low: &str, span: (usize, usize)) -> String {
    squash(&format!("{} {}", &low[..span.0], &low[span.1..]))
}

/// Whose the tasks of a scope are (`Matters::scoped`): `of`, the project; `folder`, the one of its folders they were
/// noted in, which was another project's before it was made one with it; `elsewhere`, that this folder leads to another
/// project's repository by now: how far the releases there have come says nothing of what was noted here.
pub(crate) struct Whose {
    pub(crate) of: String,
    pub(crate) folder: String,
    pub(crate) elsewhere: bool,
}
pub(crate) type Scoped = HashMap<String, Whose>;

/// A window in which nothing was said yet, as LIVE has it: no list has those, and no count.
pub(crate) fn unsaid(live: &Value, kid: &str) -> bool {
    truthy(get(get(live, kid), "unsaid"))
}

pub struct Matters {
    pub book: Arc<Book>,
    pub roots: Arc<Roots>,
    pub repo: Arc<Repo>,
    pub key_of: KeyOf,
    /// (kept id -> (when its words were last gone through, how long that took))
    pub walked: Mutex<HashMap<String, (f64, f64)>>,
    busy: Mutex<()>,
    /// (called once a going-through has read what it needs of the record and before it works the paths out: tests
    /// hold a going-through there, as the Python's replace `_trace` or `in_text`)
    #[doc(hidden)]
    pub trace_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Matters {
    pub fn new(
        book: Arc<Book>,
        roots: Option<Arc<Roots>>,
        repo: Option<Arc<Repo>>,
        key_of: Option<KeyOf>,
    ) -> Result<Matters> {
        let m = Matters {
            book,
            roots: roots.unwrap_or_else(|| Arc::new(Roots::new(None, &[]))),
            repo: repo.unwrap_or_else(|| Arc::new(Repo::new(None))),
            key_of: key_of.unwrap_or_else(|| {
                Box::new(|root: &str| {
                    format!("p-{}", &sha1_hex(&realpath(&pjoin(root, ".git")))[..12])
                })
            }),
            walked: Mutex::new(HashMap::new()),
            busy: Mutex::new(()),
            trace_hook: Mutex::new(None),
        };
        m.book.tx(|c| {
            for s in SCHEMA.split(';') {
                if !strip(s).is_empty() {
                    c.execute(s, [])?;
                }
            }
            if !columns(c, "asks")?.contains("blocks") {
                // (a record from before answers carried blocks)
                c.execute("ALTER TABLE asks ADD COLUMN blocks TEXT NOT NULL DEFAULT ''", [])?;
            }
            // (a record from before a step was named for what fits no matter, where words went was kept with them, what
            // was found for them was kept beside what was used, and what the bot looked at was kept)
            for col in ["next", "went", "found", "looked"] {
                if !columns(c, "asks")?.contains(col) {
                    c.execute(&format!("ALTER TABLE asks ADD COLUMN {col} TEXT NOT NULL DEFAULT ''"), [])?;
                }
            }
            // (a record from before a matter could have several pages: its one page is the first of them, with no name)
            c.execute("INSERT OR IGNORE INTO pages (matter, name, url, made, at) SELECT matter, '', url, at, at FROM products", [])?;
            c.execute("DELETE FROM products", [])?;
            c.execute(SUM_TABLE, [])?;
            // (a record from before a session's workspace had a say in which projects count for it: `Ground::of`. None there:
            // gone through by a program from before that, which one gone back to for a while may do again)
            if !columns(c, "went_seen")?.contains("within") {
                c.execute("ALTER TABLE went_seen ADD COLUMN within TEXT", [])?;
            }
            // (a session's own matter that the person merged into a project was their word on where that session
            // belongs. By these rules the session may have a project of its folder, and its words would pass the
            // merge by: so the merge is kept as what it meant, the session placed on that project. Only where the
            // session was still its own matter's by its last word (one that went on to work in a repository was
            // that repository's, and stays so); a placing of the person's that is there already stands. Once for
            // a record, before anything reads it by these rules: taken back by the person, it is not made again)
            if one(c, "SELECT 1 FROM meta WHERE key = ?", [MERGES_KEY])?.is_none() {
                c.execute_batch(PLACED_TABLE)?;
                let rows = m.rows_c(c)?;
                let now = sturnus_base::now();
                for r in dicts(
                    c,
                    "SELECT id, key, into_ FROM matters WHERE kind = 'talk' AND into_ IS NOT NULL AND into_ != ''",
                    [],
                )? {
                    let (own, kid, to) = (
                        text(crate::py::at(&r, "id")),
                        text(crate::py::at(&r, "key")),
                        m.real(&rows, &text(crate::py::at(&r, "into_"))),
                    );
                    let project = rows
                        .get(&to)
                        .is_some_and(|x| among(at(x, "kind"), &["repo", "hand"]));
                    let last = one(
                        c,
                        "SELECT matter FROM went WHERE kept = ? AND matter != '' ORDER BY seg * 1000000 + n DESC LIMIT 1",
                        [&kid],
                    )?;
                    let still = last.is_some_and(|l| text(crate::py::at(&l, "matter")) == own);
                    if project && still && one(c, "SELECT 1 FROM kept WHERE id = ?", [&kid])?.is_some() {
                        c.execute(
                            "INSERT OR IGNORE INTO placed (kept, how, matter, at) VALUES (?, 'said', ?, ?)",
                            params![kid, to, now],
                        )?;
                    }
                }
                c.execute(
                    "INSERT OR IGNORE INTO meta (key, value) VALUES (?, '1')",
                    [MERGES_KEY],
                )?;
            }
            // (a record nothing was gone through in yet has nothing to go through again: `index`)
            c.execute(
                "INSERT OR IGNORE INTO meta (key, value) SELECT ?, ? WHERE NOT EXISTS (SELECT 1 FROM went_seen)",
                params![TRACED_KEY, TRACED_BY],
            )?;
            Ok(())
        })?;
        Ok(m)
    }

    // ---------- the index: where each word went ----------

    pub fn mid(kind: &str, key: &str) -> String {
        format!("m-{}", &sha1_hex(&format!("{kind}\x1f{key}"))[..10])
    }

    /// The matter of a repository or of a session, made the first time a word leads to it: at the end of the row,
    /// where it stays.
    pub(crate) fn _matter(
        &self,
        c: &Connection,
        kind: &str,
        key: &str,
        title: &str,
        at: &Value,
    ) -> Result<String> {
        let mid = Self::mid(kind, key);
        if one(c, "SELECT 1 FROM matters WHERE id = ?", [&mid])?.is_none() {
            let pos = crate::py::int(crate::py::at(
                &one(c, "SELECT MAX(pos) m FROM matters", [])?.unwrap_or_default(),
                "m",
            )) + 1;
            let made = if truthy(at) {
                at.clone()
            } else {
                json!(sturnus_base::now())
            };
            c.execute(
                "INSERT OR IGNORE INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, ?)",
                params![mid, kind, key, title, pos, Arg(&made)],
            )?;
        }
        Ok(mid)
    }

    pub fn temp(folder: &str) -> bool {
        let f = format!("{}/", normpath(folder));
        temp_dirs().iter().any(|t| f.starts_with(t.as_str()))
    }

    /// Go through one session's words and say where each went: [(seg, n, at, target, how, why)], target ('r', a
    /// repository) or ('t', the session itself) or ('m', a matter the person named) or None (a trial). Only reads,
    /// and holds nothing of the record while it works: a long session takes a moment. A placing of the person's is
    /// kept by what the word says and when (why holds that), so it stays with its word when the conversation is read
    /// again from further back and every number in it changes; and the words after it follow it as they would follow
    /// a counted one.
    pub(crate) fn _trace(&self, k: &Value, ground: &Ground) -> Result<Trace> {
        let (kid, folder) = (text(at(k, "id")), text(at(k, "folder")));
        let temp = Self::temp(&folder);
        // (read whole and let go of: the deck writes to this file meanwhile, and would wait)
        let (placed, lines, whole) = self.book.read(|c| {
            Ok((
                dicts(c, "SELECT seg, n, matter, why, at FROM went WHERE kept = ? AND how = 'said' ORDER BY seg, n", [&kid])?,
                dicts(c, "SELECT seg, n, who, text, at, made FROM said WHERE kept = ? AND who IN ('user', 'tool') ORDER BY seg, n", [&kid])?,
                placed_of(c, &kid)?,
            ))
        })?;
        // (the whole session placed: by the person, which every word of it follows but one they placed by itself; or
        // opened for a matter, which stands where the repository of its folder would)
        let (put, opened) = match whole {
            Some((m, how)) if how == "said" => (Some(m), None),
            Some((m, _)) => (None, Some(m)),
            None => (None, None),
        };
        let hook = lock(&self.trace_hook).clone();
        if let Some(h) = hook {
            h();
        }
        let mut turns: Vec<Turn> = Vec::new();
        // (what the session's steps touched in all, in the order it came to each)
        let mut sums: Vec<(String, i64, i64)> = Vec::new();
        let home = if temp {
            None
        } else {
            self.roots.project(&folder)
        };
        let mut touched = |root: &str, weight: i64, line: i64| {
            if temp {
                return;
            }
            match sums.iter_mut().find(|s| s.0 == root) {
                Some(s) => s.1 += weight,
                // (of two touched as much, the project of the session's own folder goes before the other)
                None => sums.push((
                    root.to_string(),
                    weight,
                    if home.as_deref() == Some(root) {
                        -1
                    } else {
                        line
                    },
                )),
            }
        };
        // (the projects it changed something in)
        let mut changed: HashSet<String> = HashSet::new();
        // (whether the session has gone to work elsewhere: into another project's folder, or changing its files)
        let mut away = false;
        // (where its shell stands, which the next step begins in)
        let mut stands = folder.clone();
        let mut when = crate::py::or(at(k, "made"), 0);
        for r in &lines {
            let rt = text(crate::py::at(r, "text"));
            let line = crate::py::int(crate::py::at(r, "seg")) * 1_000_000
                + crate::py::int(crate::py::at(r, "n"));
            if crate::py::at(r, "who") == "user" {
                when = crate::py::or(crate::py::at(r, "at"), when); // (a word with no time of its own: that of the word before it)
                let mut hits = Counter::default();
                // (what amail typed there is another session's words, or the deck's, not the person's)
                let theirs = rt.trim_start().starts_with("[amail]");
                for root in self.roots.in_text(&rt, "") {
                    hits.add(&root, 3);
                    if !theirs {
                        touched(&root, 3, line);
                    }
                }
                turns.push(Turn {
                    seg: crate::py::int(crate::py::at(r, "seg")),
                    n: crate::py::int(crate::py::at(r, "n")),
                    at: when.clone(),
                    said_at: crate::py::at(r, "at").clone(),
                    fp: fp(&rt),
                    hits,
                });
            } else if let Some(t) = turns.last_mut() {
                let weight = if WRITES.is_match(&rt) { 3 } else { 1 };
                let step = self
                    .roots
                    .step(&rt, if temp { "" } else { &folder }, &stands);
                // (what it changed, as its line in the conversation told it; of a step kept before that was noted, as
                // far as the beginning of it that was kept tells)
                let paths: Vec<String> = match crate::py::at(r, "made").as_str() {
                    _ if temp => Vec::new(),
                    Some(l) => l.lines().map(str::to_string).collect(),
                    None => made_in(&rt),
                };
                // (Codex says beside each command where it runs, from the session's folder)
                let shell = rt.starts_with("Bash(");
                let from = if shell { &stands } else { &folder };
                let made = self.roots.changed(&paths, &folder, from);
                stands = step.stands;
                let of_home = |r: &String| Some(r) == home.as_ref();
                // (a step that changes files counts for the projects of these, not for what else stands in it: the
                // folder it was run in, the paths in what it writes. And a project it changed something in counts also
                // where its words name nothing of it: a path with a space in it, a command by a path from where the
                // shell stands. Of its own project only where it changes files: work put into the repository the
                // session is in is as any command there)
                let mut found = step.found;
                if weight == 3 && !paths.is_empty() {
                    found.retain(|r| made.contains(r));
                }
                for root in &made {
                    if !found.contains(root) && (weight == 3 || !of_home(root)) {
                        found.push(root.clone());
                    }
                }
                // (a step that names no file of any project is done where the session stands: a command run there,
                // say. It counts for the project there, so that a session opened in a project is not moved by the
                // one file of another it looked at. Until the session goes to work elsewhere — it goes into another
                // project's folder, or changes a file of another: from then on such a step in its own folder is
                // about either, and counts for none, until it changes a file of its own project again)
                if found.is_empty() {
                    let at = if step.stood == folder {
                        home.clone()
                    } else {
                        self.roots.project(&step.stood)
                    };
                    if let Some(at) = at.filter(|at| !(away && Some(at) == home.as_ref())) {
                        touched(&at, 1, line);
                    }
                }
                if weight == 3 && !found.is_empty() {
                    away = !found.iter().any(of_home);
                } else if step.into.iter().any(|r| !of_home(r)) {
                    away = true;
                }
                for root in found {
                    t.hits.add(&root, 1);
                    touched(&root, weight, line);
                }
                changed.extend(made);
            }
        }
        // (its own wherever they are: those it changed something in, the one it was opened in, the one it was opened for)
        let own = (changed.iter().chain(&home)).map(|r| Self::mid("repo", r));
        let own = (own.chain(opened.clone()))
            .map(|m| self.real(&ground.known, &m))
            .collect();
        self.only_its_own(ground, &text(at(k, "space")), &own, &mut sums, &mut turns);
        let mut said: HashMap<(i64, i64), String> = HashMap::new();
        let mut taken: HashSet<(i64, i64)> = HashSet::new();
        for p in &placed {
            // (each placing finds its word again: at its number if that still says the same, else by what it says and when)
            let (pwhy, pat) = (text(crate::py::at(p, "why")), crate::py::at(p, "at"));
            let same = |t: &Turn| {
                t.fp == pwhy
                    && (pat.is_null()
                        || t.said_at.is_null()
                        || (crate::py::num0(&t.said_at) - crate::py::num0(pat)).abs() < 1.0)
            };
            let key = (
                crate::py::int(crate::py::at(p, "seg")),
                crate::py::int(crate::py::at(p, "n")),
            );
            let t = turns
                .iter()
                .find(|t| (t.seg, t.n) == key && (pwhy.is_empty() || same(t)))
                .or_else(|| {
                    if pwhy.is_empty() {
                        None
                    } else {
                        turns
                            .iter()
                            .find(|t| !taken.contains(&(t.seg, t.n)) && same(t))
                    }
                });
            if let Some(t) = t {
                taken.insert((t.seg, t.n));
                said.insert((t.seg, t.n), text(crate::py::at(p, "matter")));
            }
        }
        let first = turns
            .iter()
            .find(|t| !t.hits.is_empty())
            .map(|t| t.hits.most_common(1)[0].0.clone());
        let (mut last, mut rows): (Option<Tgt>, Vec<Traced>) = (None, Vec::new());
        for t in &turns {
            let (seg, n) = (t.seg, t.n);
            if let Some(m) = said.get(&(seg, n)) {
                last = Some(Tgt::M(m.clone()));
                rows.push(Traced {
                    seg,
                    n,
                    at: t.at.clone(),
                    tgt: last.clone(),
                    how: "said",
                    why: t.fp.clone(),
                });
                continue;
            }
            if let Some(m) = &put {
                last = Some(Tgt::M(m.clone()));
                rows.push(Traced {
                    seg,
                    n,
                    at: t.at.clone(),
                    tgt: last.clone(),
                    how: "placed",
                    why: String::new(),
                });
                continue;
            }
            if temp {
                // (a session in a temporary folder is a trial: its words lead nowhere)
                rows.push(Traced {
                    seg,
                    n,
                    at: t.at.clone(),
                    tgt: None,
                    how: "none",
                    why: String::new(),
                });
                continue;
            }
            let (tgt, how, why) = if !t.hits.is_empty() {
                let mut w = Map::new();
                for (p, v) in t.hits.most_common(3) {
                    w.insert(basename(&p), json!(v));
                }
                (
                    Tgt::R(t.hits.most_common(1)[0].0.clone()),
                    "steps",
                    dumps(&Value::Object(w), false),
                )
            } else if let Some(l) = &last {
                (l.clone(), "carry", String::new())
            } else if let Some(m) = &opened {
                (Tgt::M(m.clone()), "start", String::new())
            } else if let Some(h) = &home {
                (Tgt::R(h.clone()), "home", String::new())
            } else if let Some(f) = &first {
                (Tgt::R(f.clone()), "lead", String::new())
            } else {
                (Tgt::T(kid.clone()), "talk", String::new())
            };
            last = Some(tgt.clone());
            rows.push(Traced {
                seg,
                n,
                at: t.at.clone(),
                tgt: Some(tgt),
                how,
                why,
            });
        }
        // (a session the person placed whole is where they put it, whatever its steps touched)
        let sums = if put.is_some() { Vec::new() } else { sums };
        Ok(Trace { rows, sums })
    }

    /// Take out of what a session's steps touched (SUMS) and its turns named what does not count for it. A session is
    /// its workspace's (SPACE): one that is in another workspace than a project may look into it on the way, to clear the
    /// disk or to see how something was done there, and is not about that project however often it looks. So a project
    /// outside the session's workspace counts only where it is one of OWN: the session changed something in it, or was
    /// opened in it or for it. And where the project it touched most is one that does not count, its looks say nothing
    /// of what it is about at all: then nothing is left but OWN, or a session that looked into every project there is
    /// would be on whichever of its own workspace's it came by. For a session in no workspace all of it counts.
    /// Projects the person made one are one here, in the workspace where any of them is.
    fn only_its_own(
        &self,
        ground: &Ground,
        space: &str,
        own: &HashSet<String>,
        sums: &mut Vec<(String, i64, i64)>,
        turns: &mut [Turn],
    ) {
        if space.is_empty() {
            return;
        }
        let known = &ground.known;
        let whose = |root: &str| self.real(known, &Self::mid("repo", root));
        let near: HashSet<String> = known
            .iter()
            .filter(|(_, m)| at(m, "kind") == "repo")
            .filter(|(_, m)| self.in_space(&ground.spaces, space, &text(at(m, "key"))))
            .map(|(id, _)| self.real(known, id))
            .collect();
        let inside =
            |root: &str| near.contains(&whose(root)) || self.in_space(&ground.spaces, space, root);
        let top = self.top(
            known,
            sums.iter().map(|s| (Self::mid("repo", &s.0), s.1, s.2)),
        );
        let passed = top.is_some_and(|m| {
            !own.contains(&m) && !sums.iter().any(|s| whose(&s.0) == m && inside(&s.0))
        });
        let counts = |root: &str| own.contains(&whose(root)) || (!passed && inside(root));
        sums.retain(|s| counts(&s.0));
        for t in turns {
            t.hits.retain(counts);
        }
    }

    /// Whether the project in the folder KEY is in the workspace SPACE: one of that workspace's folders holds it, and
    /// no other workspace has a folder nearer to it. (Two workspaces may have the same folder, written in another case:
    /// it is in both. An archived one takes nothing from the others, as with the sessions: `nearest`.)
    fn in_space(&self, spaces: &[Row], space: &str, key: &str) -> bool {
        let (mut its, mut others) = (0, 0);
        for sp in spaces {
            let own = crate::py::at(sp, "id") == space;
            if !own && truthy(crate::py::at(sp, "archived")) {
                continue;
            }
            for p in crate::py::at(sp, "places").as_array().into_iter().flatten() {
                let base = self.base_of(p);
                if Roots::same(key, &base) || Roots::under(key, &base) {
                    let nearest = if own { &mut its } else { &mut others };
                    *nearest = base.len().max(*nearest);
                }
            }
        }
        its > 0 && its >= others
    }

    /// Whether what was gone through of a session, by its row SEEN of `went_seen`, is all there is: MARK is how far its
    /// record goes now, ON what it is gone through by (`Ground::of`).
    fn still(seen: &Row, mark: &str, on: &str) -> bool {
        let of = |k: &str| crate::py::at(seen, k).as_str();
        of("mark") == Some(mark) && of("within") == Some(on)
    }

    /// Write down where a session's words went, as traced, in place of what was there: the matters they lead to
    /// are made here when new. And what its steps touched in all (`went_sum`): the project they touched most is the
    /// session's (`_of_c`), and has its matter made here where no word led to it by itself.
    pub(crate) fn _walk(&self, c: &Connection, k: &Value, traced: &Trace) -> Result<()> {
        let kid = text(at(k, "id"));
        let mut mids: HashMap<Tgt, String> = HashMap::new();
        let mut rows = Vec::new();
        for t in &traced.rows {
            if let Some(tgt) = &t.tgt
                && !mids.contains_key(tgt)
            {
                let mid = match tgt {
                    Tgt::M(m) => m.clone(),
                    Tgt::R(r) => self._matter(c, "repo", r, &basename(r), &t.at)?,
                    Tgt::T(_) => self._matter(c, "talk", &kid, "", &t.at)?,
                };
                mids.insert(tgt.clone(), mid);
            }
            let mid = t.tgt.as_ref().map_or(String::new(), |g| mids[g].clone());
            rows.push((t.seg, t.n, mid, t.how, t.why.clone(), t.at.clone()));
        }
        c.execute("DELETE FROM went WHERE kept = ?", [&kid])?;
        let mut st = c.prepare("INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, ?, ?, ?)")?;
        for (seg, n, mid, how, why, when) in rows {
            st.execute(params![kid, seg, n, mid, how, why, Arg(&when)])?;
        }
        c.execute("DELETE FROM went_sum WHERE kept = ?", [&kid])?;
        // (the most; of two with as much the one it came to first, then the smaller id: as `_of_c` reads it)
        if let Some(top) = traced.sums.iter().max_by(|a, b| {
            (a.1, std::cmp::Reverse(a.2), Self::mid("repo", &b.0)).cmp(&(
                b.1,
                std::cmp::Reverse(b.2),
                Self::mid("repo", &a.0),
            ))
        }) {
            self._matter(c, "repo", &top.0, &basename(&top.0), at(k, "made"))?;
        }
        let mut st = c.prepare(
            "INSERT OR REPLACE INTO went_sum (kept, matter, hits, first) VALUES (?, ?, ?, ?)",
        )?;
        for (root, hits, first) in &traced.sums {
            st.execute(params![kid, Self::mid("repo", root), hits, first])?;
        }
        Ok(())
    }

    /// Tell what finds the project of a folder the workspaces' folders, and those of the projects there are. Gives what
    /// the reading of a session's steps rests on.
    pub fn place_roots(&self) -> Result<Ground> {
        let spaces = self.book.spaces()?;
        let paths: Vec<String> = spaces
            .iter()
            .flat_map(|sp| {
                crate::py::at(sp, "places")
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .map(|p| text(get(&p, "path")))
            .collect();
        self.roots.place(paths.iter().map(String::as_str));
        // (and the folders the record knows projects by: one that is gone from the disk is still its project's)
        let known: Rows = self.book.read(|c| {
            Ok(dicts(c, "SELECT id, kind, key, into_ FROM matters", [])?
                .into_iter()
                .map(|r| (text(crate::py::at(&r, "id")), Value::Object(r)))
                .collect())
        })?;
        let repos = known.values().filter(|m| at(m, "kind") == "repo");
        self.roots.know(repos.filter_map(|m| at(m, "key").as_str()));
        Ok(Ground::new(spaces, known))
    }

    /// Bring the index up to what was said: the sessions whose record changed since they were last gone through.
    /// Returns how many were gone through. One at a time: a second caller meanwhile takes what is there, unless it
    /// WAITs. EAGER: also those gone through a moment ago (before words are sent somewhere by what the index says).
    pub fn index(&self, force: bool, now: Option<f64>, wait: bool, eager: bool) -> Result<usize> {
        let now = or_now(now);
        let _busy = if force || wait {
            lock(&self.busy)
        } else {
            match self.busy.try_lock() {
                Ok(g) => g,
                Err(TryLockError::Poisoned(p)) => p.into_inner(),
                Err(TryLockError::WouldBlock) => return Ok(0),
            }
        };
        let ground = self.place_roots()?;
        // (a record gone through by other rules than these: every session is gone through again, once)
        if self.book.meta(TRACED_KEY, None)?.as_deref() != Some(TRACED_BY) {
            self.book.tx(|c| {
                // (what is left of sessions no longer in the record: they have no mark to be found by below)
                c.execute(
                    "DELETE FROM went WHERE kept NOT IN (SELECT id FROM kept)",
                    [],
                )?;
                c.execute(
                    "DELETE FROM went_sum WHERE kept NOT IN (SELECT id FROM kept)",
                    [],
                )?;
                // (their marks say nothing any more; they stay, for one that is dropped before its turn comes to be found by)
                c.execute("UPDATE went_seen SET mark = ''", [])?;
                Ok(())
            })?;
            self.book.meta(TRACED_KEY, Some(TRACED_BY))?;
            // (the folders the record knows projects by are read before anything is gone through: above)
        }
        let (marks, seen, kept, put) = self.book.read(|c| {
            let marks: Vec<(String, String)> = dicts(
                c,
                "SELECT kept, MAX(seg * 1000000 + n) m, COUNT(*) c FROM said GROUP BY kept",
                [],
            )?
            .iter()
            .map(|r| {
                let r = Value::Object(r.clone());
                (
                    text(at(&r, "kept")),
                    format!(
                        "{}:{}",
                        crate::py::py_str(at(&r, "m")),
                        crate::py::py_str(at(&r, "c"))
                    ),
                )
            })
            .collect();
            let seen: HashMap<String, Row> =
                dicts(c, "SELECT kept, mark, within FROM went_seen", [])?
                    .into_iter()
                    .map(|r| (text(crate::py::at(&r, "kept")), r))
                    .collect();
            let kept: Map<String, Value> =
                dicts(c, "SELECT id, folder, title, made, space FROM kept", [])?
                    .into_iter()
                    .map(|r| (text(crate::py::at(&r, "id")), Value::Object(r)))
                    .collect();
            // (the sessions placed whole, to let go of the placing of one that is no longer in the record)
            let put: Vec<String> = if placed_there(c)? {
                dicts(c, "SELECT kept FROM placed", [])?
                    .iter()
                    .map(|r| text(crate::py::at(r, "kept")))
                    .collect()
            } else {
                Vec::new()
            };
            Ok((marks, seen, kept, put))
        })?;
        let rested = |k: &str| match lock(&self.walked).get(k) {
            Some((when, took)) => sturnus_base::now() - when >= 30f64.min(took * walk_rest()),
            None => true,
        };
        let mut todo: Vec<(&(String, String), String)> = marks
            .iter()
            .filter_map(|it| Some((it, ground.of(kept.get(&it.0)?))))
            .filter(|((k, m), on)| {
                let same = seen.get(k).is_some_and(|r| Self::still(r, m, on));
                force || (!same && (eager || rested(k)))
            })
            .collect();
        // (the oldest first: matters take their places in the order they began)
        todo.sort_by(|a, b| {
            let made = |it: &(&(String, String), String)| crate::py::num0(&kept[&it.0.0]["made"]);
            made(a).total_cmp(&made(b))
        });
        let mut n = 0;
        for ((kid, mark), on) in todo {
            let t = sturnus_base::now();
            let traced = self._trace(&kept[kid], &ground)?;
            self.book.tx(|c| {
                self._walk(c, &kept[kid], &traced)?;
                c.execute(
                    "INSERT OR REPLACE INTO went_seen (kept, mark, at, within) VALUES (?, ?, ?, ?)",
                    params![kid, mark, now, on],
                )?;
                Ok(())
            })?;
            lock(&self.walked).insert(kid.clone(), (sturnus_base::now(), sturnus_base::now() - t));
            n += 1;
        }
        let gone: Vec<&String> = seen.keys().filter(|k| !kept.contains_key(*k)).collect();
        // (one nothing was ever said in has no mark, and may have been placed all the same)
        let unput: Vec<&String> = put.iter().filter(|k| !kept.contains_key(*k)).collect();
        if !gone.is_empty() || !unput.is_empty() {
            self.book.tx(|c| {
                for kid in &gone {
                    // (a session dropped from the record: nothing of it is left to point at)
                    c.execute("DELETE FROM went WHERE kept = ?", [kid])?;
                    c.execute("DELETE FROM went_sum WHERE kept = ?", [kid])?;
                    c.execute("DELETE FROM went_seen WHERE kept = ?", [kid])?;
                }
                for kid in &unput {
                    c.execute("DELETE FROM placed WHERE kept = ?", [kid])?;
                }
                Ok(())
            })?;
        }
        Ok(n)
    }

    /// Of the projects a session's steps touched (`went_sum`: matter, weight, the first line that touched it), the one
    /// the session is on: through merges, the greatest weight; of two as great the one it came to first, then the
    /// smaller id. A matter that has no row is passed over (touched, and no matter was ever made for it).
    pub(crate) fn most(
        &self,
        rows: &Rows,
        sums: impl Iterator<Item = (String, i64, i64)>,
    ) -> Option<String> {
        self.top(
            rows,
            sums.filter(|s| rows.contains_key(&self.real(rows, &s.0))),
        )
    }

    /// (as `most`, of matters that have a row and of those that have none)
    fn top(&self, rows: &Rows, sums: impl Iterator<Item = (String, i64, i64)>) -> Option<String> {
        let mut by: HashMap<String, (i64, i64)> = HashMap::new();
        for (matter, hits, first) in sums {
            let m = self.real(rows, &matter);
            let e = by.entry(m).or_insert((0, i64::MAX));
            e.0 += hits;
            e.1 = e.1.min(first);
        }
        by.into_iter()
            .max_by(|a, b| {
                (a.1.0, std::cmp::Reverse(a.1.1), &b.0).cmp(&(
                    b.1.0,
                    std::cmp::Reverse(b.1.1),
                    &a.0,
                ))
            })
            .map(|(m, _)| m)
    }

    // ---------- the person's own changes ----------

    /// The matter a matter was merged into, in the end.
    pub fn real(&self, rows: &Rows, mid: &str) -> String {
        let (mut mid, mut seen) = (mid.to_string(), HashSet::new());
        while let Some(r) = rows.get(&mid) {
            let into = at(r, "into_");
            if !truthy(into) || seen.contains(&mid) {
                break;
            }
            seen.insert(mid.clone());
            mid = text(into);
        }
        mid
    }

    /// What the tasks' record calls the project in FOLDER, a name from its path: a repository's, by its `.git` (`p-`), and
    /// the one the folder has while it is no repository (`d-`: `sturnus_mail::channels::key_of`). Both, of any folder: one
    /// can become a repository after its first tasks were noted. NOW: by where the path leads now, and as the disk
    /// spells it now (the case of its letters may have been changed since the record had it); else by the path as the
    /// record has it, which the folder had when its first tasks were noted, whatever stands there now.
    fn scopes_of(&self, folder: &str, now: bool) -> Vec<String> {
        let name = |kind: &str, p: &str| format!("{kind}-{}", &sha1_hex(p)[..12]);
        if !now {
            return vec![name("p", &pjoin(folder, ".git")), name("d", folder)];
        }
        let mut out = Vec::new();
        for f in [folder, &Roots::r#true(folder)] {
            out.extend([(self.key_of)(f), name("d", &realpath(f))]);
        }
        out
    }

    /// Whether the folder KEY of a project, which leads to TO by now, was another's than the one at TO: there was work on
    /// both at one time. (A folder that was moved, with a link left in its place, has its work at TO after that at KEY.)
    fn elsewhere(&self, key: &str, to: &str) -> bool {
        let to = self.roots.as_known(to.to_string());
        let when = |c: &Connection, which: &str, key: &str| {
            c.query_row(
                &format!("SELECT {which}(at) FROM went WHERE matter = ? AND at > 0"),
                [Self::mid("repo", key)],
                |r| r.get::<_, Option<f64>>(0),
            )
        };
        self.book
            .read(|c| Ok((when(c, "MIN", &to)?, when(c, "MAX", key)?)))
            .is_ok_and(|(first, last)| first.zip(last).is_some_and(|(first, last)| first < last))
    }

    /// The names the tasks' record may have for the project of the repository or folder ROOT, from the path it had when
    /// the record of projects first had it: a repository's, and a plain folder's.
    pub fn scopes_known(&self, root: &str) -> Vec<String> {
        self.scopes_of(&self.roots.as_known(root.to_string()), false)
    }

    /// Whose each scope of the tasks' record is: of a project that was made one with another, that one's. Two folders
    /// that had a project each may be one by now, the first a link to the second: what is noted there is the second's,
    /// and the first keeps what was noted in it before. So a folder has its own names before another gets them by
    /// leading to it, whichever of the two the record has first.
    pub(crate) fn scoped(&self, rows: &Rows) -> Scoped {
        let mut all: Vec<(bool, String, String, bool)> = (rows.values())
            .filter(|m| at(m, "kind") == "repo")
            .map(|m| {
                let (id, key) = (text(at(m, "id")), text(at(m, "key")));
                let to = realpath(&key);
                let (moved, elsewhere) = (to != key, to != key && self.elsewhere(&key, &to));
                (moved, key, self.real(rows, &id), elsewhere)
            })
            .collect();
        all.sort();
        let mut out = Scoped::new();
        for now in [false, true] {
            for (_, folder, of, elsewhere) in &all {
                for s in self.scopes_of(folder, now) {
                    out.entry(s).or_insert_with(|| Whose {
                        of: of.clone(),
                        folder: folder.clone(),
                        elsewhere: *elsewhere,
                    });
                }
            }
        }
        out
    }

    pub(crate) fn rows_c(&self, c: &Connection) -> Result<Rows> {
        Ok(dicts(c, "SELECT * FROM matters", [])?
            .into_iter()
            .map(|r| (text(crate::py::at(&r, "id")), Value::Object(r)))
            .collect())
    }

    pub fn rows(&self) -> Result<Rows> {
        self.book.read(|c| self.rows_c(c))
    }

    /// Rename a matter, put it away or bring it back, merge it into another (into: '' takes it out again), or move it
    /// to stand before another. All of what is asked, or none of it.
    pub fn set(
        &self,
        mid: &str,
        title: Option<&str>,
        hidden: Option<bool>,
        into: Option<&str>,
        before: Option<&str>,
    ) -> Result<bool> {
        self.book.tx(|c| {
            let rows = self.rows_c(c)?;
            if !rows.contains_key(mid) {
                return Ok(false);
            }
            if let Some(into) = into.filter(|i| !i.is_empty()) {
                // (not into itself, and not into one that is, by any number of steps, merged into it)
                let (mut at_, mut seen) = (Value::from(into), HashSet::new());
                while let Some(r) = at_.as_str().and_then(|a| rows.get(a))
                    && !seen.contains(&text(&at_))
                    && at_ != mid
                {
                    seen.insert(text(&at_));
                    at_ = at(r, "into_").clone();
                }
                if !rows.contains_key(into) || at_ == mid {
                    return Ok(false);
                }
            }
            if let Some(title) = title {
                let t = clip(title, 80);
                c.execute(
                    "UPDATE matters SET title = ?, titled = ? WHERE id = ?",
                    params![t, i64::from(!t.is_empty()), mid],
                )?;
            }
            if let Some(hidden) = hidden {
                c.execute(
                    "UPDATE matters SET hidden = ? WHERE id = ?",
                    params![hidden.then(sturnus_base::now), mid],
                )?;
            }
            if let Some(into) = into {
                c.execute(
                    "UPDATE matters SET into_ = ? WHERE id = ?",
                    params![(!into.is_empty()).then_some(into), mid],
                )?;
            }
            if let Some(before) = before
                && before != mid
                && let Some(b) = rows.get(before)
            {
                let pos = crate::py::int(at(b, "pos"));
                c.execute("UPDATE matters SET pos = pos + 1 WHERE pos >= ?", [pos])?;
                c.execute("UPDATE matters SET pos = ? WHERE id = ?", params![pos, mid])?;
            }
            Ok(true)
        })
    }

    /// A matter the person names themselves.
    pub fn add(&self, title: &str, now: Option<f64>) -> Result<Option<String>> {
        let now = or_now(now);
        let t = clip(title, 80);
        let key = format!("{now:.6}-{}", urandom_hex(4)?); // (two made in one moment are two)
        self.book.tx(|c| {
            if t.is_empty() {
                Ok(None)
            } else {
                Ok(Some(self._matter(c, "hand", &key, &t, &json!(now))?))
            }
        })
    }

    /// The person says where a word of theirs belongs (mid '': back to what counting says). The words after it in the
    /// session that only followed it go with it: the session is gone through again here and now, and no other
    /// going-through runs meanwhile (one that had read the old placing would write it back).
    pub fn r#move(&self, kept: &str, seg: i64, n: i64, mid: &str) -> Result<bool> {
        {
            let _busy = lock(&self.busy);
            let k = self.book.tx(|c| {
                let w = one(c, "SELECT at, text FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", params![kept, seg, n])?;
                let k = one(c, "SELECT id, folder, title, made, space FROM kept WHERE id = ?", [kept])?;
                let (Some(w), Some(k)) = (w, k) else { return Ok(None) };
                if !mid.is_empty() && one(c, "SELECT 1 FROM matters WHERE id = ?", [mid])?.is_none() {
                    return Ok(None);
                }
                if !mid.is_empty() {
                    // (kept by what the word says and when: its number is only where it stands now)
                    c.execute(
                        "INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, 'said', ?, ?)",
                        params![kept, seg, n, mid, fp(&text(crate::py::at(&w, "text"))), Arg(crate::py::at(&w, "at"))],
                    )?;
                } else {
                    c.execute("DELETE FROM went WHERE kept = ? AND seg = ? AND n = ?", params![kept, seg, n])?;
                }
                c.execute("DELETE FROM went_seen WHERE kept = ?", [kept])?;
                Ok(Some(Value::Object(k)))
            })?;
            let Some(k) = k else { return Ok(false) };
            let ground = self.place_roots()?;
            let traced = self._trace(&k, &ground)?;
            // (its mark is left unset: the next look goes through it once more, with whatever was said since)
            self.book.tx(|c| self._walk(c, &k, &traced))?;
        }
        lock(&self.walked).remove(kept);
        Ok(true)
    }

    /// One session's words gone through here and now, where something was said in it since it was last gone through:
    /// what `index` does for all of them, for the one, and waited for. For an answer that is acted on at once ("this
    /// project" asked by a session, whose note is filed and whose package is put by it; a session opened to go on
    /// from another, placed where that one is): the next going-through of all would come too late for it. True when
    /// it was gone through.
    pub fn index_one(&self, kept: &str, now: Option<f64>) -> Result<bool> {
        let now = or_now(now);
        let _busy = lock(&self.busy);
        let (k, mark, seen) = self.book.read(|c| {
            Ok((
                one(
                    c,
                    "SELECT id, folder, title, made, space FROM kept WHERE id = ?",
                    [kept],
                )?,
                one(
                    c,
                    "SELECT MAX(seg * 1000000 + n) m, COUNT(*) c FROM said WHERE kept = ?",
                    [kept],
                )?,
                one(
                    c,
                    "SELECT mark, within FROM went_seen WHERE kept = ?",
                    [kept],
                )?,
            ))
        })?;
        let (Some(k), Some(mark)) = (k, mark) else {
            return Ok(false);
        };
        let (k, mark) = (Value::Object(k), Value::Object(mark));
        if !truthy(at(&mark, "c")) {
            return Ok(false); // (nothing was said in it)
        }
        let mark = format!(
            "{}:{}",
            crate::py::py_str(at(&mark, "m")),
            crate::py::py_str(at(&mark, "c"))
        );
        let ground = self.place_roots()?;
        let on = ground.of(&k);
        // (gone through by other rules than these, it is gone through now: those of all the others come after)
        if self.book.meta(TRACED_KEY, None)?.as_deref() == Some(TRACED_BY)
            && seen.is_some_and(|r| Self::still(&r, &mark, &on))
        {
            return Ok(false);
        }
        let t = sturnus_base::now();
        let traced = self._trace(&k, &ground)?;
        self.book.tx(|c| {
            self._walk(c, &k, &traced)?;
            c.execute(
                "INSERT OR REPLACE INTO went_seen (kept, mark, at, within) VALUES (?, ?, ?, ?)",
                params![kept, mark, now, on],
            )?;
            Ok(())
        })?;
        lock(&self.walked).insert(
            kept.to_string(),
            (sturnus_base::now(), sturnus_base::now() - t),
        );
        Ok(true)
    }

    /// The person says where a whole session belongs (HOW `said`; mid '': taken back, and counting says again), or a
    /// session is opened for a matter (HOW `start`: it stands where the repository of the session's folder would, and
    /// never in place of the person's word on the session, which it outlasts). Its words are gone through again here
    /// and now, as when one word is moved.
    pub fn place(&self, kept: &str, mid: &str, how: &str, now: Option<f64>) -> Result<bool> {
        if !matches!(how, "said" | "start") {
            return Ok(false);
        }
        let now = or_now(now);
        {
            let _busy = lock(&self.busy);
            let k = self.book.tx(|c| {
                let Some(k) = one(
                    c,
                    "SELECT id, folder, title, made, space FROM kept WHERE id = ?",
                    [kept],
                )?
                else {
                    return Ok(None);
                };
                // (a project: a repository's matter or one made by hand, never a session's own)
                if !mid.is_empty()
                    && one(
                        c,
                        "SELECT 1 FROM matters WHERE id = ? AND kind IN ('repo', 'hand')",
                        [mid],
                    )?
                    .is_none()
                {
                    return Ok(None);
                }
                c.execute_batch(PLACED_TABLE)?;
                if mid.is_empty() {
                    c.execute(
                        "DELETE FROM placed WHERE kept = ? AND how = ?",
                        params![kept, how],
                    )?;
                } else {
                    c.execute(
                        "INSERT OR REPLACE INTO placed (kept, how, matter, at) VALUES (?, ?, ?, ?)",
                        params![kept, how, mid, now],
                    )?;
                }
                c.execute("DELETE FROM went_seen WHERE kept = ?", [kept])?;
                Ok(Some(Value::Object(k)))
            })?;
            let Some(k) = k else { return Ok(false) };
            let ground = self.place_roots()?;
            let traced = self._trace(&k, &ground)?;
            // (its mark is left unset, as after a word moved: the next look goes through it once more)
            self.book.tx(|c| self._walk(c, &k, &traced))?;
        }
        lock(&self.walked).remove(kept);
        Ok(true)
    }

    /// Something thrown in: kept as said, whole (one too long is refused: `TooLong`), with the matter it names if it
    /// names one.
    pub fn idea_add(
        &self,
        text_: &str,
        matter: &str,
        how: &str,
        now: Option<f64>,
    ) -> Result<Option<String>> {
        let t = strip(text_).to_string();
        if t.is_empty() {
            return Ok(None);
        }
        if t.chars().count() > IDEA_MAX {
            return Err(TooLong.into());
        }
        let now = or_now(now);
        let iid = format!(
            "i-{}",
            &sha1_hex(&format!("{}\x1f{t}", crate::py::float_repr(now)))[..10]
        );
        self.book.tx(|c| {
            let (mut matter, mut how) = (matter, how);
            if !matter.is_empty()
                && one(c, "SELECT 1 FROM matters WHERE id = ?", [matter])?.is_none()
            {
                (matter, how) = ("", "");
            }
            c.execute(
                "INSERT OR IGNORE INTO ideas (id, text, at, matter, how) VALUES (?, ?, ?, ?, ?)",
                params![
                    iid,
                    t,
                    now,
                    matter,
                    if matter.is_empty() { "" } else { how }
                ],
            )?;
            Ok(())
        })?;
        Ok(Some(iid))
    }

    /// An idea's fate: used (with what it became), dropped, open again; or the matter it belongs to.
    pub fn idea_set(
        &self,
        iid: &str,
        state: Option<&str>,
        matter: Option<&str>,
        used: Option<&str>,
    ) -> Result<bool> {
        self.book.tx(|c| {
            if one(c, "SELECT 1 FROM ideas WHERE id = ?", [iid])?.is_none() {
                return Ok(false);
            }
            if let Some(state) = state.filter(|s| ["open", "used", "dropped"].contains(s)) {
                let closed = (state != "open").then(sturnus_base::now);
                c.execute(
                    "UPDATE ideas SET state = ?, closed = ? WHERE id = ?",
                    params![state, closed, iid],
                )?;
            }
            if let Some(used) = used {
                c.execute(
                    "UPDATE ideas SET used = ? WHERE id = ?",
                    params![clip(used, 200), iid],
                )?;
            }
            if let Some(matter) = matter
                && (matter.is_empty()
                    || one(c, "SELECT 1 FROM matters WHERE id = ?", [matter])?.is_some())
            {
                c.execute(
                    "UPDATE ideas SET matter = ?, how = ? WHERE id = ?",
                    params![matter, if matter.is_empty() { "" } else { "said" }, iid],
                )?;
            }
            Ok(true)
        })
    }

    /// The ideas in a state (None: in any), the latest first.
    pub fn ideas(&self, state: Option<&str>, limit: i64) -> Result<Vec<Value>> {
        self.book.read(|c| {
            let rows = match state.filter(|s| !s.is_empty()) {
                Some(s) => dicts(
                    c,
                    "SELECT * FROM ideas WHERE state = ? ORDER BY at DESC LIMIT ?",
                    params![s, limit],
                )?,
                None => dicts(c, "SELECT * FROM ideas ORDER BY at DESC LIMIT ?", [limit])?,
            };
            Ok(rows.into_iter().map(Value::Object).collect())
        })
    }

    fn rows_or(&self, rows: Option<&Rows>) -> Result<Rows> {
        match rows {
            Some(r) => Ok(r.clone()),
            None => self.rows(),
        }
    }

    /// The one matter a text names by its title, or None: none named, or more than one.
    pub fn named(&self, text_: &str, rows: Option<&Rows>) -> Result<Option<String>> {
        let rows = self.rows_or(rows)?;
        let low = lower(text_);
        let mut hits: Vec<String> = Vec::new();
        for m in rows.values() {
            let t = lower(&text(at(m, "title")));
            if truthy(at(m, "hidden")) || t.chars().count() < 3 {
                continue;
            }
            if name_at(&t, &low).is_some() {
                let r = self.real(&rows, &text(at(m, "id")));
                if !hits.contains(&r) {
                    hits.push(r);
                }
            }
        }
        Ok(if hits.len() == 1 { hits.pop() } else { None })
    }

    /// As `named`, with where in the (lowered) words the name stands: (matter, (start, end)), or None: none named, or
    /// more than one. A matter merged into another is still named by the title it had.
    pub(crate) fn _named_at(&self, low: &str, rows: &Rows) -> Option<(String, (usize, usize))> {
        let mut hits: Vec<(String, (usize, usize))> = Vec::new();
        for m in rows.values() {
            let t = lower(&text(at(m, "title")));
            if truthy(at(m, "hidden")) || t.chars().count() < 3 {
                continue;
            }
            if let Some(span) = name_at(&t, low) {
                let r = self.real(rows, &text(at(m, "id")));
                if !hits.iter().any(|(k, _)| *k == r) {
                    hits.push((r, span));
                }
            }
        }
        if hits.len() == 1 { hits.pop() } else { None }
    }

    /// Where in the (lowered) words the name of a page stands that one matter alone has: (matter, (start, end)), or
    /// None: none, or pages of more than one matter. What a matter built is often called by a name of its own, and
    /// the matter is meant by it (「flexproxy 的会话」: the session of the matter that has a page of that name).
    pub(crate) fn _paged_at(
        &self,
        low: &str,
        rows: &Rows,
    ) -> Result<Option<(String, (usize, usize))>> {
        let pages = self.pages_of(Some(rows))?;
        let mut hits: Vec<(String, (usize, usize))> = Vec::new();
        let chars = |s: (usize, usize)| low[s.0..s.1].chars().count();
        for (mid, names) in &pages {
            for n in names {
                let t = squash(&lower(n));
                if t.chars().count() < 3 {
                    continue;
                }
                if let Some(span) = name_at(&t, low) {
                    match hits.iter_mut().find(|(k, _)| k == mid) {
                        // (the longest of a matter's names that stands there: 「quelea 控制台」 before 「控制台」)
                        Some(h) => {
                            if chars(span) > chars(h.1) {
                                h.1 = span;
                            }
                        }
                        None => hits.push((mid.clone(), span)),
                    }
                }
            }
        }
        if !hits.is_empty() {
            return Ok(if hits.len() == 1 { hits.pop() } else { None });
        }
        // (none as it stands: a name of Latin letters heard or typed a little wrong, 「flexyproxy」 for flexproxy, when
        // one word of what was said is near one such name and near no other, and is no matter's own name)
        let mut names: Vec<(String, String)> = Vec::new();
        for (mid, ns) in &pages {
            for n in ns {
                if n.is_ascii() && strip(n).chars().count() >= 5 {
                    let k = squash(&lower(n));
                    match names.iter_mut().find(|(x, _)| *x == k) {
                        Some(e) => e.1 = mid.clone(),
                        None => names.push((k, mid.clone())),
                    }
                }
            }
        }
        let titles: HashSet<String> = rows
            .values()
            .map(|m| lower(&text(at(m, "title"))))
            .collect();
        let word = re(r"[a-z0-9][a-z0-9_-]{4,}");
        let mut near: Vec<(f64, String, (usize, usize))> = Vec::new();
        for w in word.find_iter(low) {
            if titles.contains(w.as_str()) {
                continue;
            }
            for (n, _) in &names {
                near.push((
                    sturnus_base::difflib::ratio(w.as_str(), n),
                    n.clone(),
                    (w.start(), w.end()),
                ));
            }
        }
        near.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
        });
        let of = |n: &str| {
            names
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, m)| m.clone())
                .unwrap_or_default()
        };
        if let Some(best) = near.first()
            && best.0 >= 0.84
            && (near.len() < 2 || near[1].0 < 0.84 || of(&near[1].1) == of(&best.1))
        {
            return Ok(Some((of(&best.1), best.2)));
        }
        Ok(None)
    }

    /// The card a few words name outright, with nothing else said: (card, matter, span), or None. Counted, not read.
    /// The words as they stand are a card's name (after a lead-in that only asks: "show me", 「打开」); or they are that
    /// once the one matter they name is taken out of them, whole, where it stands, and the card is one a matter has.
    /// Anything more in them, and they are words like any other.
    /// OWN: the matter the words are said to (on its own page, or picked): a card a matter has, named with no matter,
    /// is then that matter's. VERB: only words that ask to see it with a verb (「打开看板」, not 「看板」 alone, which
    /// said to a matter's agent may be an answer to it).
    pub fn card_named(
        &self,
        text_: &str,
        rows: Option<&Rows>,
        own: &str,
        verb: bool,
    ) -> Result<Option<(String, String, String)>> {
        let low = squash(&lower(text_));
        if low.is_empty() || low.chars().count() > 60 {
            return Ok(None);
        }
        let mine = |m: &CardMatch| {
            let (card, span) = card_of(&m.word).unwrap_or(("", "day"));
            let card = if card == "review" && (m.word == "简报" || m.word == "brief") {
                "brief"
            } else {
                card
            };
            (card.to_string(), span.to_string())
        };
        if let Some(whole) = card_match(&CARD_RE, &low) {
            if verb && !whole.asked() {
                return Ok(None);
            }
            let (card, span) = card_of(&whole.word).unwrap_or(("", "day"));
            let (mc, _) = mine(&whole);
            if !own.is_empty() && MATTER_CARDS.contains(&mc.as_str()) {
                return Ok(Some((mc, own.to_string(), span.to_string())));
            }
            // (a card that only a matter has, named with no matter: no page's name)
            return Ok(if card_needs_matter(card) == Some(true) {
                None
            } else {
                Some((card.to_string(), String::new(), span.to_string()))
            });
        }
        let rows = self.rows_or(rows)?;
        let mut at_ = self._named_at(&low, &rows);
        let mut rest = at_
            .as_ref()
            .and_then(|a| card_match(&CARD_RE, &without(&low, a.1)));
        if at_.is_none() {
            // (no matter named by its own name: one meant by the name of a page it alone has. Its product is the page
            // itself, which page_named opens)
            at_ = self._paged_at(&low, &rows)?;
            rest = at_
                .as_ref()
                .and_then(|a| card_match(&CARD_RE, &without(&low, a.1)));
            if rest.as_ref().is_some_and(|r| mine(r).0 == "product") {
                return Ok(None);
            }
        }
        let (Some(rest), Some(at_)) = (rest, at_) else {
            return Ok(None);
        };
        if verb && !rest.asked() {
            return Ok(None);
        }
        let (card, span) = mine(&rest);
        // (a page that is no matter's, with a matter named beside it, is not a page's name alone)
        Ok(if MATTER_CARDS.contains(&card.as_str()) {
            Some((card, at_.0, span))
        } else {
            None
        })
    }

    /// The pages that were given a name, by matter: {matter: [name, ...]}, in the order they were made. A matter
    /// merged into another: its pages are that one's.
    pub fn pages_of(&self, rows: Option<&Rows>) -> Result<Pages> {
        let rows = self.rows_or(rows)?;
        let got = self.book.read(|c| {
            dicts(
                c,
                "SELECT matter, name FROM pages WHERE name != '' ORDER BY made, name",
                [],
            )
        })?;
        let mut out: Pages = Vec::new();
        for r in got {
            let mid = self.real(&rows, &text(crate::py::at(&r, "matter")));
            let name = text(crate::py::at(&r, "name"));
            if rows.get(&mid).is_some_and(|m| !truthy(at(m, "hidden"))) {
                let i = match out.iter().position(|(k, _)| *k == mid) {
                    Some(i) => i,
                    None => {
                        out.push((mid.clone(), Vec::new()));
                        out.len() - 1
                    }
                };
                if !out[i].1.contains(&name) {
                    out[i].1.push(name);
                }
            }
        }
        Ok(out)
    }

    /// The page of a matter a few words name outright, by the name it was given (「打开 quelea 的控制台」, 「把
    /// flexproxy 调出来」): (matter, name), or None. Counted as a card's name is: the whole of the words, with at most
    /// the one matter it is a page of named beside it. With no matter named, the name must be the page of one matter
    /// alone (OWN: of that matter, when it has one of the name), and the words must ask to see it with a verb: a
    /// page has the name a session gave it, which may be any word, and the word alone is no request. A name of Latin
    /// letters heard a little wrong (「打开 flexyproxy」 for flexproxy) is still that page, when the words ask with a
    /// verb and it is near no other. VERB: only words that ask with a verb count, a matter named or not.
    pub fn page_named(
        &self,
        text_: &str,
        rows: Option<&Rows>,
        own: &str,
        verb: bool,
    ) -> Result<Option<(String, String)>> {
        let low = squash(&lower(text_));
        if low.is_empty() || low.chars().count() > 60 {
            return Ok(None);
        }
        let rows = self.rows_or(rows)?;
        // (a name as it is said -> {matter: the name as it was given})
        let mut by: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for (mid, names) in self.pages_of(Some(&rows))? {
            for n in names {
                let k = squash(&lower(&n));
                let i = match by.iter().position(|(x, _)| *x == k) {
                    Some(i) => i,
                    None => {
                        by.push((k, Vec::new()));
                        by.len() - 1
                    }
                };
                if !by[i].1.iter().any(|(m, _)| *m == mid) {
                    by[i].1.push((mid.clone(), n.clone()));
                }
            }
        }
        if by.is_empty() {
            return Ok(None);
        }
        let mut sorted: Vec<String> = by.iter().map(|(k, _)| k.clone()).collect();
        sorted.sort();
        let rule = pages_re(&sorted);
        let of_name = |n: &str| {
            by.iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let hit = |words: &str, only: &str, asking: bool| -> Option<(String, String)> {
            let m = card_match(&rule, words);
            let mut asked = m.as_ref().is_some_and(CardMatch::asked);
            let mut name = m.as_ref().map(|m| m.word.clone());
            if m.is_none() && own.is_empty() {
                // (no page's name as it stands: one heard a little wrong, where the words ask to see it. Not in words
                // said to a matter itself: those are its agent's unless they are plainly a page)
                let any = card_match(&CARD_ANY, words);
                asked = any.as_ref().is_some_and(CardMatch::asked);
                let mut near: Vec<(f64, String)> = Vec::new();
                if asked && let Some(any) = &any {
                    for (n, mids) in &by {
                        if n.is_ascii()
                            && n.chars().count() >= 5
                            && (only.is_empty() || mids.iter().any(|(m, _)| m == only))
                        {
                            near.push((sturnus_base::difflib::ratio(&any.word, n), n.clone()));
                        }
                    }
                }
                near.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                name = near
                    .first()
                    .filter(|best| best.0 >= 0.84 && (near.len() < 2 || near[1].0 < 0.84))
                    .map(|b| b.1.clone());
            }
            let name = name?;
            if asking && !asked {
                return None;
            }
            let of = of_name(&name);
            if let Some((m, n)) = of.iter().find(|(m, _)| m == only) {
                return Some((m.clone(), n.clone()));
            }
            if !only.is_empty() {
                return None;
            }
            if of.len() == 1 {
                Some(of[0].clone())
            } else {
                None
            }
        };
        // (said to a matter: its own page of the name first, then the page of the name wherever it is; the caller knows
        // whose pages count)
        let whole = hit(&low, own, true).or_else(|| {
            if own.is_empty() {
                None
            } else {
                hit(&low, "", true)
            }
        });
        if whole.is_some() {
            return Ok(whole);
        }
        Ok(match self._named_at(&low, &rows) {
            Some((mid, span)) => hit(&without(&low, span), &mid, verb),
            None => None,
        })
    }

    /// The matter a session's work is on, a project or the session's own: where the person put the whole session;
    /// else, with nothing said in it yet, what it was opened for; else the project its steps touched most
    /// (`went_sum`, as `of_sessions` reads it); for a session whose steps touched none, where the last of its words
    /// went. '' when none of these. (What `of_sessions` says of a session of a project, but for one nothing was said
    /// in and nothing placed: that one is here on no matter, there on the project it was opened in.)
    pub fn of_kept(&self, kid: &str) -> Result<String> {
        let (r, spoke, placed, rows, sums) = self.book.read(|c| {
            Ok((
                one(c, "SELECT matter FROM went WHERE kept = ? AND matter != '' ORDER BY seg DESC, n DESC LIMIT 1", [kid])?,
                one(c, "SELECT 1 FROM went WHERE kept = ? LIMIT 1", [kid])?.is_some(),
                placed_of(c, kid)?,
                self.rows_c(c)?,
                dicts(c, "SELECT matter, hits, first FROM went_sum WHERE kept = ?", [kid])?,
            ))
        })?;
        let most = self.most(
            &rows,
            sums.iter().map(|s| {
                (
                    text(crate::py::at(s, "matter")),
                    crate::py::int(crate::py::at(s, "hits")),
                    crate::py::int(crate::py::at(s, "first")),
                )
            }),
        );
        let mid = match (placed, most, r) {
            (Some((m, how)), _, _) if how == "said" || !spoke => self.real(&rows, &m),
            (_, Some(m), _) => m,
            (_, _, Some(r)) => self.real(&rows, &text(crate::py::at(&r, "matter"))),
            _ => String::new(),
        };
        Ok(if rows.contains_key(&mid) {
            mid
        } else {
            String::new()
        })
    }
}

/// `x in xs` of a value among strings.
pub(crate) fn among(x: &Value, xs: &[&str]) -> bool {
    x.as_str().is_some_and(|s| xs.contains(&s))
}
