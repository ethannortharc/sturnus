//! Two live Claude Code sessions of one name are two sessions (new after 0.49.0).
//!
//! Seen on a machine: Claude Code calls a session nobody named `<folder>-xx`, two hex digits, and the person's
//! projects are folders named alike (`…/shop/project`, `…/notes/project`). A session started in one was
//! called `project-3c`, what a session at work in another had been called for days. The board keys its entries by
//! name: the new session's first event went into the older one's entry, the deck gave that row the older one's
//! process and filed the new conversation as that session's next one. The session the person had started stayed
//! empty; started a second time, it opened a second terminal.
//!
//! The hooks are run as Claude Code runs them (`hook_with`), in a mail home of the test's own, with Claude Code's
//! list of its sessions written as it writes it, over a stand-in for the chain of processes
//! (`sturnus_base::procs::fake`, this thread's only). The newer session's process is this test's and the older
//! one's a child of it that sleeps: two processes that are alive, as the list is asked, and the newer not under the
//! older (a session under another's process is one that session started). What the whole process shares is changed
//! here (its environment), so this is a test binary of its own, with one test.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use sturnus_mail::{Fields, Obj, board, everyone, hook_with, rows, whoami};

fn args(xs: &[&str]) -> Option<Vec<String>> {
    Some(xs.iter().map(|x| x.to_string()).collect())
}

/// What a hook or a command of the session whose process is PID runs under, in the pane PANE of GROUP.
fn inside(pid: i64, group: &str, pane: &str) {
    sturnus_base::procs::fake(
        Some(vec![
            (11, "sh".into()),
            (pid, "claude".into()),
            (5, "zellij".into()),
        ]),
        Some(Box::new(move |p| {
            (p == pid).then(|| args(&["claude"])).flatten()
        })),
    );
    // SAFETY: the only test of this binary; nothing else reads or writes the environment meanwhile.
    unsafe {
        std::env::set_var("ZELLIJ_SESSION_NAME", group);
        std::env::set_var("ZELLIJ_PANE_ID", pane);
    }
}

/// One event of a conversation in the folder CWD, as Claude Code sends it: what the hook hands back.
fn event(name: &str, session: &str, cwd: &Path) -> String {
    let p = json!({"hook_event_name": name, "session_id": session, "cwd": cwd});
    hook_with("claude", &p.to_string()).unwrap_or_default()
}

/// Claude Code's line of a session: the file of its process in its list.
fn list(dir: &Path, pid: i64, name: &str, session: &str, cwd: &Path, began: u128) {
    let line = json!({"pid": pid, "sessionId": session, "name": name, "cwd": cwd, "startedAt": began as u64,
        "updatedAt": began as u64, "kind": "interactive", "entrypoint": "cli", "status": "idle", "statusUpdatedAt": began as u64});
    std::fs::write(dir.join(format!("{pid}.json")), line.to_string()).unwrap();
}

fn entry(name: &str) -> Obj {
    board()
        .unwrap()
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn row(name: &str) -> Obj {
    rows()
        .unwrap()
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The conversation, the process and the pane an entry or a row tells of.
fn of(e: &Obj) -> (Option<&str>, Option<i64>, Option<&str>) {
    (
        e.s("session"),
        e.get("pid").and_then(Value::as_i64),
        e.get("zellij")
            .and_then(|z| z.get("pane"))
            .and_then(Value::as_str),
    )
}

/// A child that sleeps, ended when the test is over (by its own handle: no other process is touched).
struct Sleeper(std::process::Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_session_called_what_a_live_one_is_called_keeps_an_entry_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let p = |x: &str| -> PathBuf { dir.path().join(x) };
    for d in ["home", "sessions", "shop/project", "notes/project"] {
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
    }
    let (shop, notes) = (p("shop/project"), p("notes/project"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    // (the newer session's process is this test's; the older one's a child of it that sleeps)
    let new = i64::from(std::process::id());
    let child = Sleeper(
        std::process::Command::new("/bin/sleep")
            .arg("600")
            .spawn()
            .unwrap(),
    );
    let old = i64::from(child.0.id());

    // The older session, at work since long.
    list(&p("sessions"), old, "project-3c", "c-old", &shop, now);
    inside(old, "shop", "1");
    let told = event("SessionStart", "c-old", &shop);
    assert!(told.contains("--as project-3c send"), "{told}");
    event("UserPromptSubmit", "c-old", &shop);
    assert_eq!(
        of(&entry("project-3c")),
        (Some("c-old"), Some(old), Some("1"))
    );
    let before = entry("project-3c");

    // A session starts in another project's folder of the same name: Claude Code calls it the same.
    list(
        &p("sessions"),
        new,
        "project-3c",
        "c-new",
        &notes,
        now + 1000,
    );
    inside(new, "notes", "3");
    let told = event("SessionStart", "c-new", &notes);
    let mine = whoami(None).unwrap().unwrap_or_default();
    assert!(
        mine.starts_with("project-3c-") && mine.len() == "project-3c-".len() + 4,
        "{mine}"
    );
    assert!(told.contains(&format!("--as {mine} send")), "{told}");
    event("UserPromptSubmit", "c-new", &notes);
    // (the older one's entry is as it was, to the last field)
    assert_eq!(
        entry("project-3c"),
        before,
        "the new session wrote into the older one's entry"
    );
    let e = entry(&mine);
    assert_eq!(of(&e), (Some("c-new"), Some(new), Some("3")));
    assert_eq!(e.s("cwd"), notes.to_str());
    // (each is who it is to its own commands, and to everyone who sends mail)
    inside(old, "shop", "1");
    assert_eq!(whoami(None).unwrap().as_deref(), Some("project-3c"));
    let all = everyone().unwrap();
    assert!(
        all.contains(&mine) && all.contains(&"project-3c".to_string()),
        "{all:?}"
    );
    // (and to the deck: two rows, each with its own conversation, process and place)
    assert_eq!(
        of(&row("project-3c")),
        (Some("c-old"), Some(old), Some("1"))
    );
    assert_eq!(of(&row(&mine)), (Some("c-new"), Some(new), Some("3")));
    assert_ne!(row(&mine).s("state"), Some("gone"));

    // The older one goes on: its own entry, still.
    event("Stop", "c-old", &shop);
    assert_eq!(
        of(&entry("project-3c")),
        (Some("c-old"), Some(old), Some("1"))
    );
    assert_eq!(of(&entry(&mine)), (Some("c-new"), Some(new), Some("3")));

    // Claude Code gives the new session a name of its own a few seconds on: it goes by that, alone of its name.
    list(
        &p("sessions"),
        new,
        "notes-map",
        "c-new",
        &notes,
        now + 1000,
    );
    inside(new, "notes", "3");
    assert_eq!(whoami(None).unwrap().as_deref(), Some("notes-map"));
    event("UserPromptSubmit", "c-new", &notes);
    assert_eq!(
        of(&entry("notes-map")),
        (Some("c-new"), Some(new), Some("3"))
    );
    assert_eq!(
        of(&row("project-3c")),
        (Some("c-old"), Some(old), Some("1"))
    );
    assert_eq!(of(&row("notes-map")), (Some("c-new"), Some(new), Some("3")));

    // What 0.49.0 left behind: under the older session's name, the newer one's first event (its conversation, its
    // process, its pane, its folder). The older session is shown by what Claude Code says of it, not by that,
    let mut mixed = entry("notes-map");
    mixed.insert("name".into(), json!("project-3c"));
    mixed.insert("turn_end".into(), json!(12345.0));
    std::fs::write(
        p("mail/board/project-3c.json"),
        Value::Object(mixed).to_string(),
    )
    .unwrap();
    assert_eq!(
        of(&entry("project-3c")),
        (Some("c-new"), Some(new), Some("3"))
    );
    let r = row("project-3c");
    assert_eq!(of(&r), (Some("c-old"), Some(old), None), "{r:?}");
    assert_eq!(r.s("cwd"), shop.to_str());
    assert_eq!(of(&row("notes-map")), (Some("c-new"), Some(new), Some("3")));
    // and its next event writes an entry of its own: nothing of the other session's is kept in it.
    inside(old, "shop", "1");
    assert_eq!(whoami(None).unwrap().as_deref(), Some("project-3c"));
    event("UserPromptSubmit", "c-old", &shop);
    let e = entry("project-3c");
    assert_eq!(of(&e), (Some("c-old"), Some(old), Some("1")));
    assert_eq!(e.s("cwd"), shop.to_str());
    assert!(!e.contains_key("turn_end"), "{e:?}");
    assert_eq!(
        of(&entry("notes-map")),
        (Some("c-new"), Some(new), Some("3"))
    );

    // A hook that cannot tell which process it runs under (none of the agent's above it) starts no entry anew: it
    // cannot know that what is filed under its name is not its own.
    let mut kept = entry("notes-map");
    kept.insert("turn_end".into(), json!(777.0));
    std::fs::write(
        p("mail/board/notes-map.json"),
        Value::Object(kept).to_string(),
    )
    .unwrap();
    sturnus_base::procs::fake(Some(vec![(11, "sh".into())]), Some(Box::new(|_| None)));
    // SAFETY: as in `inside`.
    unsafe {
        std::env::set_var("AMAIL_NAME", "notes-map");
    }
    event("UserPromptSubmit", "c-else", &notes);
    let e = entry("notes-map");
    // SAFETY: as in `inside`.
    unsafe {
        std::env::remove_var("AMAIL_NAME");
    }
    assert!(e.contains_key("turn_end"), "{e:?}");
}
