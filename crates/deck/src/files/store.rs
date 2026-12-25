//! The record of a matter's files, in the sessions' record (tables beginning `mf_`), and the copies the deck keeps.
//!
//! - `mf_files`: a file of a matter, kept or of its folder: its id, its matter (one merged into another counts as
//!   that one's), the name shown and the line on it, the file's own name, its type, its size, where it is (`kept` or
//!   `folder`) and its path within the folder, when it was first given and last changed, who gave it (`you`, or a
//!   session's name) and as what (`given`: a giver who gives the same thing again replaces it), and its pin.
//! - `mf_marks`: what pages lack in their own table (`pages`, the matters' record's, which this part never writes):
//!   a line on a page and its pin, by the page's own row (its matter and its name).
//! - `mf_gone`: what was removed, for ten minutes: what it takes to put it back.
//! - `mf_drive`, `mf_drive_folders`: the copy last made of a file in the person's Drive, and the folders they lie in
//!   (`drive`).
//!
//! The copies lie in one folder beside the record (`MatterFiles::copies`), each under a name of the shape of an
//! item's id, which its row names (`copy`: a new file's is its own id; a file given again gets a new one, and the
//! row is pointed at it in the one write that changes the row), and nothing else: no name a person or a session gave
//! is ever part of a path. The folder is made `0700`, a copy `0600`; a copy is written beside its place under a
//! temporary name and renamed into it. Only plain files of that folder whose name is of that shape are ever deleted.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_matters::{Matters, Rows};
use sturnus_store::Book;

use super::{MatterFiles, UNDO_FOR, is_item_id, new_id};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS mf_files (id TEXT PRIMARY KEY, matter TEXT NOT NULL, name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '', file TEXT NOT NULL, type TEXT NOT NULL, size INTEGER NOT NULL,
    place TEXT NOT NULL, path TEXT NOT NULL DEFAULT '', made REAL NOT NULL, at REAL NOT NULL, by TEXT NOT NULL,
    given TEXT NOT NULL DEFAULT '', pin INTEGER NOT NULL DEFAULT 0, copy TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS mf_files_matter ON mf_files (matter);
CREATE TABLE IF NOT EXISTS mf_marks (matter TEXT NOT NULL, name TEXT NOT NULL, note TEXT NOT NULL DEFAULT '',
    pin INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (matter, name));
CREATE TABLE IF NOT EXISTS mf_gone (undo TEXT PRIMARY KEY, matter TEXT NOT NULL, kind TEXT NOT NULL,
    item TEXT NOT NULL, body TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS mf_drive (item TEXT PRIMARY KEY, at REAL NOT NULL, form TEXT NOT NULL, name TEXT NOT NULL,
    link TEXT NOT NULL, who TEXT NOT NULL, of TEXT NOT NULL, sum TEXT NOT NULL, within TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS mf_drive_folders (matter TEXT PRIMARY KEY, id TEXT NOT NULL, agreed TEXT NOT NULL,
    within TEXT NOT NULL);
";

/// The part's tables made in the record where they are not yet.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        Ok(())
    })
}

/// A file of a matter, as `mf_files` keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub matter: String,
    pub name: String,
    pub note: String,
    /// The file's own name, with its ending.
    pub file: String,
    pub kind: String,
    pub size: u64,
    /// `kept` or `folder`.
    pub place: String,
    /// Within the matter's folder, for a file of the folder.
    pub path: String,
    pub made: f64,
    pub at: f64,
    pub by: String,
    /// What its giver gave it as: `name:` and the name it gave, or `file:` and the file's own name, or `path:` and
    /// its path within the folder.
    pub given: String,
    pub pin: bool,
    /// The name of its copy in the folder of the copies (of the shape of an item's id), for a kept file: a new
    /// file's is its own id; given again, it has a new one, and the row is pointed at it in the one write that
    /// changes the row. '' for a file of a folder.
    pub copy: String,
}

impl Item {
    fn of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
        Ok(Item {
            id: r.get("id")?,
            matter: r.get("matter")?,
            name: r.get("name")?,
            note: r.get("note")?,
            file: r.get("file")?,
            kind: r.get("type")?,
            size: r.get::<_, i64>("size")?.max(0) as u64,
            place: r.get("place")?,
            path: r.get("path")?,
            made: r.get("made")?,
            at: r.get("at")?,
            by: r.get("by")?,
            given: r.get("given")?,
            pin: r.get::<_, i64>("pin")? != 0,
            copy: r.get("copy")?,
        })
    }

    /// As it is kept in `mf_gone`, to be put back.
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "matter": self.matter, "name": self.name, "note": self.note, "file": self.file,
               "type": self.kind, "size": self.size, "place": self.place, "path": self.path, "made": self.made,
               "at": self.at, "by": self.by, "given": self.given, "pin": self.pin, "copy": self.copy})
    }

    /// Back from what `to_json` wrote; None for what is not that.
    pub fn from_json(v: &Value) -> Option<Item> {
        let t = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        Some(Item {
            id: t("id").filter(|i| is_item_id(i))?,
            matter: t("matter")?,
            name: t("name")?,
            note: t("note")?,
            file: t("file")?,
            kind: t("type")?,
            size: v.get("size")?.as_u64()?,
            place: t("place").filter(|p| p == "kept" || p == "folder")?,
            path: t("path")?,
            made: v.get("made")?.as_f64()?,
            at: v.get("at")?.as_f64()?,
            by: t("by")?,
            given: t("given")?,
            pin: v.get("pin")?.as_bool()?,
            copy: t("copy").filter(|c| c.is_empty() || is_item_id(c))?,
        })
    }

    pub fn kept(&self) -> bool {
        self.place == "kept"
    }
}

/// A page of a matter as the matters' record keeps it (`pages`), with what this part keeps beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// The matter of its own row: the matter it was given to, which may since have been merged into another.
    pub matter: String,
    pub name: String,
    pub url: String,
    pub made: f64,
    pub at: f64,
    pub by: String,
    pub ask: bool,
    pub note: String,
    pub pin: bool,
}

/// What was removed, as `mf_gone` keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    pub undo: String,
    pub matter: String,
    /// `file` or `page`.
    pub kind: String,
    /// The file's id, or the page's name.
    pub item: String,
    pub body: Value,
    pub at: f64,
}

/// The matter MID stands for (the one it was merged into, in the end) and every matter that stands for it: its own
/// id first.
pub fn family(rec: &Matters, rows: &Rows, mid: &str) -> (String, Vec<String>) {
    let real = rec.real(rows, mid);
    let mut all = vec![real.clone()];
    all.extend(
        rows.keys()
            .filter(|m| **m != real && rec.real(rows, m) == real)
            .cloned(),
    );
    (real, all)
}

pub(super) fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// The files of the matters FAMILY.
pub fn files_of(c: &Connection, family: &[String]) -> anyhow::Result<Vec<Item>> {
    let mut st = c.prepare(&format!(
        "SELECT * FROM mf_files WHERE matter IN ({}) ORDER BY made, id",
        marks(family.len())
    ))?;
    let got = st
        .query_map(params_from_iter(family.iter()), Item::of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// One file of the matters FAMILY, by its id.
pub fn file_of(c: &Connection, family: &[String], id: &str) -> anyhow::Result<Option<Item>> {
    let mut args: Vec<&str> = vec![id];
    args.extend(family.iter().map(String::as_str));
    Ok(c.query_row(
        &format!(
            "SELECT * FROM mf_files WHERE id = ? AND matter IN ({})",
            marks(family.len())
        ),
        params_from_iter(args.iter()),
        Item::of,
    )
    .optional()?)
}

/// A page's own row, by its matter and its name.
pub type PageRow = (String, String);

/// The pages of the matters FAMILY (the first of them the one they stand for) as the matters' record counts them
/// (`Matters::_pages`): its own first, then as they were made, the first of each name told apart as names of pages
/// are (`Matters::_name_key`); with the line and the pin this part keeps for each. Beside them, the marks of pages
/// that are no longer there (gone, or renamed elsewhere): left out, for the caller to clear (`clear_marks`). A page
/// that is there but stands behind another of its name is not gone: its marks stay.
pub fn pages_of(c: &Connection, family: &[String]) -> anyhow::Result<(Vec<Page>, Vec<PageRow>)> {
    let mut args: Vec<&str> = family.iter().map(String::as_str).collect();
    args.push(&family[0]);
    let mut st = c.prepare(&format!(
        "SELECT matter, name, url, made, at, by, ask FROM pages WHERE matter IN ({}) \
         ORDER BY (matter = ?) DESC, made, name",
        marks(family.len())
    ))?;
    let got = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(Page {
                matter: r.get(0)?,
                name: r.get(1)?,
                url: r.get(2)?,
                made: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                at: r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                by: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                ask: r.get::<_, Option<i64>>(6)?.unwrap_or(0) != 0,
                note: String::new(),
                pin: false,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // (every page that is there, also one that stands behind another of its name in the family)
    let there: HashSet<(String, String)> = got
        .iter()
        .map(|p| (p.matter.clone(), p.name.clone()))
        .collect();
    let mut seen = HashSet::new();
    let mut pages: Vec<Page> = got
        .into_iter()
        .filter(|p| seen.insert(Matters::_name_key(&p.name)))
        .collect();
    let mut st = c.prepare(&format!(
        "SELECT matter, name, note, pin FROM mf_marks WHERE matter IN ({})",
        marks(family.len())
    ))?;
    let had = st
        .query_map(params_from_iter(family.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? != 0,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut orphans = vec![];
    for (matter, name, note, pin) in had {
        match pages
            .iter_mut()
            .find(|p| p.matter == matter && p.name == name)
        {
            Some(p) => {
                p.note = note;
                p.pin = pin;
            }
            // (a page behind another: its line and pin are kept for when it is seen again)
            None if there.contains(&(matter.clone(), name.clone())) => {}
            None => orphans.push((matter, name)),
        }
    }
    Ok((pages, orphans))
}

/// The marks of pages that are no longer there cleared.
pub fn clear_marks(c: &Connection, gone: &[PageRow]) -> anyhow::Result<()> {
    for (matter, name) in gone {
        c.execute(
            "DELETE FROM mf_marks WHERE matter = ? AND name = ?",
            params![matter, name],
        )?;
    }
    Ok(())
}

/// The line on a page and its pin as kept, by its own row: ('', false) where none is.
pub fn mark_of(c: &Connection, matter: &str, name: &str) -> anyhow::Result<(String, bool)> {
    Ok(c.query_row(
        "SELECT note, pin FROM mf_marks WHERE matter = ? AND name = ?",
        params![matter, name],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)),
    )
    .optional()?
    .unwrap_or_default())
}

/// The line on a page and its pin, by its own row (NOTE and PIN: what is kept; a mark of nothing is none).
pub fn set_mark(
    c: &Connection,
    matter: &str,
    name: &str,
    note: &str,
    pin: bool,
) -> anyhow::Result<()> {
    if note.is_empty() && !pin {
        c.execute(
            "DELETE FROM mf_marks WHERE matter = ? AND name = ?",
            params![matter, name],
        )?;
    } else {
        c.execute(
            "INSERT INTO mf_marks (matter, name, note, pin) VALUES (?, ?, ?, ?) \
             ON CONFLICT (matter, name) DO UPDATE SET note = excluded.note, pin = excluded.pin",
            params![matter, name, note, i64::from(pin)],
        )?;
    }
    Ok(())
}

/// A file's row written whole (a new one, or one given again in its place).
pub fn put_file(c: &Connection, x: &Item) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO mf_files (id, matter, name, note, file, type, size, place, path, made, at, by, given, pin, copy) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET matter = excluded.matter, \
         name = excluded.name, note = excluded.note, file = excluded.file, type = excluded.type, size = excluded.size, \
         place = excluded.place, path = excluded.path, made = excluded.made, at = excluded.at, by = excluded.by, \
         given = excluded.given, pin = excluded.pin, copy = excluded.copy",
        params![
            x.id,
            x.matter,
            x.name,
            x.note,
            x.file,
            x.kind,
            x.size as i64,
            x.place,
            x.path,
            x.made,
            x.at,
            x.by,
            x.given,
            i64::from(x.pin),
            x.copy
        ],
    )?;
    Ok(())
}

/// Every page of the matters FAMILY as the record has them, also one that stands behind another of its name: its
/// name and its address. (What a new page is held against: `Matters::product_add` counts and compares these.)
pub fn page_rows(c: &Connection, family: &[String]) -> anyhow::Result<Vec<(String, String)>> {
    let mut st = c.prepare(&format!(
        "SELECT name, url FROM pages WHERE matter IN ({})",
        marks(family.len())
    ))?;
    let got = st
        .query_map(params_from_iter(family.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// What was removed and is kept to be put back, by its key: of whichever matter (the one who asks is held against its
/// `matter` by the asker, who then has the true words for one that is another's).
pub fn gone_of(c: &Connection, undo: &str) -> anyhow::Result<Option<Gone>> {
    Ok(c.query_row(
        "SELECT undo, matter, kind, item, body, at FROM mf_gone WHERE undo = ?",
        [undo],
        |r| {
            Ok(Gone {
                undo: r.get(0)?,
                matter: r.get(1)?,
                kind: r.get(2)?,
                item: r.get(3)?,
                body: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null),
                at: r.get(5)?,
            })
        },
    )
    .optional()?)
}

pub fn put_gone(c: &Connection, g: &Gone) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO mf_gone (undo, matter, kind, item, body, at) VALUES (?, ?, ?, ?, ?, ?)",
        params![g.undo, g.matter, g.kind, g.item, g.body.to_string(), g.at],
    )?;
    Ok(())
}

/// The names of the copies in use: those rows name, and those of what was removed and may be put back.
pub fn copies_named(c: &Connection) -> anyhow::Result<HashSet<String>> {
    let mut st = c.prepare("SELECT copy FROM mf_files WHERE copy != ''")?;
    let mut names = st
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    let mut st = c.prepare("SELECT body FROM mf_gone WHERE kind = 'file'")?;
    for body in st.query_map([], |r| r.get::<_, String>(0))? {
        let body: Value = serde_json::from_str(&body?).unwrap_or(Value::Null);
        if let Some(copy) = body["copy"].as_str().filter(|n| !n.is_empty()) {
            names.insert(copy.to_string());
        }
    }
    Ok(names)
}

/// Whether an item's id is in use: a file's, a file's that was removed and may be put back, or a copy's name (one a
/// row names or what was removed names, `copies_named`; or one that lies in the folder of the copies, asked only
/// while that is a folder of its own).
pub fn id_used(c: &Connection, copies: &Path, id: &str) -> anyhow::Result<bool> {
    let row: Option<i64> = c
        .query_row(
            "SELECT 1 FROM mf_files WHERE id = ?1 \
             UNION SELECT 1 FROM mf_gone WHERE kind = 'file' AND item = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(row.is_some()
        || copies_named(c)?.contains(id)
        || (std::fs::symlink_metadata(copies).is_ok_and(|m| m.is_dir())
            && std::fs::symlink_metadata(copies.join(id)).is_ok()))
}

/// A new item's id that is not in use: drawn again until one is not.
pub fn unused_id(c: &Connection, copies: &Path) -> anyhow::Result<String> {
    loop {
        let id = new_id();
        if !id_used(c, copies, &id)? {
            return Ok(id);
        }
    }
}

/// What each matter holds, for the overview's rows (`kept`): `{matter: {pages, files, at}}`, a matter merged into
/// another counted as that one, its pages told apart by name as the matters' record tells them. One question to the
/// record for all matters. Where this part has not made its tables yet, files are none.
pub fn kept_all(rec: &Matters) -> anyhow::Result<HashMap<String, Value>> {
    let (rows, pages, files) = rec.book.read(|c| {
        let rows: Rows = sturnus_store::dicts(c, "SELECT * FROM matters", [])?
            .into_iter()
            .map(|r| (py::text(py::at(&r, "id")), Value::Object(r)))
            .collect();
        let mut st = c.prepare("SELECT matter, name, made, at FROM pages ORDER BY made, name")?;
        let pages = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has: bool = c
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'mf_files'",
                [],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        let files = if has {
            let mut st = c.prepare("SELECT matter, at FROM mf_files")?;
            st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            vec![]
        };
        Ok((rows, pages, files))
    })?;
    let mut out: HashMap<String, (usize, usize, f64)> = HashMap::new();
    // (a matter's own pages count before those of the matters merged into it, as the record counts them: the first of
    // a name is the one there is)
    let mut named: HashMap<String, HashSet<String>> = HashMap::new();
    let mut ordered: Vec<&(String, String, f64)> = pages.iter().collect();
    ordered.sort_by_key(|(m, _, _)| rec.real(&rows, m) != *m);
    for (m, name, at) in ordered {
        let real = rec.real(&rows, m);
        if !named
            .entry(real.clone())
            .or_default()
            .insert(Matters::_name_key(name))
        {
            continue;
        }
        let e = out.entry(real).or_default();
        e.0 += 1;
        e.2 = e.2.max(*at);
    }
    for (m, at) in &files {
        let e = out.entry(rec.real(&rows, m)).or_default();
        e.1 += 1;
        e.2 = e.2.max(*at);
    }
    Ok(out
        .into_iter()
        .map(|(m, (pages, files, at))| (m, json!({"pages": pages, "files": files, "at": at})))
        .collect())
}

impl MatterFiles {
    /// The folder of the copies, made (`0700`) when it is not there yet. An error when what is there is no folder of
    /// its own (a link to another).
    pub fn copies_dir(&self) -> anyhow::Result<&Path> {
        match std::fs::symlink_metadata(&self.copies) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => anyhow::bail!("the folder of the copies is not a folder of its own"),
            Err(_) => {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&self.copies)?;
            }
        }
        Ok(&self.copies)
    }

    /// Whether the folder of the copies is there as a folder of its own, not a link to another: nothing is read,
    /// written or deleted by way of anything else.
    fn copies_real(&self) -> bool {
        std::fs::symlink_metadata(&self.copies).is_ok_and(|m| m.is_dir())
    }

    /// Where the copy named ID lies (a row's `copy`): in the folder of the copies, under a name of the shape of an
    /// item's id and nothing else. None while that folder is no folder of its own (`copies_real`).
    pub fn copy_of(&self, id: &str) -> Option<PathBuf> {
        (is_item_id(id) && self.copies_real()).then(|| self.copies.join(id))
    }

    /// A temporary name beside the copies, for one being written or moved in (`is_part` knows it again).
    fn beside(&self, id: &str) -> PathBuf {
        self.copies
            .join(format!(".{id}.{}.part", super::new_undo()))
    }

    /// BYTES written beside the place of the copy named ID, under a temporary name (`0600`): where. `settle` makes
    /// it the copy.
    pub fn stage_bytes(&self, id: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
        self.copies_dir()?;
        if !is_item_id(id) {
            anyhow::bail!("no item's id: {id}");
        }
        let tmp = self.beside(id);
        let wrote = (|| -> anyhow::Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            Ok(())
        })();
        match wrote {
            Ok(()) => Ok(tmp),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// The file FROM (a copy a session left in the mail home, checked by the caller) brought beside the place of the
    /// copy named ID: a rename when the two folders are on one disk, else copied and then deleted. Its size, which
    /// must be SIZE. Where it waits: `settle` makes it the copy.
    pub fn stage_copy(&self, from: &Path, id: &str, size: u64) -> anyhow::Result<PathBuf> {
        self.copies_dir()?;
        if !is_item_id(id) {
            anyhow::bail!("no item's id: {id}");
        }
        let tmp = self.beside(id);
        let plain = |p: &Path| {
            std::fs::symlink_metadata(p)
                .is_ok_and(|m| m.file_type().is_file() && m.nlink() == 1 && m.len() == size)
        };
        match std::fs::rename(from, &tmp) {
            Ok(()) => {
                // (what came is what was checked: a plain file of its own, of the size said)
                if !plain(&tmp) {
                    let _ = std::fs::remove_file(&tmp);
                    anyhow::bail!("the copy changed while it was taken in");
                }
                let _ = std::fs::set_permissions(
                    &tmp,
                    std::os::unix::fs::PermissionsExt::from_mode(0o600),
                );
                Ok(tmp)
            }
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                let bytes = super::folder::read_copy(from, size)
                    .map_err(|_| anyhow::anyhow!("the copy could not be read"))?;
                if bytes.len() as u64 != size {
                    anyhow::bail!("the copy changed while it was taken in");
                }
                let tmp = self.stage_bytes(id, &bytes)?;
                let _ = std::fs::remove_file(from);
                Ok(tmp)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// What waits beside its place (`stage_bytes`, `stage_copy`) made the copy named ID; taken away when it cannot
    /// be.
    pub fn settle(&self, staged: &Path, id: &str) -> anyhow::Result<()> {
        let done = match self.copy_of(id) {
            Some(to) => std::fs::rename(staged, to).map_err(anyhow::Error::from),
            None => Err(anyhow::anyhow!("no place for the copy of {id}")),
        };
        if done.is_err() {
            let _ = std::fs::remove_file(staged);
        }
        done
    }

    /// The copy named ID deleted: only a plain file of the copies' folder whose name is of the shape of an item's
    /// id. Whether one was.
    pub fn remove_copy(&self, id: &str) -> bool {
        let Some(p) = self.copy_of(id) else {
            return false;
        };
        std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file())
            && std::fs::remove_file(&p).is_ok()
    }

    /// What was removed more than ten minutes ago put away for good: its record, and the copy of a kept file (a file
    /// of the folder is never touched). Then the copies no item has (left by a change that did not end), an hour
    /// after they were written. Before any listing, and by the part's own loop.
    pub fn sweep(&self, now: f64) -> anyhow::Result<()> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // (asked first, so that a listing writes nothing while nothing is over)
        let any: Option<i64> = self.book.read(|c| {
            Ok(c.query_row(
                "SELECT 1 FROM mf_gone WHERE at <= ? LIMIT 1",
                [now - UNDO_FOR],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        let over: Vec<Gone> = if any.is_none() {
            vec![]
        } else {
            self.book.tx(|c| {
                let mut st = c.prepare(
                    "SELECT undo, matter, kind, item, body, at FROM mf_gone WHERE at <= ?",
                )?;
                let over = st
                    .query_map([now - UNDO_FOR], |r| {
                        Ok(Gone {
                            undo: r.get(0)?,
                            matter: r.get(1)?,
                            kind: r.get(2)?,
                            item: r.get(3)?,
                            body: serde_json::from_str(&r.get::<_, String>(4)?)
                                .unwrap_or(Value::Null),
                            at: r.get(5)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for g in &over {
                    c.execute("DELETE FROM mf_gone WHERE undo = ?", [&g.undo])?;
                }
                super::drive::sweep(c)?;
                Ok(over)
            })?
        };
        for g in &over {
            if g.kind == "file"
                && let Some(copy) = g.body["copy"].as_str()
            {
                self.remove_copy(copy);
            }
        }
        // (copies no item has: written by a change that did not end. Not the ones of a change under way, which are
        // newer than an hour)
        if !self.copies_real() {
            return Ok(());
        }
        let Ok(list) = std::fs::read_dir(&self.copies) else {
            return Ok(());
        };
        let all: Vec<String> = list
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let old = |n: &str| {
            std::fs::symlink_metadata(self.copies.join(n))
                .ok()
                .filter(|m| m.file_type().is_file())
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d.as_secs_f64() > super::LONE_FOR)
        };
        // (what a write that did not end left beside the copies, under the name `beside` gives: a plain file, an
        // hour after)
        for n in all.iter().filter(|n| is_part(n) && old(n)) {
            let _ = std::fs::remove_file(self.copies.join(n));
        }
        let names: Vec<String> = all.into_iter().filter(|n| is_item_id(n)).collect();
        if names.is_empty() {
            return Ok(());
        }
        let used: HashSet<String> = self.book.read(copies_named)?;
        for n in names.iter().filter(|n| !used.contains(*n) && old(n)) {
            self.remove_copy(n);
        }
        Ok(())
    }
}

/// Whether N is a name `MatterFiles::beside` gives: `.`, an item's id, `.`, sixteen hexadecimal digits, `.part`.
fn is_part(n: &str) -> bool {
    n.strip_prefix('.')
        .and_then(|n| n.strip_suffix(".part"))
        .and_then(|n| n.split_once('.'))
        .is_some_and(|(id, key)| {
            is_item_id(id) && key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit())
        })
}
