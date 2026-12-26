//! What a Claude Code session has running in the background, as its conversation tells it: the commands it left running
//! (`run_in_background`, or one moved there when its time was up), the watches it set (Monitor), the sub-agents it
//! started and did not wait for; when each began, and how those that ended did.
//!
//! Claude Code keeps no list of them outside its own memory, but writes each beginning and each end into the
//! conversation: a call's answer names the run (`backgroundTaskId`, or `agentId` with `isAsync`), a note
//! (`<task-notification>`, with a status) says that it ended, and so does what `TaskStop` answers. They end with the
//! process; no line says that. So what stands here as begun and not ended is only what may run: whoever asks holds it
//! against the processes there are (`sturnus_deck`'s `sessions/back.rs`).
//!
//! A conversation is read on from where it was read to; at first, and after a long rest, its last `FURTHEST_BACK`
//! bytes only (one reached 1.1 GB). `from` says since when its record is whole.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use regex::bytes::Regex as Bytes;
use serde_json::Value;

use crate::convs::stamp;
use crate::py::{at, get, head, loads_bytes, lock, truthy};

/// Bytes of a conversation's end read when it was not read before.
pub const FURTHEST_BACK: u64 = 24_000_000;
/// Runs that ended, kept (the newest).
pub const ENDED_KEPT: usize = 12;
/// Calls kept that may yet turn out to run in the background, and runs begun whose end was not read.
const ASKED_KEPT: usize = 128;
const OPEN_KEPT: usize = 200;
/// Conversations whose reading is kept.
const CONVS_KEPT: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A command of its Bash tool.
    #[default]
    Command,
    /// A watch: a command whose every line is an event to it (Monitor).
    Watch,
    /// A sub-agent.
    Agent,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Command => "command",
            Kind::Watch => "watch",
            Kind::Agent => "agent",
        }
    }
}

/// One run in the background.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// Claude Code's id for it (a sub-agent's is its conversation's: `agent-<id>.jsonl`).
    pub id: String,
    pub kind: Kind,
    /// What the agent said it is for.
    pub what: String,
    /// The command, whole; '' for a sub-agent.
    pub cmd: String,
    /// When it was asked for (when it was answered, where the call was not read), and when its call was answered: its
    /// process began between the two, also where the command was moved to the background when its time was up.
    pub start: f64,
    pub said: f64,
    /// The file its output goes to, where that was said.
    pub out: String,
    /// When it ended (0: not that is known), and how: `completed`, `failed`, `stopped`.
    pub end: f64,
    pub how: String,
    pub code: Option<i64>,
}

/// What a conversation says of its background.
#[derive(Clone, Debug, Default)]
pub struct Left {
    /// Whether the conversation could be read at all.
    pub read: bool,
    /// Since when everything that began was read; 0: since the conversation began.
    pub from: f64,
    /// Begun, and no end read: in the order they began.
    pub open: Vec<Run>,
    /// Ended, the newest first.
    pub ended: Vec<Run>,
    /// The commands asked for last (the newest last), each as it would stand here if it went to the background: a
    /// process found running is known by its command before its call has answered.
    pub asked: Vec<Run>,
}

#[derive(Default)]
struct Reader {
    ino: u64,
    to: u64,
    used: u64,
    from: f64,
    /// A stretch was passed over, and no line with a time was read since: `from` is not known yet.
    cut: bool,
    open: Vec<Run>,
    ended: VecDeque<Run>,
    asked: VecDeque<Run>,
}

type Readers = HashMap<String, Arc<Mutex<Reader>>>;
static READERS: LazyLock<Mutex<(u64, Readers)>> = LazyLock::new(Default::default);

pub(crate) fn forget() {
    lock(&READERS).1.clear();
}

/// (lines looked into at all: an ordinary one is passed over unparsed)
static ASKS: LazyLock<Bytes> =
    LazyLock::new(|| Bytes::new(r#""name":\s*"(?:Bash|Monitor)""#).unwrap());
static ANSWERS: LazyLock<Bytes> = LazyLock::new(|| {
    Bytes::new(r#""(?:backgroundTaskId|isAsync|taskId|task_type|resumedAgentId|revivedAgentId)""#)
        .unwrap()
});
static NOTES: LazyLock<Bytes> = LazyLock::new(|| Bytes::new(r"<task-notification>").unwrap());

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{4,60}$").unwrap());
static NOTE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<task-id>\s*([A-Za-z0-9_-]{4,60})\s*</task-id>").unwrap());
static NOTE_STATUS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<status>\s*([a-z_]+)\s*</status>").unwrap());
static EXIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"exit code (-?\d{1,5})").unwrap());
static OUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(/[^\s"<>]+/tasks/[A-Za-z0-9_-]{4,60}\.output)"#).unwrap());

/// A run that ended, as a note says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub id: String,
    /// `completed`, `failed`, or `stopped`.
    pub how: &'static str,
    pub code: Option<i64>,
}

/// The runs that WORDS given to an agent say have ended: one note (`<task-notification>`) or several, one after
/// another, each with a status (an event of a watch gives none). Words that only speak of one say nothing.
pub fn ends_noted(words: &str) -> Vec<Ended> {
    let (mut out, mut rest) = (Vec::new(), words);
    while let Some((note, after)) = rest.split_once("</task-notification>") {
        rest = after;
        if !note.trim_start().starts_with("<task-notification>") {
            break; // (also those after a real one)
        }
        // (what the run said stands after its summary, and may hold anything)
        let top = note.split("<result>").next().unwrap_or("");
        let top = top.split("<event>").next().unwrap_or("");
        let named = top.split("<summary>").next().unwrap_or("");
        let how = match NOTE_STATUS.captures(named).map(|m| m[1].to_string()) {
            Some(x) if x == "completed" => "completed",
            Some(x) if x == "failed" => "failed",
            Some(x) if ["killed", "stopped", "cancelled"].contains(&x.as_str()) => "stopped",
            _ => continue, // (a word on one that goes on)
        };
        let code = EXIT.captures(top).and_then(|m| m[1].parse().ok());
        out.extend(NOTE_ID.captures_iter(named).map(|m| Ended {
            id: m[1].to_string(),
            how,
            code,
        }));
    }
    out
}

/// What the conversation in the file PATH says of its background now.
pub fn left_running(path: &str) -> Left {
    let reader = {
        let mut all = lock(&READERS);
        all.0 += 1;
        let tick = all.0;
        if !all.1.contains_key(path) && all.1.len() >= CONVS_KEPT {
            // (the one asked for longest ago let go; one being read at this moment is not it)
            let oldest = all
                .1
                .iter()
                .filter_map(|(k, r)| r.try_lock().ok().map(|r| (r.used, k.clone())))
                .min();
            if let Some((_, k)) = oldest {
                all.1.remove(&k);
            }
        }
        let r = all.1.entry(path.to_string()).or_default().clone();
        drop(all);
        lock(&r).used = tick;
        r
    };
    let mut r = lock(&reader);
    // (a file that is not there, or cannot be read now: what was read stands)
    let _ = r.read_on(path);
    Left {
        read: r.to > 0,
        // (a stretch was passed over and no time was read since: whatever began, began before what was read)
        from: if r.cut { f64::MAX } else { r.from },
        open: r.open.clone(),
        ended: r.ended.iter().cloned().collect(),
        asked: r.asked.iter().cloned().collect(),
    }
}

impl Reader {
    fn read_on(&mut self, path: &str) -> io::Result<()> {
        let mut f = File::open(path)?;
        let m = f.metadata()?;
        if m.ino() != self.ino || m.len() < self.to {
            *self = Reader {
                ino: m.ino(),
                used: self.used,
                ..Reader::default()
            };
        }
        if m.len() == self.to {
            return Ok(());
        }
        let skipped = m.len() - self.to > FURTHEST_BACK;
        if skipped {
            // (what was open before the stretch passed over may have ended in it: as if read for the first time)
            *self = Reader {
                ino: self.ino,
                used: self.used,
                to: m.len() - FURTHEST_BACK,
                cut: true,
                ..Reader::default()
            };
        }
        f.seek(SeekFrom::Start(self.to))?;
        let mut buf = Vec::with_capacity((m.len() - self.to) as usize);
        f.take(m.len() - self.to).read_to_end(&mut buf)?;
        // (up to the last whole line: one half written is read when it is whole)
        let Some(end) = buf.iter().rposition(|&b| b == b'\n') else {
            return Ok(());
        };
        let begin = match skipped {
            true => buf.iter().position(|&b| b == b'\n').unwrap_or(end) + 1,
            false => 0,
        };
        for line in buf[begin..=end].split(|&b| b == b'\n') {
            if self.cut
                && let Some(t) = time_in(line)
            {
                (self.from, self.cut) = (t, false);
            }
            self.line(line);
        }
        self.to += end as u64 + 1;
        Ok(())
    }

    fn line(&mut self, raw: &[u8]) {
        let (asks, answers, notes) = (
            ASKS.is_match(raw),
            ANSWERS.is_match(raw),
            NOTES.is_match(raw),
        );
        if !asks && !answers && !notes {
            return;
        }
        let Some(d) = loads_bytes(raw) else { return };
        let when = stamp(get(&d, "timestamp")).unwrap_or(0) as f64;
        match get(&d, "type").as_str().unwrap_or("") {
            "assistant" if asks => self.asked_in(&d, when),
            "user" if answers && get(&d, "toolUseResult").is_object() => self.answered(&d, when),
            // (written the moment the run ends; and as the words given to the agent, when it is given them)
            "queue-operation" if get(&d, "operation").as_str() == Some("enqueue") => {
                self.noted(get(&d, "content"), when)
            }
            "attachment" => self.noted(get(get(&d, "attachment"), "prompt"), when),
            "user" => self.noted(get(get(&d, "message"), "content"), when),
            _ => {}
        }
    }

    /// The commands an assistant's line asks for, kept: the answer to one that goes to the background does not repeat
    /// what it was.
    fn asked_in(&mut self, d: &Value, when: f64) {
        let Some(parts) = get(get(d, "message"), "content").as_array() else {
            return;
        };
        for p in parts {
            let (name, input) = (get(p, "name").as_str(), get(p, "input"));
            let kind = match name {
                Some("Bash") => Kind::Command,
                Some("Monitor") => Kind::Watch,
                _ => continue,
            };
            let Some(cmd) = get(input, "command").as_str() else {
                continue;
            };
            self.asked.push_back(Run {
                id: get(p, "id").as_str().unwrap_or("").into(),
                kind,
                what: head(get(input, "description").as_str().unwrap_or(""), 300).into(),
                cmd: head(cmd, 20_000).into(),
                start: when,
                ..Run::default()
            });
            if self.asked.len() > ASKED_KEPT {
                self.asked.pop_front();
            }
        }
    }

    /// A call's answer: a run begun, or stopped.
    fn answered(&mut self, d: &Value, when: f64) {
        let r = get(d, "toolUseResult");
        let word = |k: &str| {
            get(r, k)
                .as_str()
                .filter(|v| ID.is_match(v))
                .map(str::to_string)
        };
        let part = get(get(d, "message"), "content")
            .as_array()
            .and_then(|c| c.iter().find(|p| !get(p, "tool_use_id").is_null()));
        let call = part.map_or("", |p| get(p, "tool_use_id").as_str().unwrap_or(""));
        if let Some(id) = word("backgroundTaskId").or_else(|| word("taskId")) {
            // (a `taskId` is also what the tools of a to-do list answer: only a command's or a watch's is a run)
            let Some(asked) = self.asked.iter().find(|a| a.id == call).cloned() else {
                if word("backgroundTaskId").is_some() {
                    self.begin(Run {
                        id,
                        start: when,
                        said: when,
                        out: out_of(r, part),
                        ..Run::default()
                    });
                }
                return;
            };
            self.begin(Run {
                id,
                said: when,
                out: out_of(r, part),
                ..asked
            });
        } else if truthy(get(r, "isAsync")) {
            if let Some(id) = word("agentId") {
                self.begin(Run {
                    id,
                    kind: Kind::Agent,
                    what: head(get(r, "description").as_str().unwrap_or(""), 300).into(),
                    start: when,
                    said: when,
                    ..Run::default()
                });
            }
        } else if let Some(id) = word("resumedAgentId").or_else(|| word("revivedAgentId")) {
            // (written to after it ended: it works again)
            let was = self.ended.iter().position(|x| x.id == id);
            let was = was.and_then(|i| self.ended.remove(i)).unwrap_or_default();
            self.begin(Run {
                id,
                kind: Kind::Agent,
                what: was.what,
                start: when,
                said: when,
                ..Run::default()
            });
        } else if !get(r, "task_type").is_null()
            && let Some(id) = word("task_id")
        {
            self.end(&id, "stopped", None, when);
        }
    }

    fn begin(&mut self, run: Run) {
        self.open.retain(|x| x.id != run.id);
        self.open.push(run);
        if self.open.len() > OPEN_KEPT {
            self.open.remove(0);
        }
    }

    /// A note's words: the runs it names ended.
    fn noted(&mut self, words: &Value, when: f64) {
        for e in ends_noted(words.as_str().unwrap_or("")) {
            self.end(&e.id, e.how, e.code, when);
        }
    }

    fn end(&mut self, id: &str, how: &str, code: Option<i64>, when: f64) {
        let Some(i) = self.open.iter().position(|x| x.id == id) else {
            return;
        };
        let run = self.open.remove(i);
        self.ended.push_front(Run {
            end: when,
            how: how.into(),
            code,
            ..run
        });
        self.ended.truncate(ENDED_KEPT);
    }
}

/// The file a run's output goes to, as its call's answer says (older ones only in its words).
fn out_of(r: &Value, part: Option<&Value>) -> String {
    if let Some(p) = get(r, "backgroundOutputPath").as_str() {
        return head(p, 1_000).into();
    }
    let words = part.map(|p| match get(p, "content") {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_object().and_then(|x| at(x, "text").as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    });
    words
        .and_then(|w| OUT.captures(&w).map(|m| m[1].to_string()))
        .unwrap_or_default()
}

/// The time a line says it was written at (read without parsing the line).
fn time_in(raw: &[u8]) -> Option<f64> {
    static AT: LazyLock<Bytes> = LazyLock::new(|| {
        Bytes::new(r#""timestamp":\s*"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)"#).unwrap()
    });
    let m = AT.captures(raw)?;
    let t = std::str::from_utf8(&m[1]).ok()?;
    stamp(&Value::from(t)).map(|t| t as f64)
}
