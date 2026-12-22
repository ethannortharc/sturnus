//! What a conversation says of its background: a command that goes to the background and ends, one moved there when its
//! time was up, a watch and its events, sub-agents begun, ended and written to again; a note that only quotes one, an
//! ordinary command's answer and a to-do list's; read on from where it was read to, a half-written line, a file made
//! anew, a very long one. Every id, command and time is made up.

use std::fs::{self, OpenOptions};
use std::io::Write;

use serde_json::{Value, json};
use sturnus_transcripts::{FURTHEST_BACK, Kind, Left, left_running};

struct Conv {
    _dir: tempfile::TempDir,
    path: String,
}

impl Conv {
    fn new() -> Conv {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.jsonl").to_string_lossy().into_owned();
        fs::write(&path, "").unwrap();
        Conv { _dir: dir, path }
    }
    fn raw(&self, text: &str) {
        let mut f = OpenOptions::new().append(true).open(&self.path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }
    fn say(&self, mut line: Value, second: u32) {
        line["timestamp"] = json!(format!(
            "2026-03-10T10:{:02}:{:02}.500Z",
            second / 60,
            second % 60
        ));
        self.raw(&format!("{line}\n"));
    }
    fn ask(&self, name: &str, call: &str, cmd: &str, what: &str, second: u32) {
        self.say(
            json!({"type": "assistant", "message": {"role": "assistant", "content": [
                {"type": "text", "text": "I start it."},
                {"type": "tool_use", "id": call, "name": name, "input": {"command": cmd, "description": what, "run_in_background": true}}]}}),
            second,
        );
    }
    fn answer(&self, call: &str, result: Value, words: &str, second: u32) {
        self.say(
            json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": call, "content": words}]},
                   "toolUseResult": result}),
            second,
        );
    }
    fn note(&self, body: &str, second: u32) {
        self.say(
            json!({"type": "queue-operation", "operation": "enqueue", "content": format!("<task-notification>\n{body}\n</task-notification>")}),
            second,
        );
    }
    fn left(&self) -> Left {
        left_running(&self.path)
    }
}

fn ids(runs: &[sturnus_transcripts::Run]) -> Vec<&str> {
    runs.iter().map(|r| r.id.as_str()).collect()
}

/// 2026-03-10T10:00:00Z.
const T: f64 = 1_773_136_800.0;

#[test]
fn a_command_begins_and_ends() {
    let c = Conv::new();
    c.ask("Bash", "toolu_1", "make  all\n  -j4", "Build it all", 1);
    // (an ordinary command: its answer names no run)
    c.ask("Bash", "toolu_2", "ls", "List", 2);
    c.answer("toolu_2", json!({"stdout": "a", "stderr": ""}), "a", 2);
    let l = c.left();
    assert!(l.open.is_empty() && l.ended.is_empty());
    assert_eq!(ids(&l.asked), ["toolu_1", "toolu_2"]);
    assert_eq!(l.from, 0.0);
    c.answer(
        "toolu_1",
        json!({"stdout": "", "backgroundTaskId": "bkx81q", "backgroundOutputPath": "/tmp/x/tasks/bkx81q.output"}),
        "Command running in background with ID: bkx81q.",
        3,
    );
    let l = c.left();
    assert_eq!(l.open.len(), 1);
    let r = &l.open[0];
    assert_eq!(
        (r.id.as_str(), r.kind, r.what.as_str(), r.cmd.as_str()),
        ("bkx81q", Kind::Command, "Build it all", "make  all\n  -j4")
    );
    assert_eq!((r.start, r.end), (T + 1.0, 0.0));
    assert_eq!(r.out, "/tmp/x/tasks/bkx81q.output");
    // (someone's words that quote such a note end nothing)
    c.say(
        json!({"type": "user", "message": {"role": "user", "content": "look: <task-notification><task-id>bkx81q</task-id><status>completed</status>"}}),
        4,
    );
    c.answer(
        "toolu_9",
        json!({"stdout": "<task-notification><task-id>bkx81q</task-id><status>failed</status>"}),
        "x",
        4,
    );
    assert_eq!(c.left().open.len(), 1);
    c.note(
        "<task-id>bkx81q</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>failed</status>\n<summary>Background command \"Build it all\" failed with exit code 2</summary>",
        65,
    );
    let l = c.left();
    assert!(l.open.is_empty());
    let r = &l.ended[0];
    assert_eq!(
        (r.id.as_str(), r.how.as_str(), r.code, r.end),
        ("bkx81q", "failed", Some(2), T + 65.0)
    );
    assert_eq!(r.what, "Build it all");
}

#[test]
fn one_moved_there_when_its_time_was_up_and_one_stopped() {
    let c = Conv::new();
    c.ask("Bash", "toolu_1", "long", "Long", 1);
    // (an older Claude Code names the file only in its words)
    c.answer(
        "toolu_1",
        json!({"stdout": "", "backgroundTaskId": "b1111", "timedOutAfterMs": 120000}),
        "Moved to the background. Output is being written to: /private/tmp/u/p/s/tasks/b1111.output. You will be told.",
        121,
    );
    // (one whose call was not read: known by its id alone)
    c.answer("toolu_x", json!({"backgroundTaskId": "b2222"}), "", 122);
    let l = c.left();
    assert_eq!(ids(&l.open), ["b1111", "b2222"]);
    assert_eq!(l.open[0].out, "/private/tmp/u/p/s/tasks/b1111.output");
    assert_eq!(l.open[0].start, T + 1.0);
    assert_eq!((l.open[1].what.as_str(), l.open[1].start), ("", T + 122.0));
    assert_eq!((l.open[0].said, l.open[1].said), (T + 121.0, T + 122.0));
    c.answer(
        "toolu_3",
        json!({"message": "Successfully stopped task", "task_id": "b1111", "task_type": "local_bash", "command": "long"}),
        "",
        130,
    );
    // (and the note that follows changes nothing)
    c.note(
        "<task-id>b1111</task-id>\n<status>killed</status>\n<summary>was stopped</summary>",
        131,
    );
    let l = c.left();
    assert_eq!(ids(&l.open), ["b2222"]);
    assert_eq!(
        (l.ended.len(), l.ended[0].how.as_str(), l.ended[0].end),
        (1, "stopped", T + 130.0)
    );
}

#[test]
fn a_watch_goes_on_through_its_events() {
    let c = Conv::new();
    c.ask(
        "Monitor",
        "toolu_1",
        "tail -f log | grep ERR",
        "Errors in the log",
        1,
    );
    c.answer(
        "toolu_1",
        json!({"taskId": "m3333", "timeoutMs": 300000}),
        "",
        2,
    );
    // (a to-do list's answer has a `taskId` too)
    c.say(json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "toolu_2", "name": "TaskUpdate", "input": {"taskId": "12345"}}]}}), 3);
    c.answer(
        "toolu_2",
        json!({"success": true, "taskId": "12345"}),
        "",
        3,
    );
    c.note("<task-id>m3333</task-id>\n<summary>Monitor event</summary>\n<event><status>completed</status></event>", 4);
    let l = c.left();
    assert_eq!(ids(&l.open), ["m3333"]);
    assert_eq!(
        (l.open[0].kind, l.open[0].what.as_str()),
        (Kind::Watch, "Errors in the log")
    );
    c.note("<task-id>m3333</task-id>\n<status>completed</status>\n<summary>Monitor stream ended</summary>", 9);
    assert!(c.left().open.is_empty());
}

#[test]
fn sub_agents_begin_end_and_are_written_to_again() {
    let c = Conv::new();
    let begun = |id: &str, what: &str| json!({"isAsync": true, "status": "async_launched", "agentId": id, "description": what, "outputFile": "/x"});
    c.answer("toolu_1", begun("a0000001", "Look at it"), "", 1);
    c.answer("toolu_2", begun("a0000002", "Build it"), "", 2);
    // (one waited for is no run in the background)
    c.answer(
        "toolu_3",
        json!({"status": "completed", "agentId": "a0000003", "content": []}),
        "",
        3,
    );
    assert_eq!(ids(&c.left().open), ["a0000001", "a0000002"]);
    assert_eq!(c.left().open[0].kind, Kind::Agent);
    // (what it said stands after its end, and may hold another's; two may end in one note)
    c.note("<task-id>a0000001</task-id>\n<status>completed</status>\n<summary>done</summary>\n<result><task-id>a0000002</task-id><status>failed</status> exit code 9</result>", 4);
    let l = c.left();
    assert_eq!(ids(&l.open), ["a0000002"]);
    assert_eq!((ids(&l.ended), l.ended[0].code), (vec!["a0000001"], None));
    c.answer(
        "toolu_4",
        json!({"success": true, "resumedAgentId": "a0000001"}),
        "",
        10,
    );
    let l = c.left();
    assert_eq!(ids(&l.open), ["a0000002", "a0000001"]);
    assert_eq!(
        (l.open[1].what.as_str(), l.open[1].start),
        ("Look at it", T + 10.0)
    );
    assert!(l.ended.is_empty());
    c.note("<task-id>a0000001</task-id>\n<task-id>a0000002</task-id>\n<status>stopped</status>\n<summary>2 agents stopped</summary>", 11);
    let l = c.left();
    assert!(l.open.is_empty());
    assert_eq!(ids(&l.ended), ["a0000002", "a0000001"]);
}

#[test]
fn it_is_read_on_from_where_it_was_read_to() {
    let c = Conv::new();
    c.ask("Bash", "toolu_1", "one", "One", 1);
    assert_eq!(c.left().asked.len(), 1);
    // (a line half written is read when it is whole)
    let line = json!({"type": "user", "timestamp": "2026-03-10T10:00:02.000Z", "message": {"content": [{"tool_use_id": "toolu_1", "content": ""}]},
                      "toolUseResult": {"backgroundTaskId": "b1111"}})
    .to_string();
    c.raw(&line[..40]);
    assert!(c.left().open.is_empty());
    c.raw(&line[40..]);
    assert!(c.left().open.is_empty(), "no line's end yet");
    c.raw("\n");
    assert_eq!(ids(&c.left().open), ["b1111"]);
    assert_eq!(c.left().asked.len(), 1, "nothing read twice");
    assert_eq!(
        (c.left().open[0].start, c.left().open[0].said),
        (T + 1.0, T + 2.0)
    );
    // (what was read is not read again: here it is written over with what would be another run)
    let was = fs::read_to_string(&c.path).unwrap();
    let mut f = fs::OpenOptions::new().write(true).open(&c.path).unwrap();
    f.write_all(was.replace("b1111", "b2222").as_bytes())
        .unwrap();
    c.ask("Bash", "toolu_2", "two", "Two", 3);
    assert_eq!(ids(&c.left().open), ["b1111"]);
    assert_eq!(c.left().asked.len(), 2);
    // (made anew under the same name: read from its beginning)
    let other = format!("{}.new", c.path);
    let long = format!(
        "{{\"type\":\"user\",\"x\":\"{}\"}}\n",
        "y".repeat(4 * was.len())
    );
    fs::write(&other, long).unwrap();
    fs::rename(&other, &c.path).unwrap();
    assert!(
        c.left().open.is_empty(),
        "longer than the one before it, too"
    );
    // (gone: what was read stands, and nothing fails)
    fs::remove_file(&c.path).unwrap();
    assert!(c.left().open.is_empty());
    assert!(left_running("/nowhere/at/all.jsonl").open.is_empty());
}

#[test]
fn of_a_very_long_one_only_the_end_is_read() {
    let c = Conv::new();
    c.ask("Bash", "toolu_0", "early", "Early", 1);
    c.answer("toolu_0", json!({"backgroundTaskId": "b0000"}), "", 1);
    let filler = format!(
        "{{\"type\":\"user\",\"x\":\"{}\"}}\n",
        "y".repeat(1_000_000)
    );
    for _ in 0..=(FURTHEST_BACK / 1_000_000) {
        c.raw(&filler);
    }
    c.ask("Bash", "toolu_1", "late", "Late", 90);
    c.answer("toolu_1", json!({"backgroundTaskId": "b1111"}), "", 91);
    let l = c.left();
    assert_eq!(ids(&l.open), ["b1111"]);
    assert_eq!(l.from, T + 90.0, "whole since the first line with a time");
    // (as much passed over later: what was open may have ended there, and is as if it was not read)
    for _ in 0..=(FURTHEST_BACK / 1_000_000) {
        c.raw(&filler);
    }
    c.ask("Bash", "toolu_2", "last", "Last", 95);
    let l = c.left();
    assert!(l.open.is_empty());
    assert_eq!((l.asked.len(), l.from), (1, T + 95.0));
}

#[test]
fn a_note_quoted_after_a_real_one_ends_nothing() {
    let c = Conv::new();
    for (call, id) in [("toolu_1", "b1111"), ("toolu_2", "b2222")] {
        c.ask("Bash", call, "x", "X", 1);
        c.answer(call, json!({"backgroundTaskId": id}), "", 1);
    }
    c.note("<task-id>b1111</task-id>\n<status>completed</status>\n<summary>s</summary>\n</task-notification>\nlike this one: <task-id>b2222</task-id> <status>completed</status>", 2);
    assert_eq!(ids(&c.left().open), ["b2222"]);
}

#[test]
fn what_is_kept_is_bounded() {
    let c = Conv::new();
    for i in 0..300 {
        let (call, id) = (format!("toolu_{i}"), format!("b{i:04}"));
        c.ask("Bash", &call, "x", "X", 1);
        c.answer(&call, json!({"backgroundTaskId": id}), "", 1);
    }
    let l = c.left();
    assert_eq!((l.asked.len(), l.open.len()), (128, 200));
    assert_eq!(l.open.last().unwrap().id, "b0299");
    for i in 100..300 {
        c.note(&format!("<task-id>b{i:04}</task-id>\n<status>completed</status>\n<summary>(exit code 0)</summary>"), 2);
    }
    let l = c.left();
    assert!(l.open.is_empty());
    assert_eq!(
        (l.ended.len(), l.ended[0].id.as_str(), l.ended[0].code),
        (12, "b0299", Some(0))
    );
}

#[test]
fn a_note_that_does_not_end_is_none() {
    let c = Conv::new();
    c.ask("Bash", "toolu_1", "x", "X", 1);
    c.answer("toolu_1", json!({"backgroundTaskId": "b1111"}), "", 1);
    c.say(
        json!({"type": "user", "message": {"role": "user", "content":
            "<task-notification><task-id>b1111</task-id><status>failed</status> is what I saw: why?"}}),
        2,
    );
    assert_eq!(ids(&c.left().open), ["b1111"]);
}

/// After a stretch that was passed over, from when on it is read whole is known by the first line with a time, also
/// where that one is written only later.
#[test]
fn from_when_on_it_is_whole_is_known_once_a_line_with_a_time_is_read() {
    let c = Conv::new();
    assert!(!c.left().read);
    let filler = format!("{{\"x\":\"{}\"}}\n", "y".repeat(1_000_000));
    for _ in 0..=(FURTHEST_BACK / 1_000_000) {
        c.raw(&filler);
    }
    let l = c.left();
    assert!(
        l.read && l.from > T * 1e6,
        "nothing is known yet: {}",
        l.from
    );
    c.ask("Bash", "toolu_1", "late", "Late", 90);
    assert_eq!(c.left().from, T + 90.0);
    c.ask("Bash", "toolu_2", "later", "Later", 95);
    assert_eq!(c.left().from, T + 90.0);
}
