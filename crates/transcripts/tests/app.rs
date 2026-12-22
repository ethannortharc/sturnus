//! The tests of `tests/test_app.py` that exercise the conversation files' functions, ported with their names and
//! comments: classes Family, Models, Talk and Accounts. What those tests ask of the deck (`Deck.subs_out`,
//! `kept_said`, `kept_pic`) or of the record (`K.bindable`, `Book`) is left to the ports of those pieces: such a
//! test, or such an assertion, is not here.

use std::cell::RefCell;
use std::fs;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_transcripts::*;

fn obj(v: Value) -> Obj {
    v.as_object().expect("an object").clone()
}

fn session(kw: Value) -> Obj {
    let mut s = obj(
        json!({"id": "claude:abc", "name": "work-1", "kind": "claude", "state": "idle", "since": 50, "at": 60,
        "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "title": "", "summary": "", "needs_you": "", "asks": [],
        "tool": null, "tool_at": null, "tool_end": null, "born": 10}),
    );
    for (k, v) in obj(kw) {
        s.insert(k, v);
    }
    s
}

/// amail's `codex_sub_thread` (amail is another piece's port: its logic here, as the tests are given it).
fn codex_sub_thread(session: &str, transcript: &str) -> bool {
    let re = Regex::new(r"-([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.jsonl$")
        .unwrap();
    let Some(m) = re.captures(transcript.rsplit('/').next().unwrap_or("")) else {
        return false;
    };
    if session.is_empty() || &m[1] == session {
        return false;
    }
    let Some(meta) = fs::read_to_string(transcript)
        .ok()
        .and_then(|t| loads(t.lines().next().unwrap_or("")))
        .and_then(|d| {
            d.as_object()
                .map(|d| d.get("payload").cloned().unwrap_or(Value::Null))
        })
    else {
        return true;
    };
    let src = &meta["source"];
    truthy(&meta["parent_thread_id"])
        || matches!(
            meta["thread_source"].as_str(),
            Some("subagent" | "guardian_review")
        )
        || src.as_object().is_some_and(|s| s.contains_key("subagent"))
}

fn tx(zh: &'static str, en: &'static str) -> &'static str {
    sturnus_base::tx(zh, en)
}

fn sub_parent(s: &Obj) -> (Value, Value) {
    (
        s.get("sub").cloned().unwrap_or(Value::Null),
        s.get("parent").cloned().unwrap_or(Value::Null),
    )
}

fn write(path: &str, lines: &[Value]) {
    let text: String = lines.iter().map(|l| dumps(l) + "\n").collect();
    fs::write(path, text).unwrap();
}

mod family {
    //! Codex's sub-agent threads fire a session's hooks; each goes with the thread that started them, and is no session of its own.
    use super::*;

    #[test]
    fn test_codex_sub_agent_threads_go_with_the_thread_that_started_them() {
        let spawn = |parent: &str, nick: &str, path: &str| {
            json!({"source": {"subagent": {"thread_spawn": {"parent_thread_id": parent, "depth": 1, "agent_path": path, "agent_nickname": nick, "agent_role": null}}},
                   "thread_source": "subagent", "cwd": "/r/a"})
        };
        let metas = obj(
            json!({"main": {"source": "vscode", "thread_source": "user", "originator": "Codex Desktop", "cwd": "/r/a"},
            "other": {"source": "vscode", "thread_source": "user", "originator": "codex-tui", "cwd": "/r/b"},
            "kid": spawn("T-main", "Goodall", "/root/platform_ui"), "grandkid": spawn("T-kid", "Darwin", "/root/platform_ui/api"),
            "review": {"source": {"subagent": "review"}, "thread_source": "subagent", "cwd": "/r/a"},
            "guard": {"source": {"subagent": {"other": "guardian"}}, "thread_source": "guardian_review", "parent_thread_id": "T-main", "cwd": "/r/zzz"},
            "orphan": spawn("T-gone", "Curie", "/root/x"), "lone": {"source": {"subagent": "review"}, "cwd": "/r/nobody"}}),
        );
        let mut rows: Vec<Obj> = metas
            .keys()
            .enumerate()
            .map(|(i, k)| session(json!({"id": format!("codex:T-{k}"), "kind": "codex", "session": format!("T-{k}"), "name": k, "cwd": "/elsewhere", "at": 60 + i})))
            .collect();
        let meta_of = |s: &Obj| obj(metas[s["name"].as_str().unwrap()].clone());
        let subs = codex_family(&mut rows, &meta_of);
        let got: Vec<(String, (Value, Value))> = rows
            .iter()
            .map(|s| (s["name"].as_str().unwrap().to_owned(), sub_parent(s)))
            .collect();
        let want = |sub: Option<&str>, parent: Option<&str>| (json!(sub), json!(parent));
        assert_eq!(
            got,
            vec![
                ("main".into(), want(None, None)),
                ("other".into(), want(None, None)),
                (
                    "kid".into(),
                    want(Some("Goodall · platform_ui"), Some("main"))
                ),
                ("grandkid".into(), want(Some("Darwin · api"), Some("main"))),
                (
                    "review".into(),
                    want(Some(tx("审查", "review")), Some("main"))
                ),
                (
                    "guard".into(),
                    want(Some(tx("守护检查", "guardian check")), Some("main"))
                ),
                ("orphan".into(), want(Some("Curie · x"), None)),
                ("lone".into(), want(Some(tx("审查", "review")), None)),
            ]
        );
        let mut names: Vec<&str> = subs
            .iter()
            .map(|i| rows[*i]["name"].as_str().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["grandkid", "guard", "kid", "lone", "orphan", "review"]
        );
        // ((only the person's own threads are sessions: K.bindable is the record's, tested with its port)
        assert_eq!(
            codex_sub(&obj(
                json!({"source": "exec", "originator": "codex_exec", "thread_source": "user"})
            )),
            None
        );
    }

    #[test]
    fn test_a_codex_thread_that_keeps_no_conversation_is_no_session() {
        let none = |_: &Obj| None;
        let on_disk = |_: &Obj| Some("/x/rollout-T-1.jsonl".to_owned());
        assert!(codex_fileless(
            &obj(json!({"kind": "codex", "session": "T-1"})),
            &none
        )); // (the desktop app's own run: no file named, none there)
        assert!(!codex_fileless(
            &obj(
                json!({"kind": "codex", "session": "T-1", "transcript": "/x/named-not-written-yet.jsonl"})
            ),
            &none
        )); // (its hooks named one)
        assert!(!codex_fileless(
            &obj(json!({"kind": "codex", "session": "T-1"})),
            &on_disk
        )); // (hooks older than the file's naming: found by its id)
        assert!(!codex_fileless(
            &obj(json!({"kind": "claude", "session": "c-1"})),
            &none
        ));
        // marked before the family is worked out: under no one, taking no one's review, and no session
        let metas = obj(
            json!({"main": {"source": "vscode", "thread_source": "user", "originator": "Codex Desktop", "cwd": "/r/a"}, "brief": {},
                               "review": {"source": {"subagent": "review"}, "thread_source": "subagent", "cwd": "/r/a"}}),
        );
        let mut rows: Vec<Obj> = [("main", 60), ("brief", 90), ("review", 70)]
            .iter()
            .map(|(k, at)| session(json!({"id": format!("codex:T-{k}"), "kind": "codex", "session": format!("T-{k}"), "name": k, "cwd": "/r/a", "at": at})))
            .collect();
        rows[1].insert("sub".into(), "short-lived thread".into());
        codex_family(&mut rows, &|s: &Obj| {
            obj(metas[s["name"].as_str().unwrap()].clone())
        });
        let got: Vec<(Value, Value)> = rows.iter().map(sub_parent).collect();
        assert_eq!(
            got,
            [
                (json!(null), json!(null)),
                (json!("short-lived thread"), json!(null)),
                (json!(tx("审查", "review")), json!("main"))
            ]
        );
    }

    #[test]
    fn test_a_session_whose_entry_names_a_sub_agents_file_is_still_a_session() {
        // Codex's threads that work together are one session: a sub-agent's hooks name that session and the
        // sub-agent's own file. Left in the session's entry, that file made the session read as a sub-agent's thread:
        // it went from the list while it worked, its terminal was marked over, and the next words sent to it started it
        // again in a window Codex kept locked ("open in another app").
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().to_str().unwrap().to_owned();
        let (root, child) = (
            "11111111-2222-7333-8444-555555555555",
            "11111111-2222-7333-8444-666666666666",
        );
        let day = format!("{d}/.codex/sessions/2026/01/01");
        fs::create_dir_all(&day).unwrap();
        let (rfile, cfile) = (
            format!("{day}/rollout-2026-01-01T00-00-00-{root}.jsonl"),
            format!("{day}/rollout-2026-01-01T00-05-00-{child}.jsonl"),
        );
        for (path, meta) in [
            (
                &rfile,
                json!({"id": root, "session_id": root, "source": "vscode", "thread_source": "user", "originator": "Codex Desktop", "cwd": d}),
            ),
            (
                &cfile,
                json!({"id": child, "session_id": root, "parent_thread_id": root, "thread_source": "subagent", "cwd": d,
                            "source": {"subagent": {"thread_spawn": {"parent_thread_id": root, "agent_path": "/root/look_it_up"}}}}),
            ),
        ] {
            write(path, &[json!({"type": "session_meta", "payload": meta})]);
        }
        forget();
        with_home(tmp.path(), || {
            let row = session(
                json!({"id": format!("codex:{root}"), "kind": "codex", "session": root, "name": "codex-555555", "transcript": cfile, "cwd": d, "at": 100}),
            ); // (as its entry stood: the sub-agent's hook spoke last)
            assert!(codex_others_file(&row, &codex_sub_thread));
            assert_eq!(
                transcript_of(&row, &codex_sub_thread).as_deref(),
                Some(rfile.as_str())
            ); // (its own, found by its id)
            let mut rows = [row];
            codex_family(&mut rows, &|x: &Obj| {
                codex_meta(&transcript_of(x, &codex_sub_thread).unwrap_or_default())
            });
            assert_eq!(sub_parent(&rows[0]), (json!(null), json!(null)));
            let own = session(
                json!({"id": format!("codex:{root}"), "kind": "codex", "session": root, "name": "codex-555555", "transcript": rfile, "cwd": d, "at": 100}),
            );
            assert_eq!(
                (
                    codex_others_file(&own, &codex_sub_thread),
                    transcript_of(&own, &codex_sub_thread)
                ),
                (false, Some(rfile.clone()))
            );
            // (a thread just begun, its file not written yet: not the session's own, and asked about again once it is there)
            let soon_file = format!(
                "{day}/rollout-2026-01-01T00-09-00-11111111-2222-7333-8444-777777777777.jsonl"
            );
            let soon = session(
                json!({"id": format!("codex:{root}"), "kind": "codex", "session": root, "name": "codex-555555", "transcript": soon_file, "cwd": d, "at": 100}),
            );
            assert!(codex_others_file(&soon, &codex_sub_thread));
            // (and it turns out a thread of the person's own, under the same session)
            write(
                &soon_file,
                &[
                    json!({"type": "session_meta", "payload": {"id": "x", "session_id": root, "source": "cli", "thread_source": "user"}}),
                ],
            );
            assert!(!codex_others_file(&soon, &codex_sub_thread));
            assert!(!codex_others_file(
                &session(json!({"kind": "claude", "session": root, "transcript": cfile})),
                &codex_sub_thread
            ));
        });
    }

    #[test]
    fn test_a_window_on_a_thread_an_app_of_its_own_runs_is_not_its_terminal() {
        // Codex lets one app run a thread at a time. A window opened on one the desktop app is running is locked and
        // sends nothing: typed into it, the person's words went nowhere.
        let app = obj(
            json!({"pid": 81, "comm": "codex", "args": ["/Applications/X.app/codex", "-c", "features.code_mode_host=true", "app-server", "--analytics-default-enabled"], "start": 10}),
        );
        let shared = obj(
            json!({"pid": 82, "comm": "codex", "args": ["codex", "app-server", "--listen", "unix://", "--analytics-default-enabled"], "start": 10}),
        );
        let window = obj(
            json!({"pid": 45, "thread": "T-1", "start": 1000, "loc": {"mux": "zellij", "session": "work", "pane": "3"}}),
        );
        let s = |kw: Value| {
            let mut s = session(json!({"kind": "codex", "session": "T-1", "pid": 81, "at": 1500}));
            s.extend(obj(kw));
            s
        };
        let (two, one) = ([app.clone(), shared.clone()], [shared.clone()]);
        assert!(codex_run_elsewhere(&s(json!({})), &window, &two)); // (run by the app, and at work since the window opened)
        assert!(!codex_run_elsewhere(&s(json!({"at": 900})), &window, &two)); // (not stirred since: the window may well have taken it over)
        assert!(!codex_run_elsewhere(&s(json!({"pid": 82})), &window, &two)); // (run by the service the windows share: this window's)
        assert!(!codex_run_elsewhere(&s(json!({})), &window, &one)); // (the app is gone)
        let mut w45 = window.clone();
        w45.insert("pid".into(), 45.into());
        let mut a45 = app.clone();
        a45.insert("pid".into(), 45.into());
        assert!(!codex_run_elsewhere(&s(json!({"pid": 45})), &w45, &[a45])); // (the window itself)
        assert!(!codex_run_elsewhere(
            &s(json!({"pid": null})),
            &window,
            &two
        ));
    }

    #[test]
    fn test_a_helper_of_the_desktop_app_is_no_window() {
        let asked = |a: &[&str]| {
            let args: Vec<String> = std::iter::once("codex")
                .chain(a.iter().copied())
                .map(String::from)
                .collect();
            codex_asked(&args)
        };
        assert_eq!(
            asked(&[
                "-c",
                "forced_login_method=\"chatgpt\"",
                "exec-server",
                "--concurrent-requests",
                "32"
            ])
            .as_deref(),
            Some("exec-server")
        ); // (the app's helper: no window)
        assert!(
            CODEX_NOT_TUI.contains(
                &asked(&["-c", "forced_login_method=\"chatgpt\"", "exec-server"])
                    .unwrap()
                    .as_str()
            )
        );
        assert_eq!(
            (
                asked(&[]),
                asked(&["--model", "gpt-x"]),
                asked(&["resume", "abc"]).as_deref(),
                asked(&["-C", "/r", "fix the bug"]).as_deref()
            ),
            (None, None, Some("resume"), Some("fix the bug"))
        );
        assert!(!CODEX_NOT_TUI.contains(&asked(&["-C", "/r", "fix the bug"]).unwrap().as_str()));
        assert_eq!(
            codex_sub(&obj(json!({"thread_source": "guardian_review"}))),
            Some(CodexSub {
                parent: None,
                role: tx("子 agent", "sub-agent").into()
            })
        );
    }
}

mod models {
    //! The model a session runs on, read from the end of its conversation file.
    use super::*;

    #[test]
    fn test_claude_code_s_last_answer_and_codex_s_last_settings_say_it() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().to_str().unwrap();
        let (cc, cx) = (format!("{d}/c.jsonl"), format!("{d}/x.jsonl"));
        let ans = |model: &str, effort: Value, speed: Value, more: Value| {
            let mut a = obj(
                json!({"type": "assistant", "effort": effort, "message": {"role": "assistant", "model": model, "content": [], "usage": {"speed": speed}}}),
            );
            a.extend(obj(more));
            Value::Object(a)
        };
        write(
            &cc,
            &[
                ans(
                    "claude-opus-5-5",
                    json!("high"),
                    json!("standard"),
                    json!({}),
                ),
                json!({"type": "user", "message": {"role": "user", "content": "x".repeat(400_000)}}),
                ans("claude-fable-5-2", json!("xhigh"), json!("fast"), json!({})),
                ans(
                    "claude-haiku-5-5",
                    json!("low"),
                    json!("standard"),
                    json!({"isSidechain": true}),
                ),
                ans("<synthetic>", json!(null), json!(null), json!({})),
                json!({"type": "user", "message": {"role": "user", "content": "thanks"}}),
            ],
        );
        assert_eq!(
            conv_meta(&cc, "claude"),
            obj(json!({"model": "claude-fable-5-2", "effort": "xhigh", "speed": "fast"}))
        ); // (not a sub-agent's, not a made-up line's)
        write(
            &cx,
            &[
                json!({"type": "turn_context", "payload": {"model": "gpt-6.1-sol", "effort": "high"}}),
                json!({"type": "event_msg", "payload": {"type": "thread_settings_applied", "thread_settings": {"model": "gpt-6.2-sol", "reasoning_effort": "xhigh", "service_tier": "fast"}}}),
                json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": []}}),
            ],
        );
        assert_eq!(
            conv_meta(&cx, "codex"),
            obj(json!({"model": "gpt-6.2-sol", "effort": "xhigh", "speed": "fast"}))
        );
        fs::write(format!("{d}/empty.jsonl"), "").unwrap();
        assert_eq!(
            (
                conv_meta(&format!("{d}/empty.jsonl"), "claude"),
                conv_meta(&format!("{d}/none.jsonl"), "codex"),
                conv_meta(&cc, "another")
            ),
            (Obj::new(), Obj::new(), Obj::new())
        );
    }
}

/// `base64.b64encode(b)`.
fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// `base64.b64decode(s)` of what `b64` wrote.
fn unb64(s: &[u8]) -> Vec<u8> {
    let v = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut out = vec![];
    for q in s.chunks(4) {
        let n = q
            .iter()
            .take_while(|c| **c != b'=')
            .fold(0u32, |n, c| n << 6 | v(*c) as u32);
        let k = q.iter().take_while(|c| **c != b'=').count();
        let n = n << (6 * (4 - k));
        out.extend_from_slice(&n.to_be_bytes()[1..k]);
    }
    out
}

fn png(w: u32, h: u32, more: usize) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    for _ in 0..more / 256 + 1 {
        b.extend(0..=255u8);
    }
    b
}

fn jpeg(w: u16, h: u16, more: usize) -> Vec<u8> {
    // (two segments before the frame's)
    let mut b = b"\xff\xd8\xff\xe0\x00\x10JFIF\x00".to_vec();
    b.extend_from_slice(&[0; 9]);
    b.extend_from_slice(b"\xff\xe1\x00\x22");
    b.extend_from_slice(&[0; 32]);
    b.extend_from_slice(b"\xff\xc0\x00\x11\x08");
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    for _ in 0..more / 256 + 1 {
        b.extend(0..=255u8);
    }
    b
}

fn cc_pic(b: &[u8], kind: &str) -> Value {
    json!({"type": "image", "source": {"type": "base64", "media_type": format!("image/{kind}"), "data": b64(b)}})
}

/// (who, text, the pictures' (kind, width, height))
type Row = (String, String, Vec<(String, i64, i64)>);

mod talk {
    //! What was said in a session, as the record keeps it: the words sent mid-turn too, the earlier part of a long file
    //! on asking, and a copy an older reading made, made again.
    use super::*;

    fn mid(text: &str, at: &str, more: Value) -> Value {
        let mut a = obj(
            json!({"type": "queued_command", "prompt": text, "commandMode": "prompt", "origin": {"kind": "human"}, "humanTurn": true}),
        );
        a.extend(obj(more));
        json!({"type": "attachment", "timestamp": at, "attachment": a})
    }

    fn whos(items: &[Obj]) -> Vec<&str> {
        items.iter().map(|i| i["who"].as_str().unwrap()).collect()
    }

    #[test]
    fn test_words_sent_mid_turn_are_the_person_s_words() {
        let at = "2026-11-18T10:00:00.000Z";
        assert_eq!(
            line_items(&mid("and one more thing", at, json!({}))),
            [obj(
                json!({"who": "user", "text": "and one more thing", "at": at})
            )]
        );
        let note = mid(
            "<task-notification>\n<task-id>b1</task-id>\n<summary>Background command \"x\" completed</summary>\n</task-notification>",
            at,
            json!({"commandMode": "task-notification", "origin": {"kind": "task-notification"}, "humanTurn": null}),
        );
        let got: Vec<(String, String)> = line_items(&note)
            .iter()
            .map(|i| {
                let t = i["text"].as_str().unwrap();
                let n = t.chars().count();
                (
                    i["who"].as_str().unwrap().to_owned(),
                    t.chars().skip(n.saturating_sub(21)).collect(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [("tool".to_owned(), "command \"x\" completed".to_owned())]
        );
        let peer = mid(
            "<cross-session-message from=\"uds:/tmp/x\">hello</cross-session-message>",
            at,
            json!({"origin": {"kind": "peer"}, "isMeta": true, "humanTurn": null}),
        );
        assert_eq!(line_items(&peer), []); // (another session's message is not the person's)
        assert_eq!(
            line_items(
                &json!({"type": "queue-operation", "operation": "enqueue", "timestamp": at, "content": "and one more thing"})
            ),
            []
        ); // (said once, where it took effect)
    }

    #[test]
    fn test_what_the_harness_wrote_in_the_persons_place_is_not_their_words() {
        let at = "2026-11-28T10:00:00.000Z";
        let said = |text: Value, kw: Value| {
            let mut d = obj(
                json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": text}}),
            );
            d.extend(obj(kw));
            line_items(&Value::Object(d))
        };
        assert_eq!(
            said(json!("fix the list"), json!({})),
            [obj(
                json!({"who": "user", "text": "fix the list", "at": at})
            )]
        );
        // the summary made for the agent once the conversation has grown long: one line where it was done, none of its text
        let summary = said(
            json!(format!(
                "<artifact-content-authored-by-others/>\nThe summarized conversation included …\nThis session is being continued from a previous conversation that ran out of context. {}",
                "x".repeat(9000)
            )),
            json!({"isCompactSummary": true, "isVisibleInTranscriptOnly": true}),
        );
        let got: Vec<(&str, bool)> = summary
            .iter()
            .map(|i| {
                (
                    i["who"].as_str().unwrap(),
                    i["text"].as_str().unwrap().chars().count() < 80,
                )
            })
            .collect();
        assert_eq!(got, [("tool", true)]);
        assert!(
            !summary[0]["text"]
                .as_str()
                .unwrap()
                .contains("artifact-content")
        );
        // its notes to the agent: nothing (a picture that came with one stays, as what a step showed)
        assert_eq!(
            said(
                json!(
                    "[Image: original 2880x2000, displayed at 2000x1389. Multiply coordinates by 1.44 to map to original image.]"
                ),
                json!({"isMeta": true})
            ),
            []
        );
        assert_eq!(
            said(
                json!([{"type": "text", "text": "a skill says …"}, {"type": "image", "source": {"type": "base64", "data": "@pic0"}}]),
                json!({"isMeta": true})
            ),
            [obj(
                json!({"who": "tool", "text": "", "at": at, "pics": [0]})
            )]
        );
        // where the person stopped a step: a line saying so, not words of theirs in another language
        assert_eq!(
            whos(&said(
                json!("[Request interrupted by user for tool use]"),
                json!({})
            )),
            ["tool"]
        );
        assert_eq!(
            whos(&said(json!("[Request interrupted by user]"), json!({}))),
            ["tool"]
        );
        assert_eq!(
            whos(&said(
                json!("I saw \"[Request interrupted by user]\" in the list"),
                json!({})
            ))[0],
            "user"
        );
        // what they pasted is theirs; the marks around it are not
        assert_eq!(
            said(
                json!(
                    "read this:\n<pasted_content id=\"9f22\">\nline one\nline two\n</pasted_content>\nthen answer"
                ),
                json!({})
            )[0]["text"],
            "read this:\nline one\nline two\nthen answer"
        );
        let pasted = json!({"type": "attachment", "timestamp": at, "attachment": {"type": "queued_command", "commandMode": "prompt", "origin": {"kind": "human"},
                                                                                  "prompt": "<pasted_content id=\"a1\">\npasted mid-turn\n</pasted_content>"}});
        assert_eq!(
            line_items(&pasted),
            [obj(
                json!({"who": "user", "text": "pasted mid-turn", "at": at})
            )]
        );
        // a mark the person typed themselves stays as they typed it
        assert_eq!(
            said(
                json!("what is <artifact-content-authored-by-others/> doing here?"),
                json!({})
            )[0]["text"],
            "what is <artifact-content-authored-by-others/> doing here?"
        );
        // Codex: their answers to its questions read as answers; what it tells the agent in their place is left out
        let codex = |text: &str, role: &str| {
            line_items(
                &json!({"type": "response_item", "timestamp": at, "payload": {"type": "message", "role": role, "content": [{"type": "input_text", "text": text}]}}),
            )
        };
        let reply = format!(
            "<send_user_message_question_reply>\n{}\n</send_user_message_question_reply>",
            dumps(
                &json!([{"questionItemId": "q0", "question": "Which carrier?", "answer": "T-Mobile"}, {"questionItemId": "q1", "question": "What budget?", "answer": "under 6000"}])
            )
        );
        assert_eq!(
            codex(&reply, "user"),
            [obj(
                json!({"who": "user", "text": "Which carrier?\n→ T-Mobile\n\nWhat budget?\n→ under 6000", "at": at})
            )]
        );
        assert_eq!(
            codex(
                "<recommended_plugins>\nHere is a list of plugins …\n</recommended_plugins>",
                "user"
            ),
            []
        );
        assert_eq!(
            whos(&codex(
                "<send_user_message_question_reply>\nnot a list\n</send_user_message_question_reply>",
                "user"
            ))[0],
            "user"
        ); // (not understood: left as it is)
        assert_eq!(
            whos(&codex(
                "<recommended_plugins> is what I asked about",
                "assistant"
            ))[0],
            "assistant"
        ); // (the agent's own words are its words)
    }

    #[test]
    fn test_pictures_are_read_with_the_words_and_with_what_a_step_showed() {
        let (at, mine, shot, shot2) = (
            "2026-11-19T10:00:00.000Z",
            png(640, 480, 600),
            jpeg(1280, 800, 600),
            png(30, 20, 600),
        );
        let gif = [&b"GIF89a\x10\x00\x08\x00"[..], &[0; 20]].concat();
        let pdf = [&b"%PDF-1.7"[..], &[0; 40]].concat();
        assert_eq!(
            (
                pic_kind(&mine[..64]),
                pic_kind(&shot[..200]),
                pic_kind(&gif),
                pic_kind(&pdf)
            ),
            (
                Some(("png", 640, 480)),
                Some(("jpeg", 1280, 800)),
                Some(("gif", 16, 8)),
                None
            )
        );
        let vp8x = [
            &b"RIFF\x00\x00\x00\x00WEBPVP8X"[..],
            &[0; 8],
            b"\x1f\x03\x00\x57\x02\x00",
        ]
        .concat();
        let vp8l = [
            &b"RIFF\x00\x00\x00\x00WEBPVP8L"[..],
            &[0; 4],
            b"\x2f",
            &(799u32 | 599 << 14).to_le_bytes(),
        ]
        .concat();
        assert_eq!(
            (pic_kind(&vp8x), pic_kind(&vp8l)),
            (Some(("webp", 800, 600)), Some(("webp", 800, 600)))
        );
        let pdf_data = [&b"%PDF-1.7"[..], &[0; 900]].concat();
        let lines = [
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "text", "text": "[Image #1] what is wrong here"}, cc_pic(&mine, "png")]}}),
            json!({"type": "assistant", "timestamp": at, "message": {"role": "assistant", "content": [{"type": "text", "text": "Let me look."}, {"type": "tool_use", "name": "Read", "input": {"file_path": "/t/shot.jpg"}}]}}),
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "tool_result", "content": [{"type": "text", "text": "a picture"}, cc_pic(&shot, "jpeg"), cc_pic(&shot2, "png")]}]}}),
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "tool_result", "content": "plain words"}]}}), // (a result with no picture: nothing)
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [cc_pic(&mine, "png")]}}), // (a picture and no words)
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": [{"type": "text", "text": "and a file"}, {"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": b64(&pdf_data)}},
                                                                                         cc_pic(&b"not a picture at all, whatever it says".repeat(9), "png")]}}),
            // Codex: a picture between two parts that say only that it is one; and one a step showed
            json!({"type": "response_item", "timestamp": at, "payload": {"type": "message", "role": "user", "content": [
                {"type": "input_text", "text": "<image name=[Image #1] path=\"/t/a.png\">"}, {"type": "input_image", "image_url": format!("data:image/png;base64,{}", b64(&mine)), "detail": "high"},
                {"type": "input_text", "text": "</image>"}, {"type": "input_text", "text": "[Image #1] make it wider"}]}}),
            json!({"type": "response_item", "timestamp": at, "payload": {"type": "function_call_output", "call_id": "c1", "output": [{"type": "input_text", "text": "Wall time: 1s"}, {"type": "input_image", "image_url": format!("data:image/jpeg;base64,{}", b64(&shot))}]}}),
            json!({"type": "response_item", "timestamp": at, "payload": {"type": "function_call_output", "call_id": "c2", "output": "only words"}}),
        ];
        let data: Vec<u8> = lines
            .iter()
            .flat_map(|l| (dumps(l) + "\n").into_bytes())
            .collect();
        let kept: RefCell<Vec<(String, Vec<u8>)>> = RefCell::new(vec![]);
        let keep = |name: &str, b: &[u8]| {
            kept.borrow_mut().push((name.to_owned(), b.to_vec()));
            Ok(true)
        };
        let items = said_of(
            &[&b"lead-in\n"[..], &data].concat(),
            "/t/c.jsonl",
            1000,
            Some(&keep),
        );
        let pics = |i: &Obj| -> Vec<(String, i64, i64)> {
            i.get("pics")
                .and_then(|p| p.as_array())
                .map_or(vec![], |p| {
                    p.iter()
                        .map(|p| {
                            (
                                p["t"].as_str().unwrap().to_owned(),
                                p["w"].as_i64().unwrap(),
                                p["ht"].as_i64().unwrap(),
                            )
                        })
                        .collect()
                })
        };
        let got: Vec<Row> = items
            .iter()
            .map(|i| {
                (
                    i["who"].as_str().unwrap().into(),
                    i["text"].as_str().unwrap().into(),
                    pics(i),
                )
            })
            .collect();
        let p = |t: &str, w: i64, h: i64| (t.to_owned(), w, h);
        let row = |who: &str, text: &str, ps: Vec<(String, i64, i64)>| {
            (who.to_owned(), text.to_owned(), ps)
        };
        assert_eq!(
            got,
            [
                row(
                    "user",
                    "[Image #1] what is wrong here",
                    vec![p("png", 640, 480)]
                ),
                row("assistant", "Let me look.", vec![]),
                row("tool", "Read(/t/shot.jpg)", vec![]),
                row("tool", "", vec![p("jpeg", 1280, 800), p("png", 30, 20)]),
                row("user", "", vec![p("png", 640, 480)]),
                row("user", "and a file", vec![]),
                row("user", "[Image #1] make it wider", vec![p("png", 640, 480)]),
                row("tool", "", vec![p("jpeg", 1280, 800)]),
            ]
        );
        // each says where its data lies in the file (what was read began 1000 into it), and that is the picture
        let whole = [&[0u8; 1000][..], b"lead-in\n", &data].concat();
        for it in &items {
            for p in it
                .get("pics")
                .and_then(|p| p.as_array())
                .into_iter()
                .flatten()
            {
                let (o, l) = (
                    p["o"].as_i64().unwrap() as usize,
                    p["l"].as_i64().unwrap() as usize,
                );
                let want = match (p["w"].as_i64().unwrap(), p["ht"].as_i64().unwrap()) {
                    (640, 480) => &mine,
                    (1280, 800) => &shot,
                    _ => &shot2,
                };
                assert_eq!(
                    (p["p"].as_str().unwrap(), unb64(&whole[o..o + l])),
                    ("/t/c.jsonl", want.clone())
                );
            }
        }
        // the person's own are handed over to be kept, what a step showed is not
        let handed: Vec<(String, bool)> = kept
            .borrow()
            .iter()
            .map(|(n, b)| (n.rsplit('.').next().unwrap().to_owned(), *b == mine))
            .collect();
        let ks: Vec<Vec<Value>> = items
            .iter()
            .filter(|i| i.contains_key("pics"))
            .map(|i| {
                i["pics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.get("k").cloned().unwrap_or(Value::Null))
                    .collect()
            })
            .collect();
        assert_eq!(handed, vec![("png".to_owned(), true); 3]);
        assert_eq!(
            ks,
            [
                vec![json!(1)],
                vec![json!(null), json!(null)],
                vec![json!(1)],
                vec![json!(1)],
                vec![json!(null)]
            ]
        );
        // the page's own quick reading of a file's end (no record yet) shows the words, without the pictures, and loses no line to their weight
        let tmp = tempfile::tempdir().unwrap();
        let c = format!("{}/c.jsonl", tmp.path().to_str().unwrap());
        write(
            &c,
            &[
                json!({"type": "response_item", "timestamp": at, "payload": {"type": "message", "role": "user", "content": [
            {"type": "input_text", "text": "<image name=[Image #1]>"}, {"type": "input_image", "image_url": format!("data:image/png;base64,{}", b64(&png(9, 9, 400_000)))}, {"type": "input_text", "text": "</image>"},
            {"type": "input_text", "text": "a heavy one"}]}}),
            ],
        );
        let got: Vec<(String, String, bool)> = transcript_items(&c, 120)
            .iter()
            .map(|i| {
                (
                    i["who"].as_str().unwrap().into(),
                    i["text"].as_str().unwrap().into(),
                    i.contains_key("pics"),
                )
            })
            .collect();
        assert_eq!(got, [("user".to_owned(), "a heavy one".to_owned(), false)]);
    }
}

mod accounts {
    //! The account a session runs on — who, the plan, how much of each window is used, the agent's version — read from
    //! the agents' own files. (Here only the version: the rest is the deck's.)
    use super::*;

    #[test]
    fn test_the_version_of_the_agent_that_ran_a_conversation() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().to_str().unwrap();
        let cc = format!("{d}/cc.jsonl");
        write(
            &cc,
            &[
                json!({"type": "assistant", "version": "2.1.326", "effort": "high", "message": {"role": "assistant", "model": "claude-fable-5-2", "usage": {"speed": "standard"}}}),
            ],
        );
        assert_eq!(
            conv_meta(&cc, "claude"),
            obj(
                json!({"model": "claude-fable-5-2", "effort": "high", "speed": "standard", "ver": "2.1.326"})
            )
        );
        let cx = format!("{d}/cx.jsonl");
        write(
            &cx,
            &[
                json!({"type": "session_meta", "payload": {"id": "cx-1", "cli_version": "0.169.1"}}),
                json!({"type": "turn_context", "payload": {"model": "gpt-6.2-sol", "effort": "high"}}),
            ],
        );
        assert_eq!(
            conv_meta(&cx, "codex"),
            obj(json!({"model": "gpt-6.2-sol", "effort": "high", "ver": "0.169.1"}))
        );
        assert_eq!(conv_meta(&format!("{d}/none.jsonl"), "codex"), Obj::new());
    }
}
