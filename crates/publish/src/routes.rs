//! What publish answers and does: the page's answer (`GET /api/publish`), the person's actions (`POST /api/publish`),
//! the plugin itself, and what it needs of the deck (`Real`, the deck's own `Around`).
//!
//! Every action needs the person's sign-in, as every action of the deck does; none can be reached by a session (a
//! session has `amail publish`, `asked`). A secret's value comes in by `secret_set` and goes nowhere: no answer, log
//! line or event repeats it.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::platforms::{self, Platform};
use super::store::{self, Piece, Post, Stat, Version};
use super::{
    ACCOUNT_MOST, ANSWER_MOST, Around, CURVE_DAYS, FILES_MOST, FileOf, LINK_MOST, Matter,
    NOTE_MOST, PIECES_MOST, Publish, SAY_MOST, SUMMARY_MOST, TAG_MOST, TAGS_MOST, TEXT_MOST,
    TITLE_MOST, WHERE_MOST, a_link, count, day_of, is_piece_id, is_version_id, kept, one_line,
};
use sturnus_deck::api::{self, Done, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};

/// Where the route stands among the routes (after the apps').
const ORDER: u32 = 215;
/// The most the platforms take of the page's answer (bytes of JSON).
pub const PLATFORMS_MOST: usize = ANSWER_MOST / 4;
/// Names of the own folder's files left out, said at most (the rest counted).
pub const SKIPPED_MOST: usize = 50;
/// Matters the page is given to choose from at most (the rest counted).
pub const MATTERS_SHOWN: usize = 500;

/// Why something is refused, in both languages.
#[derive(Clone, Debug, PartialEq)]
pub struct No {
    pub zh: String,
    pub en: String,
}

impl No {
    pub fn said(&self) -> String {
        tx(&self.zh, &self.en).to_string()
    }
}

pub fn no(zh: impl Into<String>, en: impl Into<String>) -> No {
    No {
        zh: zh.into(),
        en: en.into(),
    }
}

fn of_record(e: anyhow::Error) -> No {
    no(
        format!("记录读写不了：{e}"),
        format!("The record could not be read or written: {e}"),
    )
}

/// The actions of `POST /api/publish` that only a signed-in browser may ask for (`Publish::act_from`).
pub const SIGNED_ONLY: [&str; 2] = ["secret_set", "secret_drop"];

fn refused(n: No) -> anyhow::Result<Done> {
    Ok((false, Reply::Msg(n.said())))
}

fn data(v: Value) -> anyhow::Result<Done> {
    Ok((
        true,
        Reply::Data(v.as_object().cloned().unwrap_or_default()),
    ))
}

fn done(zh: &str, en: &str) -> anyhow::Result<Done> {
    Ok((true, Reply::Msg(tx(zh, en).to_string())))
}

/// A text of the form F as it is kept, refused when it is longer than MOST (none: '').
fn long_text(f: &Obj, k: &str, most: usize, zh: &str, en: &str) -> Result<Option<String>, No> {
    match f.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let n = count(s.trim());
            if n > most {
                return Err(no(
                    format!("{zh}有 {n} 字，最多 {most}"),
                    format!("The {en} is {n} characters, {most} at most"),
                ));
            }
            Ok(Some(kept(s, most)))
        }
        Some(_) => Err(no(format!("{zh}要是文字"), format!("The {en} is a text"))),
    }
}

/// One line of the form F, refused when it is longer than MOST.
fn line_text(f: &Obj, k: &str, most: usize, zh: &str, en: &str) -> Result<Option<String>, No> {
    match f.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => one_line(s, most).map(Some).ok_or_else(|| {
            no(
                format!("{zh}是一行字，最多 {most} 个字符"),
                format!("The {en} is one line of at most {most} characters"),
            )
        }),
        Some(_) => Err(no(format!("{zh}要是文字"), format!("The {en} is a text"))),
    }
}

/// A list of texts of the form F (a list, or one text parted by commas).
pub(crate) fn list_of(f: &Obj, k: &str) -> Option<Vec<String>> {
    match f.get(k) {
        Some(Value::Array(a)) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
        ),
        Some(Value::String(s)) => Some(
            s.split([',', '，'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        ),
        _ => None,
    }
}

/// The tag T with no mark before it, however many stand there and whatever white space is among them: read again, it is the
/// same.
fn bare(t: &str) -> &str {
    t.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '#' | '＃'))
        .trim_end()
}

/// Tags as they are kept: each one line without `#` and without a comma (one written with a comma, by a session or
/// the model, is parted there as it is taken in), `TAG_MOST` characters at most, `TAGS_MOST` at most.
pub fn tags_kept(list: &[String]) -> Result<Vec<String>, No> {
    let list: Vec<String> = list
        .iter()
        .flat_map(|t| t.split([',', '，']))
        .map(bare)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if list.len() > TAGS_MOST {
        return Err(no(
            format!("标签最多 {TAGS_MOST} 个"),
            format!("{TAGS_MOST} tags at most"),
        ));
    }
    list.iter()
        .map(|t| {
            let t = one_line(t, TAG_MOST).map(|t| bare(&t).to_string());
            t.ok_or_else(|| {
                no(
                    format!("一个标签最多 {TAG_MOST} 个字符"),
                    format!("A tag is {TAG_MOST} characters at most"),
                )
            })
        })
        .filter(|t| !matches!(t, Ok(s) if s.is_empty()))
        .collect()
}

/// The files of a matter named in LIST: each of its 「页面和文件」, at most `FILES_MOST`.
fn files_kept(list: &[String], all: &[FileOf]) -> Result<Vec<String>, No> {
    if list.len() > FILES_MOST {
        return Err(no(
            format!("最多 {FILES_MOST} 个文件"),
            format!("{FILES_MOST} files at most"),
        ));
    }
    let mut out: Vec<String> = vec![];
    for id in list {
        if !all.iter().any(|f| &f.id == id) {
            return Err(no(
                "有一个文件不在这件事的「页面和文件」里",
                "A file is not among the matter's pages and files",
            ));
        }
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    Ok(out)
}

/// The fields of the form F laid over the version V (what F does not name stays); FILES: the matter's 「页面和文件」,
/// read before (only when F names files).
pub(crate) fn version_fields(v: &mut Version, f: &Obj, files: &[FileOf]) -> Result<(), No> {
    if let Some(t) = line_text(f, "title", TITLE_MOST, "标题", "title")? {
        v.title = t;
    }
    if let Some(t) = long_text(f, "text", TEXT_MOST, "正文", "text")? {
        v.text = t;
    }
    if let Some(t) = long_text(f, "summary", SUMMARY_MOST, "摘要", "summary")? {
        v.summary = t;
    }
    if let Some(t) = line_text(f, "where", WHERE_MOST, "发到哪里", "place it goes to")? {
        v.place = t.strip_prefix("r/").unwrap_or(&t).to_string();
    }
    if let Some(list) = list_of(f, "tags") {
        v.tags = tags_kept(&list)?;
    }
    if let Some(list) = list_of(f, "files") {
        v.files = files_kept(&list, files)?;
    }
    Ok(())
}

/// The fields of the form F laid over the piece P (what F does not name stays); FILES: the matter's 「页面和文件」,
/// read before (only when F names files).
fn piece_fields(p: &mut Piece, f: &Obj, files: &[FileOf]) -> Result<(), No> {
    if let Some(t) = line_text(f, "title", TITLE_MOST, "标题", "title")? {
        p.title = t;
    }
    if let Some(s) = long_text(f, "say", SAY_MOST, "要说的", "text of what to say")? {
        p.say = s;
    }
    if let Some(l) = f.get("link").and_then(Value::as_str) {
        p.link = match l.trim() {
            "" => String::new(),
            l => a_link(l).ok_or_else(|| {
                no(
                    format!("链接要是完整的 http 或 https 地址，最多 {LINK_MOST} 个字符"),
                    format!(
                        "A link is a whole http or https address of at most {LINK_MOST} characters"
                    ),
                )
            })?,
        };
    }
    if let Some(list) = list_of(f, "files") {
        p.files = files_kept(&list, files)?;
    }
    Ok(())
}

/// The files IDS as the page is given them, by what the matter's 「页面和文件」 (FILES) say of them now.
fn files_view(ids: &[String], files: &[FileOf]) -> Vec<Value> {
    ids.iter()
        .map(|id| match files.iter().find(|f| &f.id == id) {
            Some(f) => {
                json!({"id": f.id, "name": f.name, "kind": f.kind, "v": f.version, "there": true})
            }
            None => json!({"id": id, "name": "", "kind": "", "v": "", "there": false}),
        })
        .collect()
}

/// Why an act on a version the page drew is not done: it changed since.
pub fn changed() -> No {
    no(
        "你看过之后它又改了：已经重新显示，请再看一遍",
        "It changed since you looked: it is shown anew",
    )
}

/// Whether the version V is as the page drew it: SHOWN, when it last changed as the page had it, is when it last
/// changed now. (A page that does not say is refused: what it showed is not known.)
pub fn as_shown(v: &Version, shown: Option<f64>) -> Result<(), No> {
    if shown == Some(v.at) {
        Ok(())
    } else {
        Err(changed())
    }
}

/// Whether the pictures and video a version goes out with, IDS, are those the page drew (SEEN: `files`, the version of
/// each by its id, '' of one that was not there): a file given again keeps its id, and is another picture all the same.
/// FILES: the matter's, as they are now. One the page does not name was not seen.
pub fn files_seen(seen: &Value, ids: &[String], files: &[FileOf]) -> Result<(), No> {
    let now = |id: &String| {
        files
            .iter()
            .find(|f| &f.id == id)
            .map_or("", |f| f.version.as_str())
    };
    if ids
        .iter()
        .all(|id| seen["files"][id.as_str()].as_str() == Some(now(id)))
    {
        Ok(())
    } else {
        Err(changed())
    }
}

/// Whether a version of a piece whose link is LINK, for the platform P, is handed over as the page said beside its
/// button (SEEN): the link where the platform takes one (`link`), the platform's file (`platform`: its `rev`, so its
/// compose page and its steps), the account the person posts as there (`account`), and the session that is started
/// (`agent`, `model`, `effort`, `mode`). A page that does not say one of these is refused, as in `as_shown`. (Its files:
/// `files_seen`.)
pub fn as_seen(
    seen: &Value,
    link: &str,
    p: &Platform,
    account: &str,
    how: &Map<String, Value>,
) -> Result<(), No> {
    let word = |k: &str| seen[k].as_str();
    let same = word("link") == Some(if p.takes.link.is_some() { link } else { "" })
        && word("platform") == platforms::view(p)["rev"].as_str()
        && word("account").and_then(|a| one_line(a, ACCOUNT_MOST)) == Some(account.to_string())
        && word("agent").is_some()
        && super::fill::settings_of(&json!({"fill": seen})) == *how;
    if same { Ok(()) } else { Err(changed()) }
}

/// The version V as the record has it now, for the page that asked for the change: it goes on from this, whether or
/// not its next reading comes.
pub fn version_kept(v: &Version) -> Value {
    json!({
        "id": v.id, "title": v.title, "text": v.text, "summary": v.summary, "where": v.place, "tags": v.tags,
        "files": v.files, "state": v.state, "by": v.by, "at": v.at, "note": tx(&v.note, &v.note_en),
        "filler": v.filler,
    })
}

/// A version being handed to a session (`Live::handing`), let go of whatever comes of it.
struct Handing<'a>(&'a Publish, &'a str);

impl Drop for Handing<'_> {
    fn drop(&mut self) {
        self.0.with(|l| l.handing.remove(self.1));
    }
}

/// The numbers ROWS (of one thing, by day and name): the newest of each name (with its change since the reading of
/// an earlier day, and who gave it), and each name's days as a curve.
pub fn numbers_from(rows: &[&Stat]) -> (Value, Value) {
    let mut names: Vec<&str> = vec![];
    for s in rows {
        if !names.contains(&s.name.as_str()) {
            names.push(&s.name);
        }
    }
    let mut newest = vec![];
    let mut curve = Map::new();
    for n in names {
        let of: Vec<&&Stat> = rows.iter().filter(|s| s.name == n).collect();
        let last = of[of.len() - 1];
        let before = of.iter().rev().find(|s| s.day < last.day);
        newest.push(json!({"name": n, "value": last.value, "day": last.day, "by": last.by,
                           "change": before.map(|b| json!(last.value - b.value)).unwrap_or(Value::Null)}));
        curve.insert(
            n.to_string(),
            json!(
                of.iter()
                    .map(|s| json!([s.day, s.value]))
                    .collect::<Vec<_>>()
            ),
        );
    }
    (Value::Array(newest), Value::Object(curve))
}

/// Whether what a session proposed of the version V is the address the page drew (SHOWN).
pub fn proposal_as_shown(v: &Version, shown: &str) -> Result<(), No> {
    if v.proposed.is_empty() || v.proposed != shown {
        Err(changed())
    } else {
        Ok(())
    }
}

/// A version's state in the person's words.
pub fn state_words(st: &str) -> (&'static str, &'static str) {
    match st {
        "draft" => ("草稿", "draft"),
        "ready" => ("定稿", "final"),
        "filling" => ("会话在填", "being filled"),
        "posted" => ("已发", "posted"),
        _ => ("放弃了", "dropped"),
    }
}

impl Publish {
    pub(crate) fn piece(&self, id: &str) -> Result<Piece, No> {
        if !is_piece_id(id) {
            return Err(no("没有这篇稿", "No such piece"));
        }
        self.book
            .read(|c| store::piece_get(c, id))
            .map_err(of_record)?
            .ok_or_else(|| no("没有这篇稿", "No such piece"))
    }

    pub(crate) fn version(&self, id: &str) -> Result<(Version, Piece), No> {
        if !is_version_id(id) {
            return Err(no("没有这个版本", "No such version"));
        }
        let v = self
            .book
            .read(|c| store::version_get(c, id))
            .map_err(of_record)?
            .filter(|v| v.state != "dropped")
            .ok_or_else(|| no("没有这个版本", "No such version"))?;
        let p = self.piece(&v.piece)?;
        Ok((v, p))
    }

    /// The platform ID as it is used now, when it can be.
    pub fn platform(&self, id: &str) -> Result<Platform, No> {
        let p =
            platforms::one(&self.own, id).ok_or_else(|| no("没有这个平台", "No such platform"))?;
        if !p.usable() {
            return Err(no(
                format!(
                    "平台「{}」的文件有错，修好之前用不了：{}",
                    p.id,
                    p.faults.join("；")
                ),
                format!(
                    "The file of the platform “{}” has faults and cannot be used until mended: {}",
                    p.id,
                    p.faults.join("; ")
                ),
            ));
        }
        Ok(p)
    }

    // ---------- pieces ----------

    /// A piece made from the form F by BY ('' the person; a session's name), on the matter F names.
    pub fn piece_add(&self, f: &Obj, by: &str) -> Result<Piece, No> {
        let p = self.piece_of(f, by)?;
        self.book
            .tx(|c| Self::piece_put(c, &p))
            .map_err(of_record)??;
        Ok(p)
    }

    /// The new piece P put into the record, where there is room for one more: within the transaction of C.
    pub(crate) fn piece_put(c: &rusqlite::Connection, p: &Piece) -> anyhow::Result<Result<(), No>> {
        if store::pieces_count(c)? >= PIECES_MOST {
            return Ok(Err(no(
                format!("稿最多 {PIECES_MOST} 篇：先删掉一些放弃的"),
                format!("{PIECES_MOST} pieces at most: remove some dropped ones first"),
            )));
        }
        store::piece_insert(c, p)?;
        Ok(Ok(()))
    }

    /// The piece the form F says, by BY, not kept yet.
    pub(crate) fn piece_of(&self, f: &Obj, by: &str) -> Result<Piece, No> {
        let mid = f.get("matter").and_then(Value::as_str).unwrap_or("");
        let m = self
            .around
            .matter(mid)
            .ok_or_else(|| no("选一件事（项目）", "Choose a matter (a project)"))?;
        let now = self.now();
        let mut p = Piece {
            id: super::new_piece_id(),
            matter: m.id,
            by: by.to_string(),
            made: now,
            at: now,
            state: "open".into(),
            ..Piece::default()
        };
        let files = self.files_named(f, &p.matter);
        piece_fields(&mut p, f, &files)?;
        if p.title.is_empty() {
            return Err(no("要有一个标题", "A title is needed"));
        }
        Ok(p)
    }

    /// The files of the matter MID, read before a transaction, when the form F names files (none otherwise).
    fn files_named(&self, f: &Obj, mid: &str) -> Vec<FileOf> {
        if f.contains_key("files") {
            self.around.files(mid)
        } else {
            vec![]
        }
    }

    /// The piece ID changed in one transaction: read there, CHANGE made to it (or why not), and written back by its
    /// own id in the columns the person's acts change (`store::piece_update`): never a row read before, so that what
    /// another hand did meanwhile (the person on another page, the loop that reads stars) stands.
    fn piece_tx(
        &self,
        id: &str,
        change: impl FnOnce(&mut Piece) -> Result<(), No>,
    ) -> Result<Piece, No> {
        if !is_piece_id(id) {
            return Err(no("没有这篇稿", "No such piece"));
        }
        self.book
            .tx(|c| {
                let Some(mut p) = store::piece_get(c, id)? else {
                    return Ok(Err(no("没有这篇稿", "No such piece")));
                };
                if let Err(n) = change(&mut p) {
                    return Ok(Err(n));
                }
                store::piece_update(c, &p)?;
                Ok(Ok(p))
            })
            .map_err(of_record)?
    }

    /// The person's change of a piece: the fields F names (the page names those changed alone; the rest is kept as it
    /// was). `at` among F: when the piece the person had before them had last changed; refused when it has changed
    /// since (from another window of theirs), as in `version_set`.
    pub fn piece_set(&self, id: &str, f: &Obj) -> Result<Piece, No> {
        let matter = self.piece(id)?.matter;
        let files = self.files_named(f, &matter);
        let now = self.now();
        self.piece_tx(id, |p| {
            if f.get("at").is_some_and(|at| at.as_f64() != Some(p.at)) {
                return Err(no(
                    "你改的时候这篇稿也被改过：看一下现在的内容，再保存一次",
                    "The piece was changed while you were changing it: look at what it says now, then save again",
                ));
            }
            piece_fields(p, f, &files)?;
            if p.title.is_empty() {
                return Err(no("要有一个标题", "A title is needed"));
            }
            p.at = super::stamp(p.at, now);
            Ok(())
        })
    }

    /// A piece marked `done`, `dropped`, or `open` again.
    pub fn piece_state(&self, id: &str, state: &str) -> Result<Piece, No> {
        let now = self.now();
        self.piece_tx(id, |p| {
            p.state = state.into();
            p.at = super::stamp(p.at, now);
            Ok(())
        })
    }

    // ---------- versions ----------

    /// The version ID changed in one transaction: read there (not dropped), CHANGE made to it (or why not), and
    /// written back by its own id, the row as it was read in that transaction: never a row read earlier.
    pub(crate) fn version_tx(
        &self,
        id: &str,
        change: impl FnOnce(&rusqlite::Connection, &mut Version) -> anyhow::Result<Result<(), No>>,
    ) -> Result<Version, No> {
        if !is_version_id(id) {
            return Err(no("没有这个版本", "No such version"));
        }
        self.book
            .tx(|c| {
                let Some(mut v) = store::version_get(c, id)?.filter(|v| v.state != "dropped")
                else {
                    return Ok(Err(no("没有这个版本", "No such version")));
                };
                if let Err(n) = change(c, &mut v)? {
                    return Ok(Err(n));
                }
                store::version_update(c, &v)?;
                Ok(Ok(v))
            })
            .map_err(of_record)?
    }

    /// The person's change of a version: one in `draft` or `ready` (made a draft again: it is to be said final anew).
    /// The page names the fields typed into alone; what F does not name is kept as it was. `at` among F, as the page
    /// gives it: when the version the person had before them had last changed; refused when it has changed since (a
    /// session or the model wrote it meanwhile), so that neither's words are lost unseen. Where F changes nothing the
    /// version stays as it is, whoever wrote it.
    pub fn version_set(&self, id: &str, f: &Obj) -> Result<Version, No> {
        let (_, piece) = self.version(id)?;
        let files = if f.contains_key("files") {
            self.around.files(&piece.matter)
        } else {
            vec![]
        };
        let now = self.now();
        self.version_tx(id, |_, v| {
            if !matches!(v.state.as_str(), "draft" | "ready") {
                return Ok(Err(no(
                    "会话在填或已经发了：先把它拿回来",
                    "It is being filled or was posted: take it back first",
                )));
            }
            if f.get("at").is_some_and(|at| at.as_f64() != Some(v.at)) {
                return Ok(Err(no(
                    "你改的时候它也被改过：看一下现在的内容，再保存一次",
                    "It was changed while you were changing it: look at what it says now, then save again",
                )));
            }
            let was = v.clone();
            if let Err(n) = version_fields(v, f, &files) {
                return Ok(Err(n));
            }
            if *v == was {
                return Ok(Ok(()));
            }
            v.state = "draft".into();
            v.by = String::new();
            v.at = super::stamp(v.at, now);
            v.note = String::new();
            v.note_en = String::new();
            Ok(Ok(()))
        })
    }

    /// A version for PLATFORM added to the piece by the person: empty, with the piece's files the platform takes.
    pub fn version_add(&self, piece: &str, platform: &str) -> Result<Version, No> {
        let piece = self.piece(piece)?;
        let p = self.platform(platform)?;
        let now = self.now();
        let all = self.around.files(&piece.matter);
        let mut v = Version {
            id: super::new_version_id(),
            piece: piece.id.clone(),
            platform: p.id.clone(),
            lang: p.lang.clone(),
            state: "draft".into(),
            made: now,
            at: now,
            ..Version::default()
        };
        self.book
            .tx(|c| {
                if let Some(piece) = store::piece_get(c, &piece.id)? {
                    v.files = Self::files_for(&piece, &p, &all);
                }
                if store::version_live(c, &piece.id, &p.id)?.is_some() {
                    return Ok(Err(no(
                        "这个平台已经有一个版本了",
                        "This platform has a version already",
                    )));
                }
                store::version_insert(c, &v)?;
                Ok(Ok(()))
            })
            .map_err(of_record)??;
        Ok(v)
    }

    /// The person says a version is final: the version as the page drew it (SHOWN: when it last changed, as drawn;
    /// SEEN: what was drawn with it, `link`, the piece's, where the platform takes one, `files`, `files_seen`, and
    /// `platform`, the `rev` of its file, which says how it is shown), refused when one of them has changed since or is
    /// not said, and while anything is over a limit or missing, with which.
    pub fn version_ready(&self, id: &str, shown: Option<f64>, seen: &Value) -> Result<Version, No> {
        let (v, piece) = self.version(id)?;
        let p = self.platform(&v.platform)?;
        // (a page of the program before this one, open since, says none of it: what it showed is not known)
        if seen["platform"].is_null() {
            return Err(no(
                "这个页面是升级以前打开的：刷新一下，看过再定稿",
                "This page was opened before the program was brought up to date: load it again, look, and make it final then",
            ));
        }
        let other = |k: &str, now: &str| seen[k].as_str() != Some(now);
        if other(
            "platform",
            platforms::view(&p)["rev"].as_str().unwrap_or(""),
        ) {
            return Err(changed());
        }
        let files = self.around.files(&piece.matter);
        let now = self.now();
        self.version_tx(id, |c, v| {
            if let Err(n) = as_shown(v, shown) {
                return Ok(Err(n));
            }
            if v.state != "draft" {
                return Ok(Err(no("只有草稿能定稿", "Only a draft can be made final")));
            }
            // (the piece as it is now: another window may have given it another link since it was read)
            let Some(piece) = store::piece_get(c, &v.piece)? else {
                return Ok(Err(no("没有这篇稿", "No such piece")));
            };
            if p.takes.link.is_some() && other("link", &piece.link) {
                return Ok(Err(changed()));
            }
            if let Err(n) = files_seen(seen, &v.files, &files) {
                return Ok(Err(n));
            }
            let c = self.checked_in(v, &piece, &p, &files);
            if !c.fine() {
                let zh = sturnus_base::with_lang(Some(sturnus_base::Lang::Zh), || c.words());
                let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || c.words());
                return Ok(Err(no(
                    format!("还不能定稿：{zh}"),
                    format!("Not final yet: {en}"),
                )));
            }
            v.state = "ready".into();
            v.at = super::stamp(v.at, now);
            Ok(Ok(()))
        })
    }

    /// A version taken back a step: `ready` to `draft`; `filling` to `ready` (the session is left as it is: the
    /// person stops it on its own page). As the page drew it (SHOWN), refused when it has changed since: an older
    /// window does not take back what was made final in another one.
    pub fn version_back(&self, id: &str, shown: Option<f64>) -> Result<Version, No> {
        let now = self.now();
        self.version_tx(id, |_, v| {
            if let Err(n) = as_shown(v, shown) {
                return Ok(Err(n));
            }
            v.state = match v.state.as_str() {
                "ready" => "draft".into(),
                "filling" => "ready".into(),
                _ => {
                    return Ok(Err(no(
                        "它不在定稿或填写中",
                        "It is neither final nor being filled",
                    )));
                }
            };
            v.filler = String::new();
            v.at = super::stamp(v.at, now);
            Ok(Ok(()))
        })
    }

    /// A version let go of: as the page drew it (SHOWN), refused when it has changed since.
    pub fn version_drop(&self, id: &str, shown: Option<f64>) -> Result<Version, No> {
        let now = self.now();
        self.version_tx(id, |_, v| {
            if let Err(n) = as_shown(v, shown) {
                return Ok(Err(n));
            }
            if v.state == "posted" {
                return Ok(Err(no(
                    "已经发了：先说它没发出去（「撤回记录」）",
                    "It was posted: say it was not first (“Not posted”)",
                )));
            }
            v.state = "dropped".into();
            v.at = super::stamp(v.at, now);
            Ok(Ok(()))
        })
    }

    /// A ready version handed to a session that fills the compose page (`fill`): the version as the page drew it
    /// (SHOWN: when it last changed, as drawn), with what the page said beside its button that it goes with (SEEN:
    /// `as_seen`); refused when either has changed since, while it is being handed to one already, and when a file
    /// chosen for it is there no more (what was made final cannot go out as it was).
    pub fn version_fill(
        &self,
        id: &str,
        shown: Option<f64>,
        seen: &Value,
    ) -> Result<(Version, String), No> {
        if !self.with(|l| l.handing.insert(id.to_string())) {
            return Err(no(
                "已经在交给一条会话了",
                "It is being handed to a session already",
            ));
        }
        let _handing = Handing(self, id);
        // (read once it is this one's alone: what the one before made of it is seen here)
        let (v, piece) = self.version(id)?;
        as_shown(&v, shown)?;
        if v.state != "ready" {
            return Err(no(
                "先定稿，再交给会话去填",
                "Make it final first, then hand it to a session",
            ));
        }
        let p = self.platform(&v.platform)?;
        let account = self
            .book
            .read(store::accounts)
            .map_err(of_record)?
            .into_iter()
            .find(|a| a.0 == p.id)
            .map(|a| a.1)
            .unwrap_or_default();
        let how = super::fill::settings_of(&self.around.settings());
        as_seen(seen, &piece.link, &p, &account, &how)?;
        // (read once: what is looked at here is what the session is told of)
        let files = self.around.files(&piece.matter);
        files_seen(seen, &v.files, &files)?;
        if !v.files.iter().all(|id| files.iter().any(|f| &f.id == id)) {
            return Err(no(
                "这一版选的文件里有不在了的：改回草稿，取消勾选，再定稿",
                "A file chosen for this version is there no more: take it back to a draft, untick the file, and make it final again",
            ));
        }
        // (its platform's limits may be others than when it was made final)
        let c = self.checked_in(&v, &piece, &p, &files);
        if !c.fine() {
            let zh = sturnus_base::with_lang(Some(sturnus_base::Lang::Zh), || c.words());
            let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || c.words());
            return Err(no(
                format!("照这个平台现在的限制，这一版还要改：{zh}。改回草稿，改好再定稿"),
                format!(
                    "By this platform's limits as they are now, this version is still to mend: {en}. Take it back to a draft, and make it final again"
                ),
            ));
        }
        let kid = self
            .fill_start(&p, &piece, &v, &files, &account, &how)
            .map_err(|why| {
                no(
                    format!("没能交给会话：{why}"),
                    format!("It could not be handed to a session: {why}"),
                )
            })?;
        let now = self.now();
        let v = self.version_tx(id, |_, w| {
            // (the version as it was handed: changed in the meantime, the session that was started is left alone)
            if w.state != "ready" || w.at != v.at {
                return Ok(Err(no(
                    "交给会话的时候它又改了：那条会话留着，你可以在它自己的页面上停掉它",
                    "It changed as it was handed over: the session that was started is left as it is, to be stopped on its own page",
                )));
            }
            w.state = "filling".into();
            w.filler = kid.clone();
            w.at = super::stamp(w.at, now);
            Ok(Ok(()))
        })?;
        Ok((v, kid))
    }

    /// The person says a version was sent, and where it is now: the version as the page drew it (SHOWN: when it last
    /// changed, as drawn), refused when it has changed since; the link must be one the platform's posts have.
    pub fn posted(&self, id: &str, url: &str, shown: Option<f64>) -> Result<Post, No> {
        self.post_made(id, url, |v| as_shown(v, shown))
    }

    /// The person confirms what a session said of a version's post: the address as the page drew it (SHOWN), refused
    /// when the record holds another or none.
    pub fn proposal_confirm(&self, id: &str, shown: &str) -> Result<Post, No> {
        let shown = shown.trim();
        self.post_made(id, shown, |v| proposal_as_shown(v, shown))
    }

    /// A post of the version ID at URL, when SAME says the version is what the person was shown.
    fn post_made(
        &self,
        id: &str,
        url: &str,
        same: impl FnOnce(&Version) -> Result<(), No>,
    ) -> Result<Post, No> {
        let (v, _) = self.version(id)?;
        let p = self.platform(&v.platform)?;
        let url = url.trim();
        let pid = a_link(url).and_then(|u| p.post_id(&u)).ok_or_else(|| {
            no(
                format!("这不像「{}」上一篇帖子的地址", p.shown_name()),
                format!(
                    "This does not look like the address of a post on {}",
                    p.name
                ),
            )
        })?;
        let now = self.now();
        let post = Post {
            version: id.to_string(),
            url: url.to_string(),
            pid,
            at: now,
            ..Post::default()
        };
        self.version_tx(id, |c, v| {
            if let Err(n) = same(v) {
                return Ok(Err(n));
            }
            if !matches!(v.state.as_str(), "ready" | "filling") {
                return Ok(Err(no("先定稿", "Make it final first")));
            }
            v.state = "posted".into();
            v.filler = String::new();
            v.proposed = String::new();
            v.proposed_by = String::new();
            v.proposed_at = 0.0;
            v.at = super::stamp(v.at, now);
            store::post_insert(c, &post)?;
            Ok(Ok(()))
        })?;
        Ok(post)
    }

    /// The person says a version was not sent after all: the post and its numbers are taken away, the version is
    /// final again. The post as the page drew it (SHOWN), refused when it is another by now.
    pub fn unposted(&self, id: &str, shown: Option<f64>) -> Result<Version, No> {
        let now = self.now();
        self.version_tx(id, |c, v| {
            if let Err(n) = as_shown(v, shown) {
                return Ok(Err(n));
            }
            if v.state != "posted" {
                return Ok(Err(no("它还没发", "It was not posted")));
            }
            v.state = "ready".into();
            v.at = super::stamp(v.at, now);
            store::post_drop(c, &v.id)?;
            Ok(Ok(()))
        })
    }

    /// What a session said of a version's post, set aside by the person: the address as the page drew it (SHOWN),
    /// refused when the record holds another or none (one that came since is not set aside unseen).
    pub fn proposal_drop(&self, id: &str, shown: &str) -> Result<Version, No> {
        let shown = shown.trim();
        self.version_tx(id, |_, v| {
            if let Err(n) = proposal_as_shown(v, shown) {
                return Ok(Err(n));
            }
            v.proposed = String::new();
            v.proposed_by = String::new();
            v.proposed_at = 0.0;
            Ok(Ok(()))
        })
    }

    /// A number the person writes down for a post (its version's id) or a piece, for today.
    pub fn stat_hand(&self, of: &str, name: &str, value: &Value) -> Result<(), No> {
        let exists = if is_piece_id(of) {
            self.piece(of).is_ok()
        } else {
            self.book
                .read(|c| store::post_get(c, of))
                .ok()
                .flatten()
                .is_some()
        };
        if !exists {
            return Err(no("没有这篇帖子", "No such post"));
        }
        let name_ok = !name.is_empty()
            && name.len() <= 24
            && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
        if !name_ok {
            return Err(no(
                "数字的名字用小写字母和 _（如 views、likes、comments）",
                "A number's name is small letters and _ (views, likes, comments, …)",
            ));
        }
        let value = match value {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        }
        .filter(|v| v.is_finite() && *v >= 0.0 && *v < 1e15)
        .ok_or_else(|| no("要一个不小于 0 的数", "A number of 0 or more is needed"))?;
        let now = self.now();
        self.book
            .tx(|c| {
                store::stat_put(
                    c,
                    &Stat {
                        of: of.into(),
                        day: day_of(now),
                        name: name.into(),
                        value,
                        by: "hand".into(),
                        at: now,
                    },
                )
            })
            .map_err(of_record)
    }

    /// The account the person posts as on PLATFORM, and its NOTE when one is given (none: it stays as it was). Answers
    /// the account as it is kept.
    pub fn account_set(
        &self,
        platform: &str,
        account: &str,
        note: Option<&str>,
    ) -> Result<String, No> {
        platforms::one(&self.own, platform)
            .ok_or_else(|| no("没有这个平台", "No such platform"))?;
        let account = one_line(account, ACCOUNT_MOST).ok_or_else(|| {
            no(
                format!("账号是一行字，最多 {ACCOUNT_MOST} 个字符"),
                format!("An account is one line of at most {ACCOUNT_MOST} characters"),
            )
        })?;
        let note = match note {
            None => None,
            Some(n) => Some(one_line(n, NOTE_MOST).ok_or_else(|| {
                no(
                    format!("备注是一行字，最多 {NOTE_MOST} 个字符"),
                    format!("A note is one line of at most {NOTE_MOST} characters"),
                )
            })?),
        };
        let now = self.now();
        self.book
            .tx(|c| store::account_put(c, platform, &account, note.as_deref(), now))
            .map_err(of_record)?;
        Ok(account)
    }

    /// The fill settings changed: which agent, and for claude the model, effort and mode it is started with. What
    /// the form F does not name is kept as it was (an empty value takes one away), as it stands when it is written:
    /// two windows that change one each both have what they chose.
    pub fn fill_set(&self, f: &Obj) -> Result<Map<String, Value>, No> {
        let mut made = Ok(Map::new());
        self.around
            .settings_change(&mut |mine| {
                made = Self::fill_with(&super::fill::settings_of(&Value::Object(mine.clone())), f);
                if let Ok(m) = &made {
                    mine.insert("fill".into(), Value::Object(m.clone()));
                }
            })
            .map_err(of_record)?;
        made
    }

    /// The fill settings HAD with the form F laid over them, or why not (`fill_set`).
    fn fill_with(had: &Map<String, Value>, f: &Obj) -> Result<Map<String, Value>, No> {
        let agent = match f.get("agent") {
            None | Some(Value::Null) => had["agent"].as_str().unwrap_or("claude").to_string(),
            Some(a) => a.as_str().unwrap_or("").to_string(),
        };
        if !super::fill::AGENTS.contains(&agent.as_str()) {
            return Err(no(
                "填写的会话用 claude 或 codex",
                "A filling session is claude or codex",
            ));
        }
        let mut want = Map::new();
        want.insert("agent".into(), json!(agent));
        for k in ["model", "effort", "mode"] {
            let v = match f.get(k) {
                None | Some(Value::Null) => had.get(k).and_then(Value::as_str).unwrap_or(""),
                Some(v) => v.as_str().unwrap_or(""),
            }
            .trim()
            .to_string();
            want.insert(k.into(), json!(v));
        }
        let mut made = super::fill::settings_of(&json!({"fill": want}));
        for k in ["model", "effort", "mode"] {
            if want[k].as_str().unwrap_or("").is_empty() || made.contains_key(k) {
                continue;
            }
            // (these are Claude Code's: one that is not known does not stand in the way of choosing another agent, and
            // the one kept stays)
            if agent == "claude" {
                return Err(no(
                    format!("{k} 的值不对"),
                    format!("The {k} is not one the deck knows"),
                ));
            }
            if let Some(v) = had.get(k) {
                made.insert(k.into(), v.clone());
            }
        }
        Ok(made)
    }

    // ---------- what the page is given ----------

    /// A version as the page is given it, with how it stands against its platform, its post and its numbers; and those
    /// of its files that the piece has no more (`files_out`): they go out with it until they are taken off it.
    fn version_view(
        &self,
        v: &Version,
        piece: &Piece,
        p: Option<&Platform>,
        files: &[FileOf],
        today: i64,
    ) -> Value {
        let check = p.map(|p| self.checked_in(v, piece, p, files));
        let post = self.book.read(|c| store::post_get(c, &v.id)).ok().flatten();
        let out: Vec<String> = v
            .files
            .iter()
            .filter(|id| !piece.files.contains(id))
            .cloned()
            .collect();
        let drafting = self.with(|l| {
            l.drafting
                .contains_key(&(piece.id.clone(), v.platform.clone()))
        });
        json!({
            "id": v.id, "platform": v.platform, "title": v.title, "text": v.text, "summary": v.summary,
            "where": v.place, "tags": v.tags, "files": v.files, "files_out": files_view(&out, files),
            "lang": v.lang, "state": v.state, "by": v.by,
            "made": v.made, "at": v.at, "note": tx(&v.note, &v.note_en),
            "check": check.as_ref().map(platforms::Checked::to_json).unwrap_or(Value::Null),
            "can_ready": check.as_ref().is_some_and(platforms::Checked::fine),
            "proposed": if v.proposed.is_empty() || !matches!(v.state.as_str(), "ready" | "filling") { Value::Null } else {
                json!({"url": v.proposed, "by": v.proposed_by, "at": v.proposed_at}) },
            "filler": v.filler, "drafting": drafting,
            "post": post.map(|post| self.post_view(&post, today)).unwrap_or(Value::Null),
        })
    }

    /// The numbers of OF: the newest of each name (with its change since the reading of an earlier day, and who
    /// gave it), and each name's days as a curve.
    fn numbers_of(&self, of: &str, today: i64) -> (Value, Value) {
        let all = self
            .book
            .read(|c| store::stats_of(c, of, today - CURVE_DAYS))
            .unwrap_or_default();
        numbers_from(&all.iter().collect::<Vec<_>>())
    }

    fn post_view(&self, post: &Post, today: i64) -> Value {
        let (numbers, curve) = self.numbers_of(&post.version, today);
        let looking = self.with(|l| l.looking.contains(&post.version));
        json!({"url": post.url, "pid": post.pid, "at": post.at, "looked": post.looked, "fault": post.fault,
               "numbers": numbers, "curve": curve, "looking": looking})
    }

    /// `GET /api/publish`: every project's pieces, the newest first (`view_of`).
    pub fn view(&self) -> anyhow::Result<Value> {
        self.view_of("", None)
    }

    /// `GET /api/publish` (`?matter=OF`, `&before=PIECE`): the pieces of the matter OF ('' every matter's), the newest
    /// first, older than BEFORE when it is given (the next lot, as the page asks for it with 「还有 N 篇更早的」), each
    /// with its versions; the matters, the platforms (with the accounts and which secrets are set), the fill settings,
    /// and the counts of everything kept (pieces, posts, each matter's). At most `ANSWER_MOST` bytes, whatever the
    /// record and the files hold: the platforms a quarter of it at most (past it, a platform's long words are left
    /// out, then the platform, said and counted), the pieces past the rest left out and counted (always the oldest:
    /// `before` the last one shown reaches them), and a last guard over the whole, which counts what it takes away
    /// (pieces, platforms, matters, matters' counts).
    pub fn view_of(&self, of: &str, before: Option<&Piece>) -> anyhow::Result<Value> {
        let today = day_of(self.now());
        let (all, skipped) = platforms::all(&self.own);
        let accounts = self.book.read(store::accounts)?;
        let secrets = self.secrets.list();
        let mut psize = 0usize;
        let mut platforms_v: Vec<Value> = vec![];
        let mut platforms_left = 0usize;
        for p in &all {
            let mut v = platforms::view(p);
            let a = accounts.iter().find(|a| a.0 == p.id);
            v["account"] = json!({"account": a.map(|a| a.1.clone()).unwrap_or_default(),
                                  "note": a.map(|a| a.2.clone()).unwrap_or_default(),
                                  "at": a.map(|a| a.3).unwrap_or(0.0)});
            if let Some(list) = v["secrets"].as_array_mut() {
                for s in list {
                    let name = s["name"].as_str().unwrap_or("").to_string();
                    let k = secrets.iter().find(|k| k.name == name);
                    s["set"] = json!(k.is_some());
                    s["set_at"] = json!(k.map(|k| k.about.set).unwrap_or(0.0));
                    s["used_at"] = json!(k.map(|k| k.about.used).unwrap_or(0.0));
                    s["used_by"] = json!(k.map(|k| k.about.by.clone()).unwrap_or_default());
                }
            }
            v["numbers"] = json!(super::look::numbers_by(p, |name| secrets
                .iter()
                .any(|k| k.name == name)));
            // (the platforms take a quarter of the answer at most: past it, a file's long words are left out here,
            // and said to be; past it still, the platform itself, counted)
            let mut n = v.to_string().len();
            if psize + n > PLATFORMS_MOST {
                platforms::cut(&mut v);
                n = v.to_string().len();
            }
            if psize + n > PLATFORMS_MOST {
                platforms_left += 1;
                continue;
            }
            psize += n;
            platforms_v.push(v);
        }
        let matters: Vec<Matter> = self.around.matters();
        let mut titles: std::collections::HashMap<String, String> = matters
            .iter()
            .map(|m| (m.id.clone(), m.title.clone()))
            .collect();
        let mut matters_v: Vec<Value> = matters
            .iter()
            .take(MATTERS_SHOWN)
            .map(|m| {
                json!({"id": m.id, "title": sturnus_base::py_slice(&m.title, 0, 200), "folder": !m.folder.is_empty()})
            })
            .collect();
        let mut matters_left = matters.len() - matters_v.len();
        let (by_matter, posts_by, ids, all_pieces) = self.book.read(|c| {
            Ok((
                store::pieces_by_matter(c)?,
                store::posts_by_matter(c)?,
                store::piece_ids(c, of, before)?,
                store::pieces_count(c)?,
            ))
        })?;
        let all_posts: i64 = posts_by.iter().map(|(_, n)| n).sum();
        // (how many pieces and posts each matter has, for its own page: of every piece, shown or not)
        let mut per_matter: Map<String, Value> = Map::new();
        for (matter, n) in by_matter {
            per_matter.insert(matter, json!({"pieces": n, "posts": 0}));
        }
        for (matter, n) in posts_by {
            let e = per_matter
                .entry(matter)
                .or_insert_with(|| json!({"pieces": 0, "posts": 0}));
            e["posts"] = json!(n);
        }
        let mut per_matter_left = 0usize;
        let around_size = Value::Array(matters_v.clone()).to_string().len()
            + Value::Object(per_matter.clone()).to_string().len();
        let budget = ANSWER_MOST.saturating_sub(psize + around_size + (64 << 10));
        let mut files_of: std::collections::HashMap<String, Vec<FileOf>> = Default::default();
        let mut shown: Vec<(Value, usize)> = vec![];
        let mut size = 0usize;
        let mut left_out = 0usize;
        for (i, pid) in ids.iter().enumerate() {
            let Some(pc) = self.book.read(|c| store::piece_get(c, pid))? else {
                continue;
            };
            let versions = self.book.read(|c| store::versions_of(c, &pc.id))?;
            let files = files_of
                .entry(pc.matter.clone())
                .or_insert_with(|| self.around.files(&pc.matter));
            let title = titles
                .entry(pc.matter.clone())
                .or_insert_with(|| {
                    self.around
                        .matter(&pc.matter)
                        .map(|m| m.title)
                        .unwrap_or_default()
                })
                .clone();
            let mut vs: Vec<Value> = versions
                .iter()
                .map(|v| {
                    let p = all.iter().find(|p| p.id == v.platform && p.usable());
                    self.version_view(v, &pc, p, files, today)
                })
                .collect();
            let file_v = files_view(&pc.files, files);
            let stars = (pc.link.starts_with("https://github.com/")).then(|| {
                let (numbers, curve) = self.numbers_of(&pc.id, today);
                json!({"numbers": numbers, "curve": curve, "looked": pc.looked, "fault": pc.fault,
                       "looking": self.with(|l| l.looking.contains(&pc.id))})
            });
            let n: usize =
                vs.iter().map(|v| v.to_string().len()).sum::<usize>() + pc.say.len() + 4096;
            if size + n > budget {
                if !shown.is_empty() {
                    // (this one and every older one: the next lot, `before` the last one shown)
                    left_out = ids.len() - i;
                    break;
                }
                // (the newest piece alone is past the answer's bound: shown with its versions' long texts left out,
                // and said to be, so that nothing is saved over them from the page)
                for v in &mut vs {
                    for k in ["text", "summary"] {
                        v[k] = json!("");
                    }
                    v["cut"] = json!(true);
                }
            }
            let one = json!({
                "id": pc.id, "matter": pc.matter, "matter_title": title, "title": pc.title, "say": pc.say,
                "link": pc.link, "files": file_v, "by": pc.by, "made": pc.made, "at": pc.at, "state": pc.state,
                "versions": vs, "stars": stars.unwrap_or(Value::Null),
            });
            let n = one.to_string().len();
            size += n;
            shown.push((one, n));
        }
        let fill = super::fill::settings_of(&self.around.settings());
        let skipped_more = skipped.len().saturating_sub(SKIPPED_MOST);
        let skipped: Vec<String> = skipped.into_iter().take(SKIPPED_MOST).collect();
        let own_fault = platforms::own_fault(&self.own);
        let mut platforms_v: Vec<(Value, usize)> = platforms_v
            .into_iter()
            .map(|v| {
                let n = v.to_string().len();
                (v, n)
            })
            .collect();
        loop {
            let out = json!({
                "ok": true, "now": self.now(), "today": today,
                "of_matter": of, "before": before.map(|p| p.id.as_str()).unwrap_or(""),
                "all_pieces": all_pieces, "all_posts": all_posts,
                "matters": matters_v, "matters_left_out": matters_left,
                "pieces": shown.iter().map(|(v, _)| v).collect::<Vec<_>>(), "left_out": left_out,
                "per_matter": per_matter, "per_matter_left_out": per_matter_left,
                "platforms": platforms_v.iter().map(|(v, _)| v).collect::<Vec<_>>(),
                "platforms_left_out": platforms_left,
                "own": self.own.to_string_lossy(), "own_fault": own_fault,
                "skipped": skipped, "skipped_more": skipped_more,
                "secrets_at": self.secrets.kept_where(),
                "fill": fill, "model_ok": self.around.model_reads(), "most": PIECES_MOST,
            });
            let n = out.to_string().len();
            if n <= ANSWER_MOST {
                return Ok(out);
            }
            // (a last guard, whatever the record and the files hold: the oldest pieces shown go first, then the last
            // platforms, then the matters to choose from, then the counts of matters; each counted)
            let mut over = n - ANSWER_MOST;
            if !shown.is_empty() {
                while over > 0
                    && let Some((_, k)) = shown.pop()
                {
                    left_out += 1;
                    over = over.saturating_sub(k);
                }
            } else if !platforms_v.is_empty() {
                while over > 0
                    && let Some((_, k)) = platforms_v.pop()
                {
                    platforms_left += 1;
                    over = over.saturating_sub(k);
                }
            } else if !matters_v.is_empty() {
                let keep = matters_v.len() / 2;
                matters_left += matters_v.len() - keep;
                matters_v.truncate(keep);
            } else if !per_matter.is_empty() {
                per_matter_left += per_matter.len();
                per_matter = Map::new();
            } else {
                anyhow::bail!("the answer is too large");
            }
        }
    }

    /// `GET /api/publish?track=1`, 跟踪's own answer: every post of a version that is `posted`, the newest first, with
    /// where it is, its piece's and project's titles, whether its numbers are read, its newest numbers and the curve
    /// the page draws (the first name's), and never a version's texts, so that thousands fit; the totals of each
    /// project over every post; the stars of the pieces whose link is a repository on GitHub. At most `ANSWER_MOST`
    /// bytes: the totals, then the posts (the newest), then the stars, each past the bound counted.
    pub fn track_view(&self) -> anyhow::Result<Value> {
        let today = day_of(self.now());
        let (all, _) = platforms::all(&self.own);
        let tracked = |id: &str| {
            all.iter()
                .any(|p| p.id == id && p.usable() && p.track != "none")
        };
        let (rows, stats, stars) = self.book.read(|c| {
            Ok((
                store::post_rows(c)?,
                store::stats_since(c, today - CURVE_DAYS)?,
                store::star_pieces(c)?,
            ))
        })?;
        let mut by_of: std::collections::HashMap<&str, Vec<&Stat>> = Default::default();
        for s in &stats {
            by_of.entry(s.of.as_str()).or_default().push(s);
        }
        let mut titles: std::collections::HashMap<String, String> = self
            .around
            .matters()
            .into_iter()
            .map(|m| (m.id, m.title))
            .collect();
        let mut title_of = |mid: &str| -> String {
            let t = titles
                .entry(mid.to_string())
                .or_insert_with(|| self.around.matter(mid).map(|m| m.title).unwrap_or_default());
            sturnus_base::py_slice(t, 0, 200).to_string()
        };
        let mut totals: Vec<(String, i64, Map<String, Value>)> = vec![];
        let mut posts: Vec<Value> = vec![];
        for r in &rows {
            let (numbers, curve) =
                numbers_from(by_of.get(r.post.version.as_str()).map_or(&[][..], |v| v));
            let i = match totals.iter().position(|t| t.0 == r.matter) {
                Some(i) => i,
                None => {
                    totals.push((r.matter.clone(), 0, Map::new()));
                    totals.len() - 1
                }
            };
            totals[i].1 += 1;
            for x in numbers.as_array().into_iter().flatten() {
                if let (Some(name), Some(v)) = (x["name"].as_str(), x["value"].as_f64()) {
                    let sum = totals[i].2.get(name).and_then(Value::as_f64).unwrap_or(0.0) + v;
                    totals[i].2.insert(name.to_string(), json!(sum));
                }
            }
            // (the curve the page draws: the first name's)
            let curve: Map<String, Value> = curve
                .as_object()
                .and_then(|c| c.iter().next())
                .map(|(k, v)| (k.clone(), v.clone()))
                .into_iter()
                .collect();
            posts.push(json!({
                "version": r.post.version, "piece": r.piece, "piece_title": r.title, "matter": r.matter,
                "matter_title": title_of(&r.matter), "platform": r.platform, "url": r.post.url, "at": r.post.at,
                "looked": r.post.looked, "fault": r.post.fault, "numbers": numbers, "curve": curve,
                "looking": self.with(|l| l.looking.contains(&r.post.version)),
                "tracked": tracked(&r.platform),
            }));
        }
        let stars: Vec<Value> = stars
            .iter()
            .filter_map(|pc| {
                let (numbers, curve) = numbers_from(by_of.get(pc.id.as_str()).map_or(&[][..], |v| v));
                let has = numbers.as_array().is_some_and(|a| !a.is_empty());
                (has || !pc.fault.is_empty()).then(|| {
                    json!({"piece": pc.id, "matter": pc.matter, "matter_title": title_of(&pc.matter),
                           "title": pc.title, "link": pc.link, "numbers": numbers, "curve": curve,
                           "looked": pc.looked, "fault": pc.fault,
                           "looking": self.with(|l| l.looking.contains(&pc.id))})
                })
            })
            .collect();
        let totals: Vec<Value> = totals
            .into_iter()
            .map(|(mid, n, sums)| json!({"matter": mid, "title": title_of(&mid), "posts": n, "sums": sums}))
            .collect();
        // (within the bound: each list as far as it goes, the rest counted)
        let mut room = ANSWER_MOST.saturating_sub(64 << 10);
        let mut held = |list: Vec<Value>| -> (Vec<Value>, usize) {
            let total = list.len();
            let mut out = vec![];
            for v in list {
                let n = v.to_string().len() + 1;
                if n > room {
                    break;
                }
                room -= n;
                out.push(v);
            }
            let left = total - out.len();
            (out, left)
        };
        let (totals, totals_left) = held(totals);
        let (posts, posts_left) = held(posts);
        let (stars, stars_left) = held(stars);
        Ok(json!({
            "ok": true, "now": self.now(), "today": today,
            "totals": totals, "totals_left_out": totals_left,
            "posts": posts, "posts_left_out": posts_left,
            "stars": stars, "stars_left_out": stars_left,
        }))
    }

    /// `GET /api/publish`: `?files=MATTER` (the matter's files a piece may use), `?track=1` (跟踪's own answer), or
    /// the pieces (`?matter=MATTER`, `&before=PIECE`: `view_of`; a piece to begin before that is not there: 404).
    pub fn answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        if let Some(mid) = req.query("files") {
            let files: Vec<Value> = self
                .around
                .matter(&mid)
                .map(|m| self.around.files(&m.id))
                .unwrap_or_default()
                .iter()
                .map(|f| json!({"id": f.id, "name": f.name, "kind": f.kind, "v": f.version}))
                .collect();
            return Answer::json(req, &json!({"ok": true, "files": files}), 200);
        }
        let failed = |e: anyhow::Error| {
            Answer::json(
                req,
                &json!({"ok": false, "error": py::head(&format!("{e:#}"), 200)}),
                503,
            )
        };
        if req.query("track").is_some() {
            return match self.track_view() {
                Ok(v) => Answer::json(req, &v, 200),
                Err(e) => failed(e),
            };
        }
        let of = req.query("matter").unwrap_or_default();
        if of.len() > 400 {
            return Answer::json(req, &json!({"ok": false, "error": "no such matter"}), 404);
        }
        let before = match req.query("before") {
            None => None,
            Some(b) => match is_piece_id(&b)
                .then(|| self.book.read(|c| store::piece_get(c, &b)).ok().flatten())
                .flatten()
            {
                Some(p) => Some(p),
                None => {
                    return Answer::json(req, &json!({"ok": false, "error": "no such piece"}), 404);
                }
            },
        };
        match self.view_of(&of, before.as_ref()) {
            Ok(v) => Answer::json(req, &v, 200),
            Err(e) => failed(e),
        }
    }

    /// `POST /api/publish` as the deck's table hands it over, SIGNED saying whether the request carries a browser's
    /// sign-in: a paired phone's key is let in by the deck's gate to every action, and a secret is not a phone's to
    /// set or drop (the layer also keeps other parts' secrets: the token of the pushes to the phone, which a key
    /// that dropped it would silence).
    pub fn act_from(&self, a: &Asked, signed: bool) -> anyhow::Result<Done> {
        let what = a.body.get("do").and_then(Value::as_str).unwrap_or("");
        if !signed && SIGNED_ONLY.contains(&what) {
            return refused(no(
                "密钥只能在登录了的浏览器里设置和删除",
                "Secrets are set and removed only in a signed-in browser",
            ));
        }
        self.act(a)
    }

    /// `POST /api/publish`: the person's actions.
    pub fn act(&self, a: &Asked) -> anyhow::Result<Done> {
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        let word = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = word("id");
        // (what the page drew of a version when the person acted on it: when it last changed)
        let at = b.get("at").and_then(Value::as_f64);
        let r = |x: Result<Value, No>| match x {
            Ok(v) => data(v),
            Err(n) => refused(n),
        };
        match word("do").as_str() {
            "piece_add" => r(self.piece_add(b, "").map(|p| json!({"id": p.id}))),
            "piece_set" => r(self.piece_set(&id, b).map(|p| json!({"id": p.id}))),
            "piece_drop" => r(self
                .piece_state(&id, "dropped")
                .map(|p| json!({"id": p.id}))),
            "piece_done" => r(self.piece_state(&id, "done").map(|p| json!({"id": p.id}))),
            "piece_open" => r(self.piece_state(&id, "open").map(|p| json!({"id": p.id}))),
            "versions_draft" => {
                let platforms = list_of(b, "platforms").unwrap_or_default();
                // (the platforms whose version of the person's is to be rewritten, each with when that version had last
                // changed as the page asked them)
                let sure: Vec<(String, f64)> = b
                    .get("sure")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(p, at)| Some((p.clone(), at.as_f64()?)))
                    .collect();
                match self.draft_begin(&id, &platforms, &sure) {
                    Ok((begun, left)) => data(json!({
                        "begun": begun,
                        "left": left.iter().map(|(p, why)| json!({"platform": p, "why": why})).collect::<Vec<_>>(),
                    })),
                    Err((zh, en)) => refused(no(zh, en)),
                }
            }
            "version_add" => r(self
                .version_add(&id, &word("platform"))
                .map(|v| json!({"id": v.id}))),
            "version_set" => r(self
                .version_set(&id, b)
                .map(|v| json!({"id": v.id, "at": v.at, "version": version_kept(&v)}))),
            "version_ready" => r(self
                .version_ready(&id, at, b.get("seen").unwrap_or(&Value::Null))
                .map(|v| json!({"id": v.id, "at": v.at, "version": version_kept(&v)}))),
            "version_back" => r(self
                .version_back(&id, at)
                .map(|v| json!({"id": v.id, "state": v.state, "version": version_kept(&v)}))),
            "version_drop" => r(self.version_drop(&id, at).map(|v| json!({"id": v.id}))),
            "version_fill" => r(self
                .version_fill(&id, at, b.get("seen").unwrap_or(&Value::Null))
                .map(|(v, kid)| json!({"id": v.id, "kept": kid, "version": version_kept(&v)}))),
            "posted" => r(self
                .posted(&id, &word("url"), at)
                .map(|p| json!({"id": p.version}))),
            "proposal_confirm" => r(self
                .proposal_confirm(&id, &word("url"))
                .map(|p| json!({"id": p.version}))),
            "unposted" => r(self.unposted(&id, at).map(|v| json!({"id": v.id}))),
            "proposal_drop" => r(self
                .proposal_drop(&id, &word("url"))
                .map(|v| json!({"id": v.id}))),
            "stat_hand" => r(self
                .stat_hand(&id, &word("name"), b.get("value").unwrap_or(&Value::Null))
                .map(|()| json!({"id": id}))),
            "look_now" => {
                let ok = is_piece_id(&id) && self.piece(&id).is_ok()
                    || self
                        .book
                        .read(|c| store::post_get(c, &id))
                        .ok()
                        .flatten()
                        .is_some();
                if !ok {
                    return refused(no("没有这篇帖子", "No such post"));
                }
                let me = self.clone();
                std::thread::spawn(move || {
                    let _ = me.look(&id);
                });
                done("在看它的数字", "Its numbers are being read")
            }
            "account_set" => r(self
                .account_set(
                    &word("platform"),
                    &word("account"),
                    b.get("note").map(|_| word("note")).as_deref(),
                )
                .map(|account| json!({"platform": word("platform"), "account": account}))),
            "secret_set" => {
                let name = word("name");
                // (what is set is said back by its name alone)
                match self.secrets.set(&name, &word("value"), self.now()) {
                    Ok(()) => data(json!({"name": name, "set": true})),
                    Err(why) => refused(no(why.clone(), why)),
                }
            }
            "secret_drop" => match self.secrets.as_ref().drop(&word("name")) {
                Ok(had) => data(json!({"name": word("name"), "dropped": had})),
                Err(why) => refused(no(why.clone(), why)),
            },
            "fill_set" => r(self.fill_set(b).map(Value::Object)),
            _ => refused(no("没有这个动作", "No such action")),
        }
    }
}

// ---------- what publish needs of the deck: the deck's own ----------

/// A file's kind by its own name's ending: a picture, a video, or anything else.
pub fn kind_of(file: &str) -> &'static str {
    let ext = file
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "image",
        "mp4" | "mov" | "m4v" | "webm" => "video",
        _ => "other",
    }
}

/// The deck's own `Around`: its matters, packages and files, its sessions that last, its settings.
pub struct Real {
    pub book: Arc<Book>,
    pub matters: Arc<dyn api::Matters>,
    pub kept: Arc<dyn api::Kept>,
    pub sessions: Arc<dyn api::Sessions>,
    pub cfg: Arc<Config>,
}

impl Real {
    fn shown(&self) -> Vec<(Matter, bool)> {
        let rec = self.matters.record();
        rec._titles_now()
            .unwrap_or_default()
            .iter()
            .map(|m| {
                let key = py::text(py::get(m, "key"));
                let folder = if py::get(m, "kind") == "repo" && key.starts_with('/') {
                    key.clone()
                } else {
                    String::new()
                };
                let away = py::truthy(py::get(m, "hidden")) || py::truthy(py::get(m, "into_"));
                (
                    Matter {
                        id: py::text(py::get(m, "id")),
                        title: py::text(&py::or(py::get(m, "title"), py::basename(&key))),
                        folder,
                    },
                    away,
                )
            })
            .collect()
    }
}

/// The file X of a matter whose folder is FOLDER, as a version can go out with it: a kept one is its copy in COPIES, by
/// whose name one given again is told from the one before; one of the folder is told by its state there. One that is there
/// no more, moved or named anew, is None: 「页面和文件」 says so of it too. (Of a folder that is shut nothing is known: it
/// is listed, with no version.)
pub fn listed(
    x: sturnus_deck::files::store::Item,
    folder: Option<&str>,
    copies: &std::path::Path,
) -> Option<FileOf> {
    use sturnus_deck::files::folder;
    let (path, version) = if x.kept() {
        let path = if sturnus_deck::files::is_item_id(&x.copy) {
            copies.join(&x.copy).to_string_lossy().into_owned()
        } else {
            String::new()
        };
        (path, x.copy.clone())
    } else {
        let at = folder.filter(|k| k.starts_with('/'))?;
        let state = match folder::seen(at, &x.path) {
            Some(None) => return None,
            known => known.flatten(),
        };
        (
            folder::placed(at, &x.path)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            state.map(|s| s.version).unwrap_or_default(),
        )
    };
    Some(FileOf {
        kind: kind_of(&x.file).into(),
        id: x.id,
        name: x.name,
        path,
        size: x.size,
        version,
    })
}

impl Around for Real {
    fn matters(&self) -> Vec<Matter> {
        self.shown()
            .into_iter()
            .filter(|(_, away)| !away)
            .map(|(m, _)| m)
            .collect()
    }

    fn matter(&self, id: &str) -> Option<Matter> {
        if id.is_empty() {
            return None;
        }
        let rec = self.matters.record();
        let rows = rec.rows().ok()?;
        let real = rec.real(&rows, id);
        self.shown()
            .into_iter()
            .map(|(m, _)| m)
            .find(|m| m.id == real)
    }

    fn matter_of_folder(&self, folder: &str) -> Option<Matter> {
        let rec = self.matters.record();
        let root = rec.roots.project(folder).filter(|r| !r.is_empty())?;
        let mid = sturnus_matters::Matters::mid("repo", &root);
        let rows = rec.rows().ok()?;
        let real = rec.real(&rows, &mid);
        rows.contains_key(&real)
            .then(|| self.matter(&real))
            .flatten()
    }

    fn package(&self, mid: &str) -> Option<Value> {
        let s = sturnus_deck::package::Store::open(self.book.clone()).ok()?;
        s.get(mid).ok().flatten().map(|k| k.doc)
    }

    fn files(&self, mid: &str) -> Vec<FileOf> {
        let rec = self.matters.record();
        let Ok(rows) = rec.rows() else {
            return vec![];
        };
        let (_, family) = sturnus_deck::files::store::family(&rec, &rows, mid);
        let Ok(items) = self
            .book
            .read(|c| sturnus_deck::files::store::files_of(c, &family))
        else {
            return vec![];
        };
        let copies = std::path::PathBuf::from(py::pjoin(
            &py::dirname(&self.book.path.to_string_lossy()),
            "files",
        ));
        items
            .into_iter()
            .filter_map(|x| {
                let at = rows.get(&x.matter).map(|r| py::text(py::get(r, "key")));
                listed(x, at.as_deref(), &copies)
            })
            .collect()
    }

    fn start(
        &self,
        agent: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
        how: &Map<String, Value>,
    ) -> anyhow::Result<Option<String>> {
        let mut b = Obj::new();
        b.insert("kind".into(), json!(agent));
        b.insert("cwd".into(), json!(cwd));
        b.insert("prompt".into(), json!(prompt));
        b.insert("title".into(), json!(title));
        let sent_at = sturnus_base::now();
        let (ok, r) = self
            .kept
            .new_session_how(&b, &sturnus_deck::matters::how_words(agent, how))?;
        let kid = match (ok, &r) {
            (true, Reply::Data(r)) => r
                .get("kept")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            (_, Reply::Msg(m)) if !ok => anyhow::bail!("{m}"),
            _ => String::new(),
        };
        if kid.is_empty() {
            return Ok(None);
        }
        // (the words the session begins with are the deck's, though its conversation keeps them as the person's)
        sturnus_deck::deck_said::record(
            &self.book,
            sturnus_deck::deck_said::Kind::Plugin,
            &kid,
            prompt,
            sent_at,
        );
        Ok(Some(kid))
    }

    fn settings(&self) -> Value {
        self.cfg
            .get("plugins")
            .get(super::PUBLISH)
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn settings_change(
        &self,
        change: &mut dyn FnMut(&mut Map<String, Value>),
    ) -> anyhow::Result<()> {
        Ok(self.cfg.plugin_saved(super::PUBLISH, |mine| change(mine))?)
    }

    fn note(&self, text: &str, ok: bool) {
        self.sessions.note(text, ok);
    }

    fn model_reads(&self) -> bool {
        let m = sturnus_deck::config::model_for(&self.cfg.all(), "assist").unwrap_or_default();
        matches!(
            m.get("source").and_then(Value::as_str),
            Some("claude" | "api")
        )
    }
}

// ---------- the part as a plugin ----------

/// What the plugin is made with beside what the kernel gives it: the deck's clock, and where numbers are read from
/// (a test gives its own).
pub struct Parts {
    pub clock: super::Clock,
    pub bases: super::look::Bases,
}

impl Parts {
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            bases: super::look::Bases::real(),
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    let last: Rc<std::cell::RefCell<Option<Publish>>> = Rc::default();
    let (made, off) = (last.clone(), last);
    sturnus_deck::builtins::Builtin {
        id: super::PUBLISH,
        name: ("发布", "Publish"),
        about: (
            "把项目的消息写成稿，按各平台的规矩改写成版本，你确认后由你发出（或让一条会话在你的浏览器里填好，你按最后一下），再每天读回公开的数字。关掉后，它的页面、命令和每天的读取都停下，记录留着。",
            "A project's news written as a piece, rewritten for each platform by its rules, sent by you once you have said it is final (or filled in your browser by a session, and you press the last button), and its public numbers read back each day. Switched off, its page, its commands and the daily reading stop; the record stays.",
        ),
        routes: &[("GET", "/api/publish")],
        actions: &["publish"],
        views: &["platforms", "track", "m"],
        dos: &[
            "piece_add",
            "piece_set",
            "piece_drop",
            "piece_done",
            "piece_open",
            "versions_draft",
            "version_add",
            "version_set",
            "version_ready",
            "version_back",
            "version_drop",
            "version_fill",
            "posted",
            "proposal_confirm",
            "unposted",
            "proposal_drop",
            "stat_hand",
            "look_now",
            "account_set",
            "secret_set",
            "secret_drop",
            "fill_set",
        ],
        files: &[
            ("publish.css", include_str!("../web/publish.css")),
            ("publish.js", include_str!("../web/publish.js")),
        ],
        blurb: super::cli::BLURB,
        help: super::cli::HELP,
        usual_on: true,
        plugin: Box::new(move || {
            let made = made.clone();
            plugin_made(Parts::real(), move |p| *made.borrow_mut() = Some(p.clone()))
        }),
        off: Some(Box::new(move || {
            if let Some(p) = off.borrow_mut().take() {
                p.off.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })),
    }
}

/// Publish, provided as `publish` (`Arc<Publish>`), with its route, its action and its loops.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_made(parts, |_| {})
}

/// `plugin`, with MADE told of publish each time the plugin loads.
pub fn plugin_made(parts: Parts, made: impl Fn(&Publish) + 'static) -> Rc<dyn Plugin> {
    plugin_fn(
        super::PUBLISH,
        Inject::new([
            api::CONFIG,
            api::MODELS,
            api::STORE,
            api::WEB,
            api::SESSIONS,
            api::KEPT,
            api::MATTERS,
        ]),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
            let around = Real {
                book: book.clone(),
                matters: (*matters).clone(),
                kept: (*kept).clone(),
                sessions: (*sessions).clone(),
                cfg,
            };
            let mut p = Publish::new(
                book,
                parts.clock.clone(),
                Arc::new(around),
                (*model).clone(),
            )?;
            p.bases = parts.bases.clone();
            made(&p);
            ctx.provide(super::PUBLISH, Arc::new(p.clone()))?;
            let q = p.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/publish",
                Arc::new(move |a| q.answer(a)),
            )?;
            let (q, w) = (p.clone(), web.clone());
            part::action(
                ctx,
                &web,
                "publish",
                Arc::new(move |a| q.act_from(a, w.signed(a.req).is_some())),
            )?;
            let q = p.clone();
            part::looping(ctx, "publish", move || {
                if q.is_off() { 600.0 } else { q.look_pass() }
            })?;
            let q = p.clone();
            part::looping(ctx, "publish-asked", move || {
                if q.is_off() { 600.0 } else { q.asked_pass() }
            })?;
            Ok(())
        },
    )
}
