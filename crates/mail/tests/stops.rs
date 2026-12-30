//! Why a turn ended on an error (`sturnus_mail::stops`, docs/design/briefs/55-stop-reason.md): Claude Code's
//! `StopFailure` through the hook, as the agent runs it (`on_event`), in a mail home of the test's own; Claude Code's
//! notices of its own going on after a usage limit; that these are taken only from a hook under the session's own
//! process (the test's own processes stand in for it: the hook run in this process, whose parent the made-up list of
//! sessions names, or `amail hook` started as a child of it); the deck's words not taken for the person's; the time a
//! limit starts anew as the error's words say it; and what `amail install` gives Claude Code, run as the program in a
//! home of its own with stand-ins first on PATH.

mod common;

use std::sync::{Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_mail::stops::{self, said_reset};
use sturnus_mail::{Fields, Held, Obj, on_event, take};

static ONE: Mutex<()> = Mutex::new(());

/// The environment pointed into a folder of the test's own, for this process (the tests of this file one at a time).
/// The test's Claude Code session is in Claude Code's made-up list of sessions, its process this process's parent:
/// a hook run here runs under it.
struct Home {
    _dir: tempfile::TempDir,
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
        let h = Home {
            _dir: dir,
            _one: one,
        };
        h.listed(i64::from(std::os::unix::process::parent_id()));
        h
    }

    fn p(&self, x: &str) -> std::path::PathBuf {
        self._dir.path().join(x)
    }

    /// The test's session in Claude Code's list of its sessions, its process PID.
    fn listed(&self, pid: i64) {
        for f in std::fs::read_dir(self.p("sessions")).unwrap().flatten() {
            std::fs::remove_file(f.path()).unwrap();
        }
        std::fs::write(
            self.p(&format!("sessions/{pid}.json")),
            json!({"pid": pid, "sessionId": SID, "name": me(), "status": "idle", "kind": "interactive", "entrypoint": "cli"})
                .to_string(),
        )
        .unwrap();
    }
}

const SID: &str = "abcdef12-0000-4000-8000-000000000001";

/// The name the board gives the test's Claude Code session.
fn me() -> String {
    sturnus_mail::default_name("claude", SID)
}

/// A hook of the test's Claude Code session: EVENT with the fields of MORE.
fn hook(event: &str, more: Value) -> Option<Value> {
    let mut p = more.as_object().cloned().unwrap_or_default();
    p.insert("session_id".into(), json!(SID));
    p.insert("hook_event_name".into(), json!(event));
    p.insert("cwd".into(), json!("/made/up/repo"));
    on_event("claude", sturnus_mail::event_of(event), &p).unwrap()
}

fn entry() -> Obj {
    sturnus_mail::get_obj(&sturnus_mail::board_file(&me()).unwrap()).unwrap_or_default()
}

fn stop() -> Obj {
    entry()
        .get("stop")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

#[test]
fn each_error_of_stop_failure_is_one_of_our_kinds_and_the_turn_ends_with_nothing_handed_over() {
    let _h = Home::new();
    for (error, kind) in [
        ("rate_limit", "limit"),
        ("authentication_failed", "login"),
        ("oauth_org_not_allowed", "login"),
        ("account_on_hold", "login"),
        ("billing_error", "login"),
        ("cloud_credential_error", "login"),
        ("invalid_request", "refused"),
        ("model_not_found", "model"),
        ("server_error", "service"),
        ("max_output_tokens", "cut"),
        ("unknown", "unknown"),
        ("a_word_not_known_yet", "unknown"),
    ] {
        hook("SessionStart", json!({"source": "startup"}));
        hook("UserPromptSubmit", json!({"prompt": "fix the build"}));
        assert_eq!(entry().s("state"), Some("working"));
        // (mail for it that waits for its next turn)
        sturnus_mail::send("user", &me(), &format!("note for {error}"), None, false).unwrap();
        let out = hook(
            "StopFailure",
            json!({"error": error, "error_details": "429 Too Many Requests",
                   "last_assistant_message": "API Error:\n  Rate limit   reached"}),
        );
        // (its output is ignored, and nothing is handed over: no turn is started by it)
        assert_eq!(out, None, "{error}");
        let e = entry();
        assert_eq!(e.s("state"), Some("idle"), "{error}");
        assert!(e.f("turn_end").is_some_and(|t| t > 0.0), "{error}");
        let s = stop();
        assert_eq!(
            (s.s("kind"), s.s("word"), s.s("text"), s.s("details")),
            (
                Some(kind),
                Some(error),
                Some("API Error: Rate limit reached"),
                Some("429 Too Many Requests")
            ),
            "{error}"
        );
        assert!(s.f("at").is_some_and(|t| t > 0.0));
        let unread = take(&me(), true, false, None, Held::Hand).unwrap();
        assert_eq!(unread.len(), 1, "the mail waits: {error}");
        take(&me(), false, false, None, Held::Hand).unwrap();
    }
}

#[test]
fn a_new_turn_or_a_turn_s_end_takes_the_stop_away() {
    let _h = Home::new();
    for (event, more, state) in [
        ("UserPromptSubmit", json!({"prompt": "go on"}), "working"),
        ("PreToolUse", json!({"tool_name": "Bash"}), "working"),
        ("PostToolUse", json!({"tool_name": "Bash"}), "working"),
        ("Stop", json!({"last_assistant_message": "done"}), "idle"),
        ("SessionStart", json!({"source": "resume"}), "idle"),
    ] {
        hook("UserPromptSubmit", json!({"prompt": "fix it"}));
        hook("StopFailure", json!({"error": "server_error"}));
        assert_eq!(stop().s("kind"), Some("service"));
        hook(event, more);
        let e = entry();
        assert!(!e.contains_key("stop"), "{event}: {e:?}");
        assert_eq!(e.s("state"), Some(state), "{event}");
    }
    // (the end of the session keeps it: there is no turn after it)
    hook("StopFailure", json!({"error": "rate_limit"}));
    hook("SessionEnd", json!({}));
    assert_eq!(
        (entry().s("state"), stop().s("kind")),
        (Some("ended"), Some("limit"))
    );
}

#[test]
fn a_stop_failure_with_fields_missing_or_of_another_type_is_still_told() {
    let _h = Home::new();
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    hook(
        "StopFailure",
        json!({"error": 5, "error_details": {"status": 529}, "last_assistant_message": ["x"]}),
    );
    let s = stop();
    assert_eq!(
        (s.s("kind"), s.s("word"), s.s("details"), s.s("text")),
        (
            Some("unknown"),
            Some(""),
            Some("{\"status\":529}"),
            Some("[\"x\"]")
        )
    );
    assert_eq!(entry().s("state"), Some("idle"));
    // (nothing at all said of it)
    hook("UserPromptSubmit", json!({"prompt": "again"}));
    hook("StopFailure", json!({}));
    assert_eq!(
        (stop().s("kind"), stop().s("text")),
        (Some("unknown"), Some(""))
    );
    // (a long text is cut to a line)
    hook(
        "StopFailure",
        json!({"error": "rate_limit", "last_assistant_message": format!("API Error: {}", "x\n".repeat(400))}),
    );
    assert_eq!(
        stop().s("text").map(|t| t.chars().count()),
        Some(stops::TEXT_MOST)
    );
    // (no session named: nothing is written)
    let p = json!({"hook_event_name": "StopFailure", "error": "rate_limit"});
    assert_eq!(
        on_event(
            "claude",
            sturnus_mail::event_of("StopFailure"),
            p.as_object().unwrap()
        )
        .unwrap(),
        None
    );
}

#[test]
fn claude_code_s_notices_of_its_own_going_on_are_kept_with_the_stop() {
    let _h = Home::new();
    for (kind, word) in [
        ("quota_auto_resume_fired", "fired"),
        ("quota_auto_resume_stale", "stale"),
        ("quota_auto_resume_disabled", "disabled"),
    ] {
        hook("UserPromptSubmit", json!({"prompt": "fix it"}));
        hook(
            "StopFailure",
            json!({"error": "rate_limit", "last_assistant_message": "API Error: Rate limit reached"}),
        );
        let out = hook(
            "Notification",
            json!({"notification_type": kind, "message": "Claude will continue after the reset"}),
        );
        assert_eq!(out, None);
        let s = stop();
        assert_eq!(
            (s.s("kind"), s.s("agent"), s.s("text")),
            (
                Some("limit"),
                Some(word),
                Some("API Error: Rate limit reached")
            ),
            "{kind}"
        );
        assert!(s.f("agent_at").is_some());
        assert_eq!(entry().s("state"), Some("idle"), "{kind}");
    }
    // (a notice with no stop known: a usage limit paused it, the notice says)
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    hook(
        "Notification",
        json!({"notification_type": "quota_auto_resume_stale"}),
    );
    assert_eq!(
        (stop().s("kind"), stop().s("agent")),
        (Some("limit"), Some("stale"))
    );
    // (what Notification meant before is as it was: waiting for input is no prompt, a permission is. Nor is it
    // something the session did: when it last did something stays)
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    let at = entry().f("at");
    std::thread::sleep(std::time::Duration::from_millis(5));
    hook(
        "Notification",
        json!({"message": "Claude is waiting for your input", "notification_type": "idle_prompt"}),
    );
    assert_eq!(entry().s("state"), Some("working"));
    assert!(at.is_some() && entry().f("at") == at);
    hook(
        "Notification",
        json!({"message": "Claude needs your permission to use Bash"}),
    );
    assert_eq!(entry().s("state"), Some("waiting"));
}

/// The board's entry of the test's session as its file holds it, word for word ('' where there is none).
fn raw_entry() -> String {
    std::fs::read_to_string(sturnus_mail::board_file(&me()).unwrap()).unwrap_or_default()
}

#[test]
fn a_stop_is_taken_only_from_a_hook_under_the_session_s_own_process() {
    let h = Home::new();
    hook("SessionStart", json!({"source": "startup"}));
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    let before = raw_entry();
    // (the list names a process this one does not run under: a stand-in that only waits, ended by its own number)
    let mut other = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    h.listed(i64::from(other.id()));
    for (event, more) in [
        ("StopFailure", json!({"error": "rate_limit"})),
        (
            "Notification",
            json!({"notification_type": "quota_auto_resume_stale", "message": "x"}),
        ),
        (
            "Notification",
            json!({"notification_type": "quota_auto_resume_fired"}),
        ),
    ] {
        assert_eq!(hook(event, more), None);
        assert_eq!(raw_entry(), before, "{event}: nothing on the board");
    }
    // (none listed for it at all: the same)
    for f in std::fs::read_dir(h.p("sessions")).unwrap().flatten() {
        std::fs::remove_file(f.path()).unwrap();
    }
    hook("StopFailure", json!({"error": "rate_limit"}));
    assert_eq!(raw_entry(), before);
    other.kill().unwrap();
    other.wait().unwrap();
    // (every other event is as before)
    hook("PreToolUse", json!({"tool_name": "Bash"}));
    assert_eq!(entry().s("tool"), Some("Bash"));
    // (listed under its own process again: taken)
    h.listed(i64::from(std::os::unix::process::parent_id()));
    hook("StopFailure", json!({"error": "rate_limit"}));
    assert_eq!(stop().s("kind"), Some("limit"));
}

#[test]
fn a_stop_from_amail_hook_started_by_the_session_s_process_is_taken() {
    // (the test's process stands for the session: `amail hook claude` as a child of it is under it; the same with
    // the list naming another process is not)
    let s = common::Sealed::new();
    let mut other = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let name = sturnus_mail::default_name("claude", SID);
    let board = s.path().join(format!("mail/board/{name}.json"));
    let run = |pid: u32, event: &str, more: Value| {
        for f in std::fs::read_dir(s.path().join("sessions"))
            .unwrap()
            .flatten()
        {
            std::fs::remove_file(f.path()).unwrap();
        }
        std::fs::write(
            s.path().join(format!("sessions/{pid}.json")),
            json!({"pid": pid, "sessionId": SID, "name": name, "status": "idle", "kind": "interactive", "entrypoint": "cli"})
                .to_string(),
        )
        .unwrap();
        let mut p = more.as_object().cloned().unwrap_or_default();
        p.insert("session_id".into(), json!(SID));
        p.insert("hook_event_name".into(), json!(event));
        p.insert("cwd".into(), json!("/made/up/repo"));
        let mut c = s
            .command(env!("CARGO_BIN_EXE_amail"))
            .args(["hook", "claude"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        c.stdin
            .take()
            .unwrap()
            .write_all(Value::Object(p).to_string().as_bytes())
            .unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let stop_of = || -> Option<Value> {
        serde_json::from_str::<Value>(&std::fs::read_to_string(&board).ok()?)
            .ok()?
            .get("stop")
            .cloned()
    };
    run(
        std::process::id(),
        "UserPromptSubmit",
        json!({"prompt": "fix it"}),
    );
    run(other.id(), "StopFailure", json!({"error": "rate_limit"}));
    assert_eq!(stop_of(), None, "from a process the session did not start");
    run(
        std::process::id(),
        "StopFailure",
        json!({"error": "rate_limit"}),
    );
    assert_eq!(stop_of().unwrap()["kind"], "limit");
    run(
        other.id(),
        "Notification",
        json!({"notification_type": "quota_auto_resume_disabled"}),
    );
    assert!(stop_of().unwrap().get("agent").is_none());
    run(
        std::process::id(),
        "Notification",
        json!({"notification_type": "quota_auto_resume_disabled"}),
    );
    assert_eq!(stop_of().unwrap()["agent"], "disabled");
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn stop_failure_is_claude_code_s_only_and_an_error_answers_no_question() {
    let _h = Home::new();
    // (a Codex thread at an approval prompt: a StopFailure said for it changes nothing, the prompt stands)
    let tid = "019b0000-0000-7000-8000-00000000abcd";
    let codex = |event: &str, more: Value| {
        let mut p = more.as_object().cloned().unwrap_or_default();
        p.insert("session_id".into(), json!(tid));
        p.insert("hook_event_name".into(), json!(event));
        p.insert("cwd".into(), json!("/made/up/repo"));
        on_event("codex", sturnus_mail::event_of(event), &p).unwrap();
    };
    codex("SessionStart", json!({"source": "startup"}));
    codex("UserPromptSubmit", json!({"prompt": "clean the build"}));
    codex(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "rm -rf build"}}),
    );
    let name = sturnus_mail::default_name("codex", tid);
    let file = sturnus_mail::board_file(&name).unwrap();
    let before = std::fs::read_to_string(&file).unwrap();
    codex(
        "StopFailure",
        json!({"error": "rate_limit", "last_assistant_message": "usage limit reached|1765400000"}),
    );
    codex(
        "Notification",
        json!({"notification_type": "quota_auto_resume_stale"}),
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    let e = sturnus_mail::get_obj(&file).unwrap();
    assert_eq!(e.s("state"), Some("waiting"));
    assert!(e.t("asking") && e.t("waiting_for"));
    // (Claude Code at a permission prompt, its own StopFailure: the stop is kept, and the prompt with what it asks)
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    hook(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "make"}}),
    );
    let asked = entry();
    assert_eq!(asked.s("state"), Some("waiting"));
    hook("StopFailure", json!({"error": "rate_limit"}));
    let e = entry();
    assert_eq!(stop().s("kind"), Some("limit"));
    assert_eq!(
        (e.s("state"), e.get("asking"), e.get("waiting_for")),
        (
            Some("waiting"),
            asked.get("asking"),
            asked.get("waiting_for")
        )
    );
}

#[test]
fn a_stop_is_not_written_into_another_session_s_entry_of_the_same_name() {
    let _h = Home::new();
    // (an entry under the name `lead` is another session's: this one's hook runs with that name given)
    std::fs::create_dir_all(
        sturnus_mail::path(&["board", "x"])
            .unwrap()
            .parent()
            .unwrap(),
    )
    .unwrap();
    let lead = sturnus_mail::board_file("lead").unwrap();
    std::fs::write(
        &lead,
        json!({"name": "lead", "kind": "claude", "session": "another-session", "state": "working"})
            .to_string(),
    )
    .unwrap();
    let before = std::fs::read_to_string(&lead).unwrap();
    // SAFETY: the tests of this file run one at a time (ONE); taken away again below.
    unsafe { std::env::set_var("AMAIL_NAME", "lead") };
    hook("StopFailure", json!({"error": "rate_limit"}));
    unsafe { std::env::remove_var("AMAIL_NAME") };
    assert_eq!(std::fs::read_to_string(&lead).unwrap(), before);
}

#[test]
fn the_deck_s_words_to_go_on_are_not_the_person_speaking() {
    let _h = Home::new();
    hook("SessionStart", json!({"source": "startup"}));
    hook("UserPromptSubmit", json!({"prompt": "fix it"}));
    hook("StopFailure", json!({"error": "rate_limit"}));
    let before = entry().f("person_at").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let now = sturnus_mail::now();
    stops::deck_typing(&me(), "continue", now).unwrap();
    hook("UserPromptSubmit", json!({"prompt": " continue "}));
    assert_eq!(entry().f("person_at"), Some(before), "the deck's words");
    assert!(!entry().contains_key("stop"), "a new turn all the same");
    // (noted once: the same words typed by the person after are theirs)
    hook("UserPromptSubmit", json!({"prompt": "continue"}));
    assert!(entry().f("person_at").unwrap() > before);
    // (other words than the deck noted are the person's)
    let before = entry().f("person_at").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    stops::deck_typing(&me(), "continue", sturnus_mail::now()).unwrap();
    hook("UserPromptSubmit", json!({"prompt": "no, stop that"}));
    assert!(entry().f("person_at").unwrap() > before);
    // (no words are noted, and a note of none, made by hand, takes no prompt for the deck's)
    assert!(stops::deck_typing(&me(), " ", sturnus_mail::now()).is_err());
    let typed = sturnus_mail::path(&["stops", "typed"]).unwrap();
    std::fs::create_dir_all(&typed).unwrap();
    std::fs::write(typed.join(sturnus_mail::guard::key(&me())), "").unwrap();
    let before = entry().f("person_at").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    hook(
        "UserPromptSubmit",
        json!({"prompt": "Continue from where you left off."}),
    );
    assert!(entry().f("person_at").unwrap() > before);
    // (taken back after words that did not go in)
    stops::deck_typing(&me(), "continue", sturnus_mail::now()).unwrap();
    stops::deck_untyping(&me());
    assert!(!stops::deck_typed(&me(), "continue", sturnus_mail::now()));
    let before = entry().f("person_at").unwrap();
    // (noted long ago: the person's)
    stops::deck_typing(
        &me(),
        "continue",
        sturnus_mail::now() - 2.0 * stops::TYPED_FOR,
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    hook("UserPromptSubmit", json!({"prompt": "continue"}));
    assert!(entry().f("person_at").unwrap() > before);
    assert!(!stops::deck_typed(&me(), "continue", sturnus_mail::now()));
}

#[test]
fn the_time_a_limit_starts_anew_is_read_from_the_error_s_words() {
    let at = 1_765_400_000.0;
    assert_eq!(
        said_reset("Claude AI usage limit reached|1765432100", at),
        Some(1_765_432_100.0)
    );
    assert_eq!(
        said_reset(
            "You've hit your usage limit. Try again in 2 hours 5 minutes.",
            at
        ),
        Some(at + 7500.0)
    );
    assert_eq!(
        said_reset("try again in 3 days, 4 hours and 10 mins", at),
        Some(at + 3.0 * 86400.0 + 4.0 * 3600.0 + 600.0)
    );
    assert_eq!(said_reset("try again in 30s", at), Some(at + 30.0));
    // (a time of day, by this machine's clock: the first such time after the error)
    let day = sturnus_base::py::localtime(at);
    for (text, hour, min) in [
        ("5-hour limit reached · resets 3pm", 15, 0),
        ("You've hit your limit · resets 3:45 PM (somewhere)", 15, 45),
        ("Try again at 15:45.", 15, 45),
        ("resets at 12am", 0, 0),
    ] {
        let t = said_reset(text, at).unwrap_or_else(|| panic!("{text}"));
        let got = sturnus_base::py::localtime(t);
        assert_eq!((got.hour, got.min), (hour, min), "{text}");
        assert!(t > at - 60.0 && t < at + 86400.0, "{text}");
        assert!(got.yday == day.yday || t > at, "{text}");
    }
    for text in [
        "API Error: Rate limit reached",
        "resets 25:00",
        "resets 13pm",
        "",
    ] {
        assert_eq!(said_reset(text, at), None, "{text}");
    }
    let s: Obj = json!({"at": at, "text": "API Error", "details": "try again in 10 minutes"})
        .as_object()
        .unwrap()
        .clone();
    assert_eq!(stops::stop_reset(&s), Some(at + 600.0));
}

#[test]
fn a_time_to_start_anew_is_believed_only_where_it_can_be_one() {
    // (said at 2025-12-10 20:53:20 UTC: not more than a day before, nor more than eight days after)
    let at = 1_765_400_000.0;
    for (text, got) in [
        ("usage limit reached|9999999999", None),
        ("usage limit reached|1765300000", None),
        ("usage limit reached|1765390000", Some(1_765_390_000.0)),
        ("usage limit reached|1766000000", Some(1_766_000_000.0)),
        ("usage limit reached|1766200000", None),
        ("try again in 10 days", None),
        ("try again in 7 days", Some(at + 7.0 * 86400.0)),
        ("resets Dec 25, 3pm (UTC)", None),
    ] {
        assert_eq!(said_reset(text, at), got, "{text}");
    }
    assert!(stops::believable(at + stops::RESET_AHEAD, at));
    assert!(!stops::believable(at - stops::RESET_BEHIND - 1.0, at));
    assert!(!stops::believable(f64::NAN, at));
}

#[test]
fn a_zone_the_words_name_is_used_and_a_day_with_no_time_is_none() {
    let at = 1_765_400_000.0;
    let utc = |d: i64, h: i64, m: i64| {
        (sturnus_mail::zone::days_from_civil(2025, 12, d) * 86400 + h * 3600 + m * 60) as f64
    };
    for (text, got) in [
        // (the first such time after the error, by the zone's clock)
        (
            "5-hour limit reached · resets 3pm (UTC)",
            Some(utc(11, 15, 0)),
        ),
        ("resets 3pm UTC+8", Some(utc(11, 7, 0))),
        ("resets at 15:45 GMT-05:30", Some(utc(10, 21, 15))),
        ("resets 9pm PST", Some(utc(11, 5, 0))),
        // (a day and a time)
        (
            "Try again at Dec 12th, 2025 4:10 PM (UTC).",
            Some(utc(12, 16, 10)),
        ),
        ("resets 2025-12-12 09:00 (UTC)", Some(utc(12, 9, 0))),
        ("resets 12 Dec, 9am UTC", Some(utc(12, 9, 0))),
        // (a day and no time of it; a zone not known here)
        ("resets Dec 12", None),
        ("resets 12 Dec", None),
        ("resets 2025-12-12", None),
        ("resets 3pm (Nowhere/Never)", None),
        ("resets 3pm XYZ", None),
        // (a bare number is no time)
        ("resets 15", None),
    ] {
        assert_eq!(said_reset(text, at), got, "{text}");
    }
    // (a zone of the system's files, where it has them)
    if sturnus_mail::zone::named("America/New_York").is_some() {
        for (text, got) in [
            ("resets Dec 12 at 9am (America/New_York)", utc(12, 14, 0)),
            (
                "You've hit your limit · resets 5pm (America/New_York)",
                utc(10, 22, 0),
            ),
            ("resets 5pm ET", utc(10, 22, 0)),
        ] {
            assert_eq!(said_reset(text, at), Some(got), "{text}");
        }
    } else {
        eprintln!("no time zone files here: zones by name not looked at");
    }
}

#[test]
fn an_iso_time_is_read_whole_its_day_kept_and_z_utc() {
    // (said at 2026-12-11 14:40 UTC; the moment four days on, at 09:00 UTC)
    let at = 1_797_000_000.0;
    let utc = |d: i64, h: i64, m: i64, s: i64| {
        (sturnus_mail::zone::days_from_civil(2026, 12, d) * 86400 + h * 3600 + m * 60 + s) as f64
    };
    for (text, got) in [
        ("resets 2026-12-15T09:00:00Z", Some(utc(15, 9, 0, 0))),
        ("resets 2026-12-15T09:00Z", Some(utc(15, 9, 0, 0))),
        (
            "try again at 2026-12-15T09:00:30.250Z.",
            Some(utc(15, 9, 0, 30)),
        ),
        ("resets 2026-12-15T17:00:00+08:00", Some(utc(15, 9, 0, 0))),
        ("resets 2026-12-15T17:00+0800", Some(utc(15, 9, 0, 0))),
        ("resets 2026-12-15T03:30:00-05:30", Some(utc(15, 9, 0, 0))),
        ("resets 2026-12-12 09:00 (UTC)", Some(utc(12, 9, 0, 0))),
        // (an offset past any zone's, a time that is none, a day too far: no time)
        ("resets 2026-12-15T09:00:00+15:00", None),
        ("resets 2026-12-15T24:00:00Z", None),
        ("resets 2027-12-15T09:00:00Z", None),
    ] {
        assert_eq!(said_reset(text, at), got, "{text}");
    }
    // (with no zone: that day and time by this machine's clock)
    let t = said_reset("resets 2026-12-15T09:00:00", at).unwrap();
    let tm = sturnus_base::py::localtime(t);
    assert_eq!(
        (tm.year, tm.mon, tm.mday, tm.hour, tm.min),
        (2026, 12, 15, 9, 0)
    );
}

#[test]
fn odd_words_and_odd_times_are_no_time_and_never_a_fault() {
    let texts = [
        "usage limit reached|9999999999",
        "resets 3pm (America/Los_Angeles)",
        "resets Dec 31, 9999 3pm",
        "resets 2026-02-30 25:99",
        "try again in 99999 days",
        "try again in 9999 hours 9999 minutes",
        "resets 12am",
        "resets 3pm UTC+14:59",
        "resets 3pm GMT-99",
        "resets 3pm (Etc/../../../etc/passwd)",
        "resets 3pm (/etc/passwd)",
        "resets 9999-12-31T23:59:59Z",
        "resets 0000-01-01T00:00:00-14:00",
    ];
    let mut faults = Vec::new();
    for at in [
        1.0e300,
        -1.0e300,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        1_797_000_000.0,
    ] {
        for t in texts {
            match std::panic::catch_unwind(|| said_reset(t, at)) {
                Err(_) => faults.push(format!("{at:e} {t}")),
                // (a time of the error that is none is read against nothing)
                Ok(got) if !at.is_finite() || at.abs() > 1e12 => {
                    assert_eq!(got, None, "{at:e} {t}");
                }
                Ok(got) => {
                    assert!(got.is_none_or(|g| stops::believable(g, at)), "{at:e} {t}");
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// A time zone file as RFC 8536 writes one (version 2: no changes, one offset, four bytes of names), its last line
/// saying FOOTER.
fn zone_file(footer: &str) -> Vec<u8> {
    let head = || {
        let mut h = b"TZif2".to_vec();
        h.extend([0u8; 15]);
        for n in [0u32, 0, 0, 0, 1, 4] {
            h.extend(n.to_be_bytes());
        }
        h
    };
    let body = {
        let mut b = vec![0u8, 0, 0, 0, 0, 0];
        b.extend(b"UTC\0");
        b
    };
    let mut d = head();
    d.extend(&body);
    d.extend(head());
    d.extend(&body);
    d.extend(format!("\n{footer}\n").as_bytes());
    d
}

#[test]
fn a_zone_file_whose_rule_says_an_offset_past_any_zone_s_is_no_zone() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Odd")).unwrap();
    std::fs::write(d.path().join("Odd/Big"), zone_file("AAA99999999999999999")).unwrap();
    std::fs::write(d.path().join("Odd/Ok"), zone_file("AAA-2")).unwrap();
    // SAFETY: the tests of this file that touch the environment hold ONE.
    unsafe { std::env::set_var("TZDIR", d.path()) };
    let ok = sturnus_mail::zone::named("Odd/Ok");
    let big = std::panic::catch_unwind(|| sturnus_mail::zone::named("Odd/Big"));
    let said = std::panic::catch_unwind(|| said_reset("resets 3pm (Odd/Big)", 1_797_000_000.0));
    let fine = said_reset("resets 3pm (Odd/Ok)", 1_797_000_000.0);
    // SAFETY: as above.
    unsafe { std::env::remove_var("TZDIR") };
    assert!(ok.is_some());
    assert!(matches!(big, Ok(None)), "{big:?}");
    assert!(matches!(said, Ok(None)), "{said:?}");
    // (the zone read: 15:00 at two hours east of UTC is 13:00 UTC, the first after the error)
    let t = fine.unwrap();
    assert_eq!(t.rem_euclid(86400.0), 13.0 * 3600.0);
}

#[test]
fn codex_s_error_is_one_of_our_kinds_whatever_its_shape() {
    let of = |v: Value| stops::of_codex(v.as_object().unwrap(), 5.0);
    for (info, kind, word) in [
        (
            json!("usage_limit_exceeded"),
            "limit",
            "usage_limit_exceeded",
        ),
        (json!("rate_limit_exceeded"), "limit", "rate_limit_exceeded"),
        (json!("server_overloaded"), "service", "server_overloaded"),
        (
            json!("internal_server_error"),
            "service",
            "internal_server_error",
        ),
        (json!("unauthorized"), "login", "unauthorized"),
        (
            json!("context_window_exceeded"),
            "refused",
            "context_window_exceeded",
        ),
        (json!("model_not_found"), "model", "model_not_found"),
        (json!("other"), "unknown", "other"),
        (
            json!({"response_stream_disconnected": {"http_status_code": 500}}),
            "service",
            "response_stream_disconnected",
        ),
        (json!({"a": 1, "b": 2}), "unknown", ""),
        (json!(7), "unknown", ""),
        (Value::Null, "unknown", ""),
    ] {
        let s = of(
            json!({"type": "error", "message": "You've hit your usage limit.", "codex_error_info": info}),
        );
        assert_eq!(
            (s["kind"].as_str(), s["word"].as_str(), s["at"].as_f64()),
            (Some(kind), Some(word), Some(5.0)),
            "{info}"
        );
    }
    let s = of(
        json!({"type": "error", "message": 3, "codex_error_info": {"response_stream_disconnected": {"http_status_code": 500}}}),
    );
    assert_eq!(
        (s["text"].as_str(), s["details"].as_str()),
        (Some("3"), Some("{\"http_status_code\":500}"))
    );
}

// ---------- installing ----------

/// `amail install` in a home of its own, where Claude Code is (its folder), with what is given to know its version:
/// a word its status line noted (NOTED), a stand-in that says one when asked (SAYS).
fn install(noted: Option<&str>, says: Option<&str>) -> (common::Sealed, Value) {
    install_over(noted, says, None)
}

/// `install`, over the settings BEFORE where there are some.
fn install_over(
    noted: Option<&str>,
    says: Option<&str>,
    before: Option<Value>,
) -> (common::Sealed, Value) {
    let s = common::Sealed::new();
    std::fs::create_dir_all(s.path().join("home/.claude")).unwrap();
    if let Some(b) = before {
        std::fs::write(s.path().join("home/.claude/settings.json"), b.to_string()).unwrap();
    }
    if let Some(v) = noted {
        let d = s.path().join("mail/limits");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("claude-default.json"),
            json!({"at": 1, "config": "", "version": v, "windows": {}}).to_string(),
        )
        .unwrap();
    }
    if let Some(v) = says {
        let f = s.path().join("standin/claude");
        std::fs::write(
            &f,
            format!("#!/bin/sh\n[ \"$1\" = --version ] && [ \"$AMAIL_SKIP\" = 1 ] && {{ echo \"{v} (Claude Code)\"; exit 0; }}\nexit 1\n"),
        )
        .unwrap();
    }
    let run = || {
        let out = s
            .command(env!("CARGO_BIN_EXE_amail"))
            .arg("install")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run();
    let got: Value = serde_json::from_str(
        &std::fs::read_to_string(s.path().join("home/.claude/settings.json")).unwrap(),
    )
    .unwrap();
    (s, got)
}

fn ours(settings: &Value, ev: &str) -> usize {
    settings["hooks"][ev]
        .as_array()
        .map(|gs| {
            gs.iter()
                .filter(|g| {
                    g["hooks"][0]["command"]
                        .as_str()
                        .is_some_and(|c| c.ends_with("amail hook claude"))
                })
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn stop_failure_is_given_once_to_a_claude_code_known_to_have_it() {
    // (not known: as before, the eight)
    let (_s, got) = install(None, None);
    assert_eq!(ours(&got, "Stop"), 1);
    assert!(got["hooks"].get("StopFailure").is_none(), "{got}");
    // (one older than the first that has it)
    let (_s, got) = install(Some("2.1.77"), None);
    assert!(got["hooks"].get("StopFailure").is_none());
    // (the first that has it; and one that has it and does not yet go on by itself after a limit)
    let (_s, got) = install(Some("2.1.78"), None);
    assert_eq!(ours(&got, "StopFailure"), 1);
    let (_s, got) = install(Some("2.1.233"), None);
    assert_eq!(ours(&got, "StopFailure"), 1);
    // (its status line said a version that has it: once, with no matcher; and so when installed again)
    let (s, got) = install(Some("2.1.300"), None);
    assert_eq!(ours(&got, "StopFailure"), 1);
    assert!(got["hooks"]["StopFailure"][0].get("matcher").is_none());
    assert_eq!(ours(&got, "Notification"), 1);
    let out = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .arg("install")
        .output()
        .unwrap();
    assert!(out.status.success());
    let again: Value = serde_json::from_str(
        &std::fs::read_to_string(s.path().join("home/.claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(again, got);
    // (taken out with the others)
    let out = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .arg("uninstall")
        .output()
        .unwrap();
    assert!(out.status.success());
    let gone: Value = serde_json::from_str(
        &std::fs::read_to_string(s.path().join("home/.claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert!(gone["hooks"].get("StopFailure").is_none(), "{gone}");
    // (no status line heard yet: the program says its version when asked)
    let (_s, got) = install(None, Some("2.1.240"));
    assert_eq!(ours(&got, "StopFailure"), 1);
    let (_s, got) = install(None, Some("2.0.9"));
    assert!(got["hooks"].get("StopFailure").is_none());
    // (the status line noted a newer one, the program on the PATH is older: the older decides)
    let (_s, got) = install(Some("2.1.300"), Some("2.1.50"));
    assert!(got["hooks"].get("StopFailure").is_none());
}

#[test]
fn an_install_for_a_known_older_claude_code_takes_the_hook_out() {
    // (the hook given while a newer one was here; the one here now is known to be older, or is not known)
    let hook = json!([{"hooks": [{"type": "command", "command": "/made/up/bin/amail hook claude", "timeout": 10}]}]);
    let theirs =
        json!({"hooks": [{"type": "command", "command": "/their/own/check", "timeout": 5}]});
    let before = json!({"hooks": {"StopFailure": hook}});
    let (_s, got) = install_over(Some("2.1.77"), None, Some(before.clone()));
    assert!(got["hooks"].get("StopFailure").is_none(), "{got}");
    assert_eq!(ours(&got, "Stop"), 1);
    let (_s, got) = install_over(None, Some("2.0.9"), Some(before.clone()));
    assert!(got["hooks"].get("StopFailure").is_none(), "{got}");
    // (a group of the person's own in it stays)
    let mut both = before.clone();
    both["hooks"]["StopFailure"]
        .as_array_mut()
        .unwrap()
        .push(theirs.clone());
    let (_s, got) = install_over(Some("2.1.50"), None, Some(both));
    assert_eq!(got["hooks"]["StopFailure"], json!([theirs]));
    // (not known: what is there is left)
    let (_s, got) = install_over(None, None, Some(before.clone()));
    assert_eq!(ours(&got, "StopFailure"), 1);
    // (known to have it: once)
    let (_s, got) = install_over(Some("2.1.300"), None, Some(before));
    assert_eq!(ours(&got, "StopFailure"), 1);
}

#[test]
fn the_version_noted_last_is_the_one_looked_at() {
    // (two sign-ins' status lines noted versions: the one noted last counts, older or not)
    let h = Home::new();
    let d = h.p("mail/limits");
    std::fs::create_dir_all(&d).unwrap();
    let note = |file: &str, v: &str, at: f64| {
        std::fs::write(
            d.join(file),
            json!({"at": at, "config": "", "version": v, "windows": {}}).to_string(),
        )
        .unwrap();
    };
    note("claude-a.json", "2.1.300", 100.0);
    note("claude-b.json", "2.1.50", 200.0);
    assert_eq!(stops::claude_noted_version().as_deref(), Some("2.1.50"));
    note("claude-a.json", "2.1.300", 300.0);
    assert_eq!(stops::claude_noted_version().as_deref(), Some("2.1.300"));
    // (a note with no version is passed over)
    note("claude-c.json", "", 400.0);
    assert_eq!(stops::claude_noted_version().as_deref(), Some("2.1.300"));
    assert_eq!(
        stops::older_of(Some("2.1.300".into()), Some("2.1.50 (Claude Code)".into())).as_deref(),
        Some("2.1.50 (Claude Code)")
    );
    assert_eq!(
        stops::older_of(None, Some("2.1.9".into())).as_deref(),
        Some("2.1.9")
    );
}
