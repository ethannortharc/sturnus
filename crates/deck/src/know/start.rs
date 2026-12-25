//! What a new session is told of the record, beside what amail tells it of itself: one clause, that `amail find`,
//! `amail open` and `amail learn` are there; and, when its project has learned notes that stand or known issues in
//! its package, how many. Nothing else of the record is put into a session unasked.
//!
//! A session's start must stay quick, must not wait for the deck and must not open the record. So the deck writes
//! the counts into the mail home whenever they change (`know.json`: each repository's folder, a merged one's too,
//! with the counts of the matter it is in now), and the start reads that one small file and matches the folder it
//! begins in to a folder there. Only numbers are taken from the file: every program of this user can write into the
//! mail home, and a file can put no words into a session this way. While no deck runs here nothing is said (the
//! commands would have nobody to answer them); while the deck has not written the file, only that the commands are
//! there.

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde_json::{Value, json};
use sturnus_base::py;

use super::{Know, lock};

/// The file in the mail home the counts are written to.
pub const FILE: &str = "know.json";
/// Bytes of the file read at a session's start, at most.
pub const FILE_MOST: u64 = 1 << 20;

/// The clause, in the voice of what amail tells a session of itself.
pub const CLAUSE: &str = " What earlier sessions did, decided and learned is kept: amail find WORDS looks through it, \
amail open ID shows one item, amail learn \"TEXT\" leaves a note for the next session.";

impl Know {
    /// The counts a new session is told, by folder: `{root, matter, learned, issues}` for each repository's matter
    /// (one merged into another too, with the counts of the one it is in now) that has learned notes that stand or
    /// open issues in its package (`open` and `doing`, as the package counts them); in the order of the folders.
    pub fn counts(&self) -> anyhow::Result<Vec<Value>> {
        let rec = self.record();
        let rows = rec.rows()?;
        let (notes, issues) = self.book.read(|c| {
            let mut st = c.prepare(
                "SELECT matter, COUNT(*) FROM learned WHERE state = 'stands' AND matter != '' GROUP BY matter",
            )?;
            let notes = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let has: i64 = c.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'pk_items'",
                [],
                |r| r.get(0),
            )?;
            let mut issues = vec![];
            if has > 0 {
                let mut st = c.prepare("SELECT matter, body FROM pk_items WHERE list = 'issues'")?;
                let got = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                for g in got {
                    let (m, body) = g?;
                    let open = serde_json::from_str::<Value>(&body)
                        .ok()
                        .is_some_and(|b| b["state"] == "open" || b["state"] == "doing");
                    if open {
                        issues.push(m);
                    }
                }
            }
            Ok((notes, issues))
        })?;
        let mut by: HashMap<String, (i64, i64)> = HashMap::new();
        for (m, n) in notes {
            by.entry(rec.real(&rows, &m)).or_default().0 += n;
        }
        for m in issues {
            by.entry(rec.real(&rows, &m)).or_default().1 += 1;
        }
        let mut out = vec![];
        for (mid, m) in &rows {
            if py::get(m, "kind") != "repo" {
                continue;
            }
            let root = py::text(py::get(m, "key"));
            if root.is_empty() {
                continue;
            }
            let real = rec.real(&rows, mid);
            if let Some((l, i)) = by.get(&real).filter(|(l, i)| *l > 0 || *i > 0) {
                out.push(json!({"root": root, "matter": real, "learned": l, "issues": i}));
            }
        }
        out.sort_by(|a, b| a["root"].as_str().cmp(&b["root"].as_str()));
        Ok(out)
    }

    /// The counts written into the mail home (`FILE`) when they are not what was written last, or the file is gone.
    /// Each pass does it, and each change of a note.
    pub fn write_start(&self) {
        let projects = match self.counts() {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("know: the counts a new session is told could not be made: {e:#}");
                return;
            }
        };
        let said = Value::Array(projects.clone()).to_string();
        let file = match sturnus_mail::path(&[FILE]) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!("know: the mail home cannot be used for the counts: {e}");
                return;
            }
        };
        let mut counted = lock(&self.counted);
        if *counted == said && file.is_file() {
            return;
        }
        let wrote = sturnus_mail::put(
            &file,
            &json!({"at": self.now(), "projects": projects}),
            None,
        );
        match wrote {
            Ok(()) => *counted = said,
            Err(e) => {
                tracing::warn!("know: the counts a new session is told could not be written: {e}")
            }
        }
    }
}

/// The file as the deck wrote it, read at most `FILE_MOST` bytes, without waiting (a pipe in its place would hold a
/// session's start) and without following a link. None for anything else.
fn read_small(p: &Path) -> Option<Value> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(p)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > FILE_MOST {
        return None;
    }
    let mut b = Vec::new();
    f.take(FILE_MOST + 1).read_to_end(&mut b).ok()?;
    serde_json::from_slice(&b).ok()
}

/// The counts of the project whose folder holds P, by the longest folder that does: (learned notes, known issues),
/// each a number and nothing else. None when no folder holds it, or it has nothing to count.
fn of_folder(counts: &Value, p: &str) -> Option<(u64, u64)> {
    let mut best: Option<(usize, u64, u64)> = None;
    for x in counts.get("projects")?.as_array()? {
        let Some(root) = x.get("root").and_then(Value::as_str) else {
            continue;
        };
        if root.is_empty() || root == "/" || !(p == root || p.starts_with(&format!("{root}/"))) {
            continue;
        }
        let n = |k: &str| x.get(k).and_then(Value::as_u64).unwrap_or(0).min(1_000_000);
        if best.is_none_or(|b| root.len() > b.0) {
            best = Some((root.len(), n("learned"), n("issues")));
        }
    }
    best.map(|(_, l, i)| (l, i))
        .filter(|(l, i)| *l > 0 || *i > 0)
}

/// The clause, with the counts COUNTS (the file as the deck wrote it; None while it is not there) of the project whose
/// folder holds PROJECT (the folder of the session's project, as the deck saw it) or HERE (the folder the session
/// begins in; else the checkout it is a worktree of).
pub fn said(counts: Option<&Value>, project: Option<&str>, here: Option<&str>) -> String {
    let mut out = CLAUSE.to_string();
    let Some(counts) = counts else {
        return out;
    };
    let found = [project, here]
        .into_iter()
        .flatten()
        .find_map(|p| of_folder(counts, p))
        .or_else(|| {
            // (a worktree outside its checkout's folder: the checkout, as git's own files name it, as amail finds a
            // session's project; asked only when neither folder is one of the deck's. Read from the files alone: where
            // git itself would have to be asked (git's variables set), the start has asked it once already for the
            // tasks' line, and does not start it a second time for this)
            let common = sturnus_mail::git::git_common_read(here?)?;
            let top = if common.ends_with("/.git") {
                py::dirname(&common)
            } else {
                common
            };
            of_folder(counts, &top)
        });
    let some = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if let Some((l, i)) = found {
        let what = match (l, i) {
            (l, 0) => some(l, "learned note", "learned notes"),
            (0, i) => some(i, "known issue", "known issues"),
            (l, i) => format!(
                "{} and {}",
                some(l, "learned note", "learned notes"),
                some(i, "known issue", "known issues")
            ),
        };
        out += &format!(" This project has {what}: amail find --here.");
    }
    out
}

/// The clause told to the session ME as it begins in the folder CWD (`sturnus_mail::help::More::intro`): empty while no
/// deck runs here. It reads two small files of the mail home (the deck's view of the sessions, and the counts) and
/// nothing else of the deck's: no record is opened and no deck is waited for.
pub fn intro(me: &str, cwd: Option<&str>) -> String {
    let Some(deck) = sturnus_mail::deck() else {
        return String::new();
    };
    let counts = sturnus_mail::path(&[FILE])
        .ok()
        .and_then(|p| read_small(&p));
    let mine = sturnus_mail::deck_session(Some(&deck), me);
    let project = mine
        .get("project")
        .and_then(|p| p.get("path"))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let here = cwd.filter(|c| !c.is_empty()).map(py::realpath);
    said(counts.as_ref(), project.as_deref(), here.as_deref())
}

/// What the person wrote for their agents on the page (brief 61), as the session ME is told it last as it begins in
/// CWD: everywhere's words, then its project's, then the documents they listed for the project (brief 69). From the
/// settings, as the person's own files of instructions are: no file of the mail home is taken for their word. Empty
/// where there are none, and while no deck runs here.
pub fn persons_words(me: &str, cwd: Option<&str>) -> String {
    let Some(deck) = sturnus_mail::deck() else {
        return String::new();
    };
    let mine = sturnus_mail::deck_session(Some(&deck), me);
    let project = mine
        .get("project")
        .and_then(|p| p.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let here = cwd.filter(|c| !c.is_empty()).map(py::realpath);
    let places = [project, here.as_deref().unwrap_or("")];
    let cfg = crate::config::config();
    words_told(&crate::prefs::words_for(&cfg, &places))
        + &crate::material::told(&crate::prefs::material_for(&cfg, &places))
}

/// Everywhere's words and a project's as a session is told them, whose words they are said first.
fn words_told((all, mine): &(String, String)) -> String {
    if all.is_empty() && mine.is_empty() {
        return String::new();
    }
    let mut out = "\nThe person's standing words for every agent, written by them on Sturnus's page (what they say in this session goes before these):".to_string();
    for (what, text) in [("", all), ("For this project: ", mine)] {
        if !text.is_empty() {
            out += &format!("\n{what}{text}");
        }
    }
    out
}
