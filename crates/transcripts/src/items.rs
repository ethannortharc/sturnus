//! A conversation's lines as what was said: by the person, by the agent, by its tools.

use std::fs::File;
use std::io::Read;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use sturnus_base::{py_len, tx};

use crate::py::{
    self, NULL, Obj, S, at, get, head, loads, lstrip, or_ref, py_str, squash, str_or, strip, tail,
    truthy,
};
use crate::read::lines_of;

/// How much of what a tool was given stands in the record: of Claude Code's, and of Codex's.
pub const KEPT: (usize, usize) = (120, 160);

/// The words of a message's parts, and its tool calls as `name(what)`.
pub fn text_of(content: &Value) -> (String, Vec<String>) {
    if let Value::String(s) = content {
        return (s.clone(), vec![]);
    }
    let (mut texts, mut tools) = (vec![], vec![]);
    // (a message whose content is neither text nor a list has no parts: the Python iterates a dict's keys, and raises
    // on a number)
    for x in content.as_array().map_or(&[][..], |a| a.as_slice()) {
        let Some(x) = x.as_object() else {
            continue;
        };
        let typ = at(x, "type").as_str();
        if matches!(typ, Some("text" | "input_text" | "output_text")) && truthy(at(x, "text")) {
            // (words that are no text: the Python's join raises on them; here they are none)
            if let Some(t) = at(x, "text").as_str() {
                texts.push(t.to_owned());
            }
        } else if typ == Some("tool_use") {
            let i = at(x, "input").as_object().cloned().unwrap_or_default();
            let what = str_or(&[
                at(&i, "command"),
                at(&i, "file_path"),
                at(&i, "path"),
                at(&i, "description"),
                // (which skill was loaded: what the record has of a skill's use)
                at(&i, "skill"),
            ]);
            let name = py_str(or_ref(at(x, "name"), &NULL));
            tools.push(format!("{name}({})", head(&what, KEPT.0)));
        }
    }
    (texts.join("\n"), tools)
}

static PIC_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^@pic[0-9]+$").unwrap());

/// The pictures among a message's parts, as the marks pics_out left for their data, in order: the parts' own, or
/// with RESULTS those inside the results of steps (what a tool showed the agent).
pub fn pics_of(content: &Value, results: bool) -> Vec<i64> {
    let mut out = vec![];
    for x in content.as_array().map_or(&[][..], |a| a.as_slice()) {
        let Some(x) = x.as_object() else {
            continue;
        };
        let typ = at(x, "type").as_str();
        if typ == Some("tool_result") {
            if results {
                out.extend(pics_of(at(x, "content"), false));
            }
            continue;
        }
        let v = match typ {
            Some("image") if at(x, "source").is_object() => {
                get(at(x, "source"), "data").as_str().map(str::to_owned)
            }
            Some("input_image") => {
                let url = str_or(&[at(x, "image_url")]);
                Some(
                    url.rsplit_once(',')
                        .map_or(url.clone(), |(_, b)| b.to_owned()),
                )
            }
            _ => None,
        };
        if let Some(v) = v
            && PIC_MARK.is_match(&v)
            && !results
        {
            out.push(v[4..].parse().unwrap_or(i64::MAX));
        }
    }
    out
}

/// (Codex puts a picture between two parts that say only this)
static IMAGE_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^[{S}]*(<image\b[^>]*>|</image>)[{S}]*$")).unwrap());
/// (Claude Code puts what the person pasted between two of these: the words are theirs, the marks not)
static PASTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?pasted_content\b[^>]*>\n?").unwrap());
/// The person's words as the record keeps them (`line_items`, of Claude Code's lines): the marks around what was
/// pasted taken out, white space trimmed at both ends; all of them (put right after 0.48.0: the Python kept the first
/// 4,000 characters, and a longer message was shown without its end, with nothing to say so). What Sturnus sends into
/// a session is written down as this makes it (`sturnus_deck::deck_said`), so that the record's copy is found by it.
pub fn kept_words(t: &str) -> String {
    strip(&PASTED.replace_all(t, "")).to_owned()
}

/// (Claude Code's line where the person stopped a step)
static CUT_SHORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^[{S}]*\[Request interrupted by user[^\]]*\][{S}]*$"
    ))
    .unwrap()
});
/// (what Codex tells the agent in the person's place)
pub const CODEX_NOT_SAID: &[&str] = &[
    "<environment_context",
    "<user_instructions",
    "# AGENTS.md",
    "<permissions",
    "<recommended_plugins",
];
static ANSWERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?s)^[{S}]*<send_user_message_question_reply>[{S}]*(.*?)[{S}]*</send_user_message_question_reply>[{S}]*$"
    ))
    .unwrap()
});
static SUMMARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<summary>(.*?)</summary>").unwrap());
static HARNESS_MID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^[{S}]*<(task-notification|system-reminder|local-command|command-|cross-session-message)"
    ))
    .unwrap()
});
static HARNESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^[{S}]*<(task-notification|system-reminder|local-command|command-)"
    ))
    .unwrap()
});

/// (what a command answered in the window, as Claude Code writes it down)
static OUTPUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?s)^[{S}]*(?:<local-command-stdout>.*?</local-command-stdout>|<local-command-stderr>.*?</local-command-stderr>)[{S}]*"
    ))
    .unwrap()
});
/// T without the output of commands it begins with. Claude Code writes such output down by itself, in a line of its
/// own: where words follow it, the person pasted it, and all of T is theirs.
fn after_output(t: &str) -> &str {
    let mut t = t;
    while let Some(m) = OUTPUT.find(t) {
        t = &t[m.end()..];
    }
    t
}

/// What the person answered to an agent's questions, as Codex keeps it (a list of {question, answer} between two
/// marks): each answer under what was asked. None when T is not that.
pub fn answers_of(t: &str) -> Option<String> {
    let m = ANSWERS.captures(t)?;
    let rows = loads(&m[1])?;
    let rows: Vec<&Obj> = rows
        .as_array()
        .map_or(vec![], |a| a.iter().filter_map(|r| r.as_object()).collect())
        .into_iter()
        .filter(|r| !strip(&str_or(&[at(r, "answer")])).is_empty())
        .collect();
    let out = rows
        .iter()
        .map(|r| {
            let q = str_or(&[at(r, "question")]);
            let a = py_str(at(r, "answer"));
            strip(&format!("{}\n→ {}", strip(&q), strip(&a))).to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    (!out.is_empty()).then_some(out)
}

fn item(who: Value, text: &str, at: &Value, pics: Vec<i64>) -> Obj {
    let mut o = Obj::new();
    o.insert("who".into(), who);
    o.insert("text".into(), text.into());
    o.insert("at".into(), at.clone());
    if !pics.is_empty() {
        o.insert("pics".into(), pics.into());
    }
    o
}

fn notice(note: &str) -> String {
    let note = squash(note);
    let note = head(&note, 200);
    tx(
        &format!("后台通知：{note}"),
        &format!("Background notice: {note}"),
    )
    .to_owned()
}

/// One line of a conversation file (Claude Code's, Codex's, or another's in that shape) as items {who: user|assistant|
/// tool, text, at}; pics on one that pictures came with (the marks pics_out left: said_of makes them what is kept).
pub fn line_items(d: &Value) -> Vec<Obj> {
    let mut out = vec![];
    let Some(d) = d.as_object() else {
        return out;
    };
    let at = py::at(d, "timestamp");
    let typ = py::at(d, "type").as_str();
    if typ == Some("attachment") {
        // (words sent while the agent was at work: Claude Code hands them to it at its next step and keeps them as a
        // line of this kind, where they took effect — the person's words all the same. What the harness queues the same
        // way, a background task's notice, is one line; another session's message is not the person's)
        if let Some(a) = py::at(d, "attachment").as_object()
            && py::at(a, "type").as_str() == Some("queued_command")
        {
            let (t, _) = text_of(py::at(a, "prompt"));
            // ((a.get('origin') or {}).get('kind'): an origin that is no dict raises in the Python; here it says nothing)
            let kind = get(py::at(a, "origin"), "kind");
            let who = if truthy(kind) {
                kind.clone()
            } else if py::at(a, "commandMode").as_str() == Some("prompt")
                && !truthy(py::at(a, "isMeta"))
            {
                "human".into()
            } else {
                py::at(a, "commandMode").clone()
            };
            let who = who.as_str();
            let note = if who == Some("task-notification") {
                SUMMARY.captures(&t)
            } else {
                None
            };
            let mine = if who == Some("human") {
                pics_of(py::at(a, "prompt"), false)
            } else {
                vec![]
            };
            if who == Some("human")
                && (!strip(&t).is_empty() || !mine.is_empty())
                && !HARNESS_MID.is_match(&t)
            {
                out.push(item(
                    "user".into(),
                    &kept_words(&t),
                    or_ref(at, py::at(a, "timestamp")),
                    mine,
                ));
            } else if let Some(note) = note {
                out.push(item("tool".into(), &notice(&note[1]), at, vec![]));
            }
        }
        return out;
    }
    if matches!(typ, Some("user" | "assistant"))
        && let Some(m) = py::at(d, "message").as_object()
    {
        let c = py::at(m, "content");
        let role = py::at(m, "role");
        let user = role.as_str() == Some("user");
        // (what a step showed the agent: a screenshot, a picture it read)
        let mut shown = if user { pics_of(c, true) } else { vec![] };
        if user
            && let Some(list) = c.as_array()
            && list
                .iter()
                .all(|x| get(x, "type").as_str() == Some("tool_result"))
        {
            return if shown.is_empty() {
                out
            } else {
                vec![item("tool".into(), "", at, shown)]
            };
        }
        if user && truthy(py::at(d, "isCompactSummary")) {
            // (the harness, once the conversation outgrew what the agent can hold: its summary of what came before, written
            // for the agent and thousands of words long. Not the person's words: one line where it was done)
            let t = tx(
                "对话太长，之前的内容在这里压缩成了给 agent 看的摘要",
                "The conversation grew long: what came before was summed up here for the agent",
            );
            return vec![item("tool".into(), t, at, vec![])];
        }
        if user && truthy(py::at(d, "isMeta")) {
            // (the harness's own notes to the agent — a picture's size, a skill's text, a caveat — are no one's words;
            // a picture that came with one is kept as what a step showed)
            shown.extend(pics_of(c, false));
            return if shown.is_empty() {
                out
            } else {
                vec![item("tool".into(), "", at, shown)]
            };
        }
        let (said, tools) = text_of(c);
        if user && CUT_SHORT.is_match(&said) {
            return vec![item(
                "tool".into(),
                tx("你在这里打断了它", "You stopped it here"),
                at,
                vec![],
            )];
        }
        let t = if user {
            PASTED.replace_all(&said, "")
        } else {
            std::borrow::Cow::Borrowed(said.as_str())
        };
        let under = after_output(&t);
        let pasted = under.len() < t.len() && !under.is_empty() && !HARNESS.is_match(under);
        if user && HARNESS.is_match(&t) && !pasted {
            // (the harness speaking, not the person: one line)
            if let Some(note) = SUMMARY.captures(&t) {
                out.push(item("tool".into(), &notice(&note[1]), at, vec![]));
            }
            return out;
        }
        // (the person's own, sent with their words)
        let mine = if user { pics_of(c, false) } else { vec![] };
        if !strip(&t).is_empty() || !mine.is_empty() {
            // (the person's words as `kept_words` makes them: one way, for the record and for what Sturnus wrote down;
            // a message's words whole, the agent's too)
            let words = if user {
                kept_words(&said)
            } else {
                strip(&t).to_owned()
            };
            out.push(item(role.clone(), &words, at, mine));
        }
        for tool in tools {
            out.push(item("tool".into(), &tool, at, vec![]));
        }
        if !shown.is_empty() {
            out.push(item("tool".into(), "", at, shown));
        }
    } else if typ == Some("response_item")
        && let Some(p) = py::at(d, "payload").as_object()
    {
        let ptype = py::at(p, "type").as_str();
        if ptype == Some("message")
            && let Some(role @ ("user" | "assistant")) = py::at(p, "role").as_str()
        {
            let c = py::at(p, "content");
            let mine = if role == "user" {
                pics_of(c, false)
            } else {
                vec![]
            };
            // (the two parts around a picture say nothing of their own)
            let kept;
            let c = match c.as_array() {
                Some(list) => {
                    kept = Value::Array(
                        list.iter()
                            .filter(|x| {
                                !(get(x, "type").as_str() == Some("input_text")
                                    && IMAGE_TAG.is_match(get(x, "text").as_str().unwrap_or("")))
                            })
                            .cloned()
                            .collect(),
                    );
                    &kept
                }
                None => c,
            };
            let (t, _) = text_of(c);
            let t = if role == "user" {
                answers_of(&t).unwrap_or(t)
            } else {
                t
            };
            let codex_says =
                role == "user" && CODEX_NOT_SAID.iter().any(|x| lstrip(&t).starts_with(x));
            if (!strip(&t).is_empty() || !mine.is_empty()) && !codex_says {
                out.push(item(role.into(), strip(&t), at, mine));
            }
        } else if matches!(ptype, Some("function_call" | "custom_tool_call")) {
            let what = str_or(&[py::at(p, "arguments"), py::at(p, "input")]);
            let text = format!("{}({})", py_str(py::at(p, "name")), head(&what, KEPT.1));
            out.push(item("tool".into(), &text, at, vec![]));
        } else if matches!(
            ptype,
            Some("function_call_output" | "custom_tool_call_output")
        ) {
            // (what a step showed the agent)
            let shown = pics_of(py::at(p, "output"), false);
            if !shown.is_empty() {
                out.push(item("tool".into(), "", at, shown));
            }
        }
    } else if let Some(role @ ("user" | "assistant")) = py::at(d, "role").as_str() {
        let (t, tools) = text_of(or_ref(py::at(d, "content"), py::at(d, "message")));
        if !strip(&t).is_empty() {
            out.push(item(role.into(), strip(&t), at, vec![]));
        }
        for tool in tools {
            out.push(item("tool".into(), &tool, at, vec![]));
        }
    }
    out
}

/// A conversation's end as items {who: user|assistant|tool, text, at}, oldest first, for reading on the page: the
/// last LIMIT of them (`out[-limit:]`; the Python's default is 120). A LIMIT of 0 is none of them: fixed in 0.45.1,
/// the Python's `out[-0:]` gave them all.
pub fn transcript_items(path: &str, limit: i64) -> Vec<Obj> {
    if limit == 0 {
        return vec![];
    }
    let mut out = vec![];
    for line in lines_of(path, 1_500_000) {
        if let Some(d) = loads(&line) {
            out.extend(line_items(&d));
        }
    }
    let n = out.len() as i64;
    let from = if limit > 0 {
        (n - limit).max(0)
    } else {
        (-limit).min(n)
    };
    out.split_off(from as usize)
}

/// A conversation's lines as (who, what), oldest first.
pub fn items_of(lines: &[String]) -> Vec<(String, String)> {
    let mut items = vec![];
    let said = |role: &str, t: &str| {
        (
            if role == "user" { "用户" } else { "助手" }.to_owned(),
            strip(t).to_owned(),
        )
    };
    for line in lines {
        let Some(d) = loads(line) else {
            if !strip(line).is_empty() {
                items.push((String::new(), head(strip(line), 400).to_owned())); // (a plain-text transcript)
            }
            continue;
        };
        let Some(d) = d.as_object() else {
            continue;
        };
        let typ = at(d, "type").as_str();
        if typ == Some("attachment") {
            // (Claude Code: words the person sent while it worked; an attachment that is no dict raises in the Python)
            let a = at(d, "attachment");
            if get_str(a, "type") == Some("queued_command")
                && let Some(p) = get(a, "prompt").as_str()
                && !strip(p).is_empty()
            {
                items.push(("用户".to_owned(), strip(p).to_owned()));
            }
            continue;
        }
        if matches!(typ, Some("user" | "assistant"))
            && let Some(m) = at(d, "message").as_object()
        {
            // Claude Code
            let c = at(m, "content");
            let (t, tools) = text_of(c);
            let user = at(m, "role").as_str() == Some("user");
            if user
                && c.as_array().is_some_and(|c| {
                    c.iter()
                        .all(|x| get(x, "type").as_str() == Some("tool_result"))
                })
            {
                continue;
            }
            if !strip(&t).is_empty() {
                items.push(said(if user { "user" } else { "assistant" }, &t));
            }
            for tool in tools {
                items.push(("工具".to_owned(), tool));
            }
        } else if typ == Some("response_item")
            && let Some(p) = at(d, "payload").as_object()
        {
            // Codex
            let ptype = at(p, "type").as_str();
            if ptype == Some("message")
                && let Some(role @ ("user" | "assistant")) = at(p, "role").as_str()
            {
                let (t, _) = text_of(at(p, "content"));
                let theirs = ["<environment_context", "<user_instructions", "# AGENTS.md"];
                if !strip(&t).is_empty() && !theirs.iter().any(|x| lstrip(&t).starts_with(x)) {
                    items.push(said(role, &t));
                }
            } else if matches!(ptype, Some("function_call" | "custom_tool_call")) {
                let what = str_or(&[at(p, "arguments"), at(p, "input")]);
                items.push((
                    "工具".to_owned(),
                    format!("{}({})", py_str(at(p, "name")), head(&what, 120)),
                ));
            }
        } else if let Some(role @ ("user" | "assistant")) = at(d, "role").as_str() {
            // (a file that names the role on the line itself)
            let (t, _) = text_of(or_ref(at(d, "content"), at(d, "message")));
            if !strip(&t).is_empty() {
                items.push(said(role, &t));
            }
        }
    }
    items
}

fn get_str<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    get(v, k).as_str()
}

/// The end of a conversation as lines (who: what), oldest first, within BUDGET characters (the Python's default:
/// 7000).
pub fn recent(path: &str, budget: usize) -> Vec<String> {
    let mut items = vec![];
    // (tools' output takes up most of a file and says little: further back when so)
    for size in [400_000, 2_000_000, 8_000_000] {
        items = items_of(&lines_of(path, size));
        if items.iter().map(|(_, t)| py_len(t)).sum::<usize>() >= budget {
            break;
        }
    }
    let (mut out, mut n) = (vec![], 0);
    for (who, t) in items.iter().rev() {
        let t = if py_len(t) < 1500 {
            t.clone()
        } else {
            format!("{} … {}", head(t, 700), tail(t, 700))
        };
        let line = if who.is_empty() {
            t
        } else {
            format!("{who}: {t}")
        };
        if n + py_len(&line) > budget {
            break;
        }
        n += py_len(&line);
        out.push(line);
    }
    out.reverse();
    out
}

/// How a conversation began: the person's first asks, within BUDGET characters (the Python's default: 2500).
pub fn opening(path: &str, budget: usize) -> Vec<String> {
    let mut buf = vec![];
    let read = File::open(path).and_then(|f| f.take(600_000).read_to_end(&mut buf));
    if read.is_err() {
        return vec![];
    }
    let text = String::from_utf8_lossy(&buf);
    // (a line is what ends with '\n': the piece after the last one is a line not ended yet, which may be cut
    // short, or nothing. Fixed in 0.45.1: the Python cut with `splitlines()[:-1]`, which dropped the last line
    // when it was whole too, and broke lines at U+2028, U+2029 and U+0085, which JSON allows raw in a string)
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    lines.pop();
    let (mut out, mut n) = (vec![], 0);
    for (who, t) in items_of(&lines) {
        let t = after_output(&t);
        if who != "用户" || lstrip(t).starts_with('<') {
            continue;
        }
        let line = format!("用户: {}", head(t, 900));
        if n + py_len(&line) > budget || out.len() == 6 {
            break;
        }
        n += py_len(&line);
        out.push(line);
    }
    out
}
