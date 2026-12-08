//! The agents a piece of work is handed to (agents.py): a job's tools and no others, by MCP to an agent's command line or
//! as functions to a model driven here; the agents' own tools always off. No real agent or model is started: a stand-in
//! `claude` that speaks MCP as Claude Code does, and a stand-in model address.
//!
//!     cargo test -p sturnus-agents --test test_agents
//!
//! (Ported from tests/test_agents.py, test for test, with their names and comments. Where the Python puts the stand-in
//! first on the process's PATH, this gives the job's command line that PATH (env_more): the PATH of the environment it
//! is started with is where its program is looked for, in both. The tool that fails divides by zero: in Python that is
//! a ZeroDivisionError, in Rust a panic.)

mod common;

use std::sync::{Arc, Mutex};

use common::{deck_for, here, seen, serve, tools};
use serde_json::{Map, Value, json};
use sturnus_agents::py::dumps;
use sturnus_agents::{ClaudeCode, Codex, Job, Runs, run};

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

// (Claude Code as the bot's runner meets it: the arguments it is given, then an MCP client of the server named in them,
// which lists the tools, calls two, and answers with what it was told. Anything it was not given, it reports)
const STANDIN_CLAUDE: &str = r#"#!/usr/bin/env python3
import json, subprocess, sys
a = sys.argv[1:]
cfg = json.loads(a[a.index('--mcp-config') + 1])['mcpServers']['sturnus']
ok = ('--strict-mcp-config' in a and a[a.index('--setting-sources') + 1] == '' and '--tools=' in a
      and all(x.startswith('mcp__sturnus__') for x in a[a.index('--allowedTools') + 1].split(',')))
prompt = sys.stdin.read()
p = subprocess.Popen([cfg['command'], *cfg['args']], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={**__import__('os').environ, **cfg['env']})
def ask(i, method, params=None):
    p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': i, 'method': method, 'params': params or {}}) + '\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())
ask(0, 'initialize', {'protocolVersion': '2025-11-25'})
p.stdin.write(json.dumps({'jsonrpc': '2.0', 'method': 'notifications/initialized'}) + '\n'); p.stdin.flush()
names = [t['name'] for t in ask(1, 'tools/list')['result']['tools']]
got = ask(2, 'tools/call', {'name': 'matters', 'arguments': {}})['result']
nope = ask(3, 'tools/call', {'name': 'shell', 'arguments': {'cmd': 'ls'}})['result']
p.stdin.close(); p.wait()
for e in [{'type': 'system', 'subtype': 'init', 'tools': ['mcp__sturnus__' + n for n in names]},
          {'type': 'assistant', 'message': {'content': [{'type': 'tool_use', 'name': 'mcp__sturnus__matters', 'input': {}}]}},
          {'type': 'result', 'subtype': 'success', 'result': json.dumps({'ok': ok, 'names': names, 'got': got['content'][0]['text'], 'nope': nope['isError'], 'asked': prompt})}]:
    print(json.dumps(e, ensure_ascii=False))
"#;

mod jobs {
    use super::*;

    #[test]
    fn test_a_token_is_for_its_jobs_tools_alone_and_runs_out() {
        let (runs, seen) = (Runs::default(), seen());
        let tok = runs
            .open(&Job {
                steps: 2,
                ..Job::new("p", tools(&seen)[..2].to_vec())
            })
            .unwrap();
        assert_eq!(
            runs.tools(&tok)
                .unwrap()
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            ["matters", "pages"]
        );
        assert!(runs.tools("nope").is_none());
        assert_eq!(
            runs.call(&tok, &json!("broken"), &json!({})),
            (false, "no tool 'broken' here".to_string())
        );
        assert_eq!(
            runs.call(&tok, &json!("pages"), &json!({"id": "m-1"})),
            (true, "file:dist/index.html for m-1".to_string())
        );
        assert_eq!(
            runs.call(&tok, &json!("matters"), &json!("not args")),
            (true, "m-1 | touhu | 一壶千年".to_string())
        );
        assert!(!runs.call(&tok, &json!("matters"), &json!({})).0); // (its most calls made)
        let steps = runs.close(&tok);
        assert_eq!(
            steps
                .iter()
                .map(|s| (s.tool.as_str(), Value::Object(s.args.clone())))
                .collect::<Vec<_>>(),
            [("pages", json!({"id": "m-1"})), ("matters", json!({}))]
        );
        assert!(runs.tools(&tok).is_none()); // (over: the token is good for nothing)
    }

    #[test]
    fn test_a_tool_that_fails_says_so() {
        let runs = Runs::default();
        let tok = runs.open(&Job::new("p", tools(&seen()))).unwrap();
        let (ok, text) = runs.call(&tok, &json!("broken"), &json!({}));
        assert!(ok);
        assert!(
            text.starts_with("failed: panic: attempt to divide by zero"),
            "{text}"
        );
    }

    // (not in the Python's tests: there the name is the exception's own class. Here a tool says which, or it is told
    // from the error)
    #[test]
    fn a_tool_s_failure_is_named_as_the_python_would_name_it() {
        use sturnus_agents::Tool;
        let tool = |name: &str, run: fn() -> anyhow::Result<String>| {
            Tool::new(name, "", json!({}), &[], move |_: &Map<String, Value>| {
                run()
            })
        };
        let runs = Runs::default();
        let tok = runs
            .open(&Job::new(
                "p",
                vec![
                    tool("said", || {
                        Err(sturnus_base::py::raise(
                            "OperationalError",
                            "database is locked",
                        ))
                    }),
                    tool("system", || Ok(std::fs::read_to_string("/nowhere/at/all")?)),
                    tool("json", || {
                        Ok(serde_json::from_str::<Value>("{")?.to_string())
                    }),
                    tool("other", || Err(anyhow::anyhow!("words of its own"))),
                    tool("long", || {
                        Err(sturnus_base::py::raise("ValueError", "x".repeat(400)))
                    }),
                ],
            ))
            .unwrap();
        let call = |name: &str| runs.call(&tok, &json!(name), &json!({}));
        assert_eq!(
            call("said"),
            (
                true,
                "failed: OperationalError: database is locked".to_string()
            )
        );
        assert_eq!(
            call("system"),
            (
                true,
                "failed: FileNotFoundError: [Errno 2] No such file or directory".to_string()
            )
        );
        assert!(
            call("json").1.starts_with("failed: JSONDecodeError: "),
            "{:?}",
            call("json")
        );
        assert_eq!(
            call("other"),
            (true, "failed: Exception: words of its own".to_string())
        );
        // (cut at 300 characters, as the Python cuts it)
        assert_eq!(
            call("long").1,
            format!("failed: ValueError: {}", "x".repeat(280))
        );
    }

    #[test]
    fn test_the_agents_own_tools_are_off() {
        let job = Job {
            model: "sonnet".into(),
            steps: 4,
            ..Job::new("p", tools(&seen()))
        };
        let mcp = json!({"command": "/usr/bin/python3", "args": ["agents.py", "mcp"], "env": {"STURNUS_AGENT_URL": "http://127.0.0.1:1", "STURNUS_AGENT_TOKEN": "t"}});
        let a = ClaudeCode.argv(&job, &mcp);
        let after = |a: &[String], k: &str| a[a.iter().position(|x| x == k).unwrap() + 1].clone();
        assert!(a.contains(&"--tools=".to_string()));
        assert_eq!(after(&a, "--setting-sources"), "");
        assert!(a.contains(&"--strict-mcp-config".to_string()));
        assert_eq!(
            after(&a, "--allowedTools"),
            "mcp__sturnus__matters,mcp__sturnus__pages,mcp__sturnus__broken"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&after(&a, "--mcp-config")).unwrap(),
            json!({"mcpServers": {"sturnus": mcp}})
        );
        let c = Codex.argv(&job, &mcp, "/tmp/out");
        let from = c.iter().position(|x| x == "--disable").unwrap();
        for f in Codex::OFF {
            assert!(c[from..].contains(&f.to_string()), "{f}");
        }
        assert!(c.contains(&"--ignore-user-config".to_string()));
        assert!(c.contains(&"--ignore-rules".to_string()));
        assert!(c.contains(&"mcp_servers.sturnus.env={STURNUS_AGENT_URL = \"http://127.0.0.1:1\", STURNUS_AGENT_TOKEN = \"t\"}".to_string()));
        assert_eq!(c.last().unwrap(), "-"); // (the prompt on its input, not among its arguments)
    }

    #[test]
    fn test_an_answer_is_not_taken_from_one_that_used_its_own_tools() {
        let line = |e: Value| dumps(&e, true);
        let good = [
            line(
                json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "mcp__sturnus__matters"}]}}),
            ),
            line(json!({"type": "result", "result": "{\"kind\": \"idea\"}"})),
        ];
        assert_eq!(
            ClaudeCode::result(&good),
            ("{\"kind\": \"idea\"}".to_string(), None)
        );
        let bad = [
            line(
                json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash"}]}}),
            ),
            line(json!({"type": "result", "result": "x"})),
        ];
        assert_eq!(
            ClaudeCode::result(&bad),
            ("x".to_string(), Some("Bash".to_string()))
        );
        assert_eq!(
            Codex::strayed(&[
                line(json!({"item": {"type": "mcp_tool_call", "server": "sturnus"}})),
                line(json!({"item": {"type": "agent_message"}})),
                "not json".into()
            ]),
            None
        );
        assert_eq!(
            Codex::strayed(&[line(
                json!({"item": {"type": "command_execution", "command": "cat x"}})
            )]),
            Some("command_execution".into())
        );
        assert_eq!(
            Codex::strayed(&[line(
                json!({"item": {"type": "mcp_tool_call", "server": "github"}})
            )]),
            Some("mcp:github".into())
        );
    }
}

mod mcp {
    use super::*;

    #[test]
    fn test_the_mcp_server_hands_over_the_jobs_tools_and_each_call() {
        let (runs, seen) = (Arc::new(Runs::default()), seen());
        let tok = runs
            .open(&Job::new("p", tools(&seen)[..2].to_vec()))
            .unwrap();
        let srv = deck_for(runs.clone());
        let url = srv.url();
        let msgs = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!("not json"),
            json!({"jsonrpc": "2.0", "id": "server-discover-probe-1", "method": "server/discover"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "pages", "arguments": {"id": "m-1"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}),
        ];
        let input = msgs
            .iter()
            .map(|m| match m {
                Value::String(s) => s.clone(),
                m => dumps(m, true),
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let mut out = Vec::new();
        sturnus_agents::mcp_serve(&url, &tok, input.as_bytes(), &mut out).unwrap();
        let got: std::collections::HashMap<String, Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| {
                let r: Value = serde_json::from_str(l).unwrap();
                (r["id"].to_string(), r)
            })
            .collect();
        assert_eq!(got["1"]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(got["\"server-discover-probe-1\""]["error"]["code"], -32601);
        assert_eq!(
            got["2"]["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].clone())
                .collect::<Vec<_>>(),
            [json!("matters"), json!("pages")]
        );
        assert_eq!(
            got["2"]["result"]["tools"][1]["inputSchema"],
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "additionalProperties": false, "required": ["id"]})
        );
        assert_eq!(
            got["3"]["result"],
            json!({"content": [{"type": "text", "text": "file:dist/index.html for m-1"}], "isError": false})
        );
        assert_eq!(got["4"]["result"], json!({}));
        assert_eq!(
            *seen.lock().unwrap(),
            [("pages".to_string(), obj(json!({"id": "m-1"})))]
        );
        // (with a token that is no job's, nothing is listed and every call is refused)
        let mut out = Vec::new();
        let one = dumps(
            &json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "matters"}}),
            true,
        ) + "\n";
        sturnus_agents::mcp_serve(&url, "nope", one.as_bytes(), &mut out).unwrap();
        let r: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn test_claude_code_is_given_the_tools_by_mcp_and_nothing_else() {
        let bin = tempfile::Builder::new()
            .prefix("sturnus-standin-")
            .tempdir()
            .unwrap();
        let claude = bin.path().join("claude");
        std::fs::write(&claude, STANDIN_CLAUDE).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let (runs, seen) = (Arc::new(Runs::default()), seen());
        let srv = deck_for(runs.clone());
        let cwd = tempfile::Builder::new()
            .prefix("sturnus-cwd-")
            .tempdir()
            .unwrap();
        let (text, steps) = run(
            "claude",
            &Job {
                timeout: 60.0,
                ..Job::new("find the game", tools(&seen)[..2].to_vec())
            },
            &runs,
            &srv.url(),
            &here(),
            cwd.path(),
            Some(&[("PATH".to_string(), path)]),
        )
        .unwrap();
        let got: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            got["ok"], true,
            "Claude Code was given its own tools, settings or MCP servers"
        );
        assert_eq!(got["names"], json!(["matters", "pages"]));
        assert_eq!(got["got"], "m-1 | touhu | 一壶千年");
        assert_eq!(got["nope"], true); // (a tool the job does not have: refused)
        assert_eq!(got["asked"], "find the game");
        assert_eq!(
            steps.iter().map(|s| s.tool.as_str()).collect::<Vec<_>>(),
            ["matters"]
        );
        assert!(runs.runs.lock().unwrap().is_empty()); // (the job's token is gone with it)
    }
}

mod model_here {
    use super::*;

    #[test]
    fn test_a_model_behind_an_address_is_driven_with_the_tools_as_functions() {
        let asked: Arc<Mutex<Vec<(String, String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
        let a2 = asked.clone();
        let srv = serve(move |r| {
            let body: Value = serde_json::from_slice(&r.body).unwrap();
            let mut asked = a2.lock().unwrap();
            asked.push((
                r.path.clone(),
                r.header("Authorization").unwrap_or("").to_string(),
                body,
            ));
            let msg = if asked.len() == 1 {
                json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "pages", "arguments": "{\"id\": \"m-1\"}"}}]})
            } else {
                json!({"role": "assistant", "content": "{\"kind\": \"show\"}"})
            };
            (
                200,
                dumps(&json!({"choices": [{"message": msg}]}), true).into_bytes(),
            )
        });
        let (runs, seen) = (Runs::default(), seen());
        let (text, steps) = run(
            "api",
            &Job {
                model: "m".into(),
                key: "k".into(),
                url: format!("{}/v1", srv.url()),
                ..Job::new("p", tools(&seen)[..2].to_vec())
            },
            &runs,
            "",
            &[],
            std::path::Path::new(""),
            None,
        )
        .unwrap();
        assert_eq!(text, "{\"kind\": \"show\"}");
        let asked = asked.lock().unwrap();
        assert_eq!(
            asked[0].2["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["function"]["name"].clone())
                .collect::<Vec<_>>(),
            [json!("matters"), json!("pages")]
        );
        assert_eq!(
            *asked[1].2["messages"].as_array().unwrap().last().unwrap(),
            json!({"role": "tool", "tool_call_id": "c1", "content": "file:dist/index.html for m-1"})
        );
        assert_eq!(
            steps
                .iter()
                .map(|s| (s.tool.as_str(), Value::Object(s.args.clone())))
                .collect::<Vec<_>>(),
            [("pages", json!({"id": "m-1"}))]
        );
        // (and where it was asked, with its key: not in the Python test, said by the Python code)
        assert_eq!(
            (asked[0].0.as_str(), asked[0].1.as_str()),
            ("/v1/chat/completions", "Bearer k")
        );
        assert!(asked[1].2.get("tools").is_some()); // (a call left: the tools still offered)
    }

    /// A model at an address of the test's own that answers with each of ANSWERS in turn (the raw body), and what it
    /// was asked each time.
    fn scripted(answers: Vec<Vec<u8>>) -> (common::Server, Arc<Mutex<Vec<Value>>>) {
        let asked: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let a2 = asked.clone();
        let srv = serve(move |r| {
            let mut asked = a2.lock().unwrap();
            asked.push(serde_json::from_slice(&r.body).unwrap());
            (
                200,
                answers[(asked.len() - 1).min(answers.len() - 1)].clone(),
            )
        });
        (srv, asked)
    }

    fn answer(msg: Value) -> Vec<u8> {
        dumps(&json!({"choices": [{"message": msg}]}), true).into_bytes()
    }

    fn drive(
        srv: &common::Server,
        seen: &common::Seen,
    ) -> anyhow::Result<(String, Vec<sturnus_agents::Step>)> {
        let runs = Runs::default();
        run(
            "api",
            &Job {
                model: "m".into(),
                url: format!("{}/v1", srv.url()),
                ..Job::new("p", tools(seen)[..2].to_vec())
            },
            &runs,
            "",
            &[],
            std::path::Path::new(""),
            None,
        )
    }

    // (fixed in 0.45.1: the Python reads `arguments` only as text, and one a model gave as an object already failed the
    // job (TypeError); an object is taken as it is)
    #[test]
    fn added_arguments_a_model_gives_as_an_object_are_taken_as_they_are() {
        let (srv, asked) = scripted(vec![
            answer(
                json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "pages", "arguments": {"id": "m-1"}}}]}),
            ),
            answer(json!({"role": "assistant", "content": "seen"})),
        ]);
        let seen = seen();
        let (text, steps) = drive(&srv, &seen).unwrap();
        assert_eq!(text, "seen");
        assert_eq!(
            steps
                .iter()
                .map(|s| (s.tool.as_str(), Value::Object(s.args.clone())))
                .collect::<Vec<_>>(),
            [("pages", json!({"id": "m-1"}))]
        );
        let asked = asked.lock().unwrap();
        assert_eq!(
            *asked[1]["messages"].as_array().unwrap().last().unwrap(),
            json!({"role": "tool", "tool_call_id": "c1", "content": "file:dist/index.html for m-1"})
        );
        // (and what is still no text nor object fails the job, as before: a list)
        let (srv, _) = scripted(vec![answer(
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "function": {"name": "pages", "arguments": [1]}}]}),
        )]);
        let e = drive(&srv, &seen).unwrap_err();
        assert_eq!(
            e.to_string(),
            "the JSON object must be str, bytes or bytearray, not list"
        );
    }

    // (fixed in 0.45.1: what a model answers, and the arguments it gives as text, are read as the Python's json.loads
    // reads them: a NaN, an Infinity or a lone surrogate's escape no longer makes the answer unreadable (the job failed)
    // or the arguments nothing (the tool asked with none). A NaN is read as None, a lone surrogate as U+FFFD)
    #[test]
    fn added_what_a_model_answers_is_read_as_json_loads_reads_it() {
        let first = br#"{"choices": [{"message": {"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "pages", "arguments": "{\"id\": \"m-1 \\ud800\", \"n\": NaN}"}}]}}], "usage": {"cost": Infinity}}"#;
        let (srv, _) = scripted(vec![
            first.to_vec(),
            br#"{"choices": [{"message": {"role": "assistant", "content": "seen"}}], "usage": {"cost": NaN}}"#.to_vec(),
        ]);
        let seen = seen();
        let (text, steps) = drive(&srv, &seen).unwrap();
        assert_eq!(text, "seen");
        assert_eq!(
            Value::Object(steps[0].args.clone()),
            json!({"id": "m-1 \u{fffd}", "n": null})
        );
        // (an answer that is no JSON at all is said in json's words, as the Python's JSONDecodeError)
        let (srv, _) = scripted(vec![b"<html>no</html>".to_vec()]);
        let e = drive(&srv, &seen).unwrap_err();
        assert_eq!(e.to_string(), "Expecting value: line 1 column 1 (char 0)");
    }
}

/// Not in the Python (which has the token itself on the agent's command line): the token handed over in a file.
mod handed {
    use super::*;

    /// A stand-in for `claude` and for `codex`, by the name it is started under. It says how the job's token reached
    /// it, starts the MCP server it was told to start and asks it for the job's tools (which the deck gives only to
    /// the job's token), and answers with all of that as each of the two answers.
    const STANDIN: &str = r#"#!/usr/bin/env python3
import json, os, re, stat, subprocess, sys
a = sys.argv[1:]
codex = os.path.basename(sys.argv[0]) == 'codex'
if codex:
    c = dict(x.split('=', 1) for x in a if x.startswith('mcp_servers.sturnus.'))
    env = {k: json.loads(v) for k, v in re.findall(r'(\w+) = ("(?:[^"\\]|\\.)*")', c['mcp_servers.sturnus.env'])}
    cfg = {'command': json.loads(c['mcp_servers.sturnus.command']), 'args': json.loads(c['mcp_servers.sturnus.args']), 'env': env}
else:
    cfg = json.loads(a[a.index('--mcp-config') + 1])['mcpServers']['sturnus']
sys.stdin.read()
f = cfg['env'].get('STURNUS_AGENT_TOKEN_FILE') or ''
with open(f) as h:
    tok = h.read()
p = subprocess.Popen([cfg['command'], *cfg['args']], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={**os.environ, **cfg['env']})
def ask(i, method, params=None):
    p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': i, 'method': method, 'params': params or {}}) + '\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())
ask(0, 'initialize', {'protocolVersion': '2025-11-25'})
names = [t['name'] for t in ask(1, 'tools/list')['result']['tools']]
p.stdin.close(); p.wait()
seen = json.dumps({'named': sorted(cfg['env']), 'file': f, 'absolute': os.path.isabs(f), 'beside': os.path.samefile(os.path.dirname(f), os.getcwd()),
                   'mode': oct(stat.S_IMODE(os.stat(f).st_mode)), 'length': len(tok), 'on_the_command_line': tok in ' '.join(sys.argv),
                   'in_the_environment': tok in ' '.join(os.environ.values()), 'names': names})
if codex:
    with open(a[a.index('-o') + 1], 'w') as h:
        h.write(seen)
    print(json.dumps({'item': {'type': 'agent_message'}}))
else:
    print(json.dumps({'type': 'result', 'subtype': 'success', 'result': seen}))
"#;

    /// A folder holding TEXT as `claude` and as `codex`, and the PATH that finds programs there and in the system's
    /// own folders only (no agent a person installed is on it).
    pub(super) fn standins(text: &str) -> (tempfile::TempDir, String) {
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::Builder::new()
            .prefix("sturnus-standin-")
            .tempdir()
            .unwrap();
        for name in ["claude", "codex"] {
            let p = bin.path().join(name);
            std::fs::write(&p, text).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = format!("{}:/usr/bin:/bin", bin.path().display());
        (bin, path)
    }

    pub(super) fn folder() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("sturnus-cwd-")
            .tempdir()
            .unwrap()
    }

    #[test]
    fn a_job_s_token_reaches_the_agent_in_a_file_of_the_job_s_own_and_is_on_no_command_line() {
        for agent in ["claude", "codex"] {
            let (_bin, path) = standins(STANDIN);
            let (runs, seen) = (Arc::new(Runs::default()), seen());
            let srv = deck_for(runs.clone());
            let cwd = folder();
            let (text, _) = run(
                agent,
                &Job {
                    timeout: 60.0,
                    ..Job::new("p", tools(&seen)[..2].to_vec())
                },
                &runs,
                &srv.url(),
                &here(),
                cwd.path(),
                Some(&[("PATH".to_string(), path)]),
            )
            .unwrap();
            let got: Value = serde_json::from_str(&text).unwrap();
            // (what the MCP server is started with names a file, and no token)
            assert_eq!(
                got["named"],
                json!(["STURNUS_AGENT_TOKEN_FILE", "STURNUS_AGENT_URL"]),
                "{agent}"
            );
            assert_eq!(
                (&got["absolute"], &got["beside"], &got["mode"]),
                (&json!(true), &json!(true), &json!("0o600")),
                "{agent}: {got}"
            );
            // (the token whole in the file; nowhere on the agent's command line, nor in what it is started with)
            assert_eq!(got["length"], 36, "{agent}");
            assert_eq!(
                (&got["on_the_command_line"], &got["in_the_environment"]),
                (&json!(false), &json!(false)),
                "{agent}"
            );
            // (the server read it there: the deck knew the job, and gave its tools)
            assert_eq!(got["names"], json!(["matters", "pages"]), "{agent}");
            // (gone with the job, and nothing else left where the agent ran)
            assert!(!std::path::Path::new(got["file"].as_str().unwrap()).exists());
            assert_eq!(std::fs::read_dir(cwd.path()).unwrap().count(), 0, "{agent}");
            assert!(runs.runs.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn the_file_is_gone_however_the_job_ends_and_a_job_whose_folder_cannot_take_it_does_not_start()
    {
        // (an agent that fails without a word: what its folder held while it ran is written beside the stand-in)
        let (bin, path) = standins(
            "#!/bin/sh\ncat > /dev/null\nls > \"$(dirname \"$0\")/held\"\nstat -f %Lp job-*.token 2>/dev/null || stat -c %a job-*.token\nexit 3\n",
        );
        let (runs, seen) = (Arc::new(Runs::default()), seen());
        let srv = deck_for(runs.clone());
        let cwd = folder();
        let job = Job {
            timeout: 60.0,
            ..Job::new("p", tools(&seen)[..2].to_vec())
        };
        let env = [("PATH".to_string(), path)];
        let failed = run(
            "claude",
            &job,
            &runs,
            &srv.url(),
            &here(),
            cwd.path(),
            Some(&env),
        )
        .unwrap_err();
        assert_eq!(failed.to_string(), "no answer");
        let held = std::fs::read_to_string(bin.path().join("held")).unwrap();
        let held: Vec<&str> = held.lines().collect();
        assert!(
            held.len() == 1 && held[0].starts_with("job-") && held[0].ends_with(".token"),
            "{held:?}"
        );
        assert_eq!(std::fs::read_dir(cwd.path()).unwrap().count(), 0);
        assert!(runs.runs.lock().unwrap().is_empty());

        // (no folder to put it in: said, the agent never started, and the job's token let go)
        std::fs::remove_file(bin.path().join("held")).unwrap();
        let nowhere = cwd.path().join("not-there");
        let failed = run(
            "claude",
            &job,
            &runs,
            &srv.url(),
            &here(),
            &nowhere,
            Some(&env),
        )
        .unwrap_err()
        .to_string();
        assert!(
            failed.starts_with(&format!(
                "the job's token could not be handed over: [Errno 2] No such file or directory: '{}/job-",
                nowhere.display()
            )),
            "{failed}"
        );
        assert!(!bin.path().join("held").exists());
        assert!(runs.runs.lock().unwrap().is_empty());
    }
}

/// What an agent did that was not the deck's, seen in what it printed.
mod strays {
    use super::handed::{folder, standins};
    use super::*;

    /// A stand-in for `claude` and `codex` that prints, as each prints it, a tool of its own with an empty name (an
    /// item of an empty type for Codex), and then an answer.
    const EMPTY: &str = r#"#!/bin/sh
cat > /dev/null
case "$(basename "$0")" in
codex)
  while [ $# -gt 0 ]; do if [ "$1" = "-o" ]; then printf 'an answer' > "$2"; fi; shift; done
  echo '{"type": "item.completed", "item": {"type": "", "text": "x"}}'
  ;;
*)
  echo '{"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "", "input": {}}]}}'
  echo '{"type": "result", "subtype": "success", "result": "an answer"}'
  ;;
esac
"#;

    // (fixed in 0.45.1: the Python takes a stray only when its name is not empty (`if strayed:`), so a tool of the
    // agent's own with an empty name, or a Codex item of an empty type, let its answer be taken. Now it is a stray like
    // any other: the job fails and its answer is not taken)
    #[test]
    fn added_a_tool_of_its_own_with_an_empty_name_is_a_stray_too() {
        let (_bin, path) = standins(EMPTY);
        for (agent, said) in [
            (
                "claude",
                "it used a tool of its own (): its answer was not taken",
            ),
            (
                "codex",
                "it did something of its own (): its answer was not taken",
            ),
        ] {
            let runs = Runs::default();
            let cwd = folder();
            let e = run(
                agent,
                &Job {
                    timeout: 30.0,
                    ..Job::new("p", tools(&seen())[..1].to_vec())
                },
                &runs,
                "http://127.0.0.1:1",
                &here(),
                cwd.path(),
                Some(&[("PATH".to_string(), path.clone())]),
            )
            .unwrap_err();
            assert_eq!(e.to_string(), said, "{agent}");
        }
        // (what each reader gives is as it was: a stray named '', or None where there is none)
        let line = |e: Value| dumps(&e, true);
        assert_eq!(
            ClaudeCode::result(&[
                line(
                    json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": ""}]}})
                ),
                line(json!({"type": "result", "result": "x"})),
            ]),
            ("x".to_string(), Some(String::new()))
        );
        assert_eq!(
            Codex::strayed(&[line(json!({"item": {"type": ""}}))]),
            Some(String::new())
        );
    }
}

/// What an agent writes (its stream of events, its MCP client's lines) read as the Python's json.loads reads it.
mod read_as_python {
    use super::*;

    // (fixed in 0.45.1: these lines were read with serde_json, which refuses NaN, Infinity and the escape of a lone
    // surrogate: such a line was passed over, so its answer was lost ("no answer") or a stray in it went unseen)
    #[test]
    fn added_an_agent_s_events_are_read_as_json_loads_reads_them() {
        let result = r#"{"type": "result", "result": "an \ud800 answer", "total_cost_usd": NaN}"#
            .to_string();
        assert_eq!(
            ClaudeCode::result(&[result]),
            ("an \u{fffd} answer".to_string(), None)
        );
        let used = r#"{"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash"}]}, "usage": {"n": Infinity}}"#.to_string();
        assert_eq!(ClaudeCode::result(&[used]).1, Some("Bash".to_string()));
        let ran =
            r#"{"type": "item.completed", "item": {"type": "command_execution", "exit": NaN}}"#
                .to_string();
        assert_eq!(Codex::strayed(&[ran]), Some("command_execution".into()));
    }

    #[test]
    fn added_what_an_agent_s_mcp_client_writes_is_read_as_json_loads_reads_it() {
        let (runs, seen) = (Arc::new(Runs::default()), seen());
        let tok = runs
            .open(&Job::new("p", tools(&seen)[..2].to_vec()))
            .unwrap();
        let srv = deck_for(runs.clone());
        let input = [
            r#"{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "x": NaN}}"#,
            r#"{"jsonrpc": "2.0", "id": 2, "method": "ping", "params": {"at": -Infinity}}"#,
            r#"{"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "pages", "arguments": {"id": "m-1", "n": NaN}}}"#,
        ]
        .join("\n")
            + "\n";
        let mut out = Vec::new();
        sturnus_agents::mcp_serve(&srv.url(), &tok, input.as_bytes(), &mut out).unwrap();
        let got: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            got.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(),
            [json!(1), json!(2), json!(3)]
        );
        assert_eq!(got[0]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(
            got[2]["result"],
            json!({"content": [{"type": "text", "text": "file:dist/index.html for m-1"}], "isError": false})
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [("pages".to_string(), obj(json!({"id": "m-1", "n": null})))]
        );
    }
}
