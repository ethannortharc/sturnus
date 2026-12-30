//! One step of a conversation, whole, out of the agent's own file. The record keeps a line of each step (`line_items`:
//! its tool and the first words of what it was given), which is enough to follow a conversation by; what it was given
//! and what came of it is read from where it lies when somebody asks for that one step.
//!
//! A step is found by its second and its line in the record. These files run to gigabytes and their lines to megabytes:
//! where its second can lie is found by halving, as the lines of a file stand in the order of their times, and there it is
//! looked for as it is written; only the lines that hold it are read as JSON. (What is not found so is looked for in the
//! whole of the file, from its end.)

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::LazyLock;

use regex::bytes::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::py;

use crate::convs::stamp;
use crate::items::text_of;
use crate::py::{Obj, at, get, head, loads_bytes, or_ref, py_str, str_or};

/// A step: its tool, what that was given, and what came of it (None while nothing has).
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub given: Value,
    pub came: Option<Came>,
}

/// What came of a step: the words the agent read, whether it failed, the exit code of a command where one is said, and
/// what its program noted of it beside them (Claude Code's `toolUseResult`; Codex's own account of a command or of a
/// change to files, or `{items: […]}`, all that its program did between the call and the answer). Null when there is none.
/// HEADED: the words begin with what whoever ran the command says of it, its code and its time; the rest is the command's.
#[derive(Clone, Debug, PartialEq)]
pub struct Came {
    pub text: String,
    pub bad: bool,
    pub code: Option<i64>,
    pub headed: bool,
    pub more: Value,
}

/// How much of a file is held at once.
const BLOCK: u64 = 8 << 20;
/// A line longer than this is not read (a step's own is never near it; pictures make lines long).
const LINE_MOST: u64 = 64 << 20;
/// How far behind a step what came of it is looked for.
const AHEAD: u64 = 256 << 20;
/// How far of that is gone through for what its program did, and how many such things are kept.
const DID: (u64, usize) = (24 << 20, 60);
/// How far before a step the beginning of its turn is looked for: what others were still at work then lies between.
const BACK: u64 = 256 << 20;
/// How far from where its second should lie a step is looked for before the whole file is.
const NEAR: u64 = 4 * BLOCK;
/// What Codex's program does for a step, by the names it notes it under.
const DOING: &[&str] = &[
    "CommandExecution",
    "FileChange",
    "Extension",
    "McpToolCall",
    "ImageView",
    "SubAgentActivity",
];

/// The step in the file PATH at the second AT (as `stamp` reads its line's time) that the record shows as TEXT, the one
/// after NTH others that are the same in both. One the record shows in other words (an earlier version wrote its line) is
/// taken where it is the only one of that second; one shown with no words at all, by the name of its tool.
pub fn step_at(path: &str, at_second: i64, text: &str, nth: usize) -> io::Result<Option<Step>> {
    let mut f = File::open(path)?;
    let Some(when) = chrono::DateTime::from_timestamp(at_second, 0) else {
        return Ok(None);
    };
    let second = when.format("%Y-%m-%dT%H:%M:%S").to_string();
    let size = f.metadata()?.len();
    let near = behind(&mut f, second.as_bytes(), size)?;
    let mut calls = calls_at(&mut f, &second, at_second, near, NEAR)?;
    if calls.is_empty() && size > NEAR {
        calls = calls_at(&mut f, &second, at_second, size, u64::MAX)?;
    }
    let find = |is: &dyn Fn(&Call) -> bool| calls.iter().filter(|(_, c)| is(c)).nth(nth);
    let bare = text.strip_suffix("()");
    let Some((to, call)) = find(&|c| c.text == text)
        .or_else(|| find(&|c| bare == Some(c.name.as_str())))
        .or(calls.first().filter(|_| calls.len() == 1))
    else {
        return Ok(None);
    };
    let came = came_of(&mut f, *to, call)?;
    Ok(Some(Step {
        name: call.name.clone(),
        given: call.given.clone(),
        came,
    }))
}

struct Call {
    id: String,
    name: String,
    given: Value,
    text: String,
}

/// WORDS as they stand, to be looked for in bytes.
fn finder(words: &str) -> Regex {
    Regex::new(&regex::escape(words)).unwrap()
}

/// The steps begun on a line, each with the line the record makes of it (`line_items`).
fn calls_of(d: &Value) -> Vec<Call> {
    let mut out = vec![];
    if get(d, "type").as_str() == Some("response_item") {
        let p = get(d, "payload");
        if matches!(
            get(p, "type").as_str(),
            Some("function_call" | "custom_tool_call")
        ) {
            let what = str_or(&[get(p, "arguments"), get(p, "input")]);
            let name = py_str(get(p, "name"));
            out.push(Call {
                id: py_str(get(p, "call_id")),
                text: format!("{name}({})", head(&what, 160)),
                name,
                // (what a function is given is JSON in a string; what a tool of its own form is given is plain words)
                given: loads_bytes(what.as_bytes())
                    .filter(Value::is_object)
                    .unwrap_or(Value::String(what)),
            });
        }
        return out;
    }
    let m = get(d, "message");
    let content = or_ref(get(m, "content"), get(d, "content"));
    for x in content.as_array().into_iter().flatten() {
        if get(x, "type").as_str() == Some("tool_use") {
            let one = Value::Array(vec![x.clone()]);
            out.push(Call {
                id: py_str(get(x, "id")),
                name: py_str(get(x, "name")),
                given: get(x, "input").clone(),
                text: text_of(&one).1.pop().unwrap_or_default(),
            });
        }
    }
    out
}

/// Whether what a step was given is a command, or words for one that runs (or, for Codex, a program of its own).
fn runs(c: &Call) -> bool {
    ["command", "cmd", "chars"]
        .iter()
        .any(|k| !get(&c.given, k).is_null())
        || c.name == "exec"
}

/// The exit code the words of a command's answer say at their head: `Exit code: 1`, or `Process exited with code 1` among
/// the lines before its output, as Codex has written them.
fn code_in(words: &str) -> Option<i64> {
    static SAID: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"\A(?:Chunk ID: [^\n]*\n)?(?:Wall time: [^\n]*\n)?(?:Process exited with code|Exit code:?) (-?\d{1,10})(?:\n|\z)",
        )
        .unwrap()
    });
    SAID.captures(words)?[1].parse().ok()
}

/// Whether what Codex noted of a step (MORE, an event of its own) says that it failed.
fn failed(more: &Value) -> bool {
    let got = get(more, "result");
    get(more, "success").as_bool() == Some(false)
        || !get(got, "Err").is_null()
        || get(get(got, "Ok"), "isError").as_bool() == Some(true)
}

/// What came of the step CALL, from the lines behind FROM.
fn came_of(f: &mut File, from: u64, call: &Call) -> io::Result<Option<Came>> {
    let id = call.id.as_str();
    if id.is_empty() {
        return Ok(None);
    }
    let needle = finder(&format!("\"{id}\""));
    let end = f.metadata()?.len().min(from.saturating_add(AHEAD));
    let (mut more, mut said) = (Value::Null, None);
    let mut at_byte = from;
    while at_byte < end && said.is_none() {
        let to = (at_byte + BLOCK).min(end);
        let block = read_at(f, at_byte, to)?;
        let mut seen = 0;
        for hit in needle.find_iter(&block) {
            let pos = at_byte + hit.start() as u64;
            if pos < seen {
                continue;
            }
            let (a, b) = line_around(f, pos)?;
            seen = b;
            let Some(d) = line(f, a, b)? else { continue };
            if get(&d, "type").as_str() == Some("event_msg") {
                let p = get(&d, "payload");
                let kind = get(p, "type").as_str().unwrap_or("");
                if kind.ends_with("_end") && get(p, "call_id").as_str() == Some(id) {
                    more = p.clone();
                }
            } else if let Some(c) = answer(&d, id) {
                if more.is_null() && get(&d, "type").as_str() == Some("response_item") {
                    let did = did(f, from, a, id)?;
                    if !did.is_empty() {
                        more = json!({"items": did});
                    }
                }
                said = Some(c);
                break;
            }
        }
        // (a mark that lies across two blocks is met in the second)
        at_byte = if to == end { end } else { to - 128 };
    }
    Ok(said.map(|mut c| {
        if c.more.is_null() {
            c.more = more;
        }
        if runs(call) {
            // (a line that says a code may be what the command itself wrote, one that shows a log: where its words were
            // taken out of JSON already, and where they are noted beside as its own and nothing stands above them)
            let wrote = ["stdout", "stderr"].map(|k| get(&c.more, k).as_str().unwrap_or("").trim());
            let own = c.code.is_some()
                || (wrote.iter()).any(|w| !w.is_empty() && c.text.trim().starts_with(head(w, 200)));
            let said = code_in(&c.text).filter(|_| !own);
            c.headed = said.is_some();
            c.code = (c.code)
                .or_else(|| get(&c.more, "exit_code").as_i64())
                .or(said);
            // (one that leaves with another code than nought has failed, whatever its answer is marked as; Claude Code
            // knows which of them mean something else, and marks those that do not. Codex's account says what it is)
            let claude = !get(&c.more, "interrupted").is_null()
                || (!get(&c.more, "stdout").is_null() && get(&c.more, "type").is_null());
            c.bad |= !claude && c.code.is_some_and(|n| n != 0);
            c.bad |= call.name == "exec" && c.text.starts_with("Script failed\n");
        }
        c.bad |= failed(&c.more);
        c
    }))
}

/// What Codex's program did for the call ID between the bytes FROM and TO of its file, in its own account: a call of its
/// newer versions is a small program, and only these lines say which commands it ran and what it changed. They do not say
/// for which call: what was done while another one was at work too is left out of both (their own words say it), and so is
/// what was done where that cannot be known.
fn did(f: &mut File, from: u64, to: u64, id: &str) -> io::Result<Vec<Value>> {
    let mut open = at_work(f, from, BACK)?;
    if let Some(open) = &mut open {
        open.remove(id);
    }
    let block = read_at(f, from, to.min(from + DID.0))?;
    let mut out = vec![];
    for l in block.split(|b| *b == b'\n') {
        match (turn(l), &mut open) {
            (Some(Turn::Begun), open) => *open = Some(BTreeSet::new()),
            (Some(Turn::Call(id)), Some(open)) => _ = open.insert(id),
            (Some(Turn::Answer(id)), Some(open)) => _ = open.remove(&id),
            _ => {}
        }
        if !headed(l, b"\"item_completed\"") {
            continue;
        }
        let Some(d) = loads_bytes(l) else { continue };
        let item = get(get(&d, "payload"), "item");
        let its = get(item, "id").as_str().unwrap_or("");
        let alone = open.as_ref().is_some_and(BTreeSet::is_empty);
        let ours = its == id || (alone && !its.starts_with("call_"));
        if ours
            && get(item, "type")
                .as_str()
                .is_some_and(|t| DOING.contains(&t))
        {
            out.push(item.clone());
            if out.len() == DID.1 {
                break;
            }
        }
    }
    Ok(out)
}

/// Whether WORDS stand at the head of the line L, where it says what it is.
fn headed(l: &[u8], words: &[u8]) -> bool {
    let head = &l[..l.len().min(400)];
    head.windows(words.len()).any(|w| w == words)
}

/// What a line of Codex's file is to the calls that are at work: a turn begins (one that never had its answer was broken
/// off with the turn before), a call, an answer to one.
enum Turn {
    Begun,
    Call(String),
    Answer(String),
}

fn turn(l: &[u8]) -> Option<Turn> {
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""call_id":\s?"([^"\\]{1,200})""#).unwrap());
    let begun: [&[u8]; 2] = [br#""type":"task_started""#, br#""type": "task_started""#];
    if begun.iter().any(|w| headed(l, w)) {
        return Some(Turn::Begun);
    }
    let call = headed(l, b"_call\"");
    if !(call || headed(l, b"_call_output\"")) || !headed(l, b"\"response_item\"") {
        return None;
    }
    let id = String::from_utf8_lossy(&ID.captures(l)?[1]).into_owned();
    Some(if call {
        Turn::Call(id)
    } else {
        Turn::Answer(id)
    })
}

/// The calls that had no answer yet at the byte TO of Codex's file, where a line ends: gone through backwards to where
/// their turn begins. None where that is more than MOST bytes back.
fn at_work(f: &mut File, to: u64, most: u64) -> io::Result<Option<BTreeSet<String>>> {
    let (mut open, mut answered) = (BTreeSet::new(), BTreeSet::new());
    let (mut at, mut step, mut rest) = (to, 1 << 20, vec![]);
    while at > 0 {
        if to - at >= most {
            return Ok(None);
        }
        let from = at.saturating_sub(step.min(most - (to - at)));
        let mut block = read_at(f, from, at)?;
        block.append(&mut rest);
        // (its first line begins before it, and is read with what is there)
        let whole = match block.iter().position(|c| *c == b'\n') {
            _ if from == 0 => 0,
            Some(i) => i + 1,
            None => block.len(),
        };
        for l in block[whole..].rsplit(|b| *b == b'\n') {
            match turn(l) {
                Some(Turn::Begun) => return Ok(Some(open)),
                Some(Turn::Answer(id)) => _ = answered.insert(id),
                Some(Turn::Call(id)) if !answered.remove(&id) => _ = open.insert(id),
                _ => {}
            }
        }
        block.truncate(whole);
        rest = block;
        (at, step) = (from, (step * 2).min(BLOCK));
    }
    Ok(Some(open))
}

/// The answer to the step ID, when this is the line that has it.
fn answer(d: &Value, id: &str) -> Option<Came> {
    if get(d, "type").as_str() == Some("response_item") {
        let p = get(d, "payload");
        let done = matches!(
            get(p, "type").as_str(),
            Some("function_call_output" | "custom_tool_call_output")
        );
        if !done || get(p, "call_id").as_str() != Some(id) {
            return None;
        }
        // (its words are as they are; or, a command's, JSON with them and its exit code, and nothing else. Other JSON is
        // what a tool gave)
        let words = words_of(get(p, "output"));
        let code = |v: &Value| get(get(v, "metadata"), "exit_code").as_i64();
        let only = |v: &Value, names: [&str; 2]| {
            (v.as_object()).is_some_and(|o| o.keys().all(|k| names.contains(&k.as_str())))
        };
        let inner = loads_bytes(words.as_bytes()).filter(|v| {
            only(v, ["output", "metadata"])
                && only(get(v, "metadata"), ["exit_code", "duration_seconds"])
                && get(v, "output").is_string()
                && code(v).is_some()
        });
        let code = inner.as_ref().and_then(code);
        return Some(Came {
            bad: code.is_some_and(|c| c != 0),
            code,
            headed: false,
            text: inner.as_ref().map_or(words, |v| py_str(get(v, "output"))),
            more: Value::Null,
        });
    }
    let found = get(get(d, "message"), "content")
        .as_array()?
        .iter()
        .find(|x| get(x, "tool_use_id").as_str() == Some(id))?;
    Some(Came {
        text: words_of(get(found, "content")),
        bad: get(found, "is_error").as_bool() == Some(true),
        code: None,
        headed: false,
        more: get(d, "toolUseResult").clone(),
    })
}

/// The words of an answer: they themselves, or those of its parts.
fn words_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(_) => text_of(v).0,
        Value::Object(o) => py_str(or_ref(at(o, "content"), at(o, "output"))),
        _ => String::new(),
    }
}

/// Behind which byte of F, SIZE long, no line of the second WANT lies, as far as its lines stand in the order of their times.
fn behind(f: &mut File, want: &[u8], size: u64) -> io::Result<u64> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""timestamp":\s?"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)"#).unwrap()
    });
    const PIECE: u64 = 256 << 10;
    let (mut lo, mut hi) = (0, size);
    while hi - lo > BLOCK {
        let mid = lo + (hi - lo) / 2;
        // (the first time that is said behind the middle; a line can be longer than a piece)
        let (mut at, mut said) = (mid, None);
        while at < hi && said.is_none() {
            let b = read_at(f, at, (at + PIECE).min(hi))?;
            said = TIME.captures(&b).map(|m| m[1].to_vec());
            at += PIECE - 128;
        }
        match said {
            Some(t) if t.as_slice() <= want => lo = mid,
            _ => hi = mid,
        }
    }
    Ok((hi + PIECE).min(size))
}

/// The steps begun in SECOND (AT, as `stamp` reads it), each with where its line ends, in the file's order: looked for from
/// the byte TO backwards, MOST far while none is found. The lines of one second lie together.
fn calls_at(
    f: &mut File,
    second: &str,
    at: i64,
    mut to: u64,
    most: u64,
) -> io::Result<Vec<(u64, Call)>> {
    let needle = finder(second);
    let (mut out, mut lines) = (vec![], BTreeSet::new());
    let end = to.saturating_sub(most);
    loop {
        let from = to.saturating_sub(BLOCK);
        let block = read_at(f, from, to)?;
        let (mut here, mut seen) = (false, 0);
        for hit in needle.find_iter(&block) {
            let pos = from + hit.start() as u64;
            if pos < seen {
                continue;
            }
            let (a, b) = line_around(f, pos)?;
            seen = b;
            if !lines.insert((a, b)) {
                here = true;
                continue;
            }
            // (the words of another line may name this second too)
            let Some(d) = line(f, a, b)? else { continue };
            if stamp(get(&d, "timestamp")) == Some(at) {
                here = true;
                out.extend(calls_of(&d).into_iter().map(|c| (b, c)));
            }
        }
        if from == 0 || (!here && !out.is_empty()) || (out.is_empty() && from <= end) {
            out.sort_by_key(|(b, _)| *b);
            return Ok(out);
        }
        to = from + 128; // (a time that lies across two blocks)
    }
}

fn read_at(f: &mut File, from: u64, to: u64) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    tests::READ.with(|n| n.set(n.get() + (to - from)));
    let mut b = Vec::with_capacity((to - from) as usize);
    f.seek(SeekFrom::Start(from))?;
    f.take(to - from).read_to_end(&mut b)?;
    Ok(b)
}

/// Where the line that holds the byte at POS begins and ends (its end: past its last byte, before the newline).
fn line_around(f: &mut File, pos: u64) -> io::Result<(u64, u64)> {
    const STEP: u64 = 64 << 10;
    let size = f.metadata()?.len();
    let mut from = pos;
    let begin = loop {
        let a = from.saturating_sub(STEP);
        let b = read_at(f, a, from)?;
        if let Some(i) = b.iter().rposition(|c| *c == b'\n') {
            break a + i as u64 + 1;
        }
        if a == 0 {
            break 0;
        }
        from = a;
    };
    let mut to = pos;
    let end = loop {
        let z = (to + STEP).min(size);
        let b = read_at(f, to, z)?;
        if let Some(i) = b.iter().position(|c| *c == b'\n') {
            break to + i as u64;
        }
        if z == size || b.is_empty() {
            break to + b.len() as u64;
        }
        to = z;
    };
    Ok((begin, end))
}

fn line(f: &mut File, from: u64, to: u64) -> io::Result<Option<Value>> {
    if to - from > LINE_MOST {
        return Ok(None);
    }
    let b = read_at(f, from, to)?;
    Ok(loads_bytes(&b).or_else(|| py::loads(&String::from_utf8_lossy(&b)).ok()))
}

/// V for a page: every string of more than EACH characters cut there, the data of pictures left out, all of it together
/// some MOST characters at most. Whether anything was cut.
pub fn trimmed(v: &Value, each: usize, most: &mut usize) -> (Value, bool) {
    match v {
        Value::String(s) => {
            let room = each.min(*most);
            let cut = s.len() > room;
            let kept = if cut {
                let mut end = room;
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                &s[..end]
            } else {
                s.as_str()
            };
            *most -= kept.len().min(*most);
            (kept.into(), cut)
        }
        Value::Array(a) => {
            let (mut out, mut cut) = (vec![], false);
            for x in a {
                if *most == 0 {
                    cut = true;
                    break;
                }
                let (x, c) = trimmed(x, each, most);
                cut |= c;
                out.push(x);
            }
            (Value::Array(out), cut)
        }
        Value::Object(o) => {
            let (mut out, mut cut) = (Map::new(), false);
            for (k, x) in o {
                if matches!(k.as_str(), "data" | "base64" | "image_url")
                    && x.as_str().is_some_and(|s| s.len() > 1000)
                {
                    continue;
                }
                let (x, c) = trimmed(x, each, most);
                cut |= c;
                out.insert(k.clone(), x);
            }
            (Value::Object(out), cut)
        }
        _ => {
            *most -= 8.min(*most);
            (v.clone(), false)
        }
    }
}

/// Whether some string within V holds WORDS.
pub fn holds(v: &Value, words: &str) -> bool {
    match v {
        Value::String(s) => s.contains(words),
        Value::Array(a) => a.iter().any(|x| holds(x, words)),
        Value::Object(o) => o.values().any(|x| holds(x, words)),
        _ => false,
    }
}

impl Step {
    /// The step for a page: `{name, given, text, bad, code, headed, more, cut}`; no `text` while nothing came of it, no
    /// `code` where none was said, `headed` only where the words are.
    pub fn shown(&self) -> Obj {
        let mut most = 6 << 20;
        let (given, a) = trimmed(&self.given, 4 << 20, &mut most);
        let mut out = Map::new();
        out.insert("name".into(), self.name.clone().into());
        out.insert("given".into(), given);
        let mut cut = a;
        if let Some(c) = &self.came {
            let mut most = 1 << 20;
            let (text, a) = trimmed(&c.text.clone().into(), 200 << 10, &mut most);
            let (more, b) = trimmed(&c.more, 200 << 10, &mut most);
            cut |= a || b;
            out.insert("text".into(), text);
            out.insert("bad".into(), c.bad.into());
            if let Some(n) = c.code {
                out.insert("code".into(), n.into());
            }
            if c.headed {
                out.insert("headed".into(), true.into());
            }
            out.insert("more".into(), more);
        }
        out.insert("cut".into(), json!(cut));
        out
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Write;

    use super::*;

    thread_local! {
        /// How many bytes were read.
        pub static READ: Cell<u64> = const { Cell::new(0) };
    }

    fn file(lines: &[Value]) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
        f
    }

    fn call(ts: &str, id: &str, name: &str, input: Value) -> Value {
        json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}, "timestamp": ts})
    }

    fn came(ts: &str, id: &str, content: Value, more: Value) -> Value {
        json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": content}]}, "toolUseResult": more, "timestamp": ts})
    }

    fn second(ts: &str) -> i64 {
        stamp(&json!(ts)).unwrap()
    }

    #[test]
    fn a_step_of_claude_code_is_found_with_what_came_of_it() {
        let (a, b) = ("2026-01-02T03:04:05.100Z", "2026-01-02T03:04:05.900Z");
        let f = file(&[
            json!({"type": "user", "message": {"role": "user", "content": "at 2026-01-02T03:04:05 do it"}, "timestamp": "2026-01-02T03:04:00.000Z"}),
            call(
                a,
                "t1",
                "Bash",
                json!({"command": "ls", "description": "x"}),
            ),
            call(b, "t2", "Bash", json!({"command": "ls"})),
            call(
                b,
                "t3",
                "mcp__v__show_widget",
                json!({"title": "a", "widget_code": "<p>é</p>"}),
            ),
            came(
                "2026-01-02T03:04:06.000Z",
                "t2",
                json!([{"type": "text", "text": "two"}, {"type": "image", "source": {}}]),
                json!({"stdout": "two"}),
            ),
            came("2026-01-02T03:04:07.000Z", "t1", json!("one"), Value::Null),
        ]);
        let p = f.path().to_str().unwrap();
        let get = |text: &str, nth| step_at(p, second(a), text, nth).unwrap();
        let one = get("Bash(ls)", 0).unwrap();
        assert_eq!(one.given, json!({"command": "ls", "description": "x"}));
        assert_eq!(one.came.unwrap().text, "one");
        let two = get("Bash(ls)", 1).unwrap().came.unwrap();
        assert_eq!(
            (two.text.as_str(), two.more),
            ("two", json!({"stdout": "two"}))
        );
        // (nothing came of it yet; one that is not there; another second)
        let w = get("mcp__v__show_widget()", 0).unwrap();
        assert_eq!(
            (w.given["widget_code"].as_str(), w.came),
            (Some("<p>é</p>"), None)
        );
        assert_eq!(get("Bash(ls)", 2), None);
        assert_eq!(step_at(p, second(a) + 9, "Bash(ls)", 0).unwrap(), None);
        // (as an earlier version wrote it, which had no words for such a one; other words tell nothing)
        assert_eq!(get("Bash()", 1).unwrap().came.unwrap().text, "two");
        assert_eq!((get("Bash()", 2), get("Bash(pwd)", 0)), (None, None));
    }

    #[test]
    fn a_step_of_codex_is_found_with_its_own_account() {
        let ts = "2026-01-02T03:04:05.100Z";
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let f = file(&[
            item(
                json!({"type": "function_call", "name": "exec_command", "arguments": "{\"cmd\":\"ls\"}", "call_id": "c1"}),
            ),
            json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "exec_command_end", "call_id": "c1", "exit_code": 2}}),
            item(
                json!({"type": "function_call_output", "call_id": "c1", "output": "{\"output\":\"no\",\"metadata\":{\"exit_code\":2}}"}),
            ),
            item(
                json!({"type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n", "call_id": "c2"}),
            ),
            json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "patch_apply_end", "call_id": "c2", "changes": {"/w/a": {}}}}),
            item(
                json!({"type": "custom_tool_call_output", "call_id": "c2", "output": [{"type": "input_text", "text": "Success"}]}),
            ),
        ]);
        let p = f.path().to_str().unwrap();
        let ls = step_at(p, second(ts), "exec_command({\"cmd\":\"ls\"})", 0)
            .unwrap()
            .unwrap();
        assert_eq!(ls.given, json!({"cmd": "ls"}));
        let c = ls.came.unwrap();
        assert_eq!(
            (c.text.as_str(), c.bad, c.more["exit_code"].as_i64()),
            ("no", true, Some(2))
        );
        let patch = step_at(p, second(ts), "apply_patch(*** Begin Patch\n)", 0)
            .unwrap()
            .unwrap();
        assert_eq!(patch.given, json!("*** Begin Patch\n"));
        let c = patch.came.unwrap();
        assert_eq!(
            (c.text.as_str(), c.more["changes"]["/w/a"].is_object()),
            ("Success", true)
        );
    }

    /// (a call of Codex's newer versions is a small program: what it ran and changed is in the lines between it and its answer)
    #[test]
    fn a_step_of_codex_s_that_is_a_program_shows_what_it_did() {
        let (ts, later) = ("2026-01-02T03:04:05.100Z", "2026-01-02T03:04:09.000Z");
        let done = |item: Value| json!({"timestamp": later, "type": "event_msg", "payload": {"type": "item_completed", "item": item}});
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let ran = json!({"type": "CommandExecution", "command": ["bash", "-lc", "ls"], "exit_code": 0, "aggregated_output": "a\n"});
        let changed =
            json!({"type": "FileChange", "changes": {"/w/a": {"type": "add", "content": "x\n"}}});
        let f = file(&[
            done(ran.clone()),
            item(
                json!({"type": "custom_tool_call", "name": "exec", "input": "await tools.exec_command({cmd: \"ls\"})", "call_id": "c1"}),
            ),
            done(json!({"type": "Reasoning", "summary_text": []})),
            done(ran.clone()),
            done(changed.clone()),
            item(
                json!({"type": "custom_tool_call_output", "call_id": "c1", "output": [{"type": "input_text", "text": "done"}]}),
            ),
            done(changed.clone()),
        ]);
        let s = step_at(
            f.path().to_str().unwrap(),
            second(ts),
            "exec(await tools.exec_command({cmd: \"ls\"}))",
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!(s.came.unwrap().more, json!({"items": [ran, changed]}));
    }

    /// The answer to the only step of a file of Codex's: a call NAME given GIVEN, what its program noted in between, and OUT.
    fn of_codex(name: &str, given: &str, noted: &[Value], out: Value) -> Came {
        let ts = "2026-01-02T03:04:05.100Z";
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let mut lines = vec![item(
            json!({"type": "function_call", "name": name, "arguments": given, "call_id": "c1"}),
        )];
        lines.extend(noted.iter().map(
            |p| json!({"timestamp": "2026-01-02T03:04:06.000Z", "type": "event_msg", "payload": p}),
        ));
        lines.push(item(
            json!({"type": "function_call_output", "call_id": "c1", "output": out}),
        ));
        let f = file(&lines);
        step_at(
            f.path().to_str().unwrap(),
            second(ts),
            &format!("{name}({given})"),
            0,
        )
        .unwrap()
        .unwrap()
        .came
        .unwrap()
    }

    #[test]
    fn a_command_that_leaves_with_another_code_than_nought_has_failed_however_that_is_said() {
        let ran = r#"{"cmd":"false"}"#;
        let end =
            |code: i64| json!({"type": "exec_command_end", "call_id": "c1", "exit_code": code});
        let said = |c: &Came| (c.bad, c.code, c.text.clone());
        // (by the event alone; at the head of its words, in each of the forms there have been; as JSON)
        for (noted, out, want) in [
            (vec![end(1)], "", (true, Some(1), "")),
            (vec![end(0)], "ok", (false, Some(0), "ok")),
            (vec![], "Exit code 1\n", (true, Some(1), "Exit code 1\n")),
            (
                vec![],
                "Exit code: 101\nWall time: 0.2 seconds\nOutput:\nerror",
                (
                    true,
                    Some(101),
                    "Exit code: 101\nWall time: 0.2 seconds\nOutput:\nerror",
                ),
            ),
            (
                vec![],
                "Chunk ID: a1\nWall time: 0.2 seconds\nProcess exited with code 2\nOutput:\nno",
                (
                    true,
                    Some(2),
                    "Chunk ID: a1\nWall time: 0.2 seconds\nProcess exited with code 2\nOutput:\nno",
                ),
            ),
            (
                vec![],
                r#"{"output":"no","metadata":{"exit_code":3}}"#,
                (true, Some(3), "no"),
            ),
            // (its words speak of one further down: those are its words)
            (
                vec![],
                "log\nExit code: 1\n",
                (false, None, "log\nExit code: 1\n"),
            ),
            // (nor is one that such a command shows of a log, taken out of its JSON)
            (
                vec![],
                r#"{"output":"Exit code: 1\n","metadata":{"exit_code":0}}"#,
                (false, Some(0), "Exit code: 1\n"),
            ),
        ] {
            let c = of_codex("shell", ran, &noted, json!(out));
            assert_eq!(said(&c), (want.0, want.1, want.2.to_string()), "{out}");
            let head = matches!(out.as_bytes(), [b'E', b'x', ..] | [b'C', b'h', ..]);
            assert_eq!(c.headed, head, "{out}");
        }
        // (its account has what it wrote beside its code, in the names Claude Code has for them too)
        let end = json!({"type": "exec_command_end", "call_id": "c1", "stdout": "", "stderr": "no", "exit_code": 2, "status": "failed"});
        let c = of_codex(
            "exec_command",
            ran,
            &[end],
            json!("Wall time: 1 seconds\nProcess exited with code 2\nOutput:\nno"),
        );
        assert_eq!((c.bad, c.code, c.headed), (true, Some(2), true));
        // (a tool that is no command and whose words begin like that; a program of Codex's own; a change that did not take)
        assert!(!of_codex("read_log", r#"{"of":"x"}"#, &[], json!("Exit code: 1\n")).bad);
        let c = of_codex(
            "exec",
            "text(1)",
            &[],
            json!("Script failed\nWall time 0.1 seconds\nOutput:\nno such name"),
        );
        assert_eq!((c.bad, c.code), (true, None));
        let no = json!({"type": "patch_apply_end", "call_id": "c1", "success": false});
        assert!(of_codex("apply_patch", "x", &[no], json!("no")).bad);
        for (got, bad) in [
            (json!({"Err": "not there"}), true),
            (json!({"Ok": {"content": [], "isError": true}}), true),
            (json!({"Ok": {"content": []}}), false),
        ] {
            let end = json!({"type": "mcp_tool_call_end", "call_id": "c1", "result": got});
            assert_eq!(of_codex("find", "{}", &[end], json!("x")).bad, bad);
        }
        // (Claude Code says itself which of its commands failed: a search that found nothing did not)
        let f = file(&[
            call(
                "2026-01-02T03:04:05.100Z",
                "t1",
                "Bash",
                json!({"command": "grep x a"}),
            ),
            came(
                "2026-01-02T03:04:06.000Z",
                "t1",
                json!("Exit code 1"),
                json!({"stdout": "", "stderr": "", "interrupted": false}),
            ),
        ]);
        let s = step_at(
            f.path().to_str().unwrap(),
            second("2026-01-02T03:04:05.100Z"),
            "Bash(grep x a)",
            0,
        );
        let c = s.unwrap().unwrap().came.unwrap();
        assert_eq!((c.bad, c.code, c.headed), (false, Some(1), true));
        // (a log that begins with such a line is what the command wrote)
        let log = "Exit code: 1\nthe rest of it";
        let f = file(&[
            call(
                "2026-01-02T03:04:05.100Z",
                "t1",
                "Bash",
                json!({"command": "cat a.log"}),
            ),
            came(
                "2026-01-02T03:04:06.000Z",
                "t1",
                json!(log),
                json!({"stdout": log, "stderr": "", "interrupted": false}),
            ),
        ]);
        let s = step_at(
            f.path().to_str().unwrap(),
            second("2026-01-02T03:04:05.100Z"),
            "Bash(cat a.log)",
            0,
        );
        let c = s.unwrap().unwrap().came.unwrap();
        assert_eq!((c.bad, c.code, c.headed), (false, None, false));
        // (also one that went to its second way out; and where Claude Code wrote the code above it, that is the one)
        for (text, more, want) in [
            (
                log.to_string(),
                json!({"stdout": "", "stderr": log, "interrupted": false}),
                (false, None, false),
            ),
            (
                format!("Exit code 42\n{log}"),
                json!({"stdout": log, "stderr": "", "interrupted": false}),
                (false, Some(42), true),
            ),
        ] {
            let f = file(&[
                call(
                    "2026-01-02T03:04:05.100Z",
                    "t1",
                    "Bash",
                    json!({"command": "./show"}),
                ),
                came("2026-01-02T03:04:06.000Z", "t1", json!(text), more),
            ]);
            let s = step_at(
                f.path().to_str().unwrap(),
                second("2026-01-02T03:04:05.100Z"),
                "Bash(./show)",
                0,
            );
            let c = s.unwrap().unwrap().came.unwrap();
            assert_eq!((c.bad, c.code, c.headed), want, "{text}");
        }
        let s = Step {
            name: "shell".into(),
            given: json!({}),
            came: Some(Came {
                text: String::new(),
                bad: true,
                code: Some(1),
                headed: true,
                more: Value::Null,
            }),
        };
        assert_eq!(
            (&s.shown()["code"], &s.shown()["headed"]),
            (&json!(1), &json!(true))
        );
    }

    /// (a tool's answer that is JSON with a field `output` is that tool's own: what else it says is not left out)
    #[test]
    fn only_a_command_s_answer_is_taken_out_of_its_json() {
        let report =
            r#"{"status":"failed","output":"Starting build","error":"Compilation failed"}"#;
        let c = of_codex("get_build", "{}", &[], json!(report));
        assert_eq!((c.text.as_str(), c.code), (report, None));
        // (also where it says a code beside: more than a command's answer stands in it, or in what it says about it)
        for report in [
            r#"{"status":"failed","output":"Starting build","metadata":{"exit_code":0},"error":"No artifact"}"#,
            r#"{"output":"Starting build","metadata":{"exit_code":0,"status":"failed","reason":"No artifact"}}"#,
        ] {
            let c = of_codex("get_build", "{}", &[], json!(report));
            assert_eq!((c.text.as_str(), c.code), (report, None));
        }
        let ran = r#"{"output":"no","metadata":{"exit_code":3,"duration_seconds":0.2}}"#;
        let c = of_codex("shell", "{}", &[], json!(ran));
        assert_eq!((c.text.as_str(), c.code), ("no", Some(3)));
    }

    /// (two calls at once: what is done while both are at work is nobody's, what is done while one is, is that one's)
    #[test]
    fn what_was_done_for_one_of_two_calls_at_once_is_not_told_of_the_other() {
        let ts = "2026-01-02T03:04:05.100Z";
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let ran = |id: &str, cmd: &str| json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "CommandExecution", "id": id, "command": [cmd], "exit_code": 0}}});
        let begin = |id: &str, name: &str| {
            item(json!({"type": "custom_tool_call", "name": name, "input": id, "call_id": id}))
        };
        let end = |id: &str| {
            item(json!({"type": "custom_tool_call_output", "call_id": id, "output": "x"}))
        };
        let mcp = json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "McpToolCall", "id": "call_c", "tool": "find"}}});
        let f = file(&[
            begin("call_0", "exec"),
            json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "task_started"}}),
            begin("call_a", "exec"),
            begin("call_b", "exec"),
            ran("exec-1", "pwd"),
            end("call_b"),
            ran("exec-2", "ls"),
            end("call_a"),
            begin("call_c", "find"),
            begin("call_d", "exec"),
            mcp.clone(),
            end("call_d"),
            end("call_c"),
        ]);
        let of = |id: &str, name: &str| {
            let s = step_at(
                f.path().to_str().unwrap(),
                second(ts),
                &format!("{name}({id})"),
                0,
            );
            s.unwrap().unwrap().came.unwrap().more
        };
        assert_eq!(
            of("call_a", "exec"),
            json!({"items": [ran("exec-2", "ls")["payload"]["item"]]})
        );
        assert_eq!(of("call_b", "exec"), Value::Null);
        // (one that bears the call's own mark is that call's whatever else ran, and no other's)
        assert_eq!(
            of("call_c", "find"),
            json!({"items": [mcp["payload"]["item"]]})
        );
        assert_eq!(of("call_d", "exec"), Value::Null);
    }

    /// (a turn begins where Codex notes it, and not where a tool says these words)
    #[test]
    fn a_turn_does_not_begin_in_what_a_tool_says() {
        let ts = "2026-01-02T03:04:05.100Z";
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let begin = |id: &str| {
            item(json!({"type": "custom_tool_call", "name": "exec", "input": id, "call_id": id}))
        };
        let end = |id: &str, out: &str| {
            item(json!({"type": "custom_tool_call_output", "call_id": id, "output": out}))
        };
        let ran = |cmd: &str| json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "CommandExecution", "id": cmd, "command": [cmd], "exit_code": 0}}});
        for said in ["task_started", r#"{"type":"task_started"}"#, "started"] {
            let f = file(&[
                begin("call_a"),
                begin("call_b"),
                end("call_b", said),
                begin("call_c"),
                ran("make slow"),
                end("call_c", "x"),
                end("call_a", "x"),
            ]);
            let s = step_at(f.path().to_str().unwrap(), second(ts), "exec(call_c)", 0);
            assert_eq!(
                s.unwrap().unwrap().came.unwrap().more,
                Value::Null,
                "{said}"
            );
        }
    }

    /// (as far back as is said, and no byte further: where that is not far enough, nothing is known)
    #[test]
    fn it_is_not_looked_back_further_than_is_said() {
        let item = |p: Value| json!({"type": "response_item", "payload": p});
        let mut lines = vec![item(
            json!({"type": "custom_tool_call", "name": "exec", "input": "x", "call_id": "call_a"}),
        )];
        lines.extend(
            (0..12).map(|_| item(json!({"type": "message", "content": "x".repeat(1 << 20)}))),
        );
        let f = file(&lines);
        let (mut f, to) = (
            File::open(f.path()).unwrap(),
            f.as_file().metadata().unwrap().len(),
        );
        for most in [1 << 19, (3 << 20) + 5, 9 << 20] {
            READ.with(|n| n.set(0));
            assert_eq!(at_work(&mut f, to, most).unwrap(), None);
            assert_eq!(READ.with(Cell::get), most);
        }
        let open = at_work(&mut f, to, BACK).unwrap();
        assert_eq!(open, Some(["call_a".to_string()].into()));
    }

    /// (one that has been at work for long, with much said since it began: pictures make lines of megabytes)
    #[test]
    fn a_call_still_at_work_is_known_however_far_back_it_began() {
        let ts = "2026-01-02T03:04:05.100Z";
        let item = |p: Value| json!({"timestamp": ts, "type": "response_item", "payload": p});
        let ran = |id: &str, cmd: &str| json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "CommandExecution", "id": id, "command": [cmd], "exit_code": 0}}});
        let begin = |id: &str| {
            item(json!({"type": "custom_tool_call", "name": "exec", "input": id, "call_id": id}))
        };
        let end = |id: &str| {
            item(json!({"type": "custom_tool_call_output", "call_id": id, "output": "x"}))
        };
        let picture = |n: usize| {
            item(
                json!({"type": "message", "role": "user", "content": [{"type": "input_image", "image_url": "A".repeat(n)}]}),
            )
        };
        let started =
            || json!({"timestamp": ts, "type": "event_msg", "payload": {"type": "task_started"}});
        for (n, times) in [(1100 << 10, 1), (3 << 20, 4), (700, 9000)] {
            for old in [true, false] {
                let mut lines = vec![begin("call_x"), started()];
                if old {
                    lines.push(begin("call_a"));
                }
                lines.extend([begin("call_c"), end("call_c")]);
                lines.extend((0..times).map(|_| picture(n)));
                lines.push(begin("call_b"));
                if old {
                    lines.extend([ran("exec-1", "make slow"), end("call_a")]);
                }
                lines.extend([ran("exec-2", "pwd"), end("call_b")]);
                let f = file(&lines);
                let s = step_at(f.path().to_str().unwrap(), second(ts), "exec(call_b)", 0);
                let did = s.unwrap().unwrap().came.unwrap().more;
                let want = json!({"items": [ran("exec-2", "pwd")["payload"]["item"]]});
                assert_eq!(did, want, "{n} {times} {old}");
            }
        }
    }

    /// (an old step of a long conversation: not every one that is opened goes through the whole file)
    #[test]
    fn an_old_step_is_found_without_going_through_the_file() {
        let old = "2026-01-02T03:04:05.100Z";
        let pad = |i: usize| json!({"type": "user", "message": {"role": "user", "content": "x".repeat(1 << 20)}, "timestamp": format!("2026-01-0{}T03:04:05.000Z", 3 + i / 16)});
        let mut lines = vec![
            call(old, "t1", "Read", json!({"file_path": "/w/a"})),
            came(old, "t1", json!("words"), Value::Null),
        ];
        lines.extend((0..96).map(pad));
        let f = file(&lines);
        let path = f.path().to_str().unwrap();
        READ.with(|n| n.set(0));
        let s = step_at(path, second(old), "Read(/w/a)", 0)
            .unwrap()
            .unwrap();
        assert_eq!(s.came.unwrap().text, "words");
        let read = READ.with(Cell::get) >> 20;
        assert!(read < 40, "{read} MiB of 96");
        // (its lines stand out of their order, as after two files were made one: found all the same)
        lines.rotate_left(2);
        let f = file(&lines);
        let s = step_at(f.path().to_str().unwrap(), second(old), "Read(/w/a)", 0);
        assert_eq!(s.unwrap().unwrap().came.unwrap().text, "words");
    }

    /// (the marks lie across the blocks a file is read in, and a line is longer than a block)
    #[test]
    fn a_step_far_back_in_a_large_file_is_found_wherever_the_blocks_end() {
        let ts = "2026-01-02T03:04:05.100Z";
        let pad = |n: usize| json!({"type": "user", "message": {"role": "user", "content": "x".repeat(n)}, "timestamp": "2026-01-02T03:04:09.000Z"});
        for shift in [0, 40, 77, 100, 127, 200] {
            let f = file(&[
                pad(100),
                call(ts, "t1", "Read", json!({"file_path": "/w/a"})),
                pad(BLOCK as usize * 2),
                came(
                    "2026-01-02T03:04:08.000Z",
                    "t1",
                    json!("words"),
                    Value::Null,
                ),
                pad(BLOCK as usize - 400 + shift),
            ]);
            let s = step_at(f.path().to_str().unwrap(), second(ts), "Read(/w/a)", 0)
                .unwrap()
                .unwrap();
            assert_eq!(s.came.unwrap().text, "words", "{shift}");
        }
    }

    #[test]
    fn what_is_long_is_cut_and_said_so() {
        let v = json!({"a": "éééé", "source": {"data": "x".repeat(2000)}, "l": [1, "bcd"]});
        let (t, cut) = trimmed(&v, 5, &mut 1000);
        assert_eq!(
            (t, cut),
            (json!({"a": "éé", "source": {}, "l": [1, "bcd"]}), true)
        );
        assert!(!trimmed(&v, 50, &mut 1000).1);
        assert!(holds(&v, "bc") && !holds(&v, "cb"));
    }
}
