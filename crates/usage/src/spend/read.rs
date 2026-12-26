//! The agents' conversation files read for what their requests used (`docs/design/briefs/49-spend.md`): where they
//! are, which are new or have grown, and of each line only its usage figures, its model, its time, and the session and
//! folder it is of. Nothing of what was said is taken.
//!
//! - **Claude Code**: `<config>/projects/<folder>/<session>.jsonl`, and a session's sub-agents in
//!   `<config>/projects/<folder>/<session>/subagents/agent-<id>.jsonl` with `agent-<id>.meta.json` beside each
//!   (`agentType`: the sub-agent's kind). A line counts when it is an answer (`"type":"assistant"`) with
//!   `message.usage`, of a model that is one (`<synthetic>` is no request). One answer is written as several lines with
//!   the same `message.id`: it is counted once, by that id (`Answer::id`), in whatever file it is seen again.
//! - **Codex**: `<codex home>/sessions/**/rollout-*.jsonl`: the first line (`session_meta`) says the thread, its folder
//!   and whether it is a sub-agent's; `turn_context` the model and the service tier; `token_count` the thread's running
//!   total, counted by its growth since the line before (a line written twice adds nothing, a total that fell began
//!   anew, a file's first adds only its own request), to the model of the turn before.
//!
//! Lines are told apart by their bytes before any is parsed, and parsed only into typed fields as far as the figures
//! go: whatever else a line holds is passed over unread into memory (`IgnoredAny`), so that a line costs about its own
//! bytes whatever it holds. A file is read from where the last pass stopped, up to its last whole line, through one
//! buffer for the whole pass (never filled before a read); a line that is no JSON, a figure that is no number, a file
//! that cannot be read: passed over, never an error. A line with a figure past what one request can be
//! (`FIGURE_MOST` tokens, `SEARCHES_MOST` web searches) is no line of usage: it is passed over whole.
//!
//! The roots (a Claude Code config folder, a Codex home) and their `projects/` or `sessions/` may be links (that is
//! the person's arrangement); below them no link is followed, neither a folder nor a file. A file replaced by another
//! of the same name (another device or inode) is read anew from its beginning, as one that shrank is.

use std::collections::HashMap;
use std::fmt;
use std::io::{Read, Seek, SeekFrom};
use std::marker::PhantomData;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use memchr::memmem;
use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::day_of;
use crate::prices::{MOST, Prices, Tokens};

pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";

/// Bytes read from a file at a time.
const CHUNK: usize = 4 << 20;
/// A line longer than this is no line of usage: it is passed over unread to its end.
pub const LINE_MOST: usize = 64 << 20;
/// Files looked at in one walk, at most.
pub const FILES_MOST: usize = 200_000;
/// Characters of a folder kept, at most (it is given at most `report::KEY_MOST`).
const FOLDER_MOST: usize = 1024;
/// Tokens of one figure of one request, at most: a line with one past it is passed over.
pub const FIGURE_MOST: i64 = 2_000_000_000;
/// Web searches of one request, at most: a line with more is passed over.
pub const SEARCHES_MOST: i64 = 100_000;
/// Bytes of a string of a line taken, at most: a longer one is taken as none (no name kept is as long).
const TEXT_MOST: usize = 4096;

/// Where the agents keep their conversations: Claude Code's config folders (each with its `projects/`), and Codex's
/// homes (each with its `sessions/`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    pub claude: Vec<PathBuf>,
    pub codex: Vec<PathBuf>,
}

/// What a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A Claude Code session's own conversation.
    Main,
    /// One of its sub-agents', in `<session>/subagents/`.
    Sub,
    /// A sub-agent's beside the sessions (`agent-<id>.jsonl`, as older versions kept them): its session is the one
    /// its lines name.
    Loose,
    /// A Codex thread.
    Codex,
}

/// A file found: where, what it is, the session its name says (a Claude Code session's own and its sub-agents'), its
/// size, when it was last written, and which file it is (its device and inode).
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: String,
    pub kind: Kind,
    pub session: String,
    pub size: u64,
    pub mtime: f64,
    pub dev: u64,
    pub ino: u64,
}

impl Found {
    pub fn agent(&self) -> &'static str {
        if self.kind == Kind::Codex {
            CODEX
        } else {
            CLAUDE
        }
    }

    /// A sub-agent's file: its `.meta.json` beside it.
    pub fn meta(&self) -> Option<PathBuf> {
        (self.kind == Kind::Sub).then(|| {
            PathBuf::from(self.path.trim_end_matches(".jsonl")).with_extension("meta.json")
        })
    }
}

/// Where a file was read to, and what its lines said that later lines need: its session, its folder, the sub-agent's
/// kind ('' the session itself), and for a Codex thread the model and speed of the turn before and the running total
/// last seen. `size` and `mtime` are the file's as it was when it was last read to its end (0 when a pass stopped
/// before that): a file whose are the same has nothing new. `dev` and `ino` say which file the place is in (0: not
/// known yet): another file under the same name is read from its beginning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub path: String,
    pub agent: String,
    pub size: u64,
    pub mtime: f64,
    pub at: u64,
    pub dev: u64,
    pub ino: u64,
    pub session: String,
    pub folder: String,
    pub sub: String,
    pub model: String,
    pub speed: String,
    pub total: Option<[i64; 6]>,
    /// The file's first line was looked at (a Codex thread's `session_meta`).
    pub begun: bool,
}

impl Place {
    pub fn new(f: &Found) -> Place {
        Place {
            path: f.path.clone(),
            agent: f.agent().into(),
            session: f.session.clone(),
            sub: if matches!(f.kind, Kind::Sub | Kind::Loose) {
                "sub".into()
            } else {
                String::new()
            },
            ..Place::default()
        }
    }
}

/// What is counted under: the day, the agent, the folder, the session, the model, the sub-agent's kind ('' the
/// session itself), the tier (`long` or '') and the speed (`fast` or '').
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub day: String,
    pub agent: String,
    pub folder: String,
    pub session: String,
    pub model: String,
    pub sub: String,
    pub tier: String,
    pub speed: String,
}

/// One answer (Claude Code's, with the hash of its id when it has one) or one request's growth (Codex's).
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub id: Option<i64>,
    pub key: Key,
    pub t: Tokens,
}

/// An id as kept: 64 bits of FNV-1a over the agent and the id (the same on every machine and every build).
pub fn id_hash(agent: &str, id: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in agent.bytes().chain(std::iter::once(0)).chain(id.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h as i64
}

/// An ISO time as the agents write it (`2026-12-11T03:04:05.678Z`, a zone or none, which is UTC) in seconds.
pub fn iso_secs(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let d = |from: usize, n: usize| -> Option<i32> {
        let mut v = 0i32;
        for c in &b[from..from + n] {
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + i32::from(c - b'0');
        }
        Some(v)
    };
    if b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (y, mo, da, h, mi, se) = (
        d(0, 4)?,
        d(5, 2)?,
        d(8, 2)?,
        d(11, 2)?,
        d(14, 2)?,
        d(17, 2)?,
    );
    if y < 1970
        || !(1..=12).contains(&mo)
        || !(1..=31).contains(&da)
        || h > 23
        || mi > 59
        || se > 60
    {
        return None;
    }
    let mut t = sturnus_base::py::timegm((y, mo, da, h, mi, se)) as f64;
    let mut i = 19;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let (mut frac, mut scale) = (0.0, 0.1);
        while i < b.len() && b[i].is_ascii_digit() {
            frac += f64::from(b[i] - b'0') * scale;
            scale /= 10.0;
            i += 1;
        }
        t += frac;
    }
    match b.get(i) {
        None | Some(b'Z' | b'z') => {}
        Some(sign @ (b'+' | b'-')) => {
            let rest: Vec<u8> = b[i + 1..].iter().copied().filter(|c| *c != b':').collect();
            if rest.len() < 2 || rest.len() > 4 || !rest.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let n = |r: &[u8]| r.iter().fold(0i64, |v, c| v * 10 + i64::from(c - b'0'));
            let (hh, mm) = (
                n(&rest[..2]),
                if rest.len() > 2 { n(&rest[2..]) } else { 0 },
            );
            let off = (hh * 3600 + mm * 60) as f64;
            t += if *sign == b'+' { -off } else { off };
        }
        Some(_) => return None,
    }
    Some(t)
}

/// A model's id as it is kept: letters, digits and `.`, `_`, `-`, `:`, `@`, `[`, `]`, at most 80; anything else is
/// counted under the model `other`.
pub fn model_name(m: &str) -> String {
    let ok = !m.is_empty()
        && m.len() <= 80
        && m.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:@[]".contains(&b));
    if ok { m.into() } else { "other".into() }
}

/// A sub-agent's kind as it is kept: letters, digits and `._:-`, at most 60; `sub` when it names none, `other` when
/// it is anything else.
pub fn kind_name(k: &str) -> String {
    if k.is_empty() {
        return "sub".into();
    }
    let ok = k.len() <= 60
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b));
    if ok { k.into() } else { "other".into() }
}

/// Characters that show nothing, break a line or turn the reading order: dropped from every name before it is kept
/// or given (the line and paragraph separators; the direction marks, the Arabic one too, embeddings, overrides and
/// isolates; the zero-width ones, the soft hyphen, the word joiner and the invisible operators, the Mongolian vowel
/// separator, the byte order mark, the annotation marks; the tag characters and the variation selectors past the
/// first sixteen, in which text a model reads and a person does not can be written).
pub fn unseen(c: char) -> bool {
    matches!(
        c as u32,
        0xad | 0x61c
            | 0x180e
            | 0x200b..=0x200f
            | 0x2028..=0x202e
            | 0x2060..=0x206f
            | 0xfeff
            | 0xfff9..=0xfffb
            | 0xe0000..=0xe007f
            | 0xe0100..=0xe01ef
    )
}

/// A session's id as it is kept: letters, digits and `._-`, at most 100; None for anything else.
pub fn session_name(s: &str) -> Option<String> {
    (!s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
    .then(|| s.into())
}

/// A folder as it is kept: an absolute path of no control characters, at most `FOLDER_MOST` characters, the
/// characters that show nothing or turn the reading order dropped (`unseen`); else ''.
pub fn folder_name(f: &str) -> String {
    if !f.starts_with('/') || f.chars().count() > FOLDER_MOST || f.chars().any(char::is_control) {
        return String::new();
    }
    let f: String = f.chars().filter(|c| !unseen(*c)).collect();
    match f.trim_end_matches('/') {
        "" => "/".into(),
        t => t.into(),
    }
}

/// What is read of a sub-agent's `.meta.json`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Meta {
    #[serde(rename = "agentType")]
    kind: Text,
}

/// A sub-agent's kind, from its `.meta.json` (`agentType`): `sub` when it says none.
pub fn sub_kind(meta: &Path) -> String {
    let read = || -> Option<String> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(meta)
            .ok()?;
        if !f.metadata().ok()?.is_file() {
            return None;
        }
        let mut b = Vec::new();
        f.take(64 << 10).read_to_end(&mut b).ok()?;
        let m: Meta = serde_json::from_slice(&b).ok()?;
        m.kind.word().map(kind_name)
    };
    read().unwrap_or_else(|| "sub".into())
}

/// The time a file was last written, in seconds.
fn mtime_of(m: &std::fs::Metadata) -> f64 {
    m.mtime() as f64 + m.mtime_nsec() as f64 * 1e-9
}

/// Whether D is a folder itself, not a link to one.
fn a_folder(d: &Path) -> bool {
    std::fs::symlink_metadata(d).is_ok_and(|m| m.file_type().is_dir())
}

/// The entries of a folder that are what they say (a link is none of them): (name, path, is a folder, metadata).
fn entries(dir: &Path) -> Vec<(String, PathBuf, bool, Option<std::fs::Metadata>)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    rd.filter_map(Result::ok)
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            if ft.is_symlink() {
                return None;
            }
            let name = e.file_name().into_string().ok()?;
            let m = if ft.is_file() {
                e.metadata().ok()
            } else {
                None
            };
            (ft.is_dir() || ft.is_file()).then(|| (name, e.path(), ft.is_dir(), m))
        })
        .collect()
}

/// The conversation files of SOURCES written since SINCE (seconds), at most MOST of them.
pub fn walk(s: &Sources, since: f64, most: usize) -> Vec<Found> {
    let mut out = Vec::new();
    let put =
        |out: &mut Vec<Found>, path: &Path, kind: Kind, session: String, m: &std::fs::Metadata| {
            let mtime = mtime_of(m);
            if out.len() < most && mtime >= since {
                out.push(Found {
                    path: path.to_string_lossy().into_owned(),
                    kind,
                    session,
                    size: m.len(),
                    mtime,
                    dev: m.dev(),
                    ino: m.ino(),
                });
            }
        };
    // (a root and its `projects/` or `sessions/` may be links; what `entries` gives below them never is)
    for conf in &s.claude {
        for (_, folder, is_dir, _) in entries(&conf.join("projects")) {
            if !is_dir {
                continue;
            }
            for (name, path, is_dir, m) in entries(&folder) {
                if is_dir {
                    let Some(session) = session_name(&name) else {
                        continue;
                    };
                    let subs = path.join("subagents");
                    if !a_folder(&subs) {
                        continue;
                    }
                    for (sub, path, is_dir, m) in entries(&subs) {
                        if let (false, Some(m)) = (is_dir, m)
                            && sub.starts_with("agent-")
                            && sub.ends_with(".jsonl")
                        {
                            put(&mut out, &path, Kind::Sub, session.clone(), &m);
                        }
                    }
                    continue;
                }
                let (Some(stem), Some(m)) = (name.strip_suffix(".jsonl"), m) else {
                    continue;
                };
                if stem.starts_with("agent-") {
                    put(&mut out, &path, Kind::Loose, String::new(), &m);
                } else if let Some(session) = session_name(stem) {
                    put(&mut out, &path, Kind::Main, session, &m);
                }
            }
        }
    }
    for home in &s.codex {
        // (sessions/YYYY/MM/DD/rollout-*.jsonl; a little deeper or shallower is taken too)
        let mut dirs = vec![(home.join("sessions"), 0)];
        while let Some((dir, depth)) = dirs.pop() {
            for (name, path, is_dir, m) in entries(&dir) {
                if is_dir {
                    if depth < 4 {
                        dirs.push((path, depth + 1));
                    }
                } else if let Some(m) = m
                    && name.starts_with("rollout-")
                    && name.ends_with(".jsonl")
                {
                    put(&mut out, &path, Kind::Codex, String::new(), &m);
                }
            }
        }
    }
    out
}

// ---------- the lines: what is taken of them, typed ----------

/// What is passed over of a list: its items, unread into memory.
fn drain_seq<'de, A: SeqAccess<'de>>(mut a: A) -> Result<(), A::Error> {
    while a.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

/// What is passed over of a table: its keys and values, unread into memory.
fn drain_map<'de, A: MapAccess<'de>>(mut a: A) -> Result<(), A::Error> {
    while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// A value of a line read only as far as a word or a yes: a string (of at most `TEXT_MOST` bytes), true or false,
/// something else that is there (passed over unread), or nothing at all.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum Text {
    #[default]
    Absent,
    Str(String),
    Bool(bool),
    Other,
}

impl Text {
    /// The word it is, when it is a string that is not empty.
    pub(crate) fn word(&self) -> Option<&str> {
        match self {
            Text::Str(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }

    /// Whether the line has it at all (null too).
    fn is_there(&self) -> bool {
        *self != Text::Absent
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Text, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Text, E> {
                Ok(if s.len() <= TEXT_MOST {
                    Text::Str(s.to_owned())
                } else {
                    Text::Other
                })
            }
            fn visit_bool<E: de::Error>(self, b: bool) -> Result<Text, E> {
                Ok(Text::Bool(b))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Text, E> {
                Ok(Text::Other)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Text, E> {
                Ok(Text::Other)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Text, E> {
                Ok(Text::Other)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Text, E> {
                Ok(Text::Other)
            }
            fn visit_none<E: de::Error>(self) -> Result<Text, E> {
                Ok(Text::Other)
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Text, D::Error> {
                d.deserialize_any(V)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<Text, A::Error> {
                drain_seq(a)?;
                Ok(Text::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Text, A::Error> {
                drain_map(a)?;
                Ok(Text::Other)
            }
        }
        d.deserialize_any(V)
    }
}

/// A figure of a line: a whole number of 0 to `MOST` (a fraction cut), one past `MOST`, or what is no number (none,
/// a string, one below 0, a list, …).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Fig {
    #[default]
    None,
    N(u64),
    Huge,
}

/// A figure past what it may be: its line is passed over.
#[derive(Debug, PartialEq)]
pub struct Over;

impl Fig {
    /// The figure as a count of at most UPTO: 0 when it is no number (or not there), `Over` when it is past UPTO.
    fn upto(self, upto: i64) -> Result<i64, Over> {
        match self {
            Fig::None => Ok(0),
            Fig::N(n) if n <= upto.max(0) as u64 => Ok(n as i64),
            Fig::N(_) | Fig::Huge => Err(Over),
        }
    }

    /// One request's figure (at most `FIGURE_MOST`).
    fn one(self) -> Result<i64, Over> {
        self.upto(FIGURE_MOST)
    }
}

impl<'de> Deserialize<'de> for Fig {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fig, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Fig;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_u64<E: de::Error>(self, u: u64) -> Result<Fig, E> {
                Ok(if u <= MOST as u64 {
                    Fig::N(u)
                } else {
                    Fig::Huge
                })
            }
            fn visit_i64<E: de::Error>(self, i: i64) -> Result<Fig, E> {
                Ok(if i < 0 { Fig::None } else { Fig::N(i as u64) })
            }
            fn visit_f64<E: de::Error>(self, f: f64) -> Result<Fig, E> {
                Ok(if !f.is_finite() || f < 0.0 {
                    Fig::None
                } else if f <= MOST as f64 {
                    Fig::N(f as u64)
                } else {
                    Fig::Huge
                })
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Fig, E> {
                Ok(Fig::None)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Fig, E> {
                Ok(Fig::None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Fig, E> {
                Ok(Fig::None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Fig, E> {
                Ok(Fig::None)
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Fig, D::Error> {
                d.deserialize_any(V)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<Fig, A::Error> {
                drain_seq(a)?;
                Ok(Fig::None)
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Fig, A::Error> {
                drain_map(a)?;
                Ok(Fig::None)
            }
        }
        d.deserialize_any(V)
    }
}

/// A table of a line read as T when it is one; anything else there is passed over unread (None).
pub(crate) struct Obj<T>(pub(crate) Option<T>);

impl<T> Default for Obj<T> {
    fn default() -> Self {
        Obj(None)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Obj<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Obj<T>, D::Error> {
        struct V<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Obj<T>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Obj<T>, A::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(a)).map(|t| Obj(Some(t)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<Obj<T>, A::Error> {
                drain_seq(a)?;
                Ok(Obj(None))
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Obj<T>, D::Error> {
                d.deserialize_any(self)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
        }
        d.deserialize_any(V(PhantomData))
    }
}

/// What is read of a Claude Code line: its kind, its message, its time, folder and session, whether it is a
/// sub-agent's, the request's id. The rest (what was said) is passed over.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CLine {
    #[serde(rename = "type")]
    kind: Text,
    message: Obj<CMessage>,
    timestamp: Text,
    cwd: Text,
    #[serde(rename = "sessionId")]
    session: Text,
    #[serde(rename = "isSidechain")]
    side: Text,
    #[serde(rename = "requestId")]
    request: Text,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CMessage {
    id: Text,
    model: Text,
    usage: Obj<CUsage>,
}

/// The figures of a Claude Code answer.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CUsage {
    input_tokens: Fig,
    cache_creation_input_tokens: Fig,
    cache_read_input_tokens: Fig,
    output_tokens: Fig,
    cache_creation: Obj<CWrites>,
    server_tool_use: Obj<CTools>,
    speed: Text,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CWrites {
    ephemeral_5m_input_tokens: Fig,
    ephemeral_1h_input_tokens: Fig,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CTools {
    web_search_requests: Fig,
}

/// A line's folder and session alone.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Head {
    cwd: Text,
    #[serde(rename = "sessionId")]
    session: Text,
}

/// What is read of a Codex line.
#[derive(Default, Deserialize)]
#[serde(default)]
struct XLine {
    #[serde(rename = "type")]
    kind: Text,
    timestamp: Text,
    payload: Obj<XPayload>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XPayload {
    #[serde(rename = "type")]
    kind: Text,
    info: Obj<XInfo>,
    id: Text,
    cwd: Text,
    source: Obj<XSource>,
    session_id: Text,
    parent_thread_id: Text,
    thread_source: Text,
    model: Text,
    service_tier: Text,
    thread_settings: Obj<XSettings>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XInfo {
    total_token_usage: Obj<XFigures>,
    last_token_usage: Obj<XFigures>,
}

/// A Codex usage's figures: input (cache read among it), cache read, cache write, output, reasoning, total.
#[derive(Default, Deserialize)]
#[serde(default)]
struct XFigures {
    input_tokens: Fig,
    cached_input_tokens: Fig,
    cache_write_input_tokens: Fig,
    output_tokens: Fig,
    reasoning_output_tokens: Fig,
    total_tokens: Fig,
}

impl XFigures {
    /// The six figures, each at most UPTO (what is missing is 0); `Over` when one is past it.
    fn upto(&self, upto: i64) -> Result<[i64; 6], Over> {
        Ok([
            self.input_tokens.upto(upto)?,
            self.cached_input_tokens.upto(upto)?,
            self.cache_write_input_tokens.upto(upto)?,
            self.output_tokens.upto(upto)?,
            self.reasoning_output_tokens.upto(upto)?,
            self.total_tokens.upto(upto)?,
        ])
    }
}

/// Where a Codex thread came from, when that is a table: whether it is a sub-agent's.
#[derive(Default, Deserialize)]
#[serde(default)]
struct XSource {
    subagent: Sub,
}

/// A sub-agent's thread as its first line says it: not one (none, or null), its kind as a word, a table (the thread
/// that started it and its role, or another word), or something else that is there.
#[derive(Default)]
enum Sub {
    #[default]
    None,
    Word(String),
    Spawned(XSub),
    Other,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XSub {
    thread_spawn: Obj<XSpawn>,
    other: Text,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XSpawn {
    parent_thread_id: Text,
    agent_role: Text,
}

impl<'de> Deserialize<'de> for Sub {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Sub, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Sub;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_unit<E: de::Error>(self) -> Result<Sub, E> {
                Ok(Sub::None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Sub, E> {
                Ok(Sub::None)
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Sub, D::Error> {
                d.deserialize_any(V)
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Sub, E> {
                Ok(if s.is_empty() || s.len() > TEXT_MOST {
                    Sub::Other
                } else {
                    Sub::Word(s.to_owned())
                })
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Sub, E> {
                Ok(Sub::Other)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Sub, E> {
                Ok(Sub::Other)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Sub, E> {
                Ok(Sub::Other)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Sub, E> {
                Ok(Sub::Other)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<Sub, A::Error> {
                drain_seq(a)?;
                Ok(Sub::Other)
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Sub, A::Error> {
                XSub::deserialize(de::value::MapAccessDeserializer::new(a)).map(Sub::Spawned)
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XSettings {
    model: Text,
    service_tier: Text,
}

/// A Claude Code answer's figures as tokens; `Over` when one is past what one request can be (`FIGURE_MOST` tokens,
/// `SEARCHES_MOST` web searches).
fn claude_tokens(u: &CUsage) -> Result<Tokens, Over> {
    let writes = u.cache_creation_input_tokens.one()?;
    let (w5, w1) = match &u.cache_creation.0 {
        Some(c) => {
            let (a, b) = (
                c.ephemeral_5m_input_tokens.one()?,
                c.ephemeral_1h_input_tokens.one()?,
            );
            if a + b == 0 {
                (writes, 0)
            } else {
                // (what the split does not account for is taken as 5 minutes')
                (a + (writes - a - b).max(0), b)
            }
        }
        None => (writes, 0),
    };
    Ok(Tokens {
        requests: 1,
        input: u.input_tokens.one()?,
        write_5m: w5,
        write_1h: w1,
        read: u.cache_read_input_tokens.one()?,
        output: u.output_tokens.one()?,
        searches: match &u.server_tool_use.0 {
            Some(s) => s.web_search_requests.upto(SEARCHES_MOST)?,
            None => 0,
        },
    })
}

/// Codex's figures as tokens: the cache read and (where they fit within it) the cache writes are part of the input;
/// reasoning is part of the output unless the total says it is not.
fn codex_tokens(f: &[i64; 6]) -> Tokens {
    let [input, cached, write, output, reasoning, total] = *f;
    let read = cached.min(input);
    let uncached = if read + write <= input {
        input - read - write
    } else {
        input - read
    };
    let output = if reasoning > 0 && total > 0 && total == input + output + reasoning {
        output + reasoning
    } else {
        output
    };
    Tokens {
        requests: 1,
        input: uncached,
        write_5m: write,
        write_1h: 0,
        read,
        output,
        searches: 0,
    }
}

/// What a pass reads the agents' files for: it is given each whole line, with the place of the file it is in.
pub trait Lines {
    fn line(&mut self, p: &mut Place, f: &Found, line: &[u8]);

    /// Whether FILE, another by its device or inode than the one P was read from, holds the same lines up to P's place:
    /// then it is read on from there, else from its beginning.
    fn same(&mut self, _p: &Place, _f: &Found, _file: &std::fs::File) -> bool {
        false
    }

    /// The file is read anew from its beginning: what is kept of it beside its place begins anew too.
    fn anew(&mut self) {}
}

/// The name of a file without its folder and its ending.
pub fn stem_of(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What F holds past P's place, up to its last whole line and no more than MOST bytes, given to TO line by line: the
/// bytes read, and whether its end was reached. P is moved on. A file that cannot be read is as one at its end; one
/// that shrank, or another file put in its place (another device or inode), is read anew from its beginning. BUF is
/// the pass's one buffer: what a file left in it, a line it did not end, is not the next file's.
pub fn read_lines(
    buf: &mut Vec<u8>,
    p: &mut Place,
    f: &Found,
    most: u64,
    to: &mut impl Lines,
) -> (u64, bool) {
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&f.path);
    let Ok(mut file) = opened else {
        return (0, true);
    };
    let Ok(m) = file.metadata() else {
        return (0, true);
    };
    if !m.is_file() {
        return (0, true);
    }
    let replaced = (p.dev, p.ino) != (0, 0) && (p.dev, p.ino) != (m.dev(), m.ino());
    // (a Codex thread's file written anew in its place, by a copy, a sync, a backup put back, or under a device that
    // got another number: the same thread and no shorter, so the same lines up to the place. It goes on from there:
    // its requests carry no id, and read anew every one of them would be counted a second time)
    let same = replaced && m.len() >= p.at && to.same(p, f, &file);
    if (replaced && !same) || m.len() < p.at {
        // (a file that shrank, or another in its place: read anew, what its first line says too, a Codex thread's
        // running total from none; an answer's id seen before is not counted again. A sub-agent's kind, from beside
        // the file, is kept)
        let sub = std::mem::take(&mut p.sub);
        *p = Place::new(f);
        if f.kind == Kind::Sub {
            p.sub = sub;
        }
        to.anew();
    }
    (p.dev, p.ino) = (m.dev(), m.ino());
    if file.seek(SeekFrom::Start(p.at)).is_err() {
        return (0, true);
    }
    buf.clear();
    let (mut read, mut skipping, mut end) = (0u64, false, false);
    while read < most {
        let want = (CHUNK as u64).min(most - read);
        let had = buf.len();
        // (read into the room the buffer has, which is not filled first)
        buf.reserve(want as usize);
        let got = (&mut file).take(want).read_to_end(buf);
        let n = buf.len() - had;
        if got.is_err() {
            buf.truncate(had);
            end = true;
            break;
        }
        if n == 0 {
            end = true;
            break;
        }
        read += n as u64;
        let mut start = 0;
        while let Some(i) = memchr::memchr(b'\n', &buf[start..]) {
            if skipping {
                skipping = false;
            } else {
                to.line(p, f, &buf[start..start + i]);
            }
            start += i + 1;
        }
        p.at += start as u64;
        buf.drain(..start);
        if buf.len() > LINE_MOST {
            // (a line too long to be one of use: passed over to its end)
            p.at += buf.len() as u64;
            buf.clear();
            skipping = true;
        }
    }
    buf.clear();
    (read, end)
}

/// The lines of a file read into answers.
struct Answers<'r, 'a> {
    reader: &'r mut Reader<'a>,
    out: &'r mut Vec<Answer>,
}

impl Lines for Answers<'_, '_> {
    fn line(&mut self, p: &mut Place, f: &Found, line: &[u8]) {
        if f.kind == Kind::Codex {
            self.reader.codex_line(p, line, self.out);
        } else {
            self.reader.claude_line(p, line, self.out);
        }
    }

    fn same(&mut self, p: &Place, f: &Found, file: &std::fs::File) -> bool {
        same_thread(p, f, file)
    }
}

/// A Codex thread's first line: its id, folder, model, and whether it is a sub-agent's (its kind, and the session it
/// is counted in).
fn codex_meta(p: &mut Place, x: &XPayload) {
    p.begun = true;
    if let Some(c) = x.cwd.word() {
        p.folder = folder_name(c);
    }
    if let Some(m) = x.model.word() {
        p.model = model_name(m);
    }
    let own = x.id.word().and_then(session_name);
    let sub = x.source.0.as_ref().map_or(&Sub::None, |s| &s.subagent);
    let spawn = match sub {
        Sub::Spawned(s) => s.thread_spawn.0.as_ref(),
        _ => None,
    };
    let from = x.thread_source.word();
    let parent = x
        .parent_thread_id
        .word()
        .or_else(|| spawn.and_then(|t| t.parent_thread_id.word()))
        .map(str::to_string);
    let is_sub = !matches!(sub, Sub::None)
        || parent.is_some()
        || matches!(from, Some("subagent" | "guardian_review"));
    if is_sub {
        let kind = spawn
            .and_then(|t| t.agent_role.word())
            .or(match sub {
                Sub::Word(w) => Some(w.as_str()),
                Sub::Spawned(s) => s.other.word(),
                _ => None,
            })
            .or(if from == Some("guardian_review") {
                Some("guardian")
            } else {
                None
            })
            .unwrap_or("sub");
        p.sub = kind_name(kind);
        // (the session it belongs to, also where a sub-agent of its started it; older ones name their parent only)
        let of = x.session_id.word().and_then(session_name);
        p.session = of
            .filter(|s| Some(s) != own.as_ref())
            .or_else(|| parent.as_deref().and_then(session_name))
            .or(own)
            .unwrap_or_default();
    } else if let Some(own) = own {
        p.session = own;
    }
}

/// LINE taken as a Codex thread's first (`session_meta`) into P, when P has not seen one yet and it looks like one:
/// whether it did.
pub(crate) fn codex_first(p: &mut Place, line: &[u8]) -> bool {
    if p.begun || memmem::find(&line[..line.len().min(400)], b"\"session_meta\"").is_none() {
        return false;
    }
    if let Ok(l) = serde_json::from_slice::<XLine>(line)
        && l.kind.word() == Some("session_meta")
        && let Some(x) = &l.payload.0
    {
        codex_meta(p, x);
    }
    true
}

/// Reads files' new lines into answers, by the prices in force (which tell a request's tier), counting only lines
/// written from `from` to `until` (seconds). One buffer serves every file the reader reads (a pass's), read into
/// where it has room, never filled first.
pub struct Reader<'a> {
    pub prices: &'a Prices,
    pub from: f64,
    pub until: f64,
    days: HashMap<i64, String>,
    usage: memmem::Finder<'static>,
    buf: Vec<u8>,
}

impl<'a> Reader<'a> {
    pub fn new(prices: &'a Prices, from: f64, until: f64) -> Reader<'a> {
        Reader {
            prices,
            from,
            until,
            days: HashMap::new(),
            usage: memmem::Finder::new(b"\"usage\""),
            buf: Vec::new(),
        }
    }

    /// The person's day a moment is in (by quarter hours: every clock's change and day's beginning falls on one).
    fn day(&mut self, t: f64) -> String {
        let q = (t / 900.0).floor() as i64;
        self.days
            .entry(q)
            .or_insert_with(|| day_of(q as f64 * 900.0))
            .clone()
    }

    /// What F holds past P's place, up to its last whole line and no more than MOST bytes (`read_lines`): the answers,
    /// the bytes read, and whether its end was reached.
    pub fn read(&mut self, p: &mut Place, f: &Found, most: u64) -> (Vec<Answer>, u64, bool) {
        let mut out = Vec::new();
        let mut buf = std::mem::take(&mut self.buf);
        let (read, end) = read_lines(
            &mut buf,
            p,
            f,
            most,
            &mut Answers {
                reader: self,
                out: &mut out,
            },
        );
        self.buf = buf;
        if f.kind == Kind::Loose && p.session.is_empty() {
            // (a sub-agent's file whose lines name no session yet: by its own name, until they do)
            if let Some(s) = session_name(&stem_of(&f.path)) {
                for a in out.iter_mut().filter(|a| a.key.session.is_empty()) {
                    a.key.session = s.clone();
                }
            }
        }
        (out, read, end)
    }

    /// The folder and session a line names, taken while the file has none.
    fn head(&self, p: &mut Place, cwd: &Text, session: &Text) {
        if p.folder.is_empty()
            && let Some(c) = cwd.word()
        {
            p.folder = folder_name(c);
        }
        if p.session.is_empty()
            && let Some(s) = session.word().and_then(session_name)
        {
            p.session = s;
        }
    }

    fn claude_line(&mut self, p: &mut Place, line: &[u8], out: &mut Vec<Answer>) {
        let headless = p.folder.is_empty() || p.session.is_empty();
        if self.usage.find(line).is_none() {
            if headless
                && (memmem::find(line, b"\"cwd\"").is_some()
                    || memmem::find(line, b"\"sessionId\"").is_some())
                && let Ok(h) = serde_json::from_slice::<Head>(line)
            {
                self.head(p, &h.cwd, &h.session);
            }
            return;
        }
        let Ok(l) = serde_json::from_slice::<CLine>(line) else {
            return;
        };
        if headless {
            self.head(p, &l.cwd, &l.session);
        }
        if l.kind.word() != Some("assistant") {
            return;
        }
        let Some(m) = l.message.0 else {
            return;
        };
        let Some(model) = m.model.word().filter(|x| !x.starts_with('<')) else {
            return;
        };
        let Some(u) = m.usage.0 else {
            return;
        };
        let Some(at) = l.timestamp.word().and_then(iso_secs) else {
            return;
        };
        if at < self.from || at > self.until {
            return;
        }
        // (a figure past what one request can be: no line of usage)
        let Ok(t) = claude_tokens(&u) else {
            return;
        };
        let model = model_name(model);
        let speed = if u.speed.word() == Some("fast") {
            "fast"
        } else {
            ""
        };
        let sub = if !p.sub.is_empty() {
            p.sub.clone()
        } else if l.side == Text::Bool(true) {
            "sub".into()
        } else {
            String::new()
        };
        let id =
            m.id.word()
                .or_else(|| l.request.word())
                .map(|i| id_hash(CLAUDE, i));
        // (the session the line names: a conversation gone on with in another file carries its lines along with the
        // session they were said in; else the file's)
        let session = l
            .session
            .word()
            .and_then(session_name)
            .unwrap_or_else(|| p.session.clone());
        // (the folder the line was said in; else the first the file names)
        let folder = l
            .cwd
            .word()
            .map(folder_name)
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| p.folder.clone());
        out.push(Answer {
            id,
            key: Key {
                day: self.day(at),
                agent: CLAUDE.into(),
                folder,
                session,
                tier: self.prices.tier(&model, t.prompt()).into(),
                model,
                sub,
                speed: speed.into(),
            },
            t,
        });
    }

    fn codex_line(&mut self, p: &mut Place, line: &[u8], out: &mut Vec<Answer>) {
        if codex_first(p, line) || codex_says(p, line) {
            return;
        }
        if memmem::find(line, b"\"token_count\"").is_none() {
            return;
        }
        let Ok(l) = serde_json::from_slice::<XLine>(line) else {
            return;
        };
        let Some(x) = &l.payload.0 else { return };
        if x.kind.word() != Some("token_count") {
            return;
        }
        let Some(info) = &x.info.0 else {
            return;
        };
        // (one request's figures at most `FIGURE_MOST` each, a running total's at most `MOST`: a line past them is no
        // line of usage, though the total it says, when it is one, is where the next line's growth is told from)
        let last = info
            .last_token_usage
            .0
            .as_ref()
            .map(|f| f.upto(FIGURE_MOST))
            .transpose();
        let Ok(total) = info
            .total_token_usage
            .0
            .as_ref()
            .map(|f| f.upto(MOST))
            .transpose()
        else {
            return;
        };
        let (over, last) = match last {
            Ok(l) => (false, l),
            Err(Over) => (true, None),
        };
        let grow = match total {
            // (no running total: each line by its own request)
            None => last.unwrap_or_default(),
            Some(total) => {
                let grow = match p.total {
                    // (the file's first: only its own request; a thread gone on with carries its old total)
                    None => last.unwrap_or_default(),
                    // (a total that fell began anew: all of it is new)
                    Some(prev) if (0..6).any(|i| total[i] < prev[i]) => total,
                    Some(prev) => std::array::from_fn(|i| total[i] - prev[i]),
                };
                p.total = Some(total);
                grow
            }
        };
        if over || grow.iter().all(|g| *g == 0) {
            return;
        }
        // (a growth past what one request can be is no request's: passed over, the total kept)
        if grow.iter().any(|g| *g > FIGURE_MOST) {
            return;
        }
        let Some(at) = l.timestamp.word().and_then(iso_secs) else {
            return;
        };
        if at < self.from || at > self.until {
            return;
        }
        let model = if p.model.is_empty() {
            "unknown".to_string()
        } else {
            p.model.clone()
        };
        let prompt = last.map_or(grow[0], |l| l[0]);
        out.push(Answer {
            id: None,
            key: Key {
                day: self.day(at),
                agent: CODEX.into(),
                folder: p.folder.clone(),
                session: p.session.clone(),
                tier: self.prices.tier(&model, prompt).into(),
                model,
                sub: p.sub.clone(),
                speed: p.speed.clone(),
            },
            t: codex_tokens(&grow),
        });
    }
}

/// Whether LINE is one of those that say how a Codex thread goes on from there, a turn's context or settings changed:
/// the model and the service tier it names taken into P.
fn codex_says(p: &mut Place, line: &[u8]) -> bool {
    let start = &line[..line.len().min(400)];
    if memmem::find(start, b"\"turn_context\"").is_none()
        && memmem::find(start, b"\"thread_settings_applied\"").is_none()
    {
        return false;
    }
    let l: XLine = serde_json::from_slice(line).unwrap_or_default();
    let Some(x) = &l.payload.0 else { return true };
    let settings = x.thread_settings.0.as_ref();
    let (model, tier) = match settings {
        Some(s) => (s.model.word(), &s.service_tier),
        None if l.kind.word() == Some("turn_context") => (x.model.word(), &x.service_tier),
        None => return true,
    };
    if let Some(m) = model {
        p.model = model_name(m);
    }
    // (a turn's context that names no tier runs at the standard one)
    if tier.is_there() || settings.is_none() {
        p.speed = match tier.word() {
            Some("fast" | "priority") => "fast".into(),
            _ => String::new(),
        };
    }
    true
}

/// A Codex thread's first line read alone, for what it says of the thread (as a clearing puts a file's place at its end
/// without reading it).
pub fn begin(p: &mut Place, f: &Found) {
    if f.kind != Kind::Codex || p.begun {
        return;
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&f.path)
    else {
        return;
    };
    first_line(p, &file);
}

/// FILE's first line (within its first 4 MB) taken as a Codex thread's, into P.
fn first_line(p: &mut Place, mut file: &std::fs::File) {
    let mut b = Vec::new();
    if file.seek(SeekFrom::Start(0)).is_err() || file.take(4 << 20).read_to_end(&mut b).is_err() {
        return;
    }
    if let Some(i) = memchr::memchr(b'\n', &b)
        && !codex_first(p, &b[..i])
    {
        // (one of older versions, that begins with a turn's context)
        codex_says(p, &b[..i]);
    }
}

/// Whether FILE, found where P's file was, is the Codex thread P was read from: its first line names the same session
/// and the same kind of sub-agent. (Only asked of a file that is another by its device and inode.)
fn same_thread(p: &Place, f: &Found, file: &std::fs::File) -> bool {
    if f.kind != Kind::Codex || !p.begun || p.session.is_empty() {
        return false;
    }
    let mut now = Place::new(f);
    first_line(&mut now, file);
    now.begun && now.session == p.session && now.sub == p.sub
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_the_agents_write_them() {
        let t = iso_secs("2026-12-11T03:04:05.250Z").unwrap();
        assert_eq!(
            t,
            sturnus_base::py::timegm((2026, 12, 11, 3, 4, 5)) as f64 + 0.25
        );
        assert_eq!(iso_secs("2026-12-11T03:04:05Z"), Some(t - 0.25));
        assert_eq!(iso_secs("2026-12-11T03:04:05"), Some(t - 0.25));
        assert_eq!(iso_secs("2026-12-11T04:04:05+01:00"), Some(t - 0.25));
        assert_eq!(iso_secs("2026-12-11T02:04:05-0100"), Some(t - 0.25));
        for bad in [
            "",
            "2026-12-11",
            "2026-13-11T03:04:05Z",
            "2026-12-11T03:04:05Q",
            "x026-12-11T03:04:05Z",
        ] {
            assert_eq!(iso_secs(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_kept_are_names() {
        assert_eq!(model_name("claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(model_name("gpt-6.2-astra"), "gpt-6.2-astra");
        assert_eq!(model_name("claude-opus-4-6[1m]"), "claude-opus-4-6[1m]");
        assert_eq!(model_name("<b>x</b>"), "other");
        assert_eq!(model_name("openai/gpt"), "other");
        assert_eq!(model_name(&"m".repeat(81)), "other");
        assert_eq!(model_name(""), "other");
        assert_eq!(kind_name("worker-opus"), "worker-opus");
        assert_eq!(kind_name("a b"), "other");
        assert_eq!(kind_name(""), "sub");
        assert_eq!(session_name("0123-abcd"), Some("0123-abcd".into()));
        assert_eq!(session_name("../x"), None);
        assert_eq!(folder_name("/a/b/"), "/a/b");
        assert_eq!(folder_name("a/b"), "");
        assert_eq!(folder_name("/a\nb"), "");
        assert_eq!(folder_name("/a/\u{2028}b\u{202e}c\u{feff}"), "/a/bc");
        let fig = |v: &str| serde_json::from_str::<Fig>(v).unwrap();
        assert_eq!(fig("12").one(), Ok(12));
        assert_eq!(fig("12.7").one(), Ok(12));
        assert_eq!(fig("-1").one(), Ok(0));
        assert_eq!(fig("\"12\"").one(), Ok(0));
        assert_eq!(fig("[1, [2, {\"a\": 3}]]").one(), Ok(0));
        assert_eq!(fig("null").one(), Ok(0));
        assert_eq!(fig("2000000000").one(), Ok(2_000_000_000));
        assert_eq!(fig("2000000001").one(), Err(Over));
        assert_eq!(fig("1e300").one(), Err(Over));
        assert_eq!(fig("18446744073709551615").one(), Err(Over));
        assert_eq!(fig("100001").upto(SEARCHES_MOST), Err(Over));
        let text = |v: &str| serde_json::from_str::<Text>(v).unwrap();
        assert_eq!(text("\"a\\u0062\"").word(), Some("ab"));
        assert_eq!(text("true"), Text::Bool(true));
        assert_eq!(text("[[1], {\"x\": [2]}]"), Text::Other);
        assert_eq!(text("null"), Text::Other);
        assert_eq!(
            text(&format!("\"{}\"", "x".repeat(TEXT_MOST + 1))),
            Text::Other
        );
        assert_ne!(id_hash("claude", "msg_1"), id_hash("codex", "msg_1"));
        assert_eq!(id_hash("claude", "msg_1"), id_hash("claude", "msg_1"));
    }

    #[test]
    fn codex_figures_take_the_cache_out_of_the_input() {
        let t = codex_tokens(&[23_692, 13_696, 0, 500, 100, 24_192]);
        assert_eq!((t.input, t.read, t.output), (9_996, 13_696, 500));
        // (a total that counts the reasoning beside the output: added to it)
        let t = codex_tokens(&[1000, 0, 0, 500, 100, 1600]);
        assert_eq!(t.output, 600);
        // (cache writes within the input)
        let t = codex_tokens(&[1000, 200, 300, 0, 0, 0]);
        assert_eq!((t.input, t.read, t.write_5m), (500, 200, 300));
    }
}
