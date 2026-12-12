//! A question the person turns down at the terminal, and the turn they begin after it: what the hooks (the real
//! `sturnus_mail::on_event`) and Claude Code's own registry leave as the session's row, read as the deck reads it
//! (`sturnus_mail::rows`). A question turned down gets no end of its own (no PostToolUse, and no Stop after an
//! interruption), and where the session stood at work all the while (no PermissionRequest came with the question),
//! nothing but the new turn says that it is over: the hook ends the open tool call at the person's new prompt. Before
//! that the page read the new turn as waiting on the person until its first tool call, and the push to the phone
//! (`sturnus-push`) went a second into it (its second review, 2026-12-11). And where no new turn of the person's
//! follows but one Claude Code begins by itself, no hook says anything: there the registry's own word since when the
//! session is at work shows that the question is of an earlier stretch (`util::at_menu`; the third review).
//!
//! One test, and not two: it sets the process's environment.

use std::path::Path;

use serde_json::{Map, Value, json};
use sturnus_base::py;

type Obj = Map<String, Value>;

struct Env(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Env {
    fn set(&mut self, k: &'static str, v: &str) {
        self.0.push((k, std::env::var_os(k)));
        unsafe { std::env::set_var(k, v) };
    }
    fn unset(&mut self, k: &'static str) {
        self.0.push((k, std::env::var_os(k)));
        unsafe { std::env::remove_var(k) };
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            unsafe {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

fn world(dir: &Path) -> Env {
    let mut env = Env(vec![]);
    for d in [
        "home", "mail", "cache", "conf", "claude", "state", "tm", "zj",
    ] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let p = |x: &str| dir.join(x).to_string_lossy().into_owned();
    for (k, v) in [
        ("HOME", p("home")),
        ("AMAIL_HOME", p("mail")),
        ("STURNUS_CACHE", p("cache")),
        ("STURNUS_CONF", p("conf/config.json")),
        ("AMAIL_CLAUDE_SESSIONS", p("claude")),
        ("STURNUS_TASKS", p("state/tasks.db")),
        ("STURNUS_SESSIONS", p("state/sessions.db")),
        ("TMUX_TMPDIR", p("tm")),
        ("ZELLIJ_SOCKET_DIR", p("zj")),
        ("STURNUS_DRY", "1".into()),
        ("AMAIL_NAME", "turned-down".into()),
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    ] {
        env.set(k, &v);
    }
    for k in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "ZELLIJ",
        "ZELLIJ_SESSION_NAME",
        "ZELLIJ_PANE_ID",
        "TMUX",
        "TMUX_PANE",
    ] {
        env.unset(k);
    }
    for (k, root) in [
        ("mail", sturnus_base::paths::mail_home()),
        ("claude", sturnus_base::paths::claude_sessions()),
        ("conf", sturnus_base::paths::conf()),
    ] {
        assert!(
            root.starts_with(dir),
            "{k} not the test's: {}",
            root.display()
        );
    }
    env
}

fn event(name: &str, more: Value) {
    let home = std::env::var("HOME").unwrap();
    let mut p: Obj = json!({"session_id": "s-turned-down", "hook_event_name": name, "cwd": home})
        .as_object()
        .unwrap()
        .clone();
    p.extend(more.as_object().unwrap().clone());
    sturnus_mail::on_event("claude", sturnus_mail::event_of(name), &p).unwrap();
}

/// Claude Code's own registry entry for the session (this test's own process stands for it: alive), STATUS since now.
fn registry(dir: &Path, status: &str) {
    let ms = (sturnus_base::now() * 1000.0) as i64;
    let me = std::process::id();
    std::fs::write(
        dir.join(format!("claude/{me}.json")),
        json!({"pid": me, "sessionId": "s-turned-down", "cwd": "/", "name": "turned-down", "status": status,
               "kind": "interactive", "updatedAt": ms, "statusUpdatedAt": ms})
        .to_string(),
    )
    .unwrap();
}

/// The session's row as the deck's collect makes it of the board as read (`sturnus_mail::rows`): the fields the push
/// plugin reads.
fn row() -> Obj {
    let rows = sturnus_mail::rows().unwrap();
    let e = rows["turned-down"].as_object().unwrap().clone();
    let or = |a: Option<&Value>, b: Value| a.filter(|v| py::truthy(v)).cloned().unwrap_or(b);
    let state = or(e.get("state"), json!("idle"));
    let since = or(e.get("since"), or(e.get("at"), json!(0)));
    let mut s: Obj = json!({"id": "claude:s-turned-down", "name": "turned-down", "kind": "claude", "state": state,
        "since": since, "at": e.get("at"), "tool": e.get("tool"), "tool_at": e.get("tool_at"),
        "tool_end": e.get("tool_end")})
    .as_object()
    .unwrap()
    .clone();
    let waits = s["state"] == "waiting";
    s.insert("prompting".into(), json!(waits));
    // (Claude Code's own word and since when, as the deck's collect puts them in the row)
    let reg = sturnus_base::paths::claude_sessions().join(format!("{}.json", std::process::id()));
    if let Ok(t) = std::fs::read_to_string(reg)
        && let Ok(c) = serde_json::from_str::<Value>(&t)
    {
        s.insert("cc_status".into(), c["status"].clone());
        s.insert(
            "cc_since".into(),
            json!(py::num0(&c["statusUpdatedAt"]) / 1000.0),
        );
    }
    s
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(1100));
}

fn question() -> Value {
    json!({"questions": [{"question": "Which?", "options": [{"label": "A"}, {"label": "B"}]}]})
}

#[test]
fn a_question_turned_down_is_over_when_the_person_begins_a_new_turn() {
    use sturnus_deck::util::{at_menu, standing};
    // (with no PermissionRequest for the question, and with one: the board stands at work, or waits)
    for asked_leave in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let _env = world(&dir);
        registry(&dir, "busy");
        event("UserPromptSubmit", json!({"prompt": "first turn"}));
        pause();
        let q = question();
        event(
            "PreToolUse",
            json!({"tool_name": "AskUserQuestion", "tool_input": q, "tool_use_id": "toolu_q"}),
        );
        if asked_leave {
            event(
                "PermissionRequest",
                json!({"tool_name": "AskUserQuestion", "tool_input": q}),
            );
        }
        registry(&dir, "waiting");
        let r = row();
        assert!(at_menu(&r) && standing(&r).0 == "waiting", "{r:?}");
        pause();
        // (turned down at the terminal: Claude Code says idle, and no hook runs)
        registry(&dir, "idle");
        let r = row();
        assert!(standing(&r).0 != "waiting", "{asked_leave}: {r:?}");
        pause();
        // (the person begins a new turn)
        registry(&dir, "busy");
        event("UserPromptSubmit", json!({"prompt": "second turn"}));
        let r = row();
        assert_eq!(r["state"], json!("working"), "{asked_leave}: {r:?}");
        let num = |k: &str| py::num0(r.get(k).unwrap_or(&Value::Null));
        assert!(
            num("tool_end") >= num("tool_at") && num("tool_at") > 0.0,
            "{asked_leave}: the question is still open: {r:?}"
        );
        assert!(
            !at_menu(&r) && standing(&r).0 != "waiting",
            "{asked_leave}: the new turn reads as waiting on the person: {r:?}"
        );
        // (and a question of the new turn is one again)
        pause();
        event(
            "PreToolUse",
            json!({"tool_name": "AskUserQuestion", "tool_input": q, "tool_use_id": "toolu_q2"}),
        );
        let r = row();
        assert!(at_menu(&r) && standing(&r).0 == "waiting", "{r:?}");
    }
    // (The same question turned down, and then no word of the person's: later Claude Code begins a turn by itself, a
    // command it left running has ended or a wake-up it set has come. No hook runs: only its registry says that it is
    // at work, and since when. The row must not read as waiting on the person through that turn. Third review.)
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let _env = world(&dir);
    let q = question();
    registry(&dir, "busy");
    event("UserPromptSubmit", json!({"prompt": "first turn"}));
    pause();
    event(
        "PreToolUse",
        json!({"tool_name": "AskUserQuestion", "tool_input": q, "tool_use_id": "toolu_q"}),
    );
    let r = row();
    assert!(at_menu(&r) && standing(&r).0 == "waiting", "{r:?}");
    registry(&dir, "idle");
    let r = row();
    assert!(standing(&r).0 != "waiting", "{r:?}");
    // (longer than `SAME_STRETCH`)
    std::thread::sleep(std::time::Duration::from_secs_f64(
        sturnus_deck::util::SAME_STRETCH + 0.3,
    ));
    registry(&dir, "busy");
    let r = row();
    assert_eq!(r["state"], json!("working"), "{r:?}");
    let num = |k: &str| py::num0(r.get(k).unwrap_or(&Value::Null));
    assert!(
        num("tool_at") > num("tool_end"),
        "nothing ended the question: {r:?}"
    );
    assert!(
        !at_menu(&r) && standing(&r).0 != "waiting",
        "a turn Claude Code began by itself reads as waiting on the person: {r:?}"
    );
    // (and a question of that turn is one)
    pause();
    event(
        "PreToolUse",
        json!({"tool_name": "AskUserQuestion", "tool_input": q, "tool_use_id": "toolu_q3"}),
    );
    let r = row();
    assert!(at_menu(&r) && standing(&r).0 == "waiting", "{r:?}");
}
