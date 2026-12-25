//! A few exact calls carried out through a connection that Claude Code has: Google Drive's connector, which came with
//! the person's claude.ai account and to which the deck itself holds no sign-in (`docs/design/briefs/69-connectors.md`).
//!
//! The model is a carrier. It is given each call with its input written out, and nothing to judge. A file is given by
//! its digest and its place: Claude Code itself puts the bytes in, and only for a file of the run's own folder; what
//! is in the file, which might say something to it, the model is not shown. It has no tool but those it is to call, no
//! setting of the person's, no hook and no other connection, and there is nobody it could ask for more. What was done
//! is read from the stream of events (`read`), never from what the model says of it.

use std::path::Path;

use serde_json::{Value, json};
use sturnus_base::{paths, py};

/// The connector as Claude Code names it, where it is reached, and what the names of its tools begin with.
const SERVER: &str = "claude.ai Google Drive";
const AT: &str = "https://drivemcp.googleapis.com/*";
const CALLS: &str = "mcp__claude_ai_Google_Drive__";
/// Its tools, as far as they are known: those a run does not call are taken from its sight. (One that is not among
/// them is seen, and still cannot be called: only what is allowed can be.)
const TOOLS: [&str; 15] = [
    "copy_file",
    "create_file",
    "download_file_content",
    "get_file_metadata",
    "get_file_permissions",
    "get_shared_drive_metadata",
    "list_file_revisions",
    "list_recent_files",
    "list_shared_drives",
    "read_file_content",
    "request_access",
    "search_files",
    "share_file",
    "trash_file",
    "update_file",
];
/// The one of them that makes something there.
pub const MAKES: &str = "create_file";
/// The smallest model: it has only to copy what it is given.
const MODEL: &str = "haiku";
/// Seconds a run is given: the connection (twenty at most), and a file on its way.
const LONG: f64 = 120.0;

/// A call: the connector's tool, and its input to the letter.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub tool: &'static str,
    pub input: Value,
}

impl Call {
    fn name(&self) -> String {
        format!("{CALLS}{}", self.tool)
    }
}

/// What a call came to: an answer that is data, or words, the connector's or Claude Code's. (These do not always come
/// as an error: "Nothing was uploaded: …" is an answer like any other.)
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
    Data(Value),
    /// it did nothing, by words that say so (`REFUSES`)
    Refused(String),
    /// any other words: whether it did what it was to do is not known ("Request timed out")
    Words(String),
}

/// Words by which a call did nothing, as far as they are known, in small letters: a file that is not taken, a thing
/// that is not there, what may not be done, and what it was given that it does not take.
const REFUSES: [&str; 17] = [
    NOTHING,
    "too large",
    "not found",
    "not have permission",
    "sufficient permission",
    // (Google's own names for the two: `insufficientFilePermissions`, `insufficientParentPermissions`)
    "insufficientfile",
    "insufficientparent",
    "denied",
    "authoriz",
    "authenticat",
    "quota",
    "not supported",
    // ("Only the following … are supported for empty files")
    "are supported",
    "invalid conversion",
    "invalid argument",
    "inputvalidationerror",
    "no such tool",
];

const NOTHING: &str = "nothing was uploaded";
/// Words that leave it open whatever stands beside them: the answer did not come in time, or the line broke.
const OPEN: [&str; 8] = [
    "timed out",
    "timeout",
    "aborted",
    "socket",
    "disconnected",
    "connection closed",
    "connection reset",
    "connection lost",
];

impl Came {
    fn words(said: &str) -> Came {
        let bare = said.replace("<tool_use_error>", "");
        let bare = py::squash(&bare.replace("</tool_use_error>", ""));
        let small = bare.to_lowercase();
        let has = |some: &[&str]| some.iter().any(|w| small.contains(w));
        if has(&[NOTHING]) || (has(&REFUSES) && !has(&OPEN)) {
            Came::Refused(bare)
        } else {
            Came::Words(bare)
        }
    }
}

/// How the connector stood when the run began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    On,
    /// it wants the person to sign in again
    Sign,
    /// it is there and did not answer
    Bad,
    #[default]
    None,
}

impl Link {
    pub fn word(self) -> &'static str {
        match self {
            Link::On => "on",
            Link::Sign => "sign",
            Link::Bad => "bad",
            Link::None => "none",
        }
    }
}

/// A call that was made, as the stream tells of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// which of the calls that were asked for it is, to the letter; None for any other
    pub of: Option<usize>,
    /// its tool, by the whole name
    pub tool: String,
    /// what it came to; None where the stream ends before its answer
    pub came: Option<Came>,
}

/// A run as its stream tells it.
#[derive(Debug, Default, PartialEq)]
pub struct Ran {
    pub link: Link,
    /// the calls that were made, in their order
    pub made: Vec<Made>,
    /// why the run came to an end before its time, in Claude Code's words
    pub broke: String,
}

impl Ran {
    /// Which call the answer to the one numbered I is taken from. Made more than once, it is the first that was done;
    /// where none is known to be, one of which that is not said, before any that was refused.
    fn taken(&self, i: usize) -> Option<usize> {
        let rank = |m: &Made| match m.came.as_ref()? {
            Came::Data(_) => Some(0),
            Came::Words(_) => Some(1),
            Came::Refused(_) => Some(2),
        };
        let all = self.made.iter().enumerate();
        let mine = all.filter(|(_, m)| m.of == Some(i));
        let told = mine.filter_map(|(n, m)| Some((rank(m)?, n)));
        told.min().map(|(_, n)| n)
    }

    /// What the call numbered I came to; None for one that was not made to the letter, or has no answer.
    pub fn came(&self, i: usize) -> Option<&Came> {
        self.made[self.taken(i)?].came.as_ref()
    }

    /// Whether something may have been made that the answers taken here do not tell of: a thing was called for and the
    /// stream ends before the answer, or it was called for once more, or otherwise than asked, and not refused.
    pub fn loose(&self) -> bool {
        self.made.iter().enumerate().any(|(n, m)| {
            m.tool == format!("{CALLS}{MAKES}")
                && !matches!(m.came, Some(Came::Refused(_)))
                && m.of.and_then(|i| self.taken(i)) != Some(n)
        })
    }
}

/// What the model is told.
pub fn prompt(calls: &[Call]) -> String {
    if let [c] = calls {
        return format!(
            "Call the tool {} exactly once, with exactly this JSON as its input, changing nothing:\n{}\n\
             Then answer with the one word done.\n",
            c.name(),
            c.input
        );
    }
    let lines = calls.iter().enumerate();
    let lines: String = lines
        .map(|(i, c)| format!("{}. {} {}\n", i + 1, c.name(), c.input))
        .collect();
    format!(
        "Make these {} tool calls, all of them in one turn, each exactly once, each with exactly the JSON given as \
         its input, changing nothing:\n{lines}Then answer with the one word done.\n",
        calls.len()
    )
}

/// The command that carries CALLS out.
pub fn argv(claude: &str, calls: &[Call]) -> Vec<String> {
    let mine = |t: &&str| calls.iter().any(|c| c.tool == *t);
    let names = |all: Vec<&str>| {
        let all: Vec<String> = all.iter().map(|t| format!("{CALLS}{t}")).collect();
        all.join(",")
    };
    let (allowed, others): (Vec<&str>, Vec<&str>) = TOOLS.into_iter().partition(mine);
    // (a file is taken by its place only where files can be read at all: those of the run's folder)
    let files = calls.iter().any(|c| c.input["base64Content"].is_string());
    let settings = json!({"disableAllHooks": true, "allowedMcpServers": [{"serverUrl": AT}]});
    [
        claude,
        "-p",
        "--model",
        MODEL,
        "--no-session-persistence",
        "--disable-slash-commands",
        "--setting-sources",
        "",
        "--settings",
        &settings.to_string(),
        "--tools",
        if files { "Read" } else { "" },
        "--permission-prompts",
        "none",
        "--system-prompt",
        "You carry out exact tool calls and nothing else.",
        "--allowedTools",
        &names(allowed),
        "--disallowedTools",
        &names(others),
        "--output-format",
        "stream-json",
        "--verbose",
    ]
    .map(String::from)
    .to_vec()
}

/// CALLS carried out by the Claude Code of this machine in the folder DIR, signed in as the person's sessions are:
/// the lines of its stream. A deck to try things on carries out nothing.
pub fn run(calls: &[Call], dir: &Path) -> anyhow::Result<Vec<String>> {
    if paths::dry() {
        anyhow::bail!("a trial carries out nothing");
    }
    let Some(claude) = sturnus_base::run::which("claude") else {
        anyhow::bail!("claude was not found");
    };
    let env = sturnus_agents::account_env(Some(&[
        ("DISABLE_AUTOUPDATER".into(), "1".into()),
        ("NO_COLOR".into(), "1".into()),
        ("TERM".into(), "dumb".into()),
        // (the connections are waited for: by themselves they come up beside the first question, too late for it)
        ("MCP_CONNECTION_NONBLOCKING".into(), "0".into()),
        ("MCP_CONNECT_TIMEOUT_MS".into(), "20000".into()),
    ]));
    sturnus_agents::run_cli(&argv(&claude, calls), &prompt(calls), &env, dir, LONG)
}

/// The text of a tool's answer: itself, or its pieces of text one after another.
fn said(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(l)) => l
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What the stream LINES tells of the CALLS that were asked for.
pub fn read(lines: &[String], calls: &[Call]) -> Ran {
    let mut ran = Ran::default();
    // (what the answers name the calls that were made by)
    let mut keys: Vec<String> = vec![];
    let blocks = |e: &Value| -> Vec<Value> {
        let all = e["message"]["content"].as_array();
        all.cloned().unwrap_or_default()
    };
    for e in sturnus_agents::events(lines).map(Value::Object) {
        match e["type"].as_str().unwrap_or("") {
            "system" if e["subtype"] == "init" => {
                let there = |c: &Call| {
                    let all = e["tools"].as_array().into_iter().flatten();
                    all.into_iter().any(|t| *t == c.name())
                };
                let mut servers = e["mcp_servers"].as_array().into_iter().flatten();
                let status = servers.find(|s| s["name"] == SERVER);
                let status = status.map(|s| s["status"].as_str().unwrap_or(""));
                ran.link = match status {
                    _ if calls.iter().all(there) => Link::On,
                    None | Some("disabled") => Link::None,
                    Some("needs-auth") => Link::Sign,
                    Some(_) => Link::Bad,
                };
            }
            "assistant" => {
                for b in blocks(&e).iter().filter(|b| b["type"] == "tool_use") {
                    keys.push(py::text(&b["id"]));
                    ran.made.push(Made {
                        of: calls
                            .iter()
                            .position(|c| b["name"] == c.name() && b["input"] == c.input),
                        tool: py::text(&b["name"]),
                        came: None,
                    });
                }
            }
            "user" => {
                for b in blocks(&e).iter().filter(|b| b["type"] == "tool_result") {
                    let id = py::text(&b["tool_use_id"]);
                    let Some(n) = keys.iter().position(|k| *k == id) else {
                        continue;
                    };
                    let text = said(b.get("content"));
                    let data = serde_json::from_str::<Value>(&text).ok();
                    ran.made[n].came = Some(match data.filter(Value::is_object) {
                        Some(v) if b["is_error"] != true => Came::Data(v),
                        _ => Came::words(&text),
                    });
                }
            }
            "result" if e["is_error"] == true => {
                let words = e["result"].as_str().or(e["subtype"].as_str());
                ran.broke = py::squash(words.unwrap_or("error"));
            }
            _ => {}
        }
    }
    ran
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED: &str = "mcp__claude_ai_Google_Drive__";

    fn look(id: &str) -> [Call; 2] {
        [
            Call {
                tool: "get_file_metadata",
                input: json!({"fileId": id}),
            },
            Call {
                tool: "get_file_permissions",
                input: json!({"fileId": id}),
            },
        ]
    }

    fn send() -> Call {
        let input = json!({"title": "周报.pdf", "base64Content": "sha256:00:/x/copy.pdf"});
        Call {
            tool: "create_file",
            input,
        }
    }

    fn lines(all: &[Value]) -> Vec<String> {
        all.iter().map(Value::to_string).collect()
    }

    fn began(status: Option<&str>, tools: &[&str]) -> Value {
        let named: Vec<String> = tools.iter().map(|t| format!("{NAMED}{t}")).collect();
        let at = |s| json!([{"name": "claude.ai Gmail", "status": "connected"}, {"name": SERVER, "status": s}]);
        json!({"type": "system", "subtype": "init", "tools": named, "mcp_servers": status.map_or(json!([]), at)})
    }

    fn calls(id: &str, tool: &str, input: &Value) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "…"},
               {"type": "tool_use", "id": id, "name": format!("{NAMED}{tool}"), "input": input}]}})
    }

    fn told(id: &str, content: Value, error: Value) -> Value {
        json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": id, "content": content, "is_error": error}]}})
    }

    fn over() -> Value {
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "done"})
    }

    /// The model is given the calls it is to make and no other tool, and a file only by its place.
    #[test]
    fn a_run_is_given_its_calls_to_the_letter_and_nothing_else_it_could_do() {
        let two = look("abc-123");
        assert_eq!(
            prompt(&two),
            format!(
                "Make these 2 tool calls, all of them in one turn, each exactly once, each with exactly the JSON given \
                 as its input, changing nothing:\n1. {NAMED}get_file_metadata {{\"fileId\":\"abc-123\"}}\n2. \
                 {NAMED}get_file_permissions {{\"fileId\":\"abc-123\"}}\nThen answer with the one word done.\n"
            )
        );
        let one = prompt(&[send()]);
        let first = format!("Call the tool {NAMED}create_file exactly once");
        assert!(one.starts_with(&first), "{one}");
        let input: Value = serde_json::from_str(one.lines().nth(1).unwrap()).unwrap();
        assert_eq!(input, send().input);
        let after = |a: &[String], k: &str| a[a.iter().position(|x| x == k).unwrap() + 1].clone();
        for (calls, files, allowed) in [
            (
                two.to_vec(),
                "",
                format!("{NAMED}get_file_metadata,{NAMED}get_file_permissions"),
            ),
            (vec![send()], "Read", format!("{NAMED}create_file")),
        ] {
            let a = argv("/bin/claude", &calls);
            assert_eq!(&a[..2], ["/bin/claude", "-p"]);
            assert_eq!(after(&a, "--tools"), files);
            assert_eq!(after(&a, "--allowedTools"), allowed);
            let off = after(&a, "--disallowedTools");
            let off: Vec<&str> = off.split(',').collect();
            assert_eq!(off.len() + calls.len(), TOOLS.len());
            for t in ["trash_file", "share_file", "read_file_content"] {
                assert!(off.contains(&&*format!("{NAMED}{t}")), "{t}");
            }
            assert!(off.iter().all(|t| !allowed.split(',').any(|m| m == *t)));
            assert_eq!(after(&a, "--setting-sources"), "");
            assert_eq!(after(&a, "--permission-prompts"), "none");
            let s: Value = serde_json::from_str(&after(&a, "--settings")).unwrap();
            assert_eq!(s["disableAllHooks"], true);
            assert_eq!(s["allowedMcpServers"], json!([{"serverUrl": AT}]));
            // (what is to be done is not on the command line, where every program of this machine could read it)
            assert!(
                !a.iter()
                    .any(|x| x.contains("abc-123") || x.contains("周报"))
            );
        }
    }

    #[test]
    fn what_a_call_came_to_is_read_from_the_stream_and_not_from_what_the_model_says() {
        let two = look("abc-123");
        // (both in one turn, and their answers in the other order)
        let ran = read(
            &lines(&[
                began(
                    Some("connected"),
                    &["get_file_metadata", "get_file_permissions"],
                ),
                calls("t1", "get_file_metadata", &two[0].input),
                calls("t2", "get_file_permissions", &two[1].input),
                told("t2", json!("Entity not found."), json!(true)),
                told(
                    "t1",
                    json!([{"type": "text", "text": "{\"id\":\"abc-123\",\"trashed\":true}"}]),
                    Value::Null,
                ),
                over(),
            ]),
            &two,
        );
        assert_eq!((ran.link, ran.made.len(), &*ran.broke), (Link::On, 2, ""));
        assert_eq!(
            [ran.came(0), ran.came(1)],
            [
                Some(&Came::Data(json!({"id": "abc-123", "trashed": true}))),
                Some(&Came::Refused("Entity not found.".into())),
            ]
        );
        assert!(!ran.loose());
        // (a refusal in the connector's own words, called an error or not; words that do not say that nothing was
        // done; and data that is called an error is none)
        let one = [send()];
        let (no, words) = (
            |s: &str| Came::Refused(s.into()),
            |s: &str| Came::Words(s.into()),
        );
        for (content, error, want) in [
            (
                json!("Nothing was uploaded: it\ncannot be sent"),
                Value::Null,
                no("Nothing was uploaded: it cannot be sent"),
            ),
            (
                json!("<tool_use_error>too large: about 7 MB</tool_use_error>"),
                json!(true),
                no("too large: about 7 MB"),
            ),
            (
                json!("Invalid conversion requested."),
                json!(true),
                no("Invalid conversion requested."),
            ),
            (
                json!(
                    "Only the following first-party mimetypes are supported for empty files: [x]."
                ),
                json!(true),
                no("Only the following first-party mimetypes are supported for empty files: [x]."),
            ),
            (
                json!("The caller does not have permission"),
                json!(true),
                no("The caller does not have permission"),
            ),
            (
                json!("MCP error -32001: Request timed out"),
                json!(true),
                words("MCP error -32001: Request timed out"),
            ),
            (
                json!("Request timed out while the file's permissions were checked"),
                json!(true),
                words("Request timed out while the file's permissions were checked"),
            ),
            (
                json!("Nothing was uploaded: the connection timed out"),
                Value::Null,
                no("Nothing was uploaded: the connection timed out"),
            ),
            (
                json!("Insufficient permissions for the specified parent."),
                json!(true),
                no("Insufficient permissions for the specified parent."),
            ),
            (
                json!("Its permissions were not told."),
                json!(true),
                words("Its permissions were not told."),
            ),
            (
                json!("Internal error encountered."),
                json!(true),
                words("Internal error encountered."),
            ),
            (
                json!("{\"id\":\"x\"}"),
                json!(true),
                words("{\"id\":\"x\"}"),
            ),
            (json!("[1]"), Value::Null, words("[1]")),
        ] {
            let ran = read(
                &lines(&[
                    began(Some("connected"), &["create_file"]),
                    calls("t1", "create_file", &one[0].input),
                    told("t1", content, error),
                    over(),
                ]),
                &one,
            );
            assert_eq!(ran.came(0), Some(&want));
            assert!(!ran.loose());
        }
    }

    #[test]
    fn a_call_that_is_not_the_one_asked_for_is_not_taken_for_it() {
        let one = [send()];
        let mut bent = one[0].input.clone();
        bent["title"] = json!("周报");
        let ran = read(
            &lines(&[
                began(Some("connected"), &["create_file"]),
                calls("t1", "create_file", &bent),
                told("t1", json!("{\"id\":\"made-0001\"}"), Value::Null),
                calls("t2", "create_file", &one[0].input),
                told("t2", json!("{\"id\":\"made-0002\"}"), Value::Null),
                calls("t3", "create_file", &one[0].input),
                told("t3", json!("{\"id\":\"made-0003\"}"), Value::Null),
                over(),
            ]),
            &one,
        );
        assert_eq!(ran.came(0), Some(&Came::Data(json!({"id": "made-0002"}))));
        assert!(ran.made.len() == 3 && ran.loose());
        // (none at all, whatever it says)
        let ran = read(
            &lines(&[began(Some("connected"), &["create_file"]), over()]),
            &one,
        );
        assert_eq!((ran.link, ran.came(0), ran.made.len()), (Link::On, None, 0));
        assert!(!ran.loose());
    }

    /// Made more than once, what was done is what counts, whichever came first; and whether something may lie in Drive
    /// that no answer tells of is known: what was called for and came to no answer, or to words that do not say, once
    /// more or otherwise than asked; and not what was refused, nor a call that only looks.
    #[test]
    fn what_may_have_been_made_without_an_answer_is_known() {
        let one = [send()];
        let mut bent = one[0].input.clone();
        bent["title"] = json!("周报");
        let start = || began(Some("connected"), &["create_file"]);
        let good = |id: &str| told(id, json!("{\"id\":\"made-0001\"}"), Value::Null);
        let refused = |id: &str| told(id, json!("Nothing was uploaded: no"), Value::Null);
        let vague = |id: &str| told(id, json!("Request timed out"), json!(true));
        let asked = |id: &str| calls(id, "create_file", &one[0].input);
        let other = |id: &str| calls(id, "create_file", &bent);
        for (stream, answered, loose) in [
            (vec![start(), asked("t1"), good("t1")], true, false),
            (vec![start(), asked("t1")], false, true),
            (vec![start(), asked("t1"), refused("t1")], true, false),
            (vec![start(), other("t1"), good("t1")], false, true),
            (vec![start(), other("t1")], false, true),
            (vec![start(), other("t1"), refused("t1")], false, false),
            (
                vec![start(), other("t1"), refused("t1"), asked("t2"), good("t2")],
                true,
                false,
            ),
            (
                vec![start(), asked("t1"), good("t1"), asked("t2"), good("t2")],
                true,
                true,
            ),
            (
                vec![start(), asked("t1"), asked("t2"), good("t2")],
                true,
                true,
            ),
            (
                vec![start(), asked("t1"), vague("t1"), asked("t2"), good("t2")],
                true,
                true,
            ),
            (vec![start(), other("t1"), vague("t1")], false, true),
            (vec![start()], false, false),
            (vec![], false, false),
        ] {
            let ran = read(&lines(&stream), &one);
            assert_eq!(
                (ran.came(0).is_some(), ran.loose()),
                (answered, loose),
                "{stream:?}"
            );
        }
        for (first, second, taken, loose) in [
            (refused("t1"), good("t2"), "data", false),
            (good("t1"), refused("t2"), "data", false),
            (refused("t1"), vague("t2"), "words", false),
            (vague("t1"), refused("t2"), "words", false),
            (refused("t1"), refused("t2"), "refused", false),
            (vague("t1"), vague("t2"), "words", true),
        ] {
            let ran = read(
                &lines(&[start(), asked("t1"), first, asked("t2"), second]),
                &one,
            );
            let came = match ran.came(0).unwrap() {
                Came::Data(_) => "data",
                Came::Refused(_) => "refused",
                Came::Words(_) => "words",
            };
            assert_eq!((came, ran.loose()), (taken, loose), "{ran:?}");
        }
        let two = look("abc-123");
        let ran = read(
            &lines(&[start(), calls("t1", "get_file_metadata", &two[0].input)]),
            &two,
        );
        assert!(ran.made.len() == 1 && ran.came(0).is_none() && !ran.loose());
    }

    #[test]
    fn how_the_connector_stood_and_why_a_run_broke_off_are_told_apart() {
        let one = [send()];
        for (status, tools, link) in [
            (Some("connected"), &["create_file"][..], Link::On),
            (Some("connected"), &[], Link::Bad),
            (Some("needs-auth"), &[], Link::Sign),
            (Some("failed"), &[], Link::Bad),
            (Some("pending"), &[], Link::Bad),
            (Some("disabled"), &[], Link::None),
            (None, &[], Link::None),
        ] {
            assert_eq!(
                read(&lines(&[began(status, tools), over()]), &one).link,
                link,
                "{status:?}"
            );
        }
        let limit = json!({"type": "result", "subtype": "success", "is_error": true, "result": "You’ve hit\nyour limit"});
        assert_eq!(read(&lines(&[limit]), &one).broke, "You’ve hit your limit");
        let turns = json!({"type": "result", "subtype": "error_max_turns", "is_error": true});
        assert_eq!(read(&lines(&[turns]), &one).broke, "error_max_turns");
        assert!(read(&["no JSON".into()], &one).made.is_empty());
    }
}
