//! `amail status` with no deck to ask: a Claude Code session whose turn is over while a command it started goes on
//! (`shell`, Claude Code's own word) is at work, as the deck says it; one left so for a day is not, a server that was
//! left on being no work going on. Run as the program, in a home of the test's own; the session's process is this test.

mod common;

use common::Sealed;
use serde_json::json;

#[test]
fn a_session_with_a_command_left_running_is_at_work_for_a_day() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let me = std::process::id();
    let said = |status: &str, hours: u64| {
        let s = Sealed::new();
        let at = now - hours * 3_600_000;
        let line = json!({"pid": me, "sessionId": "0a0a0a0a-1", "name": "builder", "cwd": s.path(), "startedAt": now,
            "updatedAt": at, "kind": "interactive", "entrypoint": "cli", "status": status, "statusUpdatedAt": at});
        std::fs::write(
            s.path().join(format!("sessions/{me}.json")),
            line.to_string(),
        )
        .unwrap();
        let o = s
            .command(env!("CARGO_BIN_EXE_amail"))
            .args(["status", "builder"])
            .current_dir(s.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}");
        String::from_utf8(o.stdout).unwrap()
    };
    let (lately, days, idle) = (said("shell", 1), said("shell", 50), said("idle", 1));
    assert!(lately.contains("working"), "{lately}");
    assert!(days.contains("idle") && !days.contains("working"), "{days}");
    assert!(idle.contains("idle") && !idle.contains("working"), "{idle}");
}
