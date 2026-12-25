//! A matter's pages and files (`docs/design/briefs/42-matter-files.md`): one list for each matter, 「页面和文件」. A
//! page is what the matters' record keeps already (`amail show`, or the person's own): it is read from there and
//! changed only through the record's own functions. A file is new: something a session made for the person to read,
//! handed in with `amail file`, or something the person puts there from the page.
//!
//! A file is either **kept** (the deck holds a copy, in the folder `files/` beside the sessions' record, under the
//! item's id and nothing else) or **of the folder** (a file of the matter's own folder, listed where it is and read
//! where it is at the moment it is asked for, never copied, moved, written or deleted). What pages lack in their own
//! table (a line on it, a pin) is kept in this part's (`store`).
//!
//! The part (`api::FILES`) answers the page (`GET /api/files`, `GET /api/file`, `POST /api/file`), takes the person's
//! actions on an item from `matters` (`api::Files::file_act`, sent with the action `matter`), and takes in what
//! sessions leave in the mail home from `mind`'s look (`api::Files::handed`). Its loop puts away what was removed
//! more than ten minutes ago. The overview counts each matter's pages and files with `store::kept_all`. A file can be
//! saved to the person's Drive (`drive`).

pub mod connector;
pub mod drive;
pub mod folder;
pub mod print;
pub mod routes;
pub mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use sturnus_base::{py, tx};
use sturnus_matters::Matters;
use sturnus_store::Book;

use crate::api;

pub use routes::{Parts, plugin};
pub use store::{Gone, Item, kept_all};

/// What a matter may hold: so many files, so many bytes a file, so many bytes of copies. A test sets them low
/// (`Parts::limits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub files: usize,
    pub file_bytes: u64,
    pub bytes: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            files: FILES_MOST,
            file_bytes: FILE_BYTES,
            bytes: MATTER_BYTES,
        }
    }
}

/// Files a matter holds at most.
pub const FILES_MOST: usize = 60;
/// Bytes of one file at most: what is handed in, put here, or read from a matter's folder.
pub const FILE_BYTES: u64 = 32 << 20;
/// Bytes of the copies one matter's files take at most (a file of the folder weighs nothing here).
pub const MATTER_BYTES: u64 = 512 << 20;
/// Characters of a name, and of the line on an item.
pub const NAME_MOST: usize = 40;
pub const NOTE_MOST: usize = 120;
/// Bytes of a file's own name.
pub const OWN_NAME_BYTES: usize = 255;
/// How long what was removed can be put back (seconds).
pub const UNDO_FOR: f64 = 600.0;
/// Hand-ins taken in at one look of `mind`'s; the rest wait for the next.
pub const HANDED_A_LOOK: usize = 2;
/// The most a hand-in's own file (its JSON) may be to be read.
pub const HANDED_JSON_BYTES: u64 = 8192;
/// A copy in the mail home with no hand-in that names it is taken away after this long (seconds); so is anything
/// else left there that is no hand-in.
pub const LONE_FOR: f64 = 3600.0;

/// A refusal in both languages: (zh, en).
pub type No = (String, String);

pub(crate) fn no(zh: impl Into<String>, en: impl Into<String>) -> No {
    (zh.into(), en.into())
}

/// A refusal in the language of the one who asked.
pub(crate) fn said(n: &No) -> String {
    tx(&n.0, &n.1).to_string()
}

/// The matter's pages and files: the record, the matters it hangs on, the sessions that last (whose last words tie a
/// hand-in to a matter), the deck's clock, the limits, the folder of the copies, and the gate one change passes at a
/// time (the limits are counted and the change written under it).
#[derive(Clone)]
pub struct MatterFiles {
    pub book: Arc<Book>,
    pub matters: Arc<dyn api::Matters>,
    pub kept: Arc<dyn api::Kept>,
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub limits: Limits,
    /// `files/` beside the sessions' record: one copy a kept file, under the name its row has for it (`Item::copy`).
    pub copies: PathBuf,
    pub gate: Arc<Mutex<()>>,
    /// What a copy in Drive takes of this machine; nothing, until it is given (`saving`).
    pub out: Arc<dyn drive::Outside>,
    /// The copies on their way to Drive and the last ones that were not made, by the file's id; and their turn.
    pub jobs: Arc<Mutex<HashMap<String, drive::Job>>>,
    pub turn: Arc<Mutex<()>>,
    /// Folders of a matter's that may have been made in Drive once too often, (matter, name): until it is said.
    pub spare: Arc<Mutex<Vec<(String, String)>>>,
    /// What a file of a folder held at the last version of it that was read to be compared, by the file's id: that
    /// version, and the digest of its text.
    pub sums: Arc<Mutex<HashMap<String, (String, String)>>>,
}

impl MatterFiles {
    /// The part over its record, the matters, the sessions that last, a clock and the limits; its copies beside the
    /// record (the folder is made when the first copy is kept). Its tables are made where they are not yet.
    pub fn new(
        book: Arc<Book>,
        matters: Arc<dyn api::Matters>,
        kept: Arc<dyn api::Kept>,
        clock: Arc<dyn Fn() -> f64 + Send + Sync>,
        limits: Limits,
    ) -> anyhow::Result<MatterFiles> {
        store::make_tables(&book)?;
        let copies = PathBuf::from(py::pjoin(
            &py::dirname(&book.path.to_string_lossy()),
            "files",
        ));
        Ok(MatterFiles {
            book,
            matters,
            kept,
            clock,
            limits,
            copies,
            gate: Arc::default(),
            out: Arc::new(drive::Nothing),
            jobs: Arc::default(),
            turn: Arc::default(),
            spare: Arc::default(),
            sums: Arc::default(),
        })
    }

    /// The part with what a copy in Drive takes.
    pub fn saving(self, out: Arc<dyn drive::Outside>) -> MatterFiles {
        MatterFiles { out, ..self }
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    pub(crate) fn record(&self) -> Arc<Matters> {
        self.matters.record()
    }
}

/// Whether S is an item's id: `f-` and eight small hexadecimal digits.
pub fn is_item_id(s: &str) -> bool {
    s.len() == 10
        && s.starts_with("f-")
        && s[2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A new item's id, by chance (whether it is in use is the caller's to ask).
pub(crate) fn new_id() -> String {
    let mut b = [0u8; 4];
    getrandom::fill(&mut b).expect("the system gives random bytes");
    format!(
        "f-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    )
}

/// The key a removal is taken back by: sixteen hexadecimal digits, by chance.
pub(crate) fn new_undo() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("the system gives random bytes");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A line as it is kept: spaces however many as one, the ends trimmed; None for one with a character a line does not
/// hold (a line break, any other control character) or longer than MOST characters.
pub fn one_line(s: &str, most: usize) -> Option<String> {
    if s.chars().any(char::is_control) {
        return None;
    }
    let s = py::squash(s);
    (s.chars().count() <= most).then_some(s)
}

/// A file's own name as it is kept: at most 255 bytes, with no `/`, no NUL and no other control character; an empty
/// one is `file`. None for one that cannot be kept.
pub fn own_name(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("file".into());
    }
    (name.len() <= OWN_NAME_BYTES && !name.contains('/') && !name.chars().any(char::is_control))
        .then(|| name.to_string())
}

/// The name shown for a file of the own name FILE: that without its ending, cut to forty characters, spaces however
/// many as one; a name of nothing but its ending (`.env`) is the whole of it; an empty one is `file`.
pub fn shown_name(file: &str) -> String {
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !py::squash(stem).is_empty() => stem,
        _ => file,
    };
    let clean: String = stem
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s: String = py::squash(&clean).chars().take(NAME_MOST).collect();
    match py::squash(&s) {
        s if s.is_empty() => "file".into(),
        s => s,
    }
}

/// A file's type, decided once from its ending (`package::overview::ENDINGS`): `text`, `image`, `pdf`, `html`,
/// `sheet`, `doc`, `slides`, or `other`. A picture whose ending has no type of its own there (HEIC) is `other`: a
/// browser is not told it is a picture. Source, a log, settings and their like (`overview::reads_as_text`) are
/// `text`: what a session hands in to be read is often one of them.
pub fn type_of(file: &str) -> &'static str {
    match crate::package::overview::ending(file) {
        Some(("image", "")) => "other",
        Some((kind @ ("text" | "image" | "pdf" | "html" | "sheet" | "doc" | "slides"), _)) => kind,
        None if crate::package::overview::reads_as_text(file) => "text",
        _ => "other",
    }
}

/// The type a file of TYPE named FILE is sent as: its ending's for text, a table of plain text, a picture the table
/// names, a PDF; `application/octet-stream` for all else. Never a type a browser runs.
pub fn sent_as(kind: &str, file: &str) -> &'static str {
    let by_ending = crate::package::overview::ending(file)
        .map(|(_, sent)| sent)
        .unwrap_or("");
    match kind {
        "text" | "sheet" | "image" | "pdf" if !by_ending.is_empty() => by_ending,
        // (source, a log, settings: plain text whatever its ending names, a script among them)
        "text" if crate::package::overview::reads_as_text(file) => crate::package::overview::PLAIN,
        _ => "application/octet-stream",
    }
}

/// `s` as text, "" for anything else.
pub(crate) fn text_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_ending_and_sent_as_nothing_a_browser_runs() {
        for (file, kind, sent) in [
            ("周报.md", "text", "text/plain; charset=utf-8"),
            ("a.TXT", "text", "text/plain; charset=utf-8"),
            ("t.csv", "sheet", "text/plain; charset=utf-8"),
            ("t.tsv", "sheet", "text/plain; charset=utf-8"),
            ("t.xlsx", "sheet", "application/octet-stream"),
            ("p.png", "image", "image/png"),
            ("p.JPG", "image", "image/jpeg"),
            ("p.jpeg", "image", "image/jpeg"),
            ("p.gif", "image", "image/gif"),
            ("p.webp", "image", "image/webp"),
            ("p.svg", "image", "image/svg+xml"),
            ("p.heic", "other", "application/octet-stream"),
            ("r.pdf", "pdf", "application/pdf"),
            ("site.html", "html", "application/octet-stream"),
            ("site.htm", "html", "application/octet-stream"),
            ("x.xhtml", "other", "application/octet-stream"),
            ("d.docx", "doc", "application/octet-stream"),
            ("s.key", "slides", "application/octet-stream"),
            ("b.epub", "other", "application/octet-stream"),
            ("main.rs", "text", "text/plain; charset=utf-8"),
            ("build.LOG", "text", "text/plain; charset=utf-8"),
            ("data.json", "text", "text/plain; charset=utf-8"),
            ("app.js", "text", "text/plain; charset=utf-8"),
            ("look.css", "text", "text/plain; charset=utf-8"),
            ("page.xml", "text", "text/plain; charset=utf-8"),
            ("Makefile", "other", "application/octet-stream"),
            ("a.out", "other", "application/octet-stream"),
        ] {
            assert_eq!(
                (type_of(file), sent_as(type_of(file), file)),
                (kind, sent),
                "{file}"
            );
        }
    }

    #[test]
    fn names_are_kept_as_one_line_and_a_file_s_own_name_as_it_may_be() {
        assert_eq!(shown_name("weekly report.md"), "weekly report");
        assert_eq!(shown_name("a.tar.gz"), "a.tar");
        assert_eq!(shown_name(".env"), ".env");
        assert_eq!(shown_name(""), "file");
        assert_eq!(
            shown_name(&format!("{}.md", "长".repeat(50))),
            "长".repeat(40)
        );
        assert_eq!(own_name(""), Some("file".into()));
        assert_eq!(own_name("报告 v2.md"), Some("报告 v2.md".into()));
        for bad in ["a/b", "a\0b", "a\nb", "a\u{7f}b"] {
            assert_eq!(own_name(bad), None, "{bad:?}");
        }
        assert_eq!(own_name(&"x".repeat(256)), None);
        assert_eq!(one_line("  a   b ", 40), Some("a b".into()));
        assert_eq!(one_line("a\nb", 40), None);
        assert_eq!(one_line(&"x".repeat(41), 40), None);
        assert!(is_item_id("f-3fa9c2d1") && !is_item_id("f-3FA9C2D1") && !is_item_id("f-3fa9c2d"));
        assert!(!is_item_id("../f-3fa9c") && is_item_id(&new_id()));
        assert_eq!(new_undo().len(), 16);
    }
}
