//! The plugin as the deck loads it: on without a word in the settings, its address answered to who the deck lets in, a
//! session's question taken from the mail home, what it reads of the deck's projects, sessions and noted tasks as they
//! really are; switched off, nothing of it is there but the list, which is as it was when it is on again.

#[path = "w/deck.rs"]
mod deck;
mod w;

use std::collections::BTreeSet;

use deck::{Deck, rt, until};
use serde_json::{Value, json};
use sturnus_deck::builtins;
use sturnus_mail::answered;
use sturnus_mail::tasks::task_do;
use w::at;

#[test]
fn it_is_there_while_it_is_on_and_the_list_outlives_it() {
    let d = Deck::new();
    let (folder, demo) = d.project("demo", "Demo <b>", 2);
    let (_, first) = d.project("first", "First", 1);
    let (joined, old) = d.project("old", "Old", 3);
    let (_, away) = d.project("away", "Away", 4);
    d.matters.set(&old, None, None, Some(&demo), None).unwrap();
    d.matters.set(&away, None, Some(true), None, None).unwrap();
    d.rows.set(json!([
        // (a run the first one started is listed with its record; so is one that is over)
        {"id": "claude:sub", "name": "demo-sub", "kept": "s-1", "parent_id": "claude:a", "state": "working"},
        {"id": "claude:was", "name": "demo-was", "kept": "s-1", "state": "ended"},
        {"id": "pane:a", "name": "", "kept": "s-1", "unknown": true, "state": "idle"},
        {"id": "claude:a", "name": "demo-a", "kept": "s-1", "state": "idle"},
        {"id": "claude:over", "name": "demo-over", "kept": "s-2", "state": "ended"},
        {"id": "claude:none", "name": "demo-none", "kept": null, "state": "idle"},
        // (its terminal is up, and what runs there is the person's setup command)
        {"id": "new:mark", "name": "", "kept": "s-4", "unknown": true, "starting": true, "state": "working"},
        // (one conversation gone on with in two windows)
        {"id": "claude:one", "name": "demo-one", "kept": "s-5", "state": "idle"},
        {"id": "claude:two", "name": "demo-two", "kept": "s-5", "state": "idle"},
    ]));
    let key = (d.matters.key_of)(&folder);
    task_do(
        json!({"do": "add", "who": "demo-a", "id": "t-0a1b2c", "scope": key, "scope_name": "demo",
        "title": "Fix the <i>list", "now": "half of it", "next": "the rest"}),
    )
    .unwrap();
    let d = &d;
    let b = d.builtin();
    assert!(b.usual_on);
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&d.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![b]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until("the list is there", || d.get("/api/todo").0 == 200).await;
        for f in ["todo.js", "todo.css"] {
            assert_eq!(d.get(&format!("/plug/todo/{f}")).0, 200, "{f}");
        }
        // (nobody is given the list, nor changes it, who is not signed in)
        for (method, body) in [
            ("GET", Value::Null),
            ("POST", json!({"do": "add", "title": "x"})),
        ] {
            let (code, j) = d.ask(method, "/api/todo", &body, false);
            assert!(
                code >= 400 && j.get("rows").is_none() && j.get("view").is_none(),
                "{method}: {code} {j}"
            );
        }
        let (_, v) = d.get("/api/todo");
        assert_eq!(
            (&v["rows"], &v["today"]),
            (&json!([]), &json!("2026-12-23"))
        );
        // (the projects as the desk has them: not one put away, nor one made one with another)
        assert_eq!(
            v["places"],
            json!([{"matter": first, "name": "First"}, {"matter": demo, "name": "Demo <b>"}])
        );
        // ---------- the person ----------
        let j = d.post(json!({"do": "add", "title": "Buy milk", "to": "today", "matter": old}));
        assert_eq!(
            (&j["ok"], &j["view"]["rows"][0]["where"]),
            (&json!(true), &json!("Demo <b>")),
            "{j}"
        );
        let id = j["id"].as_str().unwrap().to_string();
        assert_eq!(j["view"]["rows"][0]["matter"], json!(demo));
        // (asked whether it has changed: a word; and what is refused is said, in the page's language)
        let rev = j["view"]["rev"].as_str().unwrap();
        assert_eq!(
            d.get(&format!("/api/todo?rev={rev}")).1,
            json!({"ok": true, "same": true, "now": *d.clock.lock().unwrap()})
        );
        let j = d.post(json!({"do": "set", "id": id, "title": " "}));
        assert_eq!(
            (&j["ok"], &j["msg"]),
            (&json!(false), &json!("A task needs its words"))
        );
        assert_eq!(
            d.post(json!({"do": "anything", "id": id}))["ok"],
            json!(false)
        );
        // (one put away since keeps what is on it, by its name)
        let j = d.post(json!({"do": "set", "id": id, "matter": away}));
        assert_eq!(j["view"]["rows"][0]["where"], json!("Away"), "{j}");
        // (out of what an agent noted: its project is found by the key the agents' tasks have)
        let j = d.post(json!({"do": "add", "src": "t-0a1b2c", "to": "week"}));
        let row = j["view"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == j["id"])
            .unwrap();
        assert_eq!(
            [&row["title"], &row["note"], &row["matter"], &row["src"]],
            [
                &json!("Fix the <i>list"),
                &json!("half of it\nthe rest"),
                &json!(demo),
                &json!("t-0a1b2c")
            ]
        );
        // ---------- given to a session ----------
        let j = d.post(json!({"do": "give", "id": id, "kept": "s-1", "tell": true}));
        assert_eq!(j["ok"], json!(true), "{j}");
        let said = d.rows.said.lock().unwrap().clone();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0]["id"], json!("claude:a"));
        let (_, brief) = d.get(&format!("/api/todo?brief={id}"));
        assert_eq!(said[0]["text"], brief["brief"]);
        assert!(
            said[0]["text"]
                .as_str()
                .unwrap()
                .starts_with("Buy milk\n\n"),
            "{said:?}"
        );
        // (the person's words: nothing says that Sturnus wrote them)
        assert!(said[0].get("deck_said").is_none());
        let (code, none) = d.get("/api/todo?brief=d-0000000000");
        assert_eq!(
            (code, none),
            (200, json!({"ok": false, "msg": "There is no such task: it may have been deleted"}))
        );
        // (to one that is over, that is not there, or that has the setup of its folder in its terminal still: nothing)
        let take = || d.post(json!({"do": "take", "id": id}))["ok"].clone();
        assert_eq!(take(), json!(true));
        for (kept, why) in [
            ("s-2", "is not running"),
            ("s-9", "is not running"),
            ("s-4", "is still starting"),
        ] {
            let j = d.post(json!({"do": "give", "id": id, "kept": kept, "tell": true}));
            assert!(
                j["ok"] == json!(false) && j["msg"].as_str().unwrap().contains(why),
                "{j}"
            );
        }
        *d.rows.deaf.lock().unwrap() = Some("It sits at a prompt".into());
        let j = d.post(json!({"do": "give", "id": id, "kept": "s-1", "tell": true}));
        assert_eq!(
            (&j["ok"], &j["msg"], &j["view"]["rows"][0]["kept"]),
            (&json!(false), &json!("It sits at a prompt"), &json!(""))
        );
        *d.rows.deaf.lock().unwrap() = None;
        assert_eq!(d.rows.said.lock().unwrap().len(), 1);
        // (with a record among whose runs are its children and those that are over: to the one that is running and began
        // none of the others, wherever it stands among them)
        for others in [
            json!([]),
            json!([{"id": "claude:kid", "name": "demo-kid", "kept": "s-3", "parent_id": "claude:c", "state": "working"},
                {"id": "claude:old", "name": "demo-old", "kept": "s-3", "state": "ended"},
                {"id": "pane:c", "name": "", "kept": "s-3", "unknown": true, "state": "idle"}]),
        ] {
            let was = d.rows.rows.lock().unwrap().clone();
            let mut rows = others.as_array().unwrap().clone();
            rows.push(json!({"id": "claude:c", "name": "demo-c", "kept": "s-3", "state": "idle"}));
            d.rows.set(json!(rows));
            let j = d.post(json!({"do": "give", "id": id, "kept": "s-3", "tell": true}));
            assert_eq!(j["ok"], json!(true), "{j}");
            let said = d.rows.said.lock().unwrap().pop().unwrap();
            assert_eq!(said["id"], json!("claude:c"));
            assert_eq!(take(), json!(true));
            *d.rows.rows.lock().unwrap() = was;
        }
        d.post(json!({"do": "give", "id": id, "kept": "s-1", "tell": false}));
        // ---------- a session asks ----------
        let asked = async |kind: &'static str, from: &'static str, body: Value| {
            let cwd = folder.clone();
            tokio::task::spawn_blocking(move || {
                answered::ask(
                    kind,
                    from,
                    &cwd,
                    &body,
                    answered::TAKEN_WITHIN,
                    sturnus_todo::asked::ANSWERED_WITHIN,
                )
            })
            .await
            .unwrap()
            .unwrap()
        };
        let v = asked("todo-list", "demo-a", json!({})).await;
        let text = v["text"].as_str().unwrap();
        assert!(
            v["code"] == json!(0)
                && text.contains("Given to you:\n  ")
                && text.contains("Fix the <i>list  (this week; Demo <b>)"),
            "{text}"
        );
        let v = asked(
            "todo-ready",
            "demo-a",
            json!({"id": id, "text": "see a.md"}),
        )
        .await;
        assert_eq!(v["code"], json!(0), "{v}");
        assert_eq!(d.get("/api/todo").1["rows"][0]["ready"], json!("see a.md"));
        // (one with no record on the deck: what it was given is nothing)
        assert_eq!(
            asked("todo-ready", "demo-none", json!({"id": id, "text": "x"})).await["code"],
            json!(1)
        );
        // (the one of two windows that is sent the words is the one that has them to look at)
        let j = d.post(json!({"do": "add", "title": "Two windows", "to": "later"}));
        let two = j["id"].clone();
        let j = d.post(json!({"do": "give", "id": two, "kept": "s-5", "tell": true}));
        assert_eq!(j["ok"], json!(true), "{j}");
        let said = d.rows.said.lock().unwrap().pop().unwrap();
        assert_eq!(said["id"], json!("claude:one"));
        for (from, code) in [("demo-two", 1), ("demo-one", 0)] {
            let v = asked("todo-ready", from, json!({"id": two, "text": "x"})).await;
            assert_eq!(v["code"], json!(code), "{from}: {v}");
        }
        // (what a session put down is the deck's to say, not the person's: so it is written of the words)
        let v = asked(
            "todo-add",
            "demo-a",
            json!({"title": "By an agent", "here": true}),
        )
        .await;
        assert_eq!(v["code"], json!(0), "{v}");
        let (_, v) = d.get("/api/todo");
        let row = v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["by"] == json!("demo-a"))
            .unwrap()
            .clone();
        assert_eq!([&row["matter"], &row["src"]], [&json!(demo), &json!("s-1")]);
        d.post(json!({"do": "give", "id": row["id"], "kept": "s-1", "tell": true}));
        let said = d.rows.said.lock().unwrap().pop().unwrap();
        assert!(said["deck_said"].is_object(), "{said:?}");
        // (asked in the folder of a project that was made one with another: of that one's tasks)
        let v = {
            let cwd = joined.clone();
            tokio::task::spawn_blocking(move || {
                let w = answered::TAKEN_WITHIN;
                let a = sturnus_todo::asked::ANSWERED_WITHIN;
                answered::ask("todo-list", "demo-a", &cwd, &json!({}), w, a)
            })
            .await
            .unwrap()
            .unwrap()
        };
        assert!(
            v["text"].as_str().unwrap().contains("Fix the <i>list"),
            "{v}"
        );
        // ---------- off, and on again ----------
        let was = d.get("/api/todo").1["rows"].clone();
        let switch = |on: bool| {
            d.ask(
                "POST",
                "/api/plugin",
                &json!({"id": "todo", "on": on}),
                true,
            )
        };
        assert_eq!(switch(false).1["ok"], json!(true));
        until("unloaded", || d.get("/api/todo").0 == 404).await;
        assert_eq!(d.get("/plug/todo/todo.js").0, 404);
        assert_ne!(
            d.post(json!({"do": "add", "title": "x"}))["ok"],
            json!(true)
        );
        let gone = tokio::task::spawn_blocking(|| {
            let soon = std::time::Duration::from_millis(700);
            answered::ask("todo-list", "demo-a", "/", &json!({}), soon, soon)
        });
        assert_eq!(gone.await.unwrap(), Err(answered::Failed::NoDeck));
        assert_eq!(switch(true).1["ok"], json!(true));
        until("there again", || d.get("/api/todo").0 == 200).await;
        assert_eq!(d.get("/api/todo").1["rows"], was);
        *d.clock.lock().unwrap() = at(2026, 12, 24, 5, 0);
        assert_eq!(d.get("/api/todo").1["today"], json!("2026-12-24"));
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// The words of the arms of `match word("do") {` in SRC, up to its `_` arm.
fn arms_of(src: &str) -> BTreeSet<String> {
    let (_, after) = src
        .split_once("match word(\"do\") {\n")
        .expect("one place dispatches on `do`");
    let indent = " ".repeat(after.len() - after.trim_start().len());
    let mut out = BTreeSet::new();
    for l in after.lines() {
        let Some(arm) = l.strip_prefix(&indent) else {
            continue;
        };
        if arm.starts_with("_ =>") {
            return out;
        }
        if let Some(name) = arm.strip_prefix('"').and_then(|a| a.split_once('"')) {
            out.insert(name.0.to_string());
        }
    }
    panic!("the match on `do` has no `_` arm");
}

/// What `usage` counts the person's actions by (`Builtin::dos`) are the words the action takes, no more and no fewer.
#[test]
fn the_dos_declared_are_those_the_action_dispatches() {
    let dos = sturnus_todo::builtin().dos;
    let declared: BTreeSet<String> = dos.iter().map(|d| d.to_string()).collect();
    assert_eq!(declared, arms_of(include_str!("../src/routes.rs")));
    assert_eq!(declared.len(), dos.len(), "a word twice");
}
