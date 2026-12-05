//! The model a session runs on, as its own conversation file says.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};

use serde_json::Value;

use crate::codex::codex_meta;
use crate::py::{NULL, Obj, at, loads_bytes};

/// The model a conversation was last run on, and how: {model, effort, speed} from the end of its file (Claude Code
/// writes them on every answer; Codex in each turn's context and whenever a thread's settings are applied), and the
/// version of the agent that ran it ('ver': each answer of Claude Code's says it; a Codex thread's first line does).
/// {} when the file does not say.
pub fn conv_meta(path: &str, kind: &str) -> Obj {
    let mut out = conv_model(path, kind);
    if !out.is_empty() && kind == "codex" {
        let m = codex_meta(path);
        if let Some(v) = at(&m, "cli_version").as_str().filter(|v| !v.is_empty()) {
            out.insert("ver".into(), v.into());
        }
    }
    out
}

fn has(l: &[u8], w: &[u8]) -> bool {
    l.windows(w.len()).any(|x| x == w)
}

fn word<'a>(o: &'a Obj, k: &str) -> Option<&'a str> {
    at(o, k).as_str().filter(|v| !v.is_empty())
}

/// What `conv_meta` reads from the end of the file.
pub fn conv_model(path: &str, kind: &str) -> Obj {
    let Ok(size) = fs::metadata(path).map(|m| m.len() as usize) else {
        return Obj::new();
    };
    // (the end of the file; further back when that is one long line or says nothing)
    for back in [300_000usize, 6_000_000] {
        let mut data = vec![];
        let read = File::open(path).and_then(|mut f| {
            f.seek(SeekFrom::Start(size.saturating_sub(back) as u64))?;
            f.read_to_end(&mut data)
        });
        if read.is_err() {
            return Obj::new();
        }
        let lines: Vec<&[u8]> = data.split(|b| *b == b'\n').collect();
        let lines = if size > back { &lines[1..] } else { &lines[..] };
        let mut out = Obj::new();
        for l in lines.iter().rev() {
            if kind == "claude" {
                if !has(&l[..l.len().min(4000)], b"\"assistant\"")
                    && !has(l, b"\"type\":\"assistant\"")
                {
                    continue;
                }
                // (a line that is no object: the Python raises there; here it says nothing)
                let Some(Value::Object(d)) = loads_bytes(l) else {
                    continue;
                };
                let m = at(&d, "message").as_object();
                let model = m.map_or(&NULL, |m| at(m, "model"));
                if at(&d, "type").as_str() != Some("assistant")
                    || crate::py::truthy(at(&d, "isSidechain"))
                {
                    continue;
                }
                let Some(model) = model.as_str().filter(|m| !m.starts_with('<')) else {
                    continue;
                };
                let usage = m.and_then(|m| at(m, "usage").as_object());
                let mut o = Obj::new();
                let speed = usage.and_then(|u| word(u, "speed"));
                for (k, v) in [
                    ("model", Some(model)),
                    ("effort", word(&d, "effort")),
                    ("speed", speed),
                    ("ver", word(&d, "version")),
                ] {
                    if let Some(v) = v.filter(|v| !v.is_empty()) {
                        o.insert(k.into(), v.into());
                    }
                }
                return o;
            }
            if kind == "codex" {
                let start = &l[..l.len().min(300)];
                if !has(start, b"turn_context") && !has(start, b"thread_settings_applied") {
                    continue;
                }
                let Some(Value::Object(d)) = loads_bytes(l) else {
                    continue;
                };
                let p = at(&d, "payload").as_object().cloned().unwrap_or_default();
                let st = match at(&p, "thread_settings").as_object() {
                    Some(st) => st.clone(),
                    None if at(&d, "type").as_str() == Some("turn_context") => p.clone(),
                    None => Obj::new(),
                };
                for (k, names) in [
                    ("model", &["model"][..]),
                    ("effort", &["reasoning_effort", "effort"]),
                    ("speed", &["service_tier"]),
                ] {
                    if let Some(v) = names.iter().find_map(|n| word(&st, n))
                        && !out.contains_key(k)
                    {
                        out.insert(k.into(), v.into());
                    }
                }
                if out.contains_key("model") && out.contains_key("effort") {
                    return out;
                }
            }
        }
        if !out.is_empty() || size <= back {
            return out;
        }
    }
    Obj::new()
}
