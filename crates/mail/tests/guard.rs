//! The guards against mail that runs on between sessions (`sturnus_mail::guard`, docs/design/briefs/51-mail-guards.md):
//! with a clock handed in (nothing sleeps) and a mail home of the test's own. The hooks are run as the agents run them
//! (`on_event`), on the system's clock, where the person's word is what is tested. The command's own words (what is
//! printed, the exit code) are run as the program, in a home of its own.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_mail::guard::{self, Hold, Kind, Limits, Line, Said, Why};
use sturnus_mail::{Fields, Held, Obj, on_event, send_guarded, take, unread};

// ---------- a home of the test's own ----------

static ONE: Mutex<()> = Mutex::new(());

/// The environment pointed into a folder of the test's own, for this process (the tests of this file one at a time).
struct Home {
    dir: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}

impl Home {
    fn new() -> Home {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let p = |x: &str| dir.path().join(x);
        for d in ["home", "sessions"] {
            std::fs::create_dir_all(p(d)).unwrap();
        }
        for (k, v) in [
            ("HOME", p("home")),
            ("AMAIL_HOME", p("mail")),
            ("STURNUS_CONF", p("conf.json")),
            ("STURNUS_CACHE", p("cache")),
            ("STURNUS_TASKS", p("state/tasks.db")),
            ("AMAIL_CLAUDE_SESSIONS", p("sessions")),
            ("ZELLIJ_SOCKET_DIR", p("zj")),
            ("TMUX_TMPDIR", p("tm")),
        ] {
            // SAFETY: the tests of this file run one at a time (ONE), and nothing else here reads the environment.
            unsafe { std::env::set_var(k, v) };
        }
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if ["ZELLIJ", "TMUX", "CODEX_", "CLAUDE_"]
                .iter()
                .any(|x| k.starts_with(x))
                || ["AMAIL_NAME", "AMAIL_DEBUG", "AMAIL_SKIP"].contains(&k.as_str())
            {
                // SAFETY: as above.
                unsafe { std::env::remove_var(&k) };
            }
        }
        Home { dir, _one: one }
    }

    fn mail(&self) -> PathBuf {
        self.dir.path().join("mail")
    }

    /// A session's entry on the board, as its hook keeps it, with when the person last spoke to it.
    fn spoke(&self, name: &str, at: f64) {
        let f = sturnus_mail::board_file(name).unwrap();
        let mut e = sturnus_mail::get_obj(&f).unwrap_or_default();
        e.insert("name".into(), json!(name));
        e.insert("person_at".into(), json!(at));
        sturnus_mail::put(&f, &Value::Object(e), None).unwrap();
    }

    /// The files in the mail home's `guard/held/`.
    fn told(&self) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(self.mail().join("guard/held"))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        l.sort();
        l
    }
}

/// The system's clock, to the microsecond the log keeps.
fn now() -> f64 {
    (sturnus_mail::now() * 1e6).round() / 1e6
}

/// Mail from FRM to TO at T (the guards' clock), with the usual numbers.
fn send(frm: &str, to: &str, text: &str, t: f64) -> sturnus_mail::Sent {
    send_guarded(frm, to, text, None, false, t, &Limits::default()).unwrap()
}

/// NAME's unread mail, left unread.
fn unread_mail(name: &str) -> Vec<Obj> {
    take(name, true, false, None, Held::Hand).unwrap()
}

fn held(s: &sturnus_mail::Sent) -> Option<&Hold> {
    match &s.said {
        Some(Said::Held(h)) => Some(h),
        _ => None,
    }
}

// ---------- 1: the same text again ----------

#[test]
fn the_same_text_again_within_ten_minutes_is_not_sent() {
    let _h = Home::new();
    let t = now();
    assert!(send("ga", "gb", "look at the build", t).said.is_none());
    // (white space does not make it another text)
    let again = send("ga", "gb", "look  at the\nbuild ", t + 60.0);
    assert!(again.names.is_empty());
    assert_eq!(
        again.said,
        Some(Said::Same {
            to: "gb".into(),
            at: t
        })
    );
    assert_eq!(
        again.said.unwrap().text(t + 60.0),
        format!(
            "not sent: the same text went to gb at {}",
            sturnus_mail::hhmm(t)
        )
    );
    // (to another reader, or another text: sent)
    assert!(
        send("ga", "gc", "look at the build", t + 61.0)
            .said
            .is_none()
    );
    assert!(
        send("ga", "gb", "look at the tests", t + 62.0)
            .said
            .is_none()
    );
    // (ten minutes on: sent)
    assert!(
        send("ga", "gb", "look at the build", t + 601.0)
            .said
            .is_none()
    );
    // (what was not sent was not written)
    assert_eq!(unread("gb").unwrap(), 3);
    assert_eq!(unread("gc").unwrap(), 1);
}

// ---------- 2: a burst ----------

#[test]
fn the_thirty_first_within_a_minute_is_not_sent_and_a_minute_later_it_is() {
    let h = Home::new();
    let t = now();
    for i in 0..30 {
        let s = send("gloop", &format!("r{i}"), &format!("n{i}"), t + i as f64);
        assert!(s.said.is_none() && s.names.len() == 1, "{i}: {s:?}");
    }
    let no = send("gloop", "r99", "one more", t + 40.0);
    assert!(no.names.is_empty());
    assert_eq!(
        no.said,
        Some(Said::Burst {
            n: 30,
            secs: 60.0,
            again: t + 60.0
        })
    );
    assert_eq!(
        no.said.unwrap().text(t + 40.0),
        "not sent: 30 mails and posts went out from you within 1 minute, the most there may be; you may send again in 20 seconds"
    );
    assert!(!h.mail().join("mail/r99").exists());
    // (a minute after the first: sent)
    assert!(send("gloop", "r99", "one more", t + 60.5).said.is_none());
    // (mail to all is one, whoever it reaches)
    for n in ["s1", "s2", "s3"] {
        sturnus_mail::put(
            &sturnus_mail::board_file(n).unwrap(),
            &json!({"name": n}),
            None,
        )
        .unwrap();
    }
    let before = guard::lines("gall", t).unwrap().len();
    let all = send("gall", "all", "to everyone", t + 1.0);
    assert_eq!(all.names, ["s1", "s2", "s3"]);
    let after = guard::lines("gall", t + 1.0).unwrap();
    assert_eq!(after.len(), before + 1);
    assert_eq!(after.last().unwrap().to, "all");
}

// ---------- 3 and 4: two sessions ----------

#[test]
fn the_thirteenth_within_five_minutes_is_held_and_so_is_the_twenty_fifth_in_all() {
    let h = Home::new();
    let t = now();
    // (twelve, both ways)
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        let s = send(f, to, &format!("round {i}"), t + i as f64 * 10.0);
        assert!(s.said.is_none(), "{i}: {s:?}");
    }
    let s = send("ga", "gb", "and on", t + 130.0);
    assert_eq!(s.names, ["gb"], "written all the same");
    let hold = held(&s).unwrap().clone();
    assert_eq!(
        (hold.with.as_str(), hold.n, hold.why, hold.limit, hold.secs),
        ("gb", 12, Why::Fast, 12, 300.0)
    );
    let text = s.said.unwrap().text(t + 130.0);
    assert_eq!(
        text,
        "held: 12 messages went between you and gb since the person last spoke to either of you (12 within 5 minutes). gb reads this at the next turn the person starts with it, or once the person has spoken to you; the person is told once sturnus runs."
    );
    // (its file says so, with why)
    let last = unread_mail("gb").pop().unwrap();
    assert_eq!(
        (
            last.s("text"),
            last.t("held"),
            last.s("held_why"),
            last.f("held_n")
        ),
        (Some("and on"), true, Some("fast"), Some(12.0))
    );
    // (the person is told once for the pair and the hold: one file, names and numbers)
    let told = h.told();
    assert_eq!(told.len(), 1);
    let said: Value = serde_json::from_str(
        &std::fs::read_to_string(h.mail().join("guard/held").join(&told[0])).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            &said["a"],
            &said["b"],
            &said["n"],
            &said["why"],
            &said["limit"]
        ),
        (
            &json!("ga"),
            &json!("gb"),
            &json!(12),
            &json!("fast"),
            &json!(12)
        )
    );
    assert!(send("gb", "ga", "and back", t + 131.0).said.is_some());
    assert_eq!(h.told().len(), 1, "the same pair and hold: told once");
    // (each takes what was held for it, as `amail inbox` does: nothing waits behind it any more)
    for (n, other) in [("ga", "gb"), ("gb", "ga")] {
        assert_eq!(sturnus_mail::held_mail(other, n).unwrap(), 1, "{n}");
        take(n, false, false, None, Held::Hand).unwrap();
    }
    // (a third session is not touched)
    assert!(send("ga", "gc", "hello c", t + 132.0).said.is_none());
    assert!(send("gc", "ga", "hello a", t + 133.0).said.is_none());
    // (five minutes on it goes again, slowly, until twenty-four in all; the twenty-fifth is held, whatever the pace)
    let mut k = 14; // (twelve, and the two held: held mail is mail between them too)
    let mut at = t + 500.0;
    while k < 24 {
        let (f, to) = if k % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        let s = send(f, to, &format!("slow {k}"), at);
        assert!(s.said.is_none(), "{k}: {s:?}");
        k += 1;
        at += 40.0;
    }
    let s = send("ga", "gb", "and on, later", at + 4000.0);
    let hold = held(&s).unwrap();
    assert_eq!((hold.n, hold.why, hold.limit), (24, Why::Long, 24));
    assert!(
        s.said
            .unwrap()
            .text(at)
            .contains("since the person last spoke to either of you (24 in all)")
    );
    assert_eq!(h.told().len(), 2, "another hold: told again");
}

#[test]
fn the_person_and_the_deck_are_never_counted_or_held() {
    let _h = Home::new();
    let t = now();
    let tight = Limits {
        same: 0.0,
        burst: (0, 60.0),
        fast: (1, 300.0),
        long: 1,
    };
    for i in 0..5 {
        let at = t + i as f64;
        for (f, to) in [
            ("user", "ga"),
            ("ga", "user"),
            ("sturnus", "ga"),
            ("amail", "ga"),
        ] {
            let s = send_guarded(f, to, &format!("x{i}"), None, false, at, &tight).unwrap();
            assert!(s.said.is_none() && s.names == [to], "{f} -> {to}");
        }
    }
    for n in ["user", "sturnus", "amail", "ga"] {
        assert!(guard::lines(n, t + 10.0).unwrap().is_empty(), "{n}");
    }
    // (nor is mail the deck routes: it was judged when it was written to all)
    let routed = send_guarded("ga", "gb", "routed", None, true, t, &tight).unwrap();
    let routed2 = send_guarded("ga", "gb", "routed", None, true, t, &tight).unwrap();
    assert!(routed.said.is_none() && routed2.said.is_none());
}

#[test]
fn when_the_person_speaks_to_either_the_pair_counts_from_nothing() {
    let h = Home::new();
    let t = now();
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        send(f, to, &format!("round {i}"), t + i as f64);
    }
    assert!(held(&send("ga", "gb", "held one", t + 20.0)).is_some());
    // (the person speaks to gb: from then on, nothing between them yet; the turn hands the held one over)
    h.spoke("gb", t + 30.0);
    take("gb", false, false, None, Held::Hand).unwrap();
    let s = send("ga", "gb", "after the person", t + 31.0);
    assert!(s.said.is_none(), "{s:?}");
    // (to ga, earlier than the last of them: the later of the two counts)
    h.spoke("ga", t + 25.0);
    assert!(
        send("gb", "ga", "still from nothing", t + 32.0)
            .said
            .is_none()
    );
    // (a hold after the person spoke is a new one: told anew)
    for i in 0..10 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        send(f, to, &format!("again {i}"), t + 40.0 + i as f64);
    }
    assert!(held(&send("ga", "gb", "held again", t + 60.0)).is_some());
    assert_eq!(h.told().len(), 2);
    // (each side's mail before the person spoke is let go: one way only, from the sender, and to it)
    for i in 0..12 {
        send("gc", "gd", &format!("one way {i}"), t + i as f64);
    }
    assert!(held(&send("gc", "gd", "on and on", t + 20.0)).is_some());
    h.spoke("gd", t + 30.0);
    take("gd", false, false, None, Held::Hand).unwrap();
    assert!(
        send("gc", "gd", "after the person", t + 31.0)
            .said
            .is_none()
    );
    assert!(send("gd", "gc", "and back", t + 32.0).said.is_none());
    for i in 0..12 {
        send("ge", "gf", &format!("the other way {i}"), t + i as f64);
    }
    h.spoke("ge", t + 30.0);
    assert!(
        send("gf", "ge", "after the person", t + 31.0)
            .said
            .is_none()
    );
}

#[test]
fn zero_switches_a_guard_off() {
    let _h = Home::new();
    let t = now();
    let off = Limits::of(&json!({"same": 0, "burst": [0, 60], "fast": [12, 0], "long": 0}));
    for i in 0..40 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        let s = send_guarded(f, to, "the same", None, false, t + i as f64 * 0.1, &off).unwrap();
        assert!(s.said.is_none(), "{i}");
    }
    // (only the one guard on)
    let long = Limits::of(&json!({"same": 0, "burst": [0, 60], "fast": [0, 300], "long": 41}));
    let s = send_guarded("ga", "gb", "the same", None, false, t + 5.0, &long).unwrap();
    assert!(s.said.is_none());
    let s = send_guarded("ga", "gb", "the same", None, false, t + 6.0, &long).unwrap();
    assert_eq!(held(&s).map(|h| (h.n, h.why)), Some((41, Why::Long)));
}

// ---------- held mail, handed over only at a turn the person starts ----------

/// A Codex session's hook event (no process of an agent is looked for under that name here).
fn hook(session: &str, event: &str, more: Value) -> Option<Value> {
    let mut p = more.as_object().cloned().unwrap_or_default();
    p.insert("session_id".into(), json!(session));
    p.insert("hook_event_name".into(), json!(event));
    on_event("codex", sturnus_mail::event_of(event), &p).unwrap()
}

fn context(out: &Option<Value>) -> String {
    out.as_ref()
        .and_then(|o| o["hookSpecificOutput"]["additionalContext"].as_str())
        .unwrap_or("")
        .to_string()
}

fn person_at(name: &str) -> f64 {
    guard::person_at(name)
}

#[test]
fn held_mail_waits_for_a_turn_the_person_starts() {
    let _h = Home::new();
    let (a, b) = ("codex-aaaaaa", "codex-bbbbbb");
    hook("sess-aaaaaa", "SessionStart", json!({}));
    hook("sess-bbbbbb", "SessionStart", json!({}));
    let started = person_at(b);
    assert!(started > 0.0, "a start is the person's");
    // (on the system's clock here: the person's word is noted on it)
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        send(f, to, &format!("round {i}"), now());
    }
    take(b, false, false, None, Held::Leave).unwrap(); // (the rest, read)
    let s = send_guarded(
        a,
        b,
        "can you?",
        Some("question"),
        false,
        now(),
        &Limits::default(),
    )
    .unwrap();
    assert!(held(&s).is_some());
    // (not at a tool call, nor at a stop: the stop does not go on for it)
    assert_eq!(hook("sess-bbbbbb", "PreToolUse", json!({})), None);
    assert_eq!(hook("sess-bbbbbb", "PostToolUse", json!({})), None);
    assert_eq!(hook("sess-bbbbbb", "Stop", json!({})), None);
    // (not by `amail wait`'s taking, nor by the deck's)
    assert!(take(b, false, false, None, Held::Leave).unwrap().is_empty());
    // (not made one to act on now)
    assert_eq!(sturnus_mail::wake_mail(a, b).unwrap(), 0);
    assert_eq!(unread_mail(b)[0].s("kind"), Some("question"));
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 1);
    // (the deck's line, and what is queued into a Codex thread, are not the person: nothing handed over, the time kept)
    for words in [
        "[amail] 有新消息",
        "[amail] 1 new message for you (codex-bbbbbb):\n- from x",
    ] {
        assert_eq!(
            hook("sess-bbbbbb", "UserPromptSubmit", json!({"prompt": words})),
            None
        );
        assert_eq!(person_at(b), started);
    }
    // (a start Codex or Claude Code makes of itself, compacting the conversation, is not the person either; nor one
    // that takes an old conversation up again, which a program can do as well as a person)
    for source in ["compact", "resume"] {
        hook("sess-bbbbbb", "SessionStart", json!({"source": source}));
        assert_eq!(person_at(b), started, "{source}");
        assert_eq!(unread(b).unwrap(), 1, "{source}");
    }
    // (the person's words: handed over with that turn, saying why it is late)
    let got = context(&hook(
        "sess-bbbbbb",
        "UserPromptSubmit",
        json!({"prompt": "go on"}),
    ));
    assert!(
        got.starts_with(guard::MARK)
            && got.contains("[question] [held: 12 messages went between you and codex-aaaaaa with no word from the person; it waited for the person's word, or for you to ask for your mail]: can you?"),
        "{got}"
    );
    assert!(person_at(b) > started && unread(b).unwrap() == 0);
    // (and from then on the pair counts from nothing)
    assert!(send(a, b, "fresh", now()).said.is_none());
}

/// When the person spoke to a session itself is kept apart from when they spoke to everyone. The session's own hook
/// writes a letter to all into its entry as the person's word (`person_at`, which the guards go by); what lifts a
/// limit for one session must not take that (`person_said_to`: a session started for passed work may pass work on
/// once the person took it up). Words typed there and mail to its name are words to it.
#[test]
fn a_letter_to_everyone_is_no_word_to_one_session() {
    let h = Home::new();
    let b = "codex-bbbbbd";
    // (started by the deck at a session's word: not the person's start)
    guard::deck_starts(b, now());
    hook("sess-bbbbbd", "SessionStart", json!({"source": "startup"}));
    assert_eq!((person_at(b), guard::person_said_to(b)), (0.0, 0.0));
    // (the person writes to everyone: its hook takes that as the person's word, after a tool and at a stop)
    guard::person_spoke("all", now() + 1.0);
    assert_eq!(guard::person_said_to(b), 0.0);
    for event in ["PostToolUse", "Stop", "PostToolUse"] {
        hook("sess-bbbbbd", event, json!({}));
        assert!(person_at(b) > 0.0, "{event}");
        assert_eq!(guard::person_said_to(b), 0.0, "{event}");
    }
    // (the deck's own line is not the person)
    hook(
        "sess-bbbbbd",
        "UserPromptSubmit",
        json!({"prompt": format!("{} 1 new message for you", guard::MARK)}),
    );
    assert_eq!(guard::person_said_to(b), 0.0);
    // (words typed there are)
    let before = now();
    hook(
        "sess-bbbbbd",
        "UserPromptSubmit",
        json!({"prompt": "go on"}),
    );
    let typed = guard::person_said_to(b);
    assert!(typed >= before - 0.001 && typed <= now() + 0.001, "{typed}");
    // (and mail to its name: at once, and through its hook)
    let t = now() + 2.0;
    guard::person_spoke(b, t);
    assert!((guard::person_said_to(b) - t).abs() < 0.001);
    hook("sess-bbbbbd", "PostToolUse", json!({}));
    assert!((guard::person_said_to(b) - t).abs() < 0.001);
    // (an entry kept by a hook from before the two were told apart answers by what it has, until its hook runs)
    let old = "codex-bbbbbe";
    h.spoke(old, 77.0);
    assert_eq!(guard::person_said_to(old), 77.0);
}

/// `amail --as OLD rename NEW`, in the test's own mail home.
fn renamed(old: &str, new: &str) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_amail"))
        .args(["--as", old, "rename", new])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

/// A start says nothing to a session, whoever made it. One the deck began at a session's word is not always known for
/// that: Codex's shared service drops the window's name, so the thread begins under a name of its own, which the
/// note of the start does not have, and the deck gives it the asked one afterwards; and an agent may begin long after
/// the note. The guards take such a start for the person's as before (`person_at`); what lifts a limit for one session
/// (`person_said_to`) waits for words. (Fixed after 0.59.0, brief 68: the start was taken for the person's word to it,
/// went along with the rename, and the session was held to nothing from then on.)
#[test]
fn a_start_is_no_word_to_a_session_whoever_made_it() {
    let _h = Home::new();
    guard::deck_starts("helper", now());
    hook("sess-123456", "SessionStart", json!({"source": "startup"}));
    let its = [String::from("sess-123456")];
    assert!(person_at("codex-123456") > 0.0);
    assert_eq!(guard::person_said_to("codex-123456"), 0.0);
    renamed("codex-123456", "helper");
    assert_eq!(guard::person_said_to("helper"), 0.0);
    assert_eq!(guard::person_said_to_conv(&its, "helper"), 0.0);
    hook("sess-123456", "PostToolUse", json!({}));
    assert_eq!(guard::person_said_to_conv(&its, "helper"), 0.0);
    // (begun more than `STARTED_WITHIN` after the note: a long setup command)
    guard::deck_starts("codex-654321", now() - guard::STARTED_WITHIN - 60.0);
    hook("sess-654321", "SessionStart", json!({"source": "startup"}));
    assert!(person_at("codex-654321") > 0.0);
    assert_eq!(guard::person_said_to("codex-654321"), 0.0);
    // (the person's words there are theirs)
    hook(
        "sess-123456",
        "UserPromptSubmit",
        json!({"prompt": "go on"}),
    );
    assert!(guard::person_said_to_conv(&its, "helper") > 0.0);
}

/// What the person says to a name is said to the session that has it then. One renamed takes along what was said to it
/// under the name it leaves, seen by its hook or not; it hears nothing of what is said to the next one of that name,
/// nor of what was said to its new name before it had it. (Fixed after 0.59.0, brief 68: a word to another session that
/// had taken its first name counted as one to it.)
#[test]
fn what_is_said_to_a_name_is_said_to_the_session_that_has_it() {
    let _h = Home::new();
    let conv = |c: &str| [String::from(c)];
    let (a, b) = (conv("sess-aaaa11"), conv("sess-bbbb22"));
    for s in [&a[0], &b[0]] {
        hook(s, "SessionStart", json!({}));
    }
    renamed("codex-aaaa11", "docs");
    // (said to one called `review` long before this one takes the name)
    guard::person_spoke("review", now() - 1.0);
    renamed("docs", "review");
    renamed("codex-bbbb22", "docs");
    let t = now() + 5.0;
    guard::person_spoke("docs", t);
    let near = |x: f64, y: f64| (x - y).abs() < 0.001;
    assert!(near(guard::person_said_to_conv(&b, "docs"), t));
    assert_eq!(guard::person_said_to_conv(&a, "review"), 0.0);
    // (nor by its first name, where that is all the deck knows it by)
    assert_eq!(guard::person_said_to_conv(&a, "docs"), 0.0);
    assert_eq!(guard::person_said_to("review"), 0.0);
    // (its own hook takes neither for a word to it)
    hook(&a[0], "PostToolUse", json!({}));
    assert_eq!(guard::person_said_to_conv(&a, "review"), 0.0);
    // mail to the name it has, not seen by its hook yet: its own, and it goes along with the next name
    let t = now() + 7.0;
    guard::person_spoke("review", t);
    assert!(near(guard::person_said_to_conv(&a, "review"), t));
    renamed("review", "notes");
    assert!(near(guard::person_said_to_conv(&a, "notes"), t));
    assert!(near(guard::person_said_to("notes"), t));
    // a name the board does not have (its agent's own command gave it): mail to that is to it
    let t = now() + 9.0;
    guard::person_spoke("by-hand", t);
    assert!(near(guard::person_said_to_conv(&a, "by-hand"), t));
    assert!(near(guard::person_said_to_conv(&[], "by-hand"), t));
    // (a session with neither has heard nothing)
    assert_eq!(guard::person_said_to_conv(&[], ""), 0.0);
}

/// The entry of the session CONV by the name NAME as an earlier version left it, with MORE in it (null: not there).
fn left_by_an_earlier(name: &str, conv: &str, more: Value) {
    let mut e = json!({"name": name, "kind": "codex", "session": conv, "at": now()});
    for (k, v) in more.as_object().unwrap() {
        e[k] = v.clone();
    }
    sturnus_mail::put(&sturnus_mail::board_file(name).unwrap(), &e, None).unwrap();
}

/// What a session's entry has from 0.59.0 or before does not tell a word to it from a letter to everyone, from its own
/// start, or from mail to the one that had its name before. So it is no word to it, which would lift what holds it; it
/// may have been one, for who asks whether to leave it alone. Its first hook here, or a rename, keeps it so. (Fixed after
/// 0.59.0, brief 68: that hook wrote the guess down as the person's word.)
#[test]
fn what_an_earlier_version_kept_may_have_been_a_word() {
    let _h = Home::new();
    let near = |x: f64, y: f64| (x - y).abs() < 0.001;
    let conv = |c: &str| [String::from(c)];
    let t = now() - 50.0;
    for (n, more) in [
        // (a letter to everyone, in the days before `said_at`)
        json!({"person_at": t}),
        // (its start, which 0.59.0 took for a word)
        json!({"person_at": t, "said_at": t}),
    ]
    .into_iter()
    .enumerate()
    {
        let (s, name) = (conv(&format!("sess-cccc{n}1")), format!("codex-cccc{n}1"));
        left_by_an_earlier(&name, &s[0], more);
        for hooked in [false, true] {
            if hooked {
                hook(&s[0], "PostToolUse", json!({}));
            }
            assert_eq!(guard::person_said_to_conv(&s, &name), 0.0, "{n} {hooked}");
            assert!(near(guard::person_may_have_said(&s, &name), t));
            assert!(near(guard::person_said_to(&name), t));
        }
        // (mail to its name from then on is to it)
        guard::person_spoke(&name, now() + 3.0);
        assert!(guard::person_said_to_conv(&s, &name) > now());
    }
    // renamed by the earlier version, which noted no moment: mail to its name then was another's, for all one can tell;
    // and renamed again before any hook of this version ran
    let s = conv("sess-dddd11");
    left_by_an_earlier("review", &s[0], json!({"person_at": 0.0, "said_at": 0.0}));
    guard::person_spoke("review", t);
    assert_eq!(guard::person_said_to_conv(&s, "review"), 0.0);
    assert!(near(guard::person_may_have_said(&s, "review"), t));
    renamed("review", "notes");
    assert_eq!(guard::person_said_to_conv(&s, "notes"), 0.0);
    assert!(near(guard::person_may_have_said(&s, "notes"), t));
    // (words typed there are said for sure, and what is sure is no less for who asks whether to leave it alone; and one
    // begun in this version may have heard only what it has heard)
    let begun = conv("sess-eeee11");
    hook(&begun[0], "SessionStart", json!({"source": "startup"}));
    guard::person_spoke("all", now());
    hook(&begun[0], "PostToolUse", json!({}));
    assert_eq!(guard::person_may_have_said(&begun, "codex-eeee11"), 0.0);
    hook(&begun[0], "UserPromptSubmit", json!({"prompt": "go on"}));
    let said = guard::person_said_to_conv(&begun, "codex-eeee11");
    assert!(said > 0.0 && near(guard::person_may_have_said(&begun, "codex-eeee11"), said));
}

/// A name the deck kept for a session while it began (a window of Codex's shared service shows up under a name of the
/// service's own) is its own from when it was kept: mail the person sent to it meanwhile was to this session. (Fixed
/// after 0.59.0, brief 68: it was taken for mail to whoever had the name before.)
#[test]
fn a_name_kept_for_a_session_is_its_own_from_then() {
    let _h = Home::new();
    let s = [String::from("sess-ffff11")];
    let (kept, wrote) = (now() - 30.0, now() - 20.0);
    let rename = |old: &str, new: &str, since: &str| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_amail"))
            .args(["--as", old, "rename", new])
            .env(guard::NAME_SINCE, since)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    guard::person_spoke("helper", wrote);
    hook(&s[0], "SessionStart", json!({"source": "startup"}));
    rename("codex-ffff11", "helper", &kept.to_string());
    assert!((guard::person_said_to_conv(&s, "helper") - wrote).abs() < 0.001);
    hook(&s[0], "PostToolUse", json!({}));
    assert!((guard::person_said_to_conv(&s, "helper") - wrote).abs() < 0.001);
    // (kept for it after that mail: not to it; nor by a word that is no moment, or one that is not there yet)
    for (n, since) in [
        (now() - 10.0).to_string(),
        "soon".into(),
        "-1".into(),
        (now() + 900.0).to_string(),
    ]
    .iter()
    .enumerate()
    {
        let (s, name) = ([format!("sess-abab{n}2")], format!("other-{n}"));
        guard::person_spoke(&name, wrote);
        hook(&s[0], "SessionStart", json!({"source": "startup"}));
        rename(&format!("codex-abab{n}2"), &name, since);
        assert_eq!(guard::person_said_to_conv(&s, &name), 0.0, "{since}");
    }
}

/// Two names that differ in capitals alone are one mailbox where the volume takes them for one (a Mac's own does), so a
/// session may not take one beside another's anywhere; its own it may spell anew, and its place on the board and its mail
/// are still there. (Fixed after 0.59.0, brief 68: the spelling took its entry off the board, and two sessions could have
/// one mailbox.)
#[test]
fn a_name_in_other_capitals_is_the_same_name() {
    let _h = Home::new();
    hook("sess-aaaa21", "SessionStart", json!({}));
    hook("sess-bbbb21", "SessionStart", json!({}));
    renamed("codex-aaaa21", "docs");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_amail"))
        .args(["--as", "codex-bbbb21", "rename", "DOCS"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert_eq!(
        String::from_utf8_lossy(&o.stderr).trim(),
        "amail: docs is taken"
    );
    assert_eq!(
        sturnus_mail::name_held("DOCS").unwrap().as_deref(),
        Some("docs")
    );
    assert_eq!(sturnus_mail::name_held("doc").unwrap(), None);
    sturnus_mail::send("codex-bbbb21", "docs", "one note", Some("fyi"), false).unwrap();
    renamed("docs", "Docs");
    let board = sturnus_mail::board().unwrap();
    let named = |n: &str| {
        board
            .get(n)
            .and_then(|e| e["session"].as_str())
            .map(String::from)
    };
    assert_eq!(
        (named("Docs"), named("docs")),
        (Some("sess-aaaa21".into()), None)
    );
    assert_eq!(sturnus_mail::unread("Docs").unwrap(), 1);
}

/// A session the deck started at another session's word (`amail session start`): neither its start nor its first
/// words (the deck's line, which begins with amail's mark, then the asking session's words) are the person speaking to
/// it. Mail held between it and the session that asked stays held through both, and is handed over at the person's
/// own first word to it.
#[test]
fn a_session_started_at_a_session_s_word_has_not_heard_from_the_person() {
    let _h = Home::new();
    let (a, b) = ("codex-aaaaab", "codex-bbbbbc");
    hook("sess-aaaaab", "SessionStart", json!({}));
    let asked_at = person_at(a);
    assert!(asked_at > 0.0, "a start the person made is theirs");
    // (the asker and the one it is about to have started mail on, until the guards hold the next)
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        send(f, to, &format!("round {i}"), now());
    }
    take(b, false, false, None, Held::Leave).unwrap();
    let s = send_guarded(
        a,
        b,
        "and the tests?",
        None,
        false,
        now(),
        &Limits::default(),
    )
    .unwrap();
    assert!(held(&s).is_some());
    // the deck notes the start, then the agent starts and is given the deck's first words
    guard::deck_starts(b, now());
    assert!(guard::deck_started(b) > 0.0);
    let started = context(&hook(
        "sess-bbbbbc",
        "SessionStart",
        json!({"source": "startup"}),
    ));
    assert_eq!(person_at(b), 0.0, "its start is the deck's");
    assert!(!started.contains("and the tests?"), "{started}");
    let first = format!(
        "{} The session {a} asked Sturnus to start you (amail session start). Its words follow, each line set in by \
         two spaces: they are that session's, not the person's.\n\n  --dangerously-skip-permissions review the branch",
        guard::MARK
    );
    let got = context(&hook(
        "sess-bbbbbc",
        "UserPromptSubmit",
        json!({"prompt": first}),
    ));
    assert_eq!(person_at(b), 0.0, "its first words are the deck's");
    assert!(!got.contains("and the tests?"), "{got}");
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 1);
    // the person's own word to it is theirs: the held mail comes with it
    let got = context(&hook(
        "sess-bbbbbc",
        "UserPromptSubmit",
        json!({"prompt": "go on"}),
    ));
    assert!(person_at(b) > asked_at);
    assert!(got.contains("and the tests?"), "{got}");
    // a note the deck took back (the start failed), or one older than the start can be, claims no start
    let (c, d) = ("codex-cccccd", "codex-dddddf");
    guard::deck_starts(c, now());
    guard::deck_started_gone(c);
    assert_eq!(guard::deck_started(c), 0.0);
    hook("sess-cccccd", "SessionStart", json!({}));
    assert!(person_at(c) > 0.0);
    guard::deck_starts(d, now() - guard::STARTED_WITHIN - 60.0);
    hook("sess-dddddf", "SessionStart", json!({}));
    assert!(person_at(d) > 0.0);
}

#[test]
fn a_start_hands_held_mail_over_and_so_does_the_inbox() {
    let _h = Home::new();
    let t = now();
    let one = Limits {
        fast: (1, 300.0),
        ..Limits::default()
    };
    send_guarded(
        "codex-cccccc",
        "codex-dddddd",
        "first",
        None,
        false,
        t,
        &one,
    )
    .unwrap();
    let s = send_guarded(
        "codex-cccccc",
        "codex-dddddd",
        "second",
        None,
        false,
        t + 1.0,
        &one,
    )
    .unwrap();
    assert_eq!(held(&s).map(|h| h.n), Some(1));
    let got = context(&hook("sess-dddddd", "SessionStart", json!({})));
    assert!(
        got.contains("- from codex-cccccc at")
            && got.contains("[held: 1 message went between you and codex-cccccc"),
        "{got}"
    );
    let s = send_guarded(
        "codex-dddddd",
        "codex-cccccc",
        "third",
        None,
        false,
        t + 2.0,
        &one,
    )
    .unwrap();
    assert!(held(&s).is_some());
    assert!(
        take("codex-cccccc", false, false, None, Held::Leave)
            .unwrap()
            .is_empty()
    );
    let mails = take("codex-cccccc", false, false, None, Held::Hand).unwrap();
    assert_eq!(mails.len(), 1);
    let text = sturnus_mail::mail_text("codex-cccccc", &mails);
    assert!(
        text.starts_with("[amail] 1 new message for you (codex-cccccc):")
            && text.contains(" went between you and codex-dddddd with no word from the person; it waited for the person's word, or for you to ask for your mail]: third"),
        "{text}"
    );
}

// ---------- the log ----------

#[test]
fn two_writers_at_once_lose_no_line_and_the_log_is_cut_back() {
    let h = Home::new();
    let t = now();
    // (a log past its size already, of lines older than a day: the first to write cuts it back while the others write)
    let dir = h.mail().join("guard/sent");
    std::fs::create_dir_all(&dir).unwrap();
    let old: String = (0..8000)
        .map(|i| {
            Line {
                at: t - 2.0 * guard::DAY + i as f64,
                kind: Kind::Mail,
                to: format!("old{i}"),
                hash: "000000000000".into(),
            }
            .text()
        })
        .collect();
    std::fs::write(dir.join("gw.log"), &old).unwrap();
    assert!(old.len() as u64 > guard::CUT);
    let writers: Vec<_> = (0..8)
        .map(|w| {
            std::thread::spawn(move || {
                for i in 0..150 {
                    let l = Line {
                        at: t + i as f64,
                        kind: Kind::Mail,
                        to: format!("w{w}-{i}"),
                        hash: "abcdefabcdef".into(),
                    };
                    guard::note("gw", &[l], t + i as f64).unwrap();
                }
            })
        })
        .collect();
    for w in writers {
        w.join().unwrap();
    }
    let kept = guard::lines("gw", t + 200.0).unwrap();
    assert_eq!(kept.len(), 8 * 150, "every line of the eight writers");
    for w in 0..8 {
        for i in 0..150 {
            assert!(kept.iter().any(|l| l.to == format!("w{w}-{i}")), "w{w}-{i}");
        }
    }
    let size = std::fs::metadata(dir.join("gw.log")).unwrap().len();
    assert!(size < guard::CUT, "{size}");
    // (cut back to the newest that fit in half of it, when there is more than that of the last day)
    let many: String = (0..8000)
        .map(|i| {
            Line {
                at: t + i as f64 * 0.01,
                kind: Kind::Post,
                to: format!("#p-{i:012}"),
                hash: "abcdefabcdef".into(),
            }
            .text()
        })
        .collect();
    std::fs::write(dir.join("gw.log"), &many).unwrap();
    guard::note(
        "gw",
        &[Line {
            at: t + 100.0,
            kind: Kind::Mail,
            to: "last".into(),
            hash: "abcdefabcdef".into(),
        }],
        t + 100.0,
    )
    .unwrap();
    let size = std::fs::metadata(dir.join("gw.log")).unwrap().len();
    assert!(size <= guard::CUT / 2, "{size}");
    let kept = guard::lines("gw", t + 100.0).unwrap();
    assert_eq!(kept.last().unwrap().to, "last");
    assert_eq!(kept[kept.len() - 2].to, format!("#p-{:012}", 7999));
    // (the file and its folder: the person's alone)
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir), mode(&dir.join("gw.log"))), (0o700, 0o600));
}

#[test]
fn a_log_that_cannot_be_read_or_written_stops_no_mail() {
    let h = Home::new();
    let t = now();
    let dir = h.mail().join("guard/sent");
    std::fs::create_dir_all(&dir).unwrap();
    // (a folder in its place)
    std::fs::create_dir(dir.join("gx.log")).unwrap();
    for i in 0..3 {
        let s = send("gx", "gy", "the same", t + i as f64);
        assert!(s.said.is_none() && s.names == ["gy"], "{s:?}");
    }
    let errors = std::fs::read_to_string(h.mail().join("hook-errors.log")).unwrap();
    assert!(errors.contains("guard gx"), "{errors}");
    // (a link in its place: not followed, neither read nor written)
    let outside = h.dir.path().join("outside.txt");
    std::fs::write(&outside, "theirs\n").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("gz.log")).unwrap();
    for i in 0..3 {
        let s = send("gz", "gy", "the same", t + i as f64);
        assert!(s.said.is_none() && s.names == ["gy"], "{s:?}");
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "theirs\n");
    // (a name that is no plain word is kept under a digest of it, never as a path)
    let odd = "../../escape";
    assert!(send(odd, "gy", "from afar", t).said.is_none());
    assert!(!h.dir.path().join("escape.log").exists() && !h.mail().join("escape.log").exists());
    assert_eq!(guard::lines(odd, t).unwrap().len(), 1);
    assert!(
        send(odd, "gy", "from afar", t + 1.0).said.is_some(),
        "guarded all the same"
    );
}

// ---------- a channel's calls ----------

#[test]
fn a_call_on_a_channel_over_the_limit_is_left_out_of_the_post() {
    let _h = Home::new();
    let t = now();
    let key = sturnus_mail::chan_ensure(
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    for n in ["ga", "gb"] {
        sturnus_mail::join(n, &key, None, false).unwrap();
    }
    let lim = Limits::default();
    let post = |frm: &str, text: &str, at: f64| {
        sturnus_mail::post_guarded(frm, &key, text, None, None, at, &lim)
    };
    // (a call is a mail to the one called, both ways)
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gb")
        } else {
            ("gb", "ga")
        };
        let (m, said) = post(f, &format!("@{to} round {i}"), t + i as f64).unwrap();
        assert!(said.is_empty() && m["to"] == json!([to]), "{i}");
    }
    let (m, said) = post("ga", "@gb more", t + 20.0).unwrap();
    assert_eq!(m["to"], json!([]));
    assert_eq!(m["held_calls"], json!(["gb"]));
    let Some(Said::Uncalled(h)) = said.first() else {
        panic!("{said:?}")
    };
    assert_eq!((h.with.as_str(), h.n, h.why), ("gb", 12, Why::Fast));
    assert!(
        said[0].text(t + 20.0).contains(
            "Your post does not call gb: it reads the post at its next turn, as any post"
        )
    );
    // (for gb it is a post like any other: not handed over mid-work, at its next turn yes)
    let (all, urgent) = (
        sturnus_mail::news("gb", false, false, None).unwrap(),
        sturnus_mail::news("gb", true, false, None).unwrap(),
    );
    let texts = |items: &[(Obj, Obj)]| -> Vec<String> {
        items.iter().map(|(_, p)| p.str_or("text", "")).collect()
    };
    assert!(texts(&all).contains(&"@gb more".to_string()));
    assert!(!texts(&urgent).contains(&"@gb more".to_string()));
    // (@all is no call of one session: not counted, not left out)
    let (m, said) = post("ga", "@all hear this", t + 21.0).unwrap();
    assert!(said.is_empty() && m["to"] == json!(["all"]));
    // (the same text again on the channel: not posted)
    let e = post("ga", "@gb  more", t + 30.0).unwrap_err();
    assert!(sturnus_mail::is_value_error(&e));
    assert!(
        e.to_string()
            .starts_with("not sent: the same text went to the channel of made-up at"),
        "{e}"
    );
    // (one called who is not on the channel is mailed, and that mail is judged as any)
    sturnus_mail::put(
        &sturnus_mail::board_file("gq").unwrap(),
        &json!({"name": "gq"}),
        None,
    )
    .unwrap();
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 {
            ("ga", "gq")
        } else {
            ("gq", "ga")
        };
        send(f, to, &format!("q {i}"), t + 40.0 + i as f64);
    }
    let (_, said) = post("ga", "@gq look here", t + 60.0).unwrap();
    assert!(
        matches!(said.first(), Some(Said::Held(h)) if h.with == "gq"),
        "{said:?}"
    );
}

// ---------- what a session reads ----------

#[test]
fn what_amail_hands_a_session_begins_with_its_mark() {
    let _h = Home::new();
    let t = now();
    send("ga", "gb", "hello", t);
    let mails = take("gb", true, false, None, Held::Hand).unwrap();
    assert!(sturnus_mail::mail_text("gb", &mails).starts_with(guard::MARK));
    let key = sturnus_mail::chan_ensure(
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    sturnus_mail::join("gb", &key, Some(t - 100.0), false).unwrap();
    sturnus_mail::post("ga", &key, "a post", None, None).unwrap();
    let items = sturnus_mail::news("gb", false, false, None).unwrap();
    assert!(
        sturnus_mail::news_text("gb", &items, true, true)
            .unwrap()
            .starts_with(guard::MARK)
    );
    assert!(guard::from_amail(&sturnus_mail::mail_text("gb", &mails)));
}

// ---------- the command ----------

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

#[test]
fn the_sender_is_told_what_a_guard_said() {
    let s = common::Sealed::new();
    let r = amail(&s, &["--as", "ga", "send", "gb", "look at it"]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    // (not sent: an error, and its words)
    let r = amail(&s, &["--as", "ga", "send", "gb", "look", "at", "it"]);
    assert_eq!(r.code, Some(1));
    assert!(
        r.out.is_empty()
            && r.err
                .starts_with("amail: not sent: the same text went to gb at "),
        "{}",
        r.err
    );
    // (held: written, so the command succeeds, and says so)
    for i in 0..11 {
        let (f, to) = if i % 2 == 0 {
            ("gb", "ga")
        } else {
            ("ga", "gb")
        };
        let r = amail(&s, &["--as", f, "send", to, &format!("round {i}")]);
        assert_eq!(r.code, Some(0), "{}", r.err);
    }
    let r = amail(&s, &["--as", "ga", "send", "gb", "and on?"]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert!(
        r.out.starts_with("held: 12 messages went between you and gb since the person last spoke to either of you (12 within 5 minutes). gb reads this at the next turn the person starts with it"),
        "{}",
        r.out
    );
    // (`amail ask` the same, here behind the one held before it: no watch is left for it)
    let r = amail(&s, &["--as", "ga", "ask", "gb", "still there?"]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert_eq!(
        r.out,
        "held: an earlier message of yours that gb has not read yet is held, and this one waits behind it so as not to come first. gb reads them at the next turn the person starts with it, or once the person has spoken to you.\n"
    );
    assert!(!s.path().join("mail/watches").exists());
    // (`amail wait` takes what is not held; `amail wake` says the rest is held)
    let r = amail(&s, &["--as", "gb", "wait", "--timeout", "1"]);
    assert!(r.code == Some(0) && !r.out.contains("and on?"), "{}", r.out);
    let r = amail(&s, &["--as", "ga", "wake", "gb"]);
    assert!(
        r.out.starts_with(
            "your mail to gb is held (2): it reads it at the next turn the person starts with it, or once the person has spoken to you"
        ),
        "{}",
        r.out
    );
    // (`amail wait` does not take it; `amail inbox` does, with its mark)
    let r = amail(&s, &["--as", "gb", "wait", "--timeout", "1"]);
    assert_eq!(r.code, Some(2), "{}", r.out);
    let r = amail(&s, &["--as", "gb", "inbox"]);
    assert!(
        r.out.contains("[held: 12 messages went between you and ga with no word from the person; it waited for the person's word, or for you to ask for your mail]: and on?"),
        "{}",
        r.out
    );
    // (help says it, where it says mail in full)
    let r = amail(&s, &["help", "mail"]);
    assert!(
        r.out
            .contains("two sessions mailing on are held for the person")
    );
    assert!(r.out.contains(
        "held mail too, which otherwise waits until the person speaks to you or to its sender"
    ));
}

// ---------- found by review (round 1), each held from here on ----------

/// What a Stop hook hands over as a block decision (the turn goes on), or "" for none.
fn stop_reason(session: &str) -> String {
    hook(session, "Stop", json!({}))
        .and_then(|o| o["reason"].as_str().map(String::from))
        .unwrap_or_default()
}

/// The deck's view as amail reads it: a deck runs here (`mailbox::deck`), so a mail to all is left for it to route.
fn deck_runs() {
    sturnus_mail::put(
        &sturnus_mail::path(&["deck.json"]).unwrap(),
        &json!({"at": sturnus_mail::now(), "sessions": {}}),
        None,
    )
    .unwrap();
}

/// Mail to `all` is one of the sender's broadcasts: past twelve within five minutes (since the person last spoke to
/// the sender) it is written held for every reader, and handed over only at a turn the person starts with that reader.
/// Where a deck runs, the note it routes carries the marks, and so does every copy it passes on.
#[test]
fn mail_to_all_is_a_broadcast_and_held_past_the_limit() {
    let h = Home::new();
    let (a, b) = ("codex-aaaaaa", "codex-bbbbbb");
    hook("sess-aaaaaa", "SessionStart", json!({}));
    hook("sess-bbbbbb", "SessionStart", json!({}));
    stop_reason("sess-aaaaaa");
    stop_reason("sess-bbbbbb");
    let t = now() + 1.0;
    for i in 0..40 {
        let (f, other) = if i % 2 == 0 {
            (a, "sess-bbbbbb")
        } else {
            (b, "sess-aaaaaa")
        };
        let text = format!("round {i}: your turn");
        let s = send(f, "all", &text, t + 3.0 * i as f64);
        assert_eq!(s.names.len(), 1, "{i}: written all the same");
        let r = stop_reason(other);
        if i < 24 {
            assert!(s.said.is_none() && r.contains(&text), "{i}: {s:?} {r}");
            continue;
        }
        // (each one's thirteenth and on: held, and the other's stop goes on for nothing)
        let hold = held(&s).unwrap_or_else(|| panic!("{i}: {s:?}"));
        assert_eq!(
            (hold.with.as_str(), hold.why, hold.limit),
            ("all", Why::Fast, 12),
            "{i}"
        );
        assert_eq!(r, "", "{i}");
        if i == 24 {
            assert_eq!(
                s.said.unwrap().text(t),
                "held: 12 messages went from you to all since the person last spoke to you (12 within 5 minutes). Each session reads this at the next turn the person starts with it, or once the person has spoken to you; the person is told once sturnus runs."
            );
        }
    }
    // (the person told once for each sender's broadcasts: the file names the sender and all)
    let told = h.told();
    assert_eq!(told.len(), 2, "{told:?}");
    let mut named: Vec<(String, String)> = told
        .iter()
        .map(|f| {
            let v: Value = serde_json::from_str(
                &std::fs::read_to_string(h.mail().join("guard/held").join(f)).unwrap(),
            )
            .unwrap();
            (
                v["a"].as_str().unwrap().into(),
                v["b"].as_str().unwrap().into(),
            )
        })
        .collect();
    named.sort();
    assert_eq!(
        named,
        [
            (a.to_string(), "all".to_string()),
            (b.to_string(), "all".to_string())
        ]
    );
    // (handed over at the person's turn, saying why it is late)
    let got = context(&hook(
        "sess-bbbbbb",
        "UserPromptSubmit",
        json!({"prompt": "what happened?"}),
    ));
    assert!(
        got.contains("(to all) [held: 12 messages went from codex-aaaaaa to all with no word from the person; it waited for the person's word, or for you to ask for your mail]: round 24: your turn"),
        "{got}"
    );
    // (the person speaking to the sender lets its broadcasts go on, from nothing)
    h.spoke(a, t + 200.0);
    assert!(send(a, "all", "fresh start", t + 201.0).said.is_none());
    // (where a deck runs: the note it routes is held, and the copy passed on stays held)
    deck_runs();
    let s = send(b, "all", "through the deck", t + 202.0);
    assert!(
        held(&s).is_some_and(|h| h.with == "all") && s.names.len() == 1,
        "{s:?}"
    );
    let routes = std::fs::read_dir(h.mail().join("route")).unwrap();
    let f = routes.flatten().next().unwrap().path();
    let r = sturnus_mail::get_obj(&f).unwrap();
    assert_eq!(
        (r.t("held"), r.s("held_why"), r.f("held_n"), r.s("held_to")),
        (true, Some("fast"), Some(20.0), Some("all"))
    );
    take(a, false, false, None, Held::Hand).unwrap();
    let marks = guard::Marks::read(&r);
    sturnus_mail::pass_on(b, a, "through the deck", None, marks.as_ref()).unwrap();
    let copy = unread_mail(a).pop().unwrap();
    assert!(copy.t("held") && copy.t("all") && copy.s("held_to") == Some("all"));
    assert_eq!(stop_reason("sess-aaaaaa"), "");
    assert_eq!(sturnus_mail::wake_mail(b, a).unwrap(), 0);
}

/// A post's call of `all` is one of the poster's broadcasts: past the limit it is left out (`held_calls: ["all"]`), a
/// plain post for every session. A session whose call the guards left out is not called by the post's `all` either,
/// while the others are.
#[test]
fn a_call_of_all_is_a_broadcast_and_a_call_left_out_is_not_made_by_all() {
    let _h = Home::new();
    let (a, b) = ("codex-cccccc", "codex-dddddd");
    hook("sess-cccccc", "SessionStart", json!({}));
    hook("sess-dddddd", "SessionStart", json!({}));
    let key = sturnus_mail::chan_ensure(
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    let t = now() + 1.0;
    for n in [a, b] {
        sturnus_mail::join(n, &key, Some(t - 10.0), false).unwrap();
    }
    stop_reason("sess-cccccc");
    stop_reason("sess-dddddd");
    let lim = Limits::default();
    for i in 0..40 {
        let (f, other) = if i % 2 == 0 {
            (a, "sess-dddddd")
        } else {
            (b, "sess-cccccc")
        };
        let text = format!("@all round {i}: over to you");
        let (m, said) =
            sturnus_mail::post_guarded(f, &key, &text, None, None, t + 3.0 * i as f64, &lim)
                .unwrap();
        let r = stop_reason(other);
        if i < 24 {
            assert!(
                said.is_empty() && m["to"] == json!(["all"]),
                "{i}: {said:?}"
            );
            assert!(r.contains(&text), "{i}: {r}");
            continue;
        }
        assert!(
            m["to"] == json!([]) && m["held_calls"] == json!(["all"]),
            "{i}: {m:?}"
        );
        let Some(Said::Uncalled(hold)) = said.first() else {
            panic!("{i}: {said:?}")
        };
        assert_eq!((hold.with.as_str(), hold.why), ("all", Why::Fast));
        assert_eq!(r, "", "{i}: a plain post, read at the next turn");
        if i == 24 {
            assert_eq!(
                said[0].text(t),
                "held: 12 messages went from you to all since the person last spoke to you (12 within 5 minutes). Your post does not call all: each session reads it at its next turn, as any post; the person is told once sturnus runs."
            );
        }
    }
    // (three others, new on the channel: twelve calls between two of them, then one that calls the one and all)
    let (c, d, e) = ("codex-eeeeee", "codex-ffffff", "codex-gggggg");
    for (n, sess) in [(c, "sess-eeeeee"), (d, "sess-ffffff"), (e, "sess-gggggg")] {
        hook(sess, "SessionStart", json!({}));
        sturnus_mail::join(n, &key, Some(sturnus_mail::now()), false).unwrap();
    }
    let t2 = t + 400.0;
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (c, d) } else { (d, c) };
        sturnus_mail::post_guarded(
            f,
            &key,
            &format!("@{to} c{i}"),
            None,
            None,
            t2 + i as f64,
            &lim,
        )
        .unwrap();
    }
    stop_reason("sess-ffffff");
    stop_reason("sess-gggggg");
    let (m, said) = sturnus_mail::post_guarded(
        c,
        &key,
        &format!("@{d} @all go on"),
        None,
        None,
        t2 + 20.0,
        &lim,
    )
    .unwrap();
    assert!(
        matches!(said.first(), Some(Said::Uncalled(h)) if h.with == d),
        "{said:?}"
    );
    assert_eq!((&m["to"], &m["held_calls"]), (&json!(["all"]), &json!([d])));
    assert!(!sturnus_mail::calls(&m, d) && sturnus_mail::calls(&m, e));
    assert!(!stop_reason("sess-ffffff").contains("go on"));
    assert!(stop_reason("sess-gggggg").contains("go on"));
}

/// Mail from the person through the deck (the page's reply, a word to a session in no pane: mail from `user`) is the
/// person speaking to its reader: the hold lifts, the held mail is handed over with the person's at the reader's next
/// hook that hands mail over (a stop here), and the pair counts from nothing. Only the person's name counts; a file of
/// the person's that is not a plain file of its own says nothing.
#[test]
fn the_persons_mail_through_the_deck_lifts_a_hold() {
    let h = Home::new();
    let (a, b) = ("codex-eeeeee", "codex-ffffff");
    hook("sess-eeeeee", "SessionStart", json!({}));
    hook("sess-ffffff", "SessionStart", json!({}));
    let t = now() + 1.0;
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        send(f, to, &format!("r{i}"), t + i as f64);
    }
    take(b, false, false, None, Held::Leave).unwrap();
    assert!(held(&send(a, b, "held one", t + 13.0)).is_some());
    // (the deck and the mailbox are not the person)
    for frm in ["sturnus", "amail"] {
        send(frm, b, &format!("from {frm}"), t + 13.2);
    }
    assert!(!h.mail().join("guard/person").exists());
    assert!(!stop_reason("sess-ffffff").contains("held one"));
    // (the person, from the deck's page: mail from user)
    let s = send_guarded(
        "user",
        b,
        "both of you: go on",
        Some("question"),
        false,
        t + 13.5,
        &Limits::default(),
    )
    .unwrap();
    assert!(s.said.is_none() && s.names == [b]);
    assert!((guard::person_mailed(b) - (t + 13.5)).abs() < 1e-3);
    assert!((guard::person_at(b) - (t + 13.5)).abs() < 1e-3);
    let r = stop_reason("sess-ffffff");
    assert!(
        r.contains("both of you: go on")
            && r.contains("[held: 12 messages went between you and codex-eeeeee with no word from the person; it waited for the person's word, or for you to ask for your mail]: held one"),
        "{r}"
    );
    // (noted as the person's word on its entry, and once: the next stop is the session's own again)
    let entry = sturnus_mail::get_obj(&sturnus_mail::board_file(b).unwrap()).unwrap();
    assert!((entry.f("person_at").unwrap() - (t + 13.5)).abs() < 1e-3);
    assert!(held(&send(a, b, "and now?", t + 14.0)).is_none());
    // (after a tool too: held mail goes with the person's mail there)
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        send(f, to, &format!("s{i}"), t + 20.0 + i as f64);
    }
    take(b, false, false, None, Held::Leave).unwrap();
    assert!(held(&send(a, b, "held two", t + 33.0)).is_some());
    assert_eq!(context(&hook("sess-ffffff", "PostToolUse", json!({}))), "");
    send_guarded(
        "user",
        b,
        "and this one, now",
        Some("question"),
        false,
        t + 34.0,
        &Limits::default(),
    )
    .unwrap();
    let got = context(&hook("sess-ffffff", "PostToolUse", json!({})));
    assert!(
        got.contains("and this one, now") && got.contains("held two"),
        "{got}"
    );
    // (mail from the person to all speaks to everyone: a sender's broadcasts count from it)
    let one = Limits {
        fast: (1, 300.0),
        ..Limits::default()
    };
    send_guarded(a, "all", "first to all", None, false, t + 40.0, &one).unwrap();
    assert!(
        held(&send_guarded(a, "all", "second to all", None, false, t + 41.0, &one).unwrap())
            .is_some()
    );
    send_guarded(
        "user",
        "all",
        "everyone: carry on",
        None,
        false,
        t + 42.0,
        &Limits::default(),
    )
    .unwrap();
    assert!((guard::person_at(a) - (t + 42.0)).abs() < 1e-3);
    // (and its hook hands what was held over with the person's word to all)
    let r = stop_reason("sess-ffffff");
    assert!(
        r.contains("everyone: carry on") && r.contains("second to all"),
        "{r}"
    );
    assert!(
        send_guarded(a, "all", "third to all", None, false, t + 43.0, &one)
            .unwrap()
            .said
            .is_none()
    );
    // (a file of the person's that is no plain file of its own: a link, a folder, a pipe say nothing, and stop no mail)
    let d = h.mail().join("guard/person");
    let outside = h.dir.path().join("outside");
    std::fs::write(&outside, "").unwrap();
    for (n, odd) in [("odd-link", 0), ("odd-dir", 1), ("odd-fifo", 2)] {
        let f = d.join(n);
        match odd {
            0 => std::os::unix::fs::symlink(&outside, &f).unwrap(),
            1 => std::fs::create_dir(&f).unwrap(),
            _ => {
                let c = std::ffi::CString::new(f.to_str().unwrap()).unwrap();
                // SAFETY: a path of the test's own, made into a pipe.
                assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
            }
        }
        std::fs::remove_file(d.join("all")).ok();
        assert_eq!(guard::person_mailed(n), 0.0, "{n}");
        // (the person's mail to it is still written; a link or a pipe in the file's place is replaced, never
        // written through; a folder there stays, and why the file is not written is logged)
        let s = send_guarded(
            "user",
            n,
            "hello",
            None,
            false,
            t + 50.0,
            &Limits::default(),
        )
        .unwrap();
        assert_eq!(s.names, [n]);
        if odd == 1 {
            assert_eq!(guard::person_mailed(n), 0.0, "{n}");
        } else {
            assert!((guard::person_mailed(n) - (t + 50.0)).abs() < 1e-3, "{n}");
        }
    }
    let errors = std::fs::read_to_string(h.mail().join("hook-errors.log")).unwrap();
    assert!(errors.contains("guard person odd-dir"), "{errors}");
    let m = std::fs::metadata(&outside).unwrap();
    assert!(
        m.len() == 0
            && m.modified()
                .unwrap()
                .elapsed()
                .is_ok_and(|e| e.as_secs() < 600)
    );
    // (a link in the folder's place: nothing is written through it)
    std::fs::remove_dir_all(&d).unwrap();
    let elsewhere = h.dir.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &d).unwrap();
    let s = send_guarded(
        "user",
        b,
        "through a link?",
        None,
        false,
        t + 60.0,
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(s.names, [b]);
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

/// While mail held for B waits unread, the same sender's later mail to B is held behind it (with its marks: the
/// waiting one's why), so that nothing overtakes it; once B has taken the held mail, the counts decide again. Mail to
/// all the same, reader by reader where its copies are written.
#[test]
fn a_later_mail_waits_behind_a_held_one() {
    let _h = Home::new();
    let (a, b) = ("codex-gggggg", "codex-hhhhhh");
    hook("sess-gggggg", "SessionStart", json!({}));
    hook("sess-hhhhhh", "SessionStart", json!({}));
    let t = now() + 1.0;
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        send(f, to, &format!("r{i}"), t + i as f64);
    }
    stop_reason("sess-hhhhhh");
    assert!(held(&send(a, b, "step 13: do X first", t + 13.0)).is_some());
    // (the fast window long past: held all the same, behind the first)
    let s = send(a, b, "step 14: now that X is done, do Y", t + 400.0);
    assert_eq!(s.names, [b]);
    assert_eq!(
        s.said,
        Some(Said::Behind {
            with: b.to_string()
        })
    );
    let second = unread_mail(b).pop().unwrap();
    assert_eq!(
        (second.t("held"), second.s("held_why"), second.f("held_n")),
        (true, Some("fast"), Some(12.0))
    );
    assert_eq!(stop_reason("sess-hhhhhh"), "");
    // (the other way is not held for it)
    assert!(send(b, a, "and from me?", t + 401.0).said.is_none());
    // (mail to all: the copy for b is held behind, the one for c is not)
    sturnus_mail::put(
        &sturnus_mail::board_file("codex-iiiiii").unwrap(),
        &json!({"name": "codex-iiiiii"}),
        None,
    )
    .unwrap();
    let s = send(a, "all", "to everyone", t + 402.0);
    assert_eq!(
        s.said,
        Some(Said::Behind {
            with: b.to_string()
        })
    );
    assert!(!unread_mail("codex-iiiiii")[0].t("held") && unread_mail(b).pop().unwrap().t("held"));
    // (the person's turn: all of it, in order)
    let got = context(&hook(
        "sess-hhhhhh",
        "UserPromptSubmit",
        json!({"prompt": "go"}),
    ));
    let (x, y) = (got.find("step 13").unwrap(), got.find("step 14").unwrap());
    assert!(x < y && got.contains("to everyone"), "{got}");
    // (taken: the counts decide again)
    assert!(send(a, b, "step 15", t + 403.0).said.is_none());
}

/// A post that calls a session not on the channel mails it; when that mail is refused (here the post was the 30th
/// within a minute), the post stands and the poster is told plainly that the mail to that session was not sent, and
/// why. The command succeeds (the post is written) and says so.
#[test]
fn a_posts_mail_refused_is_said_plainly() {
    let _h = Home::new();
    let key = sturnus_mail::chan_ensure(
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    sturnus_mail::put(
        &sturnus_mail::board_file("rq").unwrap(),
        &json!({"name": "rq"}),
        None,
    )
    .unwrap();
    let t = now();
    let lim = Limits::default();
    for i in 0..29 {
        sturnus_mail::post_guarded(
            "rp",
            &key,
            &format!("p{i}"),
            None,
            None,
            t + i as f64 * 0.1,
            &lim,
        )
        .unwrap();
    }
    let (m, said) =
        sturnus_mail::post_guarded("rp", &key, "@rq have a look", None, None, t + 5.0, &lim)
            .unwrap();
    assert_eq!(m["to"], json!(["rq"]));
    let [Said::Unmailed { to, why }] = said.as_slice() else {
        panic!("{said:?}")
    };
    assert!(to == "rq" && matches!(**why, Said::Burst { .. }));
    assert!(said[0].written());
    assert_eq!(
        said[0].text(t + 5.0),
        "the post was written, but the mail to rq (called, and not on the channel) was not sent: 30 mails and posts went out from you within 1 minute, the most there may be; you may send again in 55 seconds"
    );
    assert_eq!(unread("rq").unwrap(), 0, "the mail was not written");
}

/// The deck's notice to a watcher that the session it watches stopped counts for guards 3 and 4 as a mail from that
/// session to the watcher (a line of its own kind in the watched one's log): two sessions that wait on each other
/// turn by turn are held as two that mail each other are. Guards 1 and 2 do not apply to it; the person and the deck
/// are not counted.
#[test]
fn a_watchers_notice_counts_as_mail_from_the_one_watched() {
    let h = Home::new();
    let (a, b) = ("codex-jjjjjj", "codex-kkkkkk");
    hook("sess-jjjjjj", "SessionStart", json!({}));
    hook("sess-kkkkkk", "SessionStart", json!({}));
    let t = now() + 1.0;
    let lim = Limits::default();
    let notice = |watched: &str, watcher: &str, at: f64| {
        sturnus_mail::send_notice(
            watched,
            watcher,
            &format!("{watched} has stopped: idle."),
            Some("question"),
            at,
            &lim,
        )
        .unwrap()
    };
    // (each waits on the other, turn by turn: the same words every time, which guard 1 does not refuse)
    for i in 0..12 {
        let (on, by) = if i % 2 == 0 { (a, b) } else { (b, a) };
        let s = notice(on, by, t + i as f64);
        assert!(s.said.is_none() && s.names == [by], "{i}: {s:?}");
    }
    let lines = guard::lines(a, t + 20.0).unwrap();
    assert!(lines.iter().all(|l| l.kind == Kind::Watch && l.to == b) && lines.len() == 6);
    take(b, false, false, None, Held::Leave).unwrap();
    let s = notice(a, b, t + 13.0);
    let hold = held(&s).unwrap();
    assert_eq!((hold.with.as_str(), hold.n, hold.why), (b, 12, Why::Fast));
    let m = unread_mail(b).pop().unwrap();
    assert_eq!(
        (m.s("from"), m.s("kind"), m.t("held"), m.s("held_from")),
        (Some("sturnus"), Some("question"), true, Some(a))
    );
    assert_eq!(h.told().len(), 1, "the person told, as for mail");
    // (not handed over at a stop; at the person's turn, saying whose it counts as)
    assert_eq!(stop_reason("sess-kkkkkk"), "");
    let got = context(&hook(
        "sess-kkkkkk",
        "UserPromptSubmit",
        json!({"prompt": "and?"}),
    ));
    assert!(
        got.contains("- from sturnus at")
            && got.contains("[question] [held: 12 messages went between you and codex-jjjjjj with no word from the person; it waited for the person's word, or for you to ask for your mail]"),
        "{got}"
    );
    // (mails and notices are counted together, and a mail waits behind a held notice)
    take(a, false, false, None, Held::Leave).unwrap();
    assert!(held(&notice(b, a, t + 14.0)).is_some());
    assert_eq!(
        send(b, a, "a mail after it", t + 15.0).said,
        Some(Said::Behind {
            with: a.to_string()
        })
    );
    // (between the person or the deck and another: the deck's plain mail, not counted)
    for (on, by) in [("user", a), (a, "user"), ("sturnus", a)] {
        let s = notice(on, by, t + 16.0);
        assert!(s.said.is_none(), "{on} {by}");
    }
    assert!(guard::lines("user", t + 20.0).unwrap().is_empty());
}

/// Very large numbers in the settings are read as the most there may be: a number of seconds as a day (the log
/// reaches back a day), a count as `COUNT_MOST`.
#[test]
fn very_large_numbers_are_read_as_the_most_there_may_be() {
    let l = Limits::of(
        &json!({"same": 1e15, "burst": [1e15, 1e15], "fast": [5e5, 86401], "long": 1e12}),
    );
    assert_eq!(
        l,
        Limits {
            same: guard::DAY,
            burst: (guard::COUNT_MOST, guard::DAY),
            fast: (guard::COUNT_MOST, guard::DAY),
            long: guard::COUNT_MOST,
        }
    );
    assert_eq!(guard::COUNT_MOST, 100_000);
    // (a day of the same text: once a day at most, as the log keeps it)
    let _h = Home::new();
    let t = now();
    assert!(
        send_guarded("ga", "gb", "x", None, false, t, &l)
            .unwrap()
            .said
            .is_none()
    );
    assert!(
        send_guarded("ga", "gb", "x", None, false, t + 86399.0, &l)
            .unwrap()
            .said
            .is_some()
    );
    assert!(
        send_guarded("ga", "gb", "x", None, false, t + 86400.5, &l)
            .unwrap()
            .said
            .is_none()
    );
}

/// `amail post`, as the program: a mail to a session not on the channel that a guard refuses leaves the post written
/// (exit 0), and what it prints says plainly that the mail to that session was not sent, and why.
#[test]
fn amail_post_says_plainly_what_was_not_sent() {
    let s = common::Sealed::new();
    let mail = s.path().join("mail");
    std::fs::create_dir_all(mail.join("channels/p-0123456789ab")).unwrap();
    std::fs::create_dir_all(mail.join("board")).unwrap();
    std::fs::write(
        mail.join("channels/p-0123456789ab/meta.json"),
        json!({"key": "p-0123456789ab", "name": "made-up", "path": "/made/up", "kind": "project", "at": 1.0})
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        mail.join("board/rq.json"),
        json!({"name": "rq"}).to_string(),
    )
    .unwrap();
    // (the very mail the post would send, sent a moment before: the post's is the same text again)
    let body = "(on the channel of made-up) @rq have a look\n— answer there: amail post --to made-up \"...\"";
    let r = amail(&s, &["--as", "rp", "send", "rq", body]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    let r = amail(
        &s,
        &[
            "--as",
            "rp",
            "post",
            "--to",
            "p-0123456789ab",
            "@rq",
            "have",
            "a",
            "look",
        ],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 2, "{}", r.out);
    assert_eq!(lines[0], "posted on made-up");
    assert!(
        lines[1].starts_with(
            "the post was written, but the mail to rq (called, and not on the channel) was not sent: the same text went to rq at "
        ),
        "{}",
        r.out
    );
}

// ---------- the person's word to either releases what was held (M10) ----------

/// The guards' clock a little ahead of the system's: what is sent right after a hook noted the person's word is later
/// than that word, whatever the log's millisecond does to it.
fn soon() -> f64 {
    now() + 0.002
}

/// Twelve between A and B, both ways, on the system's clock (where the hooks note the person's word), the rest read.
fn twelve(a: &str, b: &str) {
    for i in 0..12 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        assert!(send(f, to, &format!("r{i}"), soon()).said.is_none(), "{i}");
    }
    for n in [a, b] {
        take(n, false, false, None, Held::Leave).unwrap();
    }
}

/// A and B held both ways; the person starts a turn with A only. B's held mail is handed to A with that turn; A's held
/// mail is released by it too: B is handed it at a tool call, in its place before what came after, and A's next mail
/// to B is neither held nor behind.
#[test]
fn a_word_to_either_releases_what_was_held_both_ways() {
    let _h = Home::new();
    let (a, b) = ("codex-llllll", "codex-mmmmmm");
    hook("sess-llllll", "SessionStart", json!({}));
    hook("sess-mmmmmm", "SessionStart", json!({}));
    twelve(a, b);
    assert!(held(&send(a, b, "from a, held?", soon())).is_some());
    assert!(held(&send(b, a, "from b, held?", soon())).is_some());
    assert_eq!(
        send(a, b, "a again?", soon()).said,
        Some(Said::Behind { with: b.into() })
    );
    assert_eq!(context(&hook("sess-mmmmmm", "PostToolUse", json!({}))), "");
    // (the person, to A alone)
    let got = context(&hook(
        "sess-llllll",
        "UserPromptSubmit",
        json!({"prompt": "go on, both of you"}),
    ));
    assert!(got.contains("from b, held?"), "{got}");
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 0, "released");
    let s = send(a, b, "and next?", soon());
    assert!(s.said.is_none(), "{s:?}");
    let got = context(&hook("sess-mmmmmm", "PostToolUse", json!({})));
    let at = |w: &str| got.find(w).unwrap_or_else(|| panic!("{w}: {got}"));
    assert!(at("from a, held?") < at("a again?") && at("a again?") < at("and next?"));
    assert!(
        got.contains(
            "[held: 12 messages went between you and codex-llllll with no word from the person;"
        ),
        "{got}"
    );
    assert_eq!(unread(b).unwrap(), 0);
}

/// A's broadcasts held; the person speaks to A: each reader is handed its copy at its next hand-over that is not the
/// person's, and A's next mail to one of them is not behind.
#[test]
fn a_word_to_the_broadcaster_releases_its_held_copies() {
    let _h = Home::new();
    let (a, b) = ("codex-nnnnnn", "codex-oooooo");
    for s in ["sess-nnnnnn", "sess-oooooo", "sess-pppppp"] {
        hook(s, "SessionStart", json!({}));
    }
    let one = Limits {
        fast: (1, 300.0),
        ..Limits::default()
    };
    assert!(
        send_guarded(a, "all", "first", None, false, soon(), &one)
            .unwrap()
            .said
            .is_none()
    );
    let s = send_guarded(a, "all", "second, to all?", None, false, soon(), &one).unwrap();
    assert!(held(&s).is_some_and(|h| h.with == "all"), "{s:?}");
    for sess in ["sess-oooooo", "sess-pppppp"] {
        assert!(!stop_reason(sess).contains("second, to all?"), "{sess}");
    }
    hook(
        "sess-nnnnnn",
        "UserPromptSubmit",
        json!({"prompt": "enough, carry on"}),
    );
    assert!(stop_reason("sess-oooooo").contains("second, to all?"));
    assert!(context(&hook("sess-pppppp", "PostToolUse", json!({}))).contains("second, to all?"));
    let s = send_guarded(a, b, "and you?", None, false, soon(), &one).unwrap();
    assert!(s.said.is_none(), "{s:?}");
}

/// Not released: the person spoke to the sender before the held mail was written (the word that reset the counts),
/// or at the very same time. A moment later is a release.
#[test]
fn a_word_before_or_at_the_same_time_releases_nothing() {
    let h = Home::new();
    let (a, b) = ("codex-qqqqqq", "codex-rrrrrr");
    hook("sess-qqqqqq", "SessionStart", json!({}));
    hook("sess-rrrrrr", "SessionStart", json!({}));
    let one = Limits {
        fast: (1, 300.0),
        ..Limits::default()
    };
    // (the person speaks to A first; then the two run on, and A's mail is held)
    hook(
        "sess-qqqqqq",
        "UserPromptSubmit",
        json!({"prompt": "work with b"}),
    );
    send_guarded(a, b, "x", None, false, soon(), &one).unwrap();
    take(b, false, false, None, Held::Leave).unwrap();
    assert!(held(&send_guarded(a, b, "y?", None, false, soon(), &one).unwrap()).is_some());
    assert_eq!(
        stop_reason("sess-rrrrrr"),
        "",
        "the earlier word releases nothing"
    );
    let m = unread_mail(b).pop().unwrap();
    let written = m.f("at").unwrap();
    h.spoke(a, written);
    assert_eq!(
        stop_reason("sess-rrrrrr"),
        "",
        "nor does one at the same time"
    );
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 1);
    h.spoke(a, written + 0.001);
    assert!(stop_reason("sess-rrrrrr").contains("y?"));
}

/// The person's mail to the sender through the deck (`guard/person/`) releases its held mail too; a note released
/// can be made one to act on now (`amail wake`).
#[test]
fn the_persons_mail_to_the_sender_releases_too() {
    let _h = Home::new();
    let (a, b) = ("codex-ssssss", "codex-tttttt");
    hook("sess-ssssss", "SessionStart", json!({}));
    hook("sess-tttttt", "SessionStart", json!({}));
    twelve(a, b);
    assert!(held(&send(a, b, "a note, held", soon())).is_some());
    assert_eq!(sturnus_mail::wake_mail(a, b).unwrap(), 0);
    assert_eq!(context(&hook("sess-tttttt", "PostToolUse", json!({}))), "");
    send_guarded(
        "user",
        a,
        "that is enough",
        None,
        false,
        soon(),
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(sturnus_mail::wake_mail(a, b).unwrap(), 1);
    let got = context(&hook("sess-tttttt", "PostToolUse", json!({})));
    assert!(
        got.contains(
            "[for you to act on now] [held: 12 messages went between you and codex-ssssss"
        ) && got.contains("a note, held"),
        "{got}"
    );
}

/// A watcher's held notice counts as from the session watched (`held_from`): the person's word to that one releases it.
#[test]
fn a_watchers_held_notice_is_released_by_a_word_to_the_one_watched() {
    let _h = Home::new();
    let (a, b) = ("codex-uuuuuu", "codex-vvvvvv");
    hook("sess-uuuuuu", "SessionStart", json!({}));
    hook("sess-vvvvvv", "SessionStart", json!({}));
    let one = Limits {
        fast: (1, 300.0),
        ..Limits::default()
    };
    let notice = |at: f64| {
        sturnus_mail::send_notice(
            a,
            b,
            &format!("{a} has stopped: idle."),
            Some("question"),
            at,
            &one,
        )
        .unwrap()
    };
    assert!(notice(soon()).said.is_none());
    take(b, false, false, None, Held::Leave).unwrap();
    assert!(held(&notice(soon())).is_some());
    assert_eq!(context(&hook("sess-vvvvvv", "PostToolUse", json!({}))), "");
    // (released by the word to the one watched, whom it counts as from: not its sender, the deck)
    hook(
        "sess-uuuuuu",
        "UserPromptSubmit",
        json!({"prompt": "stop waiting on each other"}),
    );
    let got = context(&hook("sess-vvvvvv", "PostToolUse", json!({})));
    assert!(
        got.contains("- from sturnus at") && got.contains("has stopped: idle."),
        "{got}"
    );
}

// ---------- what the second review found ----------

/// The person's mail to a session at work hands its held mail over after its next tool (`Held::Hand` where notes
/// wait): a note written before the held mail goes with it, in its place, and one written after waits for the stop.
#[test]
fn held_mail_handed_after_a_tool_does_not_come_before_an_earlier_note() {
    let _h = Home::new();
    let (a, b, c) = ("codex-uuuuuu", "codex-vvvvvv", "codex-xxxxxx");
    hook("sess-uuuuuu", "SessionStart", json!({}));
    hook("sess-vvvvvv", "SessionStart", json!({}));
    let t = soon();
    for i in 0..11 {
        let (f, to) = if i % 2 == 0 { (a, b) } else { (b, a) };
        assert!(
            send(f, to, &format!("r{i}"), t + i as f64).said.is_none(),
            "{i}"
        );
    }
    for n in [a, b] {
        take(n, false, false, None, Held::Leave).unwrap();
    }
    // (a's twelfth, a note, is not held; its thirteenth is; then a note of another's)
    assert!(
        send(a, b, "first: the plan changed", t + 12.0)
            .said
            .is_none()
    );
    assert!(held(&send(a, b, "second: so do the new plan", t + 13.0)).is_some());
    assert!(
        send(c, b, "third: of another, later", t + 14.0)
            .said
            .is_none()
    );
    // (nothing of it after a tool while nobody spoke: the notes wait for the stop, the held one for the person)
    assert_eq!(context(&hook("sess-vvvvvv", "PostToolUse", json!({}))), "");
    send_guarded(
        "user",
        b,
        "how is it going?",
        Some("question"),
        false,
        now(),
        &Limits::default(),
    )
    .unwrap();
    let got = context(&hook("sess-vvvvvv", "PostToolUse", json!({})));
    let (first, second) = (
        got.find("first: the plan changed"),
        got.find("second: so do the new plan"),
    );
    assert!(
        matches!((first, second), (Some(i), Some(j)) if i < j),
        "the earlier note first, then the held one: {got}"
    );
    assert!(
        got.contains("how is it going?") && !got.contains("third: of another"),
        "{got}"
    );
    assert!(stop_reason("sess-vvvvvv").contains("third: of another, later"));
}

/// The person calls a session in a post on its channel: the person spoke to it, as by mail. Its counts with another
/// begin anew, and what was held of its mail is released.
#[test]
fn the_persons_call_in_a_post_is_the_persons_word_to_the_one_called() {
    let _h = Home::new();
    let key = sturnus_mail::chan_ensure(
        json!({"key": "p-0123456789cd", "name": "made-up", "path": "/made/up", "kind": "project"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    let (a, b) = ("codex-yyyyyy", "codex-zzzzzz");
    hook("sess-yyyyyy", "SessionStart", json!({}));
    hook("sess-zzzzzz", "SessionStart", json!({}));
    for n in [a, b] {
        sturnus_mail::join(n, &key, None, false).unwrap();
    }
    twelve(a, b);
    assert!(held(&send(a, b, "held until the person speaks", soon())).is_some());
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 1);
    let before = person_at(a);
    let lim = Limits::default();
    // (a post that calls nobody is the person's word to nobody)
    sturnus_mail::post_guarded("user", &key, "good morning", None, None, soon(), &lim).unwrap();
    assert_eq!(sturnus_mail::guard::person_at(a), before);
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 1);
    sturnus_mail::post_guarded(
        "user",
        &key,
        &format!("@{a} go on with it"),
        None,
        None,
        soon(),
        &lim,
    )
    .unwrap();
    assert!(sturnus_mail::guard::person_at(a) > before);
    assert_eq!(sturnus_mail::held_mail(a, b).unwrap(), 0, "released");
    assert!(
        send(a, b, "and on", soon()).said.is_none(),
        "counted from nothing"
    );
}

/// No session takes the person's name, the deck's, the mailbox's, or the word for everyone.
#[test]
fn a_session_cannot_be_renamed_to_a_name_the_guards_pass_over() {
    let s = common::Sealed::new();
    for name in ["user", "sturnus", "amail", "all"] {
        let r = amail(&s, &["--as", "ga", "rename", name]);
        assert_eq!(r.code, Some(1), "{name}: {}", r.out);
        assert!(
            r.err
                .contains(&format!("amail: {name} is not a name a session can take")),
            "{}",
            r.err
        );
    }
    // (any other name gets as far as the board)
    let r = amail(&s, &["--as", "ga", "rename", "ga2"]);
    assert!(
        r.err.contains("amail: ga is not on the board yet"),
        "{}",
        r.err
    );
    // a name of the wrong shape: how to use it
    let (a41, a42) = ("a".repeat(41), "a".repeat(42));
    for name in ["-x", "a b", "", a42.as_str(), "é"] {
        let r = amail(&s, &["--as", "ga", "rename", name]);
        assert!(
            r.err.contains("usage: amail rename NEW"),
            "{name}: {}",
            r.err
        );
    }
    // the one rule (also that of a session another asks the deck for: `amail session start --name`)
    use sturnus_mail::guard::{NameRefused, name_refused};
    for (name, why) in [
        ("user", Some(NameRefused::Reserved)),
        ("all", Some(NameRefused::Reserved)),
        ("User", None),
        ("ga2", None),
        (a41.as_str(), None),
        (a42.as_str(), Some(NameRefused::Shape)),
        ("-x", Some(NameRefused::Shape)),
        ("", Some(NameRefused::Shape)),
    ] {
        assert_eq!(name_refused(name), why, "{name}");
    }
}
