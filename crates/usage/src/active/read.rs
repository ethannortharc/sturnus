//! The agents' conversation files read for when they were at work (`docs/design/briefs/70-activity.md`): of each line
//! only its kind, its time, its session and folder, and whether a turn goes on after it. Nothing of what was said is
//! taken: of a text only how it begins is looked at, to tell the terminal's own lines from words, and which runs in
//! the background it says have ended.
//!
//! **A stretch at work** is time in which a turn went on: from words or a tool's result reaching the agent to the
//! turn's end. Between two lines the time counts while the turn is on, the agent does not wait for the person (a
//! question asked, a plan to approve), and no more than `PAUSE` passed: a longer pause is the machine asleep, a limit
//! reached, a prompt nobody answered. Lines that follow each other so make one stretch.
//!
//! **Its turn over, a session is at work still while something it left running runs on** (a check, a build, a
//! sub-agent) that then comes to its own end, no more than `RUN_MOST` after it began: the list has it as working too.
//! One that is stopped, or runs longer, is a server or a watch, and nobody's work. Which it is shows only as it ends,
//! so the quiet times it lies over are kept with the file's mark until then (`Mark::runs`, `Mark::idle`).
//!
//! - **Claude Code**: the lines `user`, `assistant`, `system` and `attachment` that carry a time, and of
//!   `queue-operation` what it says has ended (written the moment a run ends).
//! - **Codex**: every line carries one; a turn goes from `task_started` to `task_complete` or `turn_aborted`.
//!
//! A line whose time is before the last one's (one written a moment late) moves nothing; one more than `PAUSE` before
//! it (a clock put back, lines of an older conversation carried along) begins anew from there.

use std::fmt;

use memchr::memmem;
use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use sturnus_transcripts::ends_noted;

use crate::spend::read::{
    Found, Kind, Lines, Obj, Place, Text, codex_first, folder_name, iso_secs, read_lines,
    session_name, stem_of,
};

/// Milliseconds between two lines of a turn that go on counting as work, at most.
pub const PAUSE: i64 = 15 * 60 * 1000;
/// Milliseconds a run in the background takes, at most, for a session that waits for its end to be at work. (Of 1,468
/// commands that came to their own end in 30 days here 1,454 did within this; those stopped by hand ran for days.)
pub const RUN_MOST: i64 = 2 * 60 * 60 * 1000;
/// Runs and quiet times kept with a file's mark, at most: the newest.
const RUNS_KEPT: usize = 200;
const IDLE_KEPT: usize = 400;
/// Results looked at in one line, at most.
const RESULTS_MOST: usize = 64;
/// Characters of a sub-agent's file's name kept, at most.
const SUB_MOST: usize = 100;

/// The tools with which an agent waits for the person: a question asked, a plan to approve.
const ASKS: [&str; 3] = ["AskUserQuestion", "ExitPlanMode", "request_user_input"];
/// What an answer of Claude Code's that ends its turn says it stopped for.
const ENDS: [&str; 4] = ["end_turn", "stop_sequence", "max_tokens", "refusal"];

/// How a file stood at its last line: no turn going on, one going on, or one that waits for the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    Off,
    On,
    Waits,
}

/// A stretch at work, from START to STOP (milliseconds): of a session's own lines, or of one of its sub-agents'
/// (`sub`: its file's name, '' the session itself), in the folder it began in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub agent: String,
    pub session: String,
    pub sub: String,
    pub folder: String,
    pub start: i64,
    pub stop: i64,
}

/// Where a file was read to and how it stood there: the time of its last line (milliseconds; 0 none yet), its turn,
/// the stretch still open there (`start` 0: none), which the next line may make longer, with its session and its folder
/// (of none: where one that begins at the last line begins); the call that waits for the person (`ask`: its id); what
/// it left running, each with when it began; and the quiet times since the first of them began.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub place: Place,
    pub last: i64,
    pub turn: Turn,
    pub start: i64,
    pub session: String,
    pub folder: String,
    pub ask: String,
    pub runs: Vec<(String, i64)>,
    pub idle: Vec<(i64, i64)>,
}

impl Mark {
    pub fn new(f: &Found) -> Mark {
        Mark {
            place: Place::new(f),
            ..Mark::default()
        }
    }

    /// The marks but the place put back as in a file not read yet.
    fn anew(&mut self) {
        *self = Mark {
            place: std::mem::take(&mut self.place),
            ..Mark::default()
        };
    }

    /// What is known at NOW to be counted if what still runs comes to its own end in time: the quiet times since the
    /// first of the runs began, the one that goes on now among them.
    pub fn waits_for(&self, now: i64) -> Vec<(i64, i64)> {
        let young = self.runs.iter().map(|r| r.1);
        let Some(from) = young.filter(|b| now - b <= RUN_MOST).min() else {
            return Vec::new();
        };
        let quiet = (self.turn == Turn::Off && self.last > 0).then_some((self.last, now));
        let all = self.idle.iter().copied().chain(quiet);
        all.map(|(a, b)| (a.max(from), b.min(now)))
            .filter(|(a, b)| a < b)
            .collect()
    }
}

/// What a line does to the turn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Does {
    /// Nothing: only its time counts.
    Nothing,
    /// Words reached the agent, or a turn began: it is on.
    On,
    /// A piece of an answer, a call: the turn goes on, unless it waits for the person.
    Goes,
    /// The results of these calls came: the turn goes on, unless it waits for another call's.
    Back(Vec<String>),
    /// A call that waits for the person, by its id.
    Waits(String),
    Off,
}

/// What is taken of a line: its time (milliseconds), what it does to the turn, the session and folder it names, the
/// run in the background it says began, and those it says ended: each with whether it came to its own end.
struct Seen {
    at: i64,
    does: Does,
    session: Option<String>,
    folder: Option<String>,
    began: Option<String>,
    ended: Vec<(String, bool)>,
    /// A line that is none of the conversation's: only what ended counts of it, not its time.
    aside: bool,
}

/// How a text begins: words, a mark that the person stopped the turn, or a line of the terminal's own (a command run
/// in it, what that printed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Lead {
    #[default]
    None,
    Words,
    Cut,
    Own,
}

impl Lead {
    fn of(s: &str) -> Lead {
        let s = s.trim_start();
        if s.is_empty() {
            Lead::None
        } else if s.starts_with("[Request interrupted") {
            Lead::Cut
        } else if ["<command-", "<local-command-", "<bash-"]
            .iter()
            .any(|p| s.starts_with(p))
        {
            Lead::Own
        } else {
            Lead::Words
        }
    }
}

/// What is taken of a text: how it begins, and the runs in the background it says have ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Said {
    lead: Lead,
    ended: Vec<(String, bool)>,
}

impl Said {
    fn of(s: &str) -> Said {
        let ended = if s.trim_start().starts_with("<task-notification>") {
            ends_noted(s)
                .into_iter()
                .map(|e| (e.id, e.how != "stopped"))
                .collect()
        } else {
            Vec::new()
        };
        Said {
            lead: Lead::of(s),
            ended,
        }
    }
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Said, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Said;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Said, E> {
                Ok(Said::of(s))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Said, E> {
                Ok(Said::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Said, A::Error> {
                while a.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Said::default())
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Said, A::Error> {
                while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Said::default())
            }
        }
        d.deserialize_any(V)
    }
}

/// What a message holds, as far as the turn goes: words (how the first of them begin, and what they say has ended),
/// the results of tools (`results`: of which calls), tools called, and the one of those that waits for the person.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Holds {
    lead: Lead,
    ended: Vec<(String, bool)>,
    results: Vec<String>,
    calls: bool,
    asks: Option<String>,
}

impl<'de> Deserialize<'de> for Holds {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Holds, D::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Block {
            #[serde(rename = "type")]
            kind: Text,
            id: Text,
            name: Text,
            tool_use_id: Text,
            text: Said,
        }
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Holds;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Holds, E> {
                let Said { lead, ended } = Said::of(s);
                Ok(Holds {
                    lead,
                    ended,
                    ..Holds::default()
                })
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Holds, E> {
                Ok(Holds::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Holds, A::Error> {
                let mut h = Holds::default();
                while let Some(Obj(b)) = a.next_element::<Obj<Block>>()? {
                    let Some(b) = b else { continue };
                    let word = |t: &Text| t.word().unwrap_or_default().to_string();
                    match b.kind.word() {
                        Some("text") => {
                            if h.lead == Lead::None {
                                h.lead = b.text.lead;
                            }
                            h.ended.extend(b.text.ended);
                        }
                        // (a picture or a file sent with no words is said to the agent all the same)
                        Some("image" | "document") if h.lead == Lead::None => h.lead = Lead::Words,
                        Some("tool_result") if h.results.len() < RESULTS_MOST => {
                            h.results.push(word(&b.tool_use_id));
                        }
                        Some("tool_use") => {
                            h.calls = true;
                            if b.name.word().is_some_and(|n| ASKS.contains(&n)) {
                                h.asks = Some(word(&b.id));
                            }
                        }
                        _ => {}
                    }
                }
                Ok(h)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Holds, A::Error> {
                while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Holds::default())
            }
        }
        d.deserialize_any(V)
    }
}

/// What is read of a Claude Code line.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CLine {
    #[serde(rename = "type")]
    kind: Text,
    subtype: Text,
    timestamp: Text,
    cwd: Text,
    #[serde(rename = "sessionId")]
    session: Text,
    #[serde(rename = "isMeta")]
    meta: Text,
    #[serde(rename = "isCompactSummary")]
    summary: Text,
    /// There on a line carried along from another conversation, when one is branched off it.
    #[serde(rename = "forkedFrom")]
    from: Obj<IgnoredAny>,
    origin: Obj<Origin>,
    message: Obj<Message>,
    /// What a call's answer says beside its words.
    #[serde(rename = "toolUseResult")]
    answer: Obj<Answer>,
    /// What is given to the agent in the middle of a turn.
    attachment: Obj<Attached>,
    /// What waits to be given to the agent, as it comes in (`enqueue`).
    operation: Text,
    content: Holds,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Attached {
    prompt: Holds,
}

/// Of a call's answer: the run in the background it began (a command, a watch, a sub-agent not waited for, one woken
/// again), or the one it stopped. (As `sturnus_transcripts` reads them for the list.)
#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    #[serde(rename = "backgroundTaskId")]
    command: Text,
    #[serde(rename = "taskId")]
    task: Text,
    #[serde(rename = "timeoutMs")]
    timeout: Text,
    persistent: Text,
    #[serde(rename = "agentId")]
    agent: Text,
    #[serde(rename = "isAsync")]
    aside: Text,
    #[serde(rename = "resumedAgentId")]
    resumed: Text,
    #[serde(rename = "revivedAgentId")]
    revived: Text,
    task_type: Text,
    task_id: Text,
}

impl Answer {
    fn began(&self) -> Option<String> {
        // (a `taskId` is also what the tools of a to-do list answer: a watch says how long it may take beside it)
        let watch = [&self.timeout, &self.persistent]
            .iter()
            .any(|t| **t != Text::Absent);
        run_id(&self.command)
            .or_else(|| watch.then(|| run_id(&self.task)).flatten())
            .or_else(|| (self.aside == Text::Bool(true)).then(|| run_id(&self.agent))?)
            .or_else(|| run_id(&self.resumed))
            .or_else(|| run_id(&self.revived))
    }

    fn stopped(&self) -> Option<String> {
        (self.task_type != Text::Absent).then(|| run_id(&self.task_id))?
    }
}

/// The id of a run in the background, when it is one.
fn run_id(t: &Text) -> Option<String> {
    let odd = |c: u8| !(c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    t.word()
        .filter(|s| (4..=60).contains(&s.len()) && !s.bytes().any(odd))
        .map(str::to_string)
}

/// Where words that reached the agent came from (the person, another session, a task that ended).
#[derive(Default, Deserialize)]
#[serde(default)]
struct Origin {
    kind: Text,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    model: Text,
    stop_reason: Text,
    content: Holds,
}

/// What is read of a Codex line.
#[derive(Default, Deserialize)]
#[serde(default)]
struct XLine {
    timestamp: Text,
    payload: Obj<XPayload>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct XPayload {
    #[serde(rename = "type")]
    kind: Text,
    name: Text,
    call_id: Text,
}

/// A line's time in milliseconds.
fn at_of(t: &Text) -> Option<i64> {
    let s = iso_secs(t.word()?)?;
    Some((s * 1000.0).round() as i64)
}

/// What a line of Claude Code's does to the turn.
fn claude_does(l: &CLine, kind: &str) -> Does {
    let m = l.message.0.as_ref();
    let holds = m.map(|m| m.content.clone()).unwrap_or_default();
    match kind {
        "assistant" => {
            let word = |f: fn(&Message) -> &Text| m.and_then(|m| f(m).word());
            if word(|m| &m.model).is_some_and(|x| x.starts_with('<')) {
                // (no answer: an error of the service, a limit reached)
                Does::Off
            } else if let Some(id) = holds.asks {
                Does::Waits(id)
            } else if !holds.calls && word(|m| &m.stop_reason).is_some_and(|r| ENDS.contains(&r)) {
                Does::Off
            } else {
                Does::Goes
            }
        }
        "user" if !holds.results.is_empty() => Does::Back(holds.results),
        "user" => {
            let from = l.origin.0.as_ref().is_some_and(|o| o.kind.word().is_some());
            let yes = |t: &Text| *t == Text::Bool(true);
            match holds.lead {
                Lead::Cut => Does::Off,
                Lead::Words if from || !(yes(&l.meta) || yes(&l.summary)) => Does::On,
                _ => Does::Nothing,
            }
        }
        "system" if l.subtype.word() == Some("turn_duration") => Does::Off,
        _ => Does::Nothing,
    }
}

/// Reads files' new lines into stretches at work, counting only time from `from` (milliseconds), and passing over a
/// line of after `until`. One buffer serves every file it reads (a pass's).
pub struct Reader {
    pub from: i64,
    pub until: i64,
    kinds: [memmem::Finder<'static>; 5],
    buf: Vec<u8>,
}

impl Reader {
    pub fn new(from: i64, until: i64) -> Reader {
        Reader {
            from,
            until,
            // (the word alone, not `"type":"user"`: whether a writer puts a space after its colons is not known here,
            // and hours that quietly come to nothing are worse than a line parsed for nothing)
            kinds: [
                &b"\"user\""[..],
                b"\"assistant\"",
                b"\"system\"",
                b"\"attachment\"",
                b"\"queue-operation\"",
            ]
            .map(memmem::Finder::new),
            buf: Vec::new(),
        }
    }

    /// What F holds past M's place (`read_lines`): the stretches at work, the bytes read, and whether its end was
    /// reached. The stretch open at M is given again, longer, when the lines go on with it: it is the same one (it
    /// began at the same moment).
    pub fn read(&mut self, m: &mut Mark, f: &Found, most: u64) -> (Vec<Span>, u64, bool) {
        let mut place = std::mem::take(&mut m.place);
        let mut buf = std::mem::take(&mut self.buf);
        let mut s = Stretches {
            r: self,
            m,
            sub: sub_name(&place),
            open: None,
            out: Vec::new(),
        };
        let (read, end) = read_lines(&mut buf, &mut place, f, most, &mut s);
        s.close();
        let out = s.out;
        m.place = place;
        self.buf = buf;
        (out, read, end)
    }

    fn claude_line(&self, line: &[u8]) -> Option<Seen> {
        // (lines are told apart by their bytes before any is parsed)
        if !self.kinds.iter().any(|k| k.find(line).is_some()) {
            return None;
        }
        let mut l: CLine = serde_json::from_slice(line).ok()?;
        const KINDS: [&str; 5] = [
            "user",
            "assistant",
            "system",
            "attachment",
            "queue-operation",
        ];
        let kind = l
            .kind
            .word()
            .and_then(|k| KINDS.into_iter().find(|x| *x == k))?;
        // (work done in the conversation it was carried along from, and counted there)
        if l.from.0.is_some() {
            return None;
        }
        let aside = kind == "queue-operation";
        let ended = match kind {
            "queue-operation" if l.operation.word() == Some("enqueue") => {
                std::mem::take(&mut l.content.ended)
            }
            "attachment" => l
                .attachment
                .0
                .take()
                .map(|a| a.prompt.ended)
                .unwrap_or_default(),
            "user" => {
                let said = l.message.0.as_ref().map(|m| m.content.ended.clone());
                let stopped = l.answer.0.as_ref().and_then(Answer::stopped);
                let mut ended = said.unwrap_or_default();
                ended.extend(stopped.map(|id| (id, false)));
                ended
            }
            _ => Vec::new(),
        };
        if aside && ended.is_empty() {
            return None;
        }
        Some(Seen {
            at: at_of(&l.timestamp)?,
            does: claude_does(&l, kind),
            session: l.session.word().and_then(session_name),
            folder: l.cwd.word().map(folder_name).filter(|f| !f.is_empty()),
            began: (l.answer.0.as_ref().filter(|_| kind == "user")).and_then(Answer::began),
            ended,
            aside,
        })
    }

    fn codex_line(&self, line: &[u8]) -> Option<Seen> {
        let l: XLine = serde_json::from_slice(line).ok()?;
        let p = l.payload.0.unwrap_or_default();
        let call = || p.call_id.word().unwrap_or_default().to_string();
        let does = match p.kind.word() {
            Some("task_started" | "turn_started") => Does::On,
            Some("task_complete" | "turn_complete" | "turn_aborted") => Does::Off,
            Some("function_call" | "custom_tool_call")
                if p.name.word().is_some_and(|n| ASKS.contains(&n)) =>
            {
                Does::Waits(call())
            }
            Some("function_call_output" | "custom_tool_call_output") => Does::Back(vec![call()]),
            _ => Does::Nothing,
        };
        Some(Seen {
            at: at_of(&l.timestamp)?,
            does,
            session: None,
            folder: None,
            began: None,
            ended: Vec::new(),
            aside: false,
        })
    }
}

/// The sub-agent whose lines the file of P holds: the file's name; '' for a session's own. (A Codex thread is a
/// sub-agent's when its first line says so.)
pub fn sub_name(p: &Place) -> String {
    if p.sub.is_empty() {
        return String::new();
    }
    stem_of(&p.path).chars().take(SUB_MOST).collect()
}

/// The lines of one file read into its stretches at work.
struct Stretches<'r> {
    r: &'r Reader,
    m: &'r mut Mark,
    /// `sub_name` of its file.
    sub: String,
    /// The stretch being made longer, as it will be kept.
    open: Option<Span>,
    out: Vec<Span>,
}

impl Stretches<'_> {
    /// The stretch being made longer given out as it stands (it stays open in the marks).
    fn close(&mut self) {
        if let Some(s) = self.open.take() {
            self.out.push(s);
        }
    }

    /// The time from A to B counted: for the session the line that ends it names, in the folder the stretch began in.
    fn count(&mut self, p: &Place, a: i64, b: i64, seen: &Seen) {
        let session = seen.session.as_deref().unwrap_or(&p.session);
        // (a sub-agent's file whose lines name no session: by its own name)
        let session = if session.is_empty() {
            &self.sub
        } else {
            session
        };
        // (a stretch goes on only in the session it began in)
        if self.m.start == 0 || self.m.session != session {
            let session = session.to_string();
            self.close();
            if self.m.start != 0 || self.m.folder.is_empty() {
                self.m.folder = seen.folder.clone().unwrap_or_else(|| p.folder.clone());
            }
            self.m.start = a;
            self.m.session = session;
        }
        match &mut self.open {
            Some(s) => s.stop = b,
            None => {
                self.open = Some(Span {
                    agent: p.agent.clone(),
                    session: self.m.session.clone(),
                    sub: self.sub.clone(),
                    folder: self.m.folder.clone(),
                    start: self.m.start,
                    stop: b,
                })
            }
        }
    }

    /// The runs that ended at AT: the quiet times (NOW, up to here, among them) that one which came to its own end in
    /// time lay over were time at work. Each is given by itself, whatever stretch lies beside it.
    fn end(&mut self, p: &Place, seen: &Seen, now: Option<(i64, i64)>) {
        for (id, own) in &seen.ended {
            let Some(i) = self.m.runs.iter().position(|r| r.0 == *id) else {
                continue;
            };
            let began = self.m.runs.remove(i).1;
            if !own || !(1..=RUN_MOST).contains(&(seen.at - began)) {
                continue;
            }
            let session = [&self.m.session, &p.session, &self.sub];
            let session = session.into_iter().find(|s| !s.is_empty()).cloned();
            let folder = [&self.m.folder, &p.folder];
            let folder = folder.into_iter().find(|s| !s.is_empty()).cloned();
            for (a, b) in self.m.idle.iter().copied().chain(now) {
                let (a, b) = (a.max(began).max(self.r.from), b.min(seen.at));
                if a < b {
                    self.out.push(Span {
                        agent: p.agent.clone(),
                        session: session.clone().unwrap_or_default(),
                        sub: self.sub.clone(),
                        folder: folder.clone().unwrap_or_default(),
                        start: a,
                        stop: b,
                    });
                }
            }
        }
    }

    /// At AT a session's quiet time from A to B kept while something it left running runs; what no run that may still
    /// count lies over let go.
    fn quiet(&mut self, at: i64, piece: Option<(i64, i64)>) {
        self.m.runs.retain(|r| at - r.1 <= RUN_MOST);
        let Some(first) = self.m.runs.iter().map(|r| r.1).min() else {
            self.m.idle.clear();
            return;
        };
        if let Some((a, b)) = piece {
            match self.m.idle.last_mut() {
                Some(l) if l.1 == a => l.1 = b,
                _ => self.m.idle.push((a, b)),
            }
        }
        self.m.idle.retain(|t| t.1 > first);
        let over = self.m.idle.len().saturating_sub(IDLE_KEPT);
        self.m.idle.drain(..over);
    }
}

impl Lines for Stretches<'_> {
    fn line(&mut self, p: &mut Place, f: &Found, line: &[u8]) {
        let seen = if f.kind == Kind::Codex {
            if codex_first(p, line) {
                self.sub = sub_name(p);
            }
            self.r.codex_line(line)
        } else {
            self.r.claude_line(line)
        };
        let Some(seen) = seen else { return };
        if seen.at > self.r.until {
            return;
        }
        // (the first folder and session the file names: for the lines that name none)
        if p.folder.is_empty()
            && let Some(f) = &seen.folder
        {
            p.folder = f.clone();
        }
        if p.session.is_empty()
            && let Some(s) = &seen.session
        {
            p.session = s.clone();
        }
        let past = seen.at - self.m.last;
        let quiet = (self.m.turn == Turn::Off && self.m.last != 0 && past > 0)
            .then_some((self.m.last, seen.at));
        self.end(p, &seen, quiet);
        if seen.aside {
            return;
        }
        self.quiet(seen.at, quiet);
        if self.m.last != 0 && past > 0 {
            let from = self.m.last.max(self.r.from);
            if self.m.turn == Turn::On && past <= PAUSE && seen.at > from {
                self.count(p, from, seen.at, &seen);
            } else {
                self.close();
                self.m.start = 0;
            }
        }
        if self.m.last == 0 || past > 0 {
            self.m.last = seen.at;
        } else if past < -PAUSE {
            self.close();
            self.m.start = 0;
            self.m.last = seen.at;
            self.m.runs.clear();
            self.m.idle.clear();
        }
        if let Some(id) = seen.began {
            self.m.runs.retain(|r| r.0 != id);
            let over = (self.m.runs.len() + 1).saturating_sub(RUNS_KEPT);
            self.m.runs.drain(..over);
            self.m.runs.push((id, seen.at));
        }
        // (nothing but `task_started` begins a turn of Codex's; and in no file does a result, or a piece of an answer,
        // written late: of before the turn's end)
        let late = (-PAUSE..0).contains(&past);
        let none = self.m.turn == Turn::Off && (f.kind == Kind::Codex || late);
        self.m.turn = match seen.does {
            Does::Nothing => self.m.turn,
            Does::On => Turn::On,
            Does::Goes if none => Turn::Off,
            Does::Goes if self.m.turn == Turn::Waits => Turn::Waits,
            Does::Goes => Turn::On,
            Does::Back(_) if none => Turn::Off,
            // (another call's, asked for beside the question)
            Does::Back(ids)
                if self.m.turn == Turn::Waits
                    && !self.m.ask.is_empty()
                    && !ids.contains(&self.m.ask) =>
            {
                Turn::Waits
            }
            Does::Back(_) => Turn::On,
            Does::Waits(_) if none => Turn::Off,
            Does::Waits(id) => {
                self.m.ask = id;
                Turn::Waits
            }
            Does::Off => Turn::Off,
        };
        if self.m.turn != Turn::Waits {
            self.m.ask.clear();
        }
        if self.m.start == 0 {
            self.m.folder = seen.folder.unwrap_or_else(|| p.folder.clone());
        }
    }

    fn anew(&mut self) {
        self.close();
        self.m.anew();
    }
}
