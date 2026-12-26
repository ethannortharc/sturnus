//! A piece changed where it stands: a section or a note written anew or taken out, a definition given another model.
//!
//! A file is written only while it is still what was read of it (its `mark`), whole or not at all; a link stays one,
//! and what it leads to is changed. What it was is kept first (`Kept`), so that the last change can be undone, as long
//! as nothing else was written there since.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};
use sturnus_base::{front, py, toml};

use crate::found::{Piece, What, links, mark, word};

/// Changes that can be undone, at most: older ones are let go with their copies.
const CHANGES: usize = 30;

/// Why a change was not made.
#[derive(Debug)]
pub enum Why {
    /// The file is not what was read of it: something else has written it since.
    Changed(String),
    /// It cannot be changed from here: not plain text, something hidden in it, no such line.
    Shut(String),
    /// There is nothing to undo.
    Nothing,
    Failed(String, std::io::Error),
}

/// A file to be TEXT from now on (None: to be gone), which WAS that until now (`mark`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    pub was: String,
    pub text: Option<String>,
}

fn text_of(file: &str, was: &str) -> Result<String, Why> {
    let bytes = std::fs::read(file).map_err(|e| Why::Failed(file.into(), e))?;
    if mark(&bytes) != was {
        return Err(Why::Changed(file.into()));
    }
    String::from_utf8(bytes).map_err(|_| Why::Shut(file.into()))
}

/// What makes P, a section, a note or a definition, NEW: '' takes a section out.
pub fn write(p: &Piece, new: &str) -> Result<Vec<Change>, Why> {
    if !p.open {
        return Err(Why::Shut(p.file.clone()));
    }
    let text = text_of(&p.file, &p.mark)?;
    let (from, to) = p.span;
    if to > text.len() || !text.is_char_boundary(from) || !text.is_char_boundary(to) {
        return Err(Why::Shut(p.file.clone()));
    }
    Ok(vec![Change {
        file: p.file.clone(),
        was: p.mark.clone(),
        text: Some(with(&text, p.span, new)),
    }])
}

/// What takes P out: a section from its file; a note with its file, and what the index has of it.
pub fn drop(p: &Piece) -> Result<Vec<Change>, Why> {
    match p.what {
        What::Text => write(p, ""),
        What::Note => {
            let mut out = vec![];
            if !p.index.is_empty() {
                let bytes = std::fs::read(&p.index).map_err(|e| Why::Failed(p.index.clone(), e))?;
                let was = mark(&bytes);
                let list = String::from_utf8(bytes).map_err(|_| Why::Shut(p.index.clone()))?;
                out.push(Change {
                    file: p.index.clone(),
                    was,
                    text: Some(unlisted(&list, &py::basename(&p.file))),
                });
            }
            out.push(Change {
                file: p.file.clone(),
                was: p.mark.clone(),
                text: None,
            });
            Ok(out)
        }
        _ => Err(Why::Shut(p.file.clone())),
    }
}

/// What gives P, the definition of a sub-agent, MODEL and EFFORT ('': it names none).
pub fn set(p: &Piece, model: &str, effort: &str) -> Result<Vec<Change>, Why> {
    if p.what != What::Agent {
        return Err(Why::Shut(p.file.clone()));
    }
    let mut text = text_of(&p.file, &p.mark)?;
    let codex = p.file.ends_with(".toml");
    let fields = if codex {
        [("model", model), ("model_reasoning_effort", effort)]
    } else {
        [("model", model), ("effort", effort)]
    };
    for (key, v) in fields {
        let had = match codex {
            true => toml::get(&text, key).unwrap_or_default(),
            false => front::head(&text)
                .map(|h| word(&front::fields(h), key))
                .unwrap_or_default(),
        };
        if had == v {
            continue;
        }
        let new = match (codex, v) {
            (false, _) => field(&text, key, v),
            (true, "") => toml::without(&text, key),
            (true, _) => toml::set(&text, key, v),
        };
        text = new.ok_or_else(|| Why::Shut(p.file.clone()))?;
    }
    Ok(vec![Change {
        file: p.file.clone(),
        was: p.mark.clone(),
        text: Some(text),
    }])
}

/// TEXT with NEW in the place of the part of it at SPAN; how the part ended, in empty lines or in no line's end, stays.
fn with(text: &str, span: (usize, usize), new: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new = new.replace("\r\n", "\n");
    let new = new.trim_matches('\n');
    let ends = ['\r', '\n'];
    let (before, old, after) = (&text[..span.0], &text[span.0..span.1], &text[span.1..]);
    if new.trim().is_empty() {
        let kept = before.trim_end_matches(ends);
        return match after.trim_start_matches(ends) {
            "" if kept.is_empty() => String::new(),
            "" => format!("{kept}{nl}"),
            after => format!("{before}{after}"),
        };
    }
    let mut out = before.to_string();
    if !out.is_empty() && !out.ends_with(['\n', '\u{feff}']) {
        out += nl;
    }
    out += &new.replace('\n', nl);
    let end = &old[old.trim_end_matches(ends).len()..];
    out += end;
    if !after.is_empty() {
        // (a heading with a line under it would take the last line before it for its own)
        let least = if after.starts_with('#') { 1 } else { 2 };
        out += &nl.repeat(least - end.matches('\n').count().min(least));
    }
    out + after
}

/// The index LIST without the note NAME: the line that leads to it is taken out; one that leads to others too keeps
/// those, and what it says of them.
fn unlisted(list: &str, name: &str) -> String {
    let parts = |c: char| !c.is_alphanumeric();
    let mut out = String::new();
    for line in list.split_inclusive('\n') {
        let mut l = line.to_string();
        loop {
            let all = links(&l);
            let Some(n) = all.iter().position(|(_, _, to)| to == name) else {
                out += &l;
                break;
            };
            if all.iter().all(|(_, _, to)| to == name) {
                break;
            }
            let at = all[n].0.clone();
            let cut = match all.get(n + 1) {
                Some((next, ..)) => at.start..next.start,
                // (the last of them: what the line says after it is said of it, or of all where the one before has
                // no words of its own)
                None => {
                    let had = all[n - 1].0.end;
                    let words = l[had..at.start].trim_end_matches([
                        ' ', '\t', '·', ',', '，', '、', ';', '；', '/', '|', '&', '+',
                    ]);
                    if words.chars().all(parts) {
                        had..at.end
                    } else {
                        had + words.len()..l.trim_end_matches(['\r', '\n']).len()
                    }
                }
            };
            l.replace_range(cut, "");
        }
    }
    out
}

/// TEXT with the field KEY of its front matter V (''; without it), all else as it is, a comment after it too. None: it
/// has no front matter, or none that is a field a line; or V is no word that stands there by itself.
pub fn field(text: &str, key: &str, v: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._:/@+-[]".contains(c);
    if !v.chars().all(plain) || v.starts_with(['-', '[', '@', ':']) {
        return None;
    }
    let head = front::head(text)?;
    let from = head.as_ptr() as usize - text.as_ptr() as usize;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // (all fields may be set in alike)
    let first = (head.lines()).find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    if first.is_some() && front::fields(head).is_empty() {
        return None;
    }
    let lead = first.map_or("", |l| &l[..l.len() - l.trim_start().len()]);
    let (mut out, mut mine, mut done) = (String::new(), false, false);
    for l in head.split_inclusive('\n') {
        let own = l.strip_prefix(lead).filter(|l| !l.starts_with([' ', '\t']));
        if let Some(l) = own {
            let named = l.split_once(':').filter(|(k, _)| front::key(k) == key);
            mine = named.is_some();
            if let Some((k, had)) = named
                && !done
                && !v.is_empty()
            {
                let said = had.trim_end();
                let note = said.find(" #").map_or("", |n| &said[n..]);
                out += &format!("{lead}{k}: {v}{note}{nl}");
            }
            done |= mine;
        }
        if !mine {
            out += l;
        }
    }
    if !done && !v.is_empty() {
        out += &format!("{lead}{key}: {v}{nl}");
    }
    let new = format!("{}{out}{}", &text[..from], &text[from + head.len()..]);
    let is = word(&front::fields(front::head(&new)?), key) == v;
    let fields = |h| front::fields(h).into_iter().filter(|(k, ..)| k != key);
    let rest = fields(&out).eq(fields(head));
    (is && rest).then_some(new)
}

/// What stands at a place: a text, a link to another, or nothing.
#[derive(Clone, Debug)]
enum There {
    Text(Vec<u8>),
    Link(String),
    Nothing,
}

impl There {
    fn put(&self, file: &str) -> std::io::Result<()> {
        match self {
            There::Text(bytes) => put(Path::new(file), bytes),
            There::Link(to) => std::os::unix::fs::symlink(to, file),
            There::Nothing => std::fs::remove_file(file),
        }
    }
}

/// The folder what was changed is kept in, as it was, and the list of the changes (`changes.json`).
#[derive(Clone, Debug)]
pub struct Kept {
    pub dir: PathBuf,
}

impl Kept {
    fn list(&self) -> Vec<Value> {
        sturnus_base::get(self.dir.join("changes.json"))
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    /// The last change that can be undone: `{at, what, files: [{file, real, copy, now}]}`.
    pub fn last(&self) -> Option<Value> {
        self.list().pop()
    }

    /// Each file made what it is to be, and LIST the list of the changes: all of it or nothing. FILES: each with what
    /// stands there now, and what is to.
    fn all(&self, files: &[(String, There, There)], list: &[Value]) -> Result<(), Why> {
        let mut done = 0;
        let made = files.iter().try_for_each(|(file, _, to)| {
            to.put(file).map_err(|e| Why::Failed(file.clone(), e))?;
            done += 1;
            Ok(())
        });
        let made = made.and_then(|()| self.write(list).map_err(|e| self.why(e)));
        if made.is_err() {
            for (file, was, _) in files[..done].iter().rev() {
                let _ = was.put(file);
            }
        }
        made
    }

    fn why(&self, e: std::io::Error) -> Why {
        Why::Failed(self.dir.to_string_lossy().into_owned(), e)
    }

    /// CHANGES made, all or none, what the files were kept first. WHAT says what it was, for the person.
    pub fn make(&self, what: &str, changes: &[Change], now: f64) -> Result<(), Why> {
        let _one = one();
        let mut had = vec![];
        for c in changes {
            let bytes = std::fs::read(&c.file).map_err(|e| Why::Failed(c.file.clone(), e))?;
            if mark(&bytes) != c.was {
                return Err(Why::Changed(c.file.clone()));
            }
            had.push(bytes);
        }
        let (mut files, mut todo) = (vec![], vec![]);
        make_dir(&self.dir).map_err(|e| self.why(e))?;
        for (n, (c, bytes)) in changes.iter().zip(had).enumerate() {
            let copy = format!("{now:.6}-{n}");
            put(&self.dir.join(&copy), &bytes).map_err(|e| self.why(e))?;
            let new = c.text.as_ref().map(|t| mark(t.as_bytes()));
            let real = py::realpath(&c.file);
            let mut row =
                json!({"file": c.file, "real": real, "copy": copy, "now": new.unwrap_or_default()});
            // (a link that goes: what it leads to stays where it is, and it comes back a link)
            let link = std::fs::read_link(&c.file)
                .ok()
                .filter(|_| c.text.is_none());
            let link = link.and_then(|to| to.to_str().map(String::from));
            if let Some(to) = &link {
                row["link"] = json!(to);
            }
            files.push(row);
            let to = c.text.as_ref().map(|t| There::Text(t.as_bytes().to_vec()));
            todo.push((
                c.file.clone(),
                link.map_or(There::Text(bytes), There::Link),
                to.unwrap_or(There::Nothing),
            ));
        }
        let mut list = self.list();
        list.push(json!({"at": now, "what": what, "files": files}));
        let old = list.len().saturating_sub(CHANGES);
        let gone: Vec<Value> = list.drain(..old).collect();
        let made = self.all(&todo, &list);
        match made {
            Ok(()) => gone.iter().for_each(|c| self.forget(c)),
            Err(_) => self.forget(&json!({"files": files})),
        }
        made
    }

    /// The last change undone, where the files are still as it left them: when it had been made.
    pub fn undo(&self) -> Result<f64, Why> {
        let _one = one();
        let mut list = self.list();
        let last = list.pop().ok_or(Why::Nothing)?;
        let mut todo = vec![];
        for f in last["files"].as_array().into_iter().flatten() {
            let of = |k: &str| f[k].as_str().unwrap_or("").to_string();
            let (file, copy, now) = (of("file"), of("copy"), of("now"));
            let is = match std::fs::read(&file) {
                Ok(bytes) if mark(&bytes) == now && py::realpath(&file) == of("real") => {
                    There::Text(bytes)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && now.is_empty() => {
                    There::Nothing
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(Why::Failed(file, e));
                }
                _ => return Err(Why::Changed(file)),
            };
            if copy.contains('/') {
                return Err(Why::Changed(file));
            }
            let was = match of("link") {
                to if to.is_empty() => std::fs::read(self.dir.join(&copy)).map(There::Text),
                to => Ok(There::Link(to)),
            };
            let was = was.map_err(|e| Why::Failed(file.clone(), e))?;
            todo.push((file, is, was));
        }
        self.all(&todo, &list)?;
        self.forget(&last);
        Ok(last["at"].as_f64().unwrap_or(0.0))
    }

    fn write(&self, list: &[Value]) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(list).map_err(std::io::Error::other)?;
        put(&self.dir.join("changes.json"), text.as_bytes())
    }

    fn forget(&self, change: &Value) {
        for f in change["files"].as_array().into_iter().flatten() {
            let copy = f["copy"].as_str().unwrap_or("");
            if !copy.is_empty() && !copy.contains('/') {
                let _ = std::fs::remove_file(self.dir.join(copy));
            }
        }
    }
}

/// One change at a time in this process.
fn one() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A folder of this person's alone: what was written for their agents is nobody else's to read.
fn make_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// BYTES put into FILE whole or not at all, with the leave to read and write it had; a link stays one.
fn put(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let at = PathBuf::from(py::realpath(&file.to_string_lossy()));
    let had = std::fs::metadata(&at).ok().map(|m| m.permissions());
    let mode = had.as_ref().map_or(0o600, |p| p.mode() & 0o777);
    let mut tmp = at.as_os_str().to_owned();
    tmp.push(format!(
        ".sturnus-{}-{:.6}",
        std::process::id(),
        sturnus_base::now()
    ));
    let tmp = PathBuf::from(tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    let done = f
        .write_all(bytes)
        .and_then(|()| had.map_or(Ok(()), |p| std::fs::set_permissions(&tmp, p)))
        .and_then(|()| std::fs::rename(&tmp, &at));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_written_anew_with_an_empty_line_before_the_next() {
        let t = "# T\n\n## A\n\na\n\n## B\n\nb\n";
        let a = (5, t.find("## B").unwrap());
        assert_eq!(
            with(t, a, "## A\n\nnew\n\n"),
            "# T\n\n## A\n\nnew\n\n## B\n\nb\n"
        );
        assert_eq!(with(t, a, "\n"), "# T\n\n## B\n\nb\n");
        let b = (t.find("## B").unwrap(), t.len());
        assert_eq!(with(t, b, "## B\r\nx"), "# T\n\n## A\n\na\n\n## B\nx\n");
        assert_eq!(with(t, b, ""), "# T\n\n## A\n\na\n");
        assert_eq!(with("a\r\n\r\nb", (0, 5), "x\ny"), "x\r\ny\r\n\r\nb");
        assert_eq!(with("a", (0, 1), ""), "");
        // (how it ended stays: in no line's end, in several, in one before a heading; spaces at a line's end too)
        assert_eq!(with("## A\na", (0, 6), "## A\nb"), "## A\nb");
        assert_eq!(with("a\n\n\n## B\n", (0, 4), "b  "), "b  \n\n\n## B\n");
        assert_eq!(with("a\n## B\n", (0, 2), "b"), "b\n## B\n");
        // (but a line under its last one would make a heading of that)
        assert_eq!(
            with("# A\nB\n---\n", (0, 4), "# A\nc"),
            "# A\nc\n\nB\n---\n"
        );
    }

    #[test]
    fn a_line_of_the_index_that_leads_to_others_too_keeps_those() {
        let of = |line: &str, name: &str| unlisted(&format!("# M\n{line}\n- [Z](z.md)\n"), name);
        for (line, name, want) in [
            ("- [A](a.md) — a word", "a.md", ""),
            ("- [A](./a.md)", "a.md", ""),
            ("- [A](a.md), [again](a.md)", "a.md", ""),
            ("- [A](a.md) · [B](b.md)", "a.md", "- [B](b.md)\n"),
            ("- [A](a.md) · [B](b.md)", "b.md", "- [A](a.md)\n"),
            (
                "- [A](a.md) — one · [B](b.md) — two",
                "a.md",
                "- [B](b.md) — two\n",
            ),
            (
                "- [A](a.md) — one · [B](b.md) — two",
                "b.md",
                "- [A](a.md) — one\n",
            ),
            (
                "- [A](a.md), [B](b.md) — both",
                "b.md",
                "- [A](a.md) — both\n",
            ),
            (
                "- [A](a.md) / [B](b.md) / [C](c.md)",
                "b.md",
                "- [A](a.md) / [C](c.md)\n",
            ),
            (
                "- [B](b.md) and what is not a.md",
                "a.md",
                "- [B](b.md) and what is not a.md\n",
            ),
        ] {
            assert_eq!(
                of(line, name),
                format!("# M\n{want}- [Z](z.md)\n"),
                "{line} {name}"
            );
        }
        assert_eq!(
            unlisted("- [A](a.md) · [B](b.md)\r\n", "b.md"),
            "- [A](a.md)\r\n"
        );
    }

    #[test]
    fn a_field_of_the_head_is_set_and_the_rest_stays() {
        let t = "---\nname: w\nmodel: old\n  more\neffort: high\n---\n\nmodel: text\n";
        for (key, v, want) in [
            (
                "model",
                "opus",
                "---\nname: w\nmodel: opus\neffort: high\n---\n\nmodel: text\n",
            ),
            (
                "model",
                "",
                "---\nname: w\neffort: high\n---\n\nmodel: text\n",
            ),
            (
                "color",
                "red",
                "---\nname: w\nmodel: old\n  more\neffort: high\ncolor: red\n---\n\nmodel: text\n",
            ),
        ] {
            assert_eq!(field(t, key, v).as_deref(), Some(want), "{key} {v}");
        }
        assert_eq!(field("no head", "model", "opus"), None);
        assert_eq!(field(t, "model", "a: b"), None);
        assert!(field(t, "model", "opus[1m]").is_some());
        // (however it is written there: with a comment after it, all fields set in, in quotes, with other line ends)
        for (had, v, want) in [
            ("model: a # why", "b", "model: b # why"),
            ("# model: x\nmodel: \"a\"", "b", "# model: x\nmodel: b"),
            (
                "  name: w\n  model: a\n    more",
                "b",
                "  name: w\n  model: b",
            ),
            ("  name: w", "b", "  name: w\n  model: b"),
            ("\"name\": w\n'model' : a", "b", "\"name\": w\n'model' : b"),
            ("name: w\r\nmodel: a", "b", "name: w\r\nmodel: b"),
            ("model: a # why\nname: w", "", "name: w"),
        ] {
            let of = |head: &str| match head.contains("\r\n") {
                true => format!("---\r\n{head}\r\n---\r\nx\r\n"),
                false => format!("---\n{head}\n---\nx\n"),
            };
            assert_eq!(field(&of(had), "model", v), Some(of(want)), "{had}");
        }
        // (a head that is no field a line)
        assert_eq!(field("---\n{name: w}\n---\n", "model", "b"), None);
    }
}
