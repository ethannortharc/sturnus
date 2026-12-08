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

/// Whether the process PID is gone within two seconds.
fn gone(pid: i64) -> bool {
    for _ in 0..40 {
        if !sturnus_base::alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn pid_in(file: &std::path::Path) -> i64 {
    std::fs::read_to_string(file)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

// (fixed in 0.45.1: after its time the Python asks the program's group to stop (SIGTERM) and then waits for it with no
// limit, so one that ignores the request held the deck's thread for good; now it is ended for good a few seconds later
// (SIGKILL, to its whole group), and the wait always ends)
#[test]
fn added_one_that_will_not_stop_when_asked_is_ended_for_good_and_the_wait_ends() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child.pid");
    let began = Instant::now();
    let e = run_cli(
        &sh(&format!(
            "trap '' TERM; sleep 60 & echo $! > '{}'; wait",
            pid_file.display()
        )),
        "",
        &env(),
        dir.path(),
        0.5,
    )
    .unwrap_err();
    assert_eq!(e.to_string(), "took longer than 0.5 s");
    let took = began.elapsed();
    assert!(took < Duration::from_secs(15), "it waited {took:?}");
    assert!(
        took >= Duration::from_secs(5),
        "it was not first asked to stop: {took:?}"
    );
    assert!(gone(pid_in(&pid_file)), "what it started is still running");
}

// (one that has put a program out of its group, which holds its output open and will not stop: that program cannot be
// reached, but the wait for it ends all the same)
#[test]
fn added_the_wait_ends_even_for_what_left_the_program_s_group() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("away.pid");
    let script = format!(
        "trap '' TERM; python3 -c 'import os, sys; os.setsid(); open(sys.argv[1], \"w\").write(str(os.getpid())); os.execvp(\"sleep\", [\"sleep\", \"60\"])' '{}' & wait",
        pid_file.display()
    );
    let began = Instant::now();
    let e = run_cli(&sh(&script), "", &env(), dir.path(), 0.5).unwrap_err();
    let took = began.elapsed();
    let away = pid_in(&pid_file);
    let still = sturnus_base::alive(away);
    // SAFETY: a signal to the one process this test started and that left its group (its pid written by itself).
    unsafe {
        libc::kill(away as i32, libc::SIGKILL);
    }
    assert_eq!(e.to_string(), "took longer than 0.5 s");
    assert!(took < Duration::from_secs(15), "it waited {took:?}");
    assert!(still, "it was meant to be out of reach"); // (what the test is about: the wait ended while it ran)
    assert!(gone(away));
}

// (found by the review of the fix round: the program was waited for the moment it ended, by a thread of its own, so
// that when the signals went to its group its number could already have been given to another program by the
// system, and to that program's group. It is now watched without its exit being taken, and taken only once the last
// signal has gone: until then its number is no one else's)
// (found by the second look at the fix round: a system that refuses the watching of a program's end without taking
// its exit. The run's answer is the same, a program past its time is still ended, with what it started, and the
// call still comes back within its time)
#[test]
fn added_where_a_program_s_end_cannot_be_watched_the_run_goes_as_before() {
    sturnus_agents::NO_WATCH.with(|c| c.set(true));
    let dir = tempfile::tempdir().unwrap();
    let out = run_cli(
        &sh("cat; echo done; exit 0"),
        "said\n",
        &env(),
        dir.path(),
        20.0,
    )
    .unwrap();
    assert_eq!(out, ["said", "done"]);
    let e = run_cli(&sh("exit 3"), "", &env(), dir.path(), 20.0).unwrap_err();
    assert_eq!(e.to_string(), "exit 3");
    let lead_file = dir.path().join("lead.pid");
    let script = format!("echo $$ > '{}'; sleep 600", lead_file.display());
    let began = Instant::now();
    let e = run_cli(&sh(&script), "", &env(), dir.path(), 1.0).unwrap_err();
    assert_eq!(e.to_string(), "took longer than 1 s");
    assert!(
        began.elapsed() < Duration::from_secs(12),
        "{:?}",
        began.elapsed()
    );
    assert!(gone(pid_in(&lead_file)), "it was left running");
    sturnus_agents::NO_WATCH.with(|c| c.set(false));
}

#[test]
fn added_a_program_that_has_ended_keeps_its_number_until_the_last_signal_has_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (lead_file, away_file) = (dir.path().join("lead.pid"), dir.path().join("away.pid"));
    // (it starts a program that leaves its group and holds its output open, and ends once that one is away)
    let script = format!(
        "echo $$ > '{lead}'; python3 -c 'import os, sys; os.setsid(); open(sys.argv[1] + \".w\", \"w\").write(str(os.getpid())); os.rename(sys.argv[1] + \".w\", sys.argv[1]); os.execvp(\"sleep\", [\"sleep\", \"60\"])' '{away}' & while [ ! -s '{away}' ]; do sleep 0.05; done; exit 0",
        lead = lead_file.display(),
        away = away_file.display()
    );
    let there = |pid: i64| {
        // SAFETY: signal 0 sends nothing: it asks whether the number is a process's.
        unsafe { libc::kill(pid as i32, 0) == 0 }
    };
    let seen = std::thread::scope(|s| {
        let watch = s.spawn(|| {
            // (once the other one is away, the program ends; a second later it has long ended)
            let began = Instant::now();
            while !away_file.exists() && began.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_secs(1));
            there(pid_in(&lead_file))
        });
        let e = run_cli(&sh(&script), "", &env(), dir.path(), 2.0).unwrap_err();
        assert_eq!(e.to_string(), "took longer than 2 s");
        watch.join().unwrap()
    });
    let away = pid_in(&away_file);
    // SAFETY: a signal to the one process this test started and that left its group (its pid written by itself).
    unsafe {
        libc::kill(away as i32, libc::SIGKILL);
    }
    assert!(
        seen,
        "its number was given up while signals were still to go"
    );
    // (and once the run is over it is taken: nothing of it is left on the system's table)
    assert!(gone(pid_in(&lead_file)), "it was never waited for");
    assert!(gone(away));
}
