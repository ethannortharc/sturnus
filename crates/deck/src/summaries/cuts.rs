//! Conversations cut at the person's words, each file read on from where it was last read (one can be 100 MB).
//! (`sturnus`: `talk_of` 2477, `cut_into` 2509, `class Cuts` 2523.)

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

use serde_json::{Value, json};
use sturnus_base::{py, py_slice};
use sturnus_transcripts::{cursor_message, cursor_messages, stamp, text_of};

use crate::api::Obj;

/// A piece of a conversation: when it began, the person's words in it (what they sent while the agent worked too),
/// and the agent's last words in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub at: Option<i64>,
    pub ask: Vec<String>,
    pub reply: String,
}

impl Seg {
    /// As the Python has it: `{at, ask, reply}`.
    pub fn to_value(&self) -> Value {
        json!({"at": self.at, "ask": self.ask, "reply": self.reply})
    }
}

/// Who said a line: the person ('user', or 'mid' for what they sent while the agent worked), the agent
/// ('assistant'), or another role a file names (kept as it is: it only ever ends a piece).
pub type Who = String;

fn get<'a>(d: &'a Obj, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&py::NULL)
}

/// One line of a conversation file as (who, text, at): the person's words ('user', or 'mid' for what they sent while
/// the agent worked) or the agent's ('assistant'); None for tools, their results and the harness.
pub fn talk_of(d: &Obj) -> Option<(Who, String, Option<i64>)> {
    let at = stamp(get(d, "timestamp"));
    let typ = get(d, "type");
    if typ == "attachment" {
        // (Claude Code: words the person sent mid-turn)
        let a = get(d, "attachment");
        let prompt = py::get(a, "prompt");
        return match prompt.as_str() {
            Some(p) if py::get(a, "type") == "queued_command" && !py::strip(p).is_empty() => {
                Some(("mid".into(), py::strip(p).to_string(), at))
            }
            _ => None,
        };
    }
    let (who, t): (Who, String) =
        if matches!(typ.as_str(), Some("user" | "assistant")) && get(d, "message").is_object() {
            // (Claude Code)
            if py::truthy(get(d, "isMeta")) || py::truthy(get(d, "isCompactSummary")) {
                return None;
            }
            let m = get(d, "message");
            let c = py::get(m, "content");
            let results = c.as_array().is_some_and(|c| {
                c.iter()
                    .any(|x| x.is_object() && py::get(x, "type") == "tool_result")
            });
            if py::get(m, "role") == "user" && results {
                return None;
            }
            (role(py::get(m, "role")), text_of(c).0)
        } else if typ == "response_item" && get(d, "payload").is_object() {
            // (Codex)
            let q = get(d, "payload");
            if py::get(q, "type") != "message"
                || !matches!(py::get(q, "role").as_str(), Some("user" | "assistant"))
            {
                return None;
            }
            (role(py::get(q, "role")), text_of(py::get(q, "content")).0)
        } else if matches!(get(d, "role").as_str(), Some("user" | "assistant")) {
            // (Cursor)
            let d = cursor_message(d);
            (role(get(&d, "role")), text_of(get(&d, "content")).0)
        } else {
            return None;
        };
    let t = py::strip(&t).to_string();
    let harness = [
        "<",
        "# AGENTS.md",
        "[Request interrupted",
        "This session is being continued",
    ];
    if t.is_empty() || (who == "user" && harness.iter().any(|h| t.starts_with(h))) {
        return None;
    }
    Some((who, t, at))
}

/// A role as text: what is no text is no one's (it ends a piece as the agent's words do).
fn role(v: &Value) -> Who {
    v.as_str()
        .map_or_else(|| format!("\u{0}{}", py::py_repr(v)), String::from)
}

/// Add a line to a conversation cut at the person's words: each piece {at, ask: [their words], reply: the agent's
/// last words in it}. Words sent mid-turn stay with the turn they came into.
pub fn cut_into(segs: &mut Vec<Seg>, item: (Who, String, Option<i64>)) {
    let (who, t, at) = item;
    if who == "user" || who == "mid" {
        let take = segs
            .last()
            .is_some_and(|last| (who == "mid" || last.reply.is_empty()) && last.ask.len() < 8);
        if take {
            if let Some(last) = segs.last_mut() {
                last.ask.push(py_slice(&t, 0, 600).to_string());
            }
        } else {
            segs.push(Seg {
                at,
                ask: vec![py_slice(&t, 0, 600).to_string()],
                reply: String::new(),
            });
        }
    } else if let Some(last) = segs.last_mut() {
        last.reply = py_slice(&t, 0, 2400).to_string();
    }
}

/// How far a file was read, the line still being written, and the pieces so far.
#[derive(Default)]
struct Seen {
    off: u64,
    rest: Vec<u8>,
    segs: Vec<Seg>,
}

/// Conversations cut at the person's words, each file read on from where it was last read (one can be 100 MB).
#[derive(Default)]
pub struct Cuts {
    /// path -> {off, rest, segs}
    seen: HashMap<String, Seen>,
}

impl Cuts {
    pub fn new() -> Cuts {
        Cuts::default()
    }

    /// The pieces of a conversation file. Err: the file could not be opened (the Python's `open` raises; only its
    /// size is asked with a `try`).
    pub fn of(&mut self, path: &str) -> std::io::Result<Vec<Seg>> {
        if path.ends_with("/store.db") {
            // (a Cursor chat store: small, read whole)
            let mut segs = Vec::new();
            for d in cursor_messages(path) {
                if let Some(x) = talk_of(&d) {
                    cut_into(&mut segs, x);
                }
            }
            return Ok(segs);
        }
        let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else {
            return Ok(Vec::new());
        };
        let fresh = self.seen.get(path).is_none_or(|st| size < st.off);
        if fresh {
            self.seen.insert(path.to_string(), Seen::default());
        }
        let st = self.seen.get_mut(path).expect("just put there");
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(st.off))?;
        let mut data = vec![0u8; 8 << 20];
        loop {
            let n = read_full(&mut f, &mut data)?;
            if n == 0 {
                break;
            }
            st.off += n as u64;
            let mut all = std::mem::take(&mut st.rest);
            all.extend_from_slice(&data[..n]);
            let mut lines: Vec<&[u8]> = all.split(|b| *b == b'\n').collect();
            // (a line still being written)
            let rest = lines.pop().unwrap_or_default().to_vec();
            for line in lines {
                let has = |w: &[u8]| line.windows(w.len()).any(|x| x == w);
                if !has(b"\"text\"") && !has(b"queued_command") && !has(b"\"content\"") {
                    continue; // (no words in it: progress, metadata)
                }
                let Ok(Value::Object(d)) = py::loads_bytes(line) else {
                    continue;
                };
                if let Some(x) = talk_of(&d) {
                    cut_into(&mut st.segs, x);
                }
            }
            st.rest = rest;
        }
        Ok(st.segs.clone())
    }
}

/// `f.read(n)`: as much as there is, up to the buffer's length (a plain file gives it all at once; a read cut short
/// by a signal is read on).
fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}
