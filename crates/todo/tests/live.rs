//! The list used by a person while the deck is slow, answers get lost, sessions and another window change it: live.js
//! runs todo.js whole and writes, presses, ticks and waits; what the page asks is done here by the list itself, on the
//! test's own record. What the person writes is on the list once, whatever becomes of an answer; what they type in an
//! opened row is never lost; and what the page shows in the end is what the deck has.

mod w;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use sturnus_mail::answered;
use w::{DEMO, MARK, OTHER, W, by_web};

/// What live.js asks of the deck, done.
fn answered(w: &W, q: &Value) -> Value {
    if let Some(b) = q.get("act") {
        return by_web(&w.t, "/api/todo", Some(b));
    }
    if let Some(at) = q["get"].as_str() {
        return by_web(&w.t, at, None);
    }
    if let Some(s) = q["later"].as_f64() {
        w.later(s);
        return Value::Null;
    }
    if q.get("now").is_some() {
        return json!(w.t.now());
    }
    if q.get("view").is_some() {
        return w.view();
    }
    if let Some(s) = q["session"].as_array() {
        // (a session by its name, in a folder, with a question and its body)
        let word = |i: usize| s[i].as_str().unwrap().to_string();
        return w.t.asked_answer(&answered::Asked {
            id: "0".repeat(32),
            kind: word(2),
            from: word(0),
            cwd: word(1),
            body: s[3].clone(),
        });
    }
    if let Some(n) = q["name"].as_array() {
        let word = |i: usize| n[i].as_str().unwrap().to_string();
        w.stand.names.lock().unwrap().push((word(0), word(1)));
        return Value::Null;
    }
    if let Some(n) = q["noted"].as_array() {
        let word = |i: usize| n[i].as_str().unwrap().to_string();
        let one = sturnus_todo::Noted {
            title: word(1),
            note: word(2),
            matter: word(3),
        };
        w.stand.noted.lock().unwrap().push((word(0), one));
        return Value::Null;
    }
    if let Some(why) = q.get("deaf") {
        *w.stand.deaf.lock().unwrap() = why.as_str().map(str::to_string);
        return Value::Null;
    }
    if q.get("said").is_some() {
        let all = w.stand.said.lock().unwrap();
        return json!(all.iter().map(|(k, t, _)| [k, t]).collect::<Vec<_>>());
    }
    if let Some(m) = q["gone_project"].as_str() {
        w.stand.places.lock().unwrap().retain(|p| p.0 != m);
        return Value::Null;
    }
    assert!(q.get("fresh").is_some(), "{q}");
    Value::Null
}

#[test]
fn what_a_person_writes_is_there_once_whatever_comes_when() {
    let mut w = Some(W::new());
    let here = env!("CARGO_MANIFEST_DIR");
    let number = |k: &str, or: u64| std::env::var(k).ok().map_or(or, |v| v.parse().unwrap());
    let mut node = Command::new("node")
        .arg(format!("{here}/tests/live.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let mut to = node.stdin.take().unwrap();
    let input = json!({"root": format!("{here}/../.."), "demo": DEMO, "other": OTHER, "mark": MARK,
        "runs": number("STURNUS_LIVE_RUNS", 20), "seed": number("STURNUS_LIVE_SEED", 1)});
    writeln!(to, "{input}").unwrap();
    let mut done = Value::Null;
    for line in BufReader::new(node.stdout.take().unwrap()).lines() {
        let q: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if q.get("done").is_some() {
            done = q;
            break;
        }
        if q.get("fresh").is_some() {
            // (one after the other: only one may be there at a time)
            drop(w.take());
            w = Some(W::new());
        }
        // (it may have ended with what is wrong said on its stderr)
        if writeln!(to, "{}", answered(w.as_ref().unwrap(), &q)).is_err() {
            break;
        }
    }
    drop(to);
    let mut said = String::new();
    let _ = node.stderr.take().unwrap().read_to_string(&mut said);
    assert!(node.wait().unwrap().success() && !done.is_null(), "{said}");
    println!("{done}");
}
