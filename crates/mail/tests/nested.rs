//! A run a session starts is not that session (new after 0.49.0).
//!
//! Seen on a machine: a session at work in Claude Code, started by the deck (so its terminal carried its mailbox name,
//! `AMAIL_NAME`), started runs with no window from its shell (`claude -p`). Each inherited the name, and its hooks
//! wrote into the session's own entry on the board: the run's conversation and process in place of the session's, and
//! the mark of a run with no window (`from`), which nothing took out again. The deck no longer took the session for
//! one of the person's from then on: shown as stopped while it worked.
//!
//! The hooks are run as the agents run them (`hook_with`), in a mail home of the test's own, over a stand-in for the
//! chain of processes (`sturnus_base::procs::fake`, this thread's only). What the whole process shares is changed
//! here (its environment), so this is a test binary of its own, with one test.

use serde_json::{Value, json};
use std::sync::OnceLock;
use sturnus_mail::place::{Place, started};
use sturnus_mail::{Fields, Obj, board, hook_with, member_of, whoami};

/// The folder the events name: a project (a repository, as its files say it), so that a session joins its channel.
static WORK: OnceLock<String> = OnceLock::new();

fn args(xs: &[&str]) -> Option<Vec<String>> {
    Some(xs.iter().map(|x| x.to_string()).collect())
}

/// The chain of processes above a hook or a command, nearest first, and what each one's command line is.
fn under(chain: &[(i64, &str)], session: i64, run: i64) {
    let chain = chain.iter().map(|(p, c)| (*p, c.to_string())).collect();
    sturnus_base::procs::fake(
        Some(chain),
        Some(Box::new(move |pid| {
            if pid == session {
                args(&["claude", "--resume", "c-main", "--name", "lead"])
            } else if pid == run {
                args(&["claude", "-p", "look at the build"])
            } else {
                None
            }
        })),
    );
}

/// One event of a conversation, as Claude Code sends it: what the hook hands back for the agent to read.
fn event(name: &str, session: &str) -> Option<String> {
    let p = json!({"hook_event_name": name, "session_id": session, "cwd": WORK.get().unwrap()});
    hook_with("claude", &p.to_string())
}

fn entry(name: &str) -> Obj {
    board()
        .unwrap()
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The entries of the board but NAME's.
fn others(name: &str) -> Vec<Obj> {
    board()
        .unwrap()
        .iter()
        .filter(|(n, _)| n.as_str() != name)
        .filter_map(|(_, e)| e.as_object().cloned())
        .collect()
}

/// A process of Claude Code's name that does nothing (this test's own binary, copied under that name): alive until it
/// is dropped. The board asks the system, not the stand-in for the chain, whether who holds a name is an agent's.
struct Session(std::process::Child);

const STANDS_IN: &str = "A_TEST_S_SESSION";

impl Session {
    fn new(dir: &std::path::Path) -> Session {
        std::fs::create_dir(dir).unwrap();
        let f = dir.join("claude");
        std::fs::copy(std::env::current_exe().unwrap(), &f).unwrap();
        let c = std::process::Command::new(f)
            .env(STANDS_IN, "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn();
        Session(c.unwrap())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_run_a_session_starts_keeps_an_entry_of_its_own() {
    if std::env::var_os(STANDS_IN).is_some() {
        // (the copy: until who started it ends)
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let p = |x: &str| dir.path().join(x);
    for d in ["home", "sessions", "work/.git/objects", "work/.git/refs"] {
        std::fs::create_dir_all(p(d)).unwrap();
    }
    std::fs::write(p("work/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
    WORK.set(p("work").to_string_lossy().into_owned()).unwrap();
    // SAFETY: the only test of this binary; nothing else reads or writes the environment meanwhile.
    unsafe {
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if ["ZELLIJ", "TMUX", "AMAIL_", "CODEX_", "CLAUDE_", "STURNUS_"]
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
        // (what the deck gave the terminal it opened for the session, and the pane it is: inherited by all below)
        std::env::set_var("AMAIL_NAME", "lead");
        std::env::set_var("ZELLIJ_SESSION_NAME", "running");
        std::env::set_var("ZELLIJ_PANE_ID", "1");
    }
    let session = Session::new(&p("bin"));
    let me = i64::from(session.0.id());
    let pane = json!({"session": "running", "pane": "1"});

    // The session itself: its hook runs under its own process, with nothing of an agent's above that.
    under(&[(11, "sh"), (me, "claude"), (5, "zellij")], me, 0);
    let told = event("SessionStart", "c-main").unwrap_or_default();
    assert!(told.contains("--as lead send"), "{told}");
    // (and it is on its project's channel)
    assert_eq!(member_of("lead").unwrap().len(), 1);
    let lead = entry("lead");
    assert_eq!(
        (lead.s("session"), lead.get("pid"), lead.get("zellij")),
        (Some("c-main"), Some(&json!(me)), Some(&pane))
    );
    assert!(!lead.contains_key("from"));

    // Where the deck started it for is in its environment, and so in that of all it starts: it is its own alone, by its
    // name and, one that was given none too, by the processes.
    let work = WORK.get().unwrap();
    for name in ["lead", ""] {
        let at = started("m-1", "w-1", name, work);
        // SAFETY: as above.
        unsafe {
            std::env::set_var("STURNUS_AT", at.split_once('=').unwrap().1);
            std::env::set_var("AMAIL_NAME", name);
        }
        let begun = || Place::begun("claude", "lead", work).map(|p| p.word());
        under(&[(11, "sh"), (me, "claude"), (5, "zellij")], me, 0);
        assert_eq!(begun().as_deref(), Some("m-1|w-1"));
        // (one in its shell, and a run without a window)
        for run in [0, 600] {
            let below = [(21, "sh"), (600, "claude"), (20, "bash"), (me, "claude")];
            under(&below, me, run);
            assert_eq!(begun(), None);
        }
    }
    // SAFETY: as above.
    unsafe {
        std::env::remove_var("STURNUS_AT");
        std::env::set_var("AMAIL_NAME", "lead");
    }

    // A run it starts from its shell, with no window: the same environment, its own process under the session's.
    under(
        &[
            (21, "sh"),
            (600, "claude"),
            (20, "bash"),
            (me, "claude"),
            (5, "zellij"),
        ],
        me,
        600,
    );
    // (it is told nothing: what it types to `amail` speaks under the name in its environment, and it is told no
    // other one; nor do a channel's posts hold its stop)
    assert_eq!(event("SessionStart", "c-run"), None);
    assert_eq!(event("UserPromptSubmit", "c-run"), None);
    assert_eq!(event("Stop", "c-run"), None);
    let lead = entry("lead");
    assert_eq!(
        (lead.s("session"), lead.get("pid"), lead.get("zellij")),
        (Some("c-main"), Some(&json!(me)), Some(&pane)),
        "the run wrote into its starter's entry: {lead:?}"
    );
    assert!(!lead.contains_key("from"), "{lead:?}");
    let run = others("lead");
    assert_eq!(run.len(), 1, "{run:?}");
    let run = &run[0];
    assert_eq!(
        (run.s("session"), run.get("pid"), run.get("from")),
        (
            Some("c-run"),
            Some(&json!(600)),
            Some(&json!({"zellij": pane}))
        )
    );
    // (whose run it is, its `parent`, is read from the real chain of processes, which the stand-in is not: the
    // deck's own tests hold that)
    let run_name = run.s("name").unwrap().to_string();
    assert_ne!(run_name, "lead");
    // (and it is no member of the project's channel under that name)
    assert!(member_of(&run_name).unwrap().is_empty());

    // What a run's own `amail` commands go by is not changed: the name in their environment, their starter's (a
    // push it makes counts as its starter's for a branch that one holds, and against one another holds).
    under(
        &[
            (31, "bash"),
            (600, "claude"),
            (20, "bash"),
            (me, "claude"),
            (5, "zellij"),
        ],
        me,
        600,
    );
    assert_eq!(whoami(None).unwrap().as_deref(), Some("lead"));
    under(&[(32, "bash"), (me, "claude"), (5, "zellij")], me, 0);
    assert_eq!(whoami(None).unwrap().as_deref(), Some("lead"));

    // A run put in the background, which the init process took over (the session is no longer above it): the name
    // is still held by the session's process, which is alive, and is not the run's.
    sturnus_base::procs::fake(
        Some(vec![(41, "sh".into()), (700, "claude".into())]),
        Some(Box::new(move |pid| {
            if pid == me {
                args(&["claude", "--resume", "c-main", "--name", "lead"])
            } else if pid == 700 {
                args(&["claude", "--print", "and the tests"])
            } else {
                None
            }
        })),
    );
    assert_eq!(event("SessionStart", "c-late"), None);
    let lead = entry("lead");
    assert_eq!(
        (lead.s("session"), lead.get("pid")),
        (Some("c-main"), Some(&json!(me)))
    );
    assert!(!lead.contains_key("from"), "{lead:?}");
    assert!(
        others("lead")
            .iter()
            .any(|e| e.s("session") == Some("c-late"))
    );

    // A run with no window that takes up the session's very conversation, while the session runs: not that session.
    event("UserPromptSubmit", "c-main");
    let lead = entry("lead");
    assert_eq!(lead.get("pid"), Some(&json!(me)), "{lead:?}");
    assert!(!lead.contains_key("from"), "{lead:?}");

    // A window opened in a pane of its own from the session's shell (the name inherited, the terminal's server
    // above it and no agent): a session, with a name of its own, which it is told.
    sturnus_base::procs::fake(
        Some(vec![
            (45, "sh".into()),
            (750, "claude".into()),
            (6, "zellij".into()),
        ]),
        Some(Box::new(move |pid| {
            if pid == me {
                args(&["claude", "--resume", "c-main", "--name", "lead"])
            } else if pid == 750 {
                args(&["claude"])
            } else {
                None
            }
        })),
    );
    let told = event("SessionStart", "c-pane").unwrap_or_default();
    let own = others("lead")
        .into_iter()
        .find(|e| e.s("session") == Some("c-pane"))
        .and_then(|e| e.s("name").map(str::to_string))
        .unwrap_or_default();
    assert!(!own.is_empty() && own != "lead", "{:?}", board().unwrap());
    assert!(told.contains(&format!("--as {own} send")), "{told}");
    assert_eq!(entry("lead").s("session"), Some("c-main"));

    // What 0.49.0 left in an entry is taken out at the session's next event: its own process has a window.
    let f = p("mail").join("board").join("lead.json");
    let mut left: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    left["from"] = json!({"zellij": pane});
    std::fs::write(&f, left.to_string()).unwrap();
    assert!(entry("lead").contains_key("from"));
    under(&[(51, "sh"), (me, "claude"), (5, "zellij")], me, 0);
    event("UserPromptSubmit", "c-main");
    let lead = entry("lead");
    assert!(!lead.contains_key("from"), "{lead:?}");
    assert_eq!(lead.get("zellij"), Some(&pane));
    // (a run's own entry keeps its)
    assert!(entry(&run_name).contains_key("from"));

    // The session's own process under a script of the agent's name, which only starts it (on Linux a script's
    // command name is its own name): no other agent is above it, and the name is the session's.
    let entries = board().unwrap().len();
    sturnus_base::procs::fake(
        Some(vec![
            (61, "sh".into()),
            (me, "claude".into()),
            (62, "claude".into()),
            (5, "zellij".into()),
        ]),
        Some(Box::new(move |pid| {
            if pid == me {
                args(&["claude", "--resume", "c-main", "--name", "lead"])
            } else if pid == 62 {
                args(&["/bin/bash", "/made-up/bin/claude", "--resume", "c-main"])
            } else {
                None
            }
        })),
    );
    event("SessionStart", "c-next");
    assert_eq!(
        (entry("lead").s("session"), board().unwrap().len()),
        (Some("c-next"), entries)
    );

    // The session is gone and its number was given to another process since (one that began long after the entry's
    // last event): nothing holds the name, and what the environment names goes by it, as before.
    let f = p("mail").join("board").join("lead.json");
    let mut gone: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    gone["at"] = json!(1000.0);
    std::fs::write(&f, gone.to_string()).unwrap();
    sturnus_base::procs::fake(
        Some(vec![(71, "sh".into()), (800, "claude".into())]),
        Some(Box::new(move |pid| {
            if pid == me {
                args(&["claude"])
            } else if pid == 800 {
                args(&["claude", "--resume", "c-again"])
            } else {
                None
            }
        })),
    );
    event("SessionStart", "c-again");
    let lead = entry("lead");
    assert_eq!(
        (lead.s("session"), lead.get("pid")),
        (Some("c-again"), Some(&json!(800))),
        "{lead:?}"
    );

    sturnus_base::procs::fake(None, None);
}
