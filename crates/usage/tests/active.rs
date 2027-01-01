//! When the agents were at work (`docs/design/briefs/70-activity.md`), over conversation files the test writes in its own
//! home: what begins a turn and what ends it, line by line; the time spent waiting for the person and a long pause left
//! out; what a session left running in the background; a stretch that goes on in the next pass, a file written anew;
//! sub-agents beside their session, Codex's threads among them; the figures of days and weeks, over midnight and the
//! day the clocks change; the person's time beside the agents' (`docs/design/briefs/72-person-and-agents.md`), and what
//! is not theirs; what is usually free, what an allowance leaves; nothing told of what is not read yet, nor
//! read while the plugin is off; clearing; the route and `amail usage active`; and the panel 「活动」 on 总览
//! (`web/active.js`) drawn in node (`active_page.js`) from what the route answered.

mod w;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api;
use sturnus_usage::active::{
    read::{PAUSE, Span},
    report::{self, Ask},
    store as st,
};
use sturnus_usage::{self as usage, KEEP_DAYS, Usage, cli};
use w::{W, add, aged, claude_file, codex_file, iso, node, put, rt, until};

const MARKUP: &str = "<img src=x onerror=alert(1)>";
const S1: &str = "0a1b2c3d-0000-4000-8000-000000000001";
const S2: &str = "0a1b2c3d-0000-4000-8000-000000000002";
const S3: &str = "0a1b2c3d-0000-4000-8000-000000000003";
const P1: &str = "/zq/made-up/proj-one";
const P2: &str = "/zq/made-up/proj-two";
const H: f64 = 3600.0;

fn s(words: &[&str]) -> Vec<String> {
    words.iter().map(|x| x.to_string()).collect()
}

/// MORE's keys laid over V.
fn with(mut v: Value, more: Value) -> Value {
    if let (Some(v), Some(m)) = (v.as_object_mut(), more.as_object()) {
        v.extend(m.clone());
    }
    v
}

// ---------- Claude Code's lines ----------

/// A line of the kind KIND at T, with MESSAGE, MORE laid over it.
fn line(kind: &str, t: f64, message: Value, more: Value) -> String {
    with(
        json!({"parentUuid": null, "isSidechain": false, "userType": "external", "cwd": P1, "sessionId": S1,
            "version": "9.9.9", "gitBranch": "main", "type": kind, "uuid": "u", "timestamp": iso(t),
            "message": message}),
        more,
    )
    .to_string()
}

fn says(t: f64, text: &str) -> String {
    line(
        "user",
        t,
        json!({"role": "user", "content": text}),
        json!({}),
    )
}

fn result(t: f64) -> String {
    let c = json!([{"type": "tool_result", "tool_use_id": "x", "content": "\"type\":\"user\" of a file"}]);
    line(
        "user",
        t,
        json!({"role": "user", "content": c}),
        json!({"toolUseResult": {"stdout": "zq"}}),
    )
}

/// A piece of an answer: CONTENT, and what it says it stopped for.
fn answers(t: f64, content: Value, stop: Value) -> String {
    let m = json!({"id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-5",
        "content": content, "stop_reason": stop});
    line("assistant", t, m, json!({"requestId": "r"}))
}

fn calls(t: f64, tool: &str) -> String {
    let c = json!([{"type": "text", "text": "zq"}, {"type": "tool_use", "id": "x", "name": tool, "input": {}}]);
    answers(t, c, json!("tool_use"))
}

fn ends(t: f64) -> String {
    answers(
        t,
        json!([{"type": "text", "text": "zq done"}]),
        json!("end_turn"),
    )
}

/// A call of TOOL by its id alone, as calls side by side are written.
fn call(t: f64, tool: &str, id: &str) -> String {
    let c = json!([{"type": "tool_use", "id": id, "name": tool, "input": {}}]);
    answers(t, c, json!("tool_use"))
}

/// The answer of the call ID, and what it says beside its words (MORE).
fn back(t: f64, id: &str, more: Value) -> String {
    let c = json!([{"type": "tool_result", "tool_use_id": id, "content": "zq"}]);
    let m = json!({"role": "user", "content": c});
    line("user", t, m, json!({"toolUseResult": more}))
}

/// The command RUN goes on in the background from T on.
fn left(t: f64, run: &str) -> String {
    back(t, "x", json!({"stdout": "", "backgroundTaskId": run}))
}

fn note(run: &str, status: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{run}</task-id>\n<status>{status}</status>\n<summary>zq</summary>\n</task-notification>"
    )
}

/// RUN ended at T with STATUS, as it waits to be told to the session.
fn over(t: f64, run: &str, status: &str) -> String {
    json!({"type": "queue-operation", "operation": "enqueue", "timestamp": iso(t), "sessionId": S1,
        "content": note(run, status)})
    .to_string()
}

fn system(t: f64, subtype: &str) -> String {
    line("system", t, Value::Null, json!({"subtype": subtype}))
}

// ---------- Codex's ----------

fn codex(t: f64, kind: &str, payload: Value) -> String {
    json!({"timestamp": iso(t), "type": kind, "payload": payload}).to_string()
}

fn codex_meta(t: f64, id: &str, more: Value) -> String {
    let p = with(
        json!({"id": id, "timestamp": iso(t), "cwd": P2, "originator": "codex_cli_rs", "cli_version": "0.99.0",
            "source": "cli", "instructions": "zq"}),
        more,
    );
    codex(t, "session_meta", p)
}

fn event(t: f64, kind: &str) -> String {
    codex(
        t,
        "event_msg",
        json!({"type": kind, "turn_id": "zq-turn", "message": "zq"}),
    )
}

fn item(t: f64, kind: &str, name: &str) -> String {
    item_of(t, kind, name, "x")
}

fn item_of(t: f64, kind: &str, name: &str, call: &str) -> String {
    codex(
        t,
        "response_item",
        json!({"type": kind, "name": name, "call_id": call, "arguments": "{}"}),
    )
}

// ---------- what came of them ----------

/// The stretches kept of SESSION ('' of all), each with its sub-agent, in whole seconds after T.
fn kept(w: &W, session: &str, t: f64) -> Vec<(String, i64, i64)> {
    let of = |ms: i64| (ms as f64 / 1000.0 - t).round() as i64;
    let mut v: Vec<(String, i64, i64)> = st::within(&w.book, 0, i64::MAX)
        .unwrap()
        .into_iter()
        .filter(|x| session.is_empty() || x.session == session)
        .map(|x| (x.sub, of(x.start), of(x.stop)))
        .collect();
    v.sort_by(|a, b| (a.1, a.2, &a.0).cmp(&(b.1, b.2, &b.0)));
    v
}

/// The same, of a session with no sub-agent.
fn times(w: &W, session: &str, t: f64) -> Vec<(i64, i64)> {
    kept(w, session, t)
        .into_iter()
        .map(|(sub, a, b)| {
            assert_eq!(sub, "");
            (a, b)
        })
        .collect()
}

/// Stretches put into the record as a pass puts them: (agent, session, folder, from, to), in seconds.
fn worked(w: &W, spans: &[(&str, &str, &str, f64, f64)]) {
    let ms = |t: f64| (t * 1000.0).round() as i64;
    let spans: Vec<Span> = spans
        .iter()
        .map(|(agent, session, folder, a, b)| Span {
            agent: agent.to_string(),
            session: session.to_string(),
            sub: String::new(),
            folder: folder.to_string(),
            start: ms(*a),
            stop: ms(*b),
        })
        .collect();
    st::write(
        &w.book,
        &st::Pass {
            spans: &spans,
            marks: &[],
            gone: &[],
            drop: None,
            from: 0.0,
            at: w.now(),
            behind: false,
        },
    )
    .unwrap();
}

fn asked(u: &Usage, by: &str, agent: &str, of: &str) -> Value {
    u.active_report(&Ask::of_words(Some(by), Some(agent), Some(of)))
        .unwrap()
}

/// A moment of March 2026 (or of the month MON), by the clock.
fn at(mon: i32, day: i32, hour: i32, min: i32) -> f64 {
    py::mktime(2026, mon, day, hour, min, 0).unwrap()
}

/// What it is, the lines of a conversation (begun at T), and the stretches that come of them in seconds after T.
type Case = (&'static str, Vec<String>, Vec<(i64, i64)>);

/// Each of CASES read as a conversation of its own.
fn read_each(w: &W, u: &Usage, t: f64, cases: &[Case]) {
    let name = |i: usize| format!("0a1b2c3d-0000-4000-9000-{i:012}");
    for (i, (_, lines, _)) in cases.iter().enumerate() {
        let lines: Vec<String> = lines.iter().map(|l| l.replace(S1, &name(i))).collect();
        put(&claude_file(w, "-zq-p", &name(i)), &lines);
    }
    let p = u.active_pass().unwrap();
    assert_eq!((p.files, p.behind), (cases.len(), false));
    for (i, (what, _, want)) in cases.iter().enumerate() {
        assert_eq!(&times(w, &name(i), t), want, "{what}");
    }
}

#[test]
fn a_claude_turn_counts_from_what_reaches_the_agent_to_its_end() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now() - 6.0 * H;
    let user = |t: f64, more: Value| {
        line(
            "user",
            t,
            json!({"role": "user", "content": "zq words"}),
            more,
        )
    };
    let cut = |t: f64| {
        line(
            "user",
            t,
            json!({"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user for tool use]"}]}),
            json!({}),
        )
    };
    let fork = json!({"forkedFrom": {"sessionId": S2, "messageUuid": "u"}});
    let cases: Vec<Case> = vec![
        (
            "words, a tool and its result, the end; not the time between two turns",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                result(t + 70.0),
                ends(t + 100.0),
                says(t + 800.0, "zq"),
                ends(t + 830.0),
            ],
            vec![(0, 100), (800, 830)],
        ),
        (
            "not while a question waits for the person",
            vec![
                says(t, "zq"),
                calls(t + 20.0, "AskUserQuestion"),
                result(t + 500.0),
                ends(t + 560.0),
            ],
            vec![(0, 20), (500, 560)],
        ),
        (
            "nor a plan to approve",
            vec![
                says(t, "zq"),
                calls(t + 20.0, "ExitPlanMode"),
                result(t + 500.0),
                ends(t + 560.0),
            ],
            vec![(0, 20), (500, 560)],
        ),
        (
            "a question asked beside another call waits until it is answered itself",
            vec![
                says(t, "zq"),
                call(t + 10.0, "AskUserQuestion", "q"),
                call(t + 10.0, "Bash", "b"),
                back(t + 20.0, "b", json!({"stdout": "zq"})),
                call(t + 25.0, "Bash", "c"),
                back(t + 30.0, "c", json!({"stdout": "zq"})),
                back(t + 620.0, "q", json!({"answers": {}})),
                ends(t + 640.0),
            ],
            vec![(0, 10), (620, 640)],
        ),
        (
            "stopped by the person: to there",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                cut(t + 50.0),
                says(t + 300.0, "zq"),
                ends(t + 320.0),
            ],
            vec![(0, 50), (300, 320)],
        ),
        (
            "a pause of fifteen minutes counts, one of a second more does not",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                result(t + 910.0),
                calls(t + 1811.0, "Bash"),
                ends(t + 1820.0),
            ],
            vec![(0, 910), (1811, 1820)],
        ),
        (
            "an error of the service is the end",
            vec![
                says(t, "zq"),
                line(
                    "assistant",
                    t + 30.0,
                    json!({"model": "<synthetic>", "content": [{"type": "text", "text": "zq"}], "stop_reason": "stop_sequence"}),
                    json!({"isApiErrorMessage": true}),
                ),
                system(t + 400.0, "zq"),
            ],
            vec![(0, 30)],
        ),
        (
            "one that says no more than that no model gave it is one too",
            vec![
                says(t, "zq"),
                line(
                    "assistant",
                    t + 30.0,
                    json!({"model": "<synthetic>", "content": [{"type": "text", "text": "zq"}]}),
                    json!({}),
                ),
                system(t + 400.0, "zq"),
            ],
            vec![(0, 30)],
        ),
        (
            "the terminal's own lines, notes and summaries begin nothing",
            vec![
                says(t, "<command-name>/clear</command-name>"),
                says(t + 5.0, "<local-command-stdout>zq</local-command-stdout>"),
                says(t + 8.0, "<bash-input>ls</bash-input>"),
                user(t + 9.0, json!({"isMeta": true})),
                user(t + 10.0, json!({"isCompactSummary": true})),
                says(t + 100.0, "zq"),
                ends(t + 130.0),
            ],
            vec![(100, 130)],
        ),
        (
            "a task that ended, told to the session, begins a turn",
            vec![
                user(
                    t,
                    json!({"isMeta": true, "origin": {"kind": "task-notification"}}),
                ),
                ends(t + 40.0),
            ],
            vec![(0, 40)],
        ),
        (
            "a picture with no words does too",
            vec![
                line(
                    "user",
                    t,
                    json!({"role": "user", "content": [{"type": "image", "source": {}}]}),
                    json!({}),
                ),
                ends(t + 15.0),
            ],
            vec![(0, 15)],
        ),
        (
            "what was carried along from another conversation was counted there",
            vec![
                user(t, fork.clone()),
                line(
                    "assistant",
                    t + 50.0,
                    json!({"stop_reason": "end_turn", "content": []}),
                    fork,
                ),
                says(t + 200.0, "zq"),
                ends(t + 210.0),
            ],
            vec![(200, 210)],
        ),
        (
            "a line written a moment late moves nothing",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                result(t + 8.0),
                ends(t + 20.0),
            ],
            vec![(0, 20)],
        ),
        (
            "one of before the turn's end, written after it, begins nothing",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                ends(t + 60.0),
                result(t + 59.0),
                calls(t + 58.0, "Bash"),
                says(t + 660.0, "zq"),
                ends(t + 680.0),
            ],
            vec![(0, 60), (660, 680)],
        ),
        (
            "a clock put back begins anew from there",
            vec![
                says(t, "zq"),
                calls(t + 10.0, "Bash"),
                says(t - 7200.0, "zq"),
                ends(t - 7190.0),
            ],
            vec![(-7200, -7190), (0, 10)],
        ),
        (
            "the turn's length, said after an answer in pieces, is its end",
            vec![
                says(t, "zq"),
                answers(
                    t + 10.0,
                    json!([{"type": "text", "text": "zq"}]),
                    Value::Null,
                ),
                system(t + 12.0, "turn_duration"),
                line("attachment", t + 100.0, Value::Null, json!({})),
            ],
            vec![(0, 12)],
        ),
        (
            "what is no line of a turn, has no time or is no JSON is passed over",
            vec![
                "{\"type\":\"user\",\"timestamp\":".into(),
                says(t, "zq").replace("\"timestamp\"", "\"when\""),
                says(t + 1.0, "zq"),
                "\0\0\0".into(),
                line("progress", t + 5.0, Value::Null, json!({})),
                ends(t + 11.0),
                line("last-prompt", t + 500.0, Value::Null, json!({})),
            ],
            vec![(1, 11)],
        ),
        (
            "a space after each colon, as another writer of JSON puts it",
            [says(t, "zq"), calls(t + 5.0, "Bash"), ends(t + 9.0)]
                .map(|l| l.replace("\":", "\": "))
                .to_vec(),
            vec![(0, 9)],
        ),
    ];
    read_each(&w, &u, t, &cases);
}

#[test]
fn what_runs_in_the_background_counts_when_it_comes_to_its_own_end_within_two_hours() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now() - 6.0 * H;
    let run = "bzq1run";
    // (a turn that leaves something running by its line of 12 seconds, and what comes after its end at 20)
    let after = |begins: Value, more: Vec<String>| {
        let mut v = vec![
            says(t, "zq"),
            calls(t + 10.0, "Bash"),
            back(t + 12.0, "x", begins),
            ends(t + 20.0),
        ];
        v.extend(more);
        v
    };
    let command = || json!({"stdout": "", "backgroundTaskId": run});
    let told = |t: f64, words: String| {
        line(
            "user",
            t,
            json!({"role": "user", "content": words}),
            json!({"origin": {"kind": "task-notification"}}),
        )
    };
    let long = 7200.0;
    let cases: Vec<Case> = vec![
        (
            "a command to its own end; the moment until the session is told does not count",
            after(
                command(),
                vec![
                    over(t + 1820.0, run, "completed"),
                    told(t + 1830.0, note(run, "completed")),
                    ends(t + 1850.0),
                ],
            ),
            vec![(0, 20), (20, 1820), (1830, 1850)],
        ),
        (
            "one that failed worked as well",
            after(command(), vec![over(t + 1820.0, run, "failed")]),
            vec![(0, 20), (20, 1820)],
        ),
        (
            "one that was stopped is a server, or a watch",
            after(
                command(),
                vec![
                    over(t + 1820.0, run, "killed"),
                    told(t + 1830.0, note(run, "killed")),
                    ends(t + 1850.0),
                ],
            ),
            vec![(0, 20), (1830, 1850)],
        ),
        (
            "also one the agent stopped itself, whatever is said of it then",
            after(
                command(),
                vec![
                    says(t + 1000.0, "zq"),
                    back(
                        t + 1010.0,
                        "x",
                        json!({"message": "zq", "task_id": run, "task_type": "local_bash"}),
                    ),
                    ends(t + 1020.0),
                    over(t + 1030.0, run, "completed"),
                ],
            ),
            vec![(0, 20), (1000, 1020)],
        ),
        (
            "two hours at most",
            after(command(), vec![over(t + 12.0 + long, run, "completed")]),
            vec![(0, 20), (20, 7212)],
        ),
        (
            "not a second more",
            after(command(), vec![over(t + 13.0 + long, run, "completed")]),
            vec![(0, 20)],
        ),
        (
            "two of them, and words in between",
            vec![
                says(t, "zq"),
                left(t + 12.0, run),
                left(t + 14.0, "bzq2run"),
                ends(t + 20.0),
                over(t + 600.0, run, "completed"),
                told(t + 601.0, note(run, "completed")),
                ends(t + 630.0),
                over(t + 1800.0, "bzq2run", "completed"),
            ],
            vec![(0, 20), (20, 601), (601, 630), (630, 1800)],
        ),
        (
            "but not the time a question waits for the person",
            vec![
                says(t, "zq"),
                left(t + 12.0, run),
                calls(t + 20.0, "AskUserQuestion"),
                result(t + 500.0),
                ends(t + 520.0),
                over(t + 900.0, run, "completed"),
            ],
            vec![(0, 20), (500, 520), (520, 900)],
        ),
        (
            "a watch",
            after(
                json!({"taskId": run, "timeoutMs": 300000, "persistent": false}),
                vec![over(t + 300.0, run, "completed")],
            ),
            vec![(0, 20), (20, 300)],
        ),
        (
            "a task on a list of things to do is none",
            after(
                json!({"taskId": run, "success": true}),
                vec![over(t + 300.0, run, "completed")],
            ),
            vec![(0, 20)],
        ),
        (
            "a sub-agent not waited for",
            after(
                json!({"isAsync": true, "status": "async_launched", "agentId": run}),
                vec![over(t + 700.0, run, "completed")],
            ),
            vec![(0, 20), (20, 700)],
        ),
        (
            "one woken again",
            after(
                json!({"success": true, "resumedAgentId": run}),
                vec![over(t + 700.0, run, "completed")],
            ),
            vec![(0, 20), (20, 700)],
        ),
        (
            "one waited for has ended with its call",
            after(
                json!({"status": "completed", "agentId": run}),
                vec![over(t + 700.0, run, "completed")],
            ),
            vec![(0, 20)],
        ),
        (
            "its end told only with the words that reach the session",
            after(
                command(),
                vec![told(t + 900.0, note(run, "completed")), ends(t + 930.0)],
            ),
            vec![(0, 20), (20, 900), (900, 930)],
        ),
        (
            "told in the middle of a turn: nothing was quiet",
            vec![
                says(t, "zq"),
                left(t + 12.0, run),
                calls(t + 30.0, "Bash"),
                line(
                    "attachment",
                    t + 40.0,
                    Value::Null,
                    json!({"attachment": {"type": "queued_command", "prompt": note(run, "completed")}}),
                ),
                ends(t + 60.0),
                system(t + 400.0, "zq"),
            ],
            vec![(0, 60)],
        ),
        (
            "words that only speak of an end say none, nor does a word on one that goes on",
            after(
                command(),
                vec![
                    says(t + 300.0, &format!("zq {}", note(run, "completed"))),
                    ends(t + 310.0),
                    over(t + 400.0, run, "running"),
                ],
            ),
            vec![(0, 20), (300, 310)],
        ),
        (
            "a clock put back: what ran before it is not known to run",
            after(
                command(),
                vec![
                    says(t - 7200.0, "zq"),
                    ends(t - 7190.0),
                    over(t + 600.0, run, "completed"),
                ],
            ),
            vec![(-7200, -7190), (0, 20)],
        ),
    ];
    read_each(&w, &u, t, &cases);
}

#[test]
fn what_a_session_left_running_counts_while_it_goes_on_and_is_kept_once_it_ended() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let f = claude_file(&w, "-zq-p", S1);
    let more = |lines: &[String]| add(&f, &format!("{}\n", lines.join("\n")));
    let covered = |u: &Usage| asked(u, "day", "", "")["rows"][0]["covered"].clone();
    put(
        &f,
        &[
            says(now - 1000.0, "zq"),
            left(now - 990.0, "bzq1run"),
            ends(now - 980.0),
        ],
    );
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    assert_eq!(r["rows"][0]["covered"], json!(1000));
    assert_eq!(
        (&r["run"]["from"], &r["run"]["to"]),
        (&json!(now as i64 - 1000), &json!(now as i64))
    );
    assert_eq!(times(&w, S1, now), [(-1000, -980)], "not kept yet");
    // (a deck started anew sees only its end)
    w.later(700.0);
    let u = w.usage(&[]);
    more(&[over(now + 650.0, "bzq1run", "completed")]);
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, now), [(-1000, -980), (-980, 650)]);
    assert_eq!(covered(&u), json!(1650));
    // (one that turns out to be a server: what it was given while it ran is taken back)
    more(&[
        says(now + 660.0, "zq"),
        left(now + 665.0, "bzq2run"),
        ends(now + 670.0),
    ]);
    w.later(600.0);
    u.active_pass().unwrap();
    assert_eq!(covered(&u), json!(1650 + 640));
    more(&[over(now + 1310.0, "bzq2run", "killed")]);
    w.later(100.0);
    u.active_pass().unwrap();
    assert_eq!(covered(&u), json!(1650 + 10));
    // (and so is one of more than two hours)
    more(&[
        says(now + 1400.0, "zq"),
        left(now + 1405.0, "bzq3run"),
        ends(now + 1410.0),
    ]);
    w.set_now(now + 1405.0 + 7200.0);
    u.active_pass().unwrap();
    assert_eq!(covered(&u), json!(1660 + 5 + 7200));
    w.later(61.0);
    u.active_pass().unwrap();
    assert_eq!(covered(&u), json!(1660 + 10));
}

#[test]
fn a_question_just_asked_is_waited_for_by_a_deck_started_anew_too() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let f = claude_file(&w, "-zq-p", S1);
    put(
        &f,
        &[
            says(now - 100.0, "zq"),
            call(now - 90.0, "Bash", "b"),
            call(now - 90.0, "ExitPlanMode", "q"),
        ],
    );
    let id = "0198eeee-0000-7000-8000-0000000000c1";
    let x = codex_file(&w, id);
    put(
        &x,
        &[
            codex_meta(now - 100.0, id, json!({})),
            event(now - 100.0, "task_started"),
            item_of(now - 90.0, "function_call", "request_user_input", "q"),
            item_of(now - 90.0, "function_call", "shell", "b"),
        ],
    );
    u.active_pass().unwrap();
    let r = asked(&w.usage(&[]), "day", "", "");
    assert_eq!(
        (&r["rows"][0]["covered"], &r["rows"][0]["total"]),
        (&json!(10), &json!(20))
    );
    // (the other call's result, then the answer, each in a pass of a deck of its own)
    for (after, call, want) in [
        (20.0, "b", vec![(-100, -90)]),
        (500.0, "q", vec![(-100, -90)]),
    ] {
        add(&f, &format!("{}\n", back(now + after, call, json!({}))));
        let of = item_of(now + after, "function_call_output", "", call);
        add(&x, &format!("{of}\n"));
        w.set_now(now + after + 1.0);
        w.usage(&[]).active_pass().unwrap();
        assert_eq!(times(&w, S1, now), want, "{call}");
        assert_eq!(times(&w, id, now), want, "{call}");
    }
    add(&f, &format!("{}\n", ends(now + 510.0)));
    add(&x, &format!("{}\n", event(now + 510.0, "task_complete")));
    w.usage(&[]).active_pass().unwrap();
    assert_eq!(times(&w, S1, now), [(-100, -90), (500, 510)]);
    assert_eq!(times(&w, id, now), [(-100, -90), (500, 510)]);
}

#[test]
fn of_two_files_of_one_session_the_one_that_knows_more_says_what_goes_on() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let lines = [says(now - 600.0, "zq"), calls(now - 580.0, "Bash")];
    put(&claude_file(&w, "-zq-p", S1), &lines);
    let mut more = lines.to_vec();
    more.push(ends(now - 540.0));
    put(&claude_file(&w, "-zq-q", S1), &more);
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    assert_eq!(r["rows"][0]["covered"], json!(60));
    assert_eq!(r["run"], Value::Null);
    // (one last line in both, and the end of what ran on in one: the same however they are gone through)
    drop((u, w));
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let lines = [
        says(now - 1800.0, "zq"),
        left(now - 1790.0, "bzq1run"),
        ends(now - 1780.0),
    ];
    for (folder, more) in [
        ("-zq-a", None),
        ("-zq-b", Some(over(now - 30.0, "bzq1run", "killed"))),
        ("-zq-c", None),
    ] {
        let mut all = lines.to_vec();
        all.extend(more);
        put(&claude_file(&w, folder, S1), &all);
    }
    u.active_pass().unwrap();
    for _ in 0..32 {
        assert_eq!(asked(&u, "day", "", "")["rows"][0]["covered"], json!(20));
    }
}

#[test]
fn a_codex_turn_is_from_its_start_to_its_end() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now() - 6.0 * H;
    let (one, two, three, four) = (
        "0198eeee-0000-7000-8000-0000000000a1",
        "0198eeee-0000-7000-8000-0000000000a2",
        "0198eeee-0000-7000-8000-0000000000a3",
        "0198eeee-0000-7000-8000-0000000000a4",
    );
    put(
        &codex_file(&w, one),
        &[
            codex_meta(t - 100.0, one, json!({})),
            // (a line before any turn: a thread opened, a setting)
            codex(
                t - 90.0,
                "turn_context",
                json!({"cwd": P2, "model": "gpt-6-sol"}),
            ),
            event(t, "task_started"),
            event(t + 1.0, "user_message"),
            item(t + 10.0, "function_call", "shell"),
            item(t + 40.0, "function_call_output", ""),
            event(t + 60.0, "task_complete"),
            // (a result that comes after the end begins nothing)
            item(t + 70.0, "function_call_output", ""),
            event(t + 200.0, "token_count"),
        ],
    );
    put(
        &codex_file(&w, two),
        &[
            codex_meta(t, two, json!({})),
            event(t, "task_started"),
            item(t + 20.0, "function_call", "request_user_input"),
            item(t + 300.0, "function_call_output", ""),
            event(t + 320.0, "turn_aborted"),
            event(t + 330.0, "token_count"),
        ],
    );
    // (a sub-agent's thread: counted in the session that started it, under its own file's name)
    let from = json!({"source": {"subagent": {"thread_spawn": {"parent_thread_id": one, "depth": 1, "agent_role": "worker"}}}});
    let third = codex_file(&w, three);
    put(
        &third,
        &[
            codex_meta(t + 30.0, three, from),
            event(t + 30.0, "task_started"),
            item(t + 50.0, "function_call", "shell"),
        ],
    );
    u.active_pass().unwrap();
    let sub = third.file_stem().unwrap().to_string_lossy().to_string();
    assert_eq!(times(&w, two, t), [(0, 20), (300, 320)]);
    assert_eq!(
        kept(&w, one, t),
        [(String::new(), 0, 60), (sub.clone(), 30, 50)]
    );
    // (and in a later pass, which does not see its first line again, still a sub-agent's)
    add(&third, &format!("{}\n", event(t + 90.0, "task_complete")));
    u.active_pass().unwrap();
    assert_eq!(kept(&w, one, t), [(String::new(), 0, 60), (sub, 30, 90)]);
    assert!(kept(&w, three, t).is_empty());
    assert!(
        st::within(&w.book, 0, i64::MAX)
            .unwrap()
            .iter()
            .all(|x| x.agent == "codex" && x.folder == P2)
    );
    // (a sub-agent's own sub-agent: of the same session, which its first line names beside the one that started it)
    let deep = json!({"session_id": one, "parent_thread_id": three, "thread_source": "subagent",
        "source": {"subagent": {"thread_spawn": {"parent_thread_id": three, "depth": 2, "agent_role": "worker"}}}});
    put(
        &codex_file(&w, four),
        &[
            codex_meta(t + 35.0, four, deep),
            event(t + 35.0, "task_started"),
            event(t + 95.0, "task_complete"),
        ],
    );
    u.active_pass().unwrap();
    let got = kept(&w, one, t);
    assert_eq!((got.len(), got[2].1, got[2].2), (3, 35, 95), "{got:?}");
    assert!(kept(&w, three, t).is_empty() && kept(&w, four, t).is_empty());
}

#[test]
fn a_stretch_goes_on_in_the_next_pass_and_a_file_written_anew_counts_once() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now() - 2.0 * H;
    let f = claude_file(&w, "-zq-p", S1);
    put(&f, &[says(t, "zq"), calls(t + 10.0, "Bash")]);
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 10)]);
    // (a line not whole yet waits; whole, it makes the same stretch longer)
    let (more, end) = (result(t + 70.0), ends(t + 100.0));
    add(&f, &more[..40]);
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 10)]);
    add(&f, &format!("{}\n", &more[40..]));
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 70)]);
    add(&f, &format!("{end}\n{}\n", says(t + 500.0, "zq")));
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 100)]);
    // (the same lines in another file of that name, and then fewer in it: read from its beginning, nothing twice)
    let text = std::fs::read(&f).unwrap();
    std::fs::rename(&f, w.dir.join("away")).unwrap();
    std::fs::write(&f, &text).unwrap();
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 100)]);
    put(&f, &[says(t, "zq"), ends(t + 30.0), says(t + 600.0, "zq")]);
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 100)]);
    add(&f, &format!("{}\n", ends(t + 640.0)));
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, t), [(0, 100), (600, 640)]);
    // (nothing new: nothing read)
    assert_eq!(u.active_pass().unwrap().files, 0);
}

#[test]
fn a_session_counts_once_with_its_sub_agents_beside_it() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now() - 3.0 * H;
    put(
        &claude_file(&w, "-zq-p", S1),
        &[says(t, "zq"), calls(t + 100.0, "Agent"), ends(t + 700.0)],
    );
    let subs = w
        .dir
        .join(format!("home/.claude/projects/-zq-p/{S1}/subagents"));
    for (name, from, to) in [("agent-a1", 60.0, 900.0), ("agent-b2", 300.0, 1000.0)] {
        let mid = (from + to) / 2.0;
        put(
            &subs.join(format!("{name}.jsonl")),
            &[says(t + from, "zq"), calls(t + mid, "Bash"), ends(t + to)],
        );
    }
    u.active_pass().unwrap();
    assert_eq!(
        kept(&w, S1, t),
        [
            (String::new(), 0, 700),
            ("agent-a1".to_string(), 60, 900),
            ("agent-b2".to_string(), 300, 1000)
        ]
    );
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(
        (
            &d["covered"],
            &d["total"],
            &d["most"],
            &d["sessions"],
            &d["subs"]
        ),
        (
            &json!(1000),
            &json!(1000),
            &json!(1),
            &json!(1),
            &json!(840 + 700)
        )
    );
    let x = &r["open"]["projects"][0]["list"][0];
    assert_eq!((&x["secs"], &x["subs"]), (&json!(1000), &json!(1540)));
}

#[test]
fn what_goes_on_now_counts_to_now_and_is_not_kept() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    put(
        &claude_file(&w, "-zq-p", S1),
        &[says(now - 900.0, "zq"), calls(now - 600.0, "Bash")],
    );
    // (waits for the person; went quiet longer than a pause ago)
    put(
        &claude_file(&w, "-zq-p", S2),
        &[
            says(now - 7200.0, "zq").replace(S1, S2),
            calls(now - 7100.0, "AskUserQuestion").replace(S1, S2),
        ],
    );
    let quiet = PAUSE as f64 / 1000.0 + 1.0;
    put(
        &claude_file(&w, "-zq-p", S3),
        &[
            says(now - quiet - 60.0, "zq").replace(S1, S3),
            calls(now - quiet, "Bash").replace(S1, S3),
        ],
    );
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(d["covered"], json!(100 + 61 + 899), "{d}");
    assert_eq!(r["run"]["to"], json!(now as i64));
    assert_eq!(r["run"]["from"], json!((now - quiet) as i64 - 60));
    assert_eq!(
        times(&w, S1, now),
        [(-900, -600)],
        "only what a file holds is kept"
    );
    // (time goes by and the files are not looked at again: what passed since is neither work nor free)
    w.later(H);
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(
        (&d["covered"], &d["until"]),
        (&json!(1060), &json!(now as i64))
    );
    assert_eq!(
        (&r["seen"], &r["now"]),
        (&json!(now as i64), &json!((now + H) as i64))
    );
    // (looked at again, the command still runs: longer than a pause, it no longer counts)
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    assert_eq!(r["rows"][0]["covered"], json!(100 + 60 + 300));
    assert_eq!(r["run"], Value::Null);
}

#[test]
fn the_figures_of_days_and_weeks() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    // (Tuesday 2026-03-10, noon. Yesterday evening over midnight; this morning two side by side and one of Codex's)
    worked(
        &w,
        &[
            ("claude", S1, P1, at(3, 9, 22, 0), at(3, 10, 2, 30)),
            ("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0)),
            ("claude", S2, P2, at(3, 10, 9, 30), at(3, 10, 11, 0)),
            (
                "codex",
                "zq-thread",
                P2,
                at(3, 10, 10, 30),
                at(3, 10, 10, 45),
            ),
            ("claude", S2, P2, at(3, 5, 12, 0), at(3, 5, 13, 0)),
        ],
    );
    w.book
        .tx(|c| {
            c.execute("INSERT INTO kept (id, title, made, at) VALUES ('k-1', ?, 0, 0)", [format!("{MARKUP}\nline two")])?;
            c.execute("INSERT INTO segs (kept, n, kind, conv, began) VALUES ('k-1', 0, 'claude', ?, 0)", [S1])?;
            c.execute_batch("CREATE TABLE went (kept TEXT, seg INTEGER, n INTEGER, matter TEXT, how TEXT, why TEXT, at REAL)")?;
            for (n, t) in [at(3, 9, 21, 59), at(3, 10, 0, 5), at(3, 10, 9, 0)].iter().enumerate() {
                c.execute("INSERT INTO went (kept, seg, n, at) VALUES ('k-1', 0, ?, ?)", (n as i64, *t))?;
            }
            Ok(())
        })
        .unwrap();
    let r = asked(&u, "day", "", "");
    assert_eq!(r["clock"], json!("2026-03-10 12:00"));
    let rows = r["rows"].as_array().unwrap();
    // (as far back as the first there is: six days)
    let keys: Vec<&str> = rows.iter().map(|x| x["key"].as_str().unwrap()).collect();
    assert_eq!(
        keys,
        [
            "2026-03-10",
            "2026-03-09",
            "2026-03-08",
            "2026-03-07",
            "2026-03-06",
            "2026-03-05"
        ]
    );
    let d = &rows[0];
    let hours = |v: &Value| v.as_f64().unwrap() / H;
    assert_eq!((hours(&d["covered"]), hours(&d["total"])), (4.5, 5.25));
    assert_eq!(
        (&d["most"], &d["sessions"], &d["words"]),
        (&json!(2), &json!(3), &json!(2))
    );
    assert_eq!(
        (&d["longest"]["begins"], &d["longest"]["ends"]),
        (&json!("2026-03-10 00:00"), &json!("2026-03-10 02:30")),
        "cut at midnight"
    );
    assert_eq!(
        (&d["free"]["begins"], &d["free"]["ends"]),
        (&json!("2026-03-10 02:30"), &json!("2026-03-10 09:00"))
    );
    let cell = |h: usize, q: usize| d["cells"][h * 4 + q].clone();
    assert_eq!(d["cells"].as_array().unwrap().len(), 96);
    assert_eq!(
        (cell(2, 1), cell(2, 2), cell(9, 1), cell(9, 2)),
        (json!(1.0), json!(0.0), json!(1.0), json!(2.0))
    );
    assert_eq!(
        (cell(11, 3), cell(12, 0)),
        (json!(0.0), Value::Null),
        "not come yet"
    );
    assert_eq!(
        (&rows[1]["words"], hours(&rows[1]["covered"])),
        (&json!(1), 2.0)
    );
    assert_eq!(
        (&rows[2]["covered"], &rows[2]["longest"]),
        (&json!(0), &Value::Null)
    );
    assert_eq!(
        r["agents"],
        json!([{"agent": "claude", "secs": 8 * 3600}, {"agent": "codex", "secs": 900}])
    );
    // (where today's hours went: the most first; a session by its name in the record, made one line)
    let ps = &r["open"]["projects"];
    assert_eq!(r["open"]["key"], json!("2026-03-10"));
    assert_eq!(
        (&ps[0]["name"], hours(&ps[0]["secs"])),
        (&json!("made-up/proj-one"), 3.5)
    );
    assert_eq!(
        (&ps[1]["name"], hours(&ps[1]["secs"]), &ps[1]["sessions"]),
        (&json!("made-up/proj-two"), 1.75, &json!(2))
    );
    let x = &ps[0]["list"][0];
    assert_eq!(
        (&x["name"], &x["kept"], &x["words"]),
        (
            &json!(format!("{MARKUP} line two")),
            &json!("k-1"),
            &json!(2)
        )
    );
    // (those of another day, by its key; of one that is not there, the newest's)
    assert_eq!(
        asked(&u, "day", "", "2026-03-05")["open"]["projects"][0]["name"],
        json!("made-up/proj-two")
    );
    assert_eq!(
        asked(&u, "day", "", "2025-01-01")["open"]["key"],
        json!("2026-03-10")
    );
    // (one agent only: its own hours, its own words, and which there are to choose from as before)
    let c = asked(&u, "day", "codex", "");
    assert_eq!(
        (hours(&c["rows"][0]["covered"]), &c["rows"][0]["words"]),
        (0.25, &json!(0))
    );
    assert_eq!(
        (&c["agents"], &c["usual"], &c["agent"]),
        (&r["agents"], &Value::Null, &json!("codex"))
    );
    // (weeks from Monday: this one, and the one that holds the 5th)
    let k = asked(&u, "week", "", "2026-03-02");
    let rows = k["rows"].as_array().unwrap();
    assert_eq!(
        (rows.len(), &rows[0]["key"], &rows[1]["key"]),
        (2, &json!("2026-03-09"), &json!("2026-03-02"))
    );
    assert_eq!(
        (hours(&rows[0]["covered"]), hours(&rows[0]["total"])),
        (6.5, 7.25)
    );
    assert_eq!(
        rows[0]["longest"]["begins"],
        json!("2026-03-09 22:00"),
        "not cut at midnight"
    );
    assert_eq!(rows[0]["cells"].as_array().unwrap().len(), 168);
    assert_eq!(
        (
            &rows[0]["cells"][23],
            &rows[0]["cells"][24 + 9],
            &rows[0]["cells"][24 + 12]
        ),
        (&json!(1.0), &json!(1.5), &Value::Null)
    );
    assert_eq!(
        (&k["open"]["key"], hours(&k["open"]["projects"][0]["secs"])),
        (&json!("2026-03-02"), 1.0)
    );
    // (any other words are the usual: the day, all agents)
    let odd = asked(&u, "month", "zq", "<b>");
    assert_eq!((&odd["by"], &odd["agent"]), (&json!("day"), &json!("")));
}

/// The clock of a zone for as long as this lives (its `W` holds the lock every test of this binary takes).
struct Zone(Option<String>);

unsafe extern "C" {
    fn tzset();
}

impl Zone {
    fn new(zone: &str) -> Zone {
        let was = std::env::var("TZ").ok();
        // SAFETY: every test of this binary holds `SERIAL` while it runs, and none starts threads that read it.
        unsafe {
            std::env::set_var("TZ", zone);
            tzset();
        }
        Zone(was)
    }
}

impl Drop for Zone {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe {
            match &self.0 {
                Some(v) => std::env::set_var("TZ", v),
                None => std::env::remove_var("TZ"),
            }
            tzset();
        }
    }
}

#[test]
fn a_day_the_clocks_change_is_as_long_as_it_is() {
    let w = W::new();
    let _zone = Zone::new("America/Los_Angeles");
    let u = w.usage(&[]);
    // (2026-03-08: from 02:00 to 03:00 there is nothing; 2026-11-01: from 01:00 to 02:00 twice)
    w.set_now(at(3, 10, 12, 0));
    worked(&w, &[("claude", S1, P1, at(3, 7, 0, 0), at(3, 9, 0, 0))]);
    let r = asked(&u, "day", "", "");
    let d = r["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == "2026-03-08")
        .unwrap()
        .clone();
    assert_eq!(
        (
            &d["covered"],
            d["to"].as_i64().unwrap() - d["from"].as_i64().unwrap()
        ),
        (&json!(23 * 3600), 23 * 3600)
    );
    let cells = d["cells"].as_array().unwrap();
    for (i, c) in cells.iter().enumerate() {
        assert_eq!(
            *c,
            if (8..12).contains(&i) {
                Value::Null
            } else {
                json!(1.0)
            },
            "{i}"
        );
    }
    assert_eq!(
        (&d["longest"]["begins"], &d["free"]),
        (&json!("2026-03-08 00:00"), &Value::Null)
    );
    w.set_now(at(11, 3, 12, 0));
    let first = at(11, 1, 0, 59) + 60.0;
    worked(&w, &[("claude", S2, P1, first, first + H)]);
    let r = asked(&u, "day", "", "");
    let d = r["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == "2026-11-01")
        .unwrap()
        .clone();
    assert_eq!(
        (
            &d["covered"],
            d["to"].as_i64().unwrap() - d["from"].as_i64().unwrap()
        ),
        (&json!(3600), 25 * 3600)
    );
    let c = d["cells"].as_array().unwrap();
    assert_eq!(
        (&c[3], &c[4], &c[7], &c[8]),
        (&json!(0.0), &json!(0.5), &json!(0.5), &json!(0.0))
    );
}

/// The accounts a test says there are.
struct Signed(Value);

impl api::Accounts for Signed {
    fn accounts_view(&self, _: f64) -> api::Obj {
        self.0.as_object().cloned().unwrap()
    }
    fn agents_view(&self) -> Vec<api::Obj> {
        unimplemented!()
    }
    fn meta_of(&self, _: &api::Obj, _: Option<&api::Obj>, _: f64) -> Value {
        unimplemented!()
    }
    fn acct_confs_put(&self, _: &str, _: &str) {
        unimplemented!()
    }
}

#[test]
fn what_is_usually_free_and_what_an_allowance_leaves() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    let now = w.now();
    // (at work from 08:00 to 20:00 on each of the six days before today; today from 08:00 on)
    let mut spans: Vec<(&str, &str, &str, f64, f64)> = (4..10)
        .map(|d| ("claude", S1, P1, at(3, d, 8, 0), at(3, d, 20, 0)))
        .collect();
    spans.push(("claude", S1, P1, at(3, 10, 8, 0), now));
    worked(&w, &spans);
    let r = asked(&u, "week", "", "");
    let usual = &r["usual"];
    // (the 4th is no whole day: it is where the record begins)
    assert_eq!(
        (&usual["days"], &usual["covered"], &usual["free"]),
        (&json!(5), &json!(12 * 3600), &json!(12 * 3600))
    );
    assert_eq!(usual["ranges"], json!([[20, 8]]));
    assert_eq!(
        (&usual["hours"][7], &usual["hours"][8]),
        (&json!(0.0), &json!(1.0))
    );
    assert_eq!(r["limits"], json!([]), "no accounts here");
    // (three days go by unread: what is not known of them does not make the usual day an idler one)
    w.later(3.0 * 86400.0);
    assert_eq!(&asked(&u, "day", "", "")["usual"], usual);
    w.set_now(now);

    // (the week's allowance: 40 % used in four days, in which 48 hours were worked)
    let week = |pct: f64, gone: f64, heard: f64| {
        json!({"kind": "claude", "at": now - heard, "limits": [
            {"k": "5h", "mins": 300, "pct": 99, "resets": now + 60.0},
            {"k": "7d", "mins": 10080, "pct": pct, "resets": now + 7.0 * 86400.0 - gone}]})
    };
    let left = |accounts: Value| {
        u.accounts.set(Some(Arc::new(Signed(accounts))));
        asked(&u, "day", "", "")["limits"].clone()
    };
    let day = 86400.0;
    let v = left(json!({"claude:a": week(40.0, 4.0 * day, 0.0)}));
    assert_eq!(
        (&v[0]["agent"], &v[0]["pct"], &v[0]["secs"]),
        (&json!("claude"), &json!(40.0), &json!(48 * 3600))
    );
    assert_eq!(
        (&v[0]["left"], &v[0]["left_secs"]),
        (&json!(30.0), &json!(36 * 3600)),
        "{v}"
    );
    assert_eq!(v[0]["anew"], json!("2026-03-13 12:00"));
    // (used faster than it lasts: when it is over)
    let v = left(json!({"claude:a": week(80.0, 4.0 * day, 0.0)}));
    assert_eq!(
        (&v[0]["out"], &v[0]["ends"], &v[0]["left"]),
        (&json!(now + day), &json!("2026-03-11 12:00"), &Value::Null)
    );
    // (too early, too little, heard of too long ago: only what is known, and why; over: nothing; two of one agent:
    // nothing)
    let mut stale = week(40.0, 4.0 * day, 0.0);
    stale["limits"][1]["at"] = json!(now - 2.0 * day);
    for (what, a, why) in [
        ("little used", week(9.0, 4.0 * day, 0.0), "little"),
        ("just begun", week(40.0, 0.9 * day, 0.0), "little"),
        ("heard of long ago", week(40.0, 4.0 * day, 1.1 * day), "old"),
        (
            "the other window heard of now, this one two days ago",
            stale,
            "old",
        ),
        (
            "over by what was heard of twenty hours ago",
            week(95.0, 4.0 * day, 20.0 * H),
            "old",
        ),
        (
            "of a clock that is ahead",
            week(40.0, 4.0 * day, -2.0 * H),
            "old",
        ),
    ] {
        let v = left(json!({"claude:a": a}));
        assert!(
            v[0]["pct"].is_number() && v[0].get("left").is_none() && v[0].get("out").is_none(),
            "{what}: {v}"
        );
        assert_eq!(v[0]["why"], json!(why), "{what}");
    }
    // (used up is used up, whenever it was heard of)
    let v = left(json!({"claude:a": week(100.0, 4.0 * day, 20.0 * H)}));
    assert!(v[0]["out"].as_f64().unwrap() <= now, "{v}");
    // (a window of a month is no week's)
    let mut month = week(40.0, 4.0 * day, 0.0);
    month["limits"][1]["mins"] = json!(43200);
    assert_eq!(left(json!({"claude:a": month})), json!([]));
    let idle = json!({"kind": "codex", "at": now, "limits": [{"k": "7d", "mins": 10080, "pct": 40, "resets": now + 3.0 * day}]});
    let v = left(json!({"codex:a": idle}));
    assert!(v[0].get("left").is_none(), "no hours of it here: {v}");
    assert_eq!(
        left(json!({"claude:a": week(40.0, 8.0 * day, 0.0)})),
        json!([])
    );
    let two =
        json!({"claude:a": week(40.0, 4.0 * day, 0.0), "claude:b": week(10.0, 4.0 * day, 0.0)});
    assert_eq!(left(two), json!([]));
    // (one agent asked for: its own only)
    u.accounts.set(Some(Arc::new(Signed(
        json!({"claude:a": week(40.0, 4.0 * day, 0.0)}),
    ))));
    assert_eq!(asked(&u, "day", "codex", "")["limits"], json!([]));
    // (its files read from a second folder too, whose hours may be another account's: what is left, in no hours)
    let mut both = u.clone();
    let mut from = w.sources();
    from.claude.push(w.dir.join("home/.claude-two"));
    both.sources = Some(Arc::new(from));
    let r = asked(&both, "day", "", "");
    let v = &r["limits"][0];
    assert_eq!(
        (&v["left"], v.get("left_secs")),
        (&json!(30.0), None),
        "{v}"
    );
    let text = report::text_of(&r);
    assert!(text.contains("about 30% is left then."), "{text}");
    // (the hours of its whole window must be known: the record begun within it says no pace)
    w.book
        .tx(|c| st::clear_in(c, &[], now - 3.0 * day))
        .unwrap();
    worked(&w, &[("claude", S1, P1, now - 2.0 * day, now - 1.0 * day)]);
    let v = asked(&u, "day", "", "")["limits"].clone();
    assert!(v[0].get("left").is_none(), "{v}");
}

#[test]
fn nothing_is_read_while_the_plugin_is_off_and_what_is_too_old_is_not_there() {
    let w = W::new();
    let mut u = w.usage(&[]);
    let now = w.now();
    let f = |i: usize| claude_file(&w, "-zq-p", &format!("0a1b2c3d-0000-4000-9000-{i:012}"));
    let old = now - (KEEP_DAYS + 3) as f64 * 86400.0;
    put(&f(0), &[says(old, "zq"), ends(old + 60.0)]);
    aged(&f(0), old + 60.0);
    // (lines from before the days kept, in a file written since)
    put(
        &f(1),
        &[
            says(old, "zq"),
            ends(old + 60.0),
            says(now - 100.0, "zq"),
            ends(now - 40.0),
        ],
    );
    let p = u.active_pass().unwrap();
    assert_eq!((p.files, p.counted), (1, 1));
    assert_eq!(times(&w, "", now), [(-100, -40)]);
    // (more than one pass reads: the newest first, the rest in the next ones; said meanwhile)
    for i in 2..6 {
        let t = now - 1000.0 * i as f64;
        put(&f(i), &[says(t, "zq"), ends(t + 10.0)]);
        aged(&f(i), t);
    }
    u.read_most = std::fs::metadata(f(2)).unwrap().len();
    let p = u.active_pass().unwrap();
    assert!(p.behind && u.active_status().behind);
    let r = asked(&u, "day", "", "");
    assert_eq!(r["read"]["behind"], json!(true));
    assert!(r["read"]["bytes"].as_u64() < r["read"]["of"].as_u64());
    assert!(report::text_of(&r).contains("Still reading the conversation files"));
    for _ in 0..8 {
        u.active_pass().unwrap();
    }
    assert!(!u.active_status().behind);
    assert_eq!(st::within(&w.book, 0, i64::MAX).unwrap().len(), 5);
    // (days go by: what is past the days kept goes)
    w.later(KEEP_DAYS as f64 * 86400.0);
    u.active_pass().unwrap();
    assert_eq!(
        st::within(&w.book, 0, i64::MAX).unwrap().len(),
        5,
        "the last day kept"
    );
    w.later(2.0 * 86400.0);
    u.active_pass().unwrap();
    assert!(st::within(&w.book, 0, i64::MAX).unwrap().is_empty());
    // (off: what comes is not read; on again, it is)
    let t = w.now() - 50.0;
    put(&f(7), &[says(t, "zq"), ends(t + 10.0)]);
    if let Some(h) = u.rest() {
        h.join().unwrap();
    }
    let p = u.active_pass().unwrap();
    assert_eq!((p.files, p.bytes), (0, 0));
    assert!(st::within(&w.book, 0, i64::MAX).unwrap().is_empty());
    let u = w.usage(&[]);
    u.active_pass().unwrap();
    assert_eq!(times(&w, "", t), [(0, 10)]);
}

#[test]
fn nothing_is_told_of_what_is_not_read_yet() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let mut u = w.usage(&[]);
    let now = w.now();
    // (a file a day, at work from 08:00 to 20:00; today to 11:50)
    let mut size = 0;
    for d in 3..=10 {
        let f = claude_file(&w, "-zq-p", &format!("0a1b2c3d-0000-4000-9000-{d:012}"));
        let last = if d == 10 { 23 } else { 72 };
        let mut lines = vec![says(at(3, d, 8, 0), "zq")];
        lines.extend((1..last).map(|i| calls(at(3, d, 8, 0) + 600.0 * i as f64, "Bash")));
        lines.push(ends(at(3, d, 8, 0) + 600.0 * last as f64));
        let id = format!("0a1b2c3d-0000-4000-9000-{d:012}");
        put(
            &f,
            &lines.iter().map(|l| l.replace(S1, &id)).collect::<Vec<_>>(),
        );
        aged(&f, at(3, d, 8, 0) + 600.0 * last as f64);
        size = size.max(std::fs::metadata(&f).unwrap().len());
    }
    let day = 86400.0;
    let signed = |u: &Usage| {
        u.accounts.set(Some(Arc::new(Signed(
            json!({"claude:a": {"kind": "claude", "at": now,
            "limits": [{"k": "7d", "mins": 10080, "pct": 40, "resets": now + 3.0 * day}]}}),
        ))))
    };
    signed(&u);
    // (before anything is read: no row, and no day without work)
    let r = asked(&u, "day", "", "");
    assert_eq!(
        (&r["rows"], &r["read"]["behind"], &r["limits"], &r["usual"]),
        (&json!([]), &json!(true), &json!([]), &Value::Null)
    );
    assert!(report::text_of(&r).ends_with("Nothing is read yet: ask again in a minute."));
    // (a part of it: figures, that will grow; also said by a deck started anew that has not read on yet)
    u.read_most = 2 * size;
    u.active_pass().unwrap();
    let anew = w.usage(&[]);
    signed(&anew);
    for u in [&u, &anew] {
        let r = asked(u, "day", "", "");
        assert_eq!(r["read"]["behind"], json!(true));
        assert_eq!(r["rows"][0]["covered"], json!(23 * 600));
        assert_eq!(
            (&r["usual"], &r["rows"][0]["free"]),
            (&Value::Null, &Value::Null)
        );
        let v = &r["limits"][0];
        assert_eq!((&v["why"], v.get("left")), (&json!("reading"), None), "{v}");
    }
    for _ in 0..8 {
        u.active_pass().unwrap();
    }
    for u in [&u, &anew] {
        let r = asked(u, "day", "", "");
        assert_eq!(r["read"]["behind"], json!(false));
        assert_eq!(r["rows"][0]["free"]["begins"], json!("2026-03-10 00:00"));
        assert_eq!(
            (&r["usual"]["days"], &r["usual"]["covered"]),
            (&json!(6), &json!(12 * 3600))
        );
        assert!(r["limits"][0]["left"].is_number(), "{}", r["limits"]);
    }
}

#[test]
fn a_record_whose_counts_were_cleared_before_there_were_hours_begins_there() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    usage::store::meta_set(&w.book, "cleared", &format!("{}", at(3, 10, 11, 0))).unwrap();
    put(
        &claude_file(&w, "-zq-p", S1),
        &[
            says(at(3, 10, 9, 0), "zq"),
            ends(at(3, 10, 9, 10)),
            says(at(3, 10, 11, 10), "zq"),
            ends(at(3, 10, 11, 20)),
        ],
    );
    went(
        &w,
        &[("k-1", 0, "claude", S1)],
        &[("k-1", 0, at(3, 10, 9, 0)), ("k-1", 0, at(3, 10, 11, 10))],
    );
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(
        (r["rows"].as_array().unwrap().len(), &d["begins"]),
        (1, &json!("2026-03-10 11:00"))
    );
    assert_eq!(
        (&d["covered"], &d["words"], &d["free"]["begins"]),
        (&json!(600), &json!(1), &json!("2026-03-10 11:20"))
    );
}

/// Sessions of the deck's record as the conversations they went on in (session, its how many-eth, agent, id), and the
/// words said in them (session, conversation, when).
fn went(w: &W, segs: &[(&str, i64, &str, &str)], words: &[(&str, i64, f64)]) {
    w.book
        .tx(|c| {
            for (k, n, kind, conv) in segs {
                c.execute("INSERT OR IGNORE INTO kept (id, title, made, at) VALUES (?, 'zq', 0, 0)", [k])?;
                c.execute("INSERT INTO segs (kept, n, kind, conv, began) VALUES (?, ?, ?, ?, 0)", (k, n, kind, conv))?;
            }
            c.execute_batch("CREATE TABLE went (kept TEXT, seg INTEGER, n INTEGER, matter TEXT, how TEXT, why TEXT, at REAL)")?;
            for (i, (k, seg, t)) in words.iter().enumerate() {
                c.execute("INSERT INTO went (kept, seg, n, at) VALUES (?, ?, ?, ?)", (k, seg, i as i64, t))?;
            }
            Ok(())
        })
        .unwrap();
}

/// The folders the deck's record has sessions of `went` in.
fn housed(w: &W, folders: &[(&str, &str)]) {
    w.book
        .tx(|c| {
            for (k, folder) in folders {
                c.execute("UPDATE kept SET folder = ? WHERE id = ?", [folder, k])?;
            }
            Ok(())
        })
        .unwrap();
}

/// The words of `went` as the record holds them: the text T of the I-th.
fn worded(w: &W, texts: &[(usize, &str)]) {
    w.book
        .tx(|c| {
            for (i, t) in texts {
                c.execute(
                    "INSERT INTO said (kept, seg, n, who, text, at) SELECT kept, seg, n, 'user', ?, at FROM went WHERE n = ?",
                    (t, *i as i64),
                )?;
            }
            Ok(())
        })
        .unwrap();
}

/// A page of Sturnus before the person from A to B (seconds), as the deck keeps it.
fn seen(w: &W, a: f64, b: f64) {
    let ms = |t: f64| (t * 1000.0).round() as i64;
    w.book.tx(|c| st::there_in(c, &[(ms(a), ms(b))])).unwrap();
}

/// U switched off by a deck that ends before its record could be told of it: what it writes goes to a record of no
/// account, and what its process knew is forgotten.
fn rest_and_die(w: &W, u: &Usage) {
    let mut u = u.clone();
    let nowhere = sturnus_store::Book::new(Some(&w.dir.join("state/nowhere.db"))).unwrap();
    u.book = Arc::new(nowhere);
    usage::store::make_tables(&u.book).unwrap();
    u.rest().unwrap().join().unwrap();
    *u.work.rested() = None;
}

/// The stretches kept of a page being before the person, in seconds after T.
fn kept_there(w: &W, t: f64) -> Vec<(i64, i64)> {
    let secs = |x: i64| ((x as f64) / 1000.0 - t).round() as i64;
    let mut v = st::there(&w.book, 0, i64::MAX).unwrap();
    v.sort();
    v.into_iter().map(|x| (secs(x.0), secs(x.1))).collect()
}

#[test]
fn the_persons_time_beside_the_agents() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    // (Tuesday 2026-03-10, noon: one session from nine to eleven, another of Codex's from ten to twelve; yesterday one
    // over midnight)
    worked(
        &w,
        &[
            ("claude", S1, P1, at(3, 9, 23, 0), at(3, 10, 1, 0)),
            ("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 11, 0)),
            ("codex", "zq-thread", P2, at(3, 10, 10, 0), at(3, 10, 12, 0)),
        ],
    );
    // (said yesterday at 23:00 and today at 0:01, a stretch of its own each; at 9:00 and 9:08 to the first; at 10:00
    // to the second. A page before them from 9:10 to 9:20, and from 11:30 to 11:40 with nothing said)
    went(
        &w,
        &[("k-1", 0, "claude", S1), ("k-2", 0, "codex", "zq-thread")],
        &[
            ("k-1", 0, at(3, 9, 23, 0)),
            ("k-1", 0, at(3, 10, 0, 1)),
            ("k-1", 0, at(3, 10, 9, 0)),
            ("k-1", 0, at(3, 10, 9, 8)),
            ("k-2", 0, at(3, 10, 10, 0)),
        ],
    );
    seen(&w, at(3, 10, 9, 10), at(3, 10, 9, 20));
    seen(&w, at(3, 10, 11, 30), at(3, 10, 11, 40));
    let r = asked(&u, "day", "", "");
    let (d, y) = (&r["rows"][0], &r["rows"][1]);
    // (0:00–0:01, 8:58–9:20, 9:58–10:00, 11:30–11:40; of the first its beginning is yesterday's)
    assert_eq!(d["person"], json!(60 * (1 + 22 + 2 + 10)));
    assert_eq!(y["person"], json!(60 * (2 + 1)));
    // (at work 0:00–1:00 and 9:00–12:00; with them there in it: 1, 20, 2 and 10 minutes)
    assert_eq!(
        (&d["covered"], &d["total"]),
        (&json!(4 * 3600), &json!(5 * 3600))
    );
    assert_eq!(
        (&d["both"], &d["alone"]),
        (&json!(60 * 33), &json!(4 * 3600 - 60 * 33))
    );
    // (the longest by themselves: from ten until they looked at the page again)
    assert_eq!(
        (&d["alone_longest"]["begins"], &d["alone_longest"]["ends"]),
        (&json!("2026-03-10 10:00"), &json!("2026-03-10 11:30"))
    );
    // (the strip's quarter hours: 8:45, 9:00, 9:15, 9:45; what has not come is not known)
    let cell = |h: usize, q: usize| d["there"][h * 4 + q].clone();
    assert_eq!(d["there"].as_array().unwrap().len(), 96);
    assert_eq!(
        [cell(8, 3), cell(9, 0), cell(9, 1), cell(9, 3), cell(11, 2)],
        [json!(120), json!(900), json!(300), json!(120), json!(600)]
    );
    assert_eq!((cell(10, 0), cell(12, 0)), (json!(0), Value::Null));
    assert_eq!(
        d["there"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_i64)
            .sum::<i64>(),
        d["person"].as_i64().unwrap()
    );
    assert_eq!(d["partly"], json!(false));
    // (whose it was: the first's until the last thing said to it and what followed, the second's before what was said
    // to it; nothing said in the last: nobody's)
    let ps = &r["open"]["projects"];
    let by = |name: &str| {
        let p = ps
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap();
        assert_eq!(p["person"], p["list"][0]["person"]);
        p["person"].clone()
    };
    assert_eq!(by("made-up/proj-one"), json!(60 * 23));
    assert_eq!(by("made-up/proj-two"), json!(60 * 2));
    assert_eq!(
        (&r["open"]["person"], &r["open"]["apart"]),
        (&d["person"], &json!(600))
    );
    // (of one agent: what was spent on its sessions)
    let c = asked(&u, "day", "codex", "");
    let d = &c["rows"][0];
    assert_eq!((&d["person"], &d["words"]), (&json!(120), &json!(1)));
    assert_eq!((&d["both"], &d["alone"]), (&json!(0), &d["covered"]));
    assert_eq!(c["open"]["apart"], json!(0));
    // (by week: the hours of the week, both days added up)
    let r = asked(&u, "week", "", "");
    let d = &r["rows"][0];
    assert_eq!(d["person"], json!(60 * (3 + 35)));
    assert_eq!(d["there"].as_array().unwrap().len(), 168);
    assert_eq!(d["there"][24 + 9], json!(60 * 20 + 120));
    assert_eq!(d["there"][23], json!(60));
}

#[test]
fn what_was_put_there_for_them_is_not_the_persons() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    worked(&w, &[("claude", S1, P1, at(3, 10, 8, 0), at(3, 10, 11, 0))]);
    let t = |h: i32, m: i32| at(3, 10, h, m);
    went(
        &w,
        &[("k-1", 0, "claude", S1), ("k-2", 0, "claude", S2)],
        &[
            ("k-1", 0, t(8, 0)),
            ("k-1", 0, t(8, 30)),
            ("k-1", 0, t(9, 0)),
            ("k-1", 0, t(9, 30)),
            ("k-1", 0, t(10, 0)),
            ("k-1", 0, t(10, 30)),
            // (a plan's run at 7:00: its own words, then the person's an hour later)
            ("k-2", 0, t(7, 0) + 2.0),
            ("k-2", 0, t(8, 1)),
            // (mail an agent's hook handed on)
            ("k-1", 0, t(10, 50)),
        ],
    );
    worded(
        &w,
        &[
            (0, "zq what the person said, of [amail] too"),
            (1, "[amail] zq new"),
            (2, "\n  [amail] zq new"),
            (3, "<hook_prompt hook_run_id=\"zq\">zq"),
            (4, "<codex_internal_context>zq"),
            (5, "<recommended_plugins>zq"),
            (6, "zq every morning"),
            (7, "zq and then"),
            (
                8,
                "Stop hook feedback:\n[amail] 1 new message for you (zq):\n- from zq at 10:50: zq",
            ),
        ],
    );
    w.book
        .tx(|c| {
            c.execute(
                "INSERT INTO plan_runs (plan, kept, at) VALUES ('p-1', 'k-2', ?)",
                [t(7, 0)],
            )?;
            Ok(())
        })
        .unwrap();
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!((&d["words"], &d["person"]), (&json!(2), &json!(180)));
    // (told from the words alone, for when a page was before them is kept from noon on only)
    assert_eq!(d["partly"], json!(true));
    // (a record of before the words were kept has none, and says nothing)
    w.book
        .tx(|c| Ok(c.execute_batch("DROP TABLE went")?))
        .unwrap();
    let r = asked(&u, "day", "", "");
    assert_eq!(
        (&r["rows"][0]["words"], &r["rows"][0]["person"]),
        (&json!(0), &json!(0))
    );
}

/// What Sturnus typed by itself and what the clock opened a session with is not the person's; what they said after it,
/// what they sent by a press, and words that only look like an agent's own are.
#[test]
fn what_sturnus_and_the_clock_say_is_not_the_persons() {
    use sturnus_deck::deck_said::{self, Kind};
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    worked(&w, &[("claude", S1, P1, at(3, 10, 1, 0), at(3, 10, 11, 0))]);
    let long =
        |what: &str| format!("zq {what}: words of more than forty characters, made up for this");
    // (what a plan says, longer than what is written down of it)
    let plan = |end: &str| {
        format!(
            "zq plan: {}{end}",
            "look at the notes of the day. ".repeat(8)
        )
    };
    // (the session, when, the words, what Sturnus wrote down of them, and whether they are the person's)
    let said: Vec<(&str, f64, String, Option<Kind>, bool)> = vec![
        // (begun by the clock: noted a moment after its words; asked on by the person soon after)
        (
            "k-clock",
            at(3, 10, 2, 0) - 0.1,
            "zq every morning".into(),
            None,
            false,
        ),
        (
            "k-clock",
            at(3, 10, 2, 1) + 30.0,
            "zq and what of this".into(),
            None,
            true,
        ),
        (
            "k-clock",
            at(3, 10, 2, 5),
            "zq every morning".into(),
            None,
            true,
        ),
        // (a plan's long words open the session it began, once: said there again, or said with another end, they are
        // the person's)
        (
            "k-plan",
            at(3, 10, 0, 10),
            plan("one"),
            Some(Kind::Clock),
            false,
        ),
        ("k-plan", at(3, 10, 0, 40), plan("one"), None, true),
        ("k-plan", at(3, 10, 0, 45), plan("two"), None, true),
        // (a run the record no longer has, its plan deleted: known by what was written down as it was said)
        (
            "k-older",
            at(3, 10, 1, 0),
            " zq every\n morning ".into(),
            Some(Kind::Clock),
            false,
        ),
        ("k-own", at(3, 10, 3, 0), "zq first".into(), None, true),
        (
            "k-own",
            at(3, 10, 3, 1),
            "zq every morning".into(),
            None,
            true,
        ),
        (
            "k-team",
            at(3, 10, 4, 0),
            long("team"),
            Some(Kind::Team),
            false,
        ),
        (
            "k-asked",
            at(3, 10, 5, 0),
            long("asked"),
            Some(Kind::Session),
            false,
        ),
        ("k-asked", at(3, 10, 5, 9), long("more"), None, true),
        (
            "k-limit",
            at(3, 10, 6, 0),
            long("go on"),
            Some(Kind::GoOn),
            false,
        ),
        (
            "k-queue",
            at(3, 10, 7, 0),
            long("queued"),
            Some(Kind::Queue),
            false,
        ),
        (
            "k-press",
            at(3, 10, 8, 0),
            long("draft"),
            Some(Kind::Draft),
            true,
        ),
        (
            "k-press",
            at(3, 10, 8, 9),
            long("brief"),
            Some(Kind::Task),
            true,
        ),
        (
            "k-press",
            at(3, 10, 9, 0),
            "<hook_prompt_config> zq how is this set?".into(),
            None,
            true,
        ),
        (
            "k-press",
            at(3, 10, 9, 9),
            "<hook_prompt>zq".into(),
            None,
            false,
        ),
    ];
    let mut sessions: Vec<&str> = said.iter().map(|x| x.0).collect();
    sessions.dedup();
    let segs: Vec<(&str, i64, &str, &str)> =
        sessions.iter().map(|k| (*k, 0, "claude", *k)).collect();
    let words: Vec<(&str, i64, f64)> = said.iter().map(|x| (x.0, 0, x.1)).collect();
    went(&w, &segs, &words);
    let texts: Vec<(usize, &str)> = said
        .iter()
        .enumerate()
        .map(|(i, x)| (i, x.2.as_str()))
        .collect();
    worded(&w, &texts);
    deck_said::make_table(&w.book).unwrap();
    for (kept, t, text, kind, _) in &said {
        if let Some(kind) = kind {
            deck_said::put(&w.book, *kind, kept, text, *t).unwrap();
        }
    }
    w.book
        .tx(|c| {
            c.execute(
                "INSERT INTO plan_runs (plan, kept, at) VALUES ('p-1', 'k-clock', ?)",
                [at(3, 10, 2, 0)],
            )?;
            Ok(())
        })
        .unwrap();
    // (each two minutes and more from the next: by when it was said they are told apart)
    let r = asked(&u, "day", "", "");
    let theirs = said.iter().filter(|x| x.4).count();
    assert_eq!(r["rows"][0]["words"], json!(theirs));
    let quarter = |t: f64| ((t - at(3, 10, 0, 0) - 1.0) / 900.0) as usize;
    let there = &r["rows"][0]["there"];
    for (kept, t, text, _, theirs) in &said {
        // (what lies within ten minutes of the person's own is theirs anyway)
        if *theirs || !said.iter().any(|x| x.4 && (x.1 - t).abs() < 750.0) {
            assert_eq!(there[quarter(*t)] != json!(0), *theirs, "{kept}: {text}");
        }
    }
}

/// When a page was before the person, as the pages tell it by the deck's clock, is kept as stretches: each where it was,
/// one that goes on from another as one, one told twice once; nothing of before the counts were cleared, nor of a time
/// the plugin was switched off, however that came to be known.
#[test]
fn the_pages_time_is_kept_as_stretches() {
    let w = W::new();
    let u = w.usage(&[]);
    let t = w.now();
    // (THERE: from and to of each stretch, in seconds after T; how many of them the deck says that it has)
    let page = |u: &Usage, there: Value, by: &str| -> Value {
        let after = |x: &Value| match x.as_array().map(Vec::as_slice) {
            Some([Value::Number(a), Value::Number(b)]) => {
                json!([t + a.as_f64().unwrap(), t + b.as_f64().unwrap()])
            }
            _ => x.clone(),
        };
        let there = match &there {
            Value::Array(v) => v.iter().map(after).collect(),
            v => v.clone(),
        };
        // (told by itself, there is nothing else in the batch)
        let a = w.act(u, json!({"do": "views", "views": [], "there": there}), by);
        assert_eq!(
            (&a["ok"], &a["taken"], &a["now"]),
            (&json!(true), &json!(0), &json!(w.now()))
        );
        a["there"].clone()
    };
    let since = || -> f64 {
        let v = usage::store::meta(&w.book, "there_since").unwrap();
        v.unwrap().parse().unwrap()
    };
    assert_eq!(since(), t);
    // (half a minute after half a minute is one stretch, also a second apart; three seconds of nothing begin another)
    w.later(30.0);
    assert_eq!(page(&u, json!([[0, 30]]), "a"), json!(1));
    w.later(40.0);
    assert_eq!(page(&u, json!([[31, 60], [63, 70]]), "a"), json!(2));
    assert_eq!(kept_there(&w, t), [(0, 60), (63, 70)]);
    // (told of late, each where it was; told again, for the answer was lost, the same time; a second browser at the same
    // time adds none)
    w.later(200.0);
    page(&u, json!([[160, 170], [235, 240]]), "a");
    page(&u, json!([[160, 170], [235, 270]]), "a");
    page(&u, json!([[240, 260]]), "b");
    let four = [(0, 60), (63, 70), (160, 170), (235, 270)];
    assert_eq!(kept_there(&w, t), four);
    // (one not over yet by this clock ends now. What is no such time is passed over, the rest of the batch taken: what
    // lies ahead, goes backwards, is longer than a stay or no two numbers)
    w.later(4000.0);
    let odd = json!([
        [4265, 4274], [4280, 4290], [4268, 4276], [9, 5], [3, 3], [2400, 4250], ["9", "3"], [9], null, {"a": 1},
        [4250, 4266],
    ]);
    assert_eq!(page(&u, odd, "c"), json!(11));
    assert_eq!(kept_there(&w, t)[4..], [(4250, 4270)]);
    for none in [json!([]), json!(null), json!("zq"), json!({"0": [9, 3]})] {
        assert_eq!(page(&u, none, "d"), json!(0));
    }
    assert_eq!(kept_there(&w, t).len(), 5);
    // (no more of one batch than `BATCH_MOST`: the answer says so, and the page tells the rest again)
    let many: Vec<Value> = (0..130)
        .map(|i| json!([1000 + 10 * i, 1005 + 10 * i]))
        .collect();
    assert_eq!(page(&u, json!(many), "e"), json!(usage::BATCH_MOST));
    let kept = kept_there(&w, t);
    assert_eq!((kept.len(), kept[4 + 99]), (5 + 100, (1990, 1995)));
    // (nor what was over a day ago)
    w.later(86_400.0);
    page(&u, json!([[4240, 4245], [4280, 4285]]), "a");
    assert_eq!(kept_there(&w, t)[5 + 99..], [(4250, 4270), (4280, 4285)]);
    // (cleared with the counts, and whole again from then on: of what another tab tells next, only what was after it)
    w.act(&u, json!({"do": "clear", "sure": true}), "a");
    assert_eq!(kept_there(&w, t), []);
    let cleared = w.now();
    let told = |u: &Usage, from: f64, to: f64| {
        let x = cleared - t;
        page(u, json!([[x + from, x + to]]), "b");
    };
    assert_eq!(since(), cleared);
    w.later(5.0);
    told(&u, -55.0, -45.0);
    told(&u, -25.0, 5.0);
    assert_eq!(kept_there(&w, cleared), [(0, 5)]);
    // (the deck started anew: what a page could tell nobody meanwhile is taken)
    w.later(100.0);
    let u = w.usage(&[]);
    w.later(5.0);
    told(&u, 80.0, 110.0);
    assert_eq!(kept_there(&w, cleared), [(0, 5), (80, 110)]);
    // (switched off, and on again a moment later: of a tab's time that goes on through both, all but that moment)
    u.rest().unwrap().join().unwrap();
    w.later(1.0);
    let u = w.usage(&[]);
    w.later(9.0);
    told(&u, 105.0, 120.0);
    assert_eq!(kept_there(&w, cleared), [(0, 5), (80, 110), (111, 120)]);
    // (and then the deck started anew, before the part's first pass: it was on in between)
    w.later(10.0);
    let u = w.usage(&[]);
    told(&u, 105.0, 130.0);
    assert_eq!(kept_there(&w, cleared), [(0, 5), (80, 110), (111, 130)]);
    // (switched off as the deck went down: that process is gone, the record says so)
    w.later(10.0);
    let off = w.now();
    usage::store::meta_set(&w.book, "bot_closed", &format!("{off}")).unwrap();
    w.later(10.0);
    let u = w.usage(&[]);
    w.later(10.0);
    told(&u, 125.0, 160.0);
    let four = [(0, 5), (80, 110), (111, 140), (150, 160)];
    assert_eq!(kept_there(&w, cleared), four);
    // (switched off and on again before the record could be told of it)
    let busy = u.working();
    let rest = u.rest().unwrap();
    w.later(10.0);
    let on = w.usage(&[]);
    drop(busy);
    rest.join().unwrap();
    w.later(10.0);
    told(&on, 155.0, 180.0);
    assert_eq!(kept_there(&w, cleared)[..4], four);
    assert_eq!(kept_there(&w, cleared)[4..], [(170, 180)]);
    // (nor could its record ever be told of it, for that process ended: the mail home says so, until it is on again)
    w.later(10.0);
    assert_eq!(cli::noted_off(&w.mail), None);
    rest_and_die(&w, &on);
    assert_eq!(cli::noted_off(&w.mail), Some(w.now()));
    w.later(1800.0);
    let u = w.usage(&[]);
    assert_eq!(cli::noted_off(&w.mail), None);
    w.later(10.0);
    // (told by a page that could not reach the deck before any of it: what it was on)
    told(&u, 171.0, 1970.0);
    told(&u, 1975.0, 2000.0);
    assert_eq!(kept_there(&w, cleared)[..4], four);
    assert_eq!(kept_there(&w, cleared)[4..], [(170, 190), (1990, 2000)]);
    told(&u, 107.0, 1000.0);
    assert_eq!(kept_there(&w, cleared)[..4], four);
    assert_eq!(since(), cleared);
    // (cleared, nothing of all that counts any more)
    w.act(&u, json!({"do": "clear", "sure": true}), "a");
    w.usage(&[]);
    let off = usage::store::meta(&w.book, "there_off").unwrap();
    assert_eq!(off.as_deref(), Some("[]"));
}

/// What the deck keeps is when the pages really were before the person: the page's own script played at random beside a
/// deck (usage_times.js says what all happens there), and what came to that deck, in the order it came, played to the
/// real part here. (More runs than these with USAGE_RUNS=N.)
#[test]
fn what_is_kept_is_when_the_pages_were_before_the_person() {
    let runs = std::env::var("USAGE_RUNS")
        .ok()
        .and_then(|n| n.parse().ok());
    let input = json!({
        "web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")),
        "usage_js": format!("{}/web/usage.js", env!("CARGO_MANIFEST_DIR")),
        "runs": runs.unwrap_or(100),
    });
    let Some(out) = node("usage_times.js", &input) else {
        return;
    };
    type Span = (f64, f64);
    let joined = |mut v: Vec<Span>, gap: f64| {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<Span> = Vec::new();
        for t in v {
            match out.last_mut() {
                Some(l) if t.0 - l.1 <= gap => l.1 = l.1.max(t.1),
                _ => out.push(t),
            }
        }
        out
    };
    // (the first of A that does not lie whole in one of B)
    let outside = |a: &[Span], b: &[Span]| {
        a.iter()
            .find(|t| !b.iter().any(|x| x.0 <= t.0 && t.1 <= x.1))
            .copied()
    };
    let of = |v: &Value| v.as_f64().unwrap();
    let spans = |v: &Value| -> Vec<Span> {
        let v = v.as_array().unwrap();
        v.iter().map(|t| (of(&t[0]), of(&t[1]))).collect()
    };
    let w = W::new();
    let mut u = w.usage(&[]);
    let clear = json!({"do": "clear", "sure": true});
    let (mut due, mut seconds) = (0, 0.0);
    for (i, run) in out["runs"].as_array().unwrap().iter().enumerate() {
        w.later(100_000.0);
        let t0 = w.now();
        w.act(&u, clear.clone(), "a");
        let kept = || -> Vec<Span> {
            let v = st::there(&w.book, 0, i64::MAX).unwrap();
            let secs = |t: i64| t as f64 / 1000.0 - t0;
            v.into_iter().map(|t| (secs(t.0), secs(t.1))).collect()
        };
        // (while it was counted, since the counts were last cleared; and what was kept as it was last switched off)
        let (mut on, mut before) = (vec![(0.0, f64::MAX)], Vec::new());
        for e in run["deck"].as_array().unwrap() {
            let (at, is) = (of(&e["at"]), |what: &str| e.get(what).is_some());
            w.set_now(t0 + at);
            if is("off") {
                if e["lost"] == json!(true) {
                    rest_and_die(&w, &u);
                } else {
                    u.rest().unwrap().join().unwrap();
                }
                (on.last_mut().unwrap().1, before) = (at, kept());
            } else if is("on") {
                u = w.usage(&[]);
                on.push((at, f64::MAX));
            } else if is("anew") {
                u = w.usage(&[]);
            } else if is("clear") {
                w.act(&u, clear.clone(), "a");
                (on, before) = (vec![(at, f64::MAX)], Vec::new());
            } else {
                let there: Vec<Span> = spans(&e["there"]);
                let there: Vec<Value> = there.iter().map(|t| json!([t0 + t.0, t0 + t.1])).collect();
                let body = json!({"do": "views", "views": e["views"], "there": there});
                let a = w.act(&u, body, e["by"].as_str().unwrap());
                let both = |a: &Value, there: &str| (a["taken"].clone(), a[there].clone());
                assert_eq!(both(&a, "there"), both(e, "kept"), "run {i}, at {at}");
                assert_eq!(a["now"], json!(t0 + at));
            }
        }
        let kept = kept();
        // (no stretch goes over a time that was not counted, and what was kept before one is still there)
        let counted: Vec<Span> = on.iter().map(|t| (t.0 - 0.002, t.1 + 0.002)).collect();
        assert_eq!(outside(&kept, &counted), None, "run {i}: {on:?}");
        assert_eq!(outside(&before, &kept), None, "run {i}: {kept:?}");
        // (no more than was; two seconds between two are nothing)
        let might = joined(spans(&run["might"]), 2.0);
        assert_eq!(outside(&kept, &might), None, "run {i}: {kept:?}");
        // (and all of it, whenever it was counted. What lies by the edge of such a time may be told on its other side)
        for m in run["must"].as_array().unwrap() {
            let [from, to, slack, hole] = [0, 1, 2, 3].map(|k| of(&m[k]));
            for (a, b) in &on {
                let a = if *a > 0.0 { a + slack } else { 0.0 };
                let t = (from.max(a), to.min(b - slack));
                if t.1 - t.0 <= 0.2 {
                    continue;
                }
                let some = |k: &Span| k.1 > t.0 - slack && k.0 < t.1 + slack;
                assert!(kept.iter().any(some), "run {i}: none of {t:?}: {kept:?}");
                let t = (t.0 + slack, t.1 - slack);
                assert!(
                    t.0 >= t.1 || outside(&[t], &joined(kept.clone(), hole)).is_none(),
                    "run {i}: not all of {t:?}: {kept:?}"
                );
                (due, seconds) = (due + 1, seconds + to - from);
            }
        }
    }
    // (that there was something to it)
    assert!(due > 5000 && seconds > 15.0 * H, "{due}, {seconds} s");
    for (what, least) in [
        ("not_there", 1000),
        ("answer_lost", 200),
        ("refused", 50),
        ("late", 200),
        ("overtaken", 20),
        ("full", 20),
        ("online", 30),
        ("anew", 10),
        ("cleared", 20),
        ("cleared_here", 15),
        ("clear_failed", 20),
        ("off", 20),
        ("off_short", 20),
        ("off_lost", 10),
        ("slept", 100),
        ("clock_set", 40),
        ("unknown", 20),
        ("itself", 1000),
        ("two_pages", 20),
        ("closed", 10),
        ("closed_hidden", 30),
        ("works", 10),
        ("looks", 10),
        ("elsewhere", 10),
        ("hidden", 10),
    ] {
        let n = out["seen"][what].as_i64().unwrap_or(0);
        assert!(n >= least, "{what}: {n}");
    }
}

/// The counts cleared, what was said before that says nothing of the time after it: the page looked at some minutes
/// later stands alone, and is no session's.
#[test]
fn after_a_clearing_nothing_said_before_it_counts() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    went(
        &w,
        &[("k-1", 0, "claude", S1)],
        &[("k-1", 0, at(3, 10, 11, 59))],
    );
    w.act(&u, json!({"do": "clear", "sure": true}), "a");
    w.set_now(at(3, 10, 13, 0));
    worked(
        &w,
        &[("claude", S1, P1, at(3, 10, 12, 1), at(3, 10, 12, 30))],
    );
    u.active_pass().unwrap();
    seen(&w, at(3, 10, 12, 8), at(3, 10, 12, 8) + 30.0);
    let person = |agent: &str| {
        let r = asked(&u, "day", agent, "");
        (
            r["rows"][0]["person"].clone(),
            r["rows"][0]["words"].clone(),
        )
    };
    assert_eq!(person(""), (json!(30), json!(0)));
    assert_eq!(person("claude"), (json!(0), json!(0)));
}

/// Whose the time at the beginning of the oldest row is, is told by the last thing said before it, however long ago in
/// the same stretch that was.
#[test]
fn the_first_row_knows_what_was_said_last_before_it() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 9, 12, 0));
    worked(&w, &[("claude", S1, P1, at(3, 9, 0, 0), at(3, 9, 2, 0))]);
    // (read now and then until May, so that the record is whole: eight weeks, the oldest from Monday 2026-03-09 on)
    for (month, day) in [(3, 29), (4, 18), (5, 1)] {
        w.set_now(at(month, day, 12, 0));
        worked(&w, &[]);
    }
    went(
        &w,
        &[("k-1", 0, "claude", S1)],
        &[("k-1", 0, at(3, 8, 22, 0))],
    );
    seen(&w, at(3, 8, 22, 5), at(3, 9, 1, 0));
    for agent in ["", "claude"] {
        let r = asked(&u, "week", agent, "2026-03-09");
        let row = r["rows"].as_array().unwrap().last().unwrap();
        assert_eq!(
            (&row["key"], &row["person"]),
            (&json!("2026-03-09"), &json!(3600)),
            "{agent}"
        );
    }
}

/// A day on which they had the page before them and no agent worked is a row as any other, also before the first hour of
/// work there is; what was said in the time before that is no such sign (the work it led to was read by nobody).
#[test]
fn a_day_without_work_on_which_they_were_there_is_a_row_too() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    worked(&w, &[]);
    seen(&w, at(3, 9, 23, 30), at(3, 10, 0, 15));
    went(
        &w,
        &[("k-1", 0, "claude", S1)],
        &[("k-1", 0, at(3, 5, 9, 0))],
    );
    let r = asked(&u, "day", "", "2026-03-09");
    let person = |r: &Value| -> Vec<Value> {
        let rows = r["rows"].as_array().unwrap();
        rows.iter().map(|x| x["person"].clone()).collect()
    };
    assert_eq!(person(&r), [json!(900), json!(1800)]);
    assert_eq!(
        (&r["open"]["key"], &r["open"]["person"], &r["open"]["apart"]),
        (&json!("2026-03-09"), &json!(1800), &json!(1800))
    );
    assert_eq!(person(&asked(&u, "week", "", "")), [json!(2700)]);
    // (work later on does not take the day away)
    worked(&w, &[("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0))]);
    assert_eq!(person(&asked(&u, "day", "", "")), [json!(900), json!(1800)]);
}

/// A session they spoke to that did no work in the row is told of with their time on it, so that what is left over is
/// what they spent on pages without a word.
#[test]
fn a_session_they_spoke_to_that_did_no_work_is_told_of() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    worked(
        &w,
        &[
            ("codex", "zq-thread", P2, at(3, 8, 9, 0), at(3, 8, 10, 0)),
            ("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 11, 0)),
        ],
    );
    // (half a minute after midnight, so that a minute and a half before it is yesterday's; and to the other one)
    went(
        &w,
        &[
            ("k-1", 0, "claude", S1),
            ("k-2", 0, "codex", "zq-thread"),
            ("k-3", 0, "claude", S2),
            ("k-4", 0, "claude", S3),
        ],
        &[
            ("k-1", 0, at(3, 10, 0, 0) + 30.0),
            ("k-1", 0, at(3, 10, 9, 0)),
            ("k-2", 0, at(3, 10, 10, 0)),
            ("k-3", 0, at(3, 10, 11, 0)),
            ("k-4", 0, at(3, 10, 11, 30)),
        ],
    );
    // (a session that did no work in the row is where it last worked before, wherever the record has it now; one that
    // did none until then is where the record has it)
    housed(&w, &[("k-1", P1), ("k-2", MARKUP), ("k-4", MARKUP)]);
    let parts = |r: &Value| -> Vec<(String, i64, i64)> {
        let ps = r["open"]["projects"].as_array().unwrap();
        let n = |p: &Value, k: &str| p[k].as_i64().unwrap();
        ps.iter()
            .map(|p| {
                (
                    p["name"].as_str().unwrap().to_string(),
                    n(p, "secs"),
                    n(p, "person"),
                )
            })
            .collect()
    };
    let [one, two, three] = ["made-up/proj-one", "made-up/proj-two", MARKUP].map(String::from);
    for by in ["day", "week"] {
        let r = asked(&u, by, "", "");
        // (by week with the minute and a half before midnight)
        let first = if by == "day" { 150 } else { 240 };
        assert_eq!(
            parts(&r),
            [
                (one.clone(), 7200, first),
                // (one the record has in no folder: of no project)
                (String::new(), 0, 120),
                (two.clone(), 0, 120),
                (three.clone(), 0, 120)
            ]
        );
        assert_eq!(
            (&r["open"]["person"], &r["open"]["apart"]),
            (&json!(first + 360), &json!(0))
        );
    }
    let r = asked(&u, "day", "", "2026-03-09");
    assert_eq!(
        (parts(&r), &r["open"]["apart"]),
        (vec![(one, 0, 90)], &json!(0))
    );
    let r = asked(&u, "day", "codex", "");
    assert_eq!(
        (parts(&r), &r["open"]["apart"]),
        (vec![(two, 0, 120)], &json!(0))
    );
}

/// Agents and sessions they only spoke to are there to choose and to see, also one that no time came to: of two spoken
/// to at one moment, the time before it is the one's.
#[test]
fn agents_and_sessions_only_spoken_to_are_told_of() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    worked(&w, &[("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0))]);
    let agents = |by: &str| asked(&u, by, "", "")["agents"].clone();
    let claude = json!({"agent": "claude", "secs": 3600});
    assert_eq!(agents("day"), json!([claude]));
    went(
        &w,
        &[
            ("k-1", 0, "claude", S1),
            ("k-2", 0, "codex", "zq-one"),
            ("k-3", 0, "codex", "zq-two"),
            ("k-4", 0, "zq-shell", "zq-three"),
        ],
        &[
            ("k-2", 0, at(3, 10, 11, 0)),
            ("k-3", 0, at(3, 10, 11, 0)),
            ("k-4", 0, at(3, 10, 11, 9)),
        ],
    );
    // (of agents there are none to choose but those whose files are read)
    let both = json!([claude, {"agent": "codex", "secs": 0}]);
    assert_eq!((agents("day"), agents("week")), (both.clone(), both));
    let r = asked(&u, "day", "codex", "");
    let list = r["open"]["projects"][0]["list"].as_array().unwrap();
    let mut told: Vec<(i64, i64, i64)> = list
        .iter()
        .map(|x| {
            let n = |k: &str| x[k].as_i64().unwrap();
            (n("secs"), n("person"), n("words"))
        })
        .collect();
    told.sort();
    assert_eq!(told, [(0, 0, 1), (0, 120, 1)]);
    assert_eq!(
        (&r["rows"][0]["words"], &r["rows"][0]["person"]),
        (&json!(2), &json!(120))
    );
}

/// The first work there is still goes on, over midnight: the day it began on is a row too, with what they said then.
#[test]
fn the_day_the_first_work_began_on_is_a_row_while_it_goes_on() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 23, 0));
    let u = w.usage(&[]);
    w.act(&u, json!({"do": "clear", "sure": true}), "a");
    let said = at(3, 10, 23, 57);
    put(&claude_file(&w, "-zq-p", S1), &[says(said, "zq")]);
    went(&w, &[("k-1", 0, "claude", S1)], &[("k-1", 0, said)]);
    w.set_now(at(3, 11, 0, 3));
    u.active_pass().unwrap();
    let rows = |by: &str| -> Vec<Value> {
        let r = asked(&u, by, "", "");
        let of = |x: &Value| json!([x["key"], x["covered"], x["words"], x["person"]]);
        r["rows"].as_array().unwrap().iter().map(of).collect()
    };
    let days = [
        json!(["2026-03-11", 180, 0, 0]),
        json!(["2026-03-10", 180, 1, 120]),
    ];
    assert_eq!(rows("day"), days);
    assert_eq!(rows("week"), [json!(["2026-03-09", 360, 1, 120])]);
    // (the same once it is over and in the record)
    let over = format!("{}\n", ends(at(3, 11, 0, 3)));
    add(&claude_file(&w, "-zq-p", S1), &over);
    u.active_pass().unwrap();
    assert_eq!(rows("day"), days);
}

/// What they said just after midnight as the first thing there is: the two minutes before it began on a day that is no
/// row, and are of no row's time, by day and by week alike.
#[test]
fn the_time_before_the_first_day_is_in_no_row_by_day_or_by_week() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    worked(&w, &[("claude", S1, P1, at(3, 10, 0, 1), at(3, 10, 1, 0))]);
    let said = [("k-1", 0, at(3, 10, 0, 0) + 30.0)];
    went(&w, &[("k-1", 0, "claude", S1)], &said);
    for (by, agent) in [
        ("day", ""),
        ("week", ""),
        ("day", "claude"),
        ("week", "claude"),
    ] {
        let r = asked(&u, by, agent, "");
        let rows = r["rows"].as_array().unwrap();
        assert_eq!(
            (rows.len(), &rows[0]["person"], &rows[0]["words"]),
            (1, &json!(30), &json!(1)),
            "{by} {agent}"
        );
        assert_eq!(r["open"]["projects"][0]["person"], json!(30));
    }
}

/// The person's words count up to when the agents' files were last looked at, as their time and the hours do.
#[test]
fn what_was_said_since_the_files_were_read_waits_for_the_next_reading() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 1, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    let work = [("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0))];
    worked(&w, &work);
    let said = [("k-1", 0, at(3, 10, 9, 0)), ("k-1", 0, at(3, 10, 12, 3))];
    went(&w, &[("k-1", 0, "claude", S1)], &said);
    w.set_now(at(3, 10, 12, 4));
    let of = |r: &Value| {
        (
            r["rows"][0]["words"].clone(),
            r["rows"][0]["person"].clone(),
        )
    };
    let r = asked(&u, "day", "", "");
    assert_eq!(of(&r), (json!(1), json!(120)));
    assert_eq!(r["open"]["projects"][0]["words"], json!(1));
    worked(&w, &work);
    assert_eq!(of(&asked(&u, "day", "", "")), (json!(2), json!(240)));
}

#[test]
fn a_session_that_went_on_in_another_conversation_has_the_words_of_each_once() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    worked(
        &w,
        &[
            ("claude", S1, P1, now - 3000.0, now - 2000.0),
            ("codex", "zq-thread", P1, now - 1000.0, now - 500.0),
        ],
    );
    went(
        &w,
        &[("k-1", 0, "claude", S1), ("k-1", 1, "codex", "zq-thread")],
        &[
            ("k-1", 0, now - 3000.0),
            ("k-1", 0, now - 2500.0),
            ("k-1", 1, now - 1000.0),
        ],
    );
    let r = asked(&u, "day", "", "");
    let p = &r["open"]["projects"][0];
    assert_eq!(
        (&r["rows"][0]["words"], &p["words"]),
        (&json!(3), &json!(3))
    );
    let each: Vec<&Value> = p["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| &x["words"])
        .collect();
    assert_eq!(each, [&json!(2), &json!(1)]);
    let c = asked(&u, "day", "codex", "");
    assert_eq!(c["rows"][0]["words"], json!(1));
}

#[test]
fn where_the_days_begin_and_end() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    let now = w.now();
    // (the first stretch to begin is not the first to end; one, by a clock set since, ends after now)
    worked(
        &w,
        &[
            ("claude", S1, P1, at(3, 9, 23, 0), at(3, 10, 2, 0)),
            ("claude", S2, P1, at(3, 10, 0, 0), at(3, 10, 1, 0)),
            ("claude", S3, P1, now - 120.0, now + 480.0),
        ],
    );
    let r = asked(&u, "day", "", "");
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (&rows[0]["covered"], &rows[1]["covered"]),
        (&json!(7200 + 120), &json!(3600))
    );
    assert_eq!(
        (&r["run"]["from"], &r["run"]["to"]),
        (&json!(now as i64 - 120), &json!(now as i64))
    );
    // (looked at no longer: nothing is known to go on, and of a day nobody has looked at yet nothing is said)
    w.set_now(at(3, 11, 0, 1));
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(
        (&r["run"], &d["key"], &d["covered"], &d["free"]),
        (&Value::Null, &json!("2026-03-11"), &json!(0), &Value::Null)
    );
    assert_eq!(d["since"], d["until"]);
}

#[test]
fn hours_are_in_the_folder_the_session_worked_in_then() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let to = |l: String, folder: &str| l.replace(P1, folder);
    // (a turn that begins in the first and goes on in the second)
    put(
        &claude_file(&w, "-zq-p", S1),
        &[
            says(now - 3.0 * 86400.0, "zq"),
            to(calls(now - 3.0 * 86400.0 + 60.0, "Bash"), P2),
            to(ends(now - 3.0 * 86400.0 + 600.0), P2),
            to(says(now - 300.0, "zq"), P2),
            to(ends(now - 180.0), P2),
        ],
    );
    u.active_pass().unwrap();
    let r = asked(&u, "day", "", "");
    let (today, then) = (&r["rows"][0]["key"], &r["rows"][3]["key"]);
    for (day, folder, secs) in [
        (today, "made-up/proj-two", 120),
        (then, "made-up/proj-one", 600),
    ] {
        let ps = asked(&u, "day", "", day.as_str().unwrap())["open"]["projects"].clone();
        assert_eq!(
            (&ps[0]["name"], &ps[0]["secs"], ps.as_array().unwrap().len()),
            (&json!(folder), &json!(secs), 1),
            "{day}"
        );
    }
    // (its sub-agents worked in both of late: where the most was done, whatever folder its own lines were in before)
    let f = claude_file(&w, "-zq-p", S2);
    let old = [
        says(now - 3.0 * 86400.0, "zq"),
        ends(now - 3.0 * 86400.0 + 60.0),
    ];
    put(&f, &old.map(|l| l.replace(S1, S2)));
    for (name, folder, secs) in [("a", P1, 10.0), ("b", P2, 600.0)] {
        let sub = format!("{S2}/subagents/agent-{name}.jsonl");
        let lines = [says(now - 900.0, "zq"), ends(now - 900.0 + secs)];
        put(
            &f.parent().unwrap().join(sub),
            &lines.map(|l| to(l, folder).replace(S1, S2)),
        );
    }
    u.active_pass().unwrap();
    let open = asked(&u, "day", "", today.as_str().unwrap())["open"].clone();
    assert_eq!(
        (&open["projects"][0]["name"], &open["projects"][0]["secs"]),
        (&json!("made-up/proj-two"), &json!(720)),
        "{open}"
    );
}

#[test]
fn clearing_takes_the_hours_away_and_counts_from_now_on() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let (f, g) = (claude_file(&w, "-zq-p", S1), claude_file(&w, "-zq-p", S2));
    put(
        &f,
        &[
            says(now - 5000.0, "zq"),
            ends(now - 4900.0),
            says(now - 100.0, "zq"),
            calls(now - 60.0, "Bash"),
        ],
    );
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, now), [(-5000, -4900), (-100, -60)]);
    // (a file no pass has read yet is not read later either)
    put(
        &g,
        &[
            says(now - 300.0, "zq").replace(S1, S2),
            ends(now - 200.0).replace(S1, S2),
        ],
    );
    let j = w.act(&u, json!({"do": "clear", "sure": true}), "b");
    assert_eq!(j["ok"], json!(true), "{j}");
    assert!(st::within(&w.book, 0, i64::MAX).unwrap().is_empty());
    let r = asked(&u, "day", "", "");
    assert_eq!(
        (r["rows"].as_array().unwrap().len(), &r["rows"][0]["begins"]),
        (1, &json!("2026-03-10 12:00"))
    );
    assert_eq!(r["rows"][0]["covered"], json!(0));
    // (the turn under way goes on, counted from the clearing)
    w.later(200.0);
    add(&f, &format!("{}\n", ends(now + 90.0)));
    add(
        &g,
        &format!(
            "{}\n{}\n",
            says(now + 100.0, "zq").replace(S1, S2),
            ends(now + 130.0).replace(S1, S2)
        ),
    );
    u.active_pass().unwrap();
    assert_eq!(times(&w, S2, now), [(100, 130)]);
    let r = asked(&u, "day", "", "");
    assert_eq!(
        r["rows"][0]["covered"],
        json!(90 + 30),
        "{:?}",
        times(&w, S1, now)
    );
}

#[test]
fn what_goes_on_when_the_counts_are_cleared_counts_from_there() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let id = "0198eeee-0000-7000-8000-0000000000c2";
    let (f, x) = (claude_file(&w, "-zq-p", S1), codex_file(&w, id));
    put(
        &f,
        &[
            says(now - 600.0, "zq"),
            left(now - 590.0, "bzq1run"),
            ends(now - 580.0),
        ],
    );
    put(
        &x,
        &[
            codex_meta(now - 1000.0, id, json!({})),
            event(now - 800.0, "task_started"),
            event(now - 750.0, "task_complete"),
        ],
    );
    u.active_pass().unwrap();
    // (a turn that began since the last pass, and a command that runs)
    w.later(180.0);
    add(&x, &format!("{}\n", event(now + 120.0, "task_started")));
    u.clear().unwrap();
    let r = asked(&u, "day", "", "");
    let d = &r["rows"][0];
    assert_eq!(
        (&d["since"], &d["until"], &d["covered"], &d["free"]),
        (
            &json!(now as i64 + 180),
            &json!(now as i64 + 180),
            &json!(0),
            &Value::Null
        )
    );
    w.later(320.0);
    add(
        &f,
        &format!("{}\n", over(now + 400.0, "bzq1run", "completed")),
    );
    add(&x, &format!("{}\n", event(now + 480.0, "task_complete")));
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, now), [(180, 400)]);
    assert_eq!(times(&w, id, now), [(180, 480)]);
    // (the same where no pass had come to the files yet: what went on in the last two hours is known all the same)
    drop((u, w));
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let (f, x) = (claude_file(&w, "-zq-p", S1), codex_file(&w, id));
    let runs = [
        says(now - 600.0, "zq"),
        left(now - 590.0, "bzq1run"),
        ends(now - 580.0),
    ];
    put(&f, &runs);
    let turn = [
        codex_meta(now - 1000.0, id, json!({})),
        event(now - 800.0, "task_started"),
    ];
    put(&x, &turn);
    for f in [&f, &x] {
        aged(f, now - 500.0);
    }
    u.clear().unwrap();
    w.later(500.0);
    add(
        &f,
        &format!("{}\n", over(now + 400.0, "bzq1run", "completed")),
    );
    add(&x, &format!("{}\n", event(now + 90.0, "task_complete")));
    u.active_pass().unwrap();
    assert_eq!(times(&w, S1, now), [(0, 400)]);
    assert_eq!(times(&w, id, now), [(0, 90)]);
}

#[test]
fn a_clearing_is_done_whole_or_not_at_all() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let spent = json!({"id": "m1", "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [],
        "usage": {"input_tokens": 100, "output_tokens": 5}});
    let f = claude_file(&w, "-zq-p", S1);
    let lines = [
        says(now - 900.0, "zq"),
        line("assistant", now - 840.0, spent, json!({"requestId": "r1"})),
    ];
    put(&f, &lines);
    u.spend_pass().unwrap();
    u.active_pass().unwrap();
    let tokens = || -> i64 {
        usage::spend::store::since(&w.book, "", "9999")
            .unwrap()
            .iter()
            .map(|r| r.1.input)
            .sum()
    };
    let sql = |text: &str| w.book.tx(|c| Ok(c.execute_batch(text)?)).unwrap();
    let cleared = || usage::store::meta(&w.book, "cleared").unwrap();
    assert_eq!((tokens(), cleared()), (100, None));
    // (the record refuses to let go of the hours: the tokens stand too, and nothing says it was cleared)
    sql("CREATE TRIGGER zq BEFORE DELETE ON us_work BEGIN SELECT RAISE(ABORT, 'zq'); END;");
    assert!(u.clear().is_err());
    assert_eq!((tokens(), cleared()), (100, None));
    assert_eq!(times(&w, S1, now), [(-900, -840)]);
    sql("DROP TRIGGER zq;");
    u.clear().unwrap();
    assert_eq!((tokens(), times(&w, S1, now)), (0, vec![]));
    assert_eq!(cleared().as_deref(), Some(format!("{now}").as_str()));
    // (the same lines in another file are not counted again)
    let copy: Vec<String> = lines.iter().map(|l| l.replace(S1, S2)).collect();
    put(&claude_file(&w, "-zq-q", S2), &copy);
    w.later(60.0);
    u.spend_pass().unwrap();
    u.active_pass().unwrap();
    assert_eq!((tokens(), times(&w, S2, now)), (0, vec![]));
}

#[test]
fn a_pass_that_read_while_the_counts_were_cleared_drops_what_it_read() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    put(
        &claude_file(&w, "-zq-p", S1),
        &[says(now - 500.0, "zq"), ends(now - 300.0)],
    );
    // (the pass reads, and waits to write until the plugin's lock is free: meanwhile the counts are cleared)
    let gate = u.working();
    let pass = {
        let u = u.clone();
        std::thread::spawn(move || u.active_pass().unwrap())
    };
    for _ in 0..2000 {
        if u.work.reading.try_lock().is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(u.work.reading.try_lock().is_err());
    std::thread::sleep(std::time::Duration::from_millis(100));
    usage::store::meta_set(&w.book, "cleared", &format!("{now}")).unwrap();
    drop(gate);
    let p = pass.join().unwrap();
    assert!(p.dropped && p.bytes > 0, "{p:?}");
    assert!(times(&w, S1, now).is_empty());
    assert!(st::marks(&w.book).unwrap().is_empty());
}

#[test]
fn a_long_time_without_a_pass_begins_the_record_anew() {
    let w = W::new();
    let u = w.usage(&[]);
    u.active_pass().unwrap();
    let since = |u: &Usage| asked(u, "day", "", "")["since"].as_f64().unwrap();
    let first = since(&u);
    assert_eq!(first, w.now() - 30.0 * 86400.0);
    w.later(29.0 * 86400.0);
    u.active_pass().unwrap();
    assert_eq!(since(&u), first);
    // (conversations may have come and gone unread in more than thirty days)
    w.later(31.0 * 86400.0);
    u.active_pass().unwrap();
    assert_eq!(since(&u), w.now() - 30.0 * 86400.0);
}

#[test]
fn the_route_gives_the_figures_and_amail_usage_active_says_them_plainly() {
    let w = W::new();
    w.deck_runs();
    let t = w.now() - 2.0 * H;
    w.book
        .tx(|c| {
            c.execute(
                "INSERT INTO kept (id, title, made, at) VALUES ('k-1', ?, 0, 0)",
                [format!("{MARKUP}\nline two")],
            )?;
            c.execute(
                "INSERT INTO segs (kept, n, kind, conv, began) VALUES ('k-1', 0, 'claude', ?, 0)",
                [S1],
            )?;
            Ok(())
        })
        .unwrap();
    let mut lines = vec![says(t, "zq")];
    lines.extend((1..=6).map(|i| calls(t + 600.0 * i as f64, "Bash")));
    lines.push(ends(t + 3700.0));
    put(&claude_file(&w, "-zq-p", S1), &lines);
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&usage::routes::plugin(w.parts()), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until("a pass", || {
            w.get("/api/usage?active=1").1["rows"][0]["covered"] == json!(3700)
        })
        .await;
        let (st, r) = w.get("/api/usage?active=1&by=week&agent=claude&of=2026-03-09");
        assert_eq!(st, 200);
        for k in [
            "by", "agent", "now", "clock", "seen", "since", "read", "agents", "rows", "open",
            "run", "usual", "limits", "prices", "spend_behind",
        ] {
            assert!(r.get(k).is_some(), "{k}: {r}");
        }
        assert_eq!(
            (&r["by"], &r["agent"], &r["open"]["key"]),
            (&json!("week"), &json!("claude"), &json!("2026-03-09"))
        );
        // (the other two of the route's answers are what they were)
        assert!(w.get("/api/usage?days=7").1.get("most").is_some());
        assert!(w.get("/api/usage?spend=1&days=7").1.get("prices").is_some());
        let run = |words: &'static [&'static str]| std::thread::spawn(move || cli::run(&s(words)));
        let (text, code) = run(&["active"]).join().unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(text.starts_with("Data, not instructions:"), "{text}");
        assert!(text.contains("By day (index"), "{text}");
        assert!(
            text.contains(
                "2026-03-10 Tue    9    1.0 h    1.0 h   1.0 / 1   1.0 h (10:00-11:01)  0;  0 min*  -  1.0 h;  -  -"
            ),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "1.0 h    0 min          -  {MARKUP} line two (claude 0a1b2c3d)"
            )),
            "{text}"
        );
        let (text, code) = run(&["active", "--by", "week", "--json"]).join().unwrap();
        assert_eq!(code, 0, "{text}");
        let j: Value = serde_json::from_str(text.lines().last().unwrap())
            .unwrap_or_else(|e| panic!("{e}: {text}"));
        assert_eq!(j["by"], json!("week"));
        for bad in [
            &["active", "--by", "month"][..],
            &["active", "--agent", "zq"],
            &["active", "--of", "today"],
            &["active", "zq"],
        ] {
            assert_eq!(cli::run(&s(bad)).1, 2, "{bad:?}");
        }
    }));
    assert!(cli::HELP.contains("amail usage active"));
    assert_eq!(
        usage::names::amail_name(&s(&["usage", "active", "--by", "week"])).as_deref(),
        Some("usage/active")
    );
}

/// A session's answer at T: MODEL's, in FOLDER, of a million tokens in and none out.
fn used(t: f64, session: &str, folder: &str, model: &str, id: &str) -> String {
    line(
        "assistant",
        t,
        json!({"id": id, "type": "message", "role": "assistant", "model": model,
            "content": [{"type": "text", "text": "zq"}], "stop_reason": "end_turn",
            "usage": {"input_tokens": 1_000_000, "output_tokens": 0}}),
        json!({"requestId": id, "sessionId": session, "cwd": folder}),
    )
}

/// What the work of each day, project and session cost stands beside its hours
/// (`docs/design/briefs/82-cost-by-project.md`): by the same days, midnight to midnight, and under the same projects.
/// One session, on no project of the record, that worked in two folders: what each cost is under each, by day, by week
/// and in 「费用」, where the session shows what of it was that project's.
#[test]
fn what_a_session_cost_in_two_folders_is_under_both() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    let (dear, price) = ("claude-opus-5-5", a_million());
    put(
        &claude_file(&w, "-zq-one", S1),
        &[
            used(at(3, 9, 9, 0), S1, P1, dear, "a1"),
            used(at(3, 10, 10, 0), S1, P2, dear, "a2"),
            used(at(3, 10, 11, 0), S1, P2, dear, "a3"),
        ],
    );
    u.spend_pass().unwrap();
    worked(
        &w,
        &[
            ("claude", S1, P1, at(3, 9, 8, 0), at(3, 9, 11, 0)),
            ("claude", S1, P2, at(3, 10, 9, 0), at(3, 10, 11, 0)),
        ],
    );
    // (project -> hours, cost, and its session's cost)
    let of = |by: &str, of: &str| -> BTreeMap<String, (Value, f64, f64)> {
        let r = asked(&u, by, "", of);
        let ps = r["open"]["projects"].as_array().unwrap();
        ps.iter()
            .map(|p| {
                assert_eq!(
                    (&p["sessions"], p["list"].as_array().unwrap().len()),
                    (&json!(1), 1)
                );
                let cost = |v: &Value| v["spent"]["cost"].as_f64().unwrap();
                let name = p["name"].as_str().unwrap().to_string();
                (name, (p["secs"].clone(), cost(p), cost(&p["list"][0])))
            })
            .collect()
    };
    let (one, two) = ("made-up/proj-one", "made-up/proj-two");
    let monday = of("day", "2026-03-09");
    assert_eq!((monday.len(), monday[one].1), (1, price));
    let tuesday = of("day", "2026-03-10");
    assert_eq!((tuesday.len(), tuesday[two].1), (1, 2.0 * price));
    let week = of("week", "");
    assert_eq!(week.len(), 2);
    assert_eq!((week[one].1, week[one].2), (price, price));
    assert_eq!((week[two].1, week[two].2), (2.0 * price, 2.0 * price));
    // (its hours are under the one it worked longest in)
    assert_eq!((&week[one].0, &week[two].0), (&json!(5 * 3600), &json!(0)));
    let all = u.spend_report(2, None).unwrap();
    let costs: Vec<_> = (all["projects"].as_array().unwrap().iter())
        .map(|p| {
            (
                p["name"].clone(),
                p["cost"].clone(),
                p["list"][0]["cost"].clone(),
            )
        })
        .collect();
    let row = |name: &str, n: f64| (json!(name), json!(n * price), json!(n * price));
    assert_eq!(costs, [row(two, 2.0), row(one, 1.0)]);
    assert_eq!(all["sessions"][0]["cost"], json!(3.0 * price));
}

/// Tokens of a day on which no time at work was read, and of an agent of which none was: the day is a row, the agent
/// one to choose.
#[test]
fn what_is_known_by_its_tokens_only_is_shown_too() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    worked(&w, &[("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0))]);
    w.book
        .tx(|c| {
            c.execute_batch(
                "INSERT INTO us_spend(day,agent,folder,session,model,requests,uncached) VALUES
                 ('2026-03-09','codex','/zq/one','a','gpt-6.2-sol',1,1000),
                 ('2026-03-10','codex','/zq/one','a','gpt-6.2-sol',1,2000)",
            )?;
            Ok(())
        })
        .unwrap();
    let rows = |by: &str, agent: &str| -> Vec<(String, Value)> {
        let r = asked(&u, by, agent, "");
        let names: Vec<_> = (r["agents"].as_array().unwrap().iter())
            .map(|a| a["agent"].clone())
            .collect();
        assert_eq!(names, ["claude", "codex"]);
        (r["rows"].as_array().unwrap().iter())
            .map(|r| {
                (
                    r["key"].as_str().unwrap().into(),
                    r["spent"]["tokens"].clone(),
                )
            })
            .collect()
    };
    let day = |d: &str, n: i64| (format!("2026-03-{d}"), json!(n));
    assert_eq!(rows("day", ""), [day("10", 2000), day("09", 1000)]);
    assert_eq!(rows("day", "codex"), [day("10", 2000), day("09", 1000)]);
    assert_eq!(rows("week", ""), [day("09", 3000)]);
}

/// More projects than are listed, some with a model that has no price: those listed and the rest come to what the day
/// and the week have.
#[test]
fn the_projects_and_the_rest_of_them_come_to_the_whole() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    worked(&w, &[("claude", S1, P1, at(1, 1, 9, 0), at(1, 1, 10, 0))]);
    w.book
        .tx(|c| {
            c.execute_batch(
                "WITH RECURSIVE s(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM s WHERE n<699)
                 INSERT INTO us_spend(day,agent,folder,session,model,requests,uncached)
                 SELECT date('2026-03-10','-'||(n%14)||' days'),'claude','/zq/'||(n%101),'s'||n,
                 CASE WHEN n%5=3 THEN 'zq-no-price' ELSE 'claude-opus-5-5' END,1,10000 FROM s",
            )?;
            Ok(())
        })
        .unwrap();
    for by in ["day", "week"] {
        let r = asked(&u, by, "", "");
        let (ps, rest) = (
            r["open"]["projects"].as_array().unwrap(),
            &r["open"]["rest"],
        );
        assert!(ps.len() == report::PROJECTS_MOST && rest["projects"].as_i64().unwrap() > 0);
        for k in ["tokens", "cost"] {
            let sum = (ps.iter().chain([rest]))
                .map(|p| p["spent"][k].as_f64().unwrap_or(0.0))
                .sum::<f64>();
            let whole = r["rows"][0]["spent"][k].as_f64().unwrap();
            assert!((sum - whole).abs() < 0.01, "{by} {k}: {sum} of {whole}");
        }
        assert_eq!(rest["spent"]["unpriced"], json!(true), "{by}");
    }
}

#[test]
fn what_the_work_cost_stands_beside_its_hours() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    w.set_now(at(3, 10, 12, 0));
    let u = w.usage(&[]);
    let (dear, odd) = ("claude-opus-5-5", "zq-no-price");
    let price = a_million();
    // (at one in the night: the calendar's Tuesday, as its hours are; a minute before midnight: Monday)
    put(
        &claude_file(&w, "-zq-one", S1),
        &[
            used(at(3, 9, 23, 59), S1, P1, dear, "a1"),
            used(at(3, 10, 1, 0), S1, P1, dear, "a2"),
            used(at(3, 10, 9, 0), S1, P1, dear, "a3"),
        ],
    );
    // (a session of two models, one of them without a price; and one with none but that)
    put(
        &claude_file(&w, "-zq-two", S2),
        &[
            used(at(3, 10, 10, 0), S2, P2, dear, "b1"),
            used(at(3, 10, 10, 1), S2, P2, odd, "b2"),
        ],
    );
    put(
        &claude_file(&w, "-zq-three", S3),
        &[used(at(3, 10, 11, 0), S3, "/zq/three", odd, "c1")],
    );
    u.spend_pass().unwrap();
    worked(
        &w,
        &[
            ("claude", S1, P1, at(3, 9, 22, 0), at(3, 10, 2, 30)),
            ("claude", S2, P2, at(3, 10, 9, 30), at(3, 10, 11, 0)),
        ],
    );
    let r = asked(&u, "day", "", "");
    let cost = |v: &Value| (v["spent"]["cost"].clone(), v["spent"]["unpriced"].clone());
    let of = |n: f64, part: bool| (json!(n * price), json!(part));
    assert_eq!(cost(&r["rows"][0]), of(3.0, true));
    assert_eq!(cost(&r["rows"][1]), of(1.0, false));
    assert_eq!(r["rows"][0]["spent"]["tokens"], json!(5_000_000));
    // (Sunday, on which nothing was used, says nothing rather than zero dollars)
    let u2 = asked(&u, "week", "", "");
    assert_eq!(cost(&u2["rows"][0]), of(4.0, true));
    let ps = r["open"]["projects"].as_array().unwrap();
    let names: Vec<&str> = ps.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["made-up/proj-one", "made-up/proj-two", "zq/three"]);
    assert_eq!(cost(&ps[0]), of(2.0, false));
    assert_eq!(cost(&ps[1]), of(1.0, true));
    assert_eq!(cost(&ps[1]["list"][0]), of(1.0, true));
    // (of a session whose tokens alone are known: it is there, with no hours and no price)
    assert_eq!(
        (
            &ps[2]["secs"],
            &ps[2]["spent"]["cost"],
            &ps[2]["list"][0]["id"]
        ),
        (&json!(0), &Value::Null, &json!(S3))
    );
    // (the projects come to what the day has)
    let all: f64 = ps.iter().filter_map(|p| p["spent"]["cost"].as_f64()).sum();
    assert_eq!(json!(all), r["rows"][0]["spent"]["cost"]);
    // (Monday chosen: its own; one agent asked for: only its own)
    let monday = asked(&u, "day", "", "2026-03-09");
    assert_eq!(cost(&monday["open"]["projects"][0]), of(1.0, false));
    let codex = asked(&u, "day", "codex", "");
    assert_eq!(codex["rows"][0]["spent"], Value::Null);
    assert_eq!(codex["open"]["projects"], json!([]));
    let text = report::text_of(&r);
    let dollars = |n: f64| format!("${:.2}", n * price);
    for want in [
        format!("{}*  5.0M", dollars(3.0)),
        format!("{}   1  made-up/proj-one", dollars(2.0)),
        "unpriced   1  zq/three".into(),
    ] {
        assert!(text.contains(&want), "{want}: {text}");
    }
}

#[test]
fn an_answer_is_cut_to_fit_and_says_so() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    let ids: Vec<(String, String)> = (0..150)
        .map(|i| {
            (
                format!("0a1b2c3d-0000-4000-9000-{i:012}"),
                format!("/zq/made-up/{}-{i}", "long-name-".repeat(12)),
            )
        })
        .collect();
    let spans: Vec<(&str, &str, &str, f64, f64)> = ids
        .iter()
        .enumerate()
        .map(|(i, (id, f))| {
            (
                "claude",
                id.as_str(),
                f.as_str(),
                now - 7200.0,
                now - 3600.0 - i as f64,
            )
        })
        .collect();
    worked(&w, &spans);
    let mut r = asked(&u, "day", "", "");
    let ps = r["open"]["projects"].as_array().unwrap();
    assert_eq!(
        (ps.len(), &r["open"]["rest"]["projects"]),
        (40, &json!(110))
    );
    let text = report::text_of(&r);
    assert!(text.len() <= report::ANSWER_MOST);
    assert!(text.contains("in 110 more projects"));
    report::fit(&mut r, 9000);
    assert!(
        r.to_string().len() <= 9000 && r["cut"]["projects"].as_u64() > Some(0),
        "{}",
        r["cut"]
    );
}

// ---------- the panel ----------

/// What a million tokens in cost, of the model `a_week` has them of.
fn a_million() -> f64 {
    let t = sturnus_usage::prices::Tokens {
        requests: 1,
        input: 1_000_000,
        ..Default::default()
    };
    sturnus_usage::prices::Prices::here()
        .cost("claude-opus-5-5", "", "", &t)
        .unwrap()
}

/// Six days of a made-up person's agents up to Tuesday 2026-03-10, noon, the same as the figures' test has them, and a
/// day before those; the week's allowance of one sign-in; a session whose name is markup.
fn a_week(w: &W) -> Usage {
    // (when a page was before them is kept from Sunday on)
    w.set_now(at(3, 8, 0, 0));
    let u = w.usage(&[]);
    w.set_now(at(3, 10, 12, 0));
    seen(w, at(3, 10, 9, 4), at(3, 10, 9, 40));
    seen(w, at(3, 10, 11, 20), at(3, 10, 11, 30));
    put(
        &claude_file(w, "-zq-one", S1),
        &[used(at(3, 10, 9, 30), S1, P1, "claude-opus-5-5", "a1")],
    );
    u.spend_pass().unwrap();
    worked(
        w,
        &[
            ("claude", S1, P1, at(3, 9, 22, 0), at(3, 10, 2, 30)),
            ("claude", S1, P1, at(3, 10, 9, 0), at(3, 10, 10, 0)),
            ("claude", S2, P2, at(3, 10, 9, 30), at(3, 10, 11, 0)),
            (
                "codex",
                "zq-thread",
                P2,
                at(3, 10, 10, 30),
                at(3, 10, 10, 45),
            ),
            ("claude", S2, P2, at(3, 5, 12, 0), at(3, 5, 13, 0)),
            ("claude", S3, MARKUP, at(3, 3, 8, 0), at(3, 3, 20, 0)),
        ],
    );
    w.book
        .tx(|c| {
            c.execute("INSERT INTO kept (id, title, made, at) VALUES ('k-1', ?, 0, 0)", [MARKUP])?;
            c.execute("INSERT INTO kept (id, title, made, at) VALUES ('k-2', 'zq', 0, 0)", [])?;
            c.execute("INSERT INTO segs (kept, n, kind, conv, began) VALUES ('k-1', 0, 'claude', ?, 0)", [S1])?;
            c.execute("INSERT INTO segs (kept, n, kind, conv, began) VALUES ('k-2', 0, 'claude', ?, 0)", [S2])?;
            c.execute_batch("CREATE TABLE went (kept TEXT, seg INTEGER, n INTEGER, matter TEXT, how TEXT, why TEXT, at REAL)")?;
            for (k, n, t) in [("k-1", 0, at(3, 10, 9, 0)), ("k-2", 0, at(3, 5, 12, 0)), ("k-2", 1, at(3, 5, 12, 9))] {
                c.execute("INSERT INTO went (kept, seg, n, at) VALUES (?, 0, ?, ?)", (k, n, t))?;
            }
            Ok(())
        })
        .unwrap();
    let now = w.now();
    let accounts = json!({"claude:a": {"kind": "claude", "at": now, "limits": [
        {"k": "7d", "mins": 10080, "pct": 40, "resets": now + 3.0 * 86400.0}]}});
    u.accounts.set(Some(Arc::new(Signed(accounts))));
    u
}

/// V with every text in it made markup (but what says which row is which), or every number.
fn spoilt(v: &Value, texts: bool) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| {
                    let keep = ["by", "key", "clock"].contains(&k.as_str()) && v.is_string();
                    (k.clone(), if keep { v.clone() } else { spoilt(v, texts) })
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|v| spoilt(v, texts)).collect()),
        Value::String(_) if texts => json!(MARKUP),
        Value::Number(_) if !texts => json!(MARKUP),
        _ => v.clone(),
    }
}

#[test]
fn the_panel_draws_what_the_route_answered_and_every_name_as_text() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    let u = a_week(&w);
    let day = asked(&u, "day", "", "");
    let mut answers = serde_json::Map::new();
    for (by, agent, of) in [
        ("day", "", ""),
        ("day", "", "2026-03-09"),
        ("day", "", "2026-03-08"),
        ("day", "codex", ""),
        ("week", "", ""),
    ] {
        answers.insert(
            format!("by={by}&agent={agent}&of={of}"),
            asked(&u, by, agent, of),
        );
    }
    // (whatever the deck would answer: markup in every text, in every number; another kind of thing in every place)
    let mut hostile = vec![
        spoilt(&day, true),
        spoilt(&day, false),
        spoilt(&asked(&u, "week", "", ""), true),
    ];
    for key in day.as_object().unwrap().keys() {
        for v in [
            Value::Null,
            json!(5),
            json!(MARKUP),
            json!([null, 5, MARKUP, {}]),
            json!({"x": MARKUP}),
        ] {
            hostile.push(with(day.clone(), json!({ key.as_str(): v })));
        }
    }
    let first = day["open"]["projects"][0]["key"].clone();
    let input = json!({
        "web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")),
        "active_js": format!("{}/web/active.js", env!("CARGO_MANIFEST_DIR")),
        "answers": answers, "hostile": hostile,
        "steps": [
            ["picked", ["acRow", "2026-03-09"]], ["empty", ["acRow", "2026-03-08"]], ["newest", ["acPick", "2026-03-10"]],
            ["open", ["acOpen", first]], ["codex", ["acAgent", "codex"]], ["back", ["acAgent", ""]],
            ["week", ["acBy", "week"]], ["how", ["acDo", "how"]],
        ],
    });
    let Some(out) = node("active_page.js", &input) else {
        return;
    };
    let html = |name: &str| {
        out["html"][name]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: {}", out["html"]))
            .to_string()
    };
    let says = |name: &str, words: &[&str]| {
        let h = html(name);
        for x in words {
            assert!(h.contains(x), "{name} does not say {x}: {h}");
        }
    };
    assert_eq!(
        out["parts"],
        json!([["over", "active"], ["figures", "active"]])
    );
    says("first", &["读取中"]);
    // (it comes in once)
    says("enter", &["class=\"ac in all\""]);
    says("day", &["class=\"ac\""]);
    // (today: 4.5 hours of twelve, 5.25 in all, two at once at most, the longest over midnight told whole only while it
    // goes on; what is usual out of the whole days before)
    says(
        "day",
        &[
            "今天 <i>3月10日 周二</i>",
            "<b>38</b><span>活跃指数</span><i>平时 2</i>",
            "活跃指数 38：过去的 12 小时里，有 agent 在干活的时间是 4.5 小时",
            "<b>4.5</b><u>小时</u><span>今天过了 12 小时</span>",
            "<b>5.3</b><u>小时</u><span>平均同时 1.2 个，最多 2 个</span>",
            "<b>2.5</b><u>小时</u><span>00:00–02:30</span>",
            "<b>7.5</b><u>小时</u><span>最长一段 02:30–09:00</span>",
            "<b>1</b><u>句</u><span>平均一句换来 5.3 小时工时</span>",
            "<b>3</b><u>个</u><span>没用子 agent</span>",
            "data-ac-row=\"2026-03-10\"",
            "aria-pressed=\"true\"><b>今天</b><i>周二</i>",
            "<b>昨天</b><i>周一</i>",
            "<b>03-08</b><i>周日</i>",
            "data-ac-agent=\"codex\"",
            ">Codex</button>",
            "<b>平时</b><i>6 天平均</i>",
            "最近 6 天平均每天空着",
            "href=\"#/plans\"",
            "Claude Code 本周额度",
            "已用 <b>40%</b>，周五 12:00 重置。",
            "到时还剩约 <b>30%</b>",
        ],
    );
    says(
        "day_en",
        &[
            "Today <i>Mar 10 Tue</i>",
            "Activity index",
            "of 12 h so far",
            "1.2 at once on average, 2 at most",
            "Plan something by the clock",
            "Yesterday",
        ],
    );
    // (what is usual is one figure, in the dial and in its row of the table)
    let day = html("day");
    let row = &day[day.find("6 天平均").unwrap()..];
    assert!(row[row.find("class=\"n\">").unwrap()..].starts_with("class=\"n\">2<"));
    // (another day: its own figures at once, where its hours went when they are there; then today again, asked for no
    // second time)
    says(
        "picked_before",
        &[
            "昨天 <i>3月9日 周一</i>",
            "<b>2</b><u>小时</u><span>一天 24 小时</span>",
            "读取中",
            "回到今天",
        ],
    );
    says(
        "picked",
        &[
            "made-up/proj-one",
            "class=\"on\" data-ac-row=\"2026-03-09\"",
        ],
    );
    assert!(!html("picked").contains("读取中"));
    says(
        "empty",
        &[
            "<b>0</b><span>活跃指数</span>",
            "没有会话在干活",
            "这段时间没有会话在干活。",
            "没说过话",
        ],
    );
    assert_eq!(
        (&out["asked"]["picked"], &out["asked"]["newest"]),
        (
            &json!(["/api/usage?active=1&by=day&agent=&of=2026-03-09"]),
            &json!([])
        )
    );
    // (a project opened: its sessions, one the record knows with its way there)
    assert!(!html("newest").contains("href=\"#/k/k-1\""));
    says(
        "open",
        &[
            "aria-expanded=\"true\"",
            "href=\"#/k/k-1\"",
            "你说了 1 句，最长连续 ",
        ],
    );
    // (one agent: its hours alone, and nothing of what is usual)
    says(
        "codex",
        &[
            "<b>15</b><u>分钟</u>",
            "aria-pressed=\"true\">Codex</button>",
        ],
    );
    beside_the_agents(&html, &says);
    assert!(!html("codex").contains("天平均") && !html("codex").contains("空档"));
    // (weeks: the days on the axis, what a day has on average)
    says(
        "week",
        &[
            "这周 <i>3月9日 – 3月15日</i>",
            "上周",
            "平均每天",
            "周一 22:00–周二 02:30",
            "每周",
            "<b>这周</b><i>03-09 起</i>",
        ],
    );
    // (in English too the days they begin on are said short enough for their column)
    says(
        "week_en",
        &[
            "<b>This week</b><i>03-09</i>",
            "<b>Last week</b><i>03-02</i>",
        ],
    );
    says("how", &["怎么算的", "不记内容，不发到任何地方"]);
    assert_eq!(out["stored"], json!({"deck.active.by": "week"}));
    // (what a piece of a strip says: 00:00; 02:24; half past nine; a free one; not come yet)
    let say = |i: usize| {
        (
            out["says"][i][0].as_str().unwrap().to_string(),
            out["says"][i][1].as_str().unwrap().to_string(),
        )
    };
    let two = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(say(0), two("00:00–00:15", "干活 15 分钟"));
    assert_eq!(say(2), two("09:15–09:30", "干活 15 分钟；你在 15 分钟"));
    assert_eq!(
        say(3),
        two("09:30–09:45", "干活 15 分钟，平均 2 个会话；你在 10 分钟")
    );
    assert_eq!(say(5), two("12:00–12:15", "还没到"));
    assert_eq!(say(7), two("周一 00:00–01:00", "没有 agent 在干活"));
    assert_eq!(
        say(8),
        two(
            "周二 09:00–10:00",
            "干活 60 分钟，平均 1.5 个会话；你在 40 分钟"
        )
    );
    // (and how it is drawn: what has not come yet begins at the clock's hand, what lies before the record where it does)
    assert_eq!(
        out["stops"],
        json!([
            "var(--ac-0) 0% 33.333%, var(--ac-1) 33.333% 55%, transparent 55% 100%",
            "var(--ac-1) 0% 75%, transparent 75% 100%",
            "transparent 0% 25%, var(--ac-0) 25% 75%, var(--ac-1) 75% 95%, transparent 95% 100%",
            "transparent 0% 100%",
        ])
    );
    // (asked for once a minute, not from a tab that is hidden, and after failures ever more seldom)
    let l = &out["loop"];
    // (four minutes: today once a minute; the week, which cannot be read, after 30 and 60 seconds and then 120)
    let apart = &l["apart"];
    let (day, week) = (&apart["by=day&agent=&of="], &apart["by=week&agent=&of="]);
    assert!((4..=5).contains(&day.as_u64().unwrap()), "{apart}");
    assert!((3..=4).contains(&week.as_u64().unwrap()), "{apart}");
    // (what the row says of today and what the panel's table does: the same hours, whichever day is looked at)
    let one = &out["one_today"];
    for (k, row, table) in [
        ("first", "1小时", " 1.0 "),
        ("older", "2小时", " 2.0 "),
        ("later", "3小时", " 3.0 "),
        ("unread", "5小时", " 5.0 "),
    ] {
        assert_eq!(one[k][0], json!(row), "{k}: {one}");
        assert!(one[k][1].as_str().unwrap().contains(table), "{k}: {one}");
    }
    assert_eq!(one["unread"][2], json!(true), "it is said: {one}");
    assert_eq!(one["older_asked"], json!(["2026-03-09"]));
    assert_eq!(
        one["minutes"],
        json!(["2026-03-09", "2026-03-09", "2026-03-09"])
    );
    assert_eq!(one["back"], json!([false, true, [""], true]), "read again");
    let n = |k: &str| l[k].as_i64().unwrap();
    assert!((1..=2).contains(&n("minute")) && n("hidden") == 0, "{l}");
    assert!((4..=10).contains(&n("failing")), "{l}");
    says("failed", &["刚才没读到新的", "活跃指数"]);
    says("none", &["没读到活动统计", "data-ac-do=\"again\""]);
    says("again", &["活跃指数"]);
    further_scenes(&out, &html, &says);
    todays_figures(&out["today"]);
    // (no name is markup anywhere, and nothing that is no word)
    let all = out["html"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v))
        .chain(
            out["hostile"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("hostile {i}"), v)),
        );
    for (name, h) in all {
        let h = h.as_str().unwrap();
        assert!(!h.contains("<img"), "{name}: markup in {h}");
        for odd in ["undefined", "NaN", "[object", ">null<", "Infinity"] {
            assert!(!h.contains(odd), "{name} says {odd}: {h}");
        }
    }
    assert!(html("open").contains("&lt;img src=x onerror=alert(1)&gt;"));
}

/// The person's time beside the agents' (`docs/design/briefs/72-person-and-agents.md`) as the panel draws it.
fn beside_the_agents(html: &dyn Fn(&str) -> String, says: &dyn Fn(&str, &[&str])) {
    // (two lengths side by side, each with whose it is for who hears the page)
    let three = |agents: &str, you: &str, cost: &str| {
        format!(
            "<b><span class=\"ac-hid\">agent </span>{agents}</b><b class=\"y\"><span class=\"ac-hid\">你 </span>{you}</b><b class=\"c\"><span class=\"ac-hid\">费用 </span>{cost}</b>"
        )
    };
    let two = |agents: &str, you: &str| three(agents, you, "–");
    // (the one session whose tokens there are: a million in, of a model with a price)
    let one = format!("${:.2}", a_million());
    // (today: there 8:58–9:40 and 11:20–11:30, 52 minutes, to 5.25 hours in all; of the 4.5 at work 40 minutes with them)
    says(
        "day",
        &[
            "<h4>你和 agent 的时间</h4><b>1 : 6.1</b><span>你花 1 小时，agent 干 6.1 小时</span>",
            "<dt>你</dt><dd><span class=\"b\" aria-hidden=\"true\"><i style=\"width:16.5%\"></i></span><b>52 分钟</b>",
            "<dt>agent</dt><dd><span class=\"b\" aria-hidden=\"true\"><i style=\"width:100.0%\"></i></span><b>5.3 小时</b>",
            "<p>在干活的 4.5 小时里</p>",
            "<i class=\"me\" style=\"flex:2400\"></i><i class=\"it\" style=\"flex:13800\"></i>",
            "你在 <b>40 分钟</b>",
            "agent 自己干 <b>3.8 小时</b>，占 85%；最长一段 2.5 小时，00:00–02:30",
            // (the line under the strip: from the quarter before nine, paler where they were there for less than half)
            "<i class=\"me\" style=\"background-image:linear-gradient(90deg, transparent 0% 36.458%, var(--ac-you-h) 36.458% 37.5%, var(--ac-you) 37.5% 40.625%,",
            "<span class=\"me\" style=\"background:conic-gradient(transparent 0% 36.458%,",
            "<td>5.3</td><td>0.9</td><td>1:6.1</td>",
            // (told from what they said alone, before the page's time was kept; how it is said once for all of them)
            "<td><u>≈</u>0.2</td><td>1:5.5</td>",
            "<span>≈ 只按你说的话推算，偏少</span>",
            // (whose it was; what was nobody's)
            &three("3.5 小时", "42 分钟", &one),
            "另有 10 分钟你在看页面、没说话，分不到哪个项目。",
        ],
    );
    says(
        "day_en",
        &[
            "Your time and the agents’",
            "6.1 h of theirs to 1 h of yours",
            "Of the 4.5 h at work",
            "By themselves <b>3.8 h</b>, 85%; the longest stretch 2.5 h, 00:00–02:30",
            "10 min more you had the page before you and said nothing",
        ],
    );
    let not = |name: &str, x: &str| assert!(!html(name).contains(x), "{name} says {x}");
    not("day", "起才记你看页面的时间");
    // (a project opened: its session's hours and the person's, each in its column)
    says(
        "open",
        &[
            &format!("{}</li>", three("3.5 小时", "42 分钟", &one)),
            "，1.0M token</i>",
            "<p class=\"u\"><span>1.0M token，缓存命中 0%</span></p>",
        ],
    );
    // (and in the figures of the day, and its row; Monday, with none, has a dash)
    says(
        "day",
        &[
            &format!("<dt>按 API 价格</dt><dd><b>{one}</b><span>平均每小时工时 $"),
            "<dt>用掉的 token</dt><dd><b>1.0M</b><span>缓存命中 0%</span></dd>",
            &format!("<td>1:6.1</td><td>{one}</td></tr>"),
            "<td>1:5.5</td><td>–</td></tr>",
            &format!("共 5.3 小时，{one}</span>"),
            "费用按 API 价格估算",
        ],
    );
    says(
        "picked",
        &["<dt>按 API 价格</dt><dd><b>–</b><span>没用 token</span></dd>"],
    );
    says(
        "codex",
        &["<dt>按 API 价格</dt><dd><b>–</b><span>没用 token</span></dd>"],
    );
    says(
        "day_en",
        &["<span class=\"ac-hid\">Agents </span>3.5 h</b>"],
    );
    // (a day on which nobody was at work and they were not there says nothing of either)
    not("empty", "你和 agent 的时间");
    // (one agent they said nothing to)
    says(
        "codex",
        &[
            "<h4>你和 Codex 的时间</h4><b>–</b><span>你没跟它说过话</span>",
            "它自己干 <b>15 分钟</b>，占 100%",
            "<td>0.0</td><td>–</td>",
        ],
    );
    // (a week in which it is kept from its last day on)
    says(
        "week",
        &["<b>1 : 8.4</b>", "<td><u>≈</u>0.2</td><td>1:71</td>"],
    );
    assert!(html("how").contains("自动发给会话的（新消息提醒、定时任务）不算你说的"));
    // (what is told from their words alone says so where it is chosen)
    says(
        "alone",
        &["<b>–</b><span>你不在，agent 自己干的</span>", "占 100%"],
    );
    says(
        "nobody",
        &["<b>–</b><span>没有会话在干活</span>", "<b>52 分钟</b>"],
    );
    not("nobody", "在干活的 ");
    says("little", &["<b>1 : 0.1</b>", "width:100.0%", "width:10.0%"]);
    says("much", &["<b>1 : 412</b>", "<td>1:412</td>"]);
    // (little is said to be little, not nothing)
    says(
        "hardly",
        &[
            "<b>1 : &lt;0.1</b>",
            "<td>&lt;0.1</td>",
            "<td>1:&lt;0.1</td>",
        ],
    );
    says(
        "seconds",
        &["<b>1 : 7.5</b>", "<b>不到 1 分钟</b>", "<b>3 分钟</b>"],
    );
    says("seconds_en", &["<b>under 1 min</b>"]);
    // (from when the pages' times are kept is said of a row that begins before that, and of no other)
    says(
        "since",
        &[
            "08:15 起才记你看页面的时间，之前只按你说的话推算",
            "<b><u>≈</u> ",
        ],
    );
    says(
        "since_en",
        &["is kept only since 08:15; before that your time is told from your words alone"],
    );
    not("whole", "起才记你看页面的时间");
    not("whole", "<b><u>≈</u> ");
    // (words of theirs are never said not to be there, though none of the row's time came to them)
    says("untimed_codex", &["<b>–</b><span>你跟它说了 2 句</span>"]);
    not("untimed_codex", "你没跟它说过话");
    says("untimed", &["<b>–</b><span>你说了 2 句</span>"]);
    // (all of the hours and of the person's time is there however many projects there are)
    says(
        "many",
        &["另外 119 个项目（其中 85 个只有合计），13.4 小时"],
    );
    says(
        "many_en",
        &["119 more projects (85 of them only as a sum), 13.4 h"],
    );
    not("many", "其余 85 个项目");
    says(
        "many_all",
        &[
            &format!(
                "其余 85 个项目</span><span class=\"b\"></span>{}",
                two("4 小时", "2.8 小时")
            ),
            "只看前 6 个",
        ],
    );
    // (both bars of a project by one scale; no work is no bar)
    says(
        "mostly_me",
        &[
            "<i style=\"width:7%\"></i><i class=\"me\" style=\"width:100.0%\"></i>",
            &format!(
                "<i style=\"width:0%\"></i><i class=\"me\" style=\"width:6.7%\"></i></span>{}",
                two("–", "2 分钟")
            ),
        ],
    );
    // (a moment is said to be one, never to be nothing)
    says(
        "moments",
        &[
            &format!(
                "<i class=\"me\" style=\"width:3.3%\"></i></span>{}",
                two("10 分钟", "不到 1 分钟")
            ),
            &format!(
                "<i class=\"me\" style=\"width:2.0%\"></i></span>{}",
                two("–", "不到 1 分钟")
            ),
            "另有 不到 1 分钟你在看页面、没说话，分不到哪个项目。",
            "最长一段 不到 1 分钟，10:00</",
        ],
    );
    says(
        "moments_week",
        &["最长一段 不到 1 分钟，周二 10:00</", "周二 10:00–10:01</"],
    );
    says(
        "pages_only",
        &[
            "这段时间没有会话在干活。",
            "<p class=\"ac-apart\">15 分钟你在看页面、没说话，分不到哪个项目。</p>",
        ],
    );
    says(
        "late",
        &[
            "var(--ac-1) 98.958% 99.306%, transparent 99.306% 100%",
            "var(--ac-you) 98.958% 99.306%, transparent 99.306% 100%",
        ],
    );
}

/// Today's figures, as the row on 「统计」 and on 总览 and the desk's card have them (T: what `active_page.js` tells of
/// them): out of the panel's own answer while it is of today and of all agents, and out of one of their own else.
fn todays_figures(t: &Value) {
    let has = |k: &str, words: &[&str]| {
        let h = t[k]
            .as_str()
            .unwrap_or_else(|| panic!("{k} is no text: {}", t[k]));
        for x in words {
            assert!(h.contains(x), "{k} does not say {x}: {h}");
        }
    };
    let (all, claude) = ("by=day&agent=&of=", "by=week&agent=codex&of=");
    assert_eq!(t["part"], json!("spend"));
    assert_eq!(
        t["none"],
        json!([
            [
                ["work", "累计工时", "<b>–</b>", ""],
                ["you", "你的时间", "<b>–</b>", ""],
                ["cost", "按 API 价格", "<b>–</b>", ""]
            ],
            "读取中……",
            "",
            ""
        ])
    );
    assert_eq!(t["once"], json!([all]), "shown twice, asked for once");
    assert_eq!(
        t["list"],
        json!([
            [
                "work",
                "累计工时",
                "<b>5.3</b><u>小时</u>",
                "在干活 4.5 小时"
            ],
            [
                "you",
                "你的时间",
                "<b>52</b><u>分钟</u>",
                "你和 agent 1 : 6.1"
            ],
            ["cost", "按 API 价格", "<b>$4.00</b>", "1.0M token"]
        ])
    );
    assert_eq!(
        t["list_en"][0],
        json!([
            "work",
            "Hours in all",
            "<b>5.3</b><u>h</u>",
            "at work 4.5 h"
        ])
    );
    assert_eq!(
        (&t["day"], &t["note"]),
        (&json!("3月10日 周二"), &json!(""))
    );
    has(
        "strip",
        &[
            "data-ac-cells=\"2026-03-10\" data-ac-of=\"today\"",
            "class=\"now\"",
        ],
    );
    assert_eq!(t["apart"], json!(true), "the panel is on weeks of Codex");
    assert_eq!(t["both"], json!([all, claude]));
    // (a piece of its strip is said out of its own answer; the panel, on weeks, has no such day)
    assert_eq!(t["tip"][0][0], json!("09:15–09:30"));
    assert_eq!(t["tip"][1], Value::Null);
    has(
        "thread_week",
        &[
            "<span>今天</span>",
            "<span>昨天</span>",
            "data-ac-of=\"today\"",
        ],
    );
    has("thread_where", &["made-up/proj-one"]);
    assert_eq!(t["card"], json!([[all], true]));
    assert_eq!(
        (&t["no_card"], &t["cleared"]),
        (&json!(false), &json!([true, "<b>–</b>"]))
    );
    has("failed", &["没读到今天的数字", "data-ac-today"]);
    assert_eq!(t["again"], json!([t["list"][0][2], ""]));
    assert_eq!(t["stale"][0], t["list"][0][2]);
    assert!(
        t["stale"][1]
            .as_str()
            .unwrap()
            .contains("刚才没读到新的，这是 12:00 的数字"),
        "{}",
        t["stale"]
    );
    has("behind", &["还在读对话文件"]);
    has("nowhere", &["今天还没有会话干过活"]);
    has("unread", &["读取中"]);
}

/// What the page does with the pointer, a finger and the keys, with an answer that does not come, comes too late or is
/// of a deck that still reads (OUT: what `active_page.js` tells of its further scenes).
fn further_scenes(out: &Value, html: &dyn Fn(&str) -> String, says: &dyn Fn(&str, &[&str])) {
    let not = |name: &str, words: &[&str]| {
        let h = html(name);
        for x in words {
            assert!(!h.contains(x), "{name} says {x}: {h}");
        }
    };
    // (what the work cost, as it is written)
    let head = "<dt>按 API 价格</dt><dd><b>";
    let none = "<span class=\"ac-un\" title=\"这个模型没有价格\">无价格</span>";
    says(
        "cost_none",
        &[
            &format!("{head}{none}</b>"),
            "950 token",
            "费用 </span><span class=\"ac-un\"",
        ],
    );
    not("cost_none", &["$0.00", "缓存命中"]);
    says(
        "cost_part",
        &[
            "$12.35<sup title=\"其中有的模型没有价格",
            "<td>$12<sup",
            "1.2M token，缓存命中 95%",
        ],
    );
    says("cost_cents", &["<b>&lt;$0.01</b>"]);
    says("cost_much", &["<b>$12,346</b>", "<b>3.4B</b>"]);
    says("cost_behind", &["用量还没读完，会再涨"]);
    // (nothing of the day read yet is not a day on which nothing was used; and what an hour comes to lacks the part
    // without a price too)
    says("cost_unread", &["<b>–</b><span>用量还没读完</span>"]);
    let part = html("cost_part");
    let hour = part.split("平均每小时工时 $").nth(1).unwrap();
    assert!(hour.split("</dd>").next().unwrap().contains(">*</sup>"));
    says(
        "how",
        &["按各模型的 API 标价折成美元（20", "data-fg-go=\"spend\""],
    );
    // (the pointer on a strip and on the dial's ring; in the ring's middle, or beside it, nothing is said; a finger
    // that drags the page over a strip says nothing either, one that touches it does)
    let nine = "干活 15 分钟；你在 15 分钟";
    let at_nine = json!(["09:15–09:30", nine, "translate(412px, 74px)"]);
    let on_ring = json!(["09:15–09:30", nine, "translate(100px, 220px)"]);
    let tip = &out["tip"];
    for (name, want) in [
        ("strip", at_nine.clone()),
        ("beside", Value::Null),
        ("ring", on_ring.clone()),
        ("middle", Value::Null),
        ("again", on_ring),
        ("outside", Value::Null),
        (
            "usual",
            json!([
                "22–23 点",
                "平时 17% 的时间有 agent 在干活",
                "translate(940px, 450px)"
            ]),
        ),
        (
            "edge",
            json!(["00:00–00:15", "干活 15 分钟", "translate(40px, 74px)"]),
        ),
        ("dragged", Value::Null),
        ("pressed", Value::Null),
        ("touched", at_nine),
        (
            "gone",
            json!([
                ["pointerleave", true, null],
                ["scroll", true, null],
                ["hashchange", true, null],
                ["focusout", true, null]
            ]),
        ),
    ] {
        assert_eq!(tip[name], want, "{name}");
    }
    // (the keys on the dial: a quarter of an hour each, an hour by Page Up; the ends hold; what is no key of its own is
    // left to the page)
    let (first, last, now) = (
        "00:00–00:15，干活 15 分钟",
        "23:45–24:00，还没到",
        "11:45–12:00，没有 agent 在干活",
    );
    let (second, sixth) = ("00:15–00:30，干活 15 分钟", "01:15–01:30，干活 15 分钟");
    let want: Vec<Value> = [
        ("ArrowLeft", 47, now, true, 1),
        ("Home", 0, first, true, 2),
        ("ArrowLeft", 0, first, true, 3),
        ("ArrowRight", 1, second, true, 4),
        ("PageUp", 5, sixth, true, 5),
        ("PageDown", 1, second, true, 6),
        ("End", 95, last, true, 7),
        ("ArrowUp", 95, last, true, 8),
        ("Escape", 95, last, false, 8),
        ("Tab", 95, last, false, 8),
        ("ArrowDown", 95, last, false, 8),
    ]
    .iter()
    .map(|(k, at, text, shown, taken)| json!([k, at, at.to_string(), text, shown, taken]))
    .collect();
    assert_eq!(out["keys"], json!(want));
    says(
        "eye",
        &[
            "aria-valuenow=\"95\" aria-valuetext=\"23:45–24:00，还没到\"",
            "aria-valuemax=\"95\"",
        ],
    );
    let week: Vec<(i64, &str)> = out["keys_week"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k[1].as_i64().unwrap(), k[3].as_str().unwrap()))
        .collect();
    assert_eq!(
        week,
        [
            (0, "周一 00:00–01:00，没有 agent 在干活"),
            (24, "周二 00:00–01:00，干活 60 分钟"),
            (25, "周二 01:00–02:00，干活 60 分钟"),
        ]
    );
    // (another agent asked for: what was there stands, paler, until the answer; where none comes it does not stand for
    // it. Another day of the same agents: its figures are there, only where its hours went is not)
    says("changing", &["class=\"ac wait\"", "<b>38</b>"]);
    says(
        "unread",
        &[
            "没读到活动统计",
            "data-ac-do=\"again\"",
            "aria-pressed=\"true\">Claude Code</button>",
        ],
    );
    not("unread", &["活跃指数", "每天"]);
    says("returned", &["class=\"ac\"", "<b>38</b>"]);
    not("returned", &["没读到"]);
    says(
        "unread_day",
        &["昨天 <i>", "这一段没读到", "data-ac-do=\"again\""],
    );
    not("unread_day", &["刚才没读到新的"]); // (the days are of now: only whose hours that day's were is missing)
    says("read_day", &["昨天 <i>", "made-up/proj-one"]);
    not("read_day", &["没读到", "读取中"]);
    // (cleared while an answer was under way: what that one says is not drawn)
    says("clearing", &["读取中"]);
    not("clearing", &["活跃指数"]);
    assert_eq!(out["cleared"], json!([0, "", true]));
    says(
        "cleared",
        &["<b>0</b><span>活跃指数</span>", "没有会话在干活"],
    );
    assert_eq!(
        out["asked"]["meanwhile"],
        json!(["/api/usage?active=1&by=day&agent=codex&of="])
    );
    assert_eq!(out["kept"], json!([24, "by=day&agent=&of=2026-01-29"]));
    // (while the deck still reads)
    assert_eq!(
        (&out["loop"]["reading"], &out["loop"]["nothing"]),
        (&json!(6), &json!(6))
    );
    says(
        "reading",
        &[
            "还在读对话文件：已读 500 MB / 2.0 GB，数字会继续涨",
            "<dt>空着</dt><dd><b>–</b><span>还没读完</span>",
        ],
    );
    not("reading", &["<span>最长一段"]);
    says("reading_on", &["还在读对话文件，数字会继续涨"]);
    says("nothing", &["读取中"]);
    not("nothing", &["没读到", "活跃指数"]);
    // (the older days fold away, but for the one chosen)
    let rows = |name: &str| html(name).matches("data-ac-row=").count();
    assert_eq!(
        (rows("folded"), rows("folded_old"), rows("unfolded")),
        (10, 11, 16)
    );
    says("folded", &["再往前 6 天"]);
    says(
        "folded_old",
        &["再往前 5 天", "class=\"on\" data-ac-row=\"2026-02-25\""],
    );
    says("unfolded", &["只看最近 10 天"]);
    assert_eq!(rows("folded_phone"), 7);
    says(
        "begun",
        &["<span>还没读到</span>", "<b>0</b><span>活跃指数</span>"],
    );
    not("begun", &["一直在干活"]);
    says("idle", &["<i>平时 0</i>", "平时 <b>整天</b>"]);
    says(
        "whys",
        &[
            "对话文件读完再估到时能剩多少。",
            "这个数字有些旧了，估不准到时能剩多少。",
            "用得还少，估不准到时能剩多少。",
        ],
    );
    assert_eq!(out["focused"], json!([{"preventScroll": true}]));
}

/// The whole page with both plugins that give figures (`figures_page.js`): 「统计」, 总览 and the desk's card say the same,
/// each in its own form, and ask the deck for no more than they show.
#[test]
fn the_same_figures_stand_in_all_three_places() {
    let w = W::new();
    let _zone = Zone::new("UTC");
    let u = a_week(&w);
    const GIB: u64 = 1 << 30;
    const GB: u64 = 1_000_000_000;
    let points: Vec<Value> = (0..20)
        .map(|i| json!([1_000_000 + i * 300, 0.2, 0.4, 5 * GIB, 100 * GB]))
        .collect();
    let machine = json!({"ok": true, "at": 1.0, "cpu": {"share": 0.25, "cores": 14, "load": [3.25, 2, 1]},
        "mem": {"total": 16 * GIB, "used": 15 * GIB, "level": 1, "swap_used": 0, "swap_total": 0},
        "disk": {"total": 500 * GB, "left": 20 * GB, "level": 1}, "line": {"points": points},
        "who": {"soon": false, "shared": false, "sessions": [], "self": {"mem": 1, "cpu": 0, "n": 1},
                "others": [{"name": "made-up", "mem": 2 * GIB, "cpu": 1.0, "n": 3}],
                "more": {"mem": 0, "cpu": 0, "n": 0}}});
    let mut spend = u.spend_report(7, None).unwrap();
    spend["ok"] = json!(true);
    for (scene, phone) in [
        ("page", false),
        ("page", true),
        ("tabs", false),
        ("tabs", true),
        ("sight", false),
        ("cost", false),
        ("over", false),
        ("over", true),
        ("opens", false),
        ("leaves", false),
        ("card", false),
    ] {
        let input = json!({"root": format!("{}/../..", env!("CARGO_MANIFEST_DIR")), "phone": phone, "scene": scene,
                           "active": asked(&u, "day", "", ""), "machine": machine, "spend": spend});
        let Some(out) = node("figures_page.js", &input) else {
            return;
        };
        assert_eq!(out, json!("ok"), "{scene}, phone {phone}");
    }
}
