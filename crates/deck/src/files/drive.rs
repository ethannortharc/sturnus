//! A copy of a matter's file in the person's Google Drive, for passing on (`docs/design/briefs/69-connectors.md`): one
//! press on a file of 「页面和文件」, the action `file_drive`.
//!
//! The deck signs in to nothing. The few calls it takes are carried out by Claude Code through its own connection
//! (`connector`), and a page of HTML is printed before by a browser of this machine (`print`). A copy lies in
//! `Sturnus/<matter>/`: the two folders are made at the first use and are known by their ids from then on, never
//! found by their names. Before every copy both are asked after: one that is gone or lies in the trash is made anew
//! (what is put into it would be there and be seen by nobody), and one that others can see is saved into only once the
//! person has said so, for that saves a copy to them too.
//!
//! It takes some seconds, so it is done beside the request, one copy after another (`Job`: how each stands, which the
//! list tells). What is kept is the last copy of each file (`mf_drive`) and the folders (`mf_drive_folders`).
//!
//! What a press is about is the version of the file the page showed (`of`), as what the page showed. That a copy lies
//! in Drive is said when Drive's own answer names it: its name, its kind, its size, the folder (`Due`). Where the
//! answer is missing, speaks of something else or does not say that nothing was done, nobody knows, and that is said
//! (`Stand::Unsure`): nothing is sent a second time by itself.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::MutexGuard;

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sturnus_base::{paths, py};

use super::connector::{self, Call, Came, Link, MAKES};
use super::folder;
use super::routes::Found;
use super::store::{Item, marks};
use super::{MatterFiles, No, new_undo, no, print, text_of, type_of};
use crate::api::Obj;

/// Bytes of a copy at most. (The connector takes "about 7 MB" and says no more of it: what is a little over that is
/// the connector's to refuse.)
const MOST: usize = 7_500_000;
/// Copies on their way at once, all but one of them waiting.
const WAITING: usize = 8;
/// The folder in the person's Drive that holds a folder for each matter.
const TOP: &str = "Sturnus";
const FOLDER: &str = "application/vnd.google-apps.folder";
/// What Google's own documents, tables and slides are of.
const GOOGLE: &str = "application/vnd.google-apps.";
/// What a file of no known type is sent as.
const ANY: &str = "application/octet-stream";
/// What a file is sent as, by its ending; and what Google makes of it: a document, a table or slides of its own ('' for
/// nothing).
const TYPES: [(&str, &str, &str); 24] = [
    ("html", "text/html", "document"),
    ("htm", "text/html", "document"),
    ("md", "text/markdown", "document"),
    ("markdown", "text/markdown", "document"),
    ("txt", "text/plain", "document"),
    ("csv", "text/csv", "spreadsheet"),
    ("tsv", "text/tab-separated-values", "spreadsheet"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "spreadsheet",
    ),
    ("xls", "application/vnd.ms-excel", "spreadsheet"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "document",
    ),
    ("doc", "application/msword", "document"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "presentation",
    ),
    ("ppt", "application/vnd.ms-powerpoint", "presentation"),
    ("pdf", "application/pdf", ""),
    ("png", "image/png", ""),
    ("jpg", "image/jpeg", ""),
    ("jpeg", "image/jpeg", ""),
    ("gif", "image/gif", ""),
    ("webp", "image/webp", ""),
    ("svg", "image/svg+xml", ""),
    ("json", "application/json", ""),
    ("zip", "application/zip", ""),
    ("mp4", "video/mp4", ""),
    ("mp3", "audio/mpeg", ""),
];

/// What a copy takes of this machine: Claude Code, whose connection carries the calls out, and a browser that prints.
/// A test gives its own: neither is ever started by one.
pub trait Outside: Send + Sync {
    /// Whether Claude Code is here.
    fn claude(&self) -> bool;
    /// Calls carried out in the folder DIR: the lines of its stream.
    fn calls(&self, calls: &[Call], dir: &Path) -> anyhow::Result<Vec<String>>;
    /// The browser that prints.
    fn browser(&self) -> Option<String>;
    /// The page HTML printed by it as a PDF of the title TITLE, in the folder DIR.
    fn print(&self, browser: &str, title: &str, html: &[u8], dir: &Path) -> Result<Vec<u8>, No>;
}

/// This machine's own.
pub struct Real;

impl Outside for Real {
    fn claude(&self) -> bool {
        sturnus_base::run::which("claude").is_some()
    }
    fn calls(&self, calls: &[Call], dir: &Path) -> anyhow::Result<Vec<String>> {
        connector::run(calls, dir)
    }
    fn browser(&self) -> Option<String> {
        print::browser()
    }
    fn print(&self, browser: &str, title: &str, html: &[u8], dir: &Path) -> Result<Vec<u8>, No> {
        print::print(browser, title, html, dir)
    }
}

/// Nothing of the kind: a part made without them (`MatterFiles::new`) saves nothing anywhere.
pub struct Nothing;

impl Outside for Nothing {
    fn claude(&self) -> bool {
        false
    }
    fn calls(&self, _: &[Call], _: &Path) -> anyhow::Result<Vec<String>> {
        anyhow::bail!("no Claude Code here")
    }
    fn browser(&self) -> Option<String> {
        None
    }
    fn print(&self, _: &str, _: &str, _: &[u8], _: &Path) -> Result<Vec<u8>, No> {
        Err(no("这里没有浏览器", "There is no browser here"))
    }
}

/// What a file is saved as: a print of how it looks, a document of Google's own, or the file as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Pdf,
    Google,
    Raw,
}

impl Form {
    fn word(self) -> &'static str {
        match self {
            Form::Pdf => "pdf",
            Form::Google => "google",
            Form::Raw => "raw",
        }
    }

    fn of(word: &str) -> Option<Form> {
        let all = [Form::Pdf, Form::Google, Form::Raw];
        all.into_iter().find(|f| f.word() == word)
    }
}

/// The ending of a file's own name, in small letters; '' for none, or one that is no plain word.
fn ending(file: &str) -> String {
    let end = file.rsplit_once('.').map_or("", |(_, e)| e);
    let plain = (1..=10).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_alphanumeric());
    if plain {
        end.to_lowercase()
    } else {
        String::new()
    }
}

/// What the file FILE is sent as, and what Google makes of it ('' for nothing).
fn sent(file: &str) -> (&'static str, &'static str) {
    let end = ending(file);
    match TYPES.iter().find(|(e, ..)| *e == end) {
        Some((_, kind, google)) => (kind, google),
        None if type_of(file) == "text" => ("text/plain", ""),
        None => (ANY, ""),
    }
}

/// What the file FILE can be saved as, the best first. A page of HTML as it looks, where a browser can PRINT it (as it
/// is, Drive shows its source; made a document, it keeps its text and its tables and nothing else); Markdown as a
/// document, for Drive shows its signs; all else as it is.
fn forms(file: &str, prints: bool) -> Vec<Form> {
    match ending(file).as_str() {
        "html" | "htm" if prints => vec![Form::Pdf, Form::Raw, Form::Google],
        "md" | "markdown" => vec![Form::Google, Form::Raw],
        _ if !sent(file).1.is_empty() => vec![Form::Raw, Form::Google],
        _ => vec![Form::Raw],
    }
}

/// Who can see a folder beside the person: so many people, so many groups (nobody says how many are in one), everybody
/// of an organization, everybody who has the link; and a number made of who they are, by which others in their place
/// are told from them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub people: usize,
    pub groups: usize,
    pub domain: bool,
    pub all: bool,
    pub mark: u32,
}

/// Names of theirs that are told at most.
const NAMES: usize = 5;

impl Who {
    /// By the connector's answer about a folder, and what the people and the groups are called; None where it does not
    /// say who can see it.
    fn of(v: &Value) -> Option<(Who, Vec<String>)> {
        let all = v["permissions"].as_array().filter(|l| !l.is_empty())?;
        let (mut who, mut ids, mut names) = (Who::default(), vec![], vec![]);
        for p in all.iter().filter(|p| p["role"] != "owner") {
            let one = match p["type"].as_str() {
                Some("anyone") => {
                    who.all = true;
                    false
                }
                Some("domain") => {
                    who.domain = true;
                    false
                }
                Some("group") => {
                    who.groups += 1;
                    true
                }
                _ => {
                    who.people += 1;
                    true
                }
            };
            let named = |k: &str| p[k].as_str().map(py::squash).filter(|n| !n.is_empty());
            if one
                && names.len() < NAMES
                && let Some(n) = named("displayName").or_else(|| named("emailAddress"))
            {
                names.push(py::head(&n, 60).to_string());
            }
            ids.push(
                p["id"]
                    .as_str()
                    .map_or_else(|| p.to_string(), str::to_string),
            );
        }
        if !ids.is_empty() {
            ids.sort();
            let d = Sha256::digest(ids.join("\n").as_bytes());
            who.mark = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
        }
        Some((who, names))
    }

    fn alone(self) -> bool {
        self.people + self.groups == 0 && !self.domain && !self.all
    }

    /// As it is kept, and as the page sends back whom the person agreed to: `0` for nobody, `3-1c0de5aa`, `3g1-…`
    /// with a group, `3d-…` with an organization, `0a-…` for whoever has the link.
    fn key(self) -> String {
        if self.alone() {
            return "0".into();
        }
        let one = |on: bool, c: &'static str| if on { c } else { "" };
        let groups = match self.groups {
            0 => String::new(),
            n => format!("g{n}"),
        };
        let (d, a) = (one(self.domain, "d"), one(self.all, "a"));
        format!("{}{groups}{d}{a}-{:08x}", self.people, self.mark)
    }

    /// None for what is no key: who it was is not known then, which is not nobody.
    fn from_key(k: &str) -> Option<Who> {
        if k == "0" {
            return Some(Who::default());
        }
        let (who, mark) = k.split_once('-')?;
        let all = who.strip_suffix('a');
        let who = all.unwrap_or(who);
        let domain = who.strip_suffix('d');
        let who = domain.unwrap_or(who);
        let (people, groups) = who.split_once('g').unwrap_or((who, "0"));
        let who = Who {
            people: people.parse().ok()?,
            groups: groups.parse().ok()?,
            domain: domain.is_some(),
            all: all.is_some(),
            mark: u32::from_str_radix(mark, 16).ok()?,
        };
        (who.key() == k).then_some(who)
    }

    fn json(self) -> Value {
        json!({"people": self.people, "groups": self.groups, "domain": self.domain, "all": self.all,
               "key": self.key()})
    }
}

/// How a copy stands: on its way, and with what; or what it came to, when it was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stand {
    Waits,
    Prints,
    /// the folders are asked after
    Looks,
    /// a folder is made
    Makes,
    Sends,
    /// others can see the folder it would lie in, and what they are called: the person is asked
    Asks(Who, Vec<String>),
    /// Claude Code has no connection to Drive that answers
    Unlinked(Link),
    Failed(No),
    /// it was sent, and whether it lies in the folder (at this address) is not known
    Unsure(No, String),
    /// it lies there, and there is something to say of it; the address it is about
    Also(No, String),
}

impl Stand {
    fn under_way(&self) -> bool {
        use Stand::{Looks, Makes, Prints, Sends, Waits};
        matches!(self, Waits | Prints | Looks | Makes | Sends)
    }

    /// The word the page knows it by.
    fn word(&self) -> &'static str {
        match self {
            Stand::Waits => "waits",
            Stand::Prints => "prints",
            Stand::Looks => "looks",
            Stand::Makes => "makes",
            Stand::Sends => "sends",
            Stand::Asks(..) => "asks",
            Stand::Unlinked(_) => "unlinked",
            Stand::Failed(_) => "failed",
            Stand::Unsure(..) => "unsure",
            Stand::Also(..) => "also",
        }
    }
}

/// A copy on its way, or the last one of its file as long as there is something to say of it: as what, and of which
/// version of the file. ID: which of them it is, by which the page says that it has been read.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub form: Form,
    pub of: String,
    pub stand: Stand,
}

/// Why a thing was not made, as far as is known; MAYBE: it may lie in Drive all the same, for the answer that would
/// tell is missing, or is not about it.
struct Not {
    stand: Stand,
    maybe: bool,
}

/// What is to be saved: as what, the version of the file it is and its bytes, read when the person pressed; and where
/// the press was their yes to a question, whom they agreed to let see it (`Who::key`; '' where that was over by then).
struct Order {
    form: Form,
    of: String,
    bytes: Vec<u8>,
    agreed: Option<String>,
}

/// The copy last made of a file, as `mf_drive` keeps it.
#[derive(Clone, Debug)]
pub struct Saved {
    pub item: String,
    pub at: f64,
    pub form: Form,
    pub name: String,
    pub link: String,
    /// Who could see it then beside the person; None where that cannot be read any more.
    pub who: Option<Who>,
    /// The version of the file it was made of, as the list told it (`version`), and the digest of what it held.
    pub of: String,
    pub sum: String,
    /// The folder it was put into, by its id: the matter's own at the time (the file may be another matter's by now).
    pub within: String,
}

/// A folder of the deck's in the person's Drive, as `mf_drive_folders` keeps it: the one at the top (its matter is
/// ''), or a matter's, made within that. AGREED: who can see it, where the person has agreed to that (`Who::key`).
/// WITHIN: the folder it lay in when it was last looked at ('' where that is not told).
#[derive(Clone, Debug)]
struct Kept {
    matter: String,
    id: String,
    agreed: String,
    within: String,
}

/// How a folder stands now: what it lies in, who can see it beside the person, and what they are called.
#[derive(Debug, PartialEq)]
struct Seen {
    parent: String,
    who: Who,
    names: Vec<String>,
}

fn saved_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Saved> {
    Ok(Saved {
        item: r.get("item")?,
        at: r.get("at")?,
        form: Form::of(&r.get::<_, String>("form")?).unwrap_or(Form::Raw),
        name: r.get("name")?,
        link: r.get("link")?,
        who: Who::from_key(&r.get::<_, String>("who")?),
        of: r.get("of")?,
        sum: r.get("sum")?,
        within: r.get("within")?,
    })
}

/// The copies last made of the files of the matters FAMILY, by their ids. (One whose row cannot be read is as if there
/// were none: it is no reason not to show the files.)
pub fn saved_of(c: &Connection, family: &[String]) -> anyhow::Result<HashMap<String, Saved>> {
    let mut st = c.prepare(&format!(
        "SELECT d.* FROM mf_drive d JOIN mf_files f ON f.id = d.item WHERE f.matter IN ({})",
        marks(family.len())
    ))?;
    let got = st.query_map(params_from_iter(family.iter()), saved_row)?;
    Ok(got.flatten().map(|s| (s.item.clone(), s)).collect())
}

fn put_saved(c: &Connection, s: &Saved) -> anyhow::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO mf_drive (item, at, form, name, link, who, of, sum, within) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            s.item,
            s.at,
            s.form.word(),
            s.name,
            s.link,
            s.who.map(Who::key).unwrap_or_default(),
            s.of,
            s.sum,
            s.within
        ],
    )?;
    Ok(())
}

/// What is kept of copies of files that are gone for good, put away.
pub fn sweep(c: &Connection) -> anyhow::Result<()> {
    c.execute(
        "DELETE FROM mf_drive WHERE item NOT IN (SELECT id FROM mf_files) \
         AND item NOT IN (SELECT item FROM mf_gone WHERE kind = 'file')",
        [],
    )?;
    Ok(())
}

/// The folder of one of the matters FAMILY, that of the first of them before the others'.
fn kept_of(c: &Connection, family: &[String]) -> anyhow::Result<Option<Kept>> {
    let mut args: Vec<&str> = family.iter().map(String::as_str).collect();
    args.push(&family[0]);
    Ok(c.query_row(
        &format!(
            "SELECT matter, id, agreed, within FROM mf_drive_folders WHERE matter IN ({}) \
             ORDER BY (matter = ?) DESC, matter LIMIT 1",
            marks(family.len())
        ),
        params_from_iter(args.iter()),
        |r| {
            Ok(Kept {
                matter: r.get(0)?,
                id: r.get(1)?,
                agreed: r.get(2)?,
                within: r.get(3)?,
            })
        },
    )
    .optional()?)
}

/// Where the folder ID is seen in Drive; '' where none is known.
fn folder_link(id: &str) -> String {
    match id {
        "" => String::new(),
        id => format!("https://drive.google.com/drive/folders/{id}"),
    }
}

fn put_kept(c: &Connection, k: &Kept) -> anyhow::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO mf_drive_folders (matter, id, agreed, within) VALUES (?, ?, ?, ?)",
        params![k.matter, k.id, k.agreed, k.within],
    )?;
    Ok(())
}

/// The name of a copy: the file's, with ENDING ('' for a document of Google's own, which has none). Where one was made
/// before (LAST, by its name), with the day, and with the time as well where that name was the last one's.
fn copy_name(name: &str, ending: &str, last: Option<&str>, now: f64) -> String {
    let dot = |s: &str| match ending {
        "" => s.to_string(),
        e => format!("{s}.{e}"),
    };
    // (a file shown by its whole name does not get its ending twice)
    let bare = match name.rsplit_once('.') {
        Some((stem, e))
            if !stem.is_empty() && !ending.is_empty() && e.eq_ignore_ascii_case(ending) =>
        {
            stem
        }
        _ => name,
    };
    let Some(last) = last else {
        return dot(bare);
    };
    match dot(&format!("{bare} {}", py::day_text(now, false))) {
        n if n != last => n,
        _ => dot(&format!(
            "{bare} {}",
            py::day_text(now, true).replace(':', ".")
        )),
    }
}

/// A size as the page says one.
fn mb(n: usize) -> String {
    format!("{:.1} MB", n as f64 / 1e6)
}

fn too_large(n: usize, print: bool) -> No {
    let n = mb(n);
    let (zh, en) = if print {
        (format!("打成 PDF 有 {n}"), format!("As a PDF it is {n}"))
    } else {
        (format!("它有 {n}"), format!("It is {n}"))
    };
    no(
        format!("{zh}，Drive 的连接器一次最多收大约 7 MB"),
        format!("{en}; Drive’s connector takes about 7 MB at a time"),
    )
}

fn broke(e: impl Into<anyhow::Error>) -> Stand {
    let e = e.into();
    Stand::Failed(no(format!("没有存成：{e:#}"), format!("Not saved: {e:#}")))
}

/// Not saved, in the connector's own words.
fn refused(words: &str) -> Stand {
    let words = py::head(words, 200);
    Stand::Failed(no(
        format!("Drive 没有收：{words}"),
        format!("Drive did not take it: {words}"),
    ))
}

/// The digest of B, as `sha256:` names it.
fn sum_of(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// An id as Google gives one: it goes into later calls as it is.
fn is_id(s: &str) -> bool {
    (8..=200).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Where the thing ID of the person's Drive is seen: the address of Google's that the answer V has for it, without what
/// stands after its `?` (which holds the number of the person's account); and where the id is not in what is left, the
/// address by which Drive opens anything it is given the id of.
fn link_of(v: &Value, id: &str) -> Option<String> {
    let link = v["viewUrl"].as_str()?;
    let link = link.split(['?', '#']).next()?;
    let host = link.strip_prefix("https://")?.split('/').next()?;
    let google = host == "drive.google.com" || host == "docs.google.com";
    let plain = link.len() <= 400 && link.bytes().all(|b| b.is_ascii_graphic());
    if !(google && plain) {
        return None;
    }
    Some(if link.split('/').any(|part| part == id) {
        link.to_string()
    } else {
        format!("https://drive.google.com/open?id={id}")
    })
}

/// What a thing that is asked for is to be, by which an answer of Drive's is known to be about it: its name; the folder
/// it is put into (None: wherever Drive puts it); and what it is.
struct Due<'a> {
    title: &'a str,
    within: Option<&'a str>,
    what: What<'a>,
}

enum What<'a> {
    Folder,
    /// so many bytes sent as KIND, of which Google is to make its own, a document, a table or slides ('' for none)
    File {
        kind: &'a str,
        bytes: usize,
        google: &'a str,
    },
}

impl Due<'_> {
    /// Whether the answer V is about it. Drive gives back a file's type to the letter as it was sent, and the number of
    /// its bytes; only for one of no known type does it look at what is in it, and names what that seems to be. What
    /// Google made its own has that type and a size of its own; where it made nothing of a file, that lies there as it
    /// was sent.
    fn is(&self, v: &Value) -> bool {
        let kind = v["mimeType"].as_str().unwrap_or("");
        let right = match self.what {
            What::Folder => kind == FOLDER,
            What::File { google, .. }
                if !google.is_empty() && kind.strip_prefix(GOOGLE) == Some(google) =>
            {
                true
            }
            What::File {
                kind: sent, bytes, ..
            } => {
                let size = v["fileSize"].as_str().map(str::to_string);
                let size = size.or_else(|| v["fileSize"].as_u64().map(|n| n.to_string()));
                (kind == sent || (sent == ANY && !kind.is_empty() && !kind.starts_with(GOOGLE)))
                    && size == Some(bytes.to_string())
            }
        };
        right
            && v["title"] == self.title
            && self.within.is_none_or(|p| v["parentId"] == p)
            && v["trashed"] == false
    }
}

/// What was made of what was DUE: its id, its address and its type, by the connector's answer. One that is about
/// something else, or does not say, tells nothing.
fn made(c: &Came, due: &Due) -> Result<(String, String, String), Not> {
    let v = match c {
        Came::Data(v) => v,
        Came::Refused(w) => {
            return Err(Not {
                stand: refused(w),
                maybe: false,
            });
        }
        Came::Words(w) => {
            let w = py::head(w, 200);
            return Err(Not {
                stand: Stand::Failed(no(
                    format!("只收到一句「{w}」"),
                    format!("All that came back was “{w}”"),
                )),
                maybe: true,
            });
        }
    };
    let id = v["id"].as_str().filter(|i| is_id(i));
    match id.and_then(|id| Some((id, link_of(v, id)?))) {
        Some((id, link)) if due.is(v) => Ok((id.to_string(), link, py::text(&v["mimeType"]))),
        _ => Err(Not {
            stand: Stand::Failed(no(
                "Drive 的回执说的不是这一份",
                "Drive’s answer is not about this copy",
            )),
            maybe: true,
        }),
    }
}

/// It could not be told who can see a folder: nothing is put into it then.
fn untold() -> Stand {
    Stand::Failed(no(
        "没查到 Drive 里那个文件夹现在谁能看到，所以没有存",
        "It could not be told who can see the folder in Drive now, so nothing was saved",
    ))
}

/// Whether WORDS, a refusal of Drive's, say that what was asked after is not there.
fn is_gone(words: &str) -> bool {
    words.to_lowercase().contains("not found")
}

/// How a folder stands, by the two answers about it (what it is; who can see it). None for one that is gone or lies in
/// the trash. (What lies in a folder that was put there is told to be there itself, some seconds later: `place`.)
fn stands(two: &[Came]) -> Result<Option<Seen>, Stand> {
    match &two[0] {
        Came::Data(v) if v["id"].is_string() => {
            if v["trashed"] == true {
                return Ok(None);
            }
            let Came::Data(p) = &two[1] else {
                return Err(untold());
            };
            let (who, names) = Who::of(p).ok_or_else(untold)?;
            let parent = v["parentId"].as_str().unwrap_or("").to_string();
            Ok(Some(Seen { parent, who, names }))
        }
        Came::Refused(w) if is_gone(w) => Ok(None),
        Came::Refused(w) | Came::Words(w) => {
            let w = py::head(w, 200);
            Err(Stand::Failed(no(
                format!("没查到 Drive 里那个文件夹，所以没有存：{w}"),
                format!("The folder in Drive could not be looked at, so nothing was saved: {w}"),
            )))
        }
        Came::Data(_) => Err(untold()),
    }
}

/// What the list says of the file X and Drive: what it can be saved as (nothing where it cannot be: CAN, as
/// `MatterFiles::can_save` tells it, and whether it is THERE), a page of HTML that no browser here can print with a
/// word on that; its VERSION, which a press gives back (`of`), and without which there is nothing to press; how a copy
/// stands that is on its way or of which there is something to say (JOB); and the last one that was made (SAVED), and
/// whether that is of another text than the file has now (`MatterFiles::older`).
pub(super) fn json_of(
    x: &Item,
    can: (bool, bool),
    there: bool,
    job: Option<&Job>,
    saved: Option<(&Saved, bool)>,
    version: Option<&str>,
) -> Value {
    let forms = if can.0 && there && version.is_some() {
        forms(&x.file, can.1)
    } else {
        vec![]
    };
    let plain = !can.1 && !forms.is_empty() && matches!(&*ending(&x.file), "html" | "htm");
    let forms: Vec<&str> = forms.into_iter().map(Form::word).collect();
    let mut v = json!({"forms": forms});
    if let Some(of) = version.filter(|_| !forms.is_empty()) {
        v["of"] = json!(of);
    }
    if plain {
        v["unprinted"] = json!(true);
    }
    if let Some(j) = job {
        v["job"] = json!({"stand": j.stand.word(), "form": j.form.word(), "of": j.of, "id": j.id});
        match &j.stand {
            Stand::Failed(n) => v["job"]["msg"] = json!(super::said(n)),
            Stand::Unsure(n, open) | Stand::Also(n, open) => {
                v["job"]["msg"] = json!(super::said(n));
                v["job"]["open"] = json!(open);
            }
            Stand::Unlinked(l) => v["job"]["link"] = json!(l.word()),
            Stand::Asks(who, names) => {
                v["job"]["who"] = who.json();
                v["job"]["who"]["names"] = json!(names);
            }
            _ => {}
        }
    }
    if let Some((s, old)) = saved {
        v["copy"] = json!({"at": s.at, "form": s.form.word(), "name": s.name, "link": s.link,
                           "folder": folder_link(&s.within), "who": s.who.map(Who::json), "old": old});
    }
    v
}

impl MatterFiles {
    pub(super) fn jobs(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stand(&self, item: &str, stand: Stand) {
        if let Some(j) = self.jobs().get_mut(item) {
            j.stand = stand;
        }
    }

    /// Whether the copy S was made of another text than the file X holds now, at the version V. Another version need not
    /// be another text (its rights were changed; it was written anew as it was), so it is read then, once for each
    /// version. One that cannot be read is not known to be the same.
    pub(super) fn older(&self, m: &Found, x: &Item, s: &Saved, v: &str) -> bool {
        if s.of == v {
            return false;
        }
        let sums = || self.sums.lock().unwrap_or_else(|e| e.into_inner());
        let known = sums().get(&x.id).filter(|(at, _)| at == v).cloned();
        let sum = known.map(|(_, sum)| sum).or_else(|| {
            let (_, of, bytes) = self.read_item(m, &x.id).ok()??;
            let sum = sum_of(&bytes.ok()?);
            sums().insert(x.id.clone(), (of, sum.clone()));
            Some(sum)
        });
        sum != Some(s.sum.clone())
    }

    /// What can be saved of the files of a list, asked once for all of them: whether Claude Code is here, and whether
    /// a page can be printed.
    pub(super) fn can_save(&self) -> (bool, bool) {
        (self.out.claude(), self.out.browser().is_some())
    }

    /// `file_drive`, `{"item", "as": what it is saved as (none: its best form), "of": the version of the file the
    /// person has before them (without it nothing is saved), "agreed": whom they agreed to let see it, where the press
    /// is their yes to a question}`: a copy is on its way. With `"off": ID`: what there was to say of the copy ID has
    /// been read, or the question about it is answered with no. (Of that one only: a page that shows an older one yet
    /// knows nothing of what there is to say now.)
    pub(super) fn act_drive(
        &self,
        m: &Found,
        item: &str,
        b: &Obj,
    ) -> anyhow::Result<Result<Value, No>> {
        let done = || Ok(Ok(json!({"msg": ""})));
        if let Some(off) = b.get("off") {
            let mut jobs = self.jobs();
            if jobs
                .get(item)
                .is_some_and(|j| *off == j.id && !j.stand.under_way())
            {
                jobs.remove(item);
            }
            return done();
        }
        if paths::dry() {
            return Ok(Err(no(
                "（试用）这里不会真的存到 Drive",
                "(trial) nothing is really saved to Drive here",
            )));
        }
        let can = self.can_save();
        if !can.0 {
            return Ok(Err(no(
                "这台机器上没有找到 Claude Code：存到 Drive 要经过它的连接",
                "Claude Code was not found on this machine: a copy goes to Drive through its connection",
            )));
        }
        let Some((x, of, bytes)) = self.read_item(m, item)? else {
            return Ok(Err(no("没有这个文件了", "This file is no longer there")));
        };
        let bytes = match bytes {
            Ok(b) if b.is_empty() => {
                return Ok(Err(no(
                    "这个文件是空的，Drive 的连接器不收",
                    "This file is empty, and Drive’s connector does not take one",
                )));
            }
            Ok(b) => b,
            Err(folder::Fault::Gone) => {
                return Ok(Err(no("这个文件读不到了", "This file cannot be read")));
            }
            Err(folder::Fault::TooLarge) => {
                return Ok(Err(no("这个文件太大了", "This file is too large")));
            }
        };
        let can = forms(&x.file, can.1);
        let form = match text_of(b.get("as")).as_str() {
            "" => Some(can[0]),
            word => Form::of(word).filter(|f| can.contains(f)),
        };
        let Some(form) = form else {
            return Ok(Err(no(
                "这个文件不能存成这种格式",
                "This file cannot be saved in that form",
            )));
        };
        // (said before anything is sent. A print has a size of its own)
        if form != Form::Pdf && bytes.len() > MOST {
            return Ok(Err(too_large(bytes.len(), false)));
        }
        let (shown, word) = (text_of(b.get("of")), text_of(b.get("agreed")));
        let agreed;
        {
            let mut jobs = self.jobs();
            if jobs.get(&x.id).is_some_and(|j| j.stand.under_way()) {
                return done();
            }
            if shown != of || of.is_empty() {
                // (what was asked or told of the one before is over with it; not what there is to say of one that was
                // sent, nor anything of the file as it is now)
                let over = |j: &&Job| {
                    j.of != of && !matches!(j.stand, Stand::Unsure(..) | Stand::Also(..))
                };
                if jobs.get(&x.id).filter(over).is_some() {
                    jobs.remove(&x.id);
                }
                return Ok(Err(no(
                    "这个文件刚换过一版，所以没有存：看一眼现在的，再存",
                    "This file has just changed, so nothing was saved: look at it as it is now, then save it",
                )));
            }
            // (their yes is about what they were asked: this version of the file, in this form, and these people. What
            // they said of others, or of these another time, does not stand in for it)
            let asked = jobs.get(&x.id).is_some_and(|j| {
                matches!(&j.stand, Stand::Asks(who, _) if who.key() == word)
                    && (j.form, &j.of) == (form, &of)
            });
            agreed = match word.as_str() {
                "" => None,
                _ if asked => Some(word),
                _ => Some(String::new()),
            };
            if jobs.values().filter(|j| j.stand.under_way()).count() >= WAITING {
                return Ok(Err(no(
                    format!("前面还有 {WAITING} 份在存，等一下再存"),
                    format!("{WAITING} copies are on their way already: try again shortly"),
                )));
            }
            let job = Job {
                id: new_undo(),
                form,
                of: of.clone(),
                stand: Stand::Waits,
            };
            jobs.insert(x.id.clone(), job);
        }
        let order = Order {
            form,
            of,
            bytes,
            agreed,
        };
        let (me, m) = (self.clone(), m.clone());
        std::thread::spawn(move || me.copy(&m, &x, order));
        done()
    }

    /// The copy of the file X made, beside the request: one after another (two at once would each make the folders),
    /// each with a folder of its own on this machine that goes with it.
    fn copy(&self, m: &Found, x: &Item, order: Order) {
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        // (what one left that was broken off goes with the next)
        let all = paths::cache().join("drive");
        let _ = std::fs::remove_dir_all(&all);
        let dir = all.join(new_undo());
        let did = catch_unwind(AssertUnwindSafe(|| self.save(m, x, order, &dir)));
        let _ = std::fs::remove_dir_all(&all);
        match did {
            Ok(Ok(())) => {
                self.jobs().remove(&x.id);
            }
            Ok(Err(stand)) => self.stand(&x.id, stand),
            Err(_) => self.stand(&x.id, broke(anyhow::anyhow!("panic"))),
        }
    }

    fn save(&self, m: &Found, x: &Item, order: Order, dir: &Path) -> Result<(), Stand> {
        let (form, sum) = (order.form, sum_of(&order.bytes));
        let at = |s: Stand| self.stand(&x.id, s);
        // (as the system names it: Claude Code takes a file only from within the folder it runs in)
        let own = |name: &str| -> Result<_, Stand> {
            let d = dir.join(name);
            py::makedirs(&d, 0o700).map_err(broke)?;
            std::fs::canonicalize(&d).map_err(broke)
        };
        let google = form == Form::Google;
        let (bytes, end, (kind, makes)) = if form == Form::Pdf {
            at(Stand::Prints);
            let Some(browser) = self.out.browser() else {
                return Err(Stand::Failed(no(
                    "没有打成 PDF：这台机器上没有能打印的浏览器（Chrome）",
                    "It was not printed as a PDF: there is no browser here that prints (Chrome)",
                )));
            };
            let pdf = self
                .out
                .print(&browser, &x.name, &order.bytes, &own("print")?)
                .map_err(Stand::Failed)?;
            (pdf, "pdf".to_string(), ("application/pdf", ""))
        } else {
            (order.bytes, ending(&x.file), sent(&x.file))
        };
        if bytes.len() > MOST {
            return Err(Stand::Failed(too_large(bytes.len(), form == Form::Pdf)));
        }
        let run = own("run")?;
        let (to, who) = self.place(m, order.agreed.as_deref(), &run, &at)?;
        at(Stand::Sends);
        let file = run.join(format!(
            "copy.{}",
            if end.is_empty() { "bin" } else { &end }
        ));
        std::fs::write(&file, &bytes).map_err(broke)?;
        let last = self
            .book
            .read(|c| Ok(saved_of(c, &m.family)?.remove(&x.id)))
            .map_err(broke)?;
        let name = copy_name(
            &x.name,
            if google { "" } else { &end },
            last.as_ref().map(|s| s.name.as_str()),
            self.now(),
        );
        let mut input = json!({"title": name, "parentId": to, "contentMimeType": kind,
                               "base64Content": format!("sha256:{}:{}", sum_of(&bytes), file.display())});
        if !google {
            input["disableConversionToGoogleType"] = json!(true);
        }
        let due = Due {
            title: &name,
            within: Some(&to),
            what: What::File {
                kind,
                bytes: bytes.len(),
                google: if google { makes } else { "" },
            },
        };
        let sent = self.make(Call { tool: MAKES, input }, &due, &run);
        let ((_, link, its), more) = sent.map_err(|n| match n.stand {
            Stand::Failed(why) if n.maybe => Stand::Unsure(
                no(
                    format!(
                        "{}，说不准存进去没有：先打开 Drive 里的文件夹看一眼，没有的话再存一次。",
                        why.0
                    ),
                    format!(
                        "{}, and it is not known whether it was saved: look in the folder in Drive first, and save it again if it is not there.",
                        why.1
                    ),
                ),
                folder_link(&to),
            ),
            stand => stand,
        })?;
        // (a document it did not make of it is the file as it is)
        let own = its.starts_with(GOOGLE);
        let saved = Saved {
            item: x.id.clone(),
            at: self.now(),
            form: if google && !own { Form::Raw } else { form },
            name,
            link,
            who: Some(who),
            of: order.of,
            sum,
            within: to,
        };
        if let Err(e) = self.book.tx(|c| put_saved(c, &saved)) {
            return Err(Stand::Also(
                no(
                    format!(
                        "已经存到 Drive 了，但这边没记下来（{e:#}）：要用的话，现在打开它，或者复制链接。"
                    ),
                    format!(
                        "It is saved to Drive, but that could not be written down here ({e:#}): open it now or copy its link if you need it."
                    ),
                ),
                saved.link,
            ));
        }
        let mut also = vec![];
        if more {
            also.push(no(
                "Claude 可能多存了一份：打开文件夹看看，多出来的可以删掉",
                "Claude may have saved it twice: look in the folder, and delete the one too many",
            ));
        }
        // (also of one that was made before the person was asked something, and is said only now)
        let spare: Vec<String> = {
            let mut all = self.spare.lock().unwrap_or_else(|e| e.into_inner());
            let mine = all.extract_if(.., |(of, _)| m.family.contains(of));
            mine.map(|(_, name)| name).collect()
        };
        also.extend(spare.iter().map(|name| {
            no(
                format!(
                    "Drive 里可能多了一个空的文件夹「{name}」：这一份不在那里面，可以把它删掉"
                ),
                format!(
                    "an empty folder “{name}” may have been left in Drive: this copy is not in it, and you can delete it"
                ),
            )
        }));
        if also.is_empty() {
            return Ok(());
        }
        let (zh, en): (Vec<String>, Vec<String>) = also.into_iter().unzip();
        Err(Stand::Also(
            no(
                format!("存好了，不过 {}。", zh.join("；")),
                format!("It is saved, but {}.", en.join("; and ")),
            ),
            folder_link(&saved.within),
        ))
    }

    /// The one thing that is DUE, made by CALL (`made`); and whether another may have been made beside it.
    fn make(
        &self,
        call: Call,
        due: &Due,
        run: &Path,
    ) -> Result<((String, String, String), bool), Not> {
        let (came, more) = self.carry(&[call], run)?;
        match made(&came[0], due) {
            Ok(it) => Ok((it, more)),
            // (refused, or not known; and what was done beside it may be that very thing)
            Err(n) => Err(Not {
                maybe: n.maybe || more,
                ..n
            }),
        }
    }

    /// How FOLDERS stand now, each asked after in one run (`stands`); and whether the folder ABOVE is gone or lies in the
    /// trash, as far as that is told.
    fn seen_now(
        &self,
        folders: &[&str],
        above: Option<&str>,
        run: &Path,
    ) -> Result<(Vec<Option<Seen>>, bool), Stand> {
        let meta = |id: &str| Call {
            tool: "get_file_metadata",
            input: json!({"fileId": id, "excludeContentSnippets": true}),
        };
        let who = |id: &str| Call {
            tool: "get_file_permissions",
            input: json!({"fileId": id}),
        };
        let two = folders.iter().flat_map(|id| [meta(id), who(id)]);
        let calls: Vec<Call> = two.chain(above.map(meta)).collect();
        let (came, _) = self.carry(&calls, run).map_err(|n| n.stand)?;
        let (two, above) = came.split_at(folders.len() * 2);
        let gone = match above.first() {
            Some(Came::Data(v)) => v["trashed"] == true,
            Some(Came::Refused(w)) => is_gone(w),
            _ => false,
        };
        let all: Result<_, _> = two.chunks(2).map(stands).collect();
        Ok((all?, gone))
    }

    /// The folder in Drive that the copies of the matter M lie in, made where there is none (any more), and who can see
    /// what is put there: asked in every case, and only where that is the person alone, or those they agreed to, is
    /// there a place. Those are the ones AGREED names where the press was their yes to a question, and nobody else;
    /// for any other press those of the last time.
    fn place(
        &self,
        m: &Found,
        agreed: Option<&str>,
        run: &Path,
        at: &dyn Fn(Stand),
    ) -> Result<(String, Who), Stand> {
        let (top, own) = self
            .book
            .read(|c| Ok((kept_of(c, &[String::new()])?, kept_of(c, &m.family)?)))
            .map_err(broke)?;
        let known: Vec<String> = top.iter().chain(&own).map(|k| k.id.clone()).collect();
        // (the matter's own may lie elsewhere than in the one at the top: that other folder is asked after as well)
        let other = |w: &String| !w.is_empty() && !known.contains(w);
        let mut above = own.as_ref().map(|k| k.within.clone()).filter(other);
        let (mut now, mut gone) = (vec![], false);
        if !known.is_empty() {
            at(Stand::Looks);
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            (now, gone) = self.seen_now(&known, above.as_deref(), run)?;
        }
        // (an answer for each that is known, in this order)
        let mut now = now.into_iter();
        let was = top.as_ref().map(|k| k.id.clone());
        let top = top.and_then(|k| Some((k, now.next()??)));
        let lost = was.filter(|_| top.is_none());
        let own = own.and_then(|k| Some((k, now.next()??)));
        // (put there since it was last looked at)
        let parent = own.as_ref().map(|(_, s)| s.parent.clone()).filter(other);
        if parent.is_some() && parent != above {
            (_, gone) = self.seen_now(&[], parent.as_deref(), run)?;
            above = parent;
        }
        // (a folder is told to be in the trash some seconds after the one it lies in was put there. So one that lies in
        // the folder at the top, or does not say where it lies, is gone with that at once. Wherever else it lies, there
        // or in the folder of before that the person took out of the trash again, it is the one, as long as that folder
        // is there)
        let own = own.filter(|(_, s)| {
            let within = |top: &String| s.parent.is_empty() || s.parent == *top;
            let with_it = gone && above.as_ref() == Some(&s.parent);
            !(with_it || lost.as_ref().is_some_and(within))
        });
        // (whom the person agreed to is what is kept of the folder; nobody, where they are alone)
        let asked = |s: &Seen, before: &str| match s.who.key() {
            _ if s.who.alone() => Ok(String::new()),
            key if key == agreed.unwrap_or(before) => Ok(key),
            _ => Err(Stand::Asks(s.who, s.names.clone())),
        };
        let put = |k: &Kept| self.book.tx(|c| put_kept(c, k)).map_err(broke);
        let make = |matter: &str, name: &str, within: Option<&str>| {
            let mut input = json!({"title": name, "contentMimeType": FOLDER});
            if let Some(p) = within {
                input["parentId"] = json!(p);
            }
            let due = Due {
                title: name,
                within,
                what: What::Folder,
            };
            let ((id, ..), more) = self
                .make(Call { tool: MAKES, input }, &due, run)
                .map_err(|n| match n.stand {
                    Stand::Failed(why) if n.maybe => Stand::Failed(no(
                        format!("{}，所以没有存：Drive 里可能多了一个空的文件夹「{name}」，可以删掉。再试一次", why.0),
                        format!("{}, so nothing was saved: an empty folder “{name}” may have been left in Drive, which you can delete. Try again", why.1),
                    )),
                    stand => stand,
                })?;
            if more {
                tracing::warn!("files: a folder for Drive may have been made twice");
                let mut spare = self.spare.lock().unwrap_or_else(|e| e.into_inner());
                spare.push((m.id.clone(), name.to_string()));
            }
            let k = Kept {
                matter: matter.to_string(),
                id,
                agreed: String::new(),
                within: within.unwrap_or_default().to_string(),
            };
            put(&k)?;
            Ok::<Kept, Stand>(k)
        };
        let (mut own, seen) = match own {
            Some(it) => it,
            None => {
                // (asked before it is made: its name says what the matter is)
                if let Some((_, s)) = &top {
                    asked(s, "")?;
                }
                at(Stand::Makes);
                let top = match top {
                    Some((k, _)) => k,
                    None => make("", TOP, None)?,
                };
                let own = make(&m.id, &py::squash(py::head(&m.title, 80)), Some(&top.id))?;
                at(Stand::Looks);
                let (mut seen, _) = self.seen_now(&[&own.id], None, run)?;
                let seen = seen.pop().flatten();
                (own, seen.ok_or_else(untold)?)
            }
        };
        // (others see it than those they agreed to before: that word is over once they are asked about these, also
        // where it is the ones before again by the time they answer)
        let word = asked(&seen, &own.agreed);
        let agreed = match &word {
            Ok(key) => key.clone(),
            Err(_) if seen.who.key() == own.agreed => own.agreed.clone(),
            Err(_) => String::new(),
        };
        if own.agreed != agreed || own.within != seen.parent {
            (own.agreed, own.within) = (agreed, seen.parent);
            put(&own)?;
        }
        word?;
        Ok((own.id, seen.who))
    }

    /// CALLS carried out in the folder RUN: what each came to, and whether something may have been made beside that
    /// (`Ran::loose`). A model that made no call at all did nothing, and is asked once more: nothing else is ever done
    /// a second time, for nobody knows then what was done the first.
    fn carry(&self, calls: &[Call], run: &Path) -> Result<(Vec<Came>, bool), Not> {
        let failed = |e: &str, maybe: bool| {
            let e = py::head(e, 200);
            let stand = Stand::Failed(no(
                format!("Claude Code 没有做成：{e}"),
                format!("Claude Code did not do it: {e}"),
            ));
            Not { stand, maybe }
        };
        let go = || match self.out.calls(calls, run) {
            Ok(lines) => Ok(connector::read(&lines, calls)),
            // (stopped on its way: what it had said by then is not told)
            Err(e) if e.to_string().starts_with("took longer") => Err(Not {
                stand: Stand::Failed(no(
                    "Claude Code 等了两分钟也没有做完",
                    "Claude Code was not done after two minutes",
                )),
                maybe: calls.iter().any(|c| c.tool == MAKES),
            }),
            Err(e) => Err(failed(&format!("{e:#}"), false)),
        };
        let mut ran = go()?;
        if ran.made.is_empty() && ran.link == Link::On && ran.broke.is_empty() {
            ran = go()?;
        }
        let more = ran.loose();
        let others = ran.made.iter().filter(|m| m.of.is_none());
        let others: Vec<&str> = others.map(|m| m.tool.as_str()).collect();
        if !others.is_empty() {
            let others = others.join(", ");
            tracing::warn!("files: a run for Drive made calls it was not asked for: {others}");
        }
        let all: Option<Vec<Came>> = (0..calls.len()).map(|i| ran.came(i).cloned()).collect();
        match all {
            Some(all) => Ok((all, more)),
            None if !ran.broke.is_empty() => Err(failed(&ran.broke, more)),
            None if ran.link != Link::On && !more => Err(Not {
                stand: Stand::Unlinked(ran.link),
                maybe: false,
            }),
            None if more => Err(Not {
                stand: Stand::Failed(no("没有收到 Drive 的回执", "No answer of Drive’s came")),
                maybe: true,
            }),
            None => Err(Not {
                stand: Stand::Failed(no(
                    "Claude 没有照着做，所以没有存成：再试一次",
                    "Claude did not do as it was told, so nothing was saved: try again",
                )),
                maybe: false,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_file_has_its_forms_the_best_first() {
        use Form::{Google, Pdf, Raw};
        for (file, prints, want) in [
            ("a.html", true, &[Pdf, Raw, Google][..]),
            ("a.HTM", true, &[Pdf, Raw, Google]),
            ("a.html", false, &[Raw, Google]),
            ("a.md", true, &[Google, Raw]),
            ("a.csv", true, &[Raw, Google]),
            ("a.xlsx", true, &[Raw, Google]),
            ("a.docx", true, &[Raw, Google]),
            ("a.pdf", true, &[Raw]),
            ("a.png", true, &[Raw]),
            ("a.py", true, &[Raw]),
            ("a", true, &[Raw]),
            (".env", true, &[Raw]),
        ] {
            assert_eq!(forms(file, prints), want, "{file}");
        }
        assert_eq!(sent("a.py").0, "text/plain");
        assert_eq!(sent("a.bin").0, "application/octet-stream");
        assert_eq!(sent("a.TSV"), ("text/tab-separated-values", "spreadsheet"));
        for (file, want) in [
            ("a.tar.GZ", "gz"),
            ("a", ""),
            ("a.", ""),
            ("a.b c", ""),
            ("a.../x", ""),
            ("a.abcdefghijk", ""),
        ] {
            assert_eq!(ending(file), want, "{file}");
        }
    }

    #[test]
    fn a_second_copy_is_told_from_the_first_by_the_day_and_then_by_the_time() {
        let now = 1_766_625_600.0; // (some moment of a day)
        let (day, time) = (
            py::day_text(now, false),
            py::day_text(now, true).replace(':', "."),
        );
        assert_eq!(copy_name("周报", "pdf", None, now), "周报.pdf");
        assert_eq!(copy_name("周报", "", None, now), "周报");
        assert_eq!(copy_name("周报.PDF", "pdf", None, now), "周报.pdf");
        assert_eq!(copy_name("v1.2", "pdf", None, now), "v1.2.pdf");
        assert_eq!(copy_name(".pdf", "pdf", None, now), ".pdf.pdf");
        let second = copy_name("周报", "pdf", Some("周报.pdf"), now);
        assert_eq!(second, format!("周报 {day}.pdf"));
        let third = copy_name("周报", "pdf", Some(&second), now);
        assert_eq!(third, format!("周报 {time}.pdf"));
        assert!(!third.contains(':') && third != second, "{third}");
    }

    #[test]
    fn who_can_see_a_folder_is_counted_and_others_in_their_place_are_told_from_them() {
        let owner = json!({"id": "1", "role": "owner", "type": "user", "displayName": "Person"});
        let told = |more: &[Value]| {
            let all: Vec<&Value> = [&owner].into_iter().chain(more).collect();
            Who::of(&json!({"permissions": all})).unwrap()
        };
        let of = |more: &[Value]| told(more).0;
        let one = |id: &str, kind: &str| json!({"id": id, "role": "reader", "type": kind});
        let alone = of(&[]);
        assert!(alone.alone());
        assert_eq!(alone.key(), "0");
        let two = of(&[one("2", "user"), one("3", "group")]);
        // (a group is said to be one: how many are in it nobody tells)
        assert_eq!(
            (two.people, two.groups, two.domain, two.all, two.alone()),
            (1, 1, false, false, false)
        );
        assert!(two.key().starts_with("1g1-"), "{}", two.key());
        assert!(!of(&[one("3", "group")]).alone());
        assert_eq!(two, of(&[one("3", "group"), one("2", "user")]));
        assert_ne!(two.key(), of(&[one("2", "user"), one("4", "user")]).key());
        let all = of(&[one("5", "domain"), one("6", "anyone")]);
        assert_eq!((all.people, all.domain, all.all), (0, true, true));
        assert!(all.key().starts_with("0da-"), "{}", all.key());
        let every = of(&[
            one("2", "user"),
            one("3", "group"),
            one("5", "domain"),
            one("6", "anyone"),
        ]);
        assert!(every.key().starts_with("1g1da-"), "{}", every.key());
        for who in [alone, two, all, every, of(&[one("6", "anyone")])] {
            assert_eq!(Who::from_key(&who.key()), Some(who));
        }
        // (what is no key is not nobody)
        for odd in [
            "",
            "x",
            "-",
            "0-",
            "1",
            "3-zz",
            "3-1",
            "1g-1c0de5aa",
            "1g0-1c0de5aa",
            "1ad-1c0de5aa",
            "99999999999999999999-1c0de5aa",
        ] {
            assert_eq!(Who::from_key(odd), None, "{odd}");
        }
        // (by the names they go by, else their addresses; the owner's is not among them, nor one of all the world)
        let named =
            |id: &str, k: &str, v: &str| json!({"id": id, "role": "reader", "type": "user", k: v});
        assert_eq!(
            told(&[
                named("2", "displayName", " Lee\n B "),
                named("3", "emailAddress", "b@example.invalid"),
                one("4", "user"),
                json!({"id": "6", "role": "reader", "type": "anyone", "displayName": "x"}),
            ])
            .1,
            ["Lee B", "b@example.invalid"]
        );
        let many: Vec<Value> = (0..9)
            .map(|n| named(&n.to_string(), "displayName", &format!("N{n}")))
            .collect();
        assert_eq!(told(&many).1.len(), NAMES);
        // (nothing told of it is not nobody)
        for untold in [
            json!({}),
            json!({"permissions": []}),
            json!({"permissions": "none"}),
        ] {
            assert_eq!(Who::of(&untold), None);
        }
    }

    #[test]
    fn a_link_is_google_s_own_and_does_not_carry_the_account() {
        let of = |u: &str| link_of(&json!({"viewUrl": u}), "a1");
        assert_eq!(
            of("https://docs.google.com/document/d/a1/edit?usp=drivesdk&ouid=123#x").as_deref(),
            Some("https://docs.google.com/document/d/a1/edit")
        );
        // (one that does not name the thing before its `?` is none to come back to it by)
        for bare in [
            "https://drive.google.com/open?id=a1&ouid=123",
            "https://drive.google.com/",
            "https://drive.google.com/file/d/other/view",
        ] {
            assert_eq!(
                of(bare).as_deref(),
                Some("https://drive.google.com/open?id=a1"),
                "{bare}"
            );
        }
        for no in [
            "http://drive.google.com/x",
            "https://drive.google.com.example.invalid/x",
            "https://example.invalid/drive.google.com/",
            "https://user@drive.google.com/x",
            "https://drive.google.com/a b",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(of(no), None, "{no}");
        }
        assert!(
            is_id("1AbC_-9xyz") && !is_id("short") && !is_id("a/b/c/d/e/f") && !is_id("abcdefg\"h")
        );
    }

    /// The answers are those of real runs: a file's type comes back as it was sent, with the number of its bytes.
    #[test]
    fn what_was_made_is_the_thing_that_was_due_by_drive_s_own_answer() {
        let file = |kind, bytes, google| Due {
            title: "周报.pdf",
            within: Some("folder-01"),
            what: What::File {
                kind,
                bytes,
                google,
            },
        };
        let good = json!({"id": "made-0001", "viewUrl": "https://drive.google.com/file/d/made-0001/view?x=1",
                          "parentId": "folder-01", "title": "周报.pdf", "mimeType": "application/pdf",
                          "fileSize": "7", "trashed": false});
        let with = |k: &str, v: Value| {
            let mut x = good.clone();
            x[k] = v;
            x
        };
        let pdf = file("application/pdf", 7, "");
        for v in [good.clone(), with("fileSize", json!(7))] {
            let Ok((id, link, kind)) = made(&Came::Data(v.clone()), &pdf) else {
                panic!("not taken: {v}");
            };
            assert_eq!(
                (&*id, &*link, &*kind),
                (
                    "made-0001",
                    "https://drive.google.com/file/d/made-0001/view",
                    "application/pdf"
                )
            );
        }
        // (an answer about something else, or one that does not say, tells nothing: it may be there or not)
        for (k, v) in [
            ("id", json!("a b")),
            ("viewUrl", json!("https://example.invalid/")),
            ("parentId", json!("folder-02")),
            ("parentId", Value::Null),
            ("title", json!("周报")),
            ("title", Value::Null),
            ("mimeType", json!(FOLDER)),
            ("mimeType", json!("image/png")),
            ("mimeType", json!("application/vnd.google-apps.document")),
            ("mimeType", Value::Null),
            ("fileSize", json!("8")),
            ("fileSize", Value::Null),
            ("trashed", json!(true)),
            ("trashed", Value::Null),
        ] {
            let Err(n) = made(&Came::Data(with(k, v.clone())), &pdf) else {
                panic!("{k} {v} taken");
            };
            assert!(n.maybe && matches!(n.stand, Stand::Failed(_)), "{k} {v}");
        }
        // (one of no known type is named by what is in it; one that Google makes its own is that, of whatever size, or
        // the file as it was sent where it made nothing of it)
        let is = |due: &Due, kind: &str, size: &str| {
            let mut v = with("mimeType", json!(kind));
            v["fileSize"] = json!(size);
            due.is(&v)
        };
        let any = file(ANY, 7, "");
        assert!(is(&any, ANY, "7") && is(&any, "image/png", "7"));
        assert!(!is(&any, "image/png", "8") && !is(&any, FOLDER, "7") && !is(&any, "", "7"));
        let sheet = file("text/csv", 7, "spreadsheet");
        let google = |x: &str| format!("{GOOGLE}{x}");
        assert!(is(&sheet, &google("spreadsheet"), "1024") && is(&sheet, "text/csv", "7"));
        for (kind, size) in [
            (&*google("document"), "1"),
            (FOLDER, "7"),
            ("text/csv", "8"),
            ("text/plain", "7"),
        ] {
            assert!(!is(&sheet, kind, size), "{kind} {size}");
        }
        // (a folder is one, and lies wherever Drive puts it when it is made in none)
        let folder = Due {
            title: "Sturnus",
            within: None,
            what: What::Folder,
        };
        let v = json!({"id": "made-0002", "title": "Sturnus", "mimeType": FOLDER, "parentId": "root-0001",
                       "trashed": false, "viewUrl": "https://drive.google.com/drive/folders/made-0002"});
        assert!(made(&Came::Data(v.clone()), &folder).is_ok());
        assert!(made(&Came::Data(v), &pdf).is_err());
        // (refused, in words that say so; and words that leave it open)
        for (came, maybe, says) in [
            (
                Came::Refused("Entity not found.".into()),
                false,
                "Drive 没有收：Entity not found.",
            ),
            (
                Came::Words("Request timed out".into()),
                true,
                "只收到一句「Request timed out」",
            ),
        ] {
            let Err(n) = made(&came, &folder) else {
                panic!("{came:?} taken");
            };
            let Stand::Failed(no) = n.stand else {
                panic!("{:?}", n.stand);
            };
            assert_eq!((n.maybe, &*no.0), (maybe, says));
        }
    }
}
