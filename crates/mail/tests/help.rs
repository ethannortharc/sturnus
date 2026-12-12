//! `amail help` of the mailbox alone (brief 50): an index of its own topics, each topic in full, everything as the help
//! was; and what a session is told at its start: the short paragraph, the tasks' sentence, the mailbox's own triggers.
//! No program has told it of other parts: nothing of the deck's is named.

mod common;

use serde_json::{Value, json};

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

fn amail(s: &common::Sealed, args: &[&str]) -> Ran {
    let o = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(args)
        .current_dir(s.path())
        .output()
        .unwrap();
    Ran {
        code: o.status.code(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

const OWN: &[&str] = &[
    "mail", "channels", "tasks", "show", "pack", "locks", "setup",
];

#[test]
fn the_mailbox_alone_has_its_own_topics_and_everything_as_it_was() {
    let s = common::Sealed::new();
    let index = amail(&s, &["help"]);
    assert_eq!((index.code, index.err.as_str()), (Some(0), ""));
    assert!(index.out.len() <= 2500, "{}", index.out.len());
    for t in OWN {
        assert!(
            index.out.contains(&format!("\n  {t} ")),
            "{t}: {}",
            index.out
        );
    }
    for theirs in ["teams", "record", "app ", "publish", "usage", "amail find"] {
        assert!(!index.out.contains(theirs), "{theirs}: {}", index.out);
    }
    // everything: the help as it was printed before it had topics, to the byte
    let all = amail(&s, &["help", "all"]);
    assert_eq!(all.code, Some(0));
    assert_eq!(all.out, format!("{}\n", sturnus_mail::cli::HELP));
    // each topic in full, its lines the help's; a word of the deck's leads to none
    let mut lines = 0;
    for t in OWN {
        let r = amail(&s, &["help", t]);
        assert_eq!(r.code, Some(0), "{t}");
        for l in r.out.lines().filter(|l| !l.is_empty()) {
            assert!(sturnus_mail::cli::HELP.lines().any(|h| h == l), "{t}: {l}");
            lines += 1;
        }
    }
    // (every line of the help is in a topic, but the first and who I am, which are the index's)
    assert_eq!(
        lines + 2,
        sturnus_mail::cli::HELP
            .lines()
            .filter(|l| !l.is_empty())
            .count()
    );
    let r = amail(&s, &["help", "teams"]);
    assert_eq!((r.code, r.out.as_str()), (Some(2), ""));
    assert_eq!(
        r.err,
        "amail: no such topic: teams\ntopics: mail, channels, tasks, show, pack, locks, setup; all: everything\n"
    );
    assert_eq!(amail(&s, &["team", "--help"]).code, Some(1));
    // a command's word, asked either way
    let mail = amail(&s, &["help", "mail"]).out;
    for w in [
        "send", "wake", "ask", "wait", "inbox", "status", "whoami", "rename",
    ] {
        assert_eq!(amail(&s, &["help", w]).out, mail, "{w}");
        assert_eq!(amail(&s, &["--as", "s-1", w, "--help"]).out, mail, "{w}");
    }
    let channels = amail(&s, &["help", "channels"]).out;
    for w in ["post", "read", "topic", "topics"] {
        assert_eq!(amail(&s, &["--as", "s-1", w, "-h"]).out, channels, "{w}");
    }
    // (nothing was posted, started or sent by being asked for its help)
    assert!(
        !s.path().join("mail/channels").exists()
            || std::fs::read_dir(s.path().join("mail/channels"))
                .unwrap()
                .count()
                == 0
    );
}

#[test]
fn a_session_alone_is_told_the_short_paragraph_and_the_mailbox_s_triggers() {
    let s = common::Sealed::new();
    let o = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(["hook", "claude"])
        .current_dir(s.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            use std::io::Write;
            c.stdin.take().unwrap().write_all(
                json!({"hook_event_name": "SessionStart", "session_id": "help-start-0001", "source": "startup",
                       "cwd": s.path()})
                .to_string()
                .as_bytes(),
            )?;
            c.wait_with_output()
        })
        .unwrap();
    let said: Value = serde_json::from_slice(&o.stdout).unwrap();
    let ctx = said["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    let me = ctx
        .strip_prefix("[amail] You are \"")
        .and_then(|r| r.split('"').next())
        .unwrap();
    assert!(
        ctx.starts_with(&format!(
            "[amail] You are \"{me}\" on amail, the mailbox of the Claude Code, Codex and Cursor sessions on this \
             machine; mail to you shows up here. Send: amail --as {me} send <name|all|user> \"text\" (user is the \
             person; a note waits for the reader's next turn, a question or --wake reaches it now). Who is doing \
             what: amail status. Those waiting on you are told when you stop; no DONE notes needed. A web page the \
             person should see is not opened in a browser: amail show URL puts it on their desk; a file made for them \
             to read is handed in with amail file PATH. Each of these and what follows is said in full by amail help \
             TOPIC, when you need it. Your project keeps its tasks across sessions: amail task lists them."
        )),
        "{ctx}"
    );
    assert!(
        ctx.ends_with(
            "amail task done ID. Also here (amail help NAME): channels (amail post \"...\" tells every session of your \
             project), wait (be told when another session stops), pack (the project's package), locks (a push lock)."
        ),
        "{ctx}"
    );
}
