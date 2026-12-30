//! The agents' hooks (`amail hook claude|codex`): an event on stdin, JSON or nothing on stdout. They keep each
//! session's entry on the board (state, tool, prompt, last words, pane), hand over its mail and its channels' posts,
//! and leave a line for Sturnus's add-ons. They run on every tool call of every session: nothing is done that is not
//! needed, no process is started, and whatever goes wrong, the agent is never stood in the way of.

use crate::place::{self, Place};
use crate::{Fields, Obj, board_file, get, log_error, now, obj_or_empty, path, put, py, pyjson};
use serde_json::{Value, json};
use std::path::Path;

/// Each tool's hook event → what it means here.
pub fn event_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "SessionStart" => "start",
        "UserPromptSubmit" => "prompt",
        "PreToolUse" => "pre",
        "PostToolUse" | "PostToolUseFailure" => "post",
        "PermissionRequest" | "Notification" => "ask",
        "Stop" => "stop",
        // (Claude Code's in the place of Stop, when the turn ended on an API error: `stops`)
        "StopFailure" => "failed",
        "SessionEnd" => "end",
        _ => return None,
    })
}

/// The add-ons' names for the events they may hear of.
pub fn addon_event(ev: &str) -> Option<&'static str> {
    Some(match ev {
        "start" => "session_start",
        "stop" => "turn_end",
        "end" => "session_end",
        _ => return None,
    })
}

/// `p.get(k)` as a string to work with: absent or false is "", a string itself; anything else is what the Python
/// would have stumbled on (an error).
fn text_of(p: &Obj, k: &str) -> anyhow::Result<String> {
    match p.get(k) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(v) if py::truthy(v) => {
            anyhow::bail!("{k}: a {} where text was meant", crate::type_name(v))
        }
        _ => Ok(String::new()),
    }
}

/// `a or b` of values.
fn or(a: Value, b: impl FnOnce() -> anyhow::Result<Value>) -> anyhow::Result<Value> {
    if py::truthy(&a) { Ok(a) } else { b() }
}

/// The hook: EVENT is what the agent wrote on stdin; what it is to read back is returned (a line of JSON), if anything.
pub fn hook_with(kind: &str, input: &str) -> Option<String> {
    let p = if input.is_empty() {
        Some(Value::Object(Obj::new()))
    } else {
        serde_json::from_str::<Value>(input).ok()
    };
    let p = match p {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    };
    if std::env::var("AMAIL_SKIP").is_ok_and(|v| !v.is_empty()) {
        return None; // (Sturnus's own runs of an agent: a model asked, a version read)
    }
    if kind == "claude" && p.contains_key("cursor_version") {
        return None; // (Cursor runs Claude Code's hooks too: its window is no session of Claude Code's)
    }
    let ev = p.s("hook_event_name").and_then(event_of);
    let own = match kind {
        // (a sub-agent's thread beginning, stopping or ending is not its session doing so)
        "codex" => {
            let session = or(p.get("session_id").cloned().unwrap_or(Value::Null), || {
                Ok(p.get("conversation_id").cloned().unwrap_or(Value::Null))
            })
            .map(|v| py::text_opt(Some(&v)))
            .unwrap_or_default();
            !codex_sub_thread(&session, &py::text_opt(p.get("transcript_path"))).unwrap_or(false)
        }
        _ => true,
    };
    if own {
        addons(kind, ev, &p);
    }
    let name = p
        .get("hook_event_name")
        .map(py::py_str)
        .unwrap_or_else(|| "None".into());
    let out = (|| -> anyhow::Result<Option<Value>> {
        if std::env::var("AMAIL_DEBUG").is_ok_and(|v| !v.is_empty()) {
            put(
                &path(&["debug", &format!("{kind}-{name}.json")])?,
                &Value::Object(p.clone()),
                None,
            )?;
        }
        on_event(kind, ev, &p)
    })();
    let out = match out {
        Ok(o) => o,
        Err(e) => {
            // (a hook never stands in the agent's way)
            let _ = log_error(&format!("{kind} {name}"), &e);
            None
        }
    };
    match out {
        Some(o) if py::truthy(&o) => Some(pyjson::dumps(&o, pyjson::ASCII)),
        _ => None,
    }
}

/// `amail hook KIND`: the event read from stdin, the answer printed.
pub fn hook(kind: &str) {
    use std::io::{Read, Write};
    let out = if kind == "cursor" {
        // (Cursor is no agent of Sturnus's any more. A machine that had an earlier version may still have this in
        // Cursor's hooks.json: the answer for "nothing to say", nothing read and nothing kept)
        Some("{}".to_string())
    } else {
        let mut b = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut b);
        hook_with(kind, &String::from_utf8_lossy(&b))
    };
    if let Some(out) = out {
        let _ = writeln!(std::io::stdout(), "{out}");
    }
}

fn is_addon_id(aid: &str) -> bool {
    let b = aid.as_bytes();
    (2..=31).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// `name in x`, for a list (its items), a string (a part of it) or a dict (its keys).
fn has(x: Option<&Value>, name: &str) -> bool {
    match x {
        Some(Value::Array(a)) => a.iter().any(|v| v.as_str() == Some(name)),
        Some(Value::String(s)) => s.contains(name),
        Some(Value::Object(o)) => o.contains_key(name),
        _ => false,
    }
}

/// A session started, a turn ended or a session ended: for each of Sturnus's add-ons that is switched on and wants
/// to hear of it, a line is left in the mailbox. The service hands the lines to the add-on within seconds; the hook
/// itself runs none of them (it may be where neither the network nor the home folder can be reached, and it never
/// keeps the agent waiting).
pub fn addons(kind: &str, ev: Option<&str>, p: &Obj) {
    let _ = (|| -> anyhow::Result<()> {
        let Some(name) = ev.and_then(addon_event) else {
            return Ok(());
        };
        let conf = get(&sturnus_base::paths::conf())
            .filter(py::truthy)
            .unwrap_or(json!({}));
        let conf = obj_or_empty(Some(&conf))?;
        for (aid, c) in obj_or_empty(conf.get("addons"))? {
            let Value::Object(c) = c else { continue };
            if c.t("on") && has(c.get("events"), name) && is_addon_id(&aid) {
                let session = or(p.get("session_id").cloned().unwrap_or(Value::Null), || {
                    Ok(p.get("conversation_id").cloned().unwrap_or(Value::Null))
                })?;
                let line = json!({"event": name, "agent": kind, "session": session, "cwd": p.get("cwd").cloned().unwrap_or(Value::Null),
                                  "transcript": p.get("transcript_path").cloned().unwrap_or(Value::Null), "at": now()});
                put(
                    &path(&[
                        "addons",
                        &aid,
                        &format!("{}-{}.json", crate::now_ns(), std::process::id()),
                    ])?,
                    &line,
                    None,
                )?;
            }
        }
        Ok(())
    })();
}

/// A tool's input as far as the person needs it to judge a prompt: long text cut, the whole kept small.
pub fn clip_input(v: &Value, room: usize) -> Value {
    fn cut(x: &Value, depth: usize) -> Value {
        match x {
            Value::String(s) => {
                if sturnus_base::py_len(s) <= 1500 {
                    x.clone()
                } else {
                    json!(format!("{}…", py::head(s, 1500)))
                }
            }
            _ if depth > 5 => json!("…"),
            Value::Array(a) => Value::Array(a.iter().take(20).map(|y| cut(y, depth + 1)).collect()),
            Value::Object(o) => {
                let mut out = Obj::new();
                for (k, y) in o.iter().take(30) {
                    out.insert(py::head(k, 60).to_string(), cut(y, depth + 1));
                }
                Value::Object(out)
            }
            _ => x.clone(),
        }
    }
    let out = cut(v, 0);
    let raw = pyjson::dumps(&out, pyjson::TEXT);
    if sturnus_base::py_len(&raw) <= room {
        out
    } else {
        json!({"clipped": format!("{}…", py::head(&raw, room))})
    }
}

/// Whether the prompt in ASK is over with this tool call's end (by its call, which a question's end carries with its
/// answers; or the same tool and input).
fn ask_ended(ask: &Obj, p: &Obj) -> bool {
    let by_use = ask.t("use") && py::eq_opt(p.get("tool_use_id"), ask.get("use"));
    by_use || {
        let input = clip_input(&or_obj(p.get("tool_input")), 6000);
        py::eq_opt(p.get("tool_name"), ask.get("tool"))
            && py::eq(&input, ask.get("input").unwrap_or(&Value::Null))
    }
}

/// `p.get(k) or {}`.
fn or_obj(v: Option<&Value>) -> Value {
    v.filter(|v| py::truthy(v)).cloned().unwrap_or(json!({}))
}

/// `bool(old and (old['tool'], old['input']) != (tool, input)) or bool(old and old.get('many'))`.
fn many(old: Option<&Value>, tool: &Value, input: &Value) -> anyhow::Result<bool> {
    let Some(old) = old.filter(|o| py::truthy(o)) else {
        return Ok(false);
    };
    let Some(o) = old.as_object() else {
        anyhow::bail!("'{}' object is not subscriptable", crate::type_name(old))
    };
    let (Some(ot), Some(oi)) = (o.get("tool"), o.get("input")) else {
        anyhow::bail!("KeyError: 'tool'")
    };
    Ok(!(py::eq(ot, tool) && py::eq(oi, input)) || o.t("many"))
}

fn message_or_tool(p: &Obj) -> anyhow::Result<String> {
    let v = or(p.get("message").cloned().unwrap_or(Value::Null), || {
        Ok(p.get("tool_name").cloned().unwrap_or(Value::Null))
    })?;
    match v {
        Value::String(s) => Ok(py::head(&s, 200).to_string()),
        v if py::truthy(&v) => {
            anyhow::bail!("'{}' object is not subscriptable", crate::type_name(&v))
        }
        _ => Ok(String::new()),
    }
}

/// A hook event of a sub-agent's thread, which speaks under its session's name: a sign that the session is at work,
/// and no more. Its file is not the session's, its start, stop and end are not the session's (the thread that started
/// it goes on), its last words are not the session's answer, and the session's mail is not for it: all of those stay
/// the first thread's. What it may do: stir the session, show the tool it runs, and stop at a permission prompt of
/// its own, which waits on the person as any does and is over when that call ends. Nothing is handed to it.
pub fn on_sub_event(
    f: &Path,
    mut e: Obj,
    ev: &str,
    p: &Obj,
    now: f64,
) -> anyhow::Result<Option<Value>> {
    if e.is_empty() {
        return Ok(None); // (a session not heard of yet: its own thread names it first)
    }
    e.insert("at".into(), json!(now));
    if ev == "pre" {
        e.insert(
            "tool".into(),
            or(p.get("tool_name").cloned().unwrap_or(Value::Null), || {
                Ok(json!("?"))
            })?,
        );
        e.insert("tool_at".into(), json!(now));
        e.insert(
            "tool_use".into(),
            p.get("tool_use_id").cloned().unwrap_or(Value::Null),
        );
    }
    if ev == "post" {
        e.insert("tool_end".into(), json!(now));
    }
    if ev == "ask" {
        e.insert("waiting_for".into(), json!(message_or_tool(p)?));
        if let Some(Value::Object(input)) = p.get("tool_input") {
            let old = e.get("asking").cloned();
            let tool = or(p.get("tool_name").cloned().unwrap_or(Value::Null), || {
                Ok(json!(""))
            })?;
            let input = clip_input(&Value::Object(input.clone()), 6000);
            let use_ = or(p.get("tool_use_id").cloned().unwrap_or(Value::Null), || {
                Ok(e.get("tool_use").cloned().unwrap_or(Value::Null))
            })?;
            let old_obj = obj_or_empty(old.as_ref())?;
            let was = or(old_obj.get("was").cloned().unwrap_or(Value::Null), || {
                Ok(if e.s("state") != Some("waiting") {
                    e.get("state").cloned().unwrap_or(Value::Null)
                } else {
                    json!("working")
                })
            })?;
            let mut ask = Obj::new();
            ask.insert("tool".into(), tool.clone());
            ask.insert("input".into(), input.clone());
            ask.insert("use".into(), use_);
            ask.insert("at".into(), json!(now));
            ask.insert("was".into(), was);
            ask.insert("many".into(), json!(many(old.as_ref(), &tool, &input)?));
            e.insert("asking".into(), Value::Object(ask));
        }
        if e.s("state") != Some("waiting") {
            e.insert("state".into(), json!("waiting"));
            e.insert("since".into(), json!(now));
        }
    }
    let ask = e.get("asking").cloned();
    if let Some(ask) = ask.filter(py::truthy)
        && ev == "post"
    {
        let a = obj_or_empty(Some(&ask))?;
        if ask_ended(&a, p) {
            e.shift_remove("asking");
            e.shift_remove("waiting_for");
            if e.s("state") == Some("waiting") {
                // (answered: the session stands as it stood before that prompt)
                e.insert(
                    "state".into(),
                    or(a.get("was").cloned().unwrap_or(Value::Null), || {
                        Ok(json!("working"))
                    })?,
                );
                e.insert("since".into(), json!(now));
            }
        }
    }
    put(f, &Value::Object(e), None)?;
    Ok(None)
}

/// A file of a Codex thread: `…-<the thread's id>.jsonl`.
fn thread_of_file(name: &str) -> Option<&str> {
    let stem = name
        .strip_suffix(".jsonl\n")
        .or_else(|| name.strip_suffix(".jsonl"))?;
    if stem.len() < 37 {
        return None;
    }
    let (dash, id) = stem.split_at(stem.len() - 36);
    let b = id.as_bytes();
    let hex = |r: std::ops::Range<usize>| {
        b[r].iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
    };
    (dash.ends_with('-')
        && hex(0..8)
        && b[8] == b'-'
        && hex(9..13)
        && b[13] == b'-'
        && hex(14..18)
        && b[18] == b'-'
        && hex(19..23)
        && b[23] == b'-'
        && hex(24..36))
    .then_some(id)
}

/// Whether a Codex hook event is a sub-agent thread's, said under the session of the thread that started it.
/// Codex's threads that work together are one session (its id is the first thread's): a sub-agent's hooks name that
/// session, and the sub-agent's own file. So it is told by the file: its name ends in another id than the session's,
/// and its first line says a sub-agent's thread (one whose first line cannot be read yet, a thread just begun, is
/// taken for one too: the session's own file is named after the session). A person's own thread, whatever its file
/// is called, is not one.
pub fn codex_sub_thread(session: &str, transcript: &str) -> anyhow::Result<bool> {
    let name = py::basename(transcript);
    let Some(id) = thread_of_file(&name) else {
        return Ok(false);
    };
    if session.is_empty() || id == session {
        return Ok(false);
    }
    let line = (|| -> Option<Value> {
        use std::io::BufRead;
        let mut r = std::io::BufReader::new(std::fs::File::open(transcript).ok()?);
        let mut b = Vec::new();
        r.read_until(b'\n', &mut b).ok()?;
        let s = String::from_utf8(b).ok()?;
        serde_json::from_str(&s).ok()
    })();
    let Some(Value::Object(first)) = line else {
        return Ok(true);
    };
    let meta = obj_or_empty(first.get("payload"))?;
    let src = meta.get("source");
    Ok(meta.t("parent_thread_id")
        || matches!(
            meta.s("thread_source"),
            Some("subagent") | Some("guardian_review")
        )
        || src
            .and_then(Value::as_object)
            .is_some_and(|s| s.contains_key("subagent")))
}

/// What the agent said last: from the event, else the transcript's last assistant text (Claude Code / Codex jsonl),
/// from its tail.
pub fn last_said(p: &Obj) -> anyhow::Result<Option<Value>> {
    let t = or(
        p.get("last_assistant_message")
            .cloned()
            .unwrap_or(Value::Null),
        || Ok(p.get("text").cloned().unwrap_or(Value::Null)),
    )?;
    if py::truthy(&t) {
        return Ok(Some(t));
    }
    let tp = py::text_opt(p.get("transcript_path"));
    if tp.is_empty() {
        return Ok(None);
    }
    let raw = (|| -> std::io::Result<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(&tp)?;
        let size = f.metadata()?.len();
        f.seek(SeekFrom::Start(size.saturating_sub(200_000)))?;
        let mut b = Vec::new();
        f.read_to_end(&mut b)?;
        Ok(b)
    })();
    let Ok(raw) = raw else { return Ok(None) };
    let text = String::from_utf8_lossy(&raw);
    for line in py::splitlines(&text).into_iter().rev() {
        let Ok(d) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Value::Object(d) = d else {
            anyhow::bail!("'{}' object has no attribute 'get'", crate::type_name(&d))
        };
        let m = match (d.get("message"), d.get("payload")) {
            (Some(Value::Object(m)), _) => m.clone(),
            (_, Some(Value::Object(m))) => m.clone(),
            _ => d.clone(),
        };
        if m.s("role") != Some("assistant") {
            continue;
        }
        let texts: Vec<Value> = match m.get("content") {
            Some(Value::String(s)) => vec![json!(s)],
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_object)
                .filter(|x| matches!(x.s("type"), Some("text") | Some("output_text")))
                .map(|x| x.get("text").cloned().unwrap_or(Value::Null))
                .collect(),
            _ => Vec::new(),
        };
        if let Some(last) = texts.into_iter().rfind(py::truthy) {
            return Ok(Some(last));
        }
    }
    Ok(None)
}

/// The session that started this one (a Claude Code running `codex exec` for a review, say): the nearest process
/// above it that is another session's.
pub fn parent_of(pid: Option<&Value>, me: &str) -> std::io::Result<Value> {
    let Some(pid) = pid
        .filter(|p| py::truthy(p))
        .and_then(py::num)
        .map(|p| p as i64)
    else {
        return Ok(Value::Null);
    };
    let mut by_pid = std::collections::HashMap::new();
    for (n, e) in crate::board()? {
        if let Value::Object(e) = e
            && e.t("pid")
            && n != me
        {
            by_pid.insert(py::py_str(&e["pid"]), n);
        }
    }
    for s in crate::claude_sessions() {
        let n = crate::name_str(s.get("name"));
        if n != me {
            by_pid.insert(py::py_str(s.get("pid").unwrap_or(&Value::Null)), n);
        }
    }
    Ok(match sturnus_base::procs::parent_of(Some(pid), &by_pid) {
        Some((p, name)) => json!({"pid": p, "name": name}),
        None => Value::Null,
    })
}

/// What a session is told as it begins after the mailbox's paragraph and the tasks': what the program that holds the
/// mailbox adds (the record's clause), then one sentence of triggers (`help::start`).
fn more_intro(me: &str, cwd: Option<&str>) -> String {
    crate::help::start(me, cwd)
}

/// The mailbox's paragraph a session is told as it begins: what it is and the verbs most sessions use; the rest is
/// said by `amail help TOPIC`, when asked.
const INTRO: &str = "[amail] You are \"{me}\" on amail, the mailbox of the Claude Code and Codex sessions on this machine; mail to you shows up here. Send: amail --as {me} send <name|all|user> \"text\" (user is the person; a note waits for the reader's next turn, a question or --wake reaches it now). Who is doing what: amail status. Those waiting on you are told when you stop; no DONE notes needed. A web page the person should see is not opened in a browser: amail show URL puts it on their desk; a file made for them to read is handed in with amail file PATH. Each of these and what follows is said in full by amail help TOPIC, when you need it.";

/// How long the settings have rested before a session at work is told that its rules are others now: a person who sets
/// five things one after the other says one thing.
const RESTED: f64 = 20.0;

/// The person's rules, at the event EV of the session ME of KIND (its conversation is SID), which stands in CWD: what it
/// is told of them ('' for nothing), and what its entry keeps of that (`rules`: `told`, by which the same words are known
/// again; `file`, when the settings were last written, in milliseconds; and where it is, see `Place`). HAD is its entry as
/// it was, empty where that was another's. As it begins it is told them all; with its next turn, or after a tool, when
/// they are no longer those it was told last. None where there is nothing to tell and nothing to keep.
fn rules_now(
    kind: &str,
    (me, sid): (&str, &str),
    cwd: &str,
    ev: &str,
    had: &Obj,
    now: f64,
) -> Option<(String, Value)> {
    let file = std::fs::metadata(sturnus_base::paths::conf())
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    let deck = crate::deck_last();
    let begun = (ev == "start").then(|| Place::begun(kind, me, cwd));
    let at = Place::of(deck.as_ref(), me, sid, had, begun.flatten(), cwd);
    let of = at.word();
    // (one at work is told nothing anew while no deck runs that has it: where it is may be a guess)
    let runs = deck.as_ref().filter(|d| crate::deck_runs(d));
    let listed = !place::row(runs, me, sid, had).is_empty();
    let had = had.get("rules");
    let kept = |k: &str| had.and_then(|h| h.get(k));
    let elsewhere =
        had.is_some() && !of.is_empty() && kept("of").and_then(Value::as_str) != Some(&of);
    let written = kept("file").is_some_and(|t| t.as_u64() != Some(file))
        && now - file as f64 / 1000.0 >= RESTED;
    match ev {
        "start" => {}
        "prompt" if listed => {}
        // (at every tool's end: gone into no further where the settings are as they were, and the session where it was)
        "post" if listed && (elsewhere || written) => {}
        _ => return None,
    }
    let text = crate::help::rules(kind, &at)?;
    let hash = match text.as_str() {
        "" => String::new(),
        text => crate::guard::digest(text)[..16].to_string(),
    };
    let told = kept("told").and_then(Value::as_str);
    let mark = json!({"told": hash, "file": file, "of": of, "folder": at.folder, "since": at.said});
    let say = match told {
        _ if ev == "start" => text,
        Some(t) if t == hash => String::new(),
        // (one that began before this was kept, or was told nothing)
        None | Some("") => text,
        Some(_) if text.is_empty() => {
            "[amail] The person's standing rules for agents that were told here before no longer hold: none are set for this session now.".into()
        }
        Some(_) => format!(
            "[amail] The person's standing rules for this session have changed. As they are now, in place of those told here before:\n{text}"
        ),
    };
    (!say.is_empty() || had != Some(&mark)).then_some((say, mark))
}

/// One event of a session (KIND: claude, codex; EV: what it means here): its entry on the board kept, and what
/// it is to be handed (its mail, its channels' posts, at its start a word of welcome), in the shape its agent reads.
pub fn on_event(kind: &str, ev: Option<&str>, p: &Obj) -> anyhow::Result<Option<Value>> {
    let Some(ev) = ev else { return Ok(None) };
    let session = or(p.get("session_id").cloned().unwrap_or(Value::Null), || {
        Ok(p.get("conversation_id").cloned().unwrap_or(Value::Null))
    })?;
    if !py::truthy(&session) {
        return Ok(None);
    }
    let Value::String(session) = session else {
        anyhow::bail!(
            "'{}' object is not subscriptable",
            crate::type_name(&session)
        )
    };
    // (that a session's turn stopped, and how Claude Code's own wait at a usage limit went, may have the deck type into
    // that session: taken only from Claude Code, and only from a hook that runs under that session's own process. From
    // anyone else they change nothing: `stops::from_its_session`)
    let stop_event = crate::stops::is_stop_event(ev, p);
    if stop_event && (kind != "claude" || !crate::stops::from_its_session(&session)) {
        return Ok(None);
    }
    let mut named = std::env::var("AMAIL_NAME").ok().filter(|v| !v.is_empty());
    if named.is_some() && kind == "codex" && sturnus_base::procs::codex_shared() {
        named = None; // (the name of the window that started the service, not this thread's)
    }
    // (the agent's own process, where it is found above this one)
    let agent = sturnus_base::procs::agent_pid(kind).filter(|p| *p != 0);
    let mut inherited = false;
    if let Some(n) = &named
        && !crate::who::name_ours(agent, n)?
    {
        // (the name of the session that started this run, inherited with its environment: `claude -p` from a
        // session's shell is not that session, and keeps an entry of its own)
        named = None;
        inherited = true;
    }
    let me = match named {
        Some(n) => n,
        None => crate::name_of_session(kind, &session)?
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| crate::default_name(kind, &session)),
    };
    let f = board_file(&me)?;
    let mut e = obj_or_empty(get(&f).as_ref())?;
    if kind == "claude"
        && agent.is_some()
        && e.s("session").is_some_and(|c| c != session)
        && crate::who::of_another(&e, agent, &crate::claude_sessions())
    {
        // (what is filed under this name tells of a conversation another live session shows: that session's word,
        // left here when the two went by one name, or before Claude Code gave it another. Nothing of it is this
        // one's: its folder, who started it, what it said, when the person last spoke to it)
        e = Obj::new();
    }
    if crate::who::held_by_another(&e, agent)
        && agent.is_some_and(|a| {
            sturnus_base::procs::headless(kind, Some(a)) || sturnus_base::procs::under_agent(a)
        })
    {
        // (a run with no window, or one another agent started, that took up the very conversation of a session
        // that runs: it is not that session, and writes nothing into its entry)
        return Ok(None);
    }
    if stop_event && e.s("session").is_some_and(|was| was != session) {
        return Ok(None); // (the entry it names is another session's: one under the same name)
    }
    let now = now();
    if kind == "codex" && codex_sub_thread(&session, &py::text_opt(p.get("transcript_path")))? {
        return on_sub_event(&f, e, ev, p, now);
    }
    // (what its entry says of the rules and the place of an earlier session under this name, neither its conversation
    // nor its process, is not this one's)
    let its = e.s("session") == Some(session.as_str())
        || agent.is_some() && e.f("pid").map(|p| p as i64) == agent;
    let before = if its { e.clone() } else { Obj::new() };
    // (an entry 0.59.0 or one before it wrote: what it cannot say of the person's word is not made up here)
    crate::guard::sort_out(&me, &mut e, now);
    if !e.t("home") {
        // (the folder it was opened in: that of its first event)
        let first = e.is_empty();
        let home = p.get("cwd").filter(|_| first).cloned();
        e.insert("home".into(), home.unwrap_or(Value::Null));
    }
    if !e.contains_key("named_at") {
        // (its first event: it has its name from its start)
        e.insert("named_at".into(), json!(0.0));
    }
    e.insert("name".into(), json!(me));
    e.insert("kind".into(), json!(kind));
    e.insert("session".into(), json!(session));
    let stirred = e.get("at").cloned();
    e.insert("at".into(), json!(now));
    let cwd = or(p.get("cwd").cloned().unwrap_or(Value::Null), || {
        Ok(e.get("cwd").cloned().unwrap_or(Value::Null))
    })?;
    e.insert("cwd".into(), cwd);
    // (the person spoke to it: at its start, and at a prompt that is not amail's or the deck's handing mail over (they
    // begin with `guard::MARK`). Not at a start its agent makes of itself, compacting the conversation, nor at one that
    // takes an old conversation up again (`resume`): whether a person did that or a program queued words into an idle
    // thread is not told there, and where a person did, their first words are a prompt and count. Nor at the start of
    // one the deck began at another session's word a moment ago (`guard::deck_starts`, `amail session start`): its
    // first words, the deck's, begin with the mark. Mail the guards held goes with the person's turn, and the counts
    // between it and the others start from nothing)
    let persons = match ev {
        "start" => {
            !matches!(p.s("source"), Some("compact" | "resume"))
                && !(-60.0..=crate::guard::STARTED_WITHIN)
                    .contains(&(now - crate::guard::deck_started(&me)))
        }
        "prompt" => {
            // (nor the words the deck typed to have it go on after a usage limit: `stops::deck_typed`)
            let said = p.s("prompt").unwrap_or("");
            !crate::guard::from_amail(said) && !crate::stops::deck_typed(&me, said, now)
        }
        _ => false,
    };
    // (and the person's mail to it, or to all, since it last heard from the person (`guard::person_spoke`: the page's
    // reply, a word to a session in no pane, `amail send` as the person): the person spoke to it too. Looked at, by
    // two `lstat`s, only where mail is handed over, and taken as the person's word there, at a stop or after a tool
    // as well)
    // (a tool a sub-agent of Claude Code's ran ends in that one's thread: what is handed over there the session itself
    // never sees)
    let sub = kind == "claude" && p.t("agent_id");
    let hands = matches!(ev, "start" | "prompt" | "post" | "stop") && !sub;
    // (and, kept apart, when the person last spoke to this session itself: words typed here, or mail to it by its name
    // (`guard::person_said_to`, which lifts what must not be lifted by less). A letter to everyone is not that. Nor is
    // a start, whoever made it: it says nothing, and one the deck made at a session's word is not always known for it:
    // Codex's shared service drops the window's name, so its thread begins under one the note of the start does not
    // have, and a start may come long after its note (a setup command, a question in its terminal first))
    let said_at = if persons && ev == "prompt" {
        now
    } else if hands {
        crate::guard::said_to(&e).max(crate::guard::mailed_as(&me, &e))
    } else {
        crate::guard::said_to(&e)
    };
    e.insert("said_at".into(), json!(said_at));
    let mailed = if hands {
        Some(crate::guard::person_mailed(&me))
            .filter(|t| *t > e.f("person_at").filter(|t| t.is_finite()).unwrap_or(0.0))
    } else {
        None
    };
    if let Some(t) = mailed {
        e.insert("person_at".into(), json!(t));
    }
    if persons {
        e.insert("person_at".into(), json!(now));
    }
    if !matches!(kind, "claude" | "codex") {
        anyhow::bail!("KeyError: {}", py::repr_str(kind));
    }
    let pid = match agent {
        Some(p) => json!(p),
        None => e.get("pid").cloned().unwrap_or(Value::Null),
    };
    e.insert("pid".into(), pid.clone());
    if !e.contains_key("parent") {
        // (once, at its first event)
        e.insert("parent".into(), parent_of(Some(&pid), &me)?);
    }
    let pane = sturnus_base::procs::env_pane();
    if sturnus_base::procs::headless(kind, py::num(&pid).map(|p| p as i64)) {
        // (the pane it was started from: its starter is found there when the process chain is broken, as for a
        // `codex exec` put in the background, which the init process takes over once the starting shell exits)
        if !e.contains_key("from") {
            e.insert(
                "from".into(),
                if pane.is_empty() {
                    Value::Null
                } else {
                    Value::Object(pane.clone())
                },
            );
        }
        e.shift_remove("tmux");
        e.shift_remove("zellij");
    } else {
        if agent
            .and_then(sturnus_base::procs::proc_args)
            .is_some_and(|a| !a.is_empty())
        {
            // (its own process is seen, and it is no run with no window: for Codex, its shared service, whose
            // threads are windows'. An entry that says a pane it was started from was written into by a run the
            // session started, which until 0.49.0 went by the session's name: the deck took the session for that
            // run from then on, and showed it as stopped)
            e.shift_remove("from");
        }
        if kind != "codex" && !pane.is_empty() {
            // (a Codex hook runs in its daemon: its env is not the window's)
            e.shift_remove("tmux");
            e.shift_remove("zellij");
            e.extend(pane);
        }
    }
    if p.t("transcript_path") {
        e.insert("transcript".into(), p["transcript_path"].clone());
    }
    // (a turn ended on an error, and Claude Code's word on its own going on after a usage limit: why is kept, nothing
    // is handed over and no turn is started. A new turn or a turn's end takes the stop away: `stops::note`)
    if crate::stops::note(&mut e, ev, p, now) {
        put(&f, &Value::Object(e), None)?;
        return Ok(None);
    }
    if p.s("hook_event_name") == Some("Notification")
        && !text_of(p, "message")?.to_lowercase().contains("permission")
    {
        // (nor did the session do anything: when it last did stays, or the lists that go by it would move it up a minute
        // after it stopped)
        if let Some(at) = stirred.filter(py::truthy) {
            e.insert("at".into(), at);
        }
        put(&f, &Value::Object(e), None)?;
        return Ok(None); // (only a permission prompt waits on the person; "waiting for your input" is just idle)
    }
    let state = match ev {
        "start" | "stop" => Some("idle"),
        "prompt" | "pre" | "post" => Some("working"),
        "end" => Some("ended"),
        "ask" => Some("waiting"),
        _ => None,
    };
    if ev == "ask" {
        e.insert("waiting_for".into(), json!(message_or_tool(p)?));
        if let Some(Value::Object(input)) = p.get("tool_input") {
            // (a permission request says what it is for, the notification after it does not)
            let tool = or(p.get("tool_name").cloned().unwrap_or(Value::Null), || {
                Ok(json!(""))
            })?;
            let input = clip_input(&Value::Object(input.clone()), 6000);
            let old = e.get("asking").cloned();
            let mut ask = Obj::new();
            ask.insert("tool".into(), tool.clone());
            ask.insert("input".into(), input.clone());
            ask.insert(
                "use".into(),
                e.get("tool_use").cloned().unwrap_or(Value::Null),
            );
            ask.insert("at".into(), json!(now));
            // (one still open: sub-agents running side by side can each be stopped at a prompt, and which one the
            // terminal shows cannot be told from here, so a phone may then only open it)
            ask.insert("many".into(), json!(many(old.as_ref(), &tool, &input)?));
            e.insert("asking".into(), Value::Object(ask));
        }
    }
    if let Some(st) = state
        && e.s("state") != Some(st)
    {
        e.insert("state".into(), json!(st));
        e.insert("since".into(), json!(now));
    }
    if ev == "pre" {
        e.insert(
            "tool".into(),
            or(p.get("tool_name").cloned().unwrap_or(Value::Null), || {
                Ok(json!("?"))
            })?,
        );
        e.insert("tool_at".into(), json!(now));
        e.insert(
            "tool_use".into(),
            p.get("tool_use_id").cloned().unwrap_or(Value::Null),
        );
    }
    if ev == "post" {
        e.insert("tool_end".into(), json!(now)); // (a question or plan it put to the person is answered by now)
    }
    // (a new turn of the person's: a tool call still open is over. One the person turned down at the terminal, a
    // question or a plan above all, gets no end of its own (no PostToolUse, and no Stop after an interruption), and
    // where the session stood at work all the while, nothing else here says that it is over: the page read the new
    // turn as still waiting at the old question until its first tool call. The Python leaves it open: porting.md)
    if ev == "prompt" && e.f("tool_at").unwrap_or(0.0) > e.f("tool_end").unwrap_or(0.0) {
        e.insert("tool_end".into(), json!(now));
    }
    if matches!(ev, "pre" | "post" | "prompt" | "stop") {
        e.shift_remove("waiting_for");
    }
    // (a prompt is over when its own tool call ends, or with the turn; not when another call starts: a sub-agent's may
    // start while one is still on screen. A denied one gets no end of its own and goes with the turn)
    if let Some(ask) = e.get("asking").cloned().filter(py::truthy) {
        let ended = ev == "post" && ask_ended(&obj_or_empty(Some(&ask))?, p);
        if matches!(ev, "prompt" | "stop") || ended {
            e.shift_remove("asking");
        }
    }
    if ev == "stop" {
        // (a turn of its own has ended: what it said is there to read, as its hook tells it and no model guesses)
        e.insert("turn_end".into(), json!(now));
    }
    if ev == "stop"
        && let Some(s) = last_said(p)?
    {
        let Value::String(s) = s else {
            anyhow::bail!("'{}' object has no attribute 'strip'", crate::type_name(&s))
        };
        // (its lines kept: it is Markdown)
        let said: Vec<String> = py::splitlines(py::strip(&s))
            .iter()
            .map(|l| py::squash(l))
            .collect();
        e.insert("said".into(), json!(py::head(&said.join("\n"), 1500)));
    }
    let cwd = e.get("cwd").filter(|c| py::truthy(c)).map(py::py_str);
    // (a run a session started, with that session's name in its environment: its entry is kept, by which the deck shows
    // it under its starter, and that is all. What it types to `amail` speaks under the name in its environment
    // (`whoami`), so it is told no other name here, joins no channel under one, and no channel's posts hold its stop. A
    // window of its own that only inherited the name, opened in another pane, is a session: it is told its own name, as
    // before)
    let run = inherited
        && agent.is_some_and(|a| {
            sturnus_base::procs::headless(kind, Some(a)) || sturnus_base::procs::under_agent(a)
        });
    let rules = (!run && !sub)
        .then(|| {
            rules_now(
                kind,
                (&me, &session),
                cwd.as_deref().unwrap_or(""),
                ev,
                &before,
                now,
            )
        })
        .flatten();
    let rules = rules.map_or(String::new(), |(say, mark)| {
        e.insert("rules".into(), mark);
        say
    });
    put(&f, &Value::Object(e), None)?;
    if run || sub || matches!(ev, "pre" | "end" | "ask") {
        return Ok(None); // (never answer a permission request: that is the person's)
    }
    if matches!(ev, "start" | "prompt") {
        crate::join_mine(&me, cwd.as_deref())?;
    }
    // (a channel's posts at a turn's start; calls and discussions also mid-work, and at a stop; read before the mail
    // is taken: whatever goes wrong with them, the mail is still handed over)
    let urgent = !matches!(ev, "start" | "prompt");
    let items = match crate::news(&me, urgent, true, None) {
        Ok(i) => i,
        Err(x) => {
            log_error(&format!("{kind} channels"), &x)?;
            Vec::new()
        }
    };
    let held = if persons || mailed.is_some() {
        crate::Held::Hand
    } else {
        crate::Held::Leave
    };
    let mails = crate::take(&me, false, ev == "post", None, held)?;
    let intro = if ev == "start" {
        INTRO.replace("{me}", &me)
            + &crate::task_intro(&me, cwd.as_deref())
            + &more_intro(&me, cwd.as_deref())
    } else {
        String::new()
    };
    if mails.is_empty() && intro.is_empty() && rules.is_empty() && items.is_empty() {
        return Ok(None);
    }
    let mut parts = Vec::new();
    parts.extend([intro, rules].into_iter().filter(|t| !t.is_empty()));
    if !mails.is_empty() {
        parts.push(crate::mail_text(&me, &mails));
    }
    if !items.is_empty() {
        let t = crate::news_text(&me, &items, true, true)?;
        if !t.is_empty() {
            parts.push(t);
        }
    }
    let text = parts.join("\n");
    if ev == "stop" {
        if mails.is_empty() && items.is_empty() {
            return Ok(None);
        }
        return Ok(Some(json!({"decision": "block", "reason": text})));
    }
    let name = p.get("hook_event_name").cloned().unwrap_or(Value::Null);
    Ok(Some(
        json!({"hookSpecificOutput": {"hookEventName": name, "additionalContext": text}}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_s_file_is_known_by_its_name() {
        let id = "11111111-2222-7333-8444-666666666666";
        assert_eq!(
            thread_of_file(&format!("rollout-2026-01-01T00-00-01-{id}.jsonl")),
            Some(id)
        );
        assert_eq!(thread_of_file(&format!("-{id}.jsonl")), Some(id));
        assert_eq!(thread_of_file(&format!("{id}.jsonl")), None);
        assert_eq!(thread_of_file(&format!("x-{id}.json")), None);
        assert_eq!(
            thread_of_file("x-11111111-2222-7333-8444-66666666666G.jsonl"),
            None
        );
        assert_eq!(thread_of_file("sess.jsonl"), None);
    }

    #[test]
    fn a_tool_s_input_is_cut_to_what_a_person_reads() {
        let long = "x".repeat(2000);
        let v = json!({"command": long, "list": (0..30).collect::<Vec<_>>(), "deep": {"a": {"b": {"c": {"d": {"e": {"f": 1}}}}}}});
        let c = clip_input(&v, 6000);
        assert_eq!(sturnus_base::py_len(c["command"].as_str().unwrap()), 1501);
        assert_eq!(c["list"].as_array().unwrap().len(), 20);
        assert_eq!(c["deep"]["a"]["b"]["c"]["d"]["e"], json!("…"));
        let big = json!({"a": "y".repeat(1400), "b": "y".repeat(1400), "c": "y".repeat(1400), "d": "y".repeat(1400), "e": "y".repeat(1400)});
        let c = clip_input(&big, 6000);
        assert!(
            c["clipped"]
                .as_str()
                .is_some_and(|s| sturnus_base::py_len(s) == 6001)
        );
        assert_eq!(
            clip_input(&json!({"k": [true, null, 1.5]}), 6000),
            json!({"k": [true, null, 1.5]})
        );
    }
}
