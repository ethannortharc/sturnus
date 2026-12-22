//! What waits on the person, and the answers a phone may give (Columba). (`sturnus` 6967 to 7078: `PHONE_FIELD`,
//! `phone_said`, `phone_question`, `phone_keys_reach`, `phone_items`, `phone_summary`.)
//!
//! GET /api/phone/summary, GET /api/phone/inbox, POST /api/phone/actions/<id> {choice, text}: the same sign-in as the
//! page. A phone answers only the prompt it was shown: an item's id names the prompt (its tool call), and an answer to
//! an id that is no longer there is refused, so a late tap cannot land on a later prompt or in the input line.
//! A permission prompt gets Yes (key 1, always the first) or No (Esc, always a cancel); the choices that change lasting
//! rules ("always allow", "switch to auto mode") are left to the terminal. A question gets its option's number, when it
//! is one question with one answer; anything else (several questions, a plan, Codex) is opened, not answered.

use std::cmp::Ordering;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{py, py_slice, tx};

use super::{list_of, obj_of};
use crate::api::Obj;
use crate::sessions::{at, has, over, text_at};
use crate::util::{ASKS, at_menu, busy_back, one_line};

/// `PHONE_FIELD.get(tool, '')`: the one field of a tool's input a person judges its prompt by.
pub fn phone_field(tool: &str) -> &'static str {
    match tool {
        "Bash" => "command",
        "Edit" | "MultiEdit" | "Write" | "Read" => "file_path",
        "NotebookEdit" => "notebook_path",
        "WebFetch" => "url",
        "WebSearch" => "query",
        "Glob" | "Grep" => "pattern",
        _ => "",
    }
}

/// `x[:n]` of a text, by characters.
fn head(s: &str, n: usize) -> &str {
    py_slice(s, 0, n)
}

/// "What a permission prompt is for, in the few lines a person needs to judge it." (6980)
pub fn phone_said(tool: &Value, inp: &Value) -> String {
    let inp = obj_of(inp);
    let name = tool.as_str().unwrap_or("");
    let main = py::text(at(inp, phone_field(name)));
    let lines: Vec<String> = match name {
        "Bash" => vec![
            format!("{}{main}", tx("运行：", "Run: ")),
            py::text(at(inp, "description")),
        ],
        "Edit" | "MultiEdit" | "NotebookEdit" => vec![
            format!("{}{main}", tx("改文件：", "Edit: ")),
            if has(inp, "new_string") {
                let to = py::py_str(at(inp, "new_string"));
                format!("{}{}", tx("改成：", "To: "), head(&to, 300))
            } else {
                String::new()
            },
        ],
        "Write" => vec![format!("{}{main}", tx("写文件：", "Write: "))],
        "WebFetch" => vec![format!("{}{main}", tx("打开网页：", "Fetch: "))],
        _ if !main.is_empty() => vec![format!("{}：{main}", py::py_str(tool))],
        _ => {
            let rest = py::dumps(&Value::Object(inp.clone()), false);
            vec![
                py::py_str(tool),
                if rest != "{}" {
                    head(&rest, 400).to_string()
                } else {
                    String::new()
                },
            ]
        }
    };
    let joined = lines
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    head(&joined, 1200).to_string()
}

/// "The one question with one answer a phone can give, or None." (7000) (the question, its options)
pub fn phone_question(inp: &Value) -> Option<(String, Vec<String>)> {
    let Value::Array(qs) = at(inp.as_object()?, "questions") else {
        return None;
    };
    if qs.len() != 1 {
        return None;
    }
    let q = qs[0].as_object()?;
    if has(q, "multiSelect") {
        return None;
    }
    let opts: Vec<String> = list_of(at(q, "options"))
        .iter()
        .filter_map(Value::as_object)
        .map(|o| py::text(at(o, "label")))
        .collect();
    ((2..=9).contains(&opts.len()) && opts.iter().all(|o| !o.is_empty()))
        .then(|| (py::text(at(q, "question")), opts))
}

/// "Whether keys typed for a phone would reach this session's prompt: Claude Code itself says it waits, the pane is
/// the one its process runs in now, the prompt on record began with this wait and is the only one open, and a Zellij
/// pane has a client (the deck's plugin types through one)." (7009)
pub fn phone_keys_reach(s: &Obj, groups: &Obj) -> bool {
    let (ask, loc) = (obj_of(at(s, "asking")), obj_of(at(s, "loc")));
    text_at(s, "kind") == "claude"
        && at(s, "cc_status") == "waiting"
        && has(s, "loc_live")
        && !ask.is_empty()
        && !has(ask, "many")
        && py::num0(at(ask, "at")) >= py::num0(at(s, "cc_since")) - 5.0
        && (at(loc, "mux") != "zellij"
            || at(loc, "session")
                .as_str()
                .and_then(|g| groups.get(g))
                .is_some_and(|g| has(obj_of(g), "clients")))
}

/// `-(x or 0)` as a key to sort by: a larger number first.
pub(super) fn larger_first(a: &Value, b: &Value) -> Ordering {
    py::num0(b)
        .partial_cmp(&py::num0(a))
        .unwrap_or(Ordering::Equal)
}

/// "What there is for the person, most pressing first: prompts an agent is stopped at ('urgent': these wait on them),
/// then sessions whose last turn's words they have not read ('attention': there to read and answer, gone once looked
/// at anywhere)." (7019) PROJECT_OF: a session's project's name, or ''.
pub fn phone_items(
    sessions: &[Value],
    project_of: &dyn Fn(&Obj) -> String,
    groups: &Obj,
) -> Vec<Obj> {
    let mut out = Vec::new();
    for s in sessions.iter().filter_map(Value::as_object) {
        if has(s, "hidden") || has(s, "unknown") || over(s) {
            continue;
        }
        let who = py::py_str(py::or_ref(at(s, "title"), at(s, "name")));
        let named = if has(s, "title") {
            py::py_str(at(s, "name"))
        } else {
            String::new()
        };
        let meta = [project_of(s), named]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let ask = obj_of(at(s, "asking"));
        let (key, mut item);
        if at_menu(s) {
            let here = phone_keys_reach(s, groups);
            let tool = py::or(py::or_ref(at(ask, "tool"), at(s, "tool")), "");
            let inp = py::or(at(ask, "input"), json!({}));
            let asked = tool.as_str().is_some_and(|t| ASKS.contains(&t));
            // (the id names this very prompt: its tool call, and what it is for)
            let call = py::or_ref(py::or_ref(at(ask, "use"), at(ask, "at")), at(s, "since"));
            key = format!(
                "{}|menu|{}|{}|{}",
                py::py_str(at(s, "id")),
                py::py_str(call),
                py::py_str(&tool),
                py::dumps(&py::sort_keys(&inp), false)
            );
            let q = if text_at(s, "kind") == "claude" && tool == "AskUserQuestion" {
                phone_question(&inp)
            } else {
                None
            };
            if let Some((question, options)) = q {
                let actions: Vec<Value> = if here {
                    options
                        .iter()
                        .enumerate()
                        .map(|(n, o)| json!({"id": format!("o{}", n + 1), "label": o}))
                        .collect()
                } else {
                    vec![]
                };
                item = obj(json!({
                    "kind": "question",
                    "title": tx(&format!("{who} 问你"), &format!("{who} asks you")),
                    "body": question,
                    "actions": actions,
                }));
            } else if text_at(s, "kind") == "claude" && has(ask, "tool") && !asked {
                let actions = if here {
                    json!([{"id": "allow", "label": tx("允许", "Allow"), "style": "primary"},
                           {"id": "deny", "label": tx("拒绝", "Deny"), "style": "danger"}])
                } else {
                    json!([])
                };
                item = obj(json!({
                    "kind": "permission",
                    "title": tx(&format!("{who} 要你确认"), &format!("{who} needs your OK")),
                    "body": phone_said(&tool, &inp),
                    "actions": actions,
                }));
            } else {
                let inp_o = obj_of(&inp);
                let mut body = if tool == "ExitPlanMode" {
                    head(&py::text(at(inp_o, "plan")), 600).to_string()
                } else if tool == "AskUserQuestion" {
                    list_of(at(inp_o, "questions"))
                        .iter()
                        .filter_map(Value::as_object)
                        .map(|q| py::text(at(q, "question")))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    String::new()
                };
                // (one whose answer is not typed from here, Codex's: still what it is for)
                if body.is_empty() && has(ask, "tool") && !asked {
                    body = phone_said(&tool, &inp);
                }
                let body = if body.is_empty() {
                    py::or_ref(at(s, "waiting_for"), &tool).clone()
                } else {
                    Value::String(body)
                };
                item = obj(json!({
                    "kind": "menu",
                    "title": tx(&format!("{who} 停在一个提示上"), &format!("{who} is stopped at a prompt")),
                    "body": body,
                    "actions": [],
                }));
            }
            item.insert("level".into(), "urgent".into());
            let at_ = py::or_ref(py::or_ref(at(ask, "at"), at(s, "since")), at(s, "at"));
            item.insert("at".into(), at_.clone());
        } else if has(s, "unseen") && !has(s, "parent_id") {
            key = format!(
                "{}|reply|{}",
                py::py_str(at(s, "id")),
                py::py_str(at(s, "replied"))
            );
            let name = py::py_str(at(s, "name"));
            let acts = json!([
                {"id": "reply", "label": tx("回复", "Reply"),
                 "text": {"placeholder": tx(&format!("对 {name} 说…"), &format!("Say to {name}…"))}},
                {"id": "done", "label": tx("已读", "Read")},
            ]);
            let said = py::or_ref(
                py::or_ref(at(s, "needs_you"), at(s, "summary")),
                at(s, "said"),
            );
            item = obj(json!({
                "kind": "reply",
                "title": tx(&format!("{who} 回复了"), &format!("{who} has replied")),
                "body": one_line(said, 300),
                "actions": acts,
                "level": "attention",
                "at": py::or_ref(at(s, "replied"), at(s, "at")),
            }));
        } else {
            continue;
        }
        let digest: String = Sha1::digest(key.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        item.insert("id".into(), digest[..16].into());
        item.insert("meta".into(), meta.into());
        item.insert("session".into(), at(s, "id").clone());
        let open = py::url_quote(&py::py_str(at(s, "id")), "");
        item.insert("open_url".into(), format!("/#/s/{open}").into());
        out.push(item);
    }
    out.sort_by(|a, b| {
        let first = |i: &Obj| at(i, "level") != "urgent";
        first(a)
            .cmp(&first(b))
            .then_with(|| larger_first(at(a, "at"), at(b, "at")))
    });
    out
}

/// What the phone's first screen counts: what waits on the person, new replies, sessions at work. (7066; no docstring.)
pub fn phone_summary(sessions: &[Value], items: &[Obj]) -> Obj {
    let live: Vec<&Obj> = sessions
        .iter()
        .filter_map(Value::as_object)
        .filter(|s| !(has(s, "hidden") || has(s, "unknown") || over(s)))
        .collect();
    let working = live
        .iter()
        .filter(|s| at(s, "state") == "working" || busy_back(s))
        .count();
    let n = items.iter().filter(|i| at(i, "level") == "urgent").count();
    let new = items.len() - n;
    let mut parts: Vec<String> = Vec::new();
    if n > 0 {
        parts.push(tx(&format!("{n} 件事在等你"), &format!("{n} waiting for you")).to_string());
    }
    if new > 0 {
        let y = if new > 1 { "ies" } else { "y" };
        parts.push(tx(&format!("{new} 条新回复"), &format!("{new} new repl{y}")).to_string());
    }
    if working > 0 {
        parts.push(
            tx(
                &format!("{working} 个会话在工作"),
                &format!("{working} working"),
            )
            .to_string(),
        );
    }
    let headline = if parts.is_empty() {
        tx("没有会话在工作", "Nothing is working").to_string()
    } else {
        parts.join(" · ")
    };
    obj(json!({
        "status": if n > 0 { "attention" } else { "ok" },
        "headline": headline,
        "metrics": [
            {"label": tx("等你", "Waiting"), "value": n.to_string()},
            {"label": tx("工作中", "Working"), "value": working.to_string()},
            {"label": tx("会话", "Sessions"), "value": live.len().to_string()},
        ],
        "needs_me": n,
    }))
}

/// (for answering only, not shown)
pub const PHONE_HIDDEN: [&str; 2] = ["kind", "session"];

fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}
