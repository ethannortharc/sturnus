//! Where a session's conversation is, when and where it began, and a Claude Code session's own sub-agents.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;

use crate::py::{
    Obj, S, at, exists, get, getmtime, glob, head, loads_bytes, lock, num0, or_ref, pjoin, py_str,
    readline, strip, strptime, timegm, truthy, under_home,
};
use crate::read::tail_lines;

static TRANSCRIPTS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
static AGENT_MODELS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
static BEGAN: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);
type SubHit = ((f64, f64), Obj);
static SUBS: LazyLock<Mutex<HashMap<String, SubHit>>> = LazyLock::new(Default::default);
// ((session, file) -> whether that file is another thread's than the session's own)
static OTHERS: LazyLock<Mutex<HashMap<(String, String), bool>>> = LazyLock::new(Default::default);
// (where a conversation was looked for and not found -> when that was)
static MISSED: LazyLock<Mutex<HashMap<String, f64>>> = LazyLock::new(Default::default);

pub(crate) fn forget() {
    lock(&TRANSCRIPTS).clear();
    lock(&AGENT_MODELS).clear();
    lock(&BEGAN).clear();
    lock(&SUBS).clear();
    lock(&OTHERS).clear();
    lock(&MISSED).clear();
}

static MODEL_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?m)^model:[{S}]*([^\n]+)$")).unwrap());

/// The model a custom agent type runs on, from its definition's front matter (e.g. sonnet), or ''.
pub fn agent_model(kind: &str) -> String {
    if let Some(m) = lock(&AGENT_MODELS).get(kind) {
        return m.clone();
    }
    let file = pjoin(
        &under_home(".claude/agents"),
        &format!("{}.md", crate::py::basename(kind)),
    );
    // (read as text, as the Python does: its lines' ends made '\n', its first 3000 characters. Where the Python's
    // reading raises on what is no UTF-8 — it would not carry on from that — it is no one's model here)
    let m = crate::py::TextFile::open(&file)
        .and_then(|mut f| f.read(3000))
        .ok()
        .and_then(|t| {
            MODEL_LINE
                .captures(&t)
                .map(|x| strip(&x[1]).trim_matches(['"', '\'']).to_owned())
        })
        .unwrap_or_default();
    lock(&AGENT_MODELS).insert(kind.into(), m.clone());
    m
}

/// When a conversation file begins: the first timestamp in its first lines, or None. (Claude Code may open one with
/// lines that carry none.)
pub fn first_time(path: &str) -> Option<f64> {
    let mut f = BufReader::new(File::open(path).ok()?);
    for _ in 0..20 {
        let line = readline(&mut f, 400_000).ok()?;
        if line.is_empty() {
            return None;
        }
        let Some(ts) =
            loads_bytes(&line).and_then(|d| d.as_object().map(|d| at(d, "timestamp").clone()))
        else {
            continue;
        };
        if !truthy(&ts) {
            continue;
        }
        // (ts[:19]: a string's first 19 characters; anything else raises and is passed over)
        let Some(ts) = ts.as_str() else {
            continue;
        };
        // (the time is UTC, read as `stamp` reads it. Fixed in 0.45.1: the Python read it as local time and took off
        // `time.timezone`, an hour early while summer time was in force)
        if let Some(t) = strptime(head(ts, 19), ':') {
            return Some(timegm(t) as f64);
        }
    }
    None
}

/// The folder a conversation began in: the first one its first lines note (Claude Code notes one on each line,
/// Codex one in its first), or None.
pub fn began_in(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    if let Some(at) = lock(&BEGAN).get(path) {
        return at.clone();
    }
    let mut f = BufReader::new(File::open(path).ok()?);
    for _ in 0..20 {
        let line = readline(&mut f, 400_000).ok()?;
        if line.is_empty() {
            return None; // (not there yet: looked at again later)
        }
        let Some(d) = loads_bytes(&line) else {
            continue;
        };
        let Some(d) = d.as_object() else {
            continue;
        };
        let cwd = at(d, "cwd");
        let at = if truthy(cwd) {
            cwd
        } else {
            get(at(d, "payload"), "cwd")
        };
        if let Some(at) = at.as_str().filter(|a| !a.is_empty()) {
            lock(&BEGAN).insert(path.into(), Some(at.into()));
            return Some(at.into());
        }
    }
    lock(&BEGAN).insert(path.into(), None);
    None
}

static SUB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{6,40}$").unwrap());

/// How a sub-agent's conversation ends: 'said' on its last answer (the assistant's, with no tool call pending),
/// 'maybe' on assistant words that may go on, '' on anything else. (Claude Code seldom marks one finished.)
pub fn sub_end(path: &str) -> &'static str {
    for line in tail_lines(path, 60_000, crate::read::FURTHEST, crate::read::LONGEST)
        .iter()
        .rev()
    {
        let Some(d) = crate::py::loads(line) else {
            continue;
        };
        let Some(d) = d.as_object() else {
            continue;
        };
        let typ = at(d, "type").as_str();
        if !matches!(typ, Some("user" | "assistant")) {
            continue;
        }
        let m = at(d, "message").as_object();
        let c = m.map_or(&crate::py::NULL, |m| at(m, "content"));
        let tool = c.as_array().is_some_and(|c| {
            c.iter()
                .any(|x| get(x, "type").as_str() == Some("tool_use"))
        });
        if typ != Some("assistant") || tool {
            return "";
        }
        let stop = m
            .map_or(&crate::py::NULL, |m| at(m, "stop_reason"))
            .as_str();
        return if matches!(stop, Some("end_turn" | "stop_sequence" | "max_tokens")) {
            "said"
        } else {
            "maybe"
        };
    }
    ""
}

/// A Claude Code session's own sub-agents (its Agent tool: they have no process or hooks of their own), from the
/// files Claude Code keeps beside its conversation: <session>/subagents/agent-<id>.meta.json (type, task, finished)
/// and agent-<id>.jsonl (the sub-agent's conversation). Running ones first, then the last finished; at most 20.
/// (`subagents_all`: all of them, for one who knows more of them than their files say; then `subs_shown`.)
/// SUB_THREAD is amail's `codex_sub_thread` (for `transcript_of`).
pub fn subagents_of(s: &Obj, sub_thread: &dyn Fn(&str, &str) -> bool) -> Vec<Obj> {
    let mut out = subagents_all(s, sub_thread);
    subs_shown(&mut out);
    out
}

pub fn subagents_all(s: &Obj, sub_thread: &dyn Fn(&str, &str) -> bool) -> Vec<Obj> {
    let path = if at(s, "kind").as_str() == Some("claude") {
        transcript_of(s, sub_thread)
    } else {
        None
    };
    let Some(path) = path.filter(|p| p.ends_with(".jsonl")) else {
        return vec![];
    };
    let d = pjoin(&path[..path.len() - 6], "subagents");
    let Ok(rd) = fs::read_dir(&d) else {
        return vec![];
    };
    let names: Vec<String> = rd
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("agent-") && n.ends_with(".meta.json"))
        .collect();
    let (now, mut out) = (sturnus_base::now(), vec![]);
    for n in names {
        let aid = &n[6..n.len() - 10];
        if !SUB.is_match(aid) {
            continue;
        }
        let (mf, jf) = (pjoin(&d, &n), pjoin(&d, &format!("agent-{aid}.jsonl")));
        let Ok(mt) = getmtime(&mf) else {
            continue;
        };
        let jt = if exists(&jf) {
            match getmtime(&jf) {
                Ok(t) => t,
                Err(_) => continue,
            }
        } else {
            mt
        };
        let was = lock(&SUBS).get(&mf).cloned();
        let hit = match was {
            Some(ref h) if h.0 == (mt, jt) => h.1.clone(),
            _ => {
                // (amail's get: a file that is no JSON object is read as {})
                let m = sturnus_base::get(&mf)
                    .and_then(|v| v.as_object().cloned())
                    .unwrap_or_default();
                let before = was
                    .as_ref()
                    .map_or(&crate::py::NULL, |h| at(&h.1, "start"))
                    .clone();
                let start = if truthy(&before) {
                    before
                } else {
                    match first_time(&jf) {
                        Some(t) if t != 0.0 => Value::from(t),
                        _ => Value::from(mt),
                    }
                };
                let mut a = Obj::new();
                a.insert("id".into(), aid.into());
                a.insert(
                    "type".into(),
                    str_of(or_ref(at(&m, "agentType"), &Value::from(""))).into(),
                );
                a.insert(
                    "task".into(),
                    head(
                        &str_of(or_ref(at(&m, "description"), &Value::from(""))),
                        200,
                    )
                    .into(),
                );
                a.insert("finished".into(), truthy(at(&m, "finished")).into());
                a.insert("start".into(), start);
                a.insert("at".into(), Value::from(mt.max(jt)));
                a.insert("end".into(), sub_end(&jf).into());
                lock(&SUBS).insert(mf.clone(), ((mt, jt), a.clone()));
                a
            }
        };
        let mut a = hit;
        let end = at(&a, "end").as_str().unwrap_or("").to_owned();
        let finished = truthy(at(&a, "finished"));
        let quiet = now - crate::py::num0(at(&a, "at"));
        if finished || end == "said" || (end == "maybe" && quiet > 120.0) || quiet > 1800.0 {
            a.insert("state".into(), "done".into());
            // (stopped: half an hour quiet with no last word: cut off)
            a.insert("stopped".into(), (!finished && end.is_empty()).into());
        } else {
            // (quiet: no word for two minutes)
            a.insert(
                "state".into(),
                if quiet < 120.0 { "working" } else { "quiet" }.into(),
            );
        }
        a.shift_remove("end");
        let model = agent_model(at(&a, "type").as_str().unwrap_or(""));
        a.insert("model".into(), model.into());
        out.push(a);
    }
    out
}

/// OUT in the order they are shown in, and no more of them than are.
pub fn subs_shown(out: &mut Vec<Obj>) {
    let key = |a: &Obj| {
        (
            at(a, "state").as_str() == Some("done"),
            -crate::py::num0(at(a, "at")),
        )
    };
    out.sort_by(|x, y| {
        key(x)
            .partial_cmp(&key(y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(20);
}

fn str_of(v: &Value) -> String {
    py_str(v)
}

/// Whether the file a Codex session's hooks named last is not its own but a sub-agent thread's. Codex's threads that
/// work together are one session, and a sub-agent's hooks name that session with the sub-agent's file: an amail from
/// before it told the two apart wrote that file into the session's entry, and one may stand there still. Taken as it
/// is, the session would be read as a sub-agent's thread (its file's first line says so) and be no session at all.
/// SUB_THREAD is amail's `codex_sub_thread(session, transcript)`.
pub fn codex_others_file(s: &Obj, sub_thread: &dyn Fn(&str, &str) -> bool) -> bool {
    if at(s, "kind").as_str() != Some("codex")
        || !truthy(at(s, "transcript"))
        || !truthy(at(s, "session"))
    {
        return false;
    }
    // (a transcript that is no text names no sub-agent's file)
    let Some(transcript) = at(s, "transcript").as_str() else {
        return false;
    };
    let session = py_str(at(s, "session"));
    let key = (session.clone(), transcript.to_owned());
    if let Some(v) = lock(&OTHERS).get(&key) {
        return *v;
    }
    {
        let mut o = lock(&OTHERS);
        if o.len() > 2000 {
            o.clear();
        }
    }
    let other = sub_thread(&session, transcript);
    if !exists(transcript) {
        return other; // (not there yet: asked again when it is)
    }
    lock(&OTHERS).insert(key, other);
    other
}

/// The conversation file of a session: the one its hooks named (unless that is a sub-agent thread's), else the one
/// found on disk by its id. SUB_THREAD is amail's `codex_sub_thread`.
///
/// One that is not found is not looked for at every ask. Codex keeps a folder for each day, to go through them all
/// takes milliseconds, and the short runs of its app, which keep no conversation, stand on the board for three days,
/// where they are asked for at every pass: two thirds of what the service cost at rest was this. So it is taken for
/// not there for a tenth of the time nothing was heard of the session (`at`), a minute at most: one that has just
/// stirred, and one of which that time is not known, is looked for each time.
pub fn transcript_of(s: &Obj, sub_thread: &dyn Fn(&str, &str) -> bool) -> Option<String> {
    let (kind, session) = (at(s, "kind"), at(s, "session"));
    let id = py_str(session);
    let places = match kind.as_str() {
        _ if !truthy(session) => None,
        Some("claude") => Some(format!(".claude/projects/*/{id}.jsonl")),
        Some("codex") => Some(format!(".codex/sessions/*/*/*/rollout-*-{id}.jsonl")),
        _ => None,
    }
    .map(|p| under_home(&p));
    if let Some(t) = at(s, "transcript").as_str()
        && exists(t)
        && !codex_others_file(s, sub_thread)
    {
        // (its file is there: who asks by the id alone looks for it anew)
        if let Some(p) = &places {
            lock(&MISSED).remove(p);
        }
        return Some(t.to_owned());
    }
    let key = format!("{kind}\u{0}{session}");
    if let Some(p) = lock(&TRANSCRIPTS).get(&key)
        && exists(p)
    {
        return Some(p.clone());
    }
    let places = places?;
    let (now, heard) = (sturnus_base::now(), num0(at(s, "at")));
    let wait = if heard > 0.0 {
        ((now - heard) / 10.0).min(60.0)
    } else {
        0.0
    };
    let looked = lock(&MISSED).get(&places).copied();
    if looked.is_some_and(|t| (0.0..wait).contains(&(now - t))) {
        return None;
    }
    let mut all = glob(&places);
    if kind.as_str() == Some("codex") {
        all.sort();
    }
    let found = all.into_iter().next();
    if let Some(f) = &found {
        lock(&TRANSCRIPTS).insert(key, f.clone());
    } else {
        let mut missed = lock(&MISSED);
        if missed.len() >= 2000 {
            missed.clear();
        }
        missed.insert(places, now);
    }
    found
}

/// The folder a conversation file says it ran in. (Read as text: its first 40 lines; a line that is no JSON, or no
/// object, ends the looking.)
pub fn transcript_cwd(path: Option<&str>) -> Option<Value> {
    let mut f = crate::py::TextFile::open(path?).ok()?;
    for _ in 0..40 {
        let line = f.readline().ok()??;
        let d = crate::py::loads(&line)?;
        let d = d.as_object()?;
        let cwd = at(d, "cwd");
        let c = if truthy(cwd) {
            cwd.clone()
        } else {
            let p = at(d, "payload");
            if truthy(p) {
                p.as_object()?.get("cwd").cloned().unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        };
        if truthy(&c) {
            return Some(c);
        }
    }
    None
}
