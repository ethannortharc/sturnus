//! Whether a Codex thread's last turn ended on an error, as made-up conversation files say it
//! (`sturnus_transcripts::codex_error`): each documented shape of the error, the lines a turn's end leaves after it, a
//! turn begun after it, lines that are no JSON or cut short, and a file larger than what is read of it.

use serde_json::{Value, json};
use sturnus_transcripts::{ERROR_TAIL, codex_error};

fn file(dir: &tempfile::TempDir, lines: &[Value]) -> String {
    let p = dir.path().join("rollout-2026-01-01T00-00-00-x.jsonl");
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn meta() -> Value {
    json!({"type": "session_meta", "timestamp": "2026-01-01T00:00:00.000Z", "payload": {"id": "x", "cwd": "/made/up"}})
}

fn turn(text: &str) -> Vec<Value> {
    vec![
        json!({"type": "turn_context", "timestamp": "2026-01-01T00:00:01.000Z", "payload": {"model": "m"}}),
        json!({"type": "event_msg", "timestamp": "2026-01-01T00:00:01.000Z", "payload": {"type": "user_message", "message": text}}),
        json!({"type": "response_item", "timestamp": "2026-01-01T00:00:02.000Z", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "on it"}]}}),
    ]
}

fn error(info: Value) -> Value {
    json!({"type": "event_msg", "timestamp": "2026-01-01T00:10:00.000Z",
           "payload": {"type": "error", "message": "You've hit your usage limit. Try again in 2 hours.", "codex_error_info": info}})
}

#[test]
fn an_error_that_ended_the_last_turn_is_found_in_each_shape() {
    let d = tempfile::tempdir().unwrap();
    for info in [
        json!("usage_limit_exceeded"),
        json!({"response_stream_disconnected": {"http_status_code": 500}}),
        json!(null),
        json!([1, 2]),
        json!("a_kind_not_known_yet"),
    ] {
        let mut lines = vec![meta()];
        lines.extend(turn("fix the build"));
        lines.push(error(info.clone()));
        let (at, p) = codex_error(&file(&d, &lines)).unwrap_or_else(|| panic!("{info}"));
        assert_eq!(at, 1_767_226_200.0, "{info}");
        assert_eq!(p["type"], "error");
        assert_eq!(p["codex_error_info"], info);
    }
}

#[test]
fn what_a_turn_s_end_leaves_after_the_error_is_passed_over_and_a_new_turn_is_not() {
    let d = tempfile::tempdir().unwrap();
    let mut lines = vec![meta()];
    lines.extend(turn("fix the build"));
    lines.push(error(json!("usage_limit_exceeded")));
    lines.push(json!({"type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"primary": {"used_percent": 100}}}}));
    lines.push(json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": null}}));
    let p = file(&d, &lines);
    // (a line cut short, and one that is no JSON, at the end: passed over)
    std::fs::write(
        &p,
        std::fs::read_to_string(&p).unwrap() + "not json\n{\"type\": \"event_m",
    )
    .unwrap();
    assert!(codex_error(&p).is_some());
    // (the person spoke again: a turn began after it)
    lines.extend(turn("continue"));
    assert_eq!(codex_error(&file(&d, &lines)), None);
    // (no error at all; an event of another kind last; a payload that is no object)
    let mut plain = vec![meta()];
    plain.extend(turn("hello"));
    assert_eq!(codex_error(&file(&d, &plain)), None);
    plain.push(
        json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "done"}}),
    );
    assert_eq!(codex_error(&file(&d, &plain)), None);
    plain.push(json!({"type": "event_msg", "payload": "error"}));
    assert_eq!(codex_error(&file(&d, &plain)), None);
    // (no file)
    assert_eq!(codex_error("/made/up/none.jsonl"), None);
}

#[test]
fn only_the_end_of_a_large_file_is_read() {
    let d = tempfile::tempdir().unwrap();
    let mut lines = vec![meta()];
    let long = "x".repeat(4000);
    for _ in 0..(ERROR_TAIL as usize / 4000 + 20) {
        lines.extend(turn(&long));
    }
    lines.push(error(json!("server_overloaded")));
    let p = file(&d, &lines);
    assert!(std::fs::metadata(&p).unwrap().len() > ERROR_TAIL);
    let (_, got) = codex_error(&p).unwrap();
    assert_eq!(got["codex_error_info"], "server_overloaded");
}
