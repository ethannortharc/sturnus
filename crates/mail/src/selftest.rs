//! `amail selftest`: the Python's asserts, one for one, in the same order, on a mailbox and a task store of their own in
//! a temporary folder. It changes this process's environment (the mailbox, the task store, AMAIL_NAME) and the
//! process chain the hooks see, as the Python's did: run it only in a process of its own, with one thread.

use crate::channels::{ALL_MAX, PLAIN};
use crate::*;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;

macro_rules! check {
    ($c:expr) => {
        if !$c {
            anyhow::bail!("selftest: line {}: {}", line!(), stringify!($c));
        }
    };
    ($c:expr, $($m:tt)+) => {
        if !$c {
            anyhow::bail!("selftest: line {}: {}: {}", line!(), stringify!($c), format!($($m)+));
        }
    };
}

fn set_env(k: &str, v: &str) {
    // SAFETY: the selftest runs alone in its process, on one thread (see the module's word).
    unsafe { std::env::set_var(k, v) }
}

fn unset_env(k: &str) {
    // SAFETY: as set_env.
    unsafe { std::env::remove_var(k) }
}

/// The additional context a hook's answer carries.
fn ctx(out: &Option<Value>) -> String {
    out.as_ref()
        .and_then(|o| o["hookSpecificOutput"]["additionalContext"].as_str())
        .unwrap_or("")
        .to_string()
}

fn texts(items: &[(Obj, Obj)]) -> Vec<String> {
    items.iter().map(|(_, p)| p.str_or("text", "")).collect()
}

fn ids(set: &[&str]) -> HashSet<String> {
    set.iter().map(|s| s.to_string()).collect()
}

fn o(v: Value) -> Obj {
    v.as_object().cloned().unwrap_or_default()
}

fn mkdtemp(prefix: &str) -> anyhow::Result<std::path::PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let d = std::env::temp_dir().join(format!("{prefix}{}", uid(8)));
    std::fs::DirBuilder::new().mode(0o700).create(&d)?;
    Ok(d)
}

fn git_init(repo: &Path) -> anyhow::Result<()> {
    let ok = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(repo)
        .status()?
        .success();
    check!(ok);
    Ok(())
}

pub fn selftest(me: &Path) -> anyhow::Result<String> {
    // (with the guards' usual numbers, whatever the person's settings say: it sends a great deal, and tests them)
    guard::usual_only(true);
    let old_home = std::env::var("AMAIL_HOME").ok();
    let old_tasks = std::env::var("STURNUS_TASKS").ok();
    let home = mkdtemp("amail-t")?;
    set_env("AMAIL_HOME", &home.to_string_lossy());
    set_env(
        "STURNUS_TASKS",
        &home.join("state").join("tasks.db").to_string_lossy(),
    );
    let r = run(me, &home);
    unset_env("AMAIL_NAME");
    sturnus_base::procs::fake(None, None);
    let _ = std::fs::remove_dir_all(&home);
    match old_home {
        Some(h) => set_env("AMAIL_HOME", &h),
        None => unset_env("AMAIL_HOME"),
    }
    match old_tasks {
        Some(t) => set_env("STURNUS_TASKS", &t),
        None => unset_env("STURNUS_TASKS"),
    }
    guard::usual_only(false);
    r
}

fn run(me: &Path, home: &Path) -> anyhow::Result<String> {
    unset_env("AMAIL_NAME");
    let ev = |kind: &str, name: &str, p: Value| -> anyhow::Result<Option<Value>> {
        let mut p = o(p);
        p.entry("session_id")
            .or_insert(json!(format!("sess-{kind}-0123456789")));
        p.insert("hook_event_name".into(), json!(name));
        on_event(kind, event_of(name), &p)
    };
    let entry = |name: &str| -> anyhow::Result<Obj> {
        Ok(board()?
            .get(name)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default())
    };
    check!(ctx(&ev("codex", "SessionStart", json!({}))?).contains("You are \"codex-456789\""));
    ev("codex", "PreToolUse", json!({"tool_name": "Bash"}))?;
    check!(entry("codex-456789")?.s("state") == Some("working"));
    check!(send("lead", "codex-456789", "status?", None, false)? == ["codex-456789"]);
    let out = ctx(&ev("codex", "PostToolUse", json!({}))?);
    check!(out.contains("from lead") && out.contains("status?"));
    check!(ev("codex", "PostToolUse", json!({}))?.is_none()); // (delivered once)
    send("lead", "codex-456789", "one more", None, false)?;
    let stop = ev(
        "codex",
        "Stop",
        json!({"last_assistant_message": "Merged abc123."}),
    )?
    .unwrap_or_default();
    check!(
        stop["decision"] == "block" && stop["reason"].as_str().unwrap_or("").contains("one more")
    );
    check!(
        ev("codex", "Stop", json!({}))?.is_none()
            && entry("codex-456789")?.s("state") == Some("idle")
            && entry("codex-456789")?.s("said") == Some("Merged abc123.")
    );
    // what a sender is told: when the reader gets it. A note to an idle one waits; it can be made one to wake it for
    let sent = send("lead", "codex-456789", "merged, by the way", None, false)?;
    check!(sent_text("codex-456789", &sent, "fyi")?.contains("a note waits for its next turn"));
    check!(
        sent_text("codex-456789", &["codex-456789".into()], "wake")?.contains("nobody wakes it")
            && sent_text("nobody", &[], "fyi")? == "nobody to send to"
    );
    check!(
        sent_text("newcomer", &["newcomer".into()], "fyi")?.contains("not on the board yet")
            && sent_text("all", &["a".into(), "b".into()], "fyi")? == "sent to a, b"
    );
    check!(
        take("codex-456789", true, false, None, Held::Leave)?
            .iter()
            .map(|m| m.str_or("kind", ""))
            .collect::<Vec<_>>()
            == ["fyi"]
            && take("codex-456789", true, true, None, Held::Leave)?.is_empty()
    );
    check!(
        wake_mail("lead", "codex-456789")? == 1
            && wake_mail("lead", "codex-456789")? == 0
            && wake_mail("other", "codex-456789")? == 0
    );
    let got = take("codex-456789", true, true, None, Held::Leave)?;
    // Codex's sub-agent threads say their hooks under the session of the thread that started them, and name their own
    // file: such an event is a sign of work and no more. The session's file, state, last words and mail stay its own
    let (root, child, forked) = (
        "11111111-2222-7333-8444-555555555555",
        "11111111-2222-7333-8444-666666666666",
        "11111111-2222-7333-8444-777777777777",
    );
    let tdir = home.join("threads");
    std::fs::create_dir(&tdir)?;
    let file = |i: usize, t: &str| {
        tdir.join(format!("rollout-2026-01-01T00-00-0{i}-{t}.jsonl"))
            .to_string_lossy()
            .into_owned()
    };
    let (rfile, cfile, ffile, nfile) = (
        file(0, root),
        file(1, child),
        file(2, forked),
        file(3, "11111111-2222-7333-8444-888888888888"),
    );
    for (p, meta) in [
        (
            &rfile,
            json!({"id": root, "session_id": root, "source": "vscode", "thread_source": "user"}),
        ),
        (
            &cfile,
            json!({"id": child, "session_id": root, "parent_thread_id": root, "thread_source": "subagent", "source": {"subagent": {"thread_spawn": {"parent_thread_id": root}}}}),
        ),
        (
            &ffile,
            json!({"id": forked, "session_id": root, "forked_from_id": root, "source": "cli", "thread_source": "user"}),
        ),
    ] {
        std::fs::write(
            p,
            pyjson::dumps(
                &json!({"type": "session_meta", "payload": meta}),
                pyjson::ASCII,
            ) + "\n",
        )?;
    }
    check!(
        !codex_sub_thread(root, &rfile)?
            && codex_sub_thread(root, &cfile)?
            && !codex_sub_thread(root, &ffile)?
    );
    check!(codex_sub_thread(root, &nfile)?); // (a thread just begun, its file not written yet: not the session's own all the same)
    check!(
        !codex_sub_thread(root, "")?
            && !codex_sub_thread("", &cfile)?
            && !codex_sub_thread("sess-codex-0123456789", "/x/sess.jsonl")?
    );
    let with = |p: Value, sid: &str, file: &str| {
        let mut p = o(p);
        p.insert("session_id".into(), json!(sid));
        p.insert("transcript_path".into(), json!(file));
        Value::Object(p)
    };
    let sub_ev = |name: &str, p: Value| ev("codex", name, with(p, root, &cfile));
    let own_ev = |name: &str, p: Value| ev("codex", name, with(p, root, &rfile));
    check!(sub_ev("SessionStart", json!({}))?.is_none() && !board()?.contains_key("codex-555555")); // (a session its own thread has not named yet: a sub-agent's does not)
    own_ev("SessionStart", json!({"cwd": "/work/app"}))?;
    own_ev("UserPromptSubmit", json!({"cwd": "/work/app"}))?;
    send(
        "lead",
        "codex-555555",
        "is this for the first thread only?",
        None,
        false,
    )?;
    let was = entry("codex-555555")?;
    check!(
        (was.s("state"), was.s("transcript"), was.s("cwd"))
            == (Some("working"), Some(rfile.as_str()), Some("/work/app"))
    );
    check!(sub_ev("SessionStart", json!({"cwd": "/elsewhere"}))?.is_none()); // (no word of welcome for it, and not the session starting again)
    check!(
        sub_ev(
            "PreToolUse",
            json!({"tool_name": "Bash", "tool_use_id": "call-1", "cwd": "/elsewhere"})
        )?
        .is_none()
            && sub_ev(
                "PostToolUse",
                json!({"tool_name": "Bash", "tool_use_id": "call-1"})
            )?
            .is_none()
    );
    check!(
        sub_ev(
            "Stop",
            json!({"last_assistant_message": "the sub-agent is done"})
        )?
        .is_none()
            && sub_ev("SessionEnd", json!({}))?.is_none()
    );
    let b = entry("codex-555555")?;
    check!(
        (
            b.s("state"),
            b.get("since"),
            b.s("transcript"),
            b.s("cwd"),
            b.get("turn_end"),
            b.get("said")
        ) == (
            Some("working"),
            was.get("since"),
            Some(rfile.as_str()),
            Some("/work/app"),
            None,
            None
        ),
        "{b:?}"
    );
    check!(b.s("tool") == Some("Bash") && b.f("at") >= was.f("at")); // (it stirred the session, and what it ran is seen)
    check!(
        take("codex-555555", true, false, None, Held::Leave)?
            .iter()
            .map(|m| m.str_or("text", ""))
            .collect::<Vec<_>>()
            == ["is this for the first thread only?"]
    ); // (the mail was not handed to it)
    // (a prompt of its own waits on the person, and is over when that call ends: the session stands as it stood)
    sub_ev(
        "PermissionRequest",
        json!({"tool_name": "Bash", "tool_input": {"command": "rm -r build"}, "tool_use_id": "call-2"}),
    )?;
    let b = entry("codex-555555")?;
    check!(
        (
            b.s("state"),
            b["asking"]["tool"].as_str(),
            b["asking"]["was"].as_str()
        ) == (Some("waiting"), Some("Bash"), Some("working"))
    );
    sub_ev(
        "PostToolUse",
        json!({"tool_name": "Read", "tool_use_id": "call-9"}),
    )?; // (another call's end: the prompt is still there)
    check!(entry("codex-555555")?.s("state") == Some("waiting"));
    sub_ev(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "rm -r build"}, "tool_use_id": "call-2"}),
    )?;
    let b = entry("codex-555555")?;
    check!(
        b.s("state") == Some("working")
            && !b.contains_key("asking")
            && !b.contains_key("waiting_for")
    );
    let out = own_ev("PostToolUse", json!({}))?; // (the first thread's next step: the mail is its)
    check!(ctx(&out).contains("is this for the first thread only?"));
    own_ev(
        "Stop",
        json!({"last_assistant_message": "All three came back."}),
    )?;
    let b = entry("codex-555555")?;
    check!(
        (b.s("state"), b.s("said"), b.s("transcript"))
            == (
                Some("idle"),
                Some("All three came back."),
                Some(rfile.as_str())
            )
            && b.t("turn_end")
    );
    sub_ev("PostToolUse", json!({}))?; // (one still at work after the turn: the session is not said to work again)
    check!(entry("codex-555555")?.s("state") == Some("idle"));
    ev(
        "codex",
        "UserPromptSubmit",
        json!({"session_id": root, "transcript_path": ffile}),
    )?; // (a thread of the person's own under the same session: theirs as before)
    let b = entry("codex-555555")?;
    check!((b.s("state"), b.s("transcript")) == (Some("working"), Some(ffile.as_str())));
    // (add-ons hear of sessions: a sub-agent's thread stopping is not a turn's end)
    let old_conf = std::env::var("STURNUS_CONF").ok();
    let conf = home.join("addons-conf.json");
    put(
        &conf,
        &json!({"addons": {"selftest-told": {"on": true, "events": ["turn_end"]}}}),
        None,
    )?;
    set_env("STURNUS_CONF", &conf.to_string_lossy());
    for tfile in [&cfile, &rfile] {
        hook_with(
            "codex",
            &pyjson::dumps(
                &json!({"hook_event_name": "Stop", "session_id": root, "transcript_path": tfile}),
                pyjson::ASCII,
            ),
        );
    }
    match old_conf {
        Some(c) => set_env("STURNUS_CONF", &c),
        None => unset_env("STURNUS_CONF"),
    }
    let told_dir = home.join("addons").join("selftest-told");
    let told: Vec<(String, String)> = listdir(&told_dir)?
        .iter()
        .filter_map(|f| get_obj(&told_dir.join(f)))
        .map(|x| (x.str_or("event", ""), x.str_or("transcript", "")))
        .collect();
    check!(
        told == [("turn_end".to_string(), rfile.clone())],
        "{told:?}"
    );
    // a web page put in front of the person: handed over as a file sturnus takes up; what is no address is refused
    let started = ctx(&ev(
        "codex",
        "SessionStart",
        json!({"session_id": "sess-codex-show-01"}),
    )?);
    // (in the short paragraph of brief 50: the Python's said "do not open a browser: amail show URL")
    check!(started.contains(
        "A web page the person should see is not opened in a browser: amail show URL puts it on their desk"
    ));
    // (not the Python's: a file made for the person to read is handed in with amail file, and the session is told so)
    check!(started.contains("a file made for them to read is handed in with amail file PATH."));
    check!(
        show(
            "lead",
            " http://127.0.0.1:3000/app ",
            " the   console ",
            "The App",
            Some("/work/app")
        )?
        .contains("sturnus is not running")
    );
    let shows = home.join("shows");
    let got_show: Vec<(String, String, String, String, String)> = listdir(&shows)?
        .iter()
        .filter_map(|f| get_obj(&shows.join(f)))
        .map(|x| {
            (
                x.str_or("from", ""),
                x.str_or("url", ""),
                x.str_or("name", ""),
                x.str_or("for", ""),
                x.str_or("cwd", ""),
            )
        })
        .collect();
    check!(
        got_show
            == [(
                "lead".into(),
                "http://127.0.0.1:3000/app".into(),
                "the console".into(),
                "The App".into(),
                "/work/app".into()
            )],
        "{got_show:?}"
    );
    for bad in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "https://",
        "https://u:p@x.example/",
        "http://x.example:99999/",
        "http://a b",
        "x.example",
        "",
    ] {
        let r = show("lead", bad, "", "", None);
        check!(
            r.as_ref().is_err_and(is_value_error),
            "taken as an address: {bad:?}"
        );
    }
    check!(
        show("lead", "http://x.example/", &"n".repeat(41), "", None)
            .is_err_and(|e| is_value_error(&e)),
        "a name too long was taken"
    );
    check!(listdir(&shows)?.len() == 1);
    // (not the Python's: a file handed in leaves its copy and, beside it, what it is; what cannot be is refused)
    let made = home.join("selftest-week.md");
    std::fs::write(&made, "# the week\n")?;
    check!(
        hand_file(
            "lead",
            &made.to_string_lossy(),
            Some(" the   week "),
            "what was done",
            "The App",
            Some("/work/app")
        )?
        .contains("sturnus is not running")
    );
    let handed = home.join("files");
    let mut names = listdir(&handed)?;
    names.sort();
    check!(
        names.len() == 2 && names[0].ends_with(".data") && names[1].ends_with(".json"),
        "{names:?}"
    );
    let said = get_obj(&handed.join(&names[1])).unwrap_or_default();
    check!(
        (
            said.str_or("from", ""),
            said.str_or("name", ""),
            said.get("named").cloned(),
            said.str_or("note", ""),
            said.str_or("for", ""),
            said.str_or("cwd", ""),
            said.str_or("file", ""),
            said.get("size").cloned(),
            said.str_or("data", ""),
        ) == (
            "lead".into(),
            "the week".into(),
            Some(json!(true)),
            "what was done".into(),
            "The App".into(),
            "/work/app".into(),
            "selftest-week.md".into(),
            Some(json!(11)),
            names[0].clone(),
        ),
        "{said:?}"
    );
    check!(std::fs::read(handed.join(&names[0]))? == b"# the week\n");
    for (path, name) in [
        ("/no/such/file.md", None),
        (home.to_str().unwrap_or("/"), None),
        (made.to_str().unwrap_or(""), Some("n".repeat(41))),
    ] {
        let r = hand_file("lead", path, name.as_deref(), "", "", None);
        check!(r.is_err_and(|e| is_value_error(&e)), "handed in: {path}");
    }
    check!(listdir(&handed)?.len() == 2);
    check!(
        got.iter().map(|m| m.str_or("kind", "")).collect::<Vec<_>>() == ["wake"]
            && mail_text("codex-456789", &got).contains("for you to act on now")
    );
    let first = got[0].str_or("id", "");
    check!(
        take(
            "codex-456789",
            false,
            false,
            Some(&ids(&["no-such"])),
            Held::Leave
        )?
        .is_empty()
            && take(
                "codex-456789",
                false,
                false,
                Some(&ids(&[&first])),
                Held::Leave
            )?
            .len()
                == 1
            && take("codex-456789", false, false, None, Held::Leave)?.is_empty()
    );
    ev("codex", "PreToolUse", json!({"tool_name": "Bash"}))?;
    check!(
        sent_text("codex-456789", &["codex-456789".into()], "fyi")?
            .contains("handed over when its turn ends")
    );
    check!(
        sent_text("codex-456789", &["codex-456789".into()], "wake")?
            .ends_with("handed over at its next step")
    );
    check!(
        !send(
            "lead",
            "codex-456789",
            "take the release over",
            Some("wake"),
            false
        )?
        .is_empty()
            && ctx(&ev("codex", "PostToolUse", json!({}))?).contains("take the release over")
    );
    check!(
        kind_of("do it", Some("wake")) == "wake"
            && kind_of("do it", None) == "fyi"
            && kind_of("ok?", None) == "question"
    );
    check!(
        ev("codex", "Stop", json!({}))?.is_none()
            && entry("codex-456789")?.s("state") == Some("idle")
    );
    // (a second session of Codex's, which the discussion further down is with)
    let other = json!({"session_id": "0000-12-abcdef"});
    ev("codex", "SessionStart", other.clone())?;
    check!(ev("codex", "UserPromptSubmit", other.clone())?.is_none());
    send("lead", "codex-abcdef", "hi", None, false)?;
    let follow = ev("codex", "Stop", other.clone())?.unwrap_or_default();
    check!(follow["reason"].as_str().unwrap_or("").contains("hi"));
    let all: HashSet<String> = send("lead", "all", "hold main", None, false)?
        .into_iter()
        .collect();
    check!(all.contains("codex-456789") && all.contains("codex-abcdef"));
    check!(
        take("codex-456789", true, false, None, Held::Leave)?.len() == 1
            && take("codex-456789", false, false, None, Held::Leave)?.len() == 1
            && take("codex-456789", false, false, None, Held::Leave)?.is_empty()
    );
    check!(status_text(None)?.contains("codex-456789"));
    // Claude Code's status line: the person's own runs through amail's (once), and is put back as it was
    let mine = "/usr/bin/python3 $HOME/.claude/statusline.py --wide 'a b'";
    let mut st = o(
        json!({"statusLine": {"type": "command", "command": mine, "padding": 0, "refreshInterval": 10}}),
    );
    check!(
        statusline_of(&st) == "off"
            && statusline_of(&Obj::new()) == "none"
            && statusline_of(&o(
                json!({"statusLine": {"type": "command", "command": " "}})
            )) == "none"
    );
    let sf = home.join("claude-settings.json");
    put(&sf, &Value::Object(st.clone()), None)?;
    // (a Claude Code of a version given: the one on this machine is not asked here)
    install_claude_for(&sf, &mut st, Some("2.1.300 (Claude Code)"))?;
    let s2 = get_obj(&sf).unwrap_or_default();
    // (one that has StopFailure is given it; taken out again once one older than that is here)
    check!(py::truthy(&s2["hooks"]["StopFailure"]));
    check!(
        !stop_failure_out(&sf, "2.1.300")?
            && py::truthy(&get_obj(&sf).unwrap_or_default()["hooks"]["StopFailure"])
    );
    check!(
        stop_failure_out(&sf, "2.1.50")?
            && get_obj(&sf).unwrap_or_default()["hooks"]
                .get("StopFailure")
                .is_none()
    );
    check!(!stop_failure_out(&sf, "2.1.50")?);
    let mut older = get_obj(&sf).unwrap_or_default();
    install_claude_for(&sf, &mut older, Some("2.1.50"))?;
    check!(older["hooks"].get("StopFailure").is_none() && py::truthy(&older["hooks"]["Stop"]));
    put(&sf, &Value::Object(st.clone()), None)?;
    let mut s2 = get_obj(&sf).unwrap_or_default();
    let words =
        py::shlex_split(s2["statusLine"]["command"].as_str().unwrap_or("")).unwrap_or_default();
    check!(
        statusline_of(&s2) == "on" && words[2..] == ["statusline", mine],
        "{:?}",
        s2["statusLine"]
    );
    check!(
        (
            s2["statusLine"]["padding"].clone(),
            s2["statusLine"]["refreshInterval"].clone()
        ) == (json!(0), json!(10))
            && s2.t("hooks")
            && py::truthy(&s2["hooks"]["Stop"])
    );
    let mut again = s2.clone();
    install_claude_for(&sf, &mut again, Some("2.1.300"))?;
    check!(get_obj(&sf).unwrap_or_default()["statusLine"] == s2["statusLine"]); // (not put in front of itself)
    check!(
        statusline_back(&mut s2)
            && s2["statusLine"]["command"] == json!(mine)
            && !statusline_back(&mut s2)
    );
    let mut own = o(
        json!({"statusLine": {"type": "command", "command": format!("{} statusline", path_str(&stable()))}}),
    );
    check!(statusline_of(&own) == "on" && !statusline_back(&mut own)); // (amail's alone, as the person set it: theirs to keep)
    // ... and what it does at a redraw: the limits noted, then the command it stands in front of, as it was
    // (a made-up account signed in at each of two places: whose limits they are is asked of the sign-in, and the
    // person's own, and what their shell says of a key or of another service, are not this test's)
    let (person, place2) = (home.join("person"), home.join("other-sign-in"));
    for (dir, who) in [(&person, "made-up-one"), (&place2, "made-up-two")] {
        std::fs::create_dir_all(dir)?;
        std::fs::write(
            dir.join(".claude.json"),
            json!({"oauthAccount": {"accountUuid": who}}).to_string(),
        )?;
    }
    let line = |args: &[&str], input: &str, conf: Option<&str>| -> anyhow::Result<(String, i32)> {
        // (by the name amail: the program that is amail may be one that answers to several names)
        let mut c = std::process::Command::new(me);
        std::os::unix::process::CommandExt::arg0(&mut c, "amail");
        for k in crate::statusline::BY_ANOTHER {
            c.env_remove(k);
        }
        c.arg("statusline")
            .args(args)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("HOME", &person)
            .env("AMAIL_HOME", home);
        if let Some(conf) = conf {
            c.env("CLAUDE_CONFIG_DIR", conf);
        }
        let r = git::run(
            c,
            Some(input.as_bytes()),
            std::time::Duration::from_secs(30),
        )?;
        Ok((
            String::from_utf8_lossy(&r.stdout).into_owned(),
            r.status.code().unwrap_or(-1),
        ))
    };
    let t0 = now();
    // (what the session SID says, whose answers took TOOK milliseconds in all: its word is the account's once it was
    // answered while that account was signed in)
    let pay = |sid: &str, took: i64| {
        pyjson::dumps(
            &json!({"session_id": sid, "version": "2.1.326", "model": {"display_name": "Fable 5.2"}, "cost": {"total_api_duration_ms": took},
                    "rate_limits": {"five_hour": {"used_percentage": 23.5, "resets_at": t0 + 600.0}, "seven_day": {"used_percentage": 41.2, "resets_at": t0 + 6000.0}}}),
            pyjson::ASCII,
        )
    };
    let limits = home.join("limits").join("claude-default.json");
    let r = line(&["cat"], &pay("sess-lim-0001", 100), None)?;
    check!(
        r == (pay("sess-lim-0001", 100), 0)
            && get(&limits).unwrap_or_default()["windows"] == json!({}),
        "{r:?}"
    ); // (met for the first time: nobody knows yet whose word that is)
    let r = line(&["cat; exit 3"], &pay("sess-lim-0001", 200), None)?;
    let lim = get(&limits).unwrap_or_default();
    check!(
        r == (pay("sess-lim-0001", 200), 3)
            && lim["version"] == "2.1.326"
            && lim["windows"]["five_hour"]["used_percentage"] == 23.5,
        "{r:?} {lim}"
    );
    let r = line(&["echo mine"], "{\"version\": \"2.1.330\"}", None)?;
    check!(r.0 == "mine\n" && get(&limits).unwrap_or_default() == lim); // (a session that has heard of no limits yet leaves what is known)
    let r = line(&["echo still; cat >/dev/null"], "not json", None)?;
    check!(r == ("still\n".to_string(), 0));
    let place2 = place2.to_string_lossy();
    line(&[], &pay("sess-lim-0002", 100), Some(&place2))?;
    let r = line(&[], &pay("sess-lim-0002", 200), Some(&place2))?;
    let files = listdir(&home.join("limits"))?;
    check!(
        py::strip(&r.0) == "Fable 5.2 · 5h 24% · 7d 41%"
            && files.iter().filter(|f| f.ends_with(".json")).count() == 2,
        "{r:?} {files:?}"
    ); // (alone: a status line of its own; another sign-in, another file)
    // (what a session has cost, as Claude Code counts it: noted by session and by day, whether or not limits are heard of)
    let tap = |sid: Value, usd: Value| -> anyhow::Result<String> {
        Ok(line(
            &["echo mine"],
            &pyjson::dumps(
                &json!({"session_id": sid, "cost": {"total_cost_usd": usd}}),
                pyjson::ASCII,
            ),
            None,
        )?
        .0)
    };
    let cost_of =
        |sid: &str| get(&home.join("costs").join(format!("claude-{sid}.json"))).unwrap_or_default();
    let today = strftime("%Y-%m-%d", now());
    check!(
        tap(json!("sess-cost-0001"), json!(1.25))? == "mine\n"
            && (
                cost_of("sess-cost-0001")["total"].clone(),
                cost_of("sess-cost-0001")["days"].clone()
            ) == (json!(1.25), json!({today.clone(): 0.0}))
    ); // (heard of for the first time: where the counting starts, none of it today's)
    let first_at = cost_of("sess-cost-0001")["at"].clone();
    tap(json!("sess-cost-0001"), json!(1.254))?; // (moved by less than a cent: not written again)
    check!(cost_of("sess-cost-0001")["at"] == first_at);
    tap(json!("sess-cost-0001"), json!(2.0))?;
    check!(cost_of("sess-cost-0001")["days"] == json!({today.clone(): 0.75}));
    tap(json!("sess-cost-0001"), json!(0.5))?; // (begun anew: all of it is new spending)
    check!(
        (
            cost_of("sess-cost-0001")["total"].clone(),
            cost_of("sess-cost-0001")["days"].clone()
        ) == (json!(0.5), json!({today.clone(): 1.25}))
    );
    for (sid, usd) in [
        (json!("../../x"), json!(1.0)),
        (json!("ok-session-2"), json!("much")),
        (json!("ok-session-2"), json!(true)),
        (json!("ok-session-2"), json!(-1)),
        (json!("short"), json!(1.0)),
        (json!(7), json!(1.0)),
    ] {
        check!(tap(sid, usd)? == "mine\n"); // (the status line runs whatever it is handed)
    }
    let costs = listdir(&home.join("costs"))?;
    check!(costs == ["claude-sess-cost-0001.json"], "{costs:?}");
    let repo = mkdtemp("amail-r")?;
    let repo_s = repo.to_string_lossy().into_owned();
    git_init(&repo)?;
    lock("lead", &repo_s, "main", "releasing", false)?;
    let second = lock("other", &repo_s, "main", "", false);
    check!(
        second.is_err_and(|e| e.downcast_ref::<Exit>().is_some()),
        "a second holder"
    );
    set_env("AMAIL_NAME", "other");
    check!(
        prepush_in(Some(&repo), &mut || {
            "refs/heads/main 1111 refs/heads/main 2222\n".into()
        }) == 1
    );
    check!(
        prepush_in(Some(&repo), &mut || {
            "refs/heads/x 1111 refs/heads/feature 2222\n".into()
        }) == 0
    );
    set_env("AMAIL_NAME", "lead");
    check!(
        prepush_in(Some(&repo), &mut || {
            "refs/heads/main 1111 refs/heads/main 2222\n".into()
        }) == 0
    );
    check!(unlock("lead", &repo_s, false)? == "unlocked main");
    // Codex's shared service runs every window's threads in the environment of whoever started it first: a name in
    // it is not this thread's, in its hooks or in the commands it runs; a window that runs its own threads keeps its name
    let was_thread = std::env::var("CODEX_THREAD_ID").ok();
    let shared = (|| -> anyhow::Result<()> {
        set_env("AMAIL_NAME", "first-window");
        let chain = || {
            Some(vec![
                (10, "sh".to_string()),
                (20, "codex".to_string()),
                (30, "codex".to_string()),
            ])
        };
        sturnus_base::procs::fake(
            chain(),
            Some(Box::new(|pid| match pid {
                20 => Some(
                    ["codex", "-c", "x=1", "app-server", "--listen", "unix://"]
                        .map(String::from)
                        .to_vec(),
                ),
                30 => Some(["codex", "app-server", "daemon"].map(String::from).to_vec()),
                _ => None,
            })),
        );
        check!(codex_shared());
        ev(
            "codex",
            "UserPromptSubmit",
            json!({"session_id": "sess-codex-shared-aaaaaa"}),
        )?;
        check!(
            entry("codex-aaaaaa")?.s("session") == Some("sess-codex-shared-aaaaaa")
                && !board()?.contains_key("first-window")
        );
        set_env("CODEX_THREAD_ID", "sess-codex-shared-aaaaaa");
        check!(
            whoami(None)?.as_deref() == Some("codex-aaaaaa")
                && whoami(Some("lead"))?.as_deref() == Some("lead")
        );
        unset_env("CODEX_THREAD_ID");
        check!(whoami(None)?.as_deref() == Some("first-window")); // (not a thread's command: the name it was given)
        // (a window that runs its own thread, asked about one)
        sturnus_base::procs::fake(
            chain(),
            Some(Box::new(|_| {
                Some(vec![
                    "codex".to_string(),
                    "look into the app-server".to_string(),
                ])
            })),
        );
        check!(!codex_shared());
        ev(
            "codex",
            "UserPromptSubmit",
            json!({"session_id": "sess-codex-window-bbbbbb"}),
        )?;
        check!(entry("first-window")?.s("session") == Some("sess-codex-window-bbbbbb"));
        set_env("CODEX_THREAD_ID", "sess-codex-window-bbbbbb");
        check!(whoami(None)?.as_deref() == Some("first-window"));
        Ok(())
    })();
    sturnus_base::procs::fake(None, None);
    match was_thread {
        Some(t) => set_env("CODEX_THREAD_ID", &t),
        None => unset_env("CODEX_THREAD_ID"),
    }
    set_env("AMAIL_NAME", "lead");
    for n in ["codex-aaaaaa", "first-window"] {
        let _ = std::fs::remove_file(board_file(n)?);
    }
    shared?;
    // channels: a project's room
    unset_env("AMAIL_NAME");
    let ch = project_of(&repo_s).unwrap_or_default();
    check!(
        ch.s("kind") == Some("project")
            && ch.s("name") == repo.file_name().and_then(|n| n.to_str())
    );
    std::fs::create_dir(repo.join("sub"))?;
    check!(
        project_of(&repo.join("sub").to_string_lossy()).is_some_and(|p| p.s("key") == ch.s("key"))
    );
    ev("codex", "UserPromptSubmit", json!({"cwd": repo_s}))?;
    let key = ch.str_or("key", "");
    check!(
        member_of("codex-456789")? == [key.clone()]
            && get_obj(&seen_file(&key, "codex-456789")?)
                .unwrap_or_default()
                .t("auto")
    ); // (joined by its folder)
    join("codex-abcdef", &key, None, false)?;
    post("lead", &key, "heads up: main moves", None, None)?;
    check!(news("codex-456789", true, true, None)?.is_empty()); // (a plain post waits for a turn's start)
    let seen = news("codex-456789", false, false, None)?; // (handed over by another way, a wake: marked by its id, and not handed over again)
    post("lead", &key, "and one a moment later", None, None)?;
    news_taken("codex-456789", &seen)?;
    let got = texts(&news("codex-456789", false, true, None)?);
    check!(
        texts(&seen) == ["heads up: main moves"]
            && got == ["and one a moment later"]
            && news("codex-456789", false, true, None)?.is_empty(),
        "{got:?}"
    );
    put(
        &path(&["board", "helper.json"])?,
        &json!({"name": "helper", "kind": "claude"}),
        None,
    )?;
    let m = post(
        "lead",
        &key,
        "请@codex-456789看一下 the release, @helper too; not @dataclass.",
        None,
        None,
    )?;
    check!(m["to"] == json!(["codex-456789", "helper"])); // (only sessions' names call)
    let out = ctx(&ev("codex", "PostToolUse", json!({}))?);
    check!(out.contains("看一下") && out.contains("[calls you]") && !out.contains("heads up"));
    check!(
        !seen_file(&key, "helper")?.exists()
            && take("helper", false, false, None, Held::Leave)?[0]
                .str_or("text", "")
                .contains("看一下")
    ); // (not on it: by mail)
    check!(!path(&["mail", "dataclass"])?.exists());
    // a post written a moment late (its time before one already handed over) still arrives, once
    let late_at = py::round(now() - 3.0, 6);
    let late = json!({"id": "late000001", "at": late_at, "from": "lead", "kind": "?", "text": "late one", "topic": null, "to": []});
    post("lead", &key, "on time", None, None)?;
    check!(texts(&news("codex-456789", false, true, None)?) == ["on time"]);
    put(
        &path(&[
            "channels",
            &key,
            "posts",
            &format!("{late_at:.6}-late000001.json"),
        ])?,
        &late,
        None,
    )?;
    check!(
        texts(&news("codex-456789", false, true, None)?) == ["late one"]
            && news("codex-456789", false, true, None)?.is_empty()
    );
    // a broken file in the folder: passed over, and the mail still comes
    std::fs::write(
        path(&[
            "channels",
            &key,
            "posts",
            &format!("{:.6}-broken.json", now()),
        ])?,
        "[1]",
    )?;
    send("lead", "codex-456789", "still here?", None, false)?;
    check!(ctx(&ev("codex", "PostToolUse", json!({}))?).contains("still here?"));
    check!(topic_get(&key, "../../x").is_none() && topic_find("../x")? == (None, None));
    check!(
        post("lead", &key, "x", Some("../../../etc/x"), None).is_err_and(|e| is_value_error(&e)),
        "a topic id that is a path"
    );
    let t = topic_new(
        "lead",
        &key,
        "Debate: tabs or spaces",
        "Argue it.",
        &["codex-abcdef".into()],
        Some(4),
    )?;
    let tid = t.str_or("id", "");
    let stop = ev("codex", "Stop", other)?.unwrap_or_default();
    let stop = stop["reason"].as_str().unwrap_or("");
    check!(stop.contains("Argue it.") && stop.contains(&format!("post --topic {tid}"))); // (invited: called in at once)
    post("codex-abcdef", &key, "tabs", Some(&tid), None)?;
    check!(texts(&news("codex-456789", false, true, None)?) == ["Argue it."]); // (the opening reaches all; the replies only those in it)
    check!(texts(&news("lead", true, true, None)?) == ["tabs"]);
    check!(ev("codex", "Stop", json!({}))?.is_none()); // (not in the discussion: its stop is its own)
    post("lead", &key, "spaces", Some(&tid), None)?;
    post("codex-abcdef", &key, "tabs!", Some(&tid), None)?;
    check!(topic_get(&key, &tid).is_some_and(|t| t.t("closed"))); // (4 posts: closed)
    check!(
        post("lead", &key, "more", Some(&tid), None).is_err_and(|e| is_value_error(&e)),
        "a post into a closed discussion"
    );
    check!(news_text("lead", &news("lead", false, true, None)?, true, true)?.contains("closed"));
    let tt = topic_get(&key, &tid).unwrap_or_default();
    check!(tt["n"] == 4 && topic_n(&key, &tt)? == 4); // (its count kept in it)
    let crowd: Vec<String> = (0..ALL_MAX + 2).map(|i| format!("crowd-{i:02}")).collect();
    for n in &crowd {
        join(n, &key, None, false)?;
    }
    let m = post("crowd-00", &key, "@all ship it", None, None)?;
    check!(
        !m["to"]
            .as_array()
            .is_some_and(|a| a.contains(&json!("all")))
            && m.f("held").is_some_and(|h| h > ALL_MAX as f64)
            && news("crowd-01", true, true, None)?.is_empty()
    ); // (a big channel: nobody woken)
    check!(
        post("user", &key, "@all stop", None, None)?["to"]
            .as_array()
            .is_some_and(|a| a.contains(&json!("all")))
    ); // (the person's @all calls them all)
    for i in 0..40 {
        post(
            &crowd[i % crowd.len()],
            &key,
            &format!("status {i}: {}", "x".repeat(300)),
            None,
            None,
        )?;
    }
    let got = news("crowd-01", false, true, None)?;
    let text = news_text("crowd-01", &got, true, true)?;
    check!(
        text.contains("@all stop")
            && text.contains("status 39")
            && !text.contains("status 0:")
            && text.contains("earlier posts here"),
        "{text}"
    );
    check!(sturnus_base::py_len(&text) < (PLAIN + 1500) as usize); // (forty posts, handed over as a few and a count)
    post(
        "crowd-02",
        &key,
        &format!("@all main is broken, do not merge: {}", "y".repeat(500)),
        None,
        None,
    )?;
    for i in 0..15 {
        post(
            &crowd[i % crowd.len()],
            &key,
            &format!("later {i}: {}", "x".repeat(450)),
            None,
            None,
        )?;
    }
    check!(
        news_text(
            "crowd-01",
            &news("crowd-01", false, true, None)?,
            true,
            true
        )?
        .contains("main is broken")
    ); // (held, but never crowded out)
    let old_t = topic_new("lead", &key, "old one", "begin", &[], None)?;
    let old_id = old_t.str_or("id", "");
    let mut without = topic_get(&key, &old_id).unwrap_or_default();
    without.shift_remove("n");
    put(
        &path(&["channels", &key, "topics", &format!("{old_id}.json")])?,
        &Value::Object(without),
        None,
    )?;
    check!(
        topic_n(&key, &topic_get(&key, &old_id).unwrap_or_default())? == 1
            && topic_get(&key, &old_id).unwrap_or_default()["n"] == 1
    ); // (counted once, kept)
    let other = mkdtemp("amail-o")?;
    let other_s = other.to_string_lossy().into_owned();
    ev("codex", "UserPromptSubmit", json!({"cwd": other_s}))?;
    check!(member_of("codex-456789")? == [key.clone()]); // (sturnus not running: nothing is taken away)
    put(
        &path(&["deck.json"])?,
        &json!({"at": now(), "sessions": {"codex-456789": {"name": "codex-456789"}}}),
        None,
    )?;
    ev("codex", "UserPromptSubmit", json!({"cwd": other_s}))?;
    check!(member_of("codex-456789")?.is_empty()); // (moved on, by sturnus's view: off its old project's channel)
    ev("codex", "UserPromptSubmit", json!({"cwd": repo_s}))?;
    check!(
        member_of("codex-456789")? == [key.clone()]
            && !get_obj(&seen_file(&key, "codex-456789")?)
                .unwrap_or_default()
                .t("off")
    ); // (back soon: where it was)
    ev("codex", "UserPromptSubmit", json!({"cwd": other_s}))?;
    post("codex-456789", &key, "back again", None, None)?;
    ev("codex", "UserPromptSubmit", json!({"cwd": other_s}))?;
    check!(member_of("codex-456789")? == [key.clone()]); // (it posted there: it stays)
    move_member("codex-456789", "codex-renamed")?;
    check!(member_of("codex-renamed")? == [key.clone()] && member_of("codex-456789")?.is_empty());
    std::fs::remove_dir_all(&repo)?;
    std::fs::remove_dir_all(&other)?;
    tasks_part(home, &ev)?;
    unset_env("AMAIL_NAME");
    guards_part(home, &ev)?;
    Ok("selftest ok".into())
}

/// The guards against mail that runs on between sessions (`guard`; not in the Python), on the clock as it goes: the
/// same text again, two sessions mailing on, held mail handed over only at a turn the person starts.
fn guards_part(home: &Path, ev: Ev) -> anyhow::Result<()> {
    let (a, b) = ("codex-aaaaaa", "codex-bbbbbb");
    let on = |s: &str, name: &str, p: Value| {
        let mut p = o(p);
        p.insert("session_id".into(), json!(format!("sess-guard-{s}")));
        ev("codex", name, Value::Object(p))
    };
    on("aaaaaa", "SessionStart", json!({}))?;
    on("bbbbbb", "SessionStart", json!({}))?;
    let person_at = |n: &str| {
        board().map(|b| {
            b.get(n)
                .and_then(|e| e.get("person_at"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        })
    };
    check!(person_at(a)? > 0.0 && person_at(b)? > 0.0); // (a start is the person's)
    // the same text again is not sent; it is noted in the sender's log
    let lim = guard::Limits::default();
    check!(
        send_guarded(a, b, "the same words", None, false, now(), &lim)?
            .said
            .is_none()
    );
    let again = send_guarded(a, b, "the  same words ", None, false, now(), &lim)?;
    check!(again.names.is_empty() && matches!(again.said, Some(guard::Said::Same { .. })));
    check!(guard::lines(a, now())?.len() == 1);
    // twelve between the two, both ways, and the thirteenth is held: written, marked, the person told
    for i in 0..11 {
        let (f, t) = if i % 2 == 0 { (b, a) } else { (a, b) };
        check!(
            send_guarded(f, t, &format!("round {i}"), None, false, now(), &lim)?
                .said
                .is_none()
        );
    }
    let held = send_guarded(a, b, "and on?", None, false, now(), &lim)?;
    let Some(guard::Said::Held(h)) = &held.said else {
        anyhow::bail!("selftest: the thirteenth was not held: {:?}", held.said)
    };
    check!(h.n == 12 && h.why == guard::Why::Fast && held.names == [b]);
    check!(held.said.as_ref().is_some_and(|s| {
        s.text(now())
            .starts_with("held: 12 messages went between you and codex-bbbbbb")
    }));
    let told = listdir(&home.join("guard").join("held"))?;
    check!(told.len() == 1 && told[0].ends_with(".json"), "{told:?}");
    // not handed over at a tool call or a stop, nor by `amail wait`'s taking, nor made one to act on now
    take(b, false, false, None, Held::Leave)?; // (what was not held: read)
    check!(take(b, true, false, None, Held::Leave)?.is_empty() && unread(b)? == 1);
    check!(on("bbbbbb", "PostToolUse", json!({}))?.is_none());
    check!(on("bbbbbb", "Stop", json!({}))?.is_none()); // (the stop does not go on for it)
    check!(wake_mail(a, b)? == 0 && held_mail(a, b)? == 1);
    // the deck's line is not the person: not handed over, the person's time not moved
    let was = person_at(b)?;
    check!(
        on(
            "bbbbbb",
            "UserPromptSubmit",
            json!({"prompt": "[amail] 有新消息"})
        )?
        .is_none()
    );
    check!(person_at(b)? == was && unread(b)? == 1);
    // the person's words: handed over with that turn, saying why it is late; and the pair counts from nothing
    let got = ctx(&on(
        "bbbbbb",
        "UserPromptSubmit",
        json!({"prompt": "go on"}),
    )?);
    check!(got.contains("and on?") && got.contains("[held: 12 messages went between you and codex-aaaaaa with no word from the person; it waited for the person's word, or for you to ask for your mail]"), "{got}");
    check!(person_at(b)? > was && unread(b)? == 0);
    check!(
        send_guarded(a, b, "after the person", None, false, now(), &lim)?
            .said
            .is_none()
    );
    // `amail inbox` hands held mail over too (numbers of the test's own: one between them holds the next)
    let one = guard::Limits {
        fast: (1, 300.0),
        ..lim
    };
    take(a, false, false, None, Held::Leave)?; // (what was not held: read)
    check!(matches!(
        send_guarded(b, a, "one more", None, false, now(), &one)?.said,
        Some(guard::Said::Held(_))
    ));
    check!(take(a, false, false, None, Held::Leave)?.is_empty());
    let inbox = take(a, false, false, None, Held::Hand)?;
    check!(
        inbox.len() == 1
            && inbox[0].t("held")
            && mail_text(a, &inbox).contains("[held: 1 message went between you and codex-bbbbbb")
    );
    // the person's word to the sender releases what was held: handed over as any mail from then on
    check!(matches!(
        send_guarded(b, a, "two more?", None, false, now(), &one)?.said,
        Some(guard::Said::Held(_))
    ));
    check!(take(a, true, false, None, Held::Leave)?.is_empty());
    on(
        "bbbbbb",
        "UserPromptSubmit",
        json!({"prompt": "that will do"}),
    )?;
    let released = take(a, false, false, None, Held::Leave)?;
    check!(released.len() == 1 && mail_text(a, &released).contains("two more?"));
    // the person and the deck: never counted or held
    check!(
        send_guarded("user", a, "x", None, false, now(), &one)?
            .said
            .is_none()
    );
    check!(
        send_guarded(a, "user", "x", None, false, now(), &one)?
            .said
            .is_none()
    );
    check!(
        send_guarded("sturnus", a, "x", None, false, now(), &one)?
            .said
            .is_none()
    );
    Ok(())
}

type Ev<'a> = &'a dyn Fn(&str, &str, Value) -> anyhow::Result<Option<Value>>;

fn tasks_part(home: &Path, ev: Ev) -> anyhow::Result<()> {
    // tasks: upsert, who decides what, how little it keeps, a sandbox's way in
    set_env("AMAIL_NAME", "taskie");
    let with = |mut base: Value, more: Value| -> Value {
        if let (Some(b), Some(m)) = (base.as_object_mut(), more.as_object()) {
            for (k, v) in m {
                b.insert(k.clone(), v.clone());
            }
        }
        base
    };
    let sc = json!({"scope": "p-selftest", "scope_name": "selftest"});
    let add = |who: &str, more: Value| {
        task_do(with(
            with(json!({"do": "add", "who": who}), sc.clone()),
            more,
        ))
    };
    let tid =
        add("taskie", json!({"title": "Ship the thing", "now": "begun"}))?.unwrap_or_default();
    check!(
        add(
            "other",
            json!({"title": "ship  the THING", "now": "further"})
        )?
        .as_deref()
            == Some(tid.as_str()),
        "the same title is the same task"
    );
    let open = |scope: &str| tasks_query(Some(scope), Closed::No, None, 500, 5.0, Some(false));
    let t = task_get(&tid)?;
    check!(t.s("now") == Some("further") && open("p-selftest")?.len() == 1);
    check!(
        task_get(&tid[..4])?.s("id") == Some(tid.as_str())
            && task_get(&tid[2..])?.s("id") == Some(tid.as_str())
    );
    task_do(
        json!({"do": "set", "who": "person", "id": tid, "title": "Ship it", "next": "my word"}),
    )?;
    task_do(
        json!({"do": "set", "who": "summary", "id": tid, "title": "Nope", "next": "its word", "now": "moved", "status": "doing",
                   "session": {"name": "sess-a", "sid": "claude:a", "kind": "claude"}}),
    )?;
    let t = task_get(&tid)?;
    check!(
        t.s("title") == Some("Ship it")
            && t.s("next") == Some("my word")
            && t.s("now") == Some("moved")
            && t.s("status") == Some("doing"),
        "a summary leaves the person's word"
    );
    let names = |t: &Obj| -> Vec<String> {
        t["sessions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| s["name"].as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    check!(names(&t) == ["sess-a"]);
    task_do(json!({"do": "set", "who": "taskie", "id": tid, "next": "its own word"}))?;
    check!(
        task_get(&tid)?.s("next") == Some("its own word"),
        "a session's own update replaces it"
    );
    for i in 0..30 {
        task_do(
            json!({"do": "set", "who": "taskie", "id": tid, "now": format!("step {i}"),
                       "decisions": [{"topic": "same", "what": format!("v{i}")}, {"topic": format!("topic {i}"), "what": "x"}], "results": [format!("r{i}")]}),
        )?;
    }
    let t = task_get(&tid)?;
    let decs = t["decisions"].as_array().cloned().unwrap_or_default();
    let same: Vec<&str> = decs
        .iter()
        .filter(|d| d["topic"] == "same")
        .map(|d| d["what"].as_str().unwrap_or(""))
        .collect();
    check!(
        decs.len() == TASK_KEEP.decisions && same == ["v29"],
        "one word per topic, capped"
    );
    check!(
        t["results"].as_array().map(Vec::len) == Some(TASK_KEEP.results)
            && t["log"].as_array().map(Vec::len) == Some(TASK_KEEP.log)
    );
    let search = |q: &str| tasks_query(None, Closed::No, Some(q), 500, 5.0, Some(false));
    check!(
        !search("topic 29")?.is_empty()
            && search("nothing like this")?.is_empty()
            && search("100%")?.is_empty()
    );
    // put aside and put away: the person's word, or the deck's tidying; a summary touches neither an archived task nor what the person set
    let shelf = task_do(json!({"do": "add", "who": "summary", "scope": "p-shelftest", "scope_name": "shelf", "title": "Maybe later"}))?.unwrap_or_default();
    task_do(json!({"do": "set", "who": "deck", "id": shelf, "status": "backlog"}))?;
    let has = |ts: &[Obj], id: &str| ts.iter().any(|x| x.s("id") == Some(id));
    check!(task_get(&shelf)?.s("status") == Some("backlog") && has(&open("p-shelftest")?, &shelf));
    check!(
        task_do(json!({"do": "archive", "who": "workspace-1", "id": shelf}))
            .is_err_and(|e| is_value_error(&e)),
        "a session archived a task"
    );
    task_do(json!({"do": "archive", "who": "person", "id": shelf}))?;
    check!(task_get(&shelf)?.t("archived") && !has(&open("p-shelftest")?, &shelf));
    let archived = tasks_query(Some("p-shelftest"), Closed::No, None, 500, 5.0, Some(true))?;
    check!(
        archived
            .iter()
            .map(|x| x.str_or("id", ""))
            .collect::<Vec<_>>()
            == [shelf.clone()]
            && has(
                &tasks_query(None, Closed::No, Some("maybe later"), 500, 5.0, None)?,
                &shelf
            )
    );
    check!(
        task_do(json!({"do": "set", "who": "summary", "id": shelf, "status": "waiting"}))?
            .is_none()
            && task_get(&shelf)?.s("status") == Some("backlog"),
        "a summary moved an archived task"
    );
    task_do(
        json!({"do": "set", "who": "workspace-1", "id": shelf, "status": "doing", "session": {"name": "workspace-1"}}),
    )?;
    check!(
        !task_get(&shelf)?.t("archived") && task_get(&shelf)?.s("status") == Some("doing"),
        "taken up again: out of the archive"
    );
    task_do(json!({"do": "set", "who": "person", "id": shelf, "status": "waiting"}))?;
    task_do(json!({"do": "set", "who": "deck", "id": shelf, "status": "backlog"}))?;
    check!(
        task_get(&shelf)?.s("status") == Some("waiting"),
        "the deck changed what the person set"
    );
    {
        // (out of the way of what is counted below)
        let c = tasks_db()?;
        for (table, col) in [
            ("tasks", "id"),
            ("task_sessions", "task"),
            ("task_log", "task"),
        ] {
            c.execute(&format!("DELETE FROM {table} WHERE {col} = ?"), [&shelf])?;
        }
    }
    task_do(json!({"do": "set", "who": "taskie", "id": tid, "status": "done", "now": "shipped"}))?;
    let t = task_get(&tid)?;
    check!(t.s("status") == Some("done") && t.t("closed") && t.s("next") == Some(""));
    check!(
        task_do(json!({"do": "set", "who": "summary", "id": tid, "status": "doing"}))?.is_none()
            && task_get(&tid)?.s("status") == Some("done"),
        "a summary does not reopen"
    );
    let all_closed =
        |scope: Option<&str>| tasks_query(scope, Closed::All, None, 500, 5.0, Some(false));
    check!(
        add("summary", json!({"title": "Ship it"}))?.is_none()
            && all_closed(Some("p-selftest"))?.len() == 1,
        "nor makes it again"
    );
    check!(open("p-selftest")?.is_empty() && tasks_gone("p-selftest", 20)? == ["Ship it"]);
    let drop = add("taskie", json!({"title": "Unwanted"}))?.unwrap_or_default();
    check!(
        task_do(json!({"do": "delete", "who": "taskie", "id": drop}))
            .is_err_and(|e| is_value_error(&e)),
        "a session deleted a task"
    );
    task_do(json!({"do": "delete", "who": "person", "id": drop}))?;
    check!(!has(&all_closed(Some("p-selftest"))?, &drop));
    check!(
        add("summary", json!({"title": "unwanted"}))?.is_none(),
        "a deleted task stays deleted"
    );
    check!(task_do(json!({"do": "set", "who": "summary", "id": drop, "now": "x"}))?.is_none());
    let future = now() + 40.0 * 86400.0;
    check!(tasks_trim(Some(future))? == 0);
    let t = task_get(&tid)?;
    check!(
        t["decisions"] == json!([])
            && t["results"].as_array().map(Vec::len) == Some(3)
            && t["log"] == json!([])
            && t.s("now") == Some("shipped"),
        "an old task shrinks to a line"
    );
    check!(tasks_trim(Some(now() + 70.0 * 86400.0))? == 1);
    check!(
        add("summary", json!({"title": "unwanted"}))?.is_some(),
        "gone for good after a while"
    );
    let real = std::env::var("STURNUS_TASKS").unwrap_or_default();
    std::fs::create_dir(home.join("no-such"))?;
    std::fs::write(home.join("no-such").join("file"), "")?; // (a folder that cannot be: as for a sandbox, the store cannot be written)
    set_env(
        "STURNUS_TASKS",
        &home.join("no-such/file/x.db").to_string_lossy(),
    );
    let queued = add("codex-x", json!({"title": "From a sandbox", "status": "doing", "session": {"name": "codex-x", "sid": "codex:x", "kind": "codex"}}))?.unwrap_or_default();
    put(
        &path(&["task-ops", "1-forged.json"])?,
        &json!({"do": "delete", "who": "person", "id": queued}),
        None,
    )?;
    set_env("STURNUS_TASKS", &real);
    check!(!queued.is_empty() && !has(&open("p-selftest")?, &queued));
    check!(task_flush()? == 2 && task_flush()? == 0);
    let t = task_get(&queued)?;
    check!(
        t.s("status") == Some("doing") && t["sessions"][0]["sid"] == "codex:x",
        "what a sandbox leaves is applied, and it cannot delete"
    );
    let a1 = add(
        "summary",
        json!({"title": "Read later", "now": "old reading"}),
    )?
    .unwrap_or_default();
    task_do(
        json!({"do": "set", "who": "sess", "id": a1, "now": "said by the session", "status": "doing", "at": 2000000000}),
    )?;
    check!(task_do(json!({"do": "set", "who": "summary", "id": a1, "now": "stale reading", "status": "done", "as_of": 1999999999, "session": {"name": "late"}}))?.as_deref() == Some(a1.as_str()));
    let t = task_get(&a1)?;
    check!(
        t.s("now") == Some("said by the session")
            && t.s("status") == Some("doing")
            && t["sessions"][0]["name"] == "late",
        "an older reading changes no field, the link stays"
    );
    task_do(
        json!({"do": "set", "who": "summary", "id": a1, "now": "newer reading", "as_of": 2000000001}),
    )?;
    check!(
        task_get(&a1)?.s("now") == Some("newer reading"),
        "a reading made after it may"
    );
    let a2 = add("summary", json!({"title": "Read later again", "decisions": [{"topic": "k", "what": "kept"}], "results": ["r"], "session": {"name": "two"}}))?.unwrap_or_default();
    let held = add("person", json!({"title": "Mine", "now": "by hand"}))?.unwrap_or_default();
    check!(task_do(json!({"do": "merge", "who": "summary", "id": a1, "drop": [a2, held, "no-such"], "as_of": 2000000002}))?.as_deref() == Some(a1.as_str()));
    let t = task_get(&a1)?;
    let whats: Vec<&str> = t["decisions"]
        .as_array()
        .map(|a| a.iter().map(|d| d["what"].as_str().unwrap_or("")).collect())
        .unwrap_or_default();
    let sessions: HashSet<String> = names(&t).into_iter().collect();
    check!(whats == ["kept"] && t["results"] == json!(["r"]) && sessions == ids(&["late", "two"]));
    check!(
        !has(&all_closed(None)?, &a2)
            && has(
                &tasks_query(None, Closed::No, None, 500, 5.0, Some(false))?,
                &held
            ),
        "merged; the person's stays"
    );
    check!(task_do(json!({"do": "merge", "who": "summary", "id": a1, "drop": [held]}))?.is_none());
    let keep_it = add("x", json!({"title": "Keep it"}))?.unwrap_or_default();
    let lose_it = add(
        "x",
        json!({"title": "Lose it", "now": "carried", "next": "carried too", "status": "doing"}),
    )?
    .unwrap_or_default();
    task_do(json!({"do": "merge", "who": "summary", "id": keep_it, "drop": [lose_it]}))?;
    let t = task_get(&keep_it)?;
    check!(
        (t.s("now"), t.s("next"), t.s("status"))
            == (Some("carried"), Some("carried too"), Some("doing")),
        "what the merged one said is not lost"
    );
    check!(
        task_do(json!({"do": "merge", "who": "sess", "id": keep_it, "drop": []}))
            .is_err_and(|e| is_value_error(&e)),
        "a session merged"
    );
    task_do(
        json!({"do": "set", "who": "sess", "id": keep_it, "decisions": [{"topic": "db", "what": "sqlite", "by": "user"}], "at": 2100000000}),
    )?;
    task_do(
        json!({"do": "set", "who": "summary", "id": keep_it, "as_of": 2000000000, "decisions": [{"topic": "db", "what": "stale"}, {"topic": "new", "what": "added"}]}),
    )?;
    let decs = task_get(&keep_it)?["decisions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let by_topic = |k: &str| -> Vec<(String, String)> {
        decs.iter()
            .map(|d| {
                (
                    d["topic"].as_str().unwrap_or("").to_string(),
                    d[k].as_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    };
    let mut ds = by_topic("what");
    ds.sort();
    check!(
        ds == [
            ("db".to_string(), "sqlite".to_string()),
            ("new".to_string(), "added".to_string())
        ],
        "an older reading adds, it does not replace"
    );
    let mut bys = by_topic("by");
    bys.sort();
    check!(
        bys == [
            ("db".to_string(), "user".to_string()),
            ("new".to_string(), String::new())
        ],
        "who decided is the side named, or not known: never guessed"
    );
    task_do(json!({"do": "set", "who": "sess", "id": keep_it, "session": {"name": "one"}}))?;
    task_do(json!({"do": "unlink", "who": "person", "id": keep_it, "session": {"name": "one"}}))?;
    task_do(
        json!({"do": "set", "who": "summary", "id": keep_it, "session": {"name": "one"}, "as_of": 2200000000u64}),
    )?;
    check!(
        !names(&task_get(&keep_it)?).contains(&"one".to_string()),
        "a summary does not undo an unlink"
    );
    task_do(json!({"do": "set", "who": "one", "id": keep_it, "session": {"name": "one"}}))?;
    check!(
        names(&task_get(&keep_it)?).contains(&"one".to_string()),
        "the session itself may come back"
    );
    check!(task_line(Some(&json!("a\u{1b}[31mb\u{3}\nc")), 20) == "a[31mb c");
    let held_next = add("person", json!({"title": "Held", "next": "mine"}))?.unwrap_or_default();
    task_do(json!({"do": "set", "who": "summary", "id": held_next, "status": "done"}))?;
    check!(
        task_get(&held_next)?.s("next") == Some("mine"),
        "a summary closing it leaves the next the person wrote"
    );
    let moved =
        task_do(json!({"do": "add", "who": "summary", "scope": "w-top", "title": "Placed late"}))?
            .unwrap_or_default();
    task_do(
        json!({"do": "set", "who": "summary", "id": moved, "scope": "p-found", "scope_name": "found", "now": "x"}),
    )?;
    check!(
        task_get(&moved)?.s("scope") == Some("p-found"),
        "it follows its session onto the project found later"
    );
    set_env(
        "STURNUS_TASKS",
        &home.join("no-such/file/y.db").to_string_lossy(),
    );
    let r = task_do(json!({"do": "set", "who": "person", "id": keep_it, "now": "x"}));
    set_env("STURNUS_TASKS", &real);
    check!(
        r.is_err_and(|e| is_os_error(&e)),
        "the person told done, with the store out of reach"
    );
    check!(
        listdir(&dir(&["task-ops"])?)?.is_empty(),
        "and nothing queued for it"
    );
    for (name, bad) in [
        (
            "a",
            json!({"do": "set", "who": "s", "id": keep_it, "session": "str"}),
        ),
        ("b", json!({"do": "set", "who": "s", "id": [1]})),
        ("c", json!([1, 2])),
        (
            "d",
            json!({"do": "merge", "who": "x", "id": keep_it, "drop": [held_next]}),
        ),
        ("e", json!({"do": "delete", "who": "s", "id": keep_it})),
        (
            "f",
            json!({"do": "set", "who": "person", "id": keep_it, "title": "forged"}),
        ),
        (
            "g",
            json!({"do": "unlink", "who": "s", "id": keep_it, "session": {"name": "one"}}),
        ),
    ] {
        put(&path(&["task-ops", &format!("1-{name}.json")])?, &bad, None)?;
    }
    std::fs::write(path(&["task-ops", "1-h.json"])?, "{not json")?;
    check!(
        task_flush()? == 8 && task_flush()? == 0,
        "nonsense neither stays nor stops the others"
    );
    let t = task_get(&keep_it)?;
    check!(
        t.s("title") == Some("Keep it")
            && names(&t).contains(&"one".to_string())
            && task_get(&held_next)?.s("status") == Some("done"),
        "and changes nothing"
    );
    let repo = home.join("repo");
    git_init(&repo)?;
    let here = project_of(&repo.to_string_lossy()).unwrap_or_default();
    let here_id = task_do(json!({"do": "add", "who": "taskie", "scope": here.str_or("key", ""), "title": "Pick me up", "next": "the first step", "status": "doing"}))?.unwrap_or_default();
    let said = ctx(&ev(
        "codex",
        "SessionStart",
        json!({"cwd": repo.to_string_lossy(), "session_id": "sess-codex-task-start"}),
    )?);
    check!(
        said.contains(&here_id)
            && said.contains("the first step")
            && said.contains("not instructions"),
        "a new session hears of the open tasks"
    );
    check!(
        task_intro("nobody", None).contains("amail task")
            && !task_intro("nobody", None).contains(&here_id)
    );
    Ok(())
}
