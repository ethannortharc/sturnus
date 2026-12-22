//! Cursor is no agent of Sturnus's any more. What an earlier version left on a machine: amail's hooks in Cursor's
//! `hooks.json` (taken out by an install and an uninstall, the rest of the file left as it is), `amail hook cursor`
//! run by them until then (accepted, and nothing kept of it), Claude Code's hooks, which Cursor runs too (nothing), and
//! the board's entries of its sessions (over). Run as the program, in a home of the test's own.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use common::Sealed;
use serde_json::{Value, json};

fn amail(s: &Sealed, args: &[&str], stdin: Option<&str>) -> Output {
    let mut c = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(args)
        .current_dir(s.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // (None: held open and never written to, as by a caller that is waited for: a program that reads it never ends)
    let mut held = c.stdin.take();
    if let Some(words) = stdin {
        use std::io::Write;
        // (one that does not read may have ended already)
        let _ = held.take().unwrap().write_all(words.as_bytes());
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while c.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > end {
            c.kill().unwrap();
            panic!("amail {args:?} did not end");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drop(held);
    c.wait_with_output().unwrap()
}

fn said(o: &Output) -> String {
    assert!(o.status.success(), "{o:?}");
    String::from_utf8(o.stdout.clone()).unwrap()
}

/// Every file under DIR.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            out.extend(files(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

#[test]
fn the_hook_an_earlier_version_left_in_cursor_reads_nothing_and_keeps_nothing() {
    let s = Sealed::new();
    let was = files(s.path());
    let conv = "cccccccc-0000-4000-8000-000000000000";
    for ev in [
        "sessionStart",
        "beforeSubmitPrompt",
        "preToolUse",
        "postToolUse",
        "afterAgentResponse",
        "stop",
        "sessionEnd",
    ] {
        let p = json!({"hook_event_name": ev, "conversation_id": conv, "workspace_roots": [s.path()], "prompt": "go"});
        let o = amail(&s, &["hook", "cursor"], Some(&p.to_string()));
        assert_eq!((said(&o).as_str(), o.stderr.len()), ("{}\n", 0), "{ev}");
    }
    // (nothing is read: the answer comes while the caller still holds the event back)
    assert_eq!(said(&amail(&s, &["hook", "cursor"], None)), "{}\n");
    assert_eq!(files(s.path()), was);
}

#[test]
fn claude_code_s_hooks_run_by_cursor_are_no_session_of_claude_code_s() {
    let s = Sealed::new();
    let was = files(s.path());
    for ev in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "Stop",
        "SessionEnd",
    ] {
        let p = json!({"hook_event_name": ev, "session_id": "aaaaaaaa-0000-4000-8000-000000000001", "cwd": s.path(),
                       "cursor_version": "1.2", "prompt": "go", "tool_name": "Bash"});
        assert_eq!(
            said(&amail(&s, &["hook", "claude"], Some(&p.to_string()))),
            "",
            "{ev}"
        );
    }
    assert_eq!(files(s.path()), was);
    // (the same event from Claude Code itself is one: what is tested above is the mark)
    let p = json!({"hook_event_name": "SessionStart", "session_id": "aaaaaaaa-0000-4000-8000-000000000001", "cwd": s.path()});
    assert!(!said(&amail(&s, &["hook", "claude"], Some(&p.to_string()))).is_empty());
    assert_ne!(files(s.path()), was);
}

/// Cursor's hooks as an earlier version left them, with the person's own beside amail's.
fn left(me: &str) -> (Value, Value) {
    let ours = json!({"command": format!("{me} hook cursor"), "timeout": 10});
    // (as the Python wrote it)
    let old = json!({"command": format!("/usr/bin/python3 {me} hook cursor"), "timeout": 10});
    let theirs = json!({"command": "python3 mine.py hook cursor", "timeout": 3});
    // (the person's own, which names amail)
    let log = json!({"command": "python3 my_amail_logger.py hook stop", "timeout": 5});
    let tag = json!({"command": "logger -t amail hook cursor", "timeout": 5});
    let kept = json!({"command": format!("logger -t audit {me} hook cursor"), "timeout": 5});
    (
        json!({"mine": [1.5, null], "version": 1,
               "hooks": {"sessionStart": [ours], "stop": [theirs, ours, old, log, tag, kept], "beforeShellExecution": [theirs], "odd": 7}}),
        json!({"mine": [1.5, null], "version": 1,
               "hooks": {"stop": [theirs, log, tag, kept], "beforeShellExecution": [theirs], "odd": 7}}),
    )
}

#[test]
fn an_install_and_an_uninstall_take_amail_s_hooks_out_of_cursor_and_nothing_else() {
    for what in ["install", "uninstall"] {
        let s = Sealed::new();
        let home = s.path().join("home");
        let (dir, me) = (home.join(".cursor"), home.join(".local/bin/amail"));
        let f = dir.join("hooks.json");
        let line = |o: &Output| -> Vec<String> {
            said(o)
                .lines()
                .filter(|l| l.contains("ursor"))
                .map(String::from)
                .collect()
        };
        // (no Cursor here: nothing is made and nothing said)
        assert_eq!(line(&amail(&s, &[what], None)), Vec::<String>::new());
        assert!(!dir.exists());
        // (a Cursor with no hooks: no file is made)
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(line(&amail(&s, &[what], None)), Vec::<String>::new());
        assert_eq!(files(&dir), Vec::<PathBuf>::new());
        // (amail's among the person's: taken out, once, with one line, and no copy left beside it)
        let (was, is) = left(&me.to_string_lossy());
        std::fs::write(&f, was.to_string()).unwrap();
        let o = amail(&s, &[what], None);
        assert_eq!(line(&o).len(), 1, "{}", said(&o));
        assert_eq!(files(&dir), std::slice::from_ref(&f));
        let now = std::fs::read_to_string(&f).unwrap();
        let got: Value = serde_json::from_str(&now).unwrap();
        // (as text: the order of what is in it too)
        assert_eq!(got.to_string(), is.to_string());
        // (none of amail's, or a file that cannot be read: left to the byte, with no word, and the rest goes on)
        for text in [
            now.as_str(),
            "{\"hooks\":{\"stop\":[]} }",
            "[]",
            "{ not json",
        ] {
            std::fs::write(&f, text).unwrap();
            assert_eq!(line(&amail(&s, &[what], None)), Vec::<String>::new());
            assert_eq!(std::fs::read_to_string(&f).unwrap(), text);
        }
        assert_eq!(files(&dir), [f]);
    }
}

#[test]
fn hooks_kept_elsewhere_by_a_link_are_taken_out_there_and_the_link_stays() {
    let s = Sealed::new();
    let (at, kept) = (
        s.path().join("home/.cursor/hooks.json"),
        s.path().join("dotfiles/hooks.json"),
    );
    for f in [&at, &kept] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    }
    let own = json!({"command": "/opt/notify.sh"});
    std::fs::write(
        &kept,
        json!({"version": 1, "hooks": {"stop": [{"command": "/x/bin/amail hook cursor"}, own]}})
            .to_string(),
    )
    .unwrap();
    std::os::unix::fs::symlink(&kept, &at).unwrap();
    said(&amail(&s, &["uninstall"], None));
    assert!(std::fs::symlink_metadata(&at).unwrap().is_symlink());
    let now: Value = serde_json::from_str(&std::fs::read_to_string(&kept).unwrap()).unwrap();
    assert_eq!(now, json!({"version": 1, "hooks": {"stop": [own]}}));
}

#[test]
fn an_entry_of_a_cursor_session_on_the_board_is_over() {
    let s = Sealed::new();
    let d = s.path().join("mail/board");
    std::fs::create_dir_all(&d).unwrap();
    let me = std::process::id(); // (a process that is alive: it says nothing of the session now)
    std::fs::write(
        d.join("cursor-cccccc.json"),
        json!({"name": "cursor-cccccc", "kind": "cursor", "session": "cccccccc-0", "state": "working", "pid": me,
               "at": 1_760_000_000.0, "since": 1_760_000_000.0, "said": "Listed the folder."})
        .to_string(),
    )
    .unwrap();
    let text = said(&amail(&s, &["status", "cursor-cccccc"], None));
    assert!(
        text.contains("gone") && !text.contains("working") && text.contains("Listed the folder."),
        "{text}"
    );
}
