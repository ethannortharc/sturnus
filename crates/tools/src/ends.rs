//! How a step ended, from the conversation's own file: found by the time it was written at, with a bound on all that
//! is read for one look.
//!
//! The files are large (a gigabyte is seen), with lines of many megabytes (pictures). So a file is read by blocks: one
//! that was read is not read again for what is known of it, all that is asked of a file is looked for in one way through
//! it, a step's end only so far behind the step, and what a look may read is counted down as it is read.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::os::unix::fs::FileExt;

use memchr::{memchr, memmem};
use serde_json::Value;

/// Bytes read at once, and how many such blocks are held.
const BLOCK: u64 = 32 << 10;
const HELD: usize = 192;
/// A line longer than this is passed over: no command and no word of its end is so long.
const LONG: usize = 2 << 20;
/// A part of a file no longer than this is read through, not halved again.
const NEAR: u64 = 256 << 10;
/// How many bytes behind a step its end is looked for.
const REACH: u64 = 6 << 20;
/// The lines stand nearly in the order of their times, not quite: Claude Code writes that a call began before the call
/// itself, and a copy of a file's state with the time the file had. So a step is looked for this many bytes before
/// its place, and after the first line of a later time.
const ASTRAY: u64 = 256 << 10;
/// Such a copy: it says nothing of the time around it.
const OLDER: &[u8] = b"\"type\":\"file-history-snapshot\"";

/// How Claude Code says of a command that it goes on by itself.
const RUNS_ON: &[&str] = &[
    "Command running in background",
    "Command did not complete",
    "Command was moved to the background",
];

/// A step whose end is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub at: f64,
    /// the step as the record has it
    pub step: &'a str,
    /// which it is of those alike in that second, and how many those are
    pub nth: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Badly,
    Well,
    /// it ended, or was let go, and its end does not say how
    Silent,
    /// it had not ended when the file was read
    Open,
    /// it is not found where it should be, or not so many alike as there should be: which is which cannot be told
    Lost,
    /// no more could be read
    Unread,
}

/// A step's end, and all that the step was given (the record has only the beginning of it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub end: End,
    pub given: String,
}

/// Why there is nothing more to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// the file ends
    End,
    /// it is as far as was asked for
    Far,
    /// what may be read is used up
    Short,
}

/// A file, read by blocks.
struct Tape<'a> {
    f: File,
    len: u64,
    /// bytes that may still be read
    left: &'a mut u64,
    /// the last blocks that were read
    held: VecDeque<(u64, Vec<u8>)>,
    /// the blocks in which no line ends
    bare: HashSet<u64>,
    /// the first line after a place, and when it was written
    probes: HashMap<u64, Option<(u64, f64)>>,
}

/// The steps alike in one second, which are told apart by their order only.
struct Alike<'a> {
    at: f64,
    step: &'a str,
    /// how many the record has of them
    of: usize,
    /// from where on they are looked for, and where the lines of that second are over
    from: u64,
    past: Option<u64>,
    /// those that were found, in the order they stand in
    calls: Vec<Call>,
    /// why not all of them were
    missed: Option<Stop>,
}

impl Alike<'_> {
    fn sought(&self) -> bool {
        self.missed.is_none() && self.calls.len() < self.of
    }
}

/// A call that was found.
struct Call {
    id: String,
    given: String,
    /// where its line begins
    at: u64,
    end: Option<End>,
}

impl Tape<'_> {
    fn block(&mut self, n: u64) -> Result<&[u8], Stop> {
        let from = n * BLOCK;
        if from >= self.len {
            return Err(Stop::End);
        }
        if let Some(i) = self.held.iter().position(|(k, _)| *k == n) {
            return Ok(&self.held[i].1);
        }
        let most = BLOCK.min(self.len - from);
        if *self.left < most {
            *self.left = 0;
            return Err(Stop::Short);
        }
        let mut b = vec![0u8; most as usize];
        let mut got = 0;
        while got < b.len() {
            match self.f.read_at(&mut b[got..], from + got as u64) {
                Ok(0) | Err(_) => break,
                Ok(k) => got += k,
            }
        }
        *self.left -= most;
        if got < b.len() {
            // (it was cut off meanwhile)
            self.len = from + got as u64;
            b.truncate(got);
        }
        if memchr(b'\n', &b).is_none() {
            self.bare.insert(n);
        }
        if self.held.len() == HELD {
            self.held.pop_front();
        }
        self.held.push_back((n, b));
        Ok(self.held.back().map_or(&[][..], |(_, b)| b))
    }

    /// The first block from the one N on in which a line may end, as far as that is known.
    fn past_bare(&self, mut n: u64) -> u64 {
        while self.bare.contains(&n) {
            n += 1;
        }
        n
    }

    /// Where the first line begins after the first end of one at FROM or later, if that is before TO.
    fn begins(&mut self, from: u64, to: u64) -> Result<u64, Stop> {
        let mut at = from;
        loop {
            let n = self.past_bare(at / BLOCK);
            at = at.max(n * BLOCK);
            if at >= to {
                return Err(Stop::Far);
            }
            if at >= self.len {
                return Err(Stop::End);
            }
            let b = self.block(n)?;
            let within = (at - n * BLOCK) as usize;
            match memchr(b'\n', b.get(within..).unwrap_or_default()) {
                Some(i) => return Ok(at + i as u64 + 1),
                None => at = (n + 1) * BLOCK,
            }
        }
    }

    /// The line that begins at FROM (None: it is too long to be any that is looked for) and where the next one does.
    /// It must end before TO.
    fn line(&mut self, from: u64, to: u64) -> Result<(Option<Vec<u8>>, u64), Stop> {
        let first = from / BLOCK;
        // (whether it is too long, if it goes on behind this block)
        let long = (self.past_bare(first + 1) - first - 1) * BLOCK > LONG as u64;
        let mut out = (!long || !self.bare.contains(&first)).then(Vec::new);
        let mut at = from;
        loop {
            let mut n = at / BLOCK;
            if out.is_none() {
                n = self.past_bare(n);
                at = at.max(n * BLOCK);
            }
            if at >= to {
                return Err(Stop::Far);
            }
            if at >= self.len {
                return Err(Stop::End);
            }
            let b = self.block(n)?;
            let part = b.get((at - n * BLOCK) as usize..).unwrap_or_default();
            let end = memchr(b'\n', part);
            if let Some(o) = &mut out {
                o.extend_from_slice(&part[..end.unwrap_or(part.len())]);
                if o.len() > LONG || (long && end.is_none()) {
                    out = None;
                }
            }
            match end {
                Some(i) => return Ok((out, at + i as u64 + 1)),
                None => at = (n + 1) * BLOCK,
            }
        }
    }

    /// The first line that begins after FROM and before TO and says when it was written: where, and when.
    fn probe(&mut self, from: u64, to: u64) -> Result<Option<(u64, f64)>, Stop> {
        if let Some(p) = self.probes.get(&from) {
            return Ok(p.filter(|(at, _)| *at < to));
        }
        let mut at = match self.begins(from, to) {
            Ok(at) => at,
            Err(Stop::Short) => return Err(Stop::Short),
            Err(_) => return Ok(None),
        };
        while at < to {
            // (one that goes on past TO is read to its end, unless it is a very long one)
            match self.line(at, to.saturating_add(LONG as u64)) {
                Ok((line, next)) => {
                    let line = line.filter(|l| memmem::find(l, OLDER).is_none());
                    if let Some(t) = line.as_deref().and_then(stamped) {
                        self.probes.insert(from, Some((at, t)));
                        return Ok(Some((at, t)));
                    }
                    at = next;
                }
                Err(Stop::Short) => return Err(Stop::Short),
                Err(_) => break,
            }
        }
        Ok(None)
    }

    /// Where the lines of the time T begin, or before it, looked for from FROM on (where a line begins): what is left
    /// is halved until it is short.
    fn place(&mut self, from: u64, t: f64) -> Result<u64, Stop> {
        let (mut lo, mut hi) = (from, self.len);
        // (always halved from the whole file's ends, so that the places looked at are those of the step before)
        let (mut a, mut b) = (0, self.len);
        while hi.saturating_sub(lo) > NEAR && b - a > NEAR / 2 {
            let mid = a + (b - a) / 2;
            if mid <= lo {
                a = mid;
                continue;
            }
            if mid >= hi {
                b = mid;
                continue;
            }
            match self.probe(mid, hi)? {
                Some((at, when)) if when < t - 2.0 => (lo, a) = (at, mid),
                _ => (hi, b) = (mid, mid),
            }
        }
        Ok(lo)
    }

    /// Where the steps of the time T are looked for from: where that time is, or FROM, and a little before that.
    fn near(&mut self, from: u64, t: f64) -> Result<(u64, u64), Stop> {
        let at = self.place(from, t)?;
        let Some(n) = at.checked_sub(ASTRAY).filter(|n| *n > 0) else {
            return Ok((at, 0));
        };
        match self.begins(n, at) {
            Err(Stop::Short) => Err(Stop::Short),
            near => Ok((at, near.unwrap_or(at))),
        }
    }

    /// The calls of all the GROUPS, with their ends, in one way through the file: none of it is gone through twice.
    fn gather(&mut self, groups: &mut [Alike]) {
        let mut at = 0;
        loop {
            // (how far what is looked for here may lie, and where the next is looked for)
            let (mut to, mut next) = (0, u64::MAX);
            for g in groups.iter_mut() {
                for c in g.calls.iter_mut().filter(|c| c.end.is_none()) {
                    if c.at + REACH <= at {
                        c.end = Some(End::Lost);
                    } else {
                        to = to.max(c.at + REACH);
                    }
                }
                if !g.sought() {
                    continue;
                }
                match g.past.map(|p| p + ASTRAY) {
                    _ if g.from > at => next = next.min(g.from),
                    Some(over) if over <= at => g.missed = Some(Stop::Far),
                    over => to = over.map_or(u64::MAX, |o| o.max(to)),
                }
            }
            let read = if to > at {
                self.line(at, to)
            } else {
                Err(Stop::Far)
            };
            let (line, after) = match read {
                Ok(l) => l,
                Err(Stop::Far) if next < u64::MAX => {
                    at = next;
                    continue;
                }
                Err(stop) => return self.over(groups, stop),
            };
            let begins = std::mem::replace(&mut at, after);
            if let Some(line) = line {
                gone_by(groups, begins, &line);
            }
        }
    }

    /// GROUPS when nothing more is read, by STOP.
    fn over(&self, groups: &mut [Alike], stop: Stop) {
        for g in groups {
            if g.sought() {
                g.missed = Some(stop);
            }
            for c in g.calls.iter_mut().filter(|c| c.end.is_none()) {
                // (behind the last line there may still come one)
                let near = self.len.saturating_sub(c.at) < REACH;
                c.end = Some(match stop {
                    Stop::Short => End::Unread,
                    Stop::End if near => End::Open,
                    _ => End::Lost,
                });
            }
        }
    }
}

/// LINE as JSON, gone through once.
fn read<'a>(parsed: &'a mut Option<Value>, line: &[u8]) -> &'a Value {
    parsed.get_or_insert_with(|| serde_json::from_slice(line).unwrap_or(Value::Null))
}

/// What LINE, which begins at AT, says of the GROUPS: that one of them was called, or how a call ended.
fn gone_by(groups: &mut [Alike], at: u64, line: &[u8]) {
    let mut parsed: Option<Value> = None;
    if groups.iter().any(Alike::sought)
        && let Some(t) = stamped(line)
    {
        let calls_one = ["tool_use", "_call"]
            .iter()
            .any(|w| memmem::find(line, w.as_bytes()).is_some());
        for g in groups.iter_mut().filter(|g| g.sought()) {
            if t > g.at + 2.0 {
                if at >= g.from {
                    g.past.get_or_insert(at);
                }
            } else if calls_one && (t - g.at).abs() < 0.5 {
                let found = calls(read(&mut parsed, line), g.step).into_iter();
                g.calls.extend(found.map(|(id, given)| Call {
                    id,
                    given,
                    at,
                    end: None,
                }));
            }
        }
    }
    for g in groups {
        for c in g.calls.iter_mut().filter(|c| c.end.is_none()) {
            if at < c.at + REACH && memmem::find(line, c.id.as_bytes()).is_some() {
                c.end = end_of(read(&mut parsed, line), &c.id, g.step);
            }
        }
    }
}

/// When LINE was written, by its own word (`"timestamp":"…"`, not one within a text, whose quotes are escaped).
fn stamped(line: &[u8]) -> Option<f64> {
    const MARK: &[u8] = b"\"timestamp\":\"";
    // (a line's own comes after what was said, in Claude Code's files, and before it in Codex's)
    let at = memmem::rfind(line, MARK)? + MARK.len();
    let end = memchr(b'"', &line[at..])? + at;
    let ts = std::str::from_utf8(&line[at..end]).ok()?;
    sturnus_transcripts::stamp(&Value::String(ts.to_string())).map(|t| t as f64)
}

/// How each of ASKED, steps of the conversation file PATH, ended. LEFT: the bytes that may still be read.
pub fn ends(path: &str, asked: &[Asked], left: &mut u64) -> Vec<Told> {
    let told = |end| Told {
        end,
        given: String::new(),
    };
    let mut out = vec![told(End::Lost); asked.len()];
    if path.is_empty() || sturnus_base::paths::is_shut_real(path) {
        return out;
    }
    let Some(f) = File::open(path).ok() else {
        return out;
    };
    let Some(m) = f.metadata().ok().filter(|m| m.is_file()) else {
        return out;
    };
    let mut tape = Tape {
        f,
        len: m.len(),
        left,
        held: VecDeque::new(),
        bare: HashSet::new(),
        probes: HashMap::new(),
    };
    let mut groups: Vec<Alike> = Vec::new();
    for a in asked {
        if !groups.iter().any(|g| (g.at, g.step) == (a.at, a.step)) {
            groups.push(Alike {
                at: a.at,
                step: a.step,
                of: a.nth.1.max(1),
                from: 0,
                past: None,
                calls: Vec::new(),
                missed: None,
            });
        }
    }
    groups.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut from = 0;
    for g in &mut groups {
        match tape.near(from, g.at) {
            Ok((at, near)) => (from, g.from) = (at, near),
            Err(stop) => g.missed = Some(stop),
        }
    }
    tape.gather(&mut groups);
    for (a, out) in asked.iter().zip(&mut out) {
        let of = groups
            .iter()
            .find(|g| (g.at, g.step) == (a.at, a.step))
            .map(|g| (g.missed, g.calls.get(a.nth.0)));
        *out = match of {
            Some((None, Some(c))) => Told {
                end: c.end.unwrap_or(End::Lost),
                given: c.given.clone(),
            },
            Some((Some(Stop::Short), _)) => told(End::Unread),
            _ => told(End::Lost),
        };
    }
    out
}

/// The calls in the line D that the record has as STEP: the id of each, and all it was given.
fn calls(d: &Value, step: &str) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().map(str::to_string);
    let is = sturnus_transcripts::line_items(d)
        .iter()
        .any(|i| i.get("text").and_then(Value::as_str) == Some(step));
    if !is {
        return Vec::new();
    }
    if let Some(p) = d.get("payload") {
        let given = [p.get("arguments"), p.get("input")];
        let given = given
            .into_iter()
            .flatten()
            .find_map(|v| text(v).filter(|t| !t.is_empty()));
        let id = p.get("call_id").and_then(text);
        return id
            .map(|id| (id, given.unwrap_or_default()))
            .into_iter()
            .collect();
    }
    // (several calls may stand in one line: each is asked of alone)
    d.pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|p| p.get("type").and_then(Value::as_str) == Some("tool_use"))
        .filter(|p| {
            let one = Value::Array(vec![(*p).clone()]);
            sturnus_transcripts::text_of(&one).1 == [step]
        })
        .filter_map(|p| {
            let given = ["/input/command", "/input/skill"];
            let given = given.iter().find_map(|k| p.pointer(k).and_then(text));
            Some((p.get("id").and_then(text)?, given.unwrap_or_default()))
        })
        .collect()
}

/// How the call ID, which the record has as STEP, ended, when the line D is its end.
fn end_of(d: &Value, id: &str, step: &str) -> Option<End> {
    if let Some(p) = d.get("payload") {
        let kind = p.get("type").and_then(Value::as_str)?;
        if p.get("call_id").and_then(Value::as_str) != Some(id) || !kind.ends_with("_output") {
            return None;
        }
        return Some(match failed(p.get("output").unwrap_or(&Value::Null)) {
            Some(true) => End::Badly,
            Some(false) => End::Well,
            None => End::Silent,
        });
    }
    let p = d
        .pointer("/message/content")?
        .as_array()?
        .iter()
        .find(|p| p.get("tool_use_id").and_then(Value::as_str) == Some(id))?;
    let bad = p.get("is_error").and_then(Value::as_bool) == Some(true);
    let said = match p.get("content") {
        Some(Value::String(s)) => s,
        Some(Value::Array(l)) => l
            .iter()
            .find_map(|x| x.get("text").and_then(Value::as_str))
            .unwrap_or_default(),
        _ => "",
    };
    let more = |k: &str| {
        d.get("toolUseResult")
            .and_then(|r| r.get(k))
            .is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)))
    };
    let bash = step.starts_with("Bash(");
    let begins = |text: &str, with: &[&str]| with.iter().any(|b| text.starts_with(b));
    // (it was not allowed, or let go)
    let refused = [
        "Permission ",
        "The user doesn't want",
        "[Request interrupted",
    ];
    // (stopped after a while, whatever of it was at work then)
    let stopped = ["Command timed out", refused[2]];
    Some(match bad {
        true if begins(said, &refused) => End::Silent,
        // (a command's own failure is told with its code; else it was not come to)
        true if bash && !said.is_empty() && !said.starts_with("Exit code ") => End::Silent,
        true if bash && said.lines().nth(1).is_some_and(|l| begins(l, &stopped)) => End::Silent,
        true => End::Badly,
        // (it runs on by itself; it was let go; a part of it failed behind another)
        false
            if bash
                && (more("backgroundTaskId")
                    || more("interrupted")
                    || more("hiddenRunFailure")
                    || begins(said, RUNS_ON)) =>
        {
            End::Silent
        }
        false => End::Well,
    })
}

/// Whether what Codex was given back of a call, OUTPUT, says that its command failed: by the code Codex itself wrote
/// beside what it showed, never by what it showed. None where it says none, or more than one: which is whose is not said.
fn failed(output: &Value) -> Option<bool> {
    let mut codes = Vec::new();
    match output {
        Value::String(s) => {
            if !fields(s, &mut codes) {
                codes.extend(headed(s));
            }
        }
        // (what its script ran: a head, then what the script handed on, whole results among it)
        Value::Array(l) => {
            for (i, x) in l.iter().enumerate() {
                let t = x.get("text").and_then(Value::as_str).unwrap_or_default();
                if !fields(t, &mut codes) && i == 0 {
                    codes.extend(headed(t));
                }
            }
        }
        v => within(v, &mut codes, 0),
    }
    match codes[..] {
        [code] => Some(code != 0),
        _ => None,
    }
}

/// The codes in TEXT, where that is JSON (whether it is).
fn fields(text: &str, codes: &mut Vec<i64>) -> bool {
    if !text.trim_start().starts_with(['{', '[']) {
        return false;
    }
    match serde_json::from_str::<Value>(text) {
        Ok(v) => {
            within(&v, codes, 0);
            true
        }
        Err(_) => false,
    }
}

fn within(v: &Value, codes: &mut Vec<i64>, deep: u8) {
    match v {
        Value::Object(o) => {
            // (`{"output": …, "metadata": {"exit_code": …}}`: how Codex's shell gives a command back)
            let beside = o
                .get("output")
                .and(v.pointer("/metadata/exit_code"))
                .and_then(Value::as_i64);
            if beside.is_some() {
                codes.extend(beside);
            } else if let Some(c) = o.get("exit_code").and_then(Value::as_i64)
                && [
                    "output",
                    "chunk_id",
                    "wall_time_seconds",
                    "duration_seconds",
                ]
                .iter()
                .any(|k| o.contains_key(*k))
            {
                codes.push(c);
            } else if deep < 4 {
                o.values().for_each(|x| within(x, codes, deep + 1));
            }
        }
        Value::Array(l) if deep < 4 => l.iter().for_each(|x| within(x, codes, deep + 1)),
        _ => {}
    }
}

/// The code in the lines Codex writes over what a command showed.
fn headed(text: &str) -> Option<i64> {
    let code = |l: &str| {
        ["Process exited with code ", "Exit code: "]
            .iter()
            .find_map(|b| l.strip_prefix(b)?.trim().parse().ok())
    };
    let head: Vec<&str> = text.lines().take(12).collect();
    match head.iter().position(|l| *l == "Output:") {
        Some(n) => head[..n].iter().find_map(|l| code(l)),
        None => head.first().and_then(|l| code(l)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_code_is_codex_s_own_word() {
        for (said, want) in [
            (
                json!("Exit code: 1\nWall time: 0.1 seconds\nOutput:\nx"),
                Some(true),
            ),
            (
                json!(
                    "Chunk ID: a\nWall time: 1 seconds\nProcess exited with code 0\nOutput:\nExit code: 3"
                ),
                Some(false),
            ),
            (
                json!(
                    "Wall time: 1 seconds\nProcess running with session ID 7\nOutput:\nProcess exited with code 3"
                ),
                None,
            ),
            (json!("all is well\nExit code: 1"), None),
            (
                json!(
                    "{\"output\":\"Exit code: 1\",\"metadata\":{\"exit_code\":0,\"duration_seconds\":0.1}}"
                ),
                Some(false),
            ),
            (
                json!(
                    "{\"output\":\"fine\",\"metadata\":{\"exit_code\":2,\"duration_seconds\":0.1}}"
                ),
                Some(true),
            ),
            (json!("{\"exit_code\":2}"), None),
            (
                json!("{\"output\":\"Exit code: 1\",\"metadata\":{\"exit_code\":0}}"),
                Some(false),
            ),
            (
                json!("{\"output\":\"Exit code: 1\",\"metadata\":{\"exit_code\":2}}"),
                Some(true),
            ),
            (
                json!([{"type": "input_text", "text": "Script completed\nWall time 0.2 seconds\nOutput:\n"},
                    {"type": "input_text", "text": "{\"chunk_id\":\"a\",\"exit_code\":1,\"output\":\"\"}"}]),
                Some(true),
            ),
            (
                json!([{"type": "input_text", "text": "Script completed\nOutput:\n"}, {"type": "input_text", "text": "Exit code: 1\nx"}]),
                None,
            ),
            (
                json!([{"type": "input_text", "text": "Script completed\nOutput:\n"},
                    {"type": "input_text", "text": "[{\"output\":\"\",\"exit_code\":0},{\"output\":\"\",\"exit_code\":1}]"}]),
                None,
            ),
            (
                json!([{"type": "input_text", "text": "Script completed\nOutput:\n"},
                    {"type": "input_text", "text": "[{\"output\":\"\",\"exit_code\":1},{\"output\":\"\",\"exit_code\":1}]"}]),
                None,
            ),
            (json!([{"type": "input_image"}]), None),
            (Value::Null, None),
        ] {
            assert_eq!(failed(&said), want, "{said}");
        }
    }
}
