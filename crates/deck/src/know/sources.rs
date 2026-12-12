//! The sources of the index: what Sturnus already keeps of the agents' work, each read only (nothing here writes to a
//! source) and without a model.
//!
//! Each source is read in units (a report, a story, a task, a matter's package, …), each with a stamp of its own (a
//! row's time, a file's time and size); and the source as a whole has a stamp too, which a pass compares first, so
//! that one that did not change costs a query or a look at a file. What each item is tied to:
//!
//! | source | units | matter |
//! |---|---|---|
//! | reports of days and weeks (`reviews`) | a report | a piece of work by the project it names, else by where its sessions' words went that day; a lesson and a problem by where their sessions' words went |
//! | stories (`stories.json`) | a conversation's story, stamped also by where its session's words went | where the person's word nearest a turn went (`went`); a topic by its turn; else where the session's words go now |
//! | a session's report (`reports.json`) | a conversation's report, stamped also by where its session's words went | where the session's words go now |
//! | tasks (`tasks.db`, read only) | a task | the repository matter whose project key is the task's scope; a workspace's task has none |
//! | a project's package (`pk_*`) | a matter's package | its matter |
//! | a matter's pages and files (`pages`, `mf_*`) | a matter's | their matter |
//! | skills (`SKILL.md` files) | all of them | a repository's skill its repository's matter; one of the machine none |
//! | workflows (their files) | all of them | a project's workflow its repository's matter; the person's own and the program's none |
//! | learned notes (`learned`) | a note | the matter of the folder it was written from (`learn`) |
//!
//! The summaries (`stories.json`, `reports.json`) lie in the cache folder, which may be thrown away and made again:
//! when a file is gone, what came of it goes from the index at the next pass. That is meant: the index holds nothing
//! its sources do not. (The stories keep a week: a story older than that is gone from the file, and so from here.)
//! Their items' matter is where their session's words went, which the person changes by moving a session to another
//! matter: so a summary's stamp holds that too, and its unit is read anew when it changes, the file or not.
//!
//! Who wrote an item (`by`) is one of a few phrases: `the person`; `session NAME` (`a session` when the name is not
//! known); `report of a day`, `report of a week` (a model's reading of that span); `a model's reading of session
//! NAME` (a story, a session's report); `a task` (what sessions, the assistant and the person said on it); `the
//! package`; `a skill file`; `a workflow file`; of a learned note the person rewrote, `the person, rewriting a note of
//! session NAME`. `the person` only where the record marks the person in a way no session can give as its name: a
//! page given with no name (a session's page always carries one), a file marked `you` (the files' door refuses a
//! session of that name), the person's words in a conversation, a note written with no session's name. Of the words
//! a conversation keeps as the person's, what amail handed the session in their place is amail's: `amail, from
//! session NAME` (the sender as the mail names it, its own word) or `amail` (`by_user`); and what Sturnus itself sent
//! there is said by its kind (`Sturnus, a task's brief`, `the bot's draft, sent by the person`, …: `said_by`,
//! `deck_said`).

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use rusqlite::{Connection, params, params_from_iter};
use serde_json::{Map, Value};
use sturnus_base::py;
use sturnus_matters::{Matters, Remembered, Rows};
use sturnus_store::{dicts, one};

use super::index::{Item, sha1_hex};
use super::{Kind, Know};

/// A source of the index. A pass asks its stamp first (None: it is not there at all, and what came of it goes);
/// only when that moved, its units with their stamps; and of those whose stamp moved, their items.
pub trait Source {
    fn name(&self) -> &'static str;
    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>>;
    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>>;
    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>>;
}

/// Every source, in the order a pass reads them (what is small and changes seldom first).
pub fn all() -> Vec<Box<dyn Source>> {
    vec![
        Box::new(Learned),
        Box::new(Reviews::default()),
        Box::new(Tasks::default()),
        Box::new(Package),
        Box::new(MatterFiles::default()),
        Box::new(Stories::default()),
        Box::new(Reports::default()),
        Box::new(Skills::default()),
        Box::new(Workflows::default()),
    ]
}

// ---------- who wrote it, and what it belongs to ----------

pub const PERSON: &str = "the person";

/// A session by its name, as an item says who wrote it.
pub fn by_session(name: &str) -> String {
    let name = super::index::one_line(name, 80);
    if name.is_empty() {
        "a session".into()
    } else {
        format!("session {name}")
    }
}

/// How what amail puts into a session in the person's place begins: the mail and the channel's posts it hands a
/// session (`sturnus_mail::mail_text`, `news_text`; through a Codex thread's queue, `codex queue --message`, they land
/// in the thread as the person's message), what it tells a session at its start, and the line the deck types in to
/// wake one (`[amail] 有新消息`). The reports of days read words that begin so as no word of the person's either
/// (`sturnus_reviews::review::HARNESS`), and a session's hook does not take them for the person speaking. amail's own
/// (`sturnus_mail::guard::MARK`): one constant for all who write or read it.
pub const AMAIL_MARK: &str = sturnus_mail::guard::MARK;

/// A sender's line of what amail hands a session: `- from NAME at 12:00…` (a mail), `- NAME (kind) at 12:00…` (a
/// post on a channel).
static SENDER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^- (?:from (\S+)|(\S+) \([^)\n]*\)) at [0-9]{1,2}:[0-9]{2}")
        .expect("the senders' pattern")
});

/// Who said a turn the record keeps as the person's (`who = user`) in the session KEPT (its kept id; '' when not
/// known), said at AT: what Sturnus itself sent there, by its kind (`deck_said::of_turn`: RAW, the words as the record
/// keeps them, before anything is hidden); else as `by_user` says of SHOWN, the same words as a session is shown them.
pub fn said_by(c: &Connection, kept: &str, raw: &str, shown: &str, at: f64) -> String {
    match crate::deck_said::of_turn(c, kept, raw, at) {
        Some(kind) => kind.by().into(),
        None => by_user(shown),
    }
}

/// Whether BY, who a turn of the conversation was said by (`said_by`), is something Sturnus sent itself (and not the
/// person, nor amail).
pub fn by_deck(by: &str) -> bool {
    crate::deck_said::KINDS.iter().any(|k| k.by() == by)
}

/// Who said TEXT, a word the record keeps as the person's (`who = user`): the person; or, when it is what amail
/// handed the session in their place (it begins `[amail]`, or a hook's heading line does and then it: an agent may
/// hand a hook's answer on so, `… hook feedback:`), `amail, from session NAME` (each sender the mail names that is a
/// session's name, `learn::a_name`, three at most: the mail's own word, not checked), else `amail`. Words that begin
/// as a task's brief does are Sturnus's (`deck_said::begins_as_task_brief`): so a turn from before Sturnus wrote down
/// what it sent is told by them too.
pub fn by_user(text: &str) -> String {
    let mut t = text.trim_start();
    if let Some((first, rest)) = t.split_once('\n')
        && first
            .trim_end()
            .to_ascii_lowercase()
            .ends_with("hook feedback:")
    {
        t = rest.trim_start();
    }
    if !t.starts_with(AMAIL_MARK) {
        if crate::deck_said::begins_as_task_brief(t) {
            return crate::deck_said::Kind::Task.by().into();
        }
        return PERSON.into();
    }
    let mut names: Vec<&str> = vec![];
    for l in t.lines() {
        let Some(c) = SENDER.captures(l) else {
            continue;
        };
        let name = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
        if super::learn::not_a_name(name).is_none() && !names.contains(&name) {
            names.push(name);
            if names.len() == 3 {
                break;
            }
        }
    }
    match names.len() {
        0 => "amail".into(),
        1 => format!("amail, from session {}", names[0]),
        _ => format!("amail, from sessions {}", names.join(", ")),
    }
}

/// A model's reading of a session (its story, its report).
fn by_reading(name: &str) -> String {
    let name = super::index::one_line(name, 80);
    if name.is_empty() {
        "a model's reading of a session".into()
    } else {
        format!("a model's reading of session {name}")
    }
}

/// Who decided, as a story, a report or a task says it.
fn decided_by(v: &Value) -> &'static str {
    match v.as_str() {
        Some("user" | "person" | "you") => "the person",
        Some("agent") => "an agent",
        _ => "not said",
    }
}

fn text(v: &Value, k: &str) -> String {
    py::text(py::get(v, k))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    py::get(v, k).as_array().map_or(&[], Vec::as_slice)
}

/// A value as words: a text as it is; a number or a truth as written; anything else as JSON.
fn words(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

/// Whether the record has these tables (a part that never loaded made none).
fn has_tables(c: &Connection, names: &[&str]) -> anyhow::Result<bool> {
    let mut n = 0;
    for name in names {
        let got: i64 = c.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            [name],
            |r| r.get(0),
        )?;
        n += got;
    }
    Ok(n as usize == names.len())
}

/// The session that lasts and which of its conversations a conversation SID (`kind:conv`, as the summaries key it)
/// is.
pub fn kept_of_conv(c: &Connection, sid: &str) -> anyhow::Result<Option<(String, i64)>> {
    let Some((kind, conv)) = sid.split_once(':') else {
        return Ok(None);
    };
    Ok(one(
        c,
        "SELECT kept, n FROM segs WHERE kind = ? AND conv = ?",
        params![kind, conv],
    )?
    .map(|r| (py::text(&r["kept"]), py::int(&r["n"]))))
}

/// Where the person's word of a session's conversation nearest the time AT went: the matter, '' for none.
fn went_near(c: &Connection, kid: &str, seg: i64, at: f64) -> anyhow::Result<String> {
    Ok(one(
        c,
        "SELECT matter FROM went WHERE kept = ? AND seg = ? AND matter != '' ORDER BY abs(COALESCE(at, 0) - ?) LIMIT 1",
        params![kid, seg, at],
    )?
    .map_or(String::new(), |r| py::text(&r["matter"])))
}

/// Where most of the words of the sessions KIDS went between SINCE and UNTIL (else at any time): '' for none.
fn most_went(c: &Connection, kids: &[String], since: f64, until: f64) -> anyhow::Result<String> {
    if kids.is_empty() {
        return Ok(String::new());
    }
    let marks = vec!["?"; kids.len()].join(", ");
    for bounded in [true, false] {
        let sql = format!(
            "SELECT matter, COUNT(*) n FROM went WHERE kept IN ({marks}) AND matter != '' {} GROUP BY matter ORDER BY n DESC, matter LIMIT 1",
            if bounded {
                "AND at >= ? AND at < ?"
            } else {
                ""
            }
        );
        let mut args: Vec<Value> = kids.iter().map(|k| Value::String(k.clone())).collect();
        if bounded {
            args.push(since.into());
            args.push(until.into());
        }
        let r = one(
            c,
            &sql,
            params_from_iter(args.iter().map(sturnus_store::Arg)),
        )?;
        if let Some(r) = r {
            return Ok(py::text(&r["matter"]));
        }
    }
    Ok(String::new())
}

/// A stamp of where the words went, all sessions together: any word more or less moves it, and so does a session
/// gone through again or a word the person put to another matter (the matters mark each session gone through in
/// `went_seen`, and take the mark away when the person moves one of its words). '' while the matters keep no such
/// tables.
fn went_stamp(c: &Connection) -> anyhow::Result<String> {
    if !has_tables(c, &["went", "went_seen"])? {
        return Ok(String::new());
    }
    let (n, last): (i64, i64) = c.query_row(
        "SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM went",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let seen: String = c.query_row(
        "SELECT COUNT(*) || ':' || TOTAL(at) || ':' || COALESCE(group_concat(kept || '=' || mark, ','), '') \
         FROM (SELECT kept, mark, at FROM went_seen ORDER BY kept)",
        [],
        |r| r.get(0),
    )?;
    Ok(format!("{n}:{last}:{}", sha1_hex(&seen)))
}

/// Where the words of the session of the conversation SID went: the matter of its last word, and every matter any
/// of them went to. What a summary's items are tied to, so that a session moved to another matter moves its stamp.
fn went_of_conv(c: &Connection, sid: &str) -> anyhow::Result<String> {
    if !has_tables(c, &["went", "segs"])? {
        return Ok(String::new());
    }
    let Some((kid, _)) = kept_of_conv(c, sid)? else {
        return Ok(String::new());
    };
    let last = one(
        c,
        "SELECT matter FROM went WHERE kept = ? AND matter != '' ORDER BY at DESC, seg DESC, n DESC LIMIT 1",
        [&kid],
    )?
    .map_or(String::new(), |r| py::text(&r["matter"]));
    let mut st = c.prepare("SELECT DISTINCT matter FROM went WHERE kept = ? ORDER BY matter")?;
    let all = st
        .query_map([&kid], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(format!("{last}|{}", all.join(",")))
}

/// The matter a session's words go to now ('' for none): `Matters::of_kept`.
fn of_kept(k: &Know, kid: &str) -> String {
    if kid.is_empty() {
        return String::new();
    }
    k.record().of_kept(kid).unwrap_or_default()
}

/// The matters by the names a report may give a project: each matter's title and its folder's name, in lower case.
fn by_name(k: &Know) -> HashMap<String, String> {
    let (rows, titles) = k.titles();
    let mut out = HashMap::new();
    for (mid, m) in &rows {
        if py::truthy(py::get(m, "into_")) {
            continue;
        }
        if let Some(t) = titles.get(mid) {
            out.entry(t.to_lowercase()).or_insert_with(|| mid.clone());
        }
        if py::get(m, "kind") == "repo" {
            let base = py::basename(&text(m, "key")).to_lowercase();
            out.entry(base).or_insert_with(|| mid.clone());
        }
    }
    out
}

/// A repository's matter, when there is one ('' otherwise).
fn repo_matter(rows: &Rows, repo: &str) -> String {
    let mid = Matters::mid("repo", repo);
    if rows.contains_key(&mid) {
        mid
    } else {
        String::new()
    }
}

/// The repositories of the matters that are not put away or merged.
fn repos(k: &Know) -> Vec<String> {
    let rows = k.record().rows().unwrap_or_default();
    let mut out: Vec<String> = rows
        .values()
        .filter(|m| {
            py::get(m, "kind") == "repo"
                && !py::truthy(py::get(m, "hidden"))
                && !py::truthy(py::get(m, "into_"))
        })
        .map(|m| text(m, "key"))
        .filter(|r| !r.is_empty())
        .collect();
    out.sort();
    out
}

/// A file's stamp: its time and size. None when it is not there (or is no file).
fn file_stamp(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    m.is_file()
        .then(|| format!("{}:{}", py::mtime_ns(&m), m.len()))
}

/// A file's time, in seconds; 0 when it cannot be had.
fn file_time(p: &str) -> f64 {
    std::fs::metadata(p)
        .ok()
        .map_or(0.0, |m| py::mtime_ns(&m) as f64 / 1e9)
}

/// A JSON file of the cache read whole (up to 128 MiB): the object it holds. A file that is no JSON, or holds no
/// object, holds nothing.
fn read_object(p: &Path) -> Map<String, Value> {
    let mut b = Vec::new();
    let read = std::fs::File::open(p).and_then(|f| f.take(128 << 20).read_to_end(&mut b));
    if read.is_err() {
        return Map::new();
    }
    match serde_json::from_slice::<Value>(&b) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

// ---------- learned notes ----------

/// The notes sessions wrote for the next session (`amail learn`), from their own table (`learned`): a unit a note,
/// stamped by when it last changed, how it stands and what its text is; an item of kind `learned` for each note that
/// stands, and none for one replaced, found wrong or set aside (it is no hit; `amail open` reads it in its table).
/// A note is put in the index the moment it is written or changed (`learn::index_note`): a pass finds its unit as it
/// was written, and only makes the index again where it was dropped.
pub struct Learned;

impl Source for Learned {
    fn name(&self) -> &'static str {
        "learned"
    }
    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        k.book.read(|c| {
            if !has_tables(c, &["learned"])? {
                return Ok(None);
            }
            let (n, most, sum): (i64, f64, f64) = c.query_row(
                "SELECT COUNT(*), COALESCE(MAX(changed), 0), COALESCE(SUM(changed), 0) FROM learned",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            Ok(Some(format!("{n}:{most}:{sum}")))
        })
    }
    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        k.book.read(|c| {
            let mut st = c.prepare(&format!("SELECT {} FROM learned", super::learn::COLUMNS))?;
            let got = st.query_map([], super::learn::Note::of_row)?;
            let mut out = vec![];
            for n in got {
                let n = n?;
                out.push((n.unit(), n.stamp()));
            }
            Ok(out)
        })
    }
    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let id = unit.strip_prefix("learned:").unwrap_or(unit);
        Ok(k.note(id)?
            .filter(super::learn::Note::stands)
            .map(|n| n.item())
            .into_iter()
            .collect())
    }
}

// ---------- the reports of days and weeks ----------

/// The reports of days and weeks (`reviews`): their lessons and problems (kind `lesson`) and their work (`work`).
/// A month's and a year's are read from these and say them again: they are left out.
#[derive(Default)]
pub struct Reviews {
    names: Option<HashMap<String, String>>,
}

/// The report a unit or a source key names: (span, key).
pub fn review_of(unit: &str) -> Option<(String, String)> {
    let rest = unit.strip_prefix("review:")?;
    let rest = rest.split('#').next()?;
    let (span, key) = rest.split_once(':')?;
    Some((span.to_string(), key.to_string()))
}

impl Source for Reviews {
    fn name(&self) -> &'static str {
        "review"
    }

    // (a report written moves `made`, also when what it was read from had not changed and it stays as it was: the
    // units are then listed and none is read again. A report's own stamp is what it was written from (`basis`),
    // whether its span had ended, and its headline: none of them asks for the body to be read)
    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        k.book.read(|c| {
            let (n, m): (i64, f64) = c.query_row(
                "SELECT COUNT(*), COALESCE(MAX(made), 0) FROM reviews WHERE span IN ('day', 'week')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok(Some(format!("{n}:{m}")))
        })
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        k.book.read(|c| {
            Ok(dicts(
                c,
                "SELECT span, key, basis, whole, head FROM reviews WHERE span IN ('day', 'week') AND basis != ''",
                [],
            )?
            .into_iter()
            .map(|r| {
                (
                    format!("review:{}:{}", py::text(&r["span"]), py::text(&r["key"])),
                    format!(
                        "{}:{}:{}",
                        py::text(&r["basis"]),
                        py::int(&r["whole"]),
                        py::text(&r["head"])
                    ),
                )
            })
            .collect())
        })
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let (span, key) = review_of(unit).ok_or_else(|| anyhow::anyhow!("no report: {unit}"))?;
        let Some(r) = k.book.review(&span, &key)? else {
            return Ok(vec![]);
        };
        let body: Value = serde_json::from_str(&py::text(&r["body"]))?;
        if !body.is_object() {
            anyhow::bail!("the report {span} {key} holds no object");
        }
        let (since, until) = sturnus_reviews::review::bounds(&span, &key)?;
        let by = if span == "day" {
            "report of a day"
        } else {
            "report of a week"
        };
        let names = self.names.get_or_insert_with(|| by_name(k)).clone();
        let kids = |x: &Value| -> Vec<String> {
            list(x, "s")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        };
        let mut out = Vec::new();
        k.book.read(|c| {
            for (i, x) in list(&body, "lessons").iter().enumerate() {
                let what = if x.is_string() {
                    words(x)
                } else {
                    text(x, "what")
                };
                if what.trim().is_empty() {
                    continue;
                }
                let matter = most_went(c, &kids(x), since, until)?;
                out.push(Item::new(
                    Kind::Lesson,
                    &format!("{unit}#lessons/{i}"),
                    &matter,
                    since,
                    by,
                    &what,
                    &what,
                ));
            }
            for (i, x) in list(&body, "problems").iter().enumerate() {
                let what = text(x, "what");
                if what.trim().is_empty() {
                    continue;
                }
                let cause = text(x, "cause");
                let fixed = if py::get(x, "fixed") == &Value::Bool(true) {
                    "yes"
                } else {
                    "no"
                };
                let mut t = what.clone();
                if !cause.is_empty() {
                    t += &format!("\nCause: {cause}");
                }
                t += &format!("\nFixed: {fixed}");
                let matter = most_went(c, &kids(x), since, until)?;
                out.push(Item::new(
                    Kind::Lesson,
                    &format!("{unit}#problems/{i}"),
                    &matter,
                    since,
                    by,
                    &what,
                    &t,
                ));
            }
            for (i, x) in list(&body, "work").iter().enumerate() {
                let thing = text(x, "thing");
                if thing.trim().is_empty() {
                    continue;
                }
                let project = text(x, "project");
                let did: Vec<String> = list(x, "did").iter().map(words).collect();
                let state = text(x, "state");
                let mut t = thing.clone();
                if !project.is_empty() {
                    t += &format!(" ({project})");
                }
                for d in &did {
                    t += &format!("\n- {d}");
                }
                if !state.is_empty() {
                    t += &format!("\nState: {state}");
                }
                let line = match did.first() {
                    Some(d) => format!("{thing}: {d}"),
                    None => thing.clone(),
                };
                let matter = match names.get(&project.to_lowercase()) {
                    Some(m) if !project.is_empty() => m.clone(),
                    _ => most_went(c, &kids(x), since, until)?,
                };
                out.push(Item::new(
                    Kind::Work,
                    &format!("{unit}#work/{i}"),
                    &matter,
                    since,
                    by,
                    &line,
                    &t,
                ));
            }
            Ok(())
        })?;
        Ok(out)
    }
}

// ---------- stories ----------

/// Each conversation's story (`stories.json` in the cache): what was decided in a turn (`decision`), with why; what
/// was settled by topic (`decision`); what got done (`work`).
#[derive(Default)]
pub struct Stories {
    file: Option<Map<String, Value>>,
}

impl Stories {
    fn file<'a>(&'a mut self, k: &Know) -> &'a Map<String, Value> {
        self.file
            .get_or_insert_with(|| read_object(&k.cache.join("stories.json")))
    }
}

impl Source for Stories {
    fn name(&self) -> &'static str {
        "story"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        let Some(f) = file_stamp(&k.cache.join("stories.json")) else {
            return Ok(None);
        };
        Ok(Some(format!("{f}|{}", k.book.read(went_stamp)?)))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        let file = self.file(k);
        k.book.read(|c| {
            let mut out = vec![];
            for (sid, v) in file.iter().filter(|(_, v)| v.is_object()) {
                out.push((
                    format!("story:{sid}"),
                    format!(
                        "{}:{}:{}:{}",
                        words(py::get(v, "at")),
                        list(v, "turns").len(),
                        list(v, "topics").len(),
                        went_of_conv(c, sid)?
                    ),
                ));
            }
            Ok(out)
        })
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let sid = unit.strip_prefix("story:").unwrap_or(unit).to_string();
        let Some(s) = self.file(k).get(&sid).cloned() else {
            return Ok(vec![]);
        };
        let by = by_reading(&text(&s, "name"));
        let at0 = py::num0(py::get(&s, "at"));
        let tie = k.book.read(|c| kept_of_conv(c, &sid))?;
        let whole = tie
            .as_ref()
            .map_or(String::new(), |(kid, _)| of_kept(k, kid));
        let turns = list(&s, "turns").to_vec();
        // (a turn's time and matter, by its number from 1; and, when the words that began it were Sturnus's own, of
        // what kind: what a model read there as decided by the person was not)
        let mut of_turn: Vec<(f64, String)> = Vec::with_capacity(turns.len());
        let mut began: Vec<Option<String>> = Vec::with_capacity(turns.len());
        k.book.read(|c| {
            for t in &turns {
                let at = py::num(py::get(t, "at")).unwrap_or(at0);
                let m = match &tie {
                    Some((kid, seg)) => went_near(c, kid, *seg, at)?,
                    None => String::new(),
                };
                of_turn.push((at, if m.is_empty() { whole.clone() } else { m }));
                let words = text(t, "words");
                let kid = tie.as_ref().map_or("", |(kid, _)| kid.as_str());
                let by = said_by(c, kid, &words, &words, at);
                began.push(by_deck(&by).then_some(by));
            }
            Ok(())
        })?;
        let decided = |v: &Value, n: usize| -> String {
            match began.get(n.wrapping_sub(1)).cloned().flatten() {
                Some(by) if decided_by(v) == PERSON => {
                    format!("{by} (a model read it as the person)")
                }
                _ => decided_by(v).to_string(),
            }
        };
        let mut out = Vec::new();
        for (i, t) in turns.iter().enumerate() {
            if !t.is_object() {
                continue;
            }
            let (at, matter) = of_turn[i].clone();
            let n = i + 1;
            for (j, d) in list(t, "decided").iter().enumerate() {
                let what = text(d, "what");
                if what.trim().is_empty() {
                    continue;
                }
                let why = text(d, "why");
                let mut body = what.clone();
                if !why.is_empty() {
                    body += &format!("\nWhy: {why}");
                }
                body += &format!("\nDecided by: {}", decided(py::get(d, "by"), n));
                out.push(Item::new(
                    Kind::Decision,
                    &format!("story:{sid}#{n}/decided/{j}"),
                    &matter,
                    at,
                    &by,
                    &what,
                    &body,
                ));
            }
            let ask = text(t, "ask");
            for (j, d) in list(t, "done").iter().enumerate() {
                let done = words(d);
                if done.trim().is_empty() {
                    continue;
                }
                let mut body = done.clone();
                if !ask.is_empty() {
                    body += &format!("\nAsked: {ask}");
                }
                out.push(Item::new(
                    Kind::Work,
                    &format!("story:{sid}#{n}/done/{j}"),
                    &matter,
                    at,
                    &by,
                    &done,
                    &body,
                ));
            }
        }
        for (j, x) in list(&s, "topics").iter().enumerate() {
            let now = text(x, "now");
            if now.trim().is_empty() {
                continue;
            }
            let topic = text(x, "topic");
            let n = py::int(py::get(x, "n"));
            let (at, matter) = if n >= 1 && (n as usize) <= of_turn.len() {
                of_turn[n as usize - 1].clone()
            } else {
                (at0, whole.clone())
            };
            let why = text(x, "why");
            let was: Vec<String> = list(x, "was").iter().map(words).collect();
            let mut body = now.clone();
            if !why.is_empty() {
                body += &format!("\nWhy: {why}");
            }
            if !was.is_empty() {
                body += &format!("\nBefore: {}", was.join("; "));
            }
            body += &format!(
                "\nDecided by: {}",
                decided(py::get(x, "by"), usize::try_from(n).unwrap_or(0))
            );
            let line = if topic.is_empty() {
                now.clone()
            } else {
                format!("{topic}: {now}")
            };
            out.push(Item::new(
                Kind::Decision,
                &format!("story:{sid}#topic/{j}"),
                &matter,
                at,
                &by,
                &line,
                &body,
            ));
        }
        Ok(out)
    }
}

// ---------- a session's report ----------

/// Each conversation's report (`reports.json` in the cache): what it got done (`work`) and decided (`decision`).
#[derive(Default)]
pub struct Reports {
    file: Option<Map<String, Value>>,
}

impl Reports {
    fn file<'a>(&'a mut self, k: &Know) -> &'a Map<String, Value> {
        self.file
            .get_or_insert_with(|| read_object(&k.cache.join("reports.json")))
    }
}

impl Source for Reports {
    fn name(&self) -> &'static str {
        "report"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        let Some(f) = file_stamp(&k.cache.join("reports.json")) else {
            return Ok(None);
        };
        Ok(Some(format!("{f}|{}", k.book.read(went_stamp)?)))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        let file = self.file(k);
        k.book.read(|c| {
            let mut out = vec![];
            for (sid, v) in file.iter().filter(|(_, v)| py::get(v, "r").is_object()) {
                out.push((
                    format!("report:{sid}"),
                    format!("{}:{}", words(py::get(v, "at")), went_of_conv(c, sid)?),
                ));
            }
            Ok(out)
        })
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let sid = unit.strip_prefix("report:").unwrap_or(unit).to_string();
        let Some(s) = self.file(k).get(&sid).cloned() else {
            return Ok(vec![]);
        };
        let r = py::get(&s, "r");
        let by = by_reading(&text(&s, "name"));
        let at = py::num0(py::get(&s, "at"));
        let kid = k
            .book
            .read(|c| kept_of_conv(c, &sid))?
            .map_or(String::new(), |(kid, _)| kid);
        let matter = of_kept(k, &kid);
        let goal = text(r, "goal");
        let mut out = Vec::new();
        for (j, d) in list(r, "done").iter().enumerate() {
            let done = words(d);
            if done.trim().is_empty() {
                continue;
            }
            let mut body = done.clone();
            if !goal.is_empty() {
                body += &format!("\nGoal: {goal}");
            }
            out.push(Item::new(
                Kind::Work,
                &format!("report:{sid}#done/{j}"),
                &matter,
                at,
                &by,
                &done,
                &body,
            ));
        }
        for (j, d) in list(r, "decisions").iter().enumerate() {
            let what = text(d, "what");
            if what.trim().is_empty() {
                continue;
            }
            let body = format!("{what}\nDecided by: {}", decided_by(py::get(d, "by")));
            out.push(Item::new(
                Kind::Decision,
                &format!("report:{sid}#decisions/{j}"),
                &matter,
                at,
                &by,
                &what,
                &body,
            ));
        }
        Ok(out)
    }
}

// ---------- tasks ----------

/// Tasks (`tasks.db`, opened read-only as `amail task` opens it): each task's title, where it stands and its results
/// (`work`), and its decisions (`decision`). A task the person deleted is not read; one put away is.
#[derive(Default)]
pub struct Tasks {
    scopes: Option<HashMap<String, String>>,
}

impl Tasks {
    /// A project's key (a task's scope) -> its repository's matter.
    fn scopes(&mut self, k: &Know) -> &HashMap<String, String> {
        self.scopes.get_or_insert_with(|| {
            let rec = k.record();
            let rows = rec.rows().unwrap_or_default();
            rows.iter()
                .filter(|(_, m)| py::get(m, "kind") == "repo")
                .map(|(mid, m)| ((rec.key_of)(&text(m, "key")), mid.clone()))
                .collect()
        })
    }
}

fn task_db() -> anyhow::Result<Option<Connection>> {
    sturnus_mail::tasks::tasks_read(2.0)
}

impl Source for Tasks {
    fn name(&self) -> &'static str {
        "task"
    }

    fn stamp(&mut self, _k: &Know) -> anyhow::Result<Option<String>> {
        Ok(file_stamp(&sturnus_base::paths::tasks_db()))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        let Some(c) = task_db()? else {
            return Ok(vec![]);
        };
        let archived = c
            .prepare("SELECT name FROM pragma_table_info('tasks') WHERE name = 'archived'")?
            .exists([])?;
        let rows = dicts(
            &c,
            &format!(
                "SELECT id, at, scope, {} a FROM tasks WHERE deleted IS NULL",
                if archived { "archived" } else { "NULL" }
            ),
            [],
        )?;
        let scopes = self.scopes(k);
        Ok(rows
            .into_iter()
            .map(|r| {
                let matter = scopes
                    .get(&py::text(&r["scope"]))
                    .cloned()
                    .unwrap_or_default();
                (
                    format!("task:{}", py::text(&r["id"])),
                    format!("{}:{}:{matter}", words(&r["at"]), words(&r["a"])),
                )
            })
            .collect())
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let id = unit.strip_prefix("task:").unwrap_or(unit);
        let Some(c) = task_db()? else {
            return Ok(vec![]);
        };
        let Some(t) = one(
            &c,
            "SELECT * FROM tasks WHERE id = ? AND deleted IS NULL",
            [id],
        )?
        else {
            return Ok(vec![]);
        };
        let t = Value::Object(sturnus_mail::tasks::task_dict(t));
        let matter = self
            .scopes(k)
            .get(&text(&t, "scope"))
            .cloned()
            .unwrap_or_default();
        let (title, status) = (text(&t, "title"), text(&t, "status"));
        let at = py::num0(py::get(&t, "at"));
        let mut body = format!("{title}\nState: {status}");
        for (k_, label) in [("now", "Now"), ("next", "Next")] {
            let v = text(&t, k_);
            if !v.is_empty() {
                body += &format!("\n{label}: {v}");
            }
        }
        let results: Vec<String> = list(&t, "results").iter().map(words).collect();
        if !results.is_empty() {
            body += "\nResults:";
            for r in &results {
                body += &format!("\n- {r}");
            }
        }
        let mut out = vec![Item::new(
            Kind::Work,
            &format!("task:{id}"),
            &matter,
            at,
            "a task",
            &format!("{title} [{status}]"),
            &body,
        )];
        for (j, d) in list(&t, "decisions").iter().enumerate() {
            let what = text(d, "what");
            if what.trim().is_empty() {
                continue;
            }
            let topic = text(d, "topic");
            let line = if topic.is_empty() {
                what.clone()
            } else {
                format!("{topic}: {what}")
            };
            let body = format!(
                "{what}\nDecided by: {}\nOn the task: {title}",
                decided_by(py::get(d, "by"))
            );
            let when = py::num(py::get(d, "at")).unwrap_or(at);
            out.push(Item::new(
                Kind::Decision,
                &format!("task:{id}#decisions/{j}"),
                &matter,
                when,
                "a task",
                &line,
                &body,
            ));
        }
        Ok(out)
    }
}

// ---------- a project's package ----------

/// The lists of a package the index reads, and the kind each item of one is. (`needs` are what was asked of a
/// project, in the words of who asked: not read.)
pub const PACK_LISTS: [(&str, Kind); 8] = [
    ("guides", Kind::Howto),
    ("flows", Kind::Howto),
    ("issues", Kind::Issue),
    ("choices", Kind::Decision),
    ("parts", Kind::Project),
    ("features", Kind::Project),
    ("deploys", Kind::Project),
    ("links", Kind::Project),
];

/// A package's item as a line and a text: its name and what is said of it first, then each of its fields.
pub fn pack_item(list_: &str, b: &Value) -> (String, String) {
    let t = |k: &str| text(b, k);
    let title = if list_ == "links" {
        let what = t("what");
        format!(
            "{} → {} ({}){}",
            t("from"),
            t("to"),
            t("kind"),
            if what.is_empty() {
                String::new()
            } else {
                format!(": {what}")
            }
        )
    } else {
        t("title")
    };
    let with = |s: String| {
        if s.is_empty() {
            title.clone()
        } else {
            format!("{title}: {s}")
        }
    };
    let line = match list_ {
        "issues" => format!("{title} [{}, {}]", t("kind"), t("state")),
        "parts" => with(t("does")),
        "features" => with(t("does")),
        "guides" => with(t("when")),
        "deploys" => with(
            [t("kind"), t("host"), t("url")]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        "choices" => with(t("why")),
        _ => title.clone(),
    };
    let mut lines = vec![title.clone()];
    if let Some(o) = b.as_object() {
        for (k, v) in o {
            if matches!(k.as_str(), "id" | "title") || (list_ == "links" && k == "what") {
                continue;
            }
            match v {
                Value::Array(a) if a.iter().all(|x| !x.is_object()) => {
                    let all: Vec<String> = a.iter().map(words).collect();
                    if !all.is_empty() {
                        lines.push(format!("{k}: {}", all.join(", ")));
                    }
                }
                Value::Array(a) => {
                    lines.push(format!("{k}:"));
                    for x in a {
                        let parts: Vec<String> = x
                            .as_object()
                            .map(|o| {
                                o.iter()
                                    .filter(|(_, v)| !v.is_null())
                                    .map(|(k, v)| format!("{k}: {}", words(v)))
                                    .collect()
                            })
                            .unwrap_or_else(|| vec![words(x)]);
                        lines.push(format!("- {}", parts.join("; ")));
                    }
                }
                Value::Null => {}
                other => {
                    let w = words(other);
                    if !w.is_empty() {
                        lines.push(format!("{k}: {w}"));
                    }
                }
            }
        }
    }
    (line, lines.join("\n"))
}

/// Each matter's package (`pk_about`, `pk_items`): its about and the items of its lists (`PACK_LISTS`).
pub struct Package;

impl Source for Package {
    fn name(&self) -> &'static str {
        "pack"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        k.book.read(|c| {
            if !has_tables(c, &["pk_about", "pk_items"])? {
                return Ok(None);
            }
            let (a, at): (i64, f64) = c.query_row(
                "SELECT COUNT(*), COALESCE(SUM(at), 0) FROM pk_about",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let (n, it, mx): (i64, f64, f64) = c.query_row(
                "SELECT COUNT(*), COALESCE(SUM(at), 0), COALESCE(MAX(at), 0) FROM pk_items",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            Ok(Some(format!("{a}:{at}:{n}:{it}:{mx}")))
        })
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        k.book.read(|c| {
            let mut by: std::collections::BTreeMap<String, String> = Default::default();
            for r in dicts(c, "SELECT matter, at FROM pk_about", [])? {
                by.insert(py::text(&r["matter"]), words(&r["at"]));
            }
            for r in dicts(
                c,
                "SELECT matter, COUNT(*) n, COALESCE(SUM(at), 0) t, COALESCE(MAX(at), 0) m FROM pk_items GROUP BY matter",
                [],
            )? {
                let e = by.entry(py::text(&r["matter"])).or_default();
                *e += &format!(
                    ":{}:{}:{}",
                    words(&r["n"]),
                    words(&r["t"]),
                    words(&r["m"])
                );
            }
            Ok(by
                .into_iter()
                .map(|(mid, st)| (format!("pack:{mid}"), st))
                .collect())
        })
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let mid = unit.strip_prefix("pack:").unwrap_or(unit).to_string();
        let (about, items) = k.book.read(|c| {
            Ok((
                one(c, "SELECT body, at FROM pk_about WHERE matter = ?", [&mid])?,
                dicts(
                    c,
                    "SELECT list, id, body, at FROM pk_items WHERE matter = ? ORDER BY list, pos",
                    [&mid],
                )?,
            ))
        })?;
        let mut out = Vec::new();
        if let Some(a) = about
            && let Ok(b @ Value::Object(_)) = serde_json::from_str::<Value>(&py::text(&a["body"]))
        {
            let (title, intro) = (text(&b, "title"), text(&b, "intro"));
            let mut lines = vec![title.clone()];
            if !intro.is_empty() {
                lines.push(intro.clone());
            }
            for (k_, label) in [("aka", "Also called"), ("stack", "Stands on")] {
                let all: Vec<String> = list(&b, k_).iter().map(words).collect();
                if !all.is_empty() {
                    lines.push(format!("{label}: {}", all.join(", ")));
                }
            }
            let langs: Vec<String> = list(&b, "langs")
                .iter()
                .map(|l| {
                    let f = text(l, "for");
                    if f.is_empty() {
                        text(l, "name")
                    } else {
                        format!("{} ({f})", text(l, "name"))
                    }
                })
                .collect();
            if !langs.is_empty() {
                lines.push(format!("Languages: {}", langs.join(", ")));
            }
            for (k_, label) in [("runs", "Runs"), ("rev", "As of commit")] {
                let v = text(&b, k_);
                if !v.is_empty() {
                    lines.push(format!("{label}: {v}"));
                }
            }
            let line = if intro.is_empty() {
                title.clone()
            } else {
                format!("{title}: {intro}")
            };
            out.push(Item::new(
                Kind::Project,
                &format!("pack:{mid}:about"),
                &mid,
                py::num0(&a["at"]),
                "the package",
                &line,
                &lines.join("\n"),
            ));
        }
        for r in items {
            let list_ = py::text(&r["list"]);
            let Some((_, kind)) = PACK_LISTS.iter().find(|(l, _)| *l == list_) else {
                continue;
            };
            // (an item whose body cannot be read is passed over: the rest of the package is read)
            let Ok(b @ Value::Object(_)) = serde_json::from_str::<Value>(&py::text(&r["body"]))
            else {
                continue;
            };
            let (line, body) = pack_item(&list_, &b);
            out.push(Item::new(
                *kind,
                &format!("pack:{mid}:{list_}/{}", py::text(&r["id"])),
                &mid,
                py::num0(&r["at"]),
                "the package",
                &line,
                &body,
            ));
        }
        Ok(out)
    }
}

// ---------- a matter's pages and files ----------

/// A matter's pages (`pages`, with the line the files part keeps on one in `mf_marks`) and files (`mf_files`): by
/// name, line, and address or path (`file`).
#[derive(Default)]
pub struct MatterFiles {
    by: Option<HashMap<String, Given>>,
}

/// What one matter was given: its files' rows and its pages' rows, as the record has them.
#[derive(Default, Clone)]
pub struct Given {
    files: Vec<Value>,
    pages: Vec<Value>,
}

impl Given {
    /// A stamp of all of it: any change to a row, a row more or less, moves it.
    fn stamp(&self) -> String {
        sha1_hex(&Value::Array(vec![json_of(&self.files), json_of(&self.pages)]).to_string())
    }
}

impl MatterFiles {
    fn read(&mut self, k: &Know) -> anyhow::Result<&HashMap<String, Given>> {
        if self.by.is_none() {
            let got = k.book.read(|c| {
                let mut by: HashMap<String, Given> = HashMap::new();
                if has_tables(c, &["mf_files"])? {
                    for r in dicts(
                        c,
                        "SELECT id, matter, name, note, file, type, place, path, at, by FROM mf_files ORDER BY id",
                        [],
                    )? {
                        by.entry(py::text(&r["matter"]))
                            .or_default()
                            .files
                            .push(Value::Object(r));
                    }
                }
                if has_tables(c, &["pages"])? {
                    let marks = has_tables(c, &["mf_marks"])?;
                    let sql = if marks {
                        "SELECT p.matter, p.name, p.url, p.at, p.by, COALESCE(m.note, '') note FROM pages p \
                         LEFT JOIN mf_marks m ON m.matter = p.matter AND m.name = p.name ORDER BY p.matter, p.name"
                    } else {
                        "SELECT matter, name, url, at, by, '' note FROM pages ORDER BY matter, name"
                    };
                    for r in dicts(c, sql, [])? {
                        by.entry(py::text(&r["matter"]))
                            .or_default()
                            .pages
                            .push(Value::Object(r));
                    }
                }
                Ok(by)
            })?;
            self.by = Some(got);
        }
        Ok(self.by.as_ref().expect("read just now"))
    }
}

/// Who gave a matter's page: the person (nobody named: a session's page always carries the name it gave, and one
/// that gives none is `a session`), or a session, whatever its name is (`you` too).
fn page_by(by: &str) -> String {
    if by.is_empty() {
        PERSON.into()
    } else {
        by_session(by)
    }
}

/// Who gave a matter's file: the person (`you`, the person's own mark there, which the files' door refuses a session
/// that gives it as its name; or nobody named), or a session.
fn file_by(by: &str) -> String {
    if by.is_empty() || by == "you" {
        PERSON.into()
    } else {
        by_session(by)
    }
}

impl Source for MatterFiles {
    fn name(&self) -> &'static str {
        "files"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        let any = k
            .book
            .read(|c| Ok(has_tables(c, &["mf_files"])? || has_tables(c, &["pages"])?))?;
        if !any {
            return Ok(None);
        }
        let by = self.read(k)?;
        let mut keys: Vec<&String> = by.keys().collect();
        keys.sort();
        let all: Vec<String> = keys.iter().map(|m| by[*m].stamp()).collect();
        Ok(Some(sha1_hex(&all.join("\n"))))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        Ok(self
            .read(k)?
            .iter()
            .map(|(mid, g)| (format!("files:{mid}"), g.stamp()))
            .collect())
    }

    fn rows(&mut self, k: &Know, unit: &str) -> anyhow::Result<Vec<Item>> {
        let mid = unit.strip_prefix("files:").unwrap_or(unit).to_string();
        let Some(Given { files, pages }) = self.read(k)?.get(&mid).cloned() else {
            return Ok(vec![]);
        };
        let mut out = Vec::new();
        for f in &files {
            let (name, note) = (text(f, "name"), text(f, "note"));
            let mut body = name.clone();
            if !note.is_empty() {
                body += &format!("\nNote: {note}");
            }
            body += &format!("\nFile: {}", text(f, "file"));
            if text(f, "place") == "folder" {
                body += &format!("\nIn the matter's folder: {}", text(f, "path"));
            } else {
                body += "\nA copy kept by Sturnus";
            }
            let line = if note.is_empty() {
                name.clone()
            } else {
                format!("{name}: {note}")
            };
            out.push(Item::new(
                Kind::File,
                &format!("file:{mid}:{}", text(f, "id")),
                &mid,
                py::num0(py::get(f, "at")),
                &file_by(&text(f, "by")),
                &line,
                &body,
            ));
        }
        for p in &pages {
            let (name, url, note) = (text(p, "name"), text(p, "url"), text(p, "note"));
            let shown = if name.is_empty() {
                "page".to_string()
            } else {
                name.clone()
            };
            let mut body = format!("{shown}\nAddress: {url}");
            if !note.is_empty() {
                body += &format!("\nNote: {note}");
            }
            out.push(Item::new(
                Kind::File,
                &format!("page:{mid}:{name}"),
                &mid,
                py::num0(py::get(p, "at")),
                &page_by(&text(p, "by")),
                &format!("{shown}: {url}"),
                &body,
            ));
        }
        Ok(out)
    }
}

fn json_of(rows: &[Value]) -> Value {
    Value::Array(rows.to_vec())
}

// ---------- skills ----------

/// The skills the agents can use (`SKILL.md` under Claude Code's and Codex's `skills/`, and a repository's own
/// `.claude/skills`), by name and description (`howto`), read as the page's 「记住的」 lists them.
#[derive(Default)]
pub struct Skills {
    found: Option<Vec<Found>>,
}

/// A file a pass found: a skill of an agent's, or a workflow.
#[derive(Clone)]
struct Found {
    /// A skill's agent, or a workflow's layer (`project`, `own`, `shipped`).
    of: &'static str,
    /// The repository it is of ('' for the machine's, the person's own and the program's).
    repo: String,
    /// A workflow's name ('' for a skill).
    name: String,
    path: String,
    at: f64,
    size: u64,
}

impl Found {
    fn new(of: &'static str, repo: &str, name: &str, path: &str) -> Found {
        Found {
            of,
            repo: repo.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            at: file_time(path),
            size: std::fs::metadata(path).map_or(0, |m| m.len()),
        }
    }

    /// The stamp of all FOUND: any file more or less, moved, or written again, moves it.
    fn stamp(found: &[Found]) -> String {
        let all: Vec<String> = found
            .iter()
            .map(|f| {
                format!(
                    "{}|{}|{}|{}|{}|{}",
                    f.of, f.repo, f.name, f.path, f.at, f.size
                )
            })
            .collect();
        sha1_hex(&all.join("\n"))
    }
}

impl Skills {
    fn found(&mut self, k: &Know) -> &[Found] {
        self.found.get_or_insert_with(|| {
            let mut bases = vec![
                ("claude", py::pjoin(&k.claude, "skills"), String::new()),
                ("codex", py::pjoin(&k.codex, "skills"), String::new()),
            ];
            bases.extend(
                repos(k)
                    .into_iter()
                    .map(|r| ("claude", py::pjoin(&py::pjoin(&r, ".claude"), "skills"), r)),
            );
            let mut out = Vec::new();
            for (agent, base, scope) in bases {
                let Ok(rd) = std::fs::read_dir(&base) else {
                    continue;
                };
                let mut names: Vec<String> = rd
                    .flatten()
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| !n.starts_with('.') && py::isdir(&py::pjoin(&base, n)))
                    .collect();
                names.sort();
                for n in names {
                    let f = py::pjoin(&py::pjoin(&base, &n), "SKILL.md");
                    // (a repository's only when its file is a plain file inside it: a link could show any file)
                    if !py::lexists(&f)
                        || (!scope.is_empty()
                            && (!sturnus_matters::plain_file(&f)
                                || !py::realpath(&f)
                                    .starts_with(&format!("{}/", py::realpath(&scope)))))
                    {
                        continue;
                    }
                    out.push(Found::new(agent, &scope, "", &f));
                }
            }
            out
        })
    }
}

impl Source for Skills {
    fn name(&self) -> &'static str {
        "skills"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        Ok(Some(Found::stamp(self.found(k))))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        let stamp = self.stamp(k)?.unwrap_or_default();
        Ok(vec![("skills:all".into(), stamp)])
    }

    fn rows(&mut self, k: &Know, _unit: &str) -> anyhow::Result<Vec<Item>> {
        let rows = k.record().rows().unwrap_or_default();
        let mut out = Vec::new();
        for Found {
            of: agent,
            repo: scope,
            path: f,
            at,
            ..
        } in self.found(k).to_vec()
        {
            let (fm, body) = Remembered::front(&f, 4000);
            let get = |key: &str| py::text(fm.get(key).unwrap_or(&Value::Null));
            let name = if get("name").is_empty() {
                py::basename(&py::dirname(&f))
            } else {
                get("name")
            };
            let about = if get("description").is_empty() {
                body
            } else {
                get("description")
            };
            let of = if scope.is_empty() {
                "this machine".to_string()
            } else {
                py::basename(&scope)
            };
            let line = format!("{name}: {about}");
            let text = format!("{name}\n{about}\nA skill of {agent}'s, for {of}: {f}");
            out.push(Item::new(
                Kind::Howto,
                &format!("skill:{f}"),
                &if scope.is_empty() {
                    String::new()
                } else {
                    repo_matter(&rows, &scope)
                },
                at,
                "a skill file",
                &line,
                &text,
            ));
        }
        Ok(out)
    }
}

// ---------- workflows ----------

/// The workflows a team can follow (`amail workflow`): the person's own, what the program ships, and each
/// repository's own, by name and what they are for (`howto`).
#[derive(Default)]
pub struct Workflows {
    found: Option<Vec<Found>>,
}

impl Workflows {
    fn found(&mut self, k: &Know) -> &[Found] {
        self.found.get_or_insert_with(|| {
            let mut out = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            let mut places: Vec<(&'static str, String, String)> = k
                .flows
                .layers("")
                .into_iter()
                .filter(|(from, base)| *from != "project" && !base.is_empty())
                .map(|(from, base)| (from, String::new(), base))
                .collect();
            for r in repos(k) {
                if let Some((from, base)) = k.flows.layers(&r).into_iter().next()
                    && !base.is_empty()
                {
                    places.push((from, r, base));
                }
            }
            for (from, repo, base) in places {
                let d = py::pjoin(&base, "workflows");
                let Ok(rd) = std::fs::read_dir(&d) else {
                    continue;
                };
                let mut names: Vec<String> = rd
                    .flatten()
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
                    .collect();
                names.sort();
                for name in names {
                    // (of the person's own and the program's, a name once: the person's, as a team takes it)
                    if from != "project" && !seen.insert(name.clone()) {
                        continue;
                    }
                    let f = py::pjoin(&d, &format!("{name}.json"));
                    out.push(Found::new(from, &repo, &name, &f));
                }
            }
            out
        })
    }
}

impl Source for Workflows {
    fn name(&self) -> &'static str {
        "flows"
    }

    fn stamp(&mut self, k: &Know) -> anyhow::Result<Option<String>> {
        Ok(Some(Found::stamp(self.found(k))))
    }

    fn units(&mut self, k: &Know) -> anyhow::Result<Vec<(String, String)>> {
        let stamp = self.stamp(k)?.unwrap_or_default();
        Ok(vec![("flows:all".into(), stamp)])
    }

    fn rows(&mut self, k: &Know, _unit: &str) -> anyhow::Result<Vec<Item>> {
        let rows = k.record().rows().unwrap_or_default();
        let mut out = Vec::new();
        for Found {
            of: from,
            repo,
            name,
            path: f,
            at,
            ..
        } in self.found(k).to_vec()
        {
            // (a file that cannot be read as a workflow is passed over)
            let Some(w) = k.flows.workflow_in(&repo, from, &name) else {
                continue;
            };
            let card = sturnus_teams::flows::card(&name, from, &w);
            let pick = |en: &str, zh: &str| {
                let e = text(&card, en);
                if e.is_empty() { text(&card, zh) } else { e }
            };
            let (title, about) = (pick("name_en", "name"), pick("about_en", "about"));
            let title = if title.is_empty() {
                name.clone()
            } else {
                title
            };
            let mut lines = vec![format!("{title} ({name})")];
            for (k_, label) in [("name", "名"), ("about", "关于")] {
                let v = text(&card, k_);
                if !v.is_empty() && v != title && v != about {
                    lines.push(format!("{label}: {v}"));
                }
            }
            if !about.is_empty() {
                lines.push(about.clone());
            }
            let inputs: Vec<String> = list(&card, "inputs")
                .iter()
                .map(|i| {
                    if i.is_object() {
                        let l = text(i, "label");
                        if l.is_empty() { text(i, "key") } else { l }
                    } else {
                        words(i)
                    }
                })
                .filter(|x| !x.is_empty())
                .collect();
            if !inputs.is_empty() {
                lines.push(format!("Asks for: {}", inputs.join(", ")));
            }
            let rules: Vec<String> = list(&card, "rules").iter().map(words).collect();
            if !rules.is_empty() {
                lines.push("Rules:".into());
                for r in rules {
                    lines.push(format!("- {r}"));
                }
            }
            let of = match from {
                "project" => format!("the project's own ({})", py::basename(&repo)),
                "own" => "the person's own".to_string(),
                _ => "shipped with Sturnus".to_string(),
            };
            lines.push(format!("A workflow, {of}: {f}"));
            out.push(Item::new(
                Kind::Howto,
                &format!("flow:{from}:{repo}:{name}"),
                &if repo.is_empty() {
                    String::new()
                } else {
                    repo_matter(&rows, &repo)
                },
                at,
                "a workflow file",
                &if about.is_empty() {
                    title.clone()
                } else {
                    format!("{title}: {about}")
                },
                &lines.join("\n"),
            ));
        }
        Ok(out)
    }
}
