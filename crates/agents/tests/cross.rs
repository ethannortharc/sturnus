//! agents across the two programs. The argument lists that take an agent's own tools away are the Python's, character
//! for character; and the MCP server an agent's command line starts answers as the Python's does: the Rust one
//! (`sturnus-agent-mcp agent-mcp`) and the Python one (`python3 agents.py mcp`) are driven by the same stand-in client
//! (the one the Python tests' stand-in `claude` has: a line written, its answer read), against the same decks, and
//! what they answer is compared byte for byte.
//!
//! It runs `python3` on reference/agents.py. The decks are the test's own, on 127.0.0.1.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

use common::{deck_for, here, reference, seen, serve, tools};
use serde_json::{Value, json};
use sturnus_agents::py::dumps;
use sturnus_agents::{ClaudeCode, Codex, Job, Runs, Tool};

const ARGV: &str = r#"
import importlib.machinery, importlib.util, json, sys
loader = importlib.machinery.SourceFileLoader('agents', sys.argv[1])
AG = importlib.util.module_from_spec(importlib.util.spec_from_loader('agents', loader))
loader.exec_module(AG)
out = []
for c in json.loads(sys.stdin.read()):
    job = AG.Job('p', [AG.Tool(n, '') for n in c['tools']], model=c['model'], steps=c['steps'])
    out.append([AG.RUNNERS['claude'].argv(job, c['mcp']), AG.RUNNERS['codex'].argv(job, c['mcp'], c['out'])])
print(json.dumps(out, ensure_ascii=False))
"#;

// (the stand-in `claude`'s MCP client: each line written; for each one that asks (a JSON object with an id), the one
// answer line read before the next is written. What else the server wrote, and how it ended, at the end)
const CLIENT: &str = r#"
import json, os, subprocess, sys
cmd, url, tok = json.loads(sys.argv[1]), sys.argv[2], sys.argv[3]
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                     env={**os.environ, 'STURNUS_AGENT_URL': url, 'STURNUS_AGENT_TOKEN': tok})
out = []
for line in json.loads(sys.stdin.read()):
    p.stdin.write(line + '\n'); p.stdin.flush()
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if isinstance(m, dict) and 'id' in m:
        out.append(p.stdout.readline())
p.stdin.close()
rest = p.stdout.read()
p.wait()
print(json.dumps({'answers': out, 'rest': rest, 'code': p.returncode}, ensure_ascii=False))
"#;

fn python(script: &str, args: &[&str], input: &str) -> String {
    let mut p = Command::new("python3")
        .arg("-c")
        .arg(script)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("python3");
    p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success(), "python3 failed");
    String::from_utf8(out.stdout)
        .unwrap()
        .trim_end()
        .to_string()
}

fn agents_py() -> String {
    reference().join("agents.py").to_string_lossy().into_owned()
}

#[test]
fn the_argument_lists_are_the_python_s_to_the_character() {
    let cases = json!([
        {"tools": [], "model": "", "steps": 10, "out": "/w/codex-1-2.txt",
         "mcp": {"command": "/usr/bin/python3", "args": ["/x/agents.py", "mcp"], "env": {"STURNUS_AGENT_URL": "http://127.0.0.1:7788", "STURNUS_AGENT_TOKEN": "abc"}}},
        {"tools": ["matters", "pages"], "model": "opus", "steps": 4, "out": "/工作/out.txt",
         "mcp": {"command": "/用户/bin/sturnus", "args": ["agent-mcp"], "env": {"STURNUS_AGENT_URL": "http://127.0.0.1:1/", "STURNUS_AGENT_TOKEN": "a\"b\\c 一"}}},
        {"tools": ["matters", "matters", "search"], "model": "gpt-5.5", "steps": 0, "out": "o",
         "mcp": {"command": "s", "args": [], "env": {}}},
    ]);
    let py = python(ARGV, &[&agents_py()], &dumps(&cases, false));
    let mut rs = Vec::new();
    for c in cases.as_array().unwrap() {
        let tools: Vec<Tool> = c["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                Tool::new(n.as_str().unwrap(), "", json!({}), &[], |_| {
                    Ok(String::new())
                })
            })
            .collect();
        let job = Job {
            model: c["model"].as_str().unwrap().into(),
            steps: c["steps"].as_i64().unwrap(),
            ..Job::new("p", tools)
        };
        rs.push(json!([
            ClaudeCode.argv(&job, &c["mcp"]),
            Codex.argv(&job, &c["mcp"], c["out"].as_str().unwrap())
        ]));
    }
    assert_eq!(dumps(&Value::Array(rs), false), py);
}

/// What the stand-in client got from the MCP server COMMAND, asking the deck at URL with TOKEN.
fn drive(command: &[&str], url: &str, token: &str, lines: &[String]) -> Value {
    let got = python(
        CLIENT,
        &[&dumps(&json!(command), false), url, token],
        &dumps(&json!(lines), false),
    );
    serde_json::from_str(&got).unwrap()
}

fn rust_server() -> Vec<&'static str> {
    here().to_vec()
}

fn python_server() -> Vec<String> {
    vec!["python3".into(), agents_py(), "mcp".into()]
}

/// The same lines given to both servers, each with a job of its own on the deck RUNS answers for: what they answered.
fn both(
    runs: &Arc<Runs>,
    job: &Job,
    url: &str,
    token: Option<&str>,
    lines: &[String],
) -> (Value, Value) {
    let py_cmd = python_server();
    let mut got = Vec::new();
    for cmd in [rust_server(), py_cmd.iter().map(String::as_str).collect()] {
        let tok = runs.open(job).unwrap();
        got.push(drive(&cmd, url, token.unwrap_or(&tok), lines));
        runs.close(&tok);
    }
    (got.remove(0), got.remove(0))
}

fn line(v: Value) -> String {
    dumps(&v, false)
}

#[test]
fn the_mcp_server_answers_as_the_python_s_does() {
    let runs = Arc::new(Runs::default());
    let seen = seen();
    let mut ts = tools(&seen);
    ts.push(Tool::new("long", "a long answer", json!({}), &[], |_| {
        Ok("一".repeat(13000))
    }));
    let job = Job {
        steps: 6,
        ..Job::new("p", ts)
    };
    let deck = deck_for(runs.clone());
    let lines: Vec<String> = vec![
        line(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}})),
        line(json!({"jsonrpc": "2.0", "id": 2, "method": "initialize"})),
        line(json!({"jsonrpc": "2.0", "id": 3, "method": "initialize", "params": {"protocolVersion": 7}})),
        line(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
        "not json".into(),
        "[1, 2]".into(),
        "".into(),
        line(json!({"jsonrpc": "2.0", "id": null, "method": "ping"})),
        line(json!({"jsonrpc": "2.0", "id": 1.5, "method": "ping"})),
        format!("  {}  \r", line(json!({"jsonrpc": "2.0", "id": "\u{fc}-1", "method": "ping"}))),
        line(json!({"jsonrpc": "2.0", "id": "server-discover-probe-1", "method": "server/discover"})),
        line(json!({"jsonrpc": "2.0", "id": 4})),
        line(json!({"jsonrpc": "2.0", "id": 5, "method": 5})),
        line(json!({"jsonrpc": "2.0", "id": 6, "method": "tools/list", "params": [1]})),
        line(json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "pages", "arguments": {"id": "m-1 \u{4e00}"}}})),
        "{\"jsonrpc\": \"2.0\", \"id\": 8, \"method\": \"tools/call\", \"params\": {\"name\": \"pages\", \"arguments\": {\"id\": \"\\u4e8c\\n\"}}}".into(),
        line(json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "pages", "arguments": "x"}})),
        line(json!({"jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": {"name": "shell", "arguments": {"cmd": "ls"}}})),
        line(json!({"jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": {"name": 5}})),
        line(json!({"jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": {"name": "broken"}})),
        line(json!({"jsonrpc": "2.0", "id": 13, "method": "tools/call", "params": {"name": "long"}})),
        line(json!({"jsonrpc": "2.0", "id": 14, "method": "tools/call", "params": {"name": "matters"}})),
        line(json!({"jsonrpc": "2.0", "id": 15, "method": "tools/call", "params": {"name": "matters"}})),
        line(json!({"jsonrpc": "2.0", "id": 16, "method": "tools/call", "params": {"name": "matters"}})),
    ];
    let (rs, py) = both(&runs, &job, &deck.url(), None, &lines);
    assert_eq!(rs, py);
    assert_eq!(rs["answers"].as_array().unwrap().len(), 20);
    assert_eq!(rs["code"], 0);
    let text = |i: usize| -> Value {
        serde_json::from_str::<Value>(rs["answers"][i].as_str().unwrap()).unwrap()["result"]
            ["content"][0]["text"]
            .clone()
    };
    assert_eq!(text(16), "一".repeat(12000)); // (an answer is cut where the Python cuts it)
    assert!(text(18).as_str().unwrap().starts_with("no more calls"));
    // (both servers asked the deck for the same calls)
    let seen = seen.lock().unwrap();
    let half = seen.len() / 2;
    assert_eq!(seen[..half], seen[half..]);
}

#[test]
fn a_deck_that_does_not_answer_as_asked_is_said_the_same() {
    let runs = Arc::new(Runs::default());
    let job = Job::new("p", tools(&seen()));
    let lines: Vec<String> = vec![
        line(
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
        ),
        line(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})),
        line(
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "matters", "arguments": {}}}),
        ),
    ];
    let deck = deck_for(runs.clone());
    let gone = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}")
    };
    let html = serve(|_| (200, b"<html>no</html>".to_vec()));
    let list = serve(|_| (200, b"[1]".to_vec()));
    let broken = serve(|_| (500, b"{}".to_vec()));
    let odd = serve(|r| {
        let out = if r.path.ends_with("/tools") {
            json!({"ok": true, "tools": "not a list"})
        } else {
            json!({"ok": 1, "text": {"a": [1, 2.5, null, true]}})
        };
        (200, dumps(&out, true).into_bytes())
    });
    let empty = serve(|r| {
        let out = if r.path.ends_with("/tools") {
            json!({"ok": true, "tools": []})
        } else {
            json!({"ok": false})
        };
        (200, dumps(&out, true).into_bytes())
    });
    let cases: Vec<(String, Option<&str>, &str)> = vec![
        (deck.url(), Some("nope"), "HTTPError"), // (a token that is no job's: refused)
        (format!("{}/", deck.url()), None, ""),  // (an address that ends in a slash)
        (gone, None, "URLError"),
        (html.url(), None, "JSONDecodeError"),
        (list.url(), None, "AttributeError"),
        (broken.url(), None, "HTTPError"),
        (odd.url(), None, ""),
        (empty.url(), None, ""),
        (String::new(), None, "ValueError"), // (no address at all: STURNUS_AGENT_URL unset)
    ];
    for (url, token, kind) in cases {
        let (rs, py) = both(&runs, &job, &url, token, &lines);
        assert_eq!(rs, py, "{url}");
        let call: Value = serde_json::from_str(rs["answers"][2].as_str().unwrap()).unwrap();
        if !kind.is_empty() {
            assert_eq!(
                call["result"]["content"][0]["text"],
                format!("the deck did not answer: {kind}"),
                "{url}"
            );
        }
    }
}
