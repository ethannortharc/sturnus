//! The page of publish used by a person while the deck is slow, answers get lost, sessions write and another window of
//! theirs changes the same version: live.js runs publish.js whole and presses, types and waits; what the page asks is done
//! here by publish itself, on the test's own record. What the person types is never lost and never goes over what they
//! have not seen; what is asked twice is done once.

mod w;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use sturnus_publish::{fill, platforms, routes, store};
use w::{MID, W};

/// What live.js asks of the deck, done.
fn answered(w: &W, q: &Value) -> Value {
    if let Some(b) = q.get("act") {
        let (ok, mut v) = w.act(b.clone());
        v["ok"] = json!(ok);
        return v;
    }
    if let Some(s) = q["session"].as_array() {
        // (an hour later each time: a day has room for only so many versions of sessions)
        w.later(3600.0);
        let word = |i: usize| s[i].as_str().unwrap();
        return json!(w.session(word(0), word(1), s[2].clone()));
    }
    if let Some(id) = q["row"].as_str() {
        let v = w.v(id);
        return match v.state.as_str() {
            "dropped" => Value::Null,
            _ => routes::version_kept(&v),
        };
    }
    if let Some(p) = q["account"].as_str() {
        let all = w.p.book.read(store::accounts).unwrap();
        return json!(
            all.into_iter()
                .find(|a| a.0 == p)
                .map(|a| a.1)
                .unwrap_or_default()
        );
    }
    if let Some(f) = q["file"].as_array() {
        return json!(w.file(f[0].as_str().unwrap(), f[1].as_str().unwrap()).id);
    }
    if let Some(id) = q["again"].as_str() {
        // (the file given again: the same one, another version of it)
        for (_, f) in w.stand.files.lock().unwrap().iter_mut() {
            if f.id == id {
                f.version += "+";
            }
        }
        return json!(true);
    }
    if let Some(id) = q["seen"].as_str() {
        return w.seen(id);
    }
    if let Some(id) = q["which"].as_str() {
        // (which version of the file is there now; '' where none is)
        let all = w.stand.files.lock().unwrap();
        return json!(
            all.iter()
                .find(|(_, f)| f.id == id)
                .map_or("", |(_, f)| f.version.as_str())
        );
    }
    if let Some(id) = q["unfile"].as_str() {
        w.stand.files.lock().unwrap().retain(|(_, f)| f.id != id);
        return json!(true);
    }
    if let Some(id) = q["piece"].as_str() {
        let p = w.p.book.read(|c| store::piece_get(c, id)).unwrap().unwrap();
        return json!({"title": p.title, "say": p.say, "link": p.link, "files": p.files, "at": p.at});
    }
    if let Some(o) = q["own"].as_array() {
        // (a platform file of the person's own: its id, and what is in it)
        let word = |i: usize| o[i].as_str().unwrap();
        std::fs::write(w.own().join(format!("{}.json", word(0))), word(1)).unwrap();
        return json!(true);
    }
    if q.get("handed").is_some() {
        let all = w.stand.started.lock().unwrap();
        let (agent, _, prompt, _, how) = all.last().unwrap();
        return json!({"agent": agent, "prompt": prompt, "how": how});
    }
    if let Some(p) = q["spoil"].as_str() {
        std::fs::write(w.own().join(format!("{p}.json")), "{\"format\": 5}").unwrap();
        return json!(true);
    }
    if let Some(p) = q["unspoil"].as_str() {
        std::fs::remove_file(w.own().join(format!("{p}.json"))).unwrap();
        return json!(true);
    }
    if q.get("fresh").is_some() {
        return json!(true);
    }
    if q.get("started").is_some() {
        return json!(w.stand.started.lock().unwrap().len());
    }
    assert!(q.get("fill").is_some(), "{q}");
    Value::Object(fill::settings_of(&w.stand.settings.lock().unwrap()))
}

/// The test's own deck, with a platform of the person's own beside the shipped ones.
fn a_deck() -> W {
    let w = W::new();
    std::fs::create_dir_all(w.own()).unwrap();
    std::fs::write(
        w.own().join("mine.json"),
        platforms::starting_file("mine").to_string(),
    )
    .unwrap();
    w
}

#[test]
fn what_a_person_types_is_kept_or_shown_whatever_comes_when() {
    let mut w = Some(a_deck());
    let here = env!("CARGO_MANIFEST_DIR");
    let number = |k: &str, or: u64| std::env::var(k).ok().map_or(or, |v| v.parse().unwrap());
    let runs = number("STURNUS_LIVE_RUNS", 40);
    let mut node = Command::new("node")
        .arg(format!("{here}/tests/live.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let mut to = node.stdin.take().unwrap();
    let input = json!({"web": format!("{here}/../../web"), "publish_js": format!("{here}/web/publish.js"), "matter": MID,
        "runs": runs, "seed": number("STURNUS_LIVE_SEED", 1)});
    writeln!(to, "{input}").unwrap();
    let mut done = Value::Null;
    for line in BufReader::new(node.stdout.take().unwrap()).lines() {
        let q: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if q.get("done").is_some() {
            done = q;
            break;
        }
        // (it may have ended with what is wrong said on its stderr)
        if q.get("fresh").is_some() {
            // (one after the other: only one may be there at a time)
            drop(w.take());
            w = Some(a_deck());
        }
        let w = w.as_ref().unwrap();
        let r = match q["get"].as_str() {
            // (the page's reading: the deck's own words, passed on as they are)
            Some(at) => {
                let (status, body) = w.get_raw(at.strip_prefix("/api/publish").unwrap());
                assert_eq!(status, 200, "{at}");
                String::from_utf8(body).unwrap()
            }
            None => answered(w, &q).to_string(),
        };
        if writeln!(to, "{r}").is_err() {
            break;
        }
    }
    drop(to);
    let mut said = String::new();
    let _ = node.stderr.take().unwrap().read_to_string(&mut said);
    assert!(node.wait().unwrap().success() && !done.is_null(), "{said}");
    println!("{done}");
    // (the random turns came to everything they are there for)
    if runs < 40 {
        return;
    }
    for k in [
        "typed",
        "lost",
        "elsewhere",
        "ticked",
        "final",
        "taken back",
        "dropped",
        "handed over",
        "pbWay",
        "pbCopy",
        "pbMine",
        "pbTheirs",
        "pbForget",
    ] {
        assert!(
            done["tally"][k].as_u64().unwrap_or(0) > 0,
            "never: {k}: {done}"
        );
    }
}
