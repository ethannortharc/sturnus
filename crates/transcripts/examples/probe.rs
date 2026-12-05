//! The Rust side of the differential test (`crates/transcripts/tests/differ.py`): reads {lang, calls: [{f, a}]} as
//! JSON on stdin and answers each call as JSON, in order. Bytes travel as text of one character per byte (Latin-1).
//! What the functions ask of amail is given as amail does it (amail is another piece's port: its logic here).

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::Read;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::Lang;
use sturnus_transcripts::*;

fn bytes(v: &Value) -> Vec<u8> {
    v.as_str()
        .unwrap_or("")
        .chars()
        .map(|c| c as u32 as u8)
        .collect()
}

fn latin1(b: &[u8]) -> Value {
    Value::from(b.iter().map(|c| *c as char).collect::<String>())
}

fn obj(v: &Value) -> Obj {
    v.as_object().cloned().unwrap_or_default()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn opt(v: Option<String>) -> Value {
    v.map_or(Value::Null, Value::from)
}

/// amail's `codex_sub_thread`.
fn codex_sub_thread(session: &str, transcript: &str) -> bool {
    let re = Regex::new(r"-([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.jsonl$")
        .unwrap();
    let Some(m) = re.captures(transcript.rsplit('/').next().unwrap_or("")) else {
        return false;
    };
    if session.is_empty() || &m[1] == session {
        return false;
    }
    let Some(meta) = std::fs::read_to_string(transcript)
        .ok()
        .and_then(|t| loads(t.lines().next().unwrap_or("")))
        .and_then(|d| {
            d.as_object()
                .map(|d| d.get("payload").cloned().unwrap_or(Value::Null))
        })
    else {
        return true;
    };
    let src = &meta["source"];
    truthy(&meta["parent_thread_id"])
        || matches!(
            meta["thread_source"].as_str(),
            Some("subagent" | "guardian_review")
        )
        || src.as_object().is_some_and(|s| s.contains_key("subagent"))
}

/// amail's `own_entry`.
fn own_entry(e: &str) -> bool {
    !e.starts_with("sdk")
}

fn known(v: &Value) -> HashSet<(String, String)> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| (s(&p[0]).to_owned(), s(&p[1]).to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// A KEEP that notes what it was given (the name, and a digest of the bytes as Python's sha1 gives it), and
/// answers as told: yes, no, or an error.
fn keeper<'a>(
    how: &'a str,
    kept: &'a RefCell<Vec<Value>>,
) -> impl Fn(&str, &[u8]) -> std::io::Result<bool> + 'a {
    move |name: &str, b: &[u8]| {
        kept.borrow_mut()
            .push(json!([name, b.len(), latin1(&b[..b.len().min(16)])]));
        match how {
            "yes" => Ok(true),
            "no" => Ok(false),
            _ => Err(std::io::Error::other("full")),
        }
    }
}

fn call(c: &Value) -> Value {
    let a = &c["a"];
    let sub_thread = &codex_sub_thread;
    match s(&c["f"]) {
        "agent_model" => agent_model(s(&a["kind"])).into(),
        "first_time" => first_time(s(&a["path"])).map_or(Value::Null, Value::from),
        "began_in" => opt(began_in(s(&a["path"]))),
        "sub_end" => sub_end(s(&a["path"])).into(),
        "subagents_of" => subagents_of(&obj(&a["s"]), sub_thread)
            .into_iter()
            .map(Value::Object)
            .collect(),
        "codex_others_file" => codex_others_file(&obj(&a["s"]), sub_thread).into(),
        "transcript_of" => opt(transcript_of(&obj(&a["s"]), sub_thread)),
        "transcript_cwd" => transcript_cwd(a["path"].as_str()).unwrap_or(Value::Null),
        "codex_meta" => Value::Object(codex_meta(s(&a["path"]))),
        "codex_sub" => codex_sub(&obj(&a["meta"]))
            .map_or(Value::Null, |x| json!({"parent": x.parent, "role": x.role})),
        "codex_fileless" => {
            let file = a["file"].as_str().map(str::to_owned);
            codex_fileless(&obj(&a["s"]), &|_| file.clone()).into()
        }
        "codex_family" => {
            let mut rows: Vec<Obj> = a["rows"].as_array().unwrap().iter().map(obj).collect();
            let metas = obj(&a["metas"]);
            let subs = codex_family(&mut rows, &|r: &Obj| obj(&metas[s(&r["name"])]));
            json!({"rows": rows, "subs": subs})
        }
        "codex_run_elsewhere" => {
            let ps: Vec<Obj> = a["ps"].as_array().unwrap().iter().map(obj).collect();
            codex_run_elsewhere(&obj(&a["s"]), &obj(&a["t"]), &ps).into()
        }
        "codex_launch_thread" => {
            codex_launch_thread(a["start"].as_f64().unwrap(), a["cwd"].as_str())
                .map_or(Value::Null, |(f, t)| json!([f, t]))
        }
        "codex_asked" => {
            let args: Vec<String> = a["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| s(x).to_owned())
                .collect();
            opt(codex_asked(&args))
        }
        "cursor_chat" => {
            let files: Vec<String> = a["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| s(x).to_owned())
                .collect();
            opt(cursor_chat(a["pid"].as_i64().unwrap(), &|_| files.clone()))
        }
        "cursor_message" => Value::Object(cursor_message(&obj(&a["d"]))),
        "cursor_lines" => {
            let lines: Vec<String> = a["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| s(x).to_owned())
                .collect();
            cursor_lines(&lines).into()
        }
        "cursor_messages" => cursor_messages(s(&a["path"]))
            .into_iter()
            .map(Value::Object)
            .collect(),
        "last_said" => opt(last_said(a["path"].as_str(), &a["at"])),
        "lines_of" => lines_of(s(&a["path"]), a["size"].as_u64().unwrap() as usize).into(),
        "tail_lines" => tail_lines(
            s(&a["path"]),
            a["size"].as_u64().unwrap() as usize,
            a["furthest"].as_u64().unwrap() as usize,
            a["longest"].as_u64().unwrap() as usize,
        )
        .into(),
        "text_of" => {
            let (t, tools) = text_of(&a["content"]);
            json!([t, tools])
        }
        "pics_of" => pics_of(&a["content"], a["results"].as_bool().unwrap()).into(),
        "answers_of" => opt(answers_of(s(&a["t"]))),
        "line_items" => line_items(&a["d"]).into_iter().map(Value::Object).collect(),
        "pics_out" => {
            let (line, spots) = pics_out(&bytes(&a["line"]), a["base"].as_i64().unwrap());
            json!([
                latin1(&line),
                spots
                    .iter()
                    .map(|(o, l, d)| json!([o, l, latin1(d)]))
                    .collect::<Vec<_>>()
            ])
        }
        "pic_kind" => {
            pic_kind(&bytes(&a["head"])).map_or(Value::Null, |(k, w, h)| json!([k, w, h]))
        }
        "pic_seen" => {
            let kept = RefCell::new(vec![]);
            let keep = keeper(s(&a["keep"]), &kept);
            let spot = (
                a["spot"][0].as_i64().unwrap(),
                a["spot"][1].as_i64().unwrap(),
                bytes(&a["spot"][2]),
            );
            let k: Option<&Keep> = if a["keep"].is_null() {
                None
            } else {
                Some(&keep)
            };
            let pic = pic_seen(&spot, s(&a["path"]), k).map_or(Value::Null, Value::Object);
            let kept = kept.borrow().clone();
            json!({"pic": pic, "kept": kept})
        }
        "said_of" => {
            let kept = RefCell::new(vec![]);
            let keep = keeper(s(&a["keep"]), &kept);
            let k: Option<&Keep> = if a["keep"].is_null() {
                None
            } else {
                Some(&keep)
            };
            let items: Vec<Value> = said_of(
                &bytes(&a["data"]),
                s(&a["path"]),
                a["at"].as_i64().unwrap(),
                k,
            )
            .into_iter()
            .map(Value::Object)
            .collect();
            let kept = kept.borrow().clone();
            json!({"items": items, "kept": kept})
        }
        "transcript_items" => transcript_items(s(&a["path"]), a["limit"].as_i64().unwrap())
            .into_iter()
            .map(Value::Object)
            .collect(),
        "items_of" => {
            let lines: Vec<String> = a["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| s(x).to_owned())
                .collect();
            items_of(&lines)
                .into_iter()
                .map(|(w, t)| json!([w, t]))
                .collect()
        }
        "recent" => recent(s(&a["path"]), a["budget"].as_u64().unwrap() as usize).into(),
        "opening" => opening(s(&a["path"]), a["budget"].as_u64().unwrap() as usize).into(),
        "conv_title" => conv_title(s(&a["path"])).into(),
        "first_ask" => first_ask(s(&a["path"])).into(),
        "claude_head" => claude_head(s(&a["path"]))
            .map_or(json!({"error": "OSError"}), |(e, f, b)| json!([e, f, b])),
        "claude_run" => claude_run(s(&a["path"]), &own_entry).into(),
        "claude_convs" => claude_convs(&known(&a["known"]))
            .into_iter()
            .map(Value::Object)
            .collect(),
        "codex_convs" => codex_convs(&known(&a["known"])).map_or(json!({"error": "raised"}), |v| {
            v.into_iter().map(Value::Object).collect()
        }),
        "conv_meta" => Value::Object(conv_meta(s(&a["path"]), s(&a["kind"]))),
        "conv_model" => Value::Object(conv_model(s(&a["path"]), s(&a["kind"]))),
        "stamp" => stamp(&a["ts"]).map_or(Value::Null, Value::from),
        "dumps" => dumps(&a["v"]).into(),
        "py_str" => py_str(&a["v"]).into(),
        f => panic!("no such function: {f}"),
    }
}

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("calls on stdin");
    let req: Value = serde_json::from_str(&input).expect("calls as JSON");
    let lang = if req["lang"] == "en" {
        Some(Lang::En)
    } else {
        Some(Lang::Zh)
    };
    // (a call may name another home folder: the agents' files are read under it for that call)
    let one = |c: &Value| match c["home"].as_str() {
        Some(home) => with_home(std::path::Path::new(home), || call(c)),
        None => call(c),
    };
    let out: Vec<Value> = sturnus_base::with_lang(lang, || {
        req["calls"]
            .as_array()
            .expect("a list of calls")
            .iter()
            .map(one)
            .collect()
    });
    println!("{}", serde_json::to_string(&out).expect("JSON"));
}
