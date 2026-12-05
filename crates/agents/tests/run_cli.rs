//! An agent's command line run to its end (`run_cli`), where the Python tests do not look: what it says when it fails
//! with nothing on its output, and that one past its time is stopped with all it started. (Not in tests/test_agents.py;
//! the programs are `sh` and `sleep`.)

use std::ffi::OsString;
use std::time::{Duration, Instant};

use sturnus_agents::{plain_env, run_cli};

fn sh(script: &str) -> Vec<String> {
    vec!["sh".into(), "-c".into(), script.into()]
}

fn env() -> Vec<(OsString, OsString)> {
    plain_env(None)
}

#[test]
fn its_output_is_its_lines_and_its_input_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let got = run_cli(
        &sh("cat; printf 'a\\r\\nb\\rc\\n'"),
        "一壶\n",
        &env(),
        dir.path(),
        10.0,
    )
    .unwrap();
    assert_eq!(got, ["一壶", "a", "b", "c"]); // (read as Python's text mode reads it: \r\n and \r are line ends)
}

#[test]
fn one_that_fails_with_nothing_said_on_its_output_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let e = run_cli(
        &sh("printf '  no\\n  login\\t here ' >&2; exit 3"),
        "",
        &env(),
        dir.path(),
        10.0,
    )
    .unwrap_err();
    assert_eq!(e.to_string(), "no login here");
    let e = run_cli(&sh("exit 3"), "", &env(), dir.path(), 10.0).unwrap_err();
    assert_eq!(e.to_string(), "exit 3");
    let long = "x".repeat(300);
    let e = run_cli(
        &sh(&format!("echo {long}y >&2; exit 1")),
        "",
        &env(),
        dir.path(),
        10.0,
    )
    .unwrap_err();
    assert_eq!(e.to_string(), format!("{}y", "x".repeat(239))); // (the last 240 characters)
    assert_eq!(
        run_cli(&sh("echo out; exit 2"), "", &env(), dir.path(), 10.0).unwrap(),
        ["out"]
    ); // (it said something: that is taken)
    let e = run_cli(
        &["no-such-agent-here".to_string()],
        "",
        &env(),
        dir.path(),
        10.0,
    )
    .unwrap_err();
    assert_eq!(
        e.to_string(),
        "[Errno 2] No such file or directory: 'no-such-agent-here'"
    );
}

#[test]
fn one_past_its_time_is_stopped_with_all_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child.pid");
    let began = Instant::now();
    let e = run_cli(
        &sh(&format!(
            "sleep 30 & echo $! > '{}'; wait",
            pid_file.display()
        )),
        "",
        &env(),
        dir.path(),
        0.5,
    )
    .unwrap_err();
    assert_eq!(e.to_string(), "took longer than 0.5 s");
    assert!(began.elapsed() < Duration::from_secs(10));
    let pid: i64 = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut gone = false;
    for _ in 0..40 {
        if !sturnus_base::alive(pid) {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone, "what it started is still running");
}
