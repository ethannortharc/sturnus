//! A run a Codex thread starts is not a Codex session (new after 0.49.0; found by the review of `nested.rs`'s fix).
//!
//! Newer Codex versions run every window's threads in one shared service, and what a thread's command starts is that
//! service's child, with the service's environment: the mailbox name of whichever window started the service first
//! (`AMAIL_NAME`). A `claude -p` a thread runs so took that name and wrote into that Codex session's entry: Claude
//! Code's conversation in place of the thread, and the mark of a run with no window (`from`), by which the deck took
//! the Codex session for that run and showed it as stopped. The service is no agent's window, and it is what such a
//! run was started from.
//!
//! The hooks are run as the agents run them (`hook_with`), in a mail home of the test's own, over a stand-in for the
//! chain of processes. What the whole process shares is changed here (its environment), so this is a test binary
//! of its own, with one test.

use serde_json::{Value, json};
use sturnus_mail::{Fields, Obj, board, hook_with};

fn args(xs: &[&str]) -> Option<Vec<String>> {
    Some(xs.iter().map(|x| x.to_string()).collect())
}

fn entry(name: &str) -> Obj {
    board()
        .unwrap()
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The service (this test's process stands for it: it is alive) under its keeper, and what is above the one asking.
fn chain(below: &[(i64, &str)], service: i64) {
    let mut c: Vec<(i64, String)> = below.iter().map(|(p, n)| (*p, n.to_string())).collect();
    c.extend([(service, "codex".to_string()), (77, "codex".to_string())]);
    sturnus_base::procs::fake(
        Some(c),
        Some(Box::new(move |pid| {
            if pid == 600 {
                args(&["claude", "-p", "review this"])
            } else if pid == service {
                args(&["codex", "app-server", "--listen", "unix://"])
            } else if pid == 77 {
                args(&["codex", "app-server", "daemon", "pid-update-loop"])
            } else {
                None
            }
        })),
    );
}

#[test]
fn a_run_a_codex_thread_starts_writes_nothing_into_a_codex_session_s_entry() {
    let dir = tempfile::tempdir().unwrap();
    let p = |x: &str| dir.path().join(x);
    for d in ["home", "sessions", "mail/board"] {
        std::fs::create_dir_all(p(d)).unwrap();
    }
    // SAFETY: the only test of this binary; nothing else reads or writes the environment meanwhile.
    unsafe {
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if [
                "ZELLIJ", "TMUX", "AMAIL_", "CODEX_", "CURSOR_", "CLAUDE_", "STURNUS_",
            ]
            .iter()
            .any(|x| k.starts_with(x))
            {
                std::env::remove_var(&k);
            }
        }
        for (k, v) in [
            ("HOME", p("home")),
            ("AMAIL_HOME", p("mail")),
            ("STURNUS_CONF", p("conf.json")),
            ("STURNUS_CACHE", p("cache")),
            ("STURNUS_TASKS", p("state/tasks.db")),
            ("AMAIL_CLAUDE_SESSIONS", p("sessions")),
        ] {
            std::env::set_var(k, v);
        }
        // (the service's environment: the window the deck started as "codex-t-cx" started it first)
        std::env::set_var("AMAIL_NAME", "codex-t-cx");
        std::env::set_var("ZELLIJ_SESSION_NAME", "running");
        std::env::set_var("ZELLIJ_PANE_ID", "3");
        std::env::set_var("CODEX_THREAD_ID", "t-other");
    }
    let service = i64::from(std::process::id());
    let pane = json!({"session": "running", "pane": "3"});
    // (that window's entry, as its hooks keep it under the shared service: its process is the service's)
    let f = p("mail/board/codex-t-cx.json");
    let now = sturnus_base::now();
    std::fs::write(
        &f,
        json!({"name": "codex-t-cx", "kind": "codex", "session": "t-cx", "pid": service, "state": "working",
               "at": now, "since": now, "home": "/made-up/work", "cwd": "/made-up/work", "parent": null})
        .to_string(),
    )
    .unwrap();

    // `claude -p`, run by a command of some thread of the service.
    chain(&[(21, "sh"), (600, "claude"), (20, "zsh")], service);
    for name in ["SessionStart", "Stop"] {
        let ev = json!({"hook_event_name": name, "session_id": "c-run", "cwd": "/made-up/work"});
        hook_with("claude", &ev.to_string());
    }
    let cx = entry("codex-t-cx");
    assert_eq!(
        (cx.s("kind"), cx.s("session"), cx.get("pid")),
        (Some("codex"), Some("t-cx"), Some(&json!(service))),
        "the run wrote into the Codex session's entry: {cx:?}"
    );
    assert!(!cx.contains_key("from"), "{cx:?}");
    // (and it has an entry of its own, a run with no window's)
    let run: Vec<Obj> = board()
        .unwrap()
        .values()
        .filter_map(|e| e.as_object().cloned())
        .filter(|e| e.s("session") == Some("c-run"))
        .collect();
    assert_eq!(run.len(), 1, "{:?}", board().unwrap());
    assert_eq!(
        (run[0].s("kind"), run[0].get("pid"), run[0].get("from")),
        (
            Some("claude"),
            Some(&json!(600)),
            Some(&json!({"zellij": pane}))
        )
    );

    // What 0.49.0 left in a Codex session's entry is taken out at the thread's next event, which comes from the
    // service: no run with no window.
    let mut left: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    left["from"] = json!({"zellij": pane});
    std::fs::write(&f, left.to_string()).unwrap();
    chain(&[(31, "sh")], service);
    let ev = json!({"hook_event_name": "UserPromptSubmit", "session_id": "t-cx", "cwd": "/made-up/work", "prompt": "go on"});
    hook_with("codex", &ev.to_string());
    let cx = entry("codex-t-cx");
    assert_eq!(
        (cx.s("kind"), cx.s("session")),
        (Some("codex"), Some("t-cx"))
    );
    assert!(!cx.contains_key("from"), "{cx:?}");

    sturnus_base::procs::fake(None, None);
}
