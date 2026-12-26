//! The rules files hold, found: the agents' instruction files a piece a section, the notes Claude Code keeps of what
//! the person told it, the definitions of sub-agents, and what the agents' own settings say of models, reviews and
//! sub-agents. In the agents' own folders (`everywhere`) and in one folder (`folder`), a project's or a workspace's.
//!
//! Only the files both agents read by themselves are looked for, at the places they look at; no folder is walked but
//! theirs, none that is shut (`paths::is_shut_real`) is looked into, and nothing found is kept.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use sha1::{Digest, Sha1};
use sturnus_base::text::hide_secrets;
use sturnus_base::{front, paths, py, toml};

use crate::heads;
use crate::speak::{self, Fences, Line, Named};

/// Bytes a file is read of at most: a larger one is no list of rules.
const FILE_MOST: u64 = 256 << 10;
/// Files of one folder of rules or notes that are read, and pieces taken of one file.
const FILES_MOST: usize = 500;
const PIECES_MOST: usize = 200;
/// How far an import leads to another (Claude Code's own bound).
const HOPS: usize = 4;
/// Characters of a piece's first words.
const FIRST: usize = 160;

/// What a session reads of a memory's index at its start, at most: lines, and bytes.
pub const INDEX_LINES: usize = 200;
pub const INDEX_BYTES: usize = 25_000;

/// Where the agents keep what is theirs: Claude Code's folder and Codex's.
#[derive(Clone, Debug)]
pub struct Homes {
    pub home: PathBuf,
    pub claude: PathBuf,
    pub codex: PathBuf,
}

/// What a piece is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// A section of a file of instructions.
    #[default]
    Text,
    /// A note Claude Code keeps of what the person told it.
    Note,
    /// The definition of a sub-agent.
    Agent,
    /// A section of a skill's instructions: only one that names a model for reviews or for sub-agents.
    Skill,
    /// A line of an agent's settings.
    Setting,
}

impl What {
    pub fn word(self) -> &'static str {
        match self {
            What::Text => "text",
            What::Note => "note",
            What::Agent => "agent",
            What::Skill => "skill",
            What::Setting => "setting",
        }
    }
}

/// A piece of what is written.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// The same for the same piece, as long as its place and its name are.
    pub id: String,
    pub what: What,
    /// The file as its agent finds it, and where it really is when a link leads there ('' where none does).
    pub file: String,
    pub leads: String,
    /// The line of the file it begins on.
    pub line: usize,
    /// When the file was last written.
    pub at: f64,
    pub title: String,
    /// Its first words.
    pub first: String,
    /// What is said in it, secrets hidden, and what stands over that: a section's heading, the front matter of a note
    /// or of a definition. Both together are all of it.
    pub text: String,
    pub head: String,
    /// Which agents read it by themselves, and whether only when it is wanted (a note, a rule for some paths).
    pub claude: bool,
    pub codex: bool,
    pub wanted: bool,
    /// The file that brings this one in ('' for one read of itself).
    pub via: String,
    /// What it is about, and the models it names for reviews and for sub-agents (`speak::says`).
    pub about: Vec<&'static str>,
    pub review: Vec<Named>,
    pub subs: Vec<Named>,
    /// The model and the effort a definition names; the value of a setting is its `model`.
    pub model: String,
    pub effort: String,
    /// It can be changed from here: plain text, nothing in it hidden, in a file that can be written.
    pub open: bool,
    /// The part of the file it is, in bytes, and what the whole file was as it was read (`mark`).
    pub span: (usize, usize),
    pub mark: String,
    /// The index that lists a note ('' for one no index lists), of the note's own folder; where it really is, for one
    /// that is a link.
    pub index: String,
    pub index_leads: String,
}

impl Piece {
    /// What stands for the file as it was read, for who changes it later: its bytes, and after a `-` where a link leads,
    /// its own or that of the index it is listed in. (It may lead to another file by then, one that says the same.)
    pub fn seen(&self) -> String {
        self.seen_as(&self.mark)
    }

    /// The same, were the file's bytes those of MARK.
    pub fn seen_as(&self, bytes: &str) -> String {
        if self.leads.is_empty() && self.index_leads.is_empty() {
            return bytes.into();
        }
        let to = format!("{}\0{}", self.leads, self.index_leads);
        format!("{bytes}-{}", &mark(to.as_bytes())[..8])
    }
}

/// How full the index of a memory is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub file: String,
    pub lines: usize,
    pub bytes: usize,
}

/// What was found at one place.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub pieces: Vec<Piece>,
    pub index: Option<Index>,
}

/// A file as it was read.
struct Read {
    file: String,
    leads: String,
    text: String,
    at: f64,
    mark: String,
    /// its bytes are text, and it can be written
    open: bool,
}

/// What stands for the bytes of a file: another where one of them is changed.
pub fn mark(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .take(10)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether nothing at P is looked at: asked before anything is that would follow a link there.
fn shut(p: &Path) -> bool {
    p.to_str().is_none_or(paths::is_shut_real)
}

fn is_file(p: &Path) -> bool {
    !shut(p) && p.is_file()
}

fn read(at: &Path) -> Option<Read> {
    let file = at.to_str()?.to_string();
    if shut(at) {
        return None;
    }
    let m = std::fs::metadata(at).ok()?;
    if !m.is_file() || m.len() > FILE_MOST {
        return None;
    }
    let bytes = std::fs::read(at).ok()?;
    let real = py::realpath(&file);
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH);
    let mark = mark(&bytes);
    let (text, whole) = match String::from_utf8(bytes) {
        Ok(t) => (t, true),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), false),
    };
    Some(Read {
        open: whole && !m.permissions().readonly(),
        leads: if real == file { String::new() } else { real },
        at: at.map_or(0.0, |d| d.as_secs_f64()),
        file,
        text,
        mark,
    })
}

impl Read {
    /// The piece of it at SPAN, called TITLE, the NTHth of that name.
    fn piece(&self, what: What, title: &str, span: (usize, usize), nth: usize) -> Piece {
        let raw = &self.text[span.0..span.1];
        let text = hide_secrets(raw);
        let of = format!("{}\0{}\0{title}\0{nth}", self.file, what.word());
        Piece {
            id: mark(of.as_bytes())[..12].to_string(),
            what,
            file: self.file.clone(),
            leads: self.leads.clone(),
            line: self.text[..span.0].matches('\n').count() + 1,
            at: self.at,
            title: hide_secrets(title),
            first: speak::first(&text, FIRST),
            open: self.open && text == raw,
            text,
            span,
            mark: self.mark.clone(),
            ..Piece::default()
        }
    }
}

/// What stands in PIECE looked through for what it is about.
fn spoken(mut p: Piece) -> Piece {
    let s = speak::says(&p.title, &p.first, &p.text);
    (p.about, p.review, p.subs) = (s.about, s.review, s.subs);
    p
}

/// A part of a Markdown text: its title ('' for what stands before the first), and where it is.
#[derive(Debug, PartialEq)]
pub struct Section {
    pub title: String,
    pub span: (usize, usize),
}

/// TEXT, a file of instructions, a part a section: by its highest headings, below the one that is the title of the
/// whole. What stands before the first of them is a part by itself, under that title. Its front matter is none.
pub fn sections(text: &str) -> Vec<Section> {
    // (a first line `---` with an empty one under it is a line across the page: no front matter begins there)
    let bare = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut first = bare.lines().map(str::trim_end);
    let drawn = first.next() == Some("---") && first.next() == Some("");
    let body = text.len() - if drawn { bare } else { front::body(text) }.len();
    let mut heads = heads::headings(&text[body..]);
    heads.iter_mut().for_each(|h| h.1 += body);
    // (one heading over all others is the title of the file)
    let top = heads.iter().map(|h| h.0).min().unwrap_or(0);
    let over = heads.iter().filter(|h| h.0 == top).count() == 1
        && heads.len() > 1
        && heads.first().is_some_and(|h| h.0 == top);
    let mut whole = String::new();
    if over {
        whole = heads.remove(0).2;
    }
    let top = heads.iter().map(|h| h.0).min().unwrap_or(0);
    heads.retain(|h| h.0 == top);
    let ends = heads
        .iter()
        .skip(1)
        .map(|h| h.1)
        .chain(std::iter::once(text.len()));
    let parts = heads
        .iter()
        .zip(ends)
        .map(|((_, from, title), to)| Section {
            title: title.clone(),
            span: (*from, to),
        });
    let before = (body, heads.first().map_or(text.len(), |h| h.1));
    let says = !speak::first(&text[before.0..before.1], FIRST).is_empty();
    let first = says.then_some(Section {
        title: whole,
        span: before,
    });
    first.into_iter().chain(parts).take(PIECES_MOST).collect()
}

/// The pieces of a file of instructions; one with no title goes by the file's name.
fn texts(r: &Read, what: What) -> Vec<Piece> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out = vec![];
    for s in sections(&r.text) {
        let n = seen.entry(s.title.clone()).or_default();
        let mut p = r.piece(what, &s.title, s.span, *n);
        *n += 1;
        if p.title.is_empty() {
            p.title = py::basename(&r.file);
        }
        // (its heading says what it is about too)
        let mut p = spoken(p);
        let under = p.text.split_off(heads::titled(&p.text));
        p.head = std::mem::replace(&mut p.text, under);
        out.push(p);
    }
    out
}

/// The files TEXT (a file of instructions of Claude Code's at FILE) brings in: `@path`, outside of code.
fn imports(text: &str, file: &Path, home: &Path) -> Vec<PathBuf> {
    static AT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:^|\s)@([^\s`@]+)").expect("a pattern of ours"));
    static CODE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"`[^`]*`").expect("a pattern of ours"));
    let (mut out, mut fences) = (vec![], Fences::default());
    for line in text.lines() {
        if fences.of(line) != Line::Words || !line.contains('@') {
            continue;
        }
        for c in AT.captures_iter(&CODE.replace_all(line, "")) {
            let named = c[1].trim_end_matches(['.', ',', ';', ':', ')', '。', '，', '；', '）']);
            let to = match named.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => file.parent().unwrap_or(Path::new("/")).join(named),
            };
            if is_file(&to) && !out.contains(&to) {
                out.push(to);
            }
        }
    }
    out
}

/// The names in DIR, in order, and whether each is a folder; none of one that is shut or is not there.
fn names(dir: &Path) -> Vec<(PathBuf, bool)> {
    if shut(dir) {
        return vec![];
    }
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut out: Vec<(PathBuf, bool)> = all
        .map(|e| {
            let at = e.path();
            let folder = match e.file_type() {
                Ok(t) if !t.is_symlink() => t.is_dir(),
                _ => !shut(&at) && at.is_dir(),
            };
            (at, folder)
        })
        .collect();
    out.sort();
    out
}

/// The files that end in END in DIR, and in the folders in it, DEEP of them deep: each folder is gone into once,
/// whatever leads to it.
fn files(dir: &Path, end: &str, deep: usize) -> Vec<PathBuf> {
    let (mut out, mut been) = (vec![], HashSet::new());
    let mut next = vec![(dir.to_path_buf(), deep)];
    'all: while let Some((dir, deep)) = next.pop() {
        if shut(&dir) || !been.insert(py::realpath(&dir.to_string_lossy())) {
            continue;
        }
        for (p, folder) in names(&dir) {
            if out.len() >= FILES_MOST || been.len() >= FILES_MOST {
                break 'all;
            }
            if folder && deep > 0 {
                next.push((p, deep - 1));
            } else if !folder && p.to_str().is_some_and(|p| p.ends_with(end)) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// What is gathered at one place: a file that two names lead to is one, read by those who read either.
#[derive(Default)]
struct Gathered {
    pieces: Vec<Piece>,
    /// where each file read really is, and the pieces it gave
    seen: Vec<(String, std::ops::Range<usize>)>,
}

impl Gathered {
    fn text(&mut self, at: &Path, claude: bool, codex: bool, via: &str) -> Option<String> {
        let r = read(at)?;
        let real = if r.leads.is_empty() {
            r.file.clone()
        } else {
            r.leads.clone()
        };
        if let Some((_, of)) = self.seen.iter().find(|(f, _)| *f == real) {
            for p in &mut self.pieces[of.clone()] {
                (p.claude, p.codex) = (p.claude || claude, p.codex || codex);
            }
            return None;
        }
        let from = self.pieces.len();
        let mut new = texts(&r, What::Text);
        // (a rule for some paths is read once a file there is)
        let fields = front::head(&r.text).map(front::fields).unwrap_or_default();
        let some = fields
            .iter()
            .any(|(k, v, under)| k == "paths" && !(v.trim().is_empty() && under.trim().is_empty()));
        for p in &mut new {
            (p.claude, p.codex, p.via) = (claude, codex, via.to_string());
            p.wanted = some;
        }
        self.pieces.extend(new);
        self.seen.push((real, from..self.pieces.len()));
        Some(r.text)
    }

    /// A file of Claude Code's own, and what it brings in. Whether it is there.
    fn claude(&mut self, at: &Path, homes: &Homes) -> bool {
        if !is_file(at) {
            return false;
        }
        let mut next = vec![(at.to_path_buf(), String::new(), HOPS)];
        while let Some((at, via, hops)) = next.pop() {
            let Some(text) = self.text(&at, true, false, &via) else {
                continue;
            };
            if hops == 0 {
                continue;
            }
            let by = at.to_string_lossy().into_owned();
            for to in imports(&text, &at, &homes.home).into_iter().rev() {
                next.push((to, by.clone(), hops - 1));
            }
        }
        true
    }

    /// The definitions of sub-agents and the skills in DOT (a folder of Claude Code's: `.claude`).
    fn claude_more(&mut self, dot: &Path) {
        for f in files(&dot.join("rules"), ".md", 3) {
            self.text(&f, true, false, "");
        }
        for f in files(&dot.join("agents"), ".md", 1) {
            self.pieces.extend(read(&f).map(|r| agent_md(&r)));
        }
        self.skills(&dot.join("skills"), true, false);
    }

    /// The same of Codex's folder.
    fn codex_more(&mut self, dot: &Path) {
        for f in files(&dot.join("agents"), ".toml", 1) {
            self.pieces.extend(read(&f).and_then(|r| agent_toml(&r)));
        }
        self.skills(&dot.join("skills"), false, true);
    }

    /// Of the skills in DIR the sections that name a model for reviews or for sub-agents.
    fn skills(&mut self, dir: &Path, claude: bool, codex: bool) {
        for (d, _) in names(dir).into_iter().take(FILES_MOST) {
            let Some(r) = read(&d.join("SKILL.md")) else {
                continue;
            };
            for mut p in texts(&r, What::Skill) {
                if p.review.is_empty() && p.subs.is_empty() {
                    continue;
                }
                (p.claude, p.codex, p.wanted) = (claude, codex, true);
                self.pieces.push(p);
            }
        }
    }
}

/// The word the field K of FIELDS has, by itself: without a comment after it.
pub(crate) fn word(fields: &[front::Field], k: &str) -> String {
    let v = front::value(fields, k);
    let v = v.split(" #").next().unwrap_or("").trim();
    v.trim_matches(['"', '\'']).to_string()
}

/// The links of LINE to notes beside it: where each stands, what it is called, and the name of the note.
pub(crate) fn links(line: &str) -> Vec<(Range<usize>, String, String)> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[([^\[\]]*)\]\((?:\./)?([^()\s/]+\.md)\)").expect("a pattern of ours")
    });
    let all = LINK.captures_iter(line).filter_map(|c| {
        let at = c.get(0)?.range();
        Some((at, c[1].to_string(), c[2].to_string()))
    });
    all.collect()
}

/// The definition of a sub-agent of Claude Code's.
fn agent_md(r: &Read) -> Piece {
    let fields = front::head(&r.text).map(front::fields).unwrap_or_default();
    let of = |k: &str| front::value(&fields, k);
    let on = |k: &str| hide_secrets(&word(&fields, k));
    let name = Some(of("name")).filter(|n| !n.is_empty());
    let title = name.unwrap_or_else(|| py::basename(&r.file).trim_end_matches(".md").to_string());
    let at = r.text.len() - front::body(&r.text).len();
    let mut p = r.piece(What::Agent, &title, (0, r.text.len()), 0);
    (p.head, p.text) = parted(&p.text, at);
    p.first = speak::cut(&hide_secrets(&of("description")), FIRST);
    (p.model, p.effort, p.claude) = (on("model"), on("effort"), true);
    p.about = vec!["subs"];
    p
}

/// Of Codex's.
fn agent_toml(r: &Read) -> Option<Piece> {
    let of = |k: &str| hide_secrets(&toml::get(&r.text, k).unwrap_or_default());
    let title = Some(of("name")).filter(|n| !n.is_empty());
    let title =
        title.unwrap_or_else(|| py::basename(&r.file).trim_end_matches(".toml").to_string());
    let mut p = r.piece(What::Agent, &title, (0, r.text.len()), 0);
    p.first = speak::cut(&of("description"), FIRST);
    (p.model, p.effort, p.codex) = (of("model"), of("model_reasoning_effort"), true);
    p.about = vec!["subs"];
    Some(p)
}

/// TEXT, secrets hidden, parted where its head ends (HEAD bytes of it before anything was hidden): the head by itself.
fn parted(text: &str, head: usize) -> (String, String) {
    let body = front::body(text);
    let at = if head == 0 {
        0
    } else {
        text.len() - body.len()
    };
    (text[..at].to_string(), text[at..].to_string())
}

/// The folder Claude Code keeps its notes of the folder F in: named after it, every letter and digit as it is and all
/// else a dash.
pub fn memory_of(homes: &Homes, f: &str) -> PathBuf {
    let dash = |c: char| {
        let own = c.is_ascii_alphanumeric();
        std::iter::repeat_n(
            if own { c } else { '-' },
            if own { 1 } else { c.len_utf16() },
        )
    };
    let name: String = f.chars().flat_map(dash).collect();
    homes.claude.join("projects").join(name).join("memory")
}

/// The notes of DIR that keep what the person told an agent of themselves and of how to work (their types: `user`,
/// `feedback`), with the line the index has for each; and the index.
fn notes(dir: &Path) -> (Vec<Piece>, Option<Index>) {
    let list = read(&dir.join("MEMORY.md"));
    let mut said: HashMap<String, (String, String)> = HashMap::new();
    for l in list.iter().flat_map(|r| r.text.lines()) {
        // (what is said of each stands between it and the next)
        let all = links(l);
        let ends = all.iter().skip(1).map(|(at, ..)| at.start);
        for ((at, title, name), to) in all.iter().zip(ends.chain([l.len()])) {
            let hook = l[at.end..to].trim_matches([' ', '\t', '—', '–', ':', '-', '·']);
            let said = said.entry(name.clone());
            said.or_insert((speak::plain(title), speak::plain(hook)));
        }
    }
    let index_leads = list.as_ref().map_or(String::new(), |r| r.leads.clone());
    let index = list.map(|r| Index {
        lines: r.text.lines().count(),
        bytes: r.text.len(),
        file: r.file,
    });
    let mut out = vec![];
    let all = names(dir).into_iter().filter_map(|(f, _)| {
        let name = f.file_name()?.to_string_lossy().into_owned();
        (name.ends_with(".md") && name != "MEMORY.md").then_some((f, name))
    });
    for (f, name) in all.take(FILES_MOST) {
        let Some(r) = read(&f) else { continue };
        let fields = front::head(&r.text).map(front::fields).unwrap_or_default();
        let mut kind = front::value(&front::under(&fields, "metadata"), "type");
        if kind.is_empty() {
            kind = front::value(&fields, "type");
        }
        // (older ones say it by their names alone)
        if kind.is_empty() {
            let of = ["feedback", "user"]
                .into_iter()
                .find(|k| name.starts_with(&format!("{k}_")) || name.starts_with(&format!("{k}-")));
            kind = of.unwrap_or("").to_string();
        }
        if !matches!(kind.as_str(), "feedback" | "user") {
            continue;
        }
        let listed = said.get(&name);
        let called = front::value(&fields, "name");
        let title = match listed {
            Some((t, _)) => t.clone(),
            None if !called.is_empty() => called,
            None => name.trim_end_matches(".md").to_string(),
        };
        let at = r.text.len() - front::body(&r.text).len();
        let mut p = r.piece(What::Note, &title, (0, r.text.len()), 0);
        (p.head, p.text) = parted(&p.text, at);
        let about = front::value(&fields, "description");
        let words = [
            about.as_str(),
            listed.map_or("", |(_, h)| h.as_str()),
            &speak::first(&p.text, FIRST),
        ]
        .into_iter()
        .find(|w| !w.is_empty())
        .unwrap_or("")
        .to_string();
        p.first = speak::cut(&hide_secrets(&words), FIRST);
        if listed.is_some() {
            p.index = index.as_ref().map_or(String::new(), |i| i.file.clone());
            p.index_leads = index_leads.clone();
        }
        (p.claude, p.wanted) = (true, true);
        out.push(spoken(p));
    }
    (out, index)
}

/// What the settings of Claude Code at FILE say of models, efforts, sub-agents and the language it answers in.
fn claude_settings(file: &Path) -> Vec<Piece> {
    let Some(r) = read(file) else {
        return vec![];
    };
    let Ok(Value::Object(s)) = serde_json::from_str(r.text.trim_start_matches('\u{feff}')) else {
        return vec![];
    };
    let env = s.get("env").and_then(Value::as_object);
    let mut out = vec![];
    let word = |v: &Value| match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    for (key, about) in [
        ("model", "model"),
        ("effortLevel", "model"),
        ("language", "say"),
        ("outputStyle", "say"),
    ] {
        if let Some(v) = s.get(key).filter(|v| v.is_string()) {
            out.push((key.to_string(), word(v), about));
        }
    }
    for key in [
        "CLAUDE_CODE_SUBAGENT_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
        "CLAUDE_CODE_SUBAGENT_EFFORT",
        "CLAUDE_CODE_EFFORT_LEVEL",
        "ANTHROPIC_MODEL",
    ] {
        if let Some(v) = env.and_then(|e| e.get(key)) {
            let about = if key.contains("SUBAGENT") {
                "subs"
            } else {
                "model"
            };
            out.push((format!("env.{key}"), word(v), about));
        }
    }
    let deny = s.get("permissions").and_then(|p| p.get("deny"));
    let off = (deny.and_then(Value::as_array).into_iter().flatten())
        .filter_map(Value::as_str)
        .find(|t| matches!(t.split('(').next(), Some("Agent" | "Task")));
    if let Some(t) = off {
        out.push(("permissions.deny".into(), t.to_string(), "subs"));
    }
    let of = |(key, value, about): (String, String, &'static str)| {
        set(
            &r,
            &key,
            &value,
            about,
            r.text.find(&format!("\"{}\"", key.rsplit('.').next()?)),
            true,
        )
    };
    out.into_iter().filter_map(of).collect()
}

/// What the settings of Codex at FILE say of the same.
fn codex_settings(file: &Path) -> Vec<Piece> {
    let Some(r) = read(file) else {
        return vec![];
    };
    let mut out = vec![];
    for t in toml::tables(&r.text).unwrap_or_default() {
        for l in &t.lines {
            let key = match t.name.join(".").as_str() {
                "" => l.key.clone(),
                name if !t.one_of => format!("{name}.{}", l.key),
                _ => continue,
            };
            let about = match key.as_str() {
                "model" | "model_reasoning_effort" | "service_tier" => "model",
                "review_model" => "review",
                "agents.enabled"
                | "agents.default_subagent_model"
                | "agents.default_subagent_reasoning_effort"
                | "agents.max_concurrent_threads_per_session" => "subs",
                _ => continue,
            };
            let whole = r.text[l.whole.0..l.whole.1].trim();
            let value = match l.value.and_then(|(a, z)| toml::plain(&r.text[a..z])) {
                Some(v) => v.to_string(),
                None => whole.split('#').next().unwrap_or("").trim().to_string(),
            };
            out.extend(set(&r, &key, &value, about, Some(l.from), false));
        }
    }
    out
}

/// The line of settings KEY at AT, set to VALUE, as a piece.
fn set(
    r: &Read,
    key: &str,
    value: &str,
    about: &'static str,
    at: Option<usize>,
    claude: bool,
) -> Option<Piece> {
    let value = speak::cut(&hide_secrets(value), FIRST);
    let mut p = r.piece(What::Setting, key, (at.unwrap_or(0), at.unwrap_or(0)), 0);
    (p.first, p.about, p.open) = (value.clone(), vec![about], false);
    (p.claude, p.codex) = (claude, !claude);
    let named = speak::named(&value);
    match about {
        "review" => p.review = named,
        "subs" => p.subs = named,
        _ => {}
    }
    p.model = value;
    Some(p)
}

/// What holds everywhere on this machine: the agents' own folders.
pub fn everywhere(homes: &Homes) -> Found {
    let mut g = Gathered::default();
    g.claude(&homes.claude.join("CLAUDE.md"), homes);
    for name in ["AGENTS.override.md", "AGENTS.md"] {
        let f = homes.codex.join(name);
        if is_file(&f) {
            g.text(&f, false, true, "");
            break;
        }
    }
    g.claude_more(&homes.claude);
    g.codex_more(&homes.codex);
    g.pieces
        .extend(claude_settings(&homes.claude.join("settings.json")));
    g.pieces
        .extend(codex_settings(&homes.codex.join("config.toml")));
    Found {
        pieces: g.pieces,
        index: None,
    }
}

/// What holds in the folder F, a project's or a workspace's: its own files, those of the folders above it that are
/// none of OTHERS (whose own they are), and what Claude Code keeps of it.
pub fn folder(homes: &Homes, f: &str, others: &[String]) -> Found {
    let at = Path::new(f);
    if f.is_empty() || shut(at) || !at.is_dir() {
        return Found::default();
    }
    let mut g = Gathered::default();
    // (a file of its own, or of a folder above it, by which Claude Code reads no AGENTS.md)
    let own = |dir: &Path| {
        let dot = dir.join(".claude");
        let mut all = vec![dir.join("CLAUDE.md"), dir.join("CLAUDE.local.md")];
        // (the person's own folder of Claude Code is everywhere's)
        if dot != homes.claude {
            all.insert(1, dot.join("CLAUDE.md"));
        }
        all
    };
    let mut any = false;
    for name in own(at) {
        any |= g.claude(&name, homes);
    }
    let dot = at.join(".claude");
    let mut above = vec![];
    let mut up = at.parent();
    while let Some(dir) = up {
        if shut(dir) {
            break;
        }
        any |= own(dir).iter().any(|f| is_file(f));
        if !others.iter().any(|o| Path::new(o) == dir) {
            above.push(dir.to_path_buf());
        }
        up = dir.parent();
    }
    for name in ["AGENTS.override.md", "AGENTS.md"] {
        let f = at.join(name);
        if is_file(&f) {
            g.text(&f, !any && name == "AGENTS.md", true, "");
            break;
        }
    }
    if !any {
        g.text(&dot.join("AGENTS.md"), true, false, "");
    }
    for dir in above.into_iter().rev() {
        for name in own(&dir) {
            g.claude(&name, homes);
        }
    }
    if dot != homes.claude {
        g.claude_more(&dot);
        for name in ["settings.json", "settings.local.json"] {
            g.pieces.extend(claude_settings(&dot.join(name)));
        }
    }
    let dot = at.join(".codex");
    if dot != homes.codex {
        g.codex_more(&dot);
        g.pieces.extend(codex_settings(&dot.join("config.toml")));
    }
    let (notes, index) = notes(&memory_of(homes, f));
    g.pieces.extend(notes);
    Found {
        pieces: g.pieces,
        index,
    }
}
