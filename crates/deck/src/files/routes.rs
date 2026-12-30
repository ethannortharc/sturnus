//! The part's routes, the person's actions on an item, the files sessions hand in, and the part as a plugin.
//!
//! - `GET /api/files?id=MATTER`: the matter's pages and files, pinned first, then the newest first.
//! - `GET /api/file?id=MATTER&item=ID`: one file's bytes, with headers of a fixed table by its type: never as
//!   something a browser runs under the deck's own address. With `&part=PATH`, one that lies in the same folder as
//!   it, which that file shows or links to (`read_part`).
//! - `POST /api/file?id=MATTER&name=NAME`: the person puts a file there; the body is the file.
//! - the actions `file_name`, `file_pin`, `file_drop`, `file_back`, `file_move`, `file_ref`, `file_page`, `file_drive`
//!   (`drive`), sent with the action `matter` (`api::Files::file_act`).
//! - what sessions leave in the mail home's `files/` (`amail file`), taken in at `mind`'s look (`api::Files::handed`).

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::{py, py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_matters::{Matters, PAGES_MAX};
use sturnus_store::Book;
use sturnus_store::py::described;

use super::drive::{self, Outside};
use super::folder::{self, Fault};
use super::store::{
    Gone, Item, Page, clear_marks, family, file_of, files_of, gone_of, mark_of, page_rows,
    pages_of, put_file, put_gone, set_mark, unused_id,
};
use super::{
    HANDED_A_LOOK, HANDED_JSON_BYTES, LONE_FOR, Limits, MatterFiles, NAME_MOST, NOTE_MOST, No,
    UNDO_FOR, new_undo, no, one_line, own_name, said, sent_as, shown_name, text_of, type_of,
};
use crate::api::{self, Done, Obj};
use crate::kept::shown::{keys, unquoted};
use crate::part;
use crate::web::{Answer, Asked, Reply, Req, Web};

/// The place of the part's routes in the chain of GETs (`api::GET`), and of its POST (`api::POST`).
pub const ORDER: u32 = 200;
pub const POST_ORDER: u32 = 60;

/// The actions this part takes from `matter_act`.
pub const ACTS: [&str; 8] = [
    "file_name",
    "file_pin",
    "file_drop",
    "file_back",
    "file_move",
    "file_ref",
    "file_page",
    "file_drive",
];

/// A file's row; which version of it was read ('' where that cannot be told); and what reading it came to.
type Read = (Item, String, Result<Vec<u8>, Fault>);

/// A matter as this part names it: the one it stands for (merged ones are its), every matter that stands for it, its
/// title, and its folder when it has one.
#[derive(Clone, Debug)]
pub struct Found {
    pub id: String,
    pub family: Vec<String>,
    pub title: String,
    pub folder: bool,
    pub key: String,
    /// The folder of each matter of the family that has one, by its id: a file of a folder is a file of the folder
    /// of the matter it was listed in, also after that matter was merged into another.
    pub folders: HashMap<String, String>,
}

impl Found {
    /// The folder the file X of a folder lies in: its own matter's. None when that matter has none.
    fn folder_of(&self, x: &Item) -> Option<&str> {
        self.folders.get(&x.matter).map(String::as_str)
    }

    /// Where the file the person names by PATH would lie: the matter of the family whose folder that is, the folder, and
    /// the path within it. One written whole is of the innermost of their folders it lies in, as it is written or once it
    /// is made real; any other is within the matter's own, whatever leads up to its first step. None where the matter
    /// has no folder of its own to look in.
    fn place_of(&self, path: &str) -> Option<(&str, &str, String)> {
        let mut all: Vec<(&str, &str)> = (self.folders.iter())
            .map(|(id, f)| (id.as_str(), f.trim_end_matches('/')))
            .filter(|(_, f)| f.starts_with('/'))
            .collect();
        all.sort_by_key(|(id, f)| (std::cmp::Reverse(f.len()), *id != self.id, *id));
        let written = |f: &str| {
            let rel = path.strip_prefix(f)?.strip_prefix('/')?;
            folder::within(rel).map(str::to_string)
        };
        let lies = |at: &dyn Fn(&str) -> Option<String>| {
            all.iter().find_map(|(id, f)| Some((*id, *f, at(f)?)))
        };
        lies(&written)
            .or_else(|| lies(&|f| folder::rel_of(f, path)))
            .or_else(|| {
                let rel = path.strip_prefix('.').filter(|p| p.starts_with('/'));
                let rel = rel.unwrap_or(path).trim_start_matches('/');
                (self.folder).then(|| (self.id.as_str(), self.key.as_str(), rel.to_string()))
            })
    }
}

/// What a file is given as, and where it comes from.
pub enum Place<'a> {
    /// Its bytes, kept as a copy.
    Bytes(&'a [u8]),
    /// A copy a session left in the mail home, checked already, of its size: moved in as the copy.
    Copy(&'a Path, u64),
    /// A file of a folder at this path within it, of its size now, listed in place: the folder of the matter of this
    /// id (the matter itself, or one merged into it).
    Folder(String, u64, String),
}

/// A file given to a matter: by whom and as what (a giver who gives the same thing again replaces it; given as
/// nothing, `given` empty, it is one more whatever is there: so the person's own files from the page), the name it is
/// shown by when it is new, a line on it (none: the one it has stays), its own name, and where it comes from.
pub struct Give<'a> {
    pub by: String,
    pub given: String,
    pub name: String,
    pub note: Option<String>,
    pub file: String,
    pub place: Place<'a>,
}

/// NAME, or where items of that name are there already (TAKEN: is a name taken), the first free of `NAME 2` …
/// `NAME 9` (cut so that it stays forty characters); None after nine.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    if !taken(name) {
        return Some(name.to_string());
    }
    (2..10).find_map(|i| {
        let end = format!(" {i}");
        let room = NAME_MOST - end.chars().count();
        // (a page with no name, beside another with none, is `2`)
        let n = py::squash(&format!("{}{end}", py::squash(py::head(name, room))));
        (!taken(&n)).then_some(n)
    })
}

/// `p:` and a page's name: the page's item id.
fn page_id(name: &str) -> String {
    format!("p:{name}")
}

fn page_json(p: &Page) -> Value {
    json!({"id": page_id(&p.name), "kind": "page", "name": p.name, "note": p.note, "url": p.url, "ask": p.ask,
           "made": p.made, "at": p.at, "by": if p.by.is_empty() { "you" } else { &p.by }, "pin": p.pin})
}

fn file_json(x: &Item) -> Value {
    let mut v = json!({"id": x.id, "kind": "file", "name": x.name, "note": x.note, "file": x.file, "type": x.kind,
                       "size": x.size, "where": x.place, "path": x.path, "made": x.made, "at": x.at, "by": x.by,
                       "pin": x.pin});
    // (a page of HTML has an address of its own to be shown at: none in this build)
    if x.kind == "html" {
        v["url"] = json!("");
    }
    v
}

/// `filename*` of a Content-Disposition: the name's UTF-8 bytes, every one but letters, digits and `-._~`
/// percent-encoded.
pub fn pct(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The answer that carries a file's bytes. Its type from the fixed table by its type and ending (`sent_as`), never one
/// a browser runs; told not to guess another (`nosniff`); text, pictures and PDFs shown as they are, all else saved
/// under the file's own name; run in nothing (`sandbox`: a picture of SVG opened by itself runs nothing and has no
/// origin), but a PDF, whose reader the sandbox would keep from opening; asked again each time.
pub fn file_answer(x: &Item, body: Vec<u8>) -> Answer {
    let shown = matches!(x.kind.as_str(), "text" | "image" | "pdf");
    let csp = if x.kind == "pdf" {
        "default-src 'none'; style-src 'unsafe-inline'"
    } else {
        "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    };
    let disposition = format!(
        "{}; filename=\"file\"; filename*=UTF-8''{}",
        if shown { "inline" } else { "attachment" },
        pct(&x.file)
    );
    let head = |k: &str, v: &str| (k.to_string(), v.to_string());
    Answer {
        status: 200,
        headers: vec![
            head("Content-Type", sent_as(&x.kind, &x.file)),
            head("Content-Length", &body.len().to_string()),
            head("X-Content-Type-Options", "nosniff"),
            head("Content-Security-Policy", csp),
            head("Content-Disposition", &disposition),
            head("Cache-Control", "private, no-cache"),
        ],
        body,
        takeover: None,
    }
}

/// `{**a, **b}`
fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

impl MatterFiles {
    /// The matter ID names, as the matters' record has it: the one it was merged into, in the end. None for none.
    pub fn found(&self, id: &str) -> anyhow::Result<Option<Found>> {
        if id.is_empty() {
            return Ok(None);
        }
        let rec = self.record();
        let rows = rec.rows()?;
        let (real, family) = family(&rec, &rows, id);
        let Some(row) = rows.get(&real) else {
            return Ok(None);
        };
        let key = py::text(py::get(row, "key"));
        let title = rec
            ._titles_now()?
            .into_iter()
            .find(|m| py::get(m, "id") == real.as_str())
            .map(|m| py::text(&py::or(py::get(&m, "title"), py::basename(&key))))
            .unwrap_or_else(|| py::basename(&key));
        let folders = family
            .iter()
            .filter_map(|f| {
                let r = rows.get(f)?;
                let k = py::text(py::get(r, "key"));
                (py::get(r, "kind") == "repo" && k.starts_with('/')).then(|| (f.clone(), k))
            })
            .collect();
        Ok(Some(Found {
            folders,
            folder: py::get(row, "kind") == "repo" && key.starts_with('/'),
            id: real,
            family,
            title,
            key,
        }))
    }

    /// `GET /api/files?id=…`: the matter's pages and files, `{ok, id, title, folder, room, items}`; None for a
    /// matter that is not there. What was removed ten minutes ago is put away first. A file of the folder is asked whether it
    /// is there and how large at this moment, once; in a folder that is shut nothing is asked, and it is there with
    /// the size last known.
    pub fn list(&self, id: &str) -> anyhow::Result<Option<Value>> {
        self.sweep(self.now())?;
        let Some(m) = self.found(id)? else {
            return Ok(None);
        };
        // (before the record is read: a copy that is done in between is then on its way still, and not nowhere)
        let jobs = self.jobs().clone();
        let (pages, orphans, files, pages_all, saved) = self.book.read(|c| {
            let (pages, orphans) = pages_of(c, &m.family)?;
            Ok((
                pages,
                orphans,
                files_of(c, &m.family)?,
                page_rows(c, &m.family)?.len(),
                drive::saved_of(c, &m.family)?,
            ))
        })?;
        let can = self.can_save();
        let mut items: Vec<Value> = pages.iter().map(page_json).collect();
        let mut sizes = vec![];
        for x in &files {
            let mut v = file_json(x);
            // (`version`: by which the page knows a text it has read from a newer one. That of a kept file is the name
            // of its copy: a file given again gets a new one)
            let (mut is, mut version) = (true, Some(x.copy.clone()));
            if !x.kept() {
                // (in the folder of the matter it was listed in; in one that is shut nothing is known of it)
                let now = m.folder_of(x).map(|k| folder::seen(k, &x.path));
                is = !matches!(now, None | Some(Some(None)));
                let seen = now.flatten().flatten();
                let size = seen.as_ref().map_or(x.size, |s| s.size);
                if size != x.size {
                    sizes.push((x.id.clone(), size));
                }
                v["there"] = json!(is);
                v["size"] = json!(size);
                v["changed"] = json!(seen.as_ref().map_or(0.0, |s| s.changed));
                version = seen.map(|s| s.version);
            }
            v["version"] = json!(version.as_deref().unwrap_or(""));
            let version = version.as_deref();
            let saved = saved.get(&x.id);
            let saved = saved.map(|s| (s, version.is_some_and(|v| self.older(&m, x, s, v))));
            v["drive"] = drive::json_of(x, can, is, jobs.get(&x.id), saved, version);
            items.push(v);
        }
        // (what was seen is the size known from now on; a mark of a page no longer there is cleared)
        if !sizes.is_empty() || !orphans.is_empty() {
            self.book.tx(|c| {
                for (id, size) in &sizes {
                    c.execute(
                        "UPDATE mf_files SET size = ? WHERE id = ?",
                        rusqlite::params![*size as i64, id],
                    )?;
                }
                clear_marks(c, &orphans)
            })?;
        }
        items.sort_by(|a, b| {
            let pin = |v: &Value| v["pin"] == true;
            let at = |v: &Value| v["at"].as_f64().unwrap_or(0.0);
            pin(b)
                .cmp(&pin(a))
                .then(at(b).total_cmp(&at(a)))
                .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
        });
        let bytes: u64 = files.iter().filter(|x| x.kept()).map(|x| x.size).sum();
        Ok(Some(json!({
            "ok": true, "id": m.id, "title": m.title, "folder": m.folder,
            // (`pages_all`: with those that stand behind another of their name, which are not listed and are counted)
            "room": {"pages": pages.len(), "pages_all": pages_all, "pages_most": PAGES_MAX, "files": files.len(),
                     "files_most": self.limits.files, "bytes": bytes},
            "items": items,
        })))
    }

    /// One file of the matter M and its bytes, by the row found for that matter and item (an item's id is never used
    /// as a path before its row is found): None where there is none. A copy is read from the copies' folder; a file
    /// of the folder where it is, at this moment, and only when every guard holds (`folder::read_in`).
    pub(super) fn read_item(&self, m: &Found, item: &str) -> anyhow::Result<Option<Read>> {
        let Some(mut x) = self.book.read(|c| file_of(c, &m.family, item))? else {
            return Ok(None);
        };
        if !x.kept() {
            let none = String::new;
            let Some(k) = m.folder_of(&x) else {
                return Ok(Some((x, none(), Err(Fault::Gone))));
            };
            let read = folder::read_in(k, &x.path, self.limits.file_bytes);
            return Ok(Some(match read {
                Ok((bytes, was)) => (x, was.map_or_else(none, |s| s.version), Ok(bytes)),
                Err(e) => (x, none(), Err(e)),
            }));
        }
        let read = |x: &Item| match self.copy_of(&x.copy) {
            Some(p) => folder::read_copy(&p, self.limits.file_bytes),
            None => Err(Fault::Gone),
        };
        let mut bytes = read(&x);
        // (given again in this very instant: its row names another copy now, and the one read for is gone.
        // Once more, by the row as it now is)
        if matches!(bytes, Err(Fault::Gone))
            && let Some(y) = self.book.read(|c| file_of(c, &m.family, item))?
            && y.kept()
            && y.copy != x.copy
        {
            x = y;
            bytes = read(&x);
        }
        let version = x.copy.clone();
        Ok(Some((x, version, bytes)))
    }

    /// A file that ITEM, a file of the matter's folder, shows or links to: a picture of a page, its styles, another
    /// text. PART is its path within that folder, or a whole one that lies there; the same guards hold (`folder::
    /// read_in`), and one that holds keys is not there. A link writes a space in a name as `%20`: read so where nothing
    /// is there by the name as it stands. None where ITEM is no file of the folder.
    fn read_part(&self, m: &Found, item: &str, part: &str) -> anyhow::Result<Option<Read>> {
        let x = self.book.read(|c| file_of(c, &m.family, item))?;
        let Some(x) = x.filter(|x| !x.kept()) else {
            return Ok(None);
        };
        let Some(k) = m.folder_of(&x) else {
            return Ok(None);
        };
        let read = |part: &str| -> Read {
            let rel = if part.starts_with('/') {
                folder::rel_of(k, part)
            } else {
                folder::within(part).map(str::to_string)
            };
            let open = rel.filter(|rel| {
                !keys(Path::new(rel)) && folder::placed(k, rel).is_ok_and(|real| !keys(&real))
            });
            let Some(rel) = open else {
                return (x.clone(), String::new(), Err(Fault::Gone));
            };
            let file = py::basename(&rel);
            let y = Item {
                kind: type_of(&file).to_string(),
                path: rel,
                file,
                ..x.clone()
            };
            match folder::read_in(k, &y.path, self.limits.file_bytes) {
                Ok((bytes, was)) => (y, was.map_or_else(String::new, |s| s.version), Ok(bytes)),
                Err(e) => (y, String::new(), Err(e)),
            }
        };
        let got = read(part);
        Ok(Some(match unquoted(part) {
            Some(plain) if matches!(got.2, Err(Fault::Gone)) => read(&plain),
            _ => got,
        }))
    }

    /// `GET /api/file?id=…&item=…[&part=…][&is=V]`: the bytes of one file (`read_item`), or of one beside it
    /// (`read_part`); with `is`, only while V is the version of it that is there: what was shown, or nothing.
    pub fn read_answer(&self, req: &Req) -> Answer {
        let words =
            |code: u16, n: No| Answer::json(req, &json!({"ok": false, "msg": said(&n)}), code);
        let (id, item) = (
            req.query("id").unwrap_or_default(),
            req.query("item").unwrap_or_default(),
        );
        let got = (|| -> anyhow::Result<Result<Read, No>> {
            let Some(m) = self.found(&id)? else {
                return Ok(Err(no("没有这件事", "No such matter")));
            };
            let read = match req.query("part") {
                Some(part) => self.read_part(&m, &item, &part)?,
                None => self.read_item(&m, &item)?,
            };
            Ok(read.ok_or_else(|| no("没有这个文件", "No such file")))
        })();
        let is = req.query("is").unwrap_or_default();
        match got {
            Ok(Ok((_, version, Ok(_)))) if !is.is_empty() && is != version => words(
                409,
                no(
                    "这个文件刚换过，不是页面上显示的那一份了：看过新的再下载",
                    "This file was changed since it was shown: look at the new one, then download it",
                ),
            ),
            Ok(Ok((x, _, Ok(body)))) => file_answer(&x, body),
            Ok(Ok((x, _, Err(Fault::Gone)))) if !x.kept() => words(
                404,
                no(
                    "这个文件已经不在文件夹里了",
                    "This file is no longer in the folder",
                ),
            ),
            Ok(Ok((_, _, Err(Fault::Gone)))) => {
                words(404, no("这个文件读不到了", "This file cannot be read"))
            }
            Ok(Ok((_, _, Err(Fault::TooLarge)))) => words(
                413,
                no(
                    "这个文件太大，不能显示（最多 32 MB）",
                    "This file is too large to be shown (32 MB at most)",
                ),
            ),
            Ok(Err(n)) => words(404, n),
            Err(e) => Answer::json(
                req,
                &json!({"ok": false, "error": py_slice(&described(&e), 0, 200)}),
                503,
            ),
        }
    }

    /// `POST /api/file?id=…&name=…`: the person puts a file there; the body is the file, as it came. `{ok, msg,
    /// item}`.
    pub fn upload(&self, req: &Req) -> Answer {
        let id = req.query("id").unwrap_or_default();
        let name = req.query("name").unwrap_or_default();
        let answer = |ok: bool, msg: String, item: Value| {
            Answer::json(req, &json!({"ok": ok, "msg": msg, "item": item}), 200)
        };
        let got = (|| -> anyhow::Result<Result<Item, No>> {
            let Some(m) = self.found(&id)? else {
                return Ok(Err(no("没有这件事", "No such matter")));
            };
            let Some(file) = own_name(&name) else {
                return Ok(Err(no(
                    "这个文件名用不了：最多 255 个字节，不能有 / 和控制字符",
                    "This file's name cannot be kept: 255 bytes at most, with no / and no control character",
                )));
            };
            self.give(
                &m,
                Give {
                    by: "you".into(),
                    // (what the person puts there is one more, always: it never takes the place of a file that is
                    // there, whose bytes nothing would bring back)
                    given: String::new(),
                    name: shown_name(&file),
                    note: None,
                    file,
                    place: Place::Bytes(&req.body),
                },
            )
        })();
        match got {
            Ok(Ok(x)) => {
                let (zh, en) = (
                    format!("加上了「{}」", x.name),
                    format!("Added “{}”", x.name),
                );
                answer(true, tx(&zh, &en).to_string(), file_json(&x))
            }
            Ok(Err(n)) => answer(false, said(&n), Value::Null),
            Err(e) => Answer::json(
                req,
                &json!({"ok": false, "msg": crate::util::repr_of(&e)}),
                503,
            ),
        }
    }

    /// A file given to the matter M, under the part's gate: the limits held, the same thing given again by the same
    /// giver replaced in place (its id, its pin, its name, and its line unless a new one came), a new one shown under
    /// a free name (`NAME 2` beside another's); its copy written or moved in, then its row. The item as it now is, or
    /// why it was not kept.
    pub fn give(&self, m: &Found, g: Give) -> anyhow::Result<Result<Item, No>> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        let lim = self.limits;
        let files = self.book.read(|c| files_of(c, &m.family))?;
        // (the same thing given again: by the same giver, as the same. A file of a folder given by its path is the
        // same only in the folder of this matter itself, not in that of a matter merged into it)
        let by_path = g.given.starts_with("path:");
        // (a file of a folder is of the matter whose folder it lies in: the matter itself, or one merged into it)
        let owner = match &g.place {
            Place::Folder(_, _, o) => o.clone(),
            _ => m.id.clone(),
        };
        let old = files
            .iter()
            .find(|x| {
                !g.given.is_empty()
                    && x.by == g.by
                    && x.given == g.given
                    && (!by_path || x.matter == owner)
            })
            .cloned();
        let (size, kept) = match &g.place {
            Place::Bytes(b) => (b.len() as u64, true),
            Place::Copy(_, n) => (*n, true),
            Place::Folder(_, n, _) => (*n, false),
        };
        if size > lim.file_bytes {
            return Ok(Err(too_large(lim)));
        }
        if old.is_none() && files.len() >= lim.files {
            return Ok(Err(full(lim)));
        }
        let had: u64 = files.iter().filter(|x| x.kept()).map(|x| x.size).sum();
        let freed = old.as_ref().filter(|o| o.kept()).map_or(0, |o| o.size);
        if kept && had - freed + size > lim.bytes {
            return Ok(Err(heavy(lim)));
        }
        let (id, name, pin, note, made, matter) = match &old {
            Some(o) => (
                o.id.clone(),
                o.name.clone(),
                o.pin,
                g.note.clone().unwrap_or_else(|| o.note.clone()),
                o.made,
                // (a file of a folder is of the matter in whose folder its path was checked)
                if kept {
                    o.matter.clone()
                } else {
                    owner.clone()
                },
            ),
            None => {
                let Some(name) = free_name(&g.name, |n| {
                    let k = Matters::_name_key(n);
                    files.iter().any(|x| Matters::_name_key(&x.name) == k)
                }) else {
                    return Ok(Err(taken(&g.name)));
                };
                let id = self.book.read(|c| unused_id(c, &self.copies))?;
                (
                    id,
                    name,
                    false,
                    g.note.clone().unwrap_or_default(),
                    now,
                    owner.clone(),
                )
            }
        };
        // (a copy has a name of its own, which the row names: a new file's is its id; a file given again gets a new
        // one. The bytes are whole and in place under it before the row is pointed at them, in the one write that
        // changes the row, and the copy before goes after: wherever a change stops, a row names bytes that are whole,
        // and a copy no row names goes with the rest of those an hour after)
        let copy = match (&g.place, &old) {
            (Place::Folder(..), _) => String::new(),
            (_, None) => id.clone(),
            (_, Some(_)) => self.book.read(|c| unused_id(c, &self.copies))?,
        };
        let path = match &g.place {
            Place::Bytes(b) => {
                let t = self.stage_bytes(&copy, b)?;
                self.settle(&t, &copy)?;
                String::new()
            }
            Place::Copy(from, n) => {
                let t = self.stage_copy(from, &copy, *n)?;
                self.settle(&t, &copy)?;
                String::new()
            }
            Place::Folder(p, ..) => p.clone(),
        };
        let x = Item {
            id,
            matter,
            name,
            note,
            kind: type_of(&g.file).into(),
            file: g.file,
            size,
            place: if kept { "kept" } else { "folder" }.into(),
            path,
            made,
            at: now,
            by: g.by,
            given: g.given,
            pin,
            copy,
        };
        if let Err(e) = self.book.tx(|c| put_file(c, &x)) {
            self.remove_copy(&x.copy);
            return Err(e);
        }
        // (the copy it had before: of a file given again, or of one given from a folder in place of a copy)
        if let Some(o) = &old
            && o.copy != x.copy
        {
            self.remove_copy(&o.copy);
        }
        Ok(Ok(x))
    }

    // ---------- the person's actions ----------

    /// The actions on an item (`api::Files::file_act`): `{"do", "id": matter, "item", …}`. A refusal is a sentence;
    /// what was done comes back as data: `msg`, and `item` as it now is (`undo` for a removal).
    pub fn act(&self, b: &Obj) -> anyhow::Result<Done> {
        let what = text_of(b.get("do"));
        if !ACTS.contains(&what.as_str()) {
            let (zh, en) = (
                format!("不认识的操作 {what}"),
                format!("Unknown action {what}"),
            );
            return Ok((false, Reply::Msg(tx(&zh, &en).to_string())));
        }
        let Some(m) = self.found(&text_of(b.get("id")))? else {
            return refused(no("没有这件事", "No such matter"));
        };
        let item = text_of(b.get("item"));
        let done = match (what.as_str(), item.strip_prefix("p:")) {
            ("file_ref", _) => self.act_ref(&m, b)?,
            ("file_back", _) => self.act_back(&m, b)?,
            ("file_page", _) => self.act_page(&m, b)?,
            ("file_drive", _) => self.act_drive(&m, &item, b)?,
            (_, Some(name)) => self.page_act(&m, &what, name, b)?,
            _ => self.file_act_on(&m, &what, &item, b)?,
        };
        match done {
            Ok(data) => Ok((true, Reply::Data(obj(data)))),
            Err(n) => refused(n),
        }
    }

    /// `file_name`, `file_pin`, `file_drop`, `file_move` on a file.
    fn file_act_on(
        &self,
        m: &Found,
        what: &str,
        item: &str,
        b: &Obj,
    ) -> anyhow::Result<Result<Value, No>> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let files = self.book.read(|c| files_of(c, &m.family))?;
        let Some(mut x) = files.iter().find(|x| x.id == item).cloned() else {
            return Ok(Err(no("没有这一项了", "This item is no longer there")));
        };
        match what {
            "file_name" => {
                let (name, note) = match named(b) {
                    Ok(v) => v,
                    Err(n) => return Ok(Err(n)),
                };
                let k = Matters::_name_key(&name);
                if files
                    .iter()
                    .any(|y| y.id != x.id && Matters::_name_key(&y.name) == k)
                {
                    return Ok(Err(taken_by_another(&name)));
                }
                x.name = name;
                x.note = note;
                self.book.tx(|c| put_file(c, &x))?;
                Ok(Ok(
                    json!({"msg": tx("改好了", "Changed"), "item": file_json(&x)}),
                ))
            }
            "file_pin" => {
                x.pin = b.get("on").and_then(Value::as_bool).unwrap_or(!x.pin);
                self.book.tx(|c| put_file(c, &x))?;
                Ok(Ok(json!({"msg": "", "item": file_json(&x)})))
            }
            "file_drop" => {
                let undo = new_undo();
                let g = Gone {
                    undo: undo.clone(),
                    // (with the matter whose folder it lies in, for a file of a folder: where the two are parted
                    // meanwhile, it is put back from that one)
                    matter: if x.kept() {
                        m.id.clone()
                    } else {
                        x.matter.clone()
                    },
                    kind: "file".into(),
                    item: x.id.clone(),
                    body: x.to_json(),
                    at: self.now(),
                };
                self.book.tx(|c| {
                    c.execute("DELETE FROM mf_files WHERE id = ?", [&x.id])?;
                    put_gone(c, &g)
                })?;
                let (zh, en) = (
                    format!("移除了「{}」", x.name),
                    format!("Removed “{}”", x.name),
                );
                Ok(Ok(json!({"msg": tx(&zh, &en), "undo": undo})))
            }
            _ => {
                // (file_move)
                if !x.kept() {
                    return Ok(Err(no(
                        "这个文件在这件事的文件夹里，移不走",
                        "This file lies in this matter's folder: it cannot be moved to another",
                    )));
                }
                let Some(to) = self.found(&text_of(b.get("to")))? else {
                    return Ok(Err(no(
                        "没有要移去的那件事",
                        "No such matter to move it to",
                    )));
                };
                if to.id == m.id {
                    return Ok(Err(no(
                        "它已经在这件事里了",
                        "It is in this matter already",
                    )));
                }
                let theirs = self.book.read(|c| files_of(c, &to.family))?;
                let lim = self.limits;
                if theirs.len() >= lim.files {
                    return Ok(Err(full(lim)));
                }
                let had: u64 = theirs.iter().filter(|y| y.kept()).map(|y| y.size).sum();
                if had + x.size > lim.bytes {
                    return Ok(Err(heavy(lim)));
                }
                let Some(name) = free_name(&x.name, |n| {
                    let k = Matters::_name_key(n);
                    theirs.iter().any(|y| Matters::_name_key(&y.name) == k)
                }) else {
                    return Ok(Err(taken(&x.name)));
                };
                x.name = name;
                x.matter = to.id.clone();
                self.book.tx(|c| put_file(c, &x))?;
                let (zh, en) = (
                    format!("「{}」移到了「{}」", x.name, to.title),
                    format!("“{}” was moved to “{}”", x.name, to.title),
                );
                Ok(Ok(
                    json!({"msg": tx(&zh, &en), "item": file_json(&x), "to": to.id}),
                ))
            }
        }
    }

    /// The page of M by its name, as the list shows it.
    fn page_of(&self, m: &Found, name: &str) -> anyhow::Result<Option<Page>> {
        let (pages, _) = self.book.read(|c| pages_of(c, &m.family))?;
        Ok(pages.into_iter().find(|p| p.name == name))
    }

    /// A free name for a page given to M (one of its pages has the name: `NAME 2` …), and whether the address is one
    /// of its pages already; None for the name when none is free.
    fn page_room(
        &self,
        m: &Found,
        name: &str,
        url: &str,
    ) -> anyhow::Result<(Option<String>, bool, usize)> {
        // (every page the record has for the family, also one that stands behind another of its name: these are what
        // the record counts, and what a name or an address is held against)
        let pages = self.book.read(|c| page_rows(c, &m.family))?;
        let bare = |x: &str| {
            if x.ends_with('/') && x.matches('/').count() == 3 {
                x[..x.len() - 1].to_string()
            } else {
                x.to_string()
            }
        };
        let has_url = pages.iter().any(|(_, u)| bare(u) == bare(url));
        let free = free_name(name, |n| {
            let k = Matters::_name_key(n);
            pages.iter().any(|(p, _)| Matters::_name_key(p) == k)
        });
        Ok((free, has_url, pages.len()))
    }

    /// No room for one page more in M: in the words that fit what its list shows (a page behind another of its name
    /// is counted, and is not shown).
    fn no_room(&self, m: &Found) -> anyhow::Result<No> {
        let (seen, all) = self.book.read(|c| {
            Ok((
                pages_of(c, &m.family)?.0.len(),
                page_rows(c, &m.family)?.len(),
            ))
        })?;
        Ok(if all <= seen {
            pages_full()
        } else {
            let behind = all - seen;
            no(
                format!(
                    "这件事连同并进来的事一共有 {all} 个页面了（其中 {behind} 个被同名的页面挡在后面，列表里看不到）：先移除一个"
                ),
                format!(
                    "This matter, with those merged into it, has {all} pages already ({behind} of them behind another of the same name, and not in the list): remove one first"
                ),
            )
        })
    }

    /// `file_name`, `file_pin`, `file_drop`, `file_move` on a page: renamed and moved (`product_move`), removed
    /// (`product_set`) and added (`product_add`) through the matters' own functions; its line and its pin kept here,
    /// written in the change that writes the page.
    fn page_act(
        &self,
        m: &Found,
        what: &str,
        name: &str,
        b: &Obj,
    ) -> anyhow::Result<Result<Value, No>> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let Some(p) = self.page_of(m, name)? else {
            return Ok(Err(no("没有这一项了", "This item is no longer there")));
        };
        let rec = self.record();
        let now = self.now();
        match what {
            "file_name" => {
                let (new, note) = match named(b) {
                    Ok(v) => v,
                    Err(n) => return Ok(Err(n)),
                };
                // (only its name: who gave it, and whether it still waits for the person's word, stay)
                // (… and its line and pin go with it in the same change, or nothing changes)
                if new == p.name {
                    self.book
                        .tx(|c| set_mark(c, &p.matter, &new, &note, p.pin))?;
                } else if !rec.product_move(
                    &m.id,
                    &p.name,
                    &m.id,
                    &new,
                    Some(now),
                    // (by the row the record changed, as its pin stands in that change)
                    &|c, was, home| {
                        let (_, pin) = mark_of(c, was.0, was.1)?;
                        set_mark(c, was.0, was.1, "", false)?;
                        set_mark(c, home, &new, &note, pin)
                    },
                )? {
                    return Ok(Err(taken_by_another(&new)));
                }
                let now_p = self.page_of(m, &new)?;
                Ok(Ok(json!({"msg": tx("改好了", "Changed"),
                             "item": now_p.as_ref().map_or(Value::Null, page_json)})))
            }
            "file_pin" => {
                let on = b.get("on").and_then(Value::as_bool).unwrap_or(!p.pin);
                self.book
                    .tx(|c| set_mark(c, &p.matter, &p.name, &p.note, on))?;
                let now_p = self.page_of(m, &p.name)?;
                Ok(Ok(
                    json!({"msg": "", "item": now_p.as_ref().map_or(Value::Null, page_json)}),
                ))
            }
            "file_drop" => {
                let undo = new_undo();
                let g = Gone {
                    undo: undo.clone(),
                    matter: m.id.clone(),
                    kind: "page".into(),
                    item: p.name.clone(),
                    body: json!({"matter": p.matter, "name": p.name, "url": p.url, "by": p.by, "ask": p.ask,
                                 "made": p.made, "at": p.at, "note": p.note, "pin": p.pin}),
                    at: now,
                };
                // (what puts it back is written down before it goes: a page is never removed with nothing to take
                // that back)
                self.book.tx(|c| put_gone(c, &g))?;
                let went = rec.product_set(
                    &m.id,
                    &json!(""),
                    &json!(p.name),
                    Some(&json!(p.name)),
                    "",
                    Some(now),
                    false,
                );
                if !matches!(went, Ok(true)) {
                    self.book.tx(|c| {
                        c.execute("DELETE FROM mf_gone WHERE undo = ?", [&undo])?;
                        Ok(())
                    })?;
                    went?;
                    return Ok(Err(no("没有这一项了", "This item is no longer there")));
                }
                // (its line and pin go with it; were this not written, the next listing clears them)
                let _ = self.book.tx(|c| set_mark(c, &p.matter, &p.name, "", false));
                let shown = if p.name.is_empty() { &p.url } else { &p.name };
                let (zh, en) = (format!("移除了「{shown}」"), format!("Removed “{shown}”"));
                Ok(Ok(json!({"msg": tx(&zh, &en), "undo": undo})))
            }
            _ => {
                // (file_move)
                let Some(to) = self.found(&text_of(b.get("to")))? else {
                    return Ok(Err(no(
                        "没有要移去的那件事",
                        "No such matter to move it to",
                    )));
                };
                if to.id == m.id {
                    return Ok(Err(no(
                        "它已经在这件事里了",
                        "It is in this matter already",
                    )));
                }
                let (free, has_url, n) = self.page_room(&to, &p.name, &p.url)?;
                if n >= PAGES_MAX {
                    return Ok(Err(self.no_room(&to)?));
                }
                if has_url {
                    return Ok(Err(no(
                        "那件事已经有这个地址的页面了",
                        "That matter has a page of this address already",
                    )));
                }
                let Some(new) = free else {
                    return Ok(Err(taken(&p.name)));
                };
                // (one row of the matters' record, changed once, and its line and pin with it: the page is never in
                // both, nor in neither, nor there without them)
                if !rec.product_move(&m.id, &p.name, &to.id, &new, Some(now), &|c, was, home| {
                    let (note, pin) = mark_of(c, was.0, was.1)?;
                    set_mark(c, was.0, was.1, "", false)?;
                    set_mark(c, home, &new, &note, pin)
                })? {
                    return Ok(Err(no(
                        "没有移成：这一项已经不在了，或者那件事放不下它",
                        "Not moved: the item is no longer there, or that matter has no room for it",
                    )));
                }
                let shown = if new.is_empty() { &p.url } else { &new };
                let (zh, en) = (
                    format!("「{shown}」移到了「{}」", to.title),
                    format!("“{shown}” was moved to “{}”", to.title),
                );
                let now_p = self.page_of(&to, &new)?;
                Ok(Ok(
                    json!({"msg": tx(&zh, &en), "item": now_p.as_ref().map_or(Value::Null, page_json),
                             "to": to.id}),
                ))
            }
        }
    }

    /// The page P given to the matter TO as a new page of its own, by whom it was given and waiting for the person's
    /// word as it did, under a free name there: the name it has there. THEN is written in the same change (its line
    /// and pin, and the end of what put it back): the page is there with them, or not there.
    fn page_to(
        &self,
        to: &Found,
        p: &Page,
        now: f64,
        then: &dyn Fn(&rusqlite::Connection, &str, &str) -> anyhow::Result<()>,
    ) -> anyhow::Result<Result<String, No>> {
        let (free, has_url, n) = self.page_room(to, &p.name, &p.url)?;
        if n >= PAGES_MAX {
            return Ok(Err(self.no_room(to)?));
        }
        if has_url {
            return Ok(Err(no(
                "那件事已经有这个地址的页面了",
                "That matter has a page of this address already",
            )));
        }
        let Some(free) = free else {
            return Ok(Err(taken(&p.name)));
        };
        if !self.record().product_add(
            &to.id,
            &p.url,
            &free,
            &p.by,
            p.ask,
            Some(now),
            &|c, home| then(c, home, &free),
        )? {
            return Ok(Err(pages_full()));
        }
        Ok(Ok(free))
    }

    /// `file_back`: what was removed put back, within ten minutes, by its `undo`: under a free name, when the list has
    /// room for it.
    fn act_back(&self, m: &Found, b: &Obj) -> anyhow::Result<Result<Value, No>> {
        let now = self.now();
        self.sweep(now)?;
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let undo = text_of(b.get("undo"));
        let Some(g) = self.book.read(|c| gone_of(c, &undo))? else {
            return Ok(Err(late()));
        };
        if now - g.at >= UNDO_FOR {
            return Ok(Err(late()));
        }
        // (removed while this matter held another, which has since been parted from it: it is that one's)
        if !m.family.contains(&g.matter) {
            return Ok(Err(parted()));
        }
        let item = if g.kind == "page" {
            let t = |k: &str| text_of(g.body.get(k));
            let p = Page {
                matter: t("matter"),
                name: t("name"),
                url: t("url"),
                made: 0.0,
                at: 0.0,
                by: t("by"),
                ask: g.body["ask"] == true,
                note: t("note"),
                pin: g.body["pin"] == true,
            };
            let new = match self.page_to(m, &p, now, &|c, home, new| {
                set_mark(c, home, new, &p.note, p.pin)?;
                c.execute("DELETE FROM mf_gone WHERE undo = ?", [&g.undo])?;
                Ok(())
            })? {
                Ok(new) => new,
                Err(n) => return Ok(Err(n)),
            };
            self.page_of(m, &new)?
                .as_ref()
                .map_or(Value::Null, page_json)
        } else {
            let Some(mut x) = Item::from_json(&g.body) else {
                return Ok(Err(late()));
            };
            let files = self.book.read(|c| files_of(c, &m.family))?;
            let lim = self.limits;
            if files.len() >= lim.files {
                return Ok(Err(full(lim)));
            }
            let had: u64 = files.iter().filter(|y| y.kept()).map(|y| y.size).sum();
            if x.kept() && had + x.size > lim.bytes {
                return Ok(Err(heavy(lim)));
            }
            let there = self
                .copy_of(&x.copy)
                .and_then(|p| std::fs::symlink_metadata(p).ok())
                .is_some_and(|md| md.file_type().is_file());
            if x.kept() && !there {
                return Ok(Err(late()));
            }
            let Some(name) = free_name(&x.name, |n| {
                let k = Matters::_name_key(n);
                files.iter().any(|y| Matters::_name_key(&y.name) == k)
            }) else {
                return Ok(Err(taken(&x.name)));
            };
            x.name = name;
            // (a kept file is this matter's now; a file of a folder stays the file of the folder it lies in)
            if x.kept() {
                x.matter = m.id.clone();
            } else if !m.family.contains(&x.matter) {
                return Ok(Err(parted()));
            }
            self.book.tx(|c| {
                put_file(c, &x)?;
                c.execute("DELETE FROM mf_gone WHERE undo = ?", [&g.undo])?;
                Ok(())
            })?;
            file_json(&x)
        };
        Ok(Ok(json!({"msg": tx("放回来了", "Put back"), "item": item})))
    }

    /// `file_page`: a page added to the matter as a new one, the person's own: never put in the place of a page that
    /// is there (a name is told from another as the record tells them, `Matters::_name_key`), nor beside one of the
    /// same address.
    fn act_page(&self, m: &Found, b: &Obj) -> anyhow::Result<Result<Value, No>> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let name = match b.get("name") {
            None => Some(String::new()),
            Some(n) if n.is_string() => Matters::page_name(n),
            Some(_) => None,
        };
        let Some(name) = name else {
            return Ok(Err(bad_name()));
        };
        let url = text_of(b.get("url")).trim().to_string();
        if Matters::web_address(&json!(url)).is_none() {
            return Ok(Err(no(
                "要一个完整的网址，以 http:// 或 https:// 开头，不带用户名和密码",
                "A whole address is wanted, beginning with http:// or https://, with no name and password in it",
            )));
        }
        let (free, has_url, n) = self.page_room(m, &name, &url)?;
        if has_url {
            return Ok(Err(no(
                "这件事已经有这个地址的页面了",
                "This matter has a page of this address already",
            )));
        }
        if free.as_deref() != Some(name.as_str()) {
            return Ok(Err(if name.is_empty() {
                no(
                    "已经有一个没有名字的页面了：给这个起个名字",
                    "There is a page with no name already: give this one a name",
                )
            } else {
                no(
                    format!("已经有一个叫「{name}」的页面了：换个名字"),
                    format!("There is a page named “{name}” already: give another name"),
                )
            }));
        }
        if n >= PAGES_MAX {
            return Ok(Err(self.no_room(m)?));
        }
        // (as a new one and only as that, in the record's own change: nothing that is there is changed by adding)
        if !self.record().product_add(
            &m.id,
            &url,
            &name,
            "",
            false,
            Some(self.now()),
            &|_, _| Ok(()),
        )? {
            return Ok(Err(no("没有加上", "Not added")));
        }
        let shown = if name.is_empty() { &url } else { &name };
        let (zh, en) = (format!("加上了「{shown}」"), format!("Added “{shown}”"));
        let p = self.page_of(m, &name)?;
        Ok(Ok(
            json!({"msg": tx(&zh, &en), "item": p.as_ref().map_or(Value::Null, page_json)}),
        ))
    }

    /// `file_ref`: a file of the matter's folder, or of the folder of one merged into it, listed in place: by its path
    /// within the matter's own, or its whole path (`Found::place_of`), checked as it is for reading at this moment.
    fn act_ref(&self, m: &Found, b: &Obj) -> anyhow::Result<Result<Value, No>> {
        let Some((owner, top, path)) = m.place_of(&text_of(b.get("path"))) else {
            return Ok(Err(no("这件事没有文件夹", "This matter has no folder")));
        };
        let size = match folder::size_in(top, &path, self.limits.file_bytes) {
            Ok(n) => n,
            Err(Fault::TooLarge) => return Ok(Err(too_large(self.limits))),
            Err(Fault::Gone) => {
                return Ok(Err(no(
                    "这件事的文件夹里没有这个文件",
                    "There is no such file in this matter's folder",
                )));
            }
        };
        let file = py::basename(&path);
        let Some(file) = own_name(&file) else {
            return Ok(Err(no(
                "这个文件名用不了",
                "This file's name cannot be kept",
            )));
        };
        let name = text_of(b.get("name"));
        let (name, given) = match one_line(&name, NAME_MOST) {
            Some(n) if !n.is_empty() => (n.clone(), format!("name:{n}")),
            Some(_) => (shown_name(&file), format!("path:{path}")),
            None => return Ok(Err(bad_name())),
        };
        let x = match self.give(
            m,
            Give {
                by: "you".into(),
                given,
                name,
                note: None,
                file,
                place: Place::Folder(path, size, owner.to_string()),
            },
        )? {
            Ok(x) => x,
            Err(n) => return Ok(Err(n)),
        };
        let (zh, en) = (
            format!("列出了「{}」", x.name),
            format!("Listed “{}”", x.name),
        );
        let mut v = file_json(&x);
        v["there"] = json!(true);
        Ok(Ok(json!({"msg": tx(&zh, &en), "item": v})))
    }

    // ---------- what sessions hand in ----------

    /// The matter a hand-in belongs to, as a page a session shows is tied to one (`Matters::show_page`): the one it
    /// names (`for`); else the repository of the folder the command ran in (`cwd`, else the session's); else where the
    /// session's last words went. Never one the person put away. None for none.
    fn tie(&self, r: &Obj, ss: &Obj) -> anyhow::Result<Option<String>> {
        let rec = self.record();
        let rows = rec.rows()?;
        let clean = |v: Option<&Value>, most: usize| -> String {
            let s: String = v
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            py::head(&s, most).to_string()
        };
        let there = |mid: &str| {
            !mid.is_empty()
                && rows
                    .get(mid)
                    .is_some_and(|row| !py::truthy(py::get(row, "hidden")))
        };
        let from = clean(r.get("from"), 80);
        let s = ss
            .get(&from)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let named = clean(r.get("for"), 80);
        let mut mid = if named.is_empty() {
            String::new()
        } else {
            rec.named(&named, Some(&rows))?.unwrap_or_default()
        };
        if !there(&mid) {
            let cwd = Some(clean(r.get("cwd"), 4096))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| clean(s.get("cwd"), 4096));
            mid = match rec.roots.project(&cwd) {
                Some(root) if !root.is_empty() => rec.real(&rows, &Matters::mid("repo", &root)),
                _ => String::new(),
            };
        }
        if !there(&mid) {
            let sid = s.get("id").cloned().unwrap_or(Value::Null);
            let kid = if py::truthy(&sid) {
                self.kept
                    .kept()
                    .iter()
                    .find(|(_, k)| py::eq(py::get(k, "live"), &sid))
                    .map(|(kid, _)| kid.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            mid = if kid.is_empty() {
                String::new()
            } else {
                rec.of_kept(&kid)?
            };
        }
        Ok(there(&mid).then_some(mid))
    }

    /// One hand-in R, whose copy is COPY (the hand-in's own name with `.data`): checked to be as amail writes one, tied
    /// to its matter, then listed in place when the file lies in that matter's folder, else its copy kept. Why not,
    /// in both languages.
    fn take_in(&self, r: &Obj, copy: &Path, ss: &Obj) -> anyhow::Result<Result<(), No>> {
        let not_so = || {
            no(
                "一条会话交来的文件没有存成：交来的东西不是 amail 写的样子",
                "A file a session handed in was not kept: what was handed in is not as amail writes it",
            )
        };
        let s = |k: &str| r.get(k).and_then(Value::as_str);
        let (Some(from), Some(file), Some(path), Some(data), Some(Value::Bool(named))) =
            (s("from"), s("file"), s("path"), s("data"), r.get("named"))
        else {
            return Ok(Err(not_so()));
        };
        // (every field as amail writes it: text where it writes text, a time, a whole path)
        if s("for").is_none()
            || s("cwd").is_none()
            || s("note").is_none()
            || !r.get("at").is_some_and(Value::is_number)
            || !path.starts_with('/')
        {
            return Ok(Err(not_so()));
        }
        let named = *named;
        let (Some(name), Some(note), Some(size)) = (
            s("name").and_then(|n| one_line(n, NAME_MOST)),
            one_line(s("note").unwrap_or(""), NOTE_MOST),
            r.get("size").and_then(Value::as_u64),
        ) else {
            return Ok(Err(not_so()));
        };
        let Some(file) = own_name(file).filter(|f| f == file) else {
            return Ok(Err(not_so()));
        };
        if copy.file_name().and_then(|n| n.to_str()) != Some(data) {
            return Ok(Err(not_so()));
        }
        let by: String = from.chars().filter(|c| !c.is_control()).take(80).collect();
        let by = if by.is_empty() {
            "a session".to_string()
        } else {
            by
        };
        // (the person's own mark is no session's name: one that calls itself so could put its file in place of the
        // person's)
        if by == "you" {
            return Ok(Err(not_so()));
        }
        let (shown_file, giver): (String, String) = (file.chars().take(80).collect(), by.clone());
        let why = |zh: &str, en: &str| {
            no(
                format!("会话 {giver} 交来的文件「{shown_file}」没有存成：{zh}"),
                format!("A file {giver} handed in ({shown_file}) was not kept: {en}"),
            )
        };
        // (the copy amail made: a plain file of its own, of the size it said)
        let lim = self.limits;
        let fits = std::fs::symlink_metadata(copy).ok().filter(|m| {
            use std::os::unix::fs::MetadataExt;
            m.file_type().is_file() && m.nlink() == 1 && m.len() == size
        });
        if fits.is_none() {
            return Ok(Err(not_so()));
        }
        if size > lim.file_bytes {
            let n = too_large(lim);
            return Ok(Err(why(&n.0, &n.1)));
        }
        let Some(mid) = self.tie(r, ss)? else {
            return Ok(Err(why(
                "不知道它属于哪件事（可以用 --for 说出事情的名字）",
                "no matter was found for it (name one with --for)",
            )));
        };
        let Some(m) = self.found(&mid)? else {
            return Ok(Err(why("那件事不在了", "that matter is gone")));
        };
        let name = if named && !name.is_empty() {
            name
        } else {
            shown_name(&file)
        };
        let given_name = named.then(|| format!("name:{name}"));
        let note = (!note.is_empty()).then_some(note);
        // (a file of a folder: listed where it is, the copy thrown away. Of the matter itself, or of one merged into
        // it: listed as that one's, in its folder. Where it lies in more than one of their folders (one inside
        // another), it is the row this giver listed before, where there is one; else the matter's own folder, then
        // the one that lies deepest: one file has one row)
        let mut within: Vec<(&String, &String)> = m
            .family
            .iter()
            .filter_map(|f| Some((f, m.folders.get(f)?)))
            .collect();
        within.sort_by_cached_key(|(f, k)| (**f != m.id, std::cmp::Reverse(k.len()), (*f).clone()));
        let lies: Vec<(String, String, u64)> = within
            .into_iter()
            .filter_map(|(f, k)| {
                let rel = folder::rel_of(k, path)?;
                let n = folder::size_in(k, &rel, lim.file_bytes).ok()?;
                Some((f.clone(), rel, n))
            })
            .collect();
        let before = if lies.len() > 1 {
            let files = self.book.read(|c| files_of(c, &m.family))?;
            lies.iter().position(|(f, rel, _)| {
                files
                    .iter()
                    .any(|x| !x.kept() && x.by == by && x.matter == *f && x.path == *rel)
            })
        } else {
            None
        };
        let inside = lies.into_iter().nth(before.unwrap_or(0));
        let give = match inside {
            Some((owner, rel, n)) => Give {
                by,
                given: given_name.unwrap_or_else(|| format!("path:{rel}")),
                name,
                note,
                file,
                place: Place::Folder(rel, n, owner),
            },
            None => Give {
                by,
                given: given_name.unwrap_or_else(|| format!("file:{file}")),
                name,
                note,
                file,
                place: Place::Copy(copy, size),
            },
        };
        Ok(match self.give(&m, give)? {
            Ok(_) => Ok(()),
            Err(n) => Err(why(&n.0, &n.1)),
        })
    }

    /// `api::Files::handed`: the mail home's `files/` looked into, when it is a folder of its own. What is no plain
    /// file (a link, a pipe) is taken away and never opened; a folder is left. A few hand-ins a look, each read with
    /// care (a JSON of 8 KB at most, of its own) and taken in; the hand-in and its copy (`NAME.json`, `NAME.data`)
    /// gone after, whatever they held. Anything else left there an hour (a copy with no hand-in) is taken away.
    pub fn look(&self, ss: &Obj) -> Vec<No> {
        let home = sturnus_mail::home().join("files");
        if !std::fs::symlink_metadata(&home).is_ok_and(|m| m.is_dir()) {
            return vec![];
        }
        let Ok(list) = std::fs::read_dir(&home) else {
            return vec![];
        };
        // (by their names as the disk has them: one that is no text is no hand-in, and is cleared away like the rest)
        let mut names: Vec<std::ffi::OsString> = list.flatten().map(|e| e.file_name()).collect();
        names.sort();
        let mut todo = vec![];
        for n in &names {
            let p = home.join(n);
            let Ok(md) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if md.is_dir() {
                continue;
            }
            if !md.file_type().is_file() {
                // (not a file of its own: never opened; taken away)
                let _ = std::fs::remove_file(&p);
                continue;
            }
            if let Some(s) = n.to_str()
                && s.ends_with(".json")
                && todo.len() < HANDED_A_LOOK
            {
                todo.push(s.to_string());
            }
        }
        let mut whys = vec![];
        for n in &todo {
            let p = home.join(n);
            let stem = n.strip_suffix(".json").unwrap_or(n);
            let copy = home.join(format!("{stem}.data"));
            let r = crate::util::read_own(&p, HANDED_JSON_BYTES)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|text| py::loads(&text).ok());
            let _ = std::fs::remove_file(&p);
            let took = match r {
                Some(Value::Object(r)) => match self.take_in(&r, &copy, ss) {
                    Ok(took) => took,
                    Err(e) => {
                        let e = crate::util::repr_of(&e);
                        Err(no(
                            format!("一条会话交来的文件没有存成：{e}"),
                            format!("A file a session handed in was not kept: {e}"),
                        ))
                    }
                },
                _ => Err(no(
                    "一条会话交来的文件没有存成：交来的东西不是 amail 写的样子",
                    "A file a session handed in was not kept: what was handed in is not as amail writes it",
                )),
            };
            // (everything of a hand-in goes, whatever it held: its copy too, kept or not)
            if std::fs::symlink_metadata(&copy).is_ok_and(|m| !m.is_dir()) {
                let _ = std::fs::remove_file(&copy);
            }
            if let Err(why) = took {
                whys.push(why);
            }
        }
        // (a copy no hand-in names, and anything else left there, an hour after it was written)
        for n in &names {
            let p = home.join(n);
            let Ok(md) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if !md.file_type().is_file() {
                continue;
            }
            // (a hand-in waits for its look, and so does the copy of one: of a hand-in that is a file, not of a
            // folder of that name)
            let own =
                |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file());
            let waiting = n.to_str().is_some_and(|s| {
                s.ends_with(".json")
                    || s.strip_suffix(".data")
                        .is_some_and(|stem| own(&home.join(format!("{stem}.json"))))
            });
            let old = md
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d.as_secs_f64() > LONE_FOR);
            if !waiting && old {
                let _ = std::fs::remove_file(&p);
            }
        }
        whys
    }

    /// The part's routes: the list, a file's bytes, a file put there.
    pub fn answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        match (req.method.as_str(), req.bare()) {
            ("POST", _) => self.upload(req),
            (_, "/api/file") => self.read_answer(req),
            _ => match self.list(&req.query("id").unwrap_or_default()) {
                Ok(Some(v)) => Answer::json(req, &v, 200),
                Ok(None) => Answer::json(
                    req,
                    &json!({"ok": false, "msg": tx("没有这件事", "No such matter")}),
                    404,
                ),
                Err(e) => Answer::json(
                    req,
                    &json!({"ok": false, "error": py_slice(&described(&e), 0, 200)}),
                    503,
                ),
            },
        }
    }
}

// ---------- the words of a refusal ----------

fn refused(n: No) -> anyhow::Result<Done> {
    Ok((false, Reply::Msg(said(&n))))
}

fn too_large(lim: Limits) -> No {
    let mb = lim.file_bytes >> 20;
    no(
        format!("文件超过 {mb} MB，没有加"),
        format!("The file is over {mb} MB: not added"),
    )
}

fn full(lim: Limits) -> No {
    let n = lim.files;
    no(
        format!("这件事已经有 {n} 个文件了：先移除一些"),
        format!("This matter holds {n} files already: remove some first"),
    )
}

fn heavy(lim: Limits) -> No {
    let mb = lim.bytes >> 20;
    no(
        format!("这件事存的文件副本已经到 {mb} MB 了：先移除一些"),
        format!("The copies this matter keeps would pass {mb} MB: remove some first"),
    )
}

fn pages_full() -> No {
    no(
        format!("这件事已经有 {PAGES_MAX} 个页面了：先移除一个"),
        format!("This matter has {PAGES_MAX} pages already: remove one first"),
    )
}

fn taken(name: &str) -> No {
    no(
        format!("「{name}」这个名字和后面加 2 到 9 的都被占了：换个名字"),
        format!("“{name}” and “{name} 2” to “{name} 9” are all taken: give another name"),
    )
}

fn taken_by_another(name: &str) -> No {
    no(
        format!("已经有一项叫「{name}」了，或者这个名字用不了：换个名字"),
        format!("Another item is named “{name}” already, or the name cannot be used: give another"),
    )
}

fn bad_name() -> No {
    no(
        format!("名字是一行，最多 {NAME_MOST} 个字；说明最多 {NOTE_MOST} 个字"),
        format!("A name is one line of {NAME_MOST} characters at most; its line {NOTE_MOST}"),
    )
}

fn late() -> No {
    no(
        "超过十分钟了，放不回来了",
        "More than ten minutes have passed: it cannot be put back",
    )
}

fn parted() -> No {
    no(
        "它所在的那件事已经不在这件事里了，放不回来",
        "The matter it belongs to is no longer part of this one: it cannot be put back",
    )
}

/// The name and the line an action sends, each one line and not too long; a name not empty.
fn named(b: &Obj) -> Result<(String, String), No> {
    match (
        one_line(&text_of(b.get("name")), NAME_MOST),
        one_line(&text_of(b.get("note")), NOTE_MOST),
    ) {
        (Some(name), Some(note)) if !name.is_empty() => Ok((name, note)),
        _ => Err(bad_name()),
    }
}

impl api::Files for MatterFiles {
    fn file_act(&self, b: &Obj) -> anyhow::Result<Done> {
        self.act(b)
    }

    fn handed(&self, ss: &Obj) -> Vec<(String, String)> {
        self.look(ss)
    }
}

// ---------- the part as a plugin ----------

/// What the part is made with, beside what the kernel gives it: the deck's clock, the limits (a test sets them low),
/// and what a copy in Drive takes of this machine (a test gives its own).
pub struct Parts {
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub limits: Limits,
    pub out: Arc<dyn Outside>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            limits: Limits::default(),
            out: Arc::new(drive::Real),
        }
    }
}

/// A matter's pages and files, provided as `files` (`Arc<dyn api::Files>`), with its routes and its loop (what was
/// removed put away for good after ten minutes: a pass a minute). Its tables are made in the record as it loads.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::FILES,
        Inject::new(api::needs(api::FILES).iter().copied()),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
            let part = MatterFiles::new(
                book,
                (*matters).clone(),
                (*kept).clone(),
                parts.clock.clone(),
                parts.limits,
            )?
            .saving(parts.out.clone());
            ctx.provide(
                api::FILES,
                Arc::new(Arc::new(part.clone()) as Arc<dyn api::Files>),
            )?;
            for path in ["/api/files", "/api/file"] {
                let p = part.clone();
                part::route_exact(
                    ctx,
                    &web,
                    ORDER,
                    "GET",
                    path,
                    Arc::new(move |a| p.answer(a)),
                )?;
            }
            let p = part.clone();
            part::route_exact(
                ctx,
                &web,
                POST_ORDER,
                "POST",
                "/api/file",
                Arc::new(move |a| p.answer(a)),
            )?;
            let p = part.clone();
            part::looping(ctx, "files", move || {
                if let Err(e) = p.sweep(p.now()) {
                    tracing::warn!("files: what was removed could not be put away: {e:#}");
                }
                60.0
            })?;
            Ok(())
        },
    )
}
