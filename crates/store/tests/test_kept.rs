//! The sessions that last and their workspaces (kept.py): what the deck's rows are bound to, pass after pass.
//!
//!     cargo test -p sturnus-store --test test_kept
//!
//! Everything runs on a temporary file; no deck, no terminal.
//! (Ported from tests/test_kept.py, test for test, with their names and comments. The Python's put stand-ins for
//! zellij and the agents first on the PATH (standin.py); nothing here starts a program, so none is needed.)

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use sturnus_store::py::{eq, mktime};
use sturnus_store::{Book, No, Row, SAID_V, There, nearest, next_at};

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-kept-")
        .tempdir()
        .unwrap();
    let path = std::fs::canonicalize(dir.path()).unwrap().join("b.db");
    let b = Book::new(Some(&path)).unwrap();
    (dir, b)
}

/// A row as the deck collects it: a Claude session idle in pane 3 of group work.
fn row(kw: Value) -> Value {
    let mut s = json!({"id": "claude:c1", "kind": "claude", "session": "c1", "name": "work-1", "state": "idle", "at": 100, "since": 90, "born": 80,
         "home": "/r/sturnus", "cwd": "/r/sturnus", "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "pid": 500, "pid_at": 70,
         "transcript": "/t/c1.jsonl", "title": "", "summary": ""});
    for (k, v) in kw.as_object().unwrap() {
        s[k] = v.clone();
    }
    s
}

fn r() -> Value {
    row(json!({}))
}

fn bind(b: &Book, rows: &[Value], now: f64) -> HashMap<String, String> {
    b.bind(rows, Some(now), 0.0, None).unwrap()
}

fn bind_with(
    b: &Book,
    rows: &[Value],
    now: f64,
    boot: f64,
    there: Option<There<'_>>,
) -> HashMap<String, String> {
    b.bind(rows, Some(now), boot, there).unwrap()
}

fn get(b: &Book, kid: &str) -> Row {
    b.get(kid).unwrap().unwrap()
}

fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// `[(x[f1], x[f2], …) for x in xs]`
fn pick(xs: &Value, fields: &[&str]) -> Value {
    Value::Array(
        xs.as_array()
            .unwrap()
            .iter()
            .map(|x| Value::Array(fields.iter().map(|f| x[*f].clone()).collect()))
            .collect(),
    )
}

/// `assertEqual` as Python has equality: 215 and 215.0 are equal.
#[track_caller]
fn same(a: Value, b: Value) {
    assert!(eq(&a, &b), "\n  left: {a}\n right: {b}");
}

/// `assertRaises(ValueError)`: refused with a No.
#[track_caller]
fn refused<T: std::fmt::Debug>(got: anyhow::Result<T>) {
    let e = got.unwrap_err();
    assert!(e.downcast_ref::<No>().is_some(), "not a No: {e}");
}

mod workspaces {
    use super::*;

    #[test]
    fn test_a_workspace_has_a_name_and_folders_and_the_first_is_its_default() {
        let (_t, b) = book();
        let w = b
            .space_add("Sturnus", &["/r/sturnus", "/r/sturnus-ios"], None, "", None)
            .unwrap();
        let sp = b.spaces().unwrap()[0].clone();
        same(
            json!([sp["id"], sp["name"], pick(&sp["places"], &["path", "main"])]),
            json!([
                w,
                "Sturnus",
                [["/r/sturnus", true], ["/r/sturnus-ios", false]]
            ]),
        );
        b.place_main(&w, "/r/sturnus-ios").unwrap();
        let main: Vec<Value> = b.spaces().unwrap()[0]["places"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["main"] == true)
            .map(|p| p["path"].clone())
            .collect();
        same(json!(main), json!(["/r/sturnus-ios"]));
    }

    #[test]
    fn test_a_folder_is_in_one_workspace_only() {
        let (_t, b) = book();
        b.space_add("A", &["/r/a"], None, "", None).unwrap();
        refused(b.space_add("B", &["/r/a"], None, "", None));
        let w = b.space_add("B", &["/r/b"], None, "", None).unwrap();
        refused(b.place_add(&w, "/r/a"));
        refused(b.space_add("", &["/r/c"], None, "", None));
    }

    #[test]
    fn test_the_nearest_folder_above_decides() {
        let (_t, b) = book();
        let (wide, near) = (
            b.space_add("software", &["/r"], None, "", None).unwrap(),
            b.space_add("Sturnus", &["/r/sturnus"], None, "", None)
                .unwrap(),
        );
        let sp = b.spaces().unwrap();
        assert_eq!(nearest(&sp, "/r/sturnus/web"), Some(near.clone()));
        assert_eq!(nearest(&sp, "/r/sturnus"), Some(near));
        assert_eq!(nearest(&sp, "/r/sturnus-ios"), Some(wide)); // (a name that only starts the same is another folder)
        assert_eq!(nearest(&sp, "/elsewhere"), None);
    }

    #[test]
    fn test_the_default_folder_gone_the_oldest_left_is_it() {
        let (_t, b) = book();
        let w = b.space_add("S", &["/r/a", "/r/b"], None, "", None).unwrap();
        b.place_drop(&w, "/r/a").unwrap();
        same(
            pick(&b.spaces().unwrap()[0]["places"], &["path", "main"]),
            json!([["/r/b", true]]),
        );
    }
}

mod binding {
    use super::*;

    #[test]
    fn test_a_row_first_seen_becomes_a_session_with_its_conversation_and_terminal() {
        let (_t, b) = book();
        let w = b
            .space_add("Sturnus", &["/r/sturnus"], None, "", None)
            .unwrap();
        let got = bind(&b, &[row(json!({"title": "Make sessions last"}))], 200.0);
        let k = get(&b, &got["claude:c1"]);
        same(
            json!([
                k["space"],
                k["folder"],
                k["kind"],
                k["name"],
                k["state"],
                k["title"]
            ]),
            json!([
                w,
                "/r/sturnus",
                "claude",
                "work-1",
                "idle",
                "Make sessions last"
            ]),
        );
        same(
            pick(&k["segs"], &["kind", "conv", "how", "ended"]),
            json!([["claude", "c1", "found", null]]),
        );
        same(
            pick(&k["terms"], &["mux", "grp", "pane", "pid", "ended"]),
            json!([["zellij", "work", "3", 500, null]]),
        );
        assert_eq!(bind(&b, &[r()], 202.0), got); // (the next pass: the same session, nothing new)
        let k = get(&b, &got["claude:c1"]);
        assert_eq!(
            (
                k["segs"].as_array().unwrap().len(),
                k["terms"].as_array().unwrap().len()
            ),
            (1, 1)
        );
    }

    #[test]
    fn test_out_of_sight_for_a_moment_is_not_an_end_but_for_long_is() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        bind(&b, &[], 205.0);
        assert!(get(&b, &kid)["terms"][0]["ended"].is_null());
        same(get(&b, &kid)["state"].clone(), json!("idle"));
        bind(&b, &[r()], 210.0); // (back: the count starts again)
        bind(&b, &[], 215.0);
        bind(&b, &[], 230.0);
        assert!(get(&b, &kid)["terms"][0]["ended"].is_null());
        bind_with(&b, &[], 240.0, 0.0, Some(&|_| Some(false)));
        let k = get(&b, &kid);
        same(
            json!([k["terms"][0]["ended"], k["terms"][0]["why"], k["state"]]),
            json!([215, "closed", "stopped"]),
        );
    }

    #[test]
    fn test_why_a_terminal_ended() {
        let yes = |_: &Row| Some(true);
        let no = |_: &Row| Some(false);
        let cases: [(Option<There<'_>>, f64, &str); 4] = [
            (Some(&yes), 0.0, "exited"),
            (Some(&no), 0.0, "closed"),
            (None, 0.0, "ended"),
            (Some(&yes), 250.0, "restart"),
        ];
        for (there, boot, why) in cases {
            let (_t, b) = book();
            let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
            bind_with(&b, &[], 300.0, boot, there);
            bind_with(&b, &[], 330.0, boot, there);
            same(get(&b, &kid)["terms"][0]["why"].clone(), json!(why));
        }
    }

    #[test]
    fn test_a_restart_ends_it_at_its_last_stir_at_once() {
        let (_t, b) = book();
        let kid = bind(&b, &[row(json!({"at": 180}))], 200.0)["claude:c1"].clone();
        bind_with(&b, &[], 900.0, 600.0, None);
        let t = get(&b, &kid)["terms"][0].clone();
        same(
            json!([t["began"], t["ended"], t["why"]]),
            json!([70, 180, "restart"]),
        ); // (begun with its process, over at its last stir)
    }

    #[test]
    fn test_resumed_in_another_terminal_is_the_same_session_with_a_second_terminal() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        bind_with(&b, &[], 300.0, 0.0, Some(&|_| Some(false)));
        bind_with(&b, &[], 330.0, 0.0, Some(&|_| Some(false)));
        let again = row(
            json!({"loc": {"mux": "tmux", "session": "tmux:st", "pane": "%4", "sock": "/s"}, "pid": 900, "pid_at": 400}),
        );
        assert_eq!(bind(&b, &[again], 500.0)["claude:c1"], kid);
        let k = get(&b, &kid);
        same(
            pick(&k["terms"], &["mux", "pane", "why"]),
            json!([["zellij", "3", "closed"], ["tmux", "%4", ""]]),
        );
        same(
            json!([k["segs"].as_array().unwrap().len(), k["state"]]),
            json!([1, "idle"]),
        );
    }

    #[test]
    fn test_a_cleared_conversation_in_the_same_process_stays_the_session() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let got = bind(
            &b,
            &[row(
                json!({"id": "claude:c2", "session": "c2", "transcript": "/t/c2.jsonl"}),
            )],
            260.0,
        );
        assert_eq!(got, map(&[("claude:c2", &kid)]));
        let k = get(&b, &kid);
        same(
            pick(&k["segs"], &["conv", "how", "ended"]),
            json!([["c1", "found", 260], ["c2", "clear", null]]),
        );
        assert_eq!(k["terms"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn test_another_process_with_another_conversation_is_another_session() {
        let (_t, b) = book();
        let a = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let got = bind(
            &b,
            &[
                r(),
                row(
                    json!({"id": "claude:c2", "session": "c2", "pid": 501, "name": "work-2", "loc": {"mux": "zellij", "session": "work", "pane": "4"}}),
                ),
            ],
            210.0,
        );
        assert_ne!(got["claude:c2"], a);
        assert_eq!(b.all().unwrap().len(), 2);
    }

    #[test]
    fn test_started_for_a_session_it_is_that_session() {
        let (_t, b) = book();
        let kid = b
            .add("Write the notes", "/r/sturnus", "codex", None, "", None)
            .unwrap();
        same(
            json!([get(&b, &kid)["titled"], get(&b, &kid)["state"]]),
            json!([1, "stopped"]),
        );
        b.start("m1", &kid, None).unwrap();
        let window = row(
            json!({"id": "codex-window:77", "kind": "codex", "session": null, "pid": null, "window_pid": 77, "want": kid, "mark": "m1", "transcript": null}),
        );
        assert_eq!(
            bind(&b, &[window], 200.0),
            map(&[("codex-window:77", &kid)])
        ); // (no conversation yet: known by what it was started for)
        let got = bind(
            &b,
            &[row(
                json!({"id": "codex:t1", "kind": "codex", "session": "t1", "pid": null, "window_pid": 77, "want": kid, "mark": "m1", "title": "Something else"}),
            )],
            230.0,
        );
        let k = get(&b, &kid);
        assert_eq!(got, map(&[("codex:t1", &kid)]));
        same(
            json!([
                pick(&k["segs"], &["conv", "how"]),
                k["terms"].as_array().unwrap().len(),
                k["title"]
            ]),
            json!([[["t1", "new"]], 1, "Write the notes"]),
        );
    }

    #[test]
    fn test_another_agent_taking_a_session_on_is_a_handover() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        bind(&b, &[], 300.0);
        bind(&b, &[], 330.0);
        b.start("m2", &kid, None).unwrap();
        let got = bind(
            &b,
            &[row(
                json!({"id": "codex:t9", "kind": "codex", "session": "t9", "pid": null, "window_pid": 88, "want": kid, "mark": "m2"}),
            )],
            400.0,
        );
        let k = get(&b, &kid);
        same(
            json!([
                got["codex:t9"],
                k["kind"],
                pick(&k["segs"], &["kind", "how"])
            ]),
            json!([kid, "codex", [["claude", "found"], ["codex", "handover"]]]),
        );
    }

    #[test]
    fn test_the_conversation_decides_over_what_it_was_started_for() {
        let (_t, b) = book();
        let a = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let other = b.add("Other", "/r/x", "claude", None, "", None).unwrap();
        b.start("m3", &other, None).unwrap();
        assert_eq!(
            bind(&b, &[row(json!({"want": other, "mark": "m3"}))], 210.0)["claude:c1"],
            a
        );
    }

    #[test]
    fn test_what_a_session_s_process_starts_is_not_that_session() {
        let (_t, b) = book();
        let kid = b
            .add("Mine", "/r/sturnus", "claude", None, "", None)
            .unwrap();
        b.start("m1", &kid, None).unwrap();
        let mine = row(json!({"pid": 500, "want": kid, "mark": "m1"}));
        assert_eq!(
            bind(&b, std::slice::from_ref(&mine), 200.0),
            map(&[("claude:c1", &kid)])
        );
        // (an agent started by hand in a terminal that inherited both words: a session of its own)
        let other = row(
            json!({"id": "claude:c9", "session": "c9", "pid": 777, "pid_at": 150, "name": "by-hand", "want": kid, "mark": "m1", "loc": {"mux": "tmux", "session": "tmux:x", "pane": "%9"}}),
        );
        let got = bind(&b, &[mine, other.clone()], 210.0);
        assert_ne!(got["claude:c9"], kid);
        bind(&b, std::slice::from_ref(&other), 300.0);
        bind(&b, std::slice::from_ref(&other), 330.0); // (and with the first one gone, still its own)
        same(
            json!([
                pick(&get(&b, &kid)["segs"], &["conv"]),
                pick(&get(&b, &got["claude:c9"])["segs"], &["conv"])
            ]),
            json!([[["c1"]], [["c9"]]]),
        );
        assert!(
            !bind(&b, &[row(json!({"id": "claude:w", "session": null, "pid": 901, "want": kid, "mark": "never-issued"}))], 340.0).contains_key("claude:w")
        );
    }

    /// New after 0.49.0 (seen on a machine: a session at work in Claude Code was continued as another agent's). A
    /// session started again to go on with the conversation it has is known by that conversation, and the mark the
    /// deck issued for the start stayed unclaimed: the next process seen with it took the session, a run the session
    /// itself started (it inherits the mark), and gave the session its own kind. The mark is that process's from the
    /// pass it is first seen in, however it was known.
    #[test]
    fn test_a_session_gone_on_with_its_conversation_claims_the_mark_it_was_started_with() {
        let (_t, b) = book();
        let kid = b
            .add("Mine", "/r/sturnus", "claude", None, "", None)
            .unwrap();
        b.start("m0", &kid, None).unwrap();
        bind(&b, &[row(json!({"want": kid, "mark": "m0"}))], 200.0);
        // (the machine restarts: its terminal is over)
        bind(&b, &[], 230.0);
        bind(&b, &[], 260.0);
        // (the deck starts it again, to go on with the conversation it has: known by that, not by its mark)
        b.start("m1", &kid, Some(300.0)).unwrap();
        let again = row(json!({"pid": 600, "pid_at": 300, "want": kid, "mark": "m1"}));
        assert_eq!(
            bind(&b, std::slice::from_ref(&again), 310.0),
            map(&[("claude:c1", &kid)])
        );
        // (what it starts inherits both words: seen as a window of another agent, with no conversation yet, and then
        // with one)
        let stray = json!({"id": "codex-window:700", "kind": "codex", "session": null, "name": "Codex · work:3", "state": "idle",
            "at": 400, "since": 400, "cwd": "/r/sturnus", "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "pid": 700,
            "pid_at": 400, "want": kid, "mark": "m1", "unknown": true});
        assert!(!bind(&b, &[again.clone(), stray.clone()], 410.0).contains_key("codex-window:700"));
        // (and in a pass that does not see the session itself)
        assert!(!bind(&b, std::slice::from_ref(&stray), 420.0).contains_key("codex-window:700"));
        let mut talking = stray.clone();
        talking["session"] = json!("chat-9");
        let got = bind(&b, std::slice::from_ref(&talking), 430.0);
        assert_ne!(got["codex-window:700"], kid);
        let k = get(&b, &kid);
        assert_eq!(k["kind"], "claude");
        same(
            pick(&k["segs"], &["kind", "conv"]),
            json!([["claude", "c1"]]),
        );
    }

    /// New after 0.49.0: a conversation filed under another session than the one its process was started for goes
    /// to that one. Seen on a machine: a session just started was called what an older session in another project
    /// was called (Claude Code's own names, `<folder>-xx`), the deck read its first event as that session's next
    /// conversation, and the session the person had started stayed empty; started a second time, it took the second
    /// terminal's conversation, and that terminal was closed.
    #[test]
    fn test_a_conversation_filed_under_another_session_goes_to_the_one_its_process_was_started_for()
    {
        let (_t, b) = book();
        // (the older session, in its terminal since long)
        let old = row(
            json!({"id": "claude:c-old", "session": "c-old", "name": "project-3c", "pid": 7000, "pid_at": 50,
            "loc": {"mux": "tmux", "session": "tmux:shop", "pane": "%1"}}),
        );
        let j = bind(&b, std::slice::from_ref(&old), 100.0)["claude:c-old"].clone();
        // (the person starts a new one: the deck issues a mark for its terminal)
        let k = b.add("Mine", "/r/notes", "claude", None, "", None).unwrap();
        b.start("m1", &k, Some(1000.0)).unwrap();
        // (what 0.49.0 made of its first event: the older session's row, with the new conversation)
        let mixed = row(
            json!({"id": "claude:c-new", "session": "c-new", "name": "project-3c", "pid": 7000, "pid_at": 50,
            "loc": {"mux": "tmux", "session": "tmux:shop", "pane": "%1"}, "transcript": "/t/c-new.jsonl"}),
        );
        assert_eq!(
            bind(&b, std::slice::from_ref(&mixed), 1002.0)["claude:c-new"],
            j
        );
        // (the person, seeing the new session empty, starts it once more, and closes that second terminal)
        b.start("m2", &k, Some(1050.0)).unwrap();
        let second = row(
            json!({"id": "claude:c-two", "session": "c-two", "name": "project-d0", "pid": 7200, "pid_at": 1050,
            "loc": {"mux": "zellij", "session": "notes", "pane": "4"}, "want": k, "mark": "m2", "transcript": "/t/c-two.jsonl"}),
        );
        assert_eq!(
            bind(&b, &[mixed.clone(), second.clone()], 1052.0)["claude:c-two"],
            k
        );
        for at in [1090.0, 1120.0, 1150.0] {
            bind(&b, std::slice::from_ref(&mixed), at);
        }
        assert_eq!(get(&b, &k)["state"], "stopped");
        same(
            pick(&get(&b, &j)["segs"], &["conv", "how"]),
            json!([["c-old", "found"], ["c-new", "clear"]]),
        );
        // (what the deck copied of the two conversations meanwhile, each under the session it was filed under)
        let item = |who: &str, text: &str, at: f64| json!({"who": who, "text": text, "at": at});
        b.say(
            &j,
            1,
            "/t/c-old.jsonl",
            500,
            &[item("user", "release the build", 90.0)],
            0,
            false,
        )
        .unwrap();
        b.say(
            &j,
            2,
            "/t/c-new.jsonl",
            300,
            &[
                item("user", "a picture book of notes", 1001.0),
                item("assistant", "starting on the knowledge map", 1003.0),
            ],
            0,
            false,
        )
        .unwrap();

        // Now each is seen as what it is: the new session's own process, with the mark it was started with, and the
        // older one with its own conversation.
        let new = row(
            json!({"id": "claude:c-new", "session": "c-new", "name": "notes-map", "pid": 7100, "pid_at": 1000,
            "loc": {"mux": "zellij", "session": "notes", "pane": "3"}, "want": k, "mark": "m1", "transcript": "/t/c-new.jsonl"}),
        );
        let got = bind(&b, &[new.clone(), old.clone()], 1200.0);
        assert_eq!(got, map(&[("claude:c-new", &k), ("claude:c-old", &j)]));
        let (kk, jj) = (get(&b, &k), get(&b, &j));
        same(
            pick(&kk["segs"], &["conv", "ended"]),
            json!([["c-two", 1200.0], ["c-new", null]]),
        );
        same(
            pick(&jj["segs"], &["conv", "ended"]),
            json!([["c-old", null]]),
        );
        // (its terminal is the pane its own process is in, and the older session keeps its own)
        let last = kk["terms"].as_array().unwrap().last().cloned().unwrap();
        same(
            pick(&json!([last]), &["mux", "pane", "pid", "ended"]),
            json!([["zellij", "3", 7100, null]]),
        );
        same(
            pick(&jj["terms"], &["mux", "pane", "pid", "ended"]),
            json!([["tmux", "%1", 7000, null]]),
        );
        // (what was said in it is the started session's too, with how far its file is read; the older session
        // keeps its own words)
        let texts = |kid: &str| -> Vec<String> {
            b.said(kid, 100, false)
                .unwrap()
                .iter()
                .map(|x| x["text"].as_str().unwrap_or_default().to_string())
                .collect()
        };
        assert_eq!(
            texts(&k),
            ["a picture book of notes", "starting on the knowledge map"]
        );
        assert_eq!(texts(&j), ["release the build"]);
        let read = b.reading("/t/c-new.jsonl").unwrap().unwrap();
        same(
            json!([read["kept"], read["seg"], read["off"]]),
            json!([k, 2, 300]),
        );
        assert_eq!(
            b.reading("/t/c-old.jsonl").unwrap().unwrap()["kept"],
            json!(j)
        );
        if b.fts {
            let found = b.find("knowledge map", 5).unwrap();
            same(pick(&json!(found), &["kept", "seg"]), json!([[k, 2]]));
        }
        // (a copy made by one who looked before the move is not written under the place the conversation left:
        // the older session's next conversation takes that number, and would show the words as its own)
        let stale = |b: &Book, kid: &str| {
            b.say_for(
                Some(("claude", "c-new")),
                kid,
                2,
                "/t/c-new.jsonl",
                400,
                &[item("user", "one more page", 1201.0)],
                0,
                false,
            )
            .unwrap()
        };
        stale(&b, &j);
        assert_eq!(texts(&j), ["release the build"]);
        let read = b.reading("/t/c-new.jsonl").unwrap().unwrap();
        same(
            json!([read["kept"], read["seg"], read["off"]]),
            json!([k, 2, 300]),
        );
        // (and it stays so, in either order of the rows)
        assert_eq!(
            bind(&b, &[old.clone(), new.clone()], 1210.0),
            map(&[("claude:c-new", &k), ("claude:c-old", &j)])
        );
        // (found by the second independent review: nor once the older session's next conversation has taken that
        // number. The one who looked before says which conversation the segment was, not only its number)
        let mut next = old.clone();
        next["id"] = json!("claude:c-next");
        next["session"] = json!("c-next");
        bind(&b, &[next, new.clone()], 1220.0);
        same(
            pick(&get(&b, &j)["segs"], &["n", "conv"]),
            json!([[1, "c-old"], [2, "c-next"]]),
        );
        stale(&b, &j);
        assert_eq!(texts(&j), ["release the build"]);
        let read = b.reading("/t/c-new.jsonl").unwrap().unwrap();
        same(
            json!([read["kept"], read["seg"], read["off"]]),
            json!([k, 2, 300]),
        );
        // (what is the session's own is written as ever)
        stale(&b, &k);
        assert_eq!(texts(&k).last().map(String::as_str), Some("one more page"));
        let read = b.reading("/t/c-new.jsonl").unwrap().unwrap();
        same(
            json!([read["kept"], read["seg"], read["off"]]),
            json!([k, 2, 400]),
        );

        // The other session's own process showing a conversation is that session's, whatever mark it carries (a mark
        // is claimed by the first process seen with it; one that names another session moves nothing of this one).
        let (_t, b) = book();
        let j = bind(&b, std::slice::from_ref(&old), 100.0)["claude:c-old"].clone();
        let k = b.add("Mine", "/r/notes", "claude", None, "", None).unwrap();
        b.start("m1", &k, Some(1000.0)).unwrap();
        let mut theirs = mixed.clone();
        theirs["want"] = json!(k);
        theirs["mark"] = json!("m1");
        assert_eq!(
            bind(&b, std::slice::from_ref(&mixed), 1002.0)["claude:c-new"],
            j
        );
        assert_eq!(
            bind(&b, std::slice::from_ref(&theirs), 1010.0)["claude:c-new"],
            j
        );

        // Found by the first independent review: the same, where 0.49.0 had made the new session's process the
        // older session's terminal. After Claude Code renamed the new session there were two rows a pass, both the
        // older session's to 0.49.0 (the new one's by its conversation), and the one that came first in a pass
        // became its terminal: the new session's own, where the board listed it first. The older session's own row
        // was passed over from then on, and so it stayed, in the same order of rows, after an upgrade.
        let (_t, b) = book();
        let j = bind(&b, std::slice::from_ref(&old), 100.0)["claude:c-old"].clone();
        let k = b.add("Mine", "/r/notes", "claude", None, "", None).unwrap();
        b.start("m1", &k, Some(1000.4)).unwrap();
        assert_eq!(
            bind(&b, std::slice::from_ref(&mixed), 1002.0)["claude:c-new"],
            j
        );
        // (0.49.0 after the rename: the new session's own row, with its process and pane, and the older one's)
        let mut title = new.clone();
        title["want"] = json!(k);
        let as_0490 = {
            let mut t = title.clone();
            t.as_object_mut().unwrap().remove("want");
            t.as_object_mut().unwrap().remove("mark");
            t
        };
        for at in [1010.0, 1020.0] {
            let got = bind(&b, &[as_0490.clone(), old.clone()], at);
            assert_eq!((&got["claude:c-new"], &got["claude:c-old"]), (&j, &j));
        }
        let open = |kid: &str| -> Value {
            let terms = get(&b, kid)["terms"].clone();
            pick(
                &json!(
                    terms
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|t| t["ended"].is_null())
                        .collect::<Vec<_>>()
                ),
                &["pane", "pid"],
            )
        };
        same(open(&j), json!([["3", 7100]]));
        // (the upgraded deck, the rows in that same order: put right in the first pass, and it stays so)
        for at in [1200.0, 1210.0] {
            let got = bind(&b, &[title.clone(), old.clone()], at);
            assert_eq!(
                got,
                map(&[("claude:c-new", &k), ("claude:c-old", &j)]),
                "at {at}"
            );
            same(pick(&get(&b, &k)["segs"], &["conv"]), json!([["c-new"]]));
            same(
                pick(&get(&b, &j)["segs"], &["conv", "ended"]),
                json!([["c-old", null]]),
            );
            same(open(&k), json!([["3", 7100]]));
            same(open(&j), json!([["%1", 7000]]));
        }

        // Found by the second independent review: the second terminal the person opened for the new session is
        // still open (its start claimed, its process alive). The conversation goes to the session all the same, in
        // either order of the rows, and the older session has its own again; which of the new session's two
        // processes is its terminal is the first row's.
        for second_first in [true, false] {
            let (_t, b) = book();
            let j = bind(&b, std::slice::from_ref(&old), 100.0)["claude:c-old"].clone();
            let k = b.add("Mine", "/r/notes", "claude", None, "", None).unwrap();
            b.start("m1", &k, Some(1000.0)).unwrap();
            bind(&b, std::slice::from_ref(&mixed), 1002.0);
            b.start("m2", &k, Some(1050.0)).unwrap();
            let second = row(
                json!({"id": "claude:c-two", "session": "c-two", "name": "project-d0", "pid": 7200, "pid_at": 1050,
                "loc": {"mux": "zellij", "session": "notes", "pane": "4"}, "want": k, "mark": "m2", "transcript": "/t/c-two.jsonl"}),
            );
            bind(&b, &[mixed.clone(), second.clone()], 1052.0);
            let mut first = new.clone();
            first["want"] = json!(k);
            let rows = if second_first {
                vec![second.clone(), first, old.clone()]
            } else {
                vec![first, second.clone(), old.clone()]
            };
            for at in [1200.0, 1210.0, 1220.0] {
                let got = bind(&b, &rows, at);
                assert_eq!(
                    got,
                    map(&[
                        ("claude:c-new", &k),
                        ("claude:c-old", &j),
                        ("claude:c-two", &k)
                    ]),
                    "second first: {second_first}, at {at}"
                );
                same(
                    pick(&get(&b, &j)["segs"], &["conv", "ended"]),
                    json!([["c-old", null]]),
                );
                same(
                    pick(&get(&b, &k)["segs"], &["n", "conv"]),
                    json!([[1, "c-two"], [2, "c-new"]]),
                );
                let open: Vec<Value> = get(&b, &k)["terms"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|t| t["ended"].is_null())
                    .map(|t| t["pid"].clone())
                    .collect();
                assert_eq!(
                    open,
                    [json!(if second_first { 7200 } else { 7100 })],
                    "second first: {second_first}, at {at}"
                );
            }
        }

        // A conversation older than the mark is another session's that the new process took up (`/resume` in a
        // session just started): that session going on, as before; nothing of it is moved.
        let (_t, b) = book();
        let j = bind(&b, std::slice::from_ref(&old), 100.0)["claude:c-old"].clone();
        bind(&b, &[], 130.0);
        bind(&b, &[], 160.0);
        bind(&b, &[], 190.0);
        let k = b.add("Mine", "/r/notes", "claude", None, "", None).unwrap();
        b.start("m1", &k, Some(1000.0)).unwrap();
        let resumed = row(
            json!({"id": "claude:c-old", "session": "c-old", "name": "notes-map", "pid": 7100, "pid_at": 1000,
            "loc": {"mux": "zellij", "session": "notes", "pane": "3"}, "want": k, "mark": "m1"}),
        );
        assert_eq!(
            bind(&b, std::slice::from_ref(&resumed), 1010.0)["claude:c-old"],
            j
        );
        same(pick(&get(&b, &j)["segs"], &["conv"]), json!([["c-old"]]));
        same(get(&b, &k)["segs"].clone(), json!([]));
    }

    /// A mark waits for its process as long as that takes. Claude Code has no row here before its first hook, and
    /// that comes only once the person has answered what it asks at its start (whether the folder is trusted): a
    /// session started from the phone may stand there for hours. (A time limit on unclaimed marks was tried after
    /// 0.49.0 and taken out again: such a session's conversation became a second session, the started one left empty.)
    #[test]
    fn test_a_mark_waits_for_its_process_as_long_as_it_takes() {
        let (_t, b) = book();
        let kid = b
            .add("Mine", "/r/sturnus", "claude", None, "", None)
            .unwrap();
        b.start("m1", &kid, Some(1000.0)).unwrap();
        let late = row(
            json!({"id": "claude:c7", "session": "c7", "pid": 700, "pid_at": 30000, "want": kid, "mark": "m1"}),
        );
        assert_eq!(
            bind(&b, &[late], 1000.0 + 9.0 * 3600.0),
            map(&[("claude:c7", &kid)])
        );
    }

    #[test]
    fn test_a_cleared_conversation_stays_with_the_session_its_terminal_shows() {
        let (_t, b) = book();
        let k1 = b
            .add("One", "/r/sturnus", "claude", None, "", None)
            .unwrap();
        b.start("m1", &k1, None).unwrap();
        bind(&b, &[row(json!({"want": k1, "mark": "m1"}))], 200.0);
        let k2 = bind(
            &b,
            &[row(json!({"id": "claude:c2", "session": "c2", "pid": 600, "name": "two", "loc": {"mux": "zellij", "session": "work", "pane": "5"}}))],
            210.0,
        )["claude:c2"]
            .clone();
        bind(&b, &[], 300.0);
        bind(&b, &[], 330.0);
        // (the first one's process now shows the second one's conversation — /resume in its terminal — and is then cleared)
        assert_eq!(
            bind(
                &b,
                &[row(
                    json!({"id": "claude:c2", "session": "c2", "want": k1, "mark": "m1"})
                )],
                400.0
            )["claude:c2"],
            k2
        );
        assert_eq!(
            bind(
                &b,
                &[row(
                    json!({"id": "claude:c3", "session": "c3", "want": k1, "mark": "m1"})
                )],
                410.0
            )["claude:c3"],
            k2
        );
    }

    #[test]
    fn test_a_place_not_found_for_a_pass_is_no_other_terminal() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let pane = json!({"mux": "zellij", "session": "work", "pane": "3"});
        for (i, loc) in [Value::Null, pane.clone(), Value::Null, pane]
            .into_iter()
            .enumerate()
        {
            bind(&b, &[row(json!({"loc": loc}))], 210.0 + i as f64);
        }
        assert_eq!(get(&b, &kid)["terms"].as_array().unwrap().len(), 1);
        let late = bind(
            &b,
            &[row(
                json!({"id": "claude:c7", "session": "c7", "pid": 700, "loc": null, "origin": "x"}),
            )],
            300.0,
        )["claude:c7"]
            .clone();
        bind(
            &b,
            &[row(
                json!({"id": "claude:c7", "session": "c7", "pid": 700, "loc": {"mux": "tmux", "session": "tmux:g", "pane": "%2", "sock": "/s"}}),
            )],
            302.0,
        );
        same(
            pick(&get(&b, &late)["terms"], &["mux", "pane", "ended"]),
            json!([["tmux", "%2", null]]),
        ); // (found a pass later: the same terminal)
    }

    #[test]
    fn test_runs_others_started_and_ended_ones_are_no_sessions() {
        let (_t, b) = book();
        let rows = [
            row(json!({"id": "claude:k", "session": "k", "parent": "work-1"})),
            row(
                json!({"id": "codex:x", "kind": "codex", "session": "x", "from": {"mux": "zellij"}}),
            ),
            row(json!({"id": "claude:g", "session": "g", "state": "gone"})),
            row(json!({"id": "new:1", "session": null, "starting": true})),
            row(json!({"id": "shell:1", "kind": "shell", "session": "s"})),
        ];
        assert_eq!(bind(&b, &rows, 200.0), HashMap::new());
        assert_eq!(b.all().unwrap(), vec![]);
    }

    #[test]
    fn test_two_rows_of_one_conversation_are_one_session() {
        let (_t, b) = book();
        let got = bind(
            &b,
            &[
                r(),
                row(json!({"id": "claude-window:500", "unknown": true})),
            ],
            200.0,
        );
        assert_eq!(got.values().collect::<HashSet<_>>().len(), 1);
        assert_eq!(b.all().unwrap().len(), 1);
    }

    #[test]
    fn test_moving_to_another_pane_closes_the_old_terminal() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        bind(
            &b,
            &[row(
                json!({"loc": {"mux": "zellij", "session": "other", "pane": "9"}}),
            )],
            250.0,
        );
        same(
            pick(&get(&b, &kid)["terms"], &["grp", "why", "ended"]),
            json!([["work", "moved", 250], ["other", "", null]]),
        );
    }

    #[test]
    fn test_in_no_pane_it_notes_how_it_was_started() {
        let (_t, b) = book();
        let kid = bind(
            &b,
            &[row(json!({"loc": null, "origin": "终端窗口（Ghostty）"}))],
            200.0,
        )["claude:c1"]
            .clone();
        let t = get(&b, &kid)["terms"][0].clone();
        same(
            json!([t["mux"], t["origin"]]),
            json!(["", "终端窗口（Ghostty）"]),
        );
    }
}

/// When a session's last turn ended, and when the person last looked at it.
mod read {
    use super::*;

    #[test]
    fn test_a_turn_s_end_is_kept_and_stays_when_the_session_has_stopped() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 100.0)["claude:c1"].clone();
        assert!(
            get(&b, &kid)["replied"].is_null() && get(&b, &kid)["seen"].is_null(),
            "nothing said yet: nothing unread"
        );
        bind(&b, &[row(json!({"replied": 120}))], 121.0);
        same(get(&b, &kid)["replied"].clone(), json!(120));
        bind(&b, &[row(json!({"replied": 110}))], 122.0);
        assert!(
            eq(&get(&b, &kid)["replied"], &json!(120)),
            "an older word does not take it back"
        );
        bind(&b, &[r()], 123.0);
        assert!(
            eq(&get(&b, &kid)["replied"], &json!(120)),
            "a row that says nothing of it leaves it"
        );
    }

    #[test]
    fn test_read_is_as_of_now_and_all_at_once_touches_only_the_unread() {
        let (_t, b) = book();
        let one = bind(&b, &[row(json!({"replied": 120}))], 121.0)["claude:c1"].clone();
        let two = bind(
            &b,
            &[row(json!({"id": "claude:c2", "session": "c2", "name": "work-2", "pid": 501, "replied": 130, "loc": {"mux": "zellij", "session": "work", "pane": "4"}}))],
            131.0,
        )["claude:c2"]
            .clone();
        let quiet = bind(
            &b,
            &[row(json!({"id": "claude:c3", "session": "c3", "name": "work-3", "pid": 502, "loc": {"mux": "zellij", "session": "work", "pane": "5"}}))],
            132.0,
        )["claude:c3"]
            .clone();
        b.set(&one, &json!({"seen": true})).unwrap();
        let at = get(&b, &one)["seen"].as_f64().unwrap();
        assert!(at > 120.0);
        b.seen_all().unwrap();
        assert_eq!(
            get(&b, &one)["seen"].as_f64(),
            Some(at),
            "one read already is left as it is"
        );
        assert!(get(&b, &two)["seen"].as_f64().unwrap() > 130.0);
        assert!(
            get(&b, &quiet)["seen"].is_null(),
            "one that has said nothing has nothing to read"
        );
    }

    #[test]
    fn test_a_record_from_before_gets_the_two_and_nothing_old_is_unread() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 100.0)["claude:c1"].clone();
        let c = rusqlite::Connection::open(&b.path).unwrap();
        c.execute_batch("ALTER TABLE kept DROP COLUMN replied; ALTER TABLE kept DROP COLUMN seen;")
            .unwrap();
        drop(c);
        let again = Book::new(Some(&b.path)).unwrap();
        same(
            json!([get(&again, &kid)["replied"], get(&again, &kid)["seen"]]),
            json!([null, null]),
        );
    }
}

mod clock {
    use super::*;

    fn at(y: i32, mo: i32, d: i32, h: i32, mi: i32) -> f64 {
        mktime(y, mo, d, h, mi, 0).unwrap()
    }

    #[test]
    fn test_the_next_time_of_each_kind() {
        let (mon, fri) = (at(2026, 11, 16, 8, 0), at(2026, 11, 20, 10, 0)); // (a Monday morning, a Friday after ten)
        assert_eq!(next_at("daily 09:30", mon), Some(at(2026, 11, 16, 9, 30)));
        assert_eq!(next_at("daily 07:00", mon), Some(at(2026, 11, 17, 7, 0)));
        assert_eq!(
            next_at("weekdays 09:30", fri),
            Some(at(2026, 11, 23, 9, 30))
        ); // (over the weekend)
        assert_eq!(next_at("daily 09:30", fri), Some(at(2026, 11, 21, 9, 30)));
        assert_eq!(next_at("hours 6", mon), Some(mon + 6.0 * 3600.0));
        // (None, as the Python's last bad one, is '' here: str(None or ''))
        for bad in ["", "daily 25:00", "hours 0", "weekly 09:00", "daily 9", ""] {
            assert_eq!(next_at(bad, mon), None, "{bad}");
        }
    }

    #[test]
    fn test_something_set_by_the_clock_is_kept_run_noted_and_switched() {
        let (_t, b) = book();
        let now = at(2026, 11, 16, 8, 0);
        refused(b.plan_add("", "do it", "claude", "/r", "daily 09:00", None, None));
        refused(b.plan_add(
            "Morning check",
            "do it",
            "claude",
            "/r",
            "sometimes",
            None,
            None,
        ));
        let pid = b
            .plan_add(
                "Morning check",
                "look at the build",
                "codex",
                "/r/x",
                "daily 09:00",
                None,
                Some(now),
            )
            .unwrap();
        let p = b.plans().unwrap()[0].clone();
        same(
            json!([
                p["title"],
                p["kind"],
                p["folder"],
                p["live"],
                p["next"],
                p["runs"]
            ]),
            json!([
                "Morning check",
                "codex",
                "/r/x",
                1,
                at(2026, 11, 16, 9, 0),
                []
            ]),
        );
        b.plan_ran(&pid, Some("s-1"), Some(at(2026, 11, 16, 9, 0)), true)
            .unwrap();
        b.plan_ran(&pid, Some("s-2"), Some(at(2026, 11, 16, 12, 0)), false)
            .unwrap(); // (run by hand in between: its next time stays)
        let p = b.plans().unwrap()[0].clone();
        same(
            json!([p["next"], pick(&p["runs"], &["kept"])]),
            json!([at(2026, 11, 17, 9, 0), [["s-2"], ["s-1"]]]),
        );
        assert_eq!(
            b.plan_kept(at(2026, 11, 16, 10, 0)).unwrap(),
            HashSet::from(["s-2".to_string()])
        );
        b.plan_set(&pid, Some(false), None).unwrap();
        same(
            json!([b.plans().unwrap()[0]["live"], b.plans().unwrap()[0]["next"]]),
            json!([0, null]),
        );
        b.plan_set(&pid, Some(true), Some(at(2026, 11, 18, 10, 0)))
            .unwrap();
        same(
            b.plans().unwrap()[0]["next"].clone(),
            json!(at(2026, 11, 19, 9, 0)),
        );
        b.plan_drop(&pid).unwrap();
        assert_eq!(
            (b.plans().unwrap(), b.plan_kept(0.0).unwrap()),
            (vec![], HashSet::new())
        );
    }
}

mod keeping {
    use super::*;

    #[test]
    fn test_a_title_the_person_gave_stays_and_one_taken_back_follows_again() {
        let (_t, b) = book();
        let kid =
            bind(&b, &[row(json!({"title": "From the summary"}))], 200.0)["claude:c1"].clone();
        b.set(&kid, &json!({"title": "Mine"})).unwrap();
        bind(&b, &[row(json!({"title": "Summary again"}))], 210.0);
        same(get(&b, &kid)["title"].clone(), json!("Mine"));
        b.set(&kid, &json!({"title": ""})).unwrap();
        bind(&b, &[row(json!({"title": "Summary again"}))], 220.0);
        same(get(&b, &kid)["title"].clone(), json!("Summary again"));
    }

    #[test]
    fn test_its_workspace_follows_the_folders_unless_the_person_placed_it() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        assert!(get(&b, &kid)["space"].is_null());
        let w = b
            .space_add("Sturnus", &["/r/sturnus"], None, "", None)
            .unwrap();
        bind(&b, &[], 201.0);
        same(get(&b, &kid)["space"].clone(), json!(w));
        let other = b.space_add("Other", &["/r/other"], None, "", None).unwrap();
        b.set(&kid, &json!({"space": other})).unwrap();
        bind(&b, &[r()], 202.0);
        same(get(&b, &kid)["space"].clone(), json!(other));
        b.set(&kid, &json!({"space": ""})).unwrap();
        same(get(&b, &kid)["space"].clone(), json!(w));
        b.place_drop(&w, "/r/sturnus").unwrap();
        bind(&b, &[], 203.0);
        assert!(get(&b, &kid)["space"].is_null());
    }

    #[test]
    fn test_archived_only_by_the_person_and_deleted_only_once_archived() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        refused(b.drop(&kid));
        b.set(&kid, &json!({"pinned": true})).unwrap();
        b.set(&kid, &json!({"archived": true})).unwrap();
        let k = get(&b, &kid);
        assert!(k["archived"].as_f64().is_some_and(|a| a != 0.0) && k["pinned"].is_null());
        let archived = k["archived"].as_f64().unwrap();
        bind(&b, &[r()], archived + 5.0); // (still stopping: it stays archived)
        assert!(get(&b, &kid)["archived"].as_f64().is_some());
        bind(&b, &[r()], archived + 100.0); // (running again later: back among the open ones)
        assert!(get(&b, &kid)["archived"].is_null());
        b.set(&kid, &json!({"archived": true})).unwrap();
        b.drop(&kid).unwrap();
        assert!(b.get(&kid).unwrap().is_none());
    }

    #[test]
    fn test_a_terminal_with_no_process_closed_is_not_reopened_by_the_same_row_until_it_is_in_a_pane()
     {
        let (_t, b) = book();
        let app = row(
            json!({"id": "codex:t1", "kind": "codex", "session": "t1", "pid": null, "pid_at": 0, "loc": null, "origin": "Codex 桌面应用"}),
        ); // (a thread in the Codex app: no pane, no process of its own)
        let kid = bind(&b, std::slice::from_ref(&app), 200.0)["codex:t1"].clone();
        same(
            pick(&get(&b, &kid)["terms"], &["mux", "origin"]),
            json!([["", "Codex 桌面应用"]]),
        );
        b.close(&kid, "moved", Some(210.0)).unwrap(); // (being moved into a terminal of the deck's own)
        bind(&b, &[app], 212.0);
        same(
            json!([
                get(&b, &kid)["terms"].as_array().unwrap().len(),
                get(&b, &kid)["terms"][0]["why"]
            ]),
            json!([1, "moved"]),
        ); // (the same row, still pane-less: no terminal of it again)
        bind(
            &b,
            &[row(
                json!({"id": "codex:t1", "kind": "codex", "session": "t1", "pid": null, "window_pid": 77, "pid_at": 211, "loc": {"mux": "tmux", "session": "tmux:g", "pane": "%3"}}),
            )],
            214.0,
        );
        let terms: Vec<Value> = get(&b, &kid)["terms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| json!([t["mux"], t["pane"], t["ended"].is_null()]))
            .collect();
        same(json!(terms), json!([["", "", false], ["tmux", "%3", true]]));
        assert_eq!(get(&b, &kid)["segs"].as_array().unwrap().len(), 1); // (the same conversation, in another place)
    }

    #[test]
    fn test_stopping_closes_its_terminal_at_once() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        b.close(&kid, "stopped", Some(220.0)).unwrap();
        let k = get(&b, &kid);
        same(
            json!([k["state"], k["terms"][0]["why"], k["terms"][0]["ended"]]),
            json!(["stopped", "stopped", 220]),
        );
        bind(&b, &[r()], 222.0); // (still seen for a moment while it goes: not a new terminal)
        let k = get(&b, &kid);
        same(
            json!([k["state"], k["terms"].as_array().unwrap().len()]),
            json!(["stopped", 1]),
        );
        bind(
            &b,
            &[row(
                json!({"pid": 777, "pid_at": 221, "loc": {"mux": "zellij", "session": "work", "pane": "8"}}),
            )],
            224.0,
        ); // (another process for it, at once: it goes on)
        let k = get(&b, &kid);
        same(
            json!([k["state"], pick(&k["terms"], &["pane"])]),
            json!(["idle", [["3"], ["8"]]]),
        );
        b.close(&kid, "stopped", Some(230.0)).unwrap();
        bind(&b, &[r()], 270.0); // (still there much later: it did not stop after all)
        let k = get(&b, &kid);
        same(
            json!([k["state"], k["terms"].as_array().unwrap().len()]),
            json!(["idle", 3]),
        );
    }

    /// (new after 0.62.0) A stop that comes late, of a process that ran before, leaves the terminal a newer one runs in.
    #[test]
    fn a_stop_of_a_process_closes_no_terminal_of_a_later_one() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let first = get(&b, &kid)["terms"][0].clone();
        let of = |t: &Value| {
            let n = |k: &str| t[k].as_f64().unwrap();
            Some((n("pid") as i64, n("pid_at") + 0.4))
        };
        b.close_of(&kid, "stopped", Some(220.0), of(&first))
            .unwrap();
        let next = row(
            json!({"pid": 777, "pid_at": 221, "loc": {"mux": "zellij", "session": "work", "pane": "8"}}),
        );
        bind(&b, std::slice::from_ref(&next), 224.0);
        b.close_of(&kid, "stopped", Some(226.0), of(&first))
            .unwrap();
        let k = get(&b, &kid);
        same(
            json!([k["state"], pick(&k["terms"], &["pane", "ended"])]),
            json!(["idle", [["3", 220], ["8", null]]]),
        );
        // (and that later one is not taken for the one that is ending)
        bind(&b, std::slice::from_ref(&next), 228.0);
        assert_eq!(get(&b, &kid)["terms"].as_array().unwrap().len(), 2);
        b.close_of(&kid, "stopped", Some(230.0), Some((777, 221.7)))
            .unwrap();
        bind(&b, &[next], 232.0); // (seen for a moment while it goes)
        let k = get(&b, &kid);
        same(
            json!([k["state"], pick(&k["terms"], &["ended"])]),
            json!(["stopped", [[220], [230]]]),
        );
    }

    #[test]
    fn test_conversations_on_disk_become_stopped_sessions_once() {
        let (_t, b) = book();
        let w = b
            .space_add("Sturnus", &["/r/sturnus"], None, "", None)
            .unwrap();
        let convs = vec![
            json!({"kind": "claude", "conv": "old1", "path": "/t/old1.jsonl", "folder": "/r/sturnus", "began": 10, "at": 50, "title": "An old one", "note": "left\nhere"}),
            json!({"kind": "codex", "conv": "old2", "path": "/t/old2.jsonl", "folder": "/elsewhere", "began": 20, "at": 60}),
        ];
        let mut more = convs.clone();
        more.push(json!({"kind": "claude", "conv": "now", "folder": "/r/sturnus", "at": 995}));
        assert_eq!(b.learn(&more, Some(1000.0)).unwrap(), 2); // (one still being written is the deck's to bind)
        assert_eq!(b.learn(&convs, Some(1000.0)).unwrap(), 0);
        let a: HashMap<String, Row> = b
            .all()
            .unwrap()
            .into_iter()
            .map(|k| (k["seg"]["conv"].as_str().unwrap().to_string(), k))
            .collect();
        let o = &a["old1"];
        same(
            json!([
                o["space"], o["title"], o["state"], o["note"], o["at"], o["term"]
            ]),
            json!([w, "An old one", "stopped", "left here", 50, null]),
        );
        assert!(a["old2"]["space"].is_null());
        assert_eq!(
            bind(
                &b,
                &[row(json!({"id": "claude:old1", "session": "old1"}))],
                300.0
            )["claude:old1"],
            o["id"].as_str().unwrap()
        ); // (resumed: it is that session)
        let old2 = a["old2"]["id"].as_str().unwrap();
        b.set(old2, &json!({"archived": true})).unwrap();
        b.drop(old2).unwrap();
        assert_eq!(
            (
                b.learn(&convs, Some(1000.0)).unwrap(),
                b.all().unwrap().len()
            ),
            (0, 1)
        ); // (deleted by the person: not found on disk again)
    }

    #[test]
    fn test_what_was_said_is_kept_in_order_found_again_and_goes_with_the_session() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        b.say(
            &kid,
            1,
            "/t/c1.jsonl",
            120,
            &[
                json!({"who": "user", "text": "把会话改成连续的", "at": 5}),
                json!({"who": "tool", "text": "Bash(ls)", "at": 6}),
                json!({"who": "assistant", "text": "好的，100% done_ok", "at": 7}),
                json!({"who": "user", "text": "  "}),
            ],
            0,
            false,
        )
        .unwrap();
        bind(
            &b,
            &[row(json!({"id": "claude:c2", "session": "c2"}))],
            260.0,
        ); // (cleared: its second conversation)
        b.say(
            &kid,
            2,
            "/t/c2.jsonl",
            40,
            &[json!({"who": "user", "text": "ab", "at": 9})],
            0,
            false,
        )
        .unwrap();
        same(
            json!([
                b.reading("/t/c1.jsonl").unwrap().unwrap()["off"],
                b.reading("/t/c2.jsonl").unwrap().unwrap()["seg"],
                b.reading("/t/none").unwrap()
            ]),
            json!([120, 2, null]),
        );
        same(
            pick(
                &json!(b.said(&kid, 200, false).unwrap()),
                &["who", "text", "seg", "kind"],
            ),
            json!([
                ["user", "把会话改成连续的", 1, "claude"],
                ["tool", "Bash(ls)", 1, "claude"],
                ["assistant", "好的，100% done_ok", 1, "claude"],
                ["user", "ab", 2, "claude"]
            ]),
        );
        same(
            pick(&json!(b.said(&kid, 2, true).unwrap()), &["text"]),
            json!([["好的，100% done_ok"], ["ab"]]),
        );
        for (q, want) in [
            ("改成连", vec!["把会话改成连续的"]),
            ("ab", vec!["ab"]),
            ("100%", vec!["好的，100% done_ok"]),
            ("done_ok", vec!["好的，100% done_ok"]),
            ("Bash", vec![]),
            ("", vec![]),
        ] {
            let got: Vec<Value> = b
                .find(q, 40)
                .unwrap()
                .iter()
                .map(|x| x["text"].clone())
                .collect();
            assert_eq!(json!(got), json!(want), "{q}");
        }
        b.set(&kid, &json!({"archived": true})).unwrap();
        b.drop(&kid).unwrap();
        assert!(
            b.find("改成连", 40).unwrap().is_empty()
                && b.said(&kid, 200, false).unwrap().is_empty()
                && b.reading("/t/c1.jsonl").unwrap().is_none()
        );
    }

    /// What the record has of what each step changed, in order.
    fn made(b: &Book) -> Vec<Option<String>> {
        let c = rusqlite::Connection::open(&b.path).unwrap();
        let mut st = c.prepare("SELECT made FROM said ORDER BY n").unwrap();
        let rows = st.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn what_a_step_changed_is_kept_beside_it_and_a_record_from_before_goes_on_with_it() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let say = |b: &Book, off: i64, items: &[Value]| {
            b.say(&kid, 1, "/t/c1.jsonl", off, items, 0, false).unwrap()
        };
        let before = [
            json!({"who": "user", "text": "push the lot", "at": 5}),
            json!({"who": "tool", "text": "Bash(git push)", "at": 6}),
        ];
        say(&b, 100, &before);
        let old = |b: &Book| {
            let c = rusqlite::Connection::open(&b.path).unwrap();
            c.execute_batch("ALTER TABLE said DROP COLUMN made")
        };
        old(&b).unwrap();
        let b = Book::new(Some(&b.path)).unwrap();
        let now = [
            json!({"who": "tool", "text": "Bash(git -C /w/app add -A && …)", "at": 7, "made": ["/w/app", "/w/a b"]}),
            json!({"who": "tool", "text": "Bash(ls)", "at": 8, "made": []}),
            json!({"who": "assistant", "text": "pushed it", "at": 9}),
        ];
        say(&b, 200, &now);
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            made(&b),
            [None, None, some("/w/app\n/w/a b"), some(""), None]
        );
        // (it is the deck's own to read: what is said on the page and found again has no such thing beside it)
        let rows = [
            b.said(&kid, 200, false).unwrap(),
            b.find("push", 9).unwrap(),
            b.find("pu", 9).unwrap(),
        ];
        assert_eq!(rows.each_ref().map(Vec::len), [5, 2, 2]);
        assert!(rows.iter().flatten().all(|r| !r.contains_key("made")));
        // (opened again, it is as it was)
        assert_eq!(made(&Book::new(Some(&b.path)).unwrap()).len(), 5);
    }

    #[test]
    fn test_a_conversation_read_again_whole_takes_the_place_of_its_copy() {
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        b.say(
            &kid,
            1,
            "/t/c1.jsonl",
            900,
            &[json!({"who": "user", "text": "the last of it", "at": 9})],
            1,
            false,
        )
        .unwrap(); // (first met: read from near its end)
        assert_eq!(
            (
                b.said_n(&kid).unwrap(),
                b.reading("/t/c1.jsonl").unwrap().unwrap()["v"].as_i64(),
                b.stale().unwrap()
            ),
            ((1, vec!["/t/c1.jsonl".to_string()]), Some(SAID_V), vec![])
        );
        b.say(
            &kid,
            1,
            "/t/c1.jsonl",
            950,
            &[json!({"who": "assistant", "text": "and on", "at": 10})],
            0,
            false,
        )
        .unwrap(); // (read further: still one read from the middle)
        assert_eq!(
            b.said_n(&kid).unwrap(),
            (2, vec!["/t/c1.jsonl".to_string()])
        );
        let whole = [
            json!({"who": "user", "text": "how it began", "at": 1}),
            json!({"who": "user", "text": "the last of it", "at": 9}),
            json!({"who": "assistant", "text": "and on", "at": 10}),
        ];
        b.say(&kid, 1, "/t/c1.jsonl", 950, &whole, 0, true).unwrap();
        assert_eq!(
            (
                b.said(&kid, 200, false)
                    .unwrap()
                    .iter()
                    .map(|x| x["text"].clone())
                    .collect::<Vec<_>>(),
                b.said_n(&kid).unwrap(),
                b.find("the last of it", 40)
                    .unwrap()
                    .iter()
                    .map(|x| x["text"].clone())
                    .collect::<Vec<_>>()
            ),
            (
                vec![
                    json!("how it began"),
                    json!("the last of it"),
                    json!("and on")
                ],
                (3, vec![]),
                vec![json!("the last of it")]
            )
        );
        // a record from before a copy said which reading made it: its copies are all to be made again; one that cannot be keeps what it has
        let c = rusqlite::Connection::open(&b.path).unwrap();
        c.execute_batch(
            "ALTER TABLE reads RENAME TO r0; CREATE TABLE reads (path TEXT PRIMARY KEY, off INTEGER NOT NULL, kept TEXT NOT NULL, seg INTEGER NOT NULL, clipped INTEGER NOT NULL DEFAULT 0);\
             INSERT INTO reads SELECT path, off, kept, seg, 1 FROM r0; DROP TABLE r0;",
        )
        .unwrap();
        drop(c);
        let b = Book::new(Some(&b.path)).unwrap();
        same(
            json!([
                pick(&json!(b.stale().unwrap()), &["path", "v"]),
                b.said_n(&kid).unwrap().1
            ]),
            json!([[["/t/c1.jsonl", 0]], ["/t/c1.jsonl"]]),
        );
        b.reread("/t/c1.jsonl").unwrap();
        same(
            json!([
                b.stale().unwrap(),
                b.said_n(&kid).unwrap(),
                b.reading("/t/c1.jsonl").unwrap().unwrap()["clipped"]
            ]),
            json!([[], [3, []], 2]),
        );
    }

    #[test]
    fn test_the_list_is_newest_first_with_what_each_runs_on() {
        let (_t, b) = book();
        bind(
            &b,
            &[
                r(),
                row(
                    json!({"id": "claude:c2", "session": "c2", "pid": 501, "at": 300, "loc": {"mux": "zellij", "session": "work", "pane": "4"}}),
                ),
            ],
            310.0,
        );
        let a = b.all().unwrap();
        same(
            json!(
                a.iter()
                    .map(|k| k["seg"]["conv"].clone())
                    .collect::<Vec<_>>()
            ),
            json!(["c2", "c1"]),
        );
        same(
            json!([a[0]["term"]["pane"], a[0]["nsegs"], a[0]["nterms"]]),
            json!(["4", 1, 1]),
        );
    }
}

mod fixed_in_0451 {
    //! Faults the port kept from the Python (porting.md, "Found on the way", kept.py), put right in 0.45.1, and those
    //! the port put right as it went, held by a test each.
    use super::*;
    use std::time::Duration;

    /// A record as an SQLite without the words' index leaves it (every table but that one), and another connection
    /// to it holding the right to write (BEGIN IMMEDIATE), as another process's change does. (A reader may go on.)
    fn held_without_the_index() -> (tempfile::TempDir, std::path::PathBuf, rusqlite::Connection) {
        let (dir, b) = book();
        let path = b.path.clone();
        b.tx(|c| Ok(c.execute_batch("DROP TABLE words")?)).unwrap();
        let other = rusqlite::Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        (dir, path, other)
    }

    fn has_words(path: &std::path::Path) -> bool {
        let c = rusqlite::Connection::open(path).unwrap();
        c.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'words'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    #[test]
    fn a_lock_held_for_a_moment_is_waited_for_and_the_index_made() {
        let (_d, path, other) = held_without_the_index();
        let let_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            other.execute_batch("COMMIT").unwrap();
        });
        let b = Book::new(Some(&path)).unwrap();
        let_go.join().unwrap();
        assert!(b.fts);
        assert!(has_words(&path));
    }

    #[test]
    fn a_lock_held_past_the_wait_is_an_error_not_a_book_without_its_index() {
        // (the Python's `except sqlite3.OperationalError` took "database is locked" for an SQLite that cannot have
        // the index: that Book searched without it and indexed no words for its whole life)
        let (_d, path, other) = held_without_the_index();
        let got = Book::new(Some(&path));
        other.execute_batch("COMMIT").unwrap();
        let e = match got {
            Ok(b) => panic!("a Book with fts = {} where an error was due", b.fts),
            Err(e) => e,
        };
        // (as any other statement's lock is: the deck waits and opens it again)
        assert_eq!(sturnus_store::py::name_of(&e), "OperationalError");
        assert!(sturnus_store::py::str_of(&e).contains("locked"), "{e}");
        let b = Book::new(Some(&path)).unwrap();
        assert!(b.fts);
        assert!(has_words(&path));
    }

    #[test]
    fn a_conversation_or_terminal_whose_session_row_is_gone_is_passed_over() {
        // (the Python raised KeyError at `kept[kid]` pass after pass, and nothing was bound until the row was mended
        // by hand; nothing in the program leaves such rows, `drop` takes all of a session's rows together)
        let (_t, b) = book();
        let kid = bind(&b, &[r()], 1000.0)["claude:c1"].clone();
        b.tx(|c| Ok(c.execute("DELETE FROM kept WHERE id = ?", [&kid])?))
            .unwrap();
        let other = row(
            json!({"id": "claude:c2", "session": "c2", "pid": 600, "pid_at": 75, "transcript": "/t/c2.jsonl",
                   "loc": {"mux": "zellij", "session": "work", "pane": "4"}}),
        );
        // (its conversation seen again, and a new conversation in its terminal's process)
        let again = row(json!({"id": "claude:c1b", "session": "c1b"}));
        let got = bind(&b, &[r(), again, other], 1010.0);
        assert!(!got.contains_key("claude:c1"));
        assert!(!got.contains_key("claude:c1b"));
        let k2 = got["claude:c2"].clone();
        same(json!(get(&b, &k2)["segs"][0]["conv"]), json!("c2"));
        // after a restart, the terminal of the session that is gone is ended where it began: its row has no last stir
        bind_with(&b, &[], 1100.0, 1050.0, None);
        let t = b
            .read(|c| sturnus_store::one(c, "SELECT ended, why FROM terms WHERE kept = ?", [&kid]))
            .unwrap()
            .unwrap();
        same(json!([t["ended"], t["why"]]), json!([70, "restart"]));
    }
}

mod reading_6 {
    use super::*;

    /// Reading 6 keeps a message whole: a record opened with reading 5's copies makes again only those holding a
    /// message of exactly 4,000 characters (where reading 5 cut one); the others count as of reading 6 at once.
    #[test]
    fn only_copies_that_may_have_been_cut_are_made_again() {
        let (t, b) = book();
        let kid = bind(&b, &[r()], 200.0)["claude:c1"].clone();
        let cut = "x".repeat(4000);
        for (seg, path, text) in [
            (1, "/t/c1.jsonl", cut.as_str()),
            (2, "/t/c2.jsonl", "a short word"),
        ] {
            b.say(
                &kid,
                seg,
                path,
                900,
                &[json!({"who": "assistant", "text": text, "at": 9})],
                1,
                false,
            )
            .unwrap();
        }
        b.tx(|c| {
            c.execute("UPDATE reads SET v = 5", [])?;
            Ok(())
        })
        .unwrap();
        drop(b);
        let path = std::fs::canonicalize(t.path()).unwrap().join("b.db");
        let b = Book::new(Some(&path)).unwrap();
        let stale: Vec<String> = b
            .stale()
            .unwrap()
            .iter()
            .map(|r| r["path"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(stale, vec!["/t/c1.jsonl".to_string()]);
        assert_eq!(SAID_V, 6);
        assert_eq!(
            b.reading("/t/c2.jsonl").unwrap().unwrap()["v"].as_i64(),
            Some(6)
        );
        // (opened again: nothing more is made again, the one left is still to be)
        drop(b);
        let b = Book::new(Some(&path)).unwrap();
        assert_eq!(b.stale().unwrap().len(), 1);
    }
}

#[test]
fn recent_segments_takes_the_last_two_per_session_in_order() {
    let (_dir, b) = book();
    b.tx(|c| {
        c.execute_batch(
            "INSERT INTO kept(id,made,at) VALUES ('a',0,1),('b',0,1),('c',0,2),('d',0,3);
            INSERT INTO segs(kept,n,kind,conv,began) VALUES
            ('a',1,'codex','a-1',1),('a',9,'codex','a-9',9),('a',4,'codex','a-4',4),
            ('b',3,'codex','b-3',3),('c',1,'codex','c-1',1);",
        )?;
        Ok(())
    })
    .unwrap();
    let rows = b.recent_segments().unwrap();
    let convs: Vec<_> = rows.iter().map(|s| s["conv"].as_str().unwrap()).collect();
    assert_eq!(convs, ["c-1", "a-4", "a-9", "b-3"]);
}

#[test]
fn a_writer_can_commit_during_an_export_without_extending_it() {
    let (_dir, b) = book();
    b.tx(|c| {
        c.execute_batch(
            "WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<260)
        INSERT INTO said(kept,seg,n,who,text) SELECT 'a',1,i,'assistant','row-'||i FROM seq;",
        )?;
        Ok(())
    })
    .unwrap();
    let mut count = 0;
    b.each_turn("a", |row, _| {
        count += 1;
        assert_eq!(row["text"], format!("row-{count}"));
        if count == 1 {
            b.tx(|c| {
                c.execute(
                    "INSERT INTO said(kept,seg,n,who,text) VALUES ('a',1,261,'user','new')",
                    [],
                )?;
                Ok(())
            })?;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 260);
    assert_eq!(b.said_n("a").unwrap().0, 261);
}
