//! What the first independent review of the usage plugin found, each held by a test: a caller's own words never reach
//! the counts; the names of a day are bounded; the marker in the mail home is a heartbeat; the bot's sentences said
//! while the plugin was off are never counted; switching off is ordered against the pass; counts are not lost when
//! writing them fails, and reading them writes nothing; the bot's sentences end as 情报 → 落实 says they do.

mod w;

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sturnus_deck::builtins;
use sturnus_usage::{self as usage, LINES, cli, day_of, store};
use w::{W, holds, rt, until};

fn s(words: &[&str]) -> Vec<String> {
    words.iter().map(|x| x.to_string()).collect()
}

fn rows_of(w: &W, kind: &str) -> Vec<store::Count> {
    store::since(&w.book, "")
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == kind)
        .collect()
}

fn times_of(w: &W, kind: &str, name: &str) -> i64 {
    rows_of(w, kind)
        .iter()
        .filter(|r| r.name == name)
        .map(|r| r.times)
        .sum()
}

/// The matters' record of what was said to the bot and the thoughts kept, as far as the plugin reads them.
fn asks_table(w: &W) {
    w.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TABLE IF NOT EXISTS asks (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL,
                 kind TEXT NOT NULL, matter TEXT NOT NULL DEFAULT '', why TEXT NOT NULL DEFAULT '', state TEXT NOT NULL,
                 next TEXT);
                 CREATE TABLE IF NOT EXISTS ideas (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL,
                 matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT 'open',
                 used TEXT NOT NULL DEFAULT '', closed REAL);",
            )?;
            Ok(())
        })
        .unwrap();
}

fn said(w: &W, id: &str, at: f64, kind: &str, state: &str, next: Option<Value>) {
    w.book
        .tx(|c| {
            c.execute(
                "INSERT INTO asks (id, text, at, kind, state, next) VALUES (?, ?, ?, ?, ?, ?)",
                rusqlite::params![
                    id,
                    format!("zq words of {id}"),
                    at,
                    kind,
                    state,
                    next.map(|n| n.to_string())
                ],
            )?;
            Ok(())
        })
        .unwrap();
}

/// The part switched off, and its writes (on a thread of their own) waited for.
fn rested(u: &usage::Usage) {
    if let Some(h) = u.rest() {
        h.join().unwrap();
    }
}

fn bot_total(u: &usage::Usage) -> i64 {
    u.report(0).unwrap()["totals"]["bot"].as_i64().unwrap()
}

/// Finding 2: what a caller sends is never kept as a name. An action's `do` is kept only when the pair is on the
/// table of what the page sends (`names::ACTIONS`; since the second review, whatever the action answered); a view is
/// the deck's own, or a registered built-in's (its id, or its id and one of the views its page has), else `other`.
#[test]
fn a_caller_s_own_words_never_reach_the_counts() {
    let w = W::new();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        // (an action that refuses every `do` it does not know, as the deck's do; and one that does what it is asked)
        w.web.action(
            "matter",
            Arc::new(|a| {
                let known = a.body.get("do") == Some(&json!("tell"));
                Ok((known, sturnus_deck::web::Reply::Msg("…".into())))
            }),
        );
        let fiber = root
            .plugin(&builtins::plugin(vec![usage::builtin()]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until("usage loaded", || w.get("/api/usage").0 == 200).await;
        for (body, ok) in [
            (json!({"do": "acme_merger_with_bigco_q3"}), false),
            (json!({"do": "tell", "text": "zq the person's words"}), true),
            (json!({"text": "no do"}), false),
        ] {
            let (st, j) = w.post("/api/matter", body);
            assert_eq!((st, j["ok"].clone()), (200, json!(ok)));
        }
        let (_, j) = w.post(
            "/api/usage",
            json!({"do": "views", "views": [
                {"n": "zq_secret_project/alice_smith", "d": "wide", "o": 1, "s": 5},
                {"n": "usage", "d": "wide", "o": 1},
                {"n": "usage/zq_hers", "d": "wide", "o": 1},
                {"n": "desk", "d": "wide", "o": 1},
                {"n": "apps/app", "d": "wide", "o": 1},
            ]}),
        );
        assert_eq!(j["taken"], json!(5));
        let r = w.get("/api/usage?days=7").1;
        let text = usage::routes::text_of(&r);
        for bad in ["acme", "zq", "alice", "hers"] {
            assert!(
                !text.contains(bad),
                "{bad} in what amail usage prints:\n{text}"
            );
        }
        // (the views: the deck's own, the plugin's by its id, another of its as `<id>/other`, the rest `other`)
        let mut views: Vec<(String, i64)> = rows_of(w, "view")
            .into_iter()
            .map(|r| (r.name, r.times))
            .collect();
        views.sort();
        assert_eq!(
            views,
            [("desk", 1), ("other", 2), ("usage", 1), ("usage/other", 1)]
                .map(|(n, t)| (n.to_string(), t))
        );
        // (the actions, held until the next pass, written as the deck ends: a `do` on no table is `<what>/other`; one
        // on it is kept as it is)
        fiber.dispose().await;
        let mut actions: Vec<(String, i64)> = rows_of(w, "action")
            .into_iter()
            .map(|r| (r.name, r.times))
            .collect();
        actions.sort();
        assert_eq!(
            actions,
            [("matter", 1), ("matter/other", 1), ("matter/tell", 1)]
                .map(|(n, t)| (n.to_string(), t))
        );
        let bytes = w.record_bytes();
        for bad in ["acme", "zq", "alice", "hers"] {
            assert!(!holds(&bytes, bad), "{bad} is in the record");
        }
        below.dispose().await;
    }));
}

/// Finding 3: no more than `NAMES_A_DAY` different names on a day, all kinds together; past them a new name is its
/// kind's `other`, and a name already kept goes on being added to.
#[test]
fn a_day_keeps_no_more_than_six_hundred_names() {
    let w = W::new();
    let _tables = w.usage(&[]);
    let day = day_of(w.now());
    let row = |kind: &str, name: String| store::Count {
        day: day.clone(),
        kind: kind.into(),
        name,
        device: "wide".into(),
        times: 1,
        secs: 1.0,
    };
    let views: Vec<store::Count> = (0..500).map(|i| row("view", format!("v{i}"))).collect();
    store::add(&w.book, &views).unwrap();
    let actions: Vec<store::Count> = (0..300).map(|i| row("action", format!("a{i}"))).collect();
    store::add(&w.book, &actions).unwrap();
    store::add(
        &w.book,
        &[row("view", "v7".into()), row("action", "zz".into())],
    )
    .unwrap();
    let all = store::since(&w.book, "").unwrap();
    let names: std::collections::HashSet<(String, String)> = all
        .iter()
        .filter(|r| r.name != "other")
        .map(|r| (r.kind.clone(), r.name.clone()))
        .collect();
    assert_eq!(names.len(), 600, "{}", names.len());
    assert_eq!(times_of(&w, "action", "other"), 201);
    assert_eq!(times_of(&w, "view", "v7"), 2);
    assert_eq!(times_of(&w, "view", "other"), 0);
    // (another day is another day)
    let next = store::Count {
        day: usage::days_before(&day, -1),
        ..row("view", "v-new".into())
    };
    store::add(&w.book, &[next]).unwrap();
    assert_eq!(times_of(&w, "view", "v-new"), 1);
}

/// Finding 4: the marker is a heartbeat. Each pass touches it, and `amail` counts itself only while it was touched
/// within two minutes: the marker of a deck that is gone, or of a plugin that is off, goes stale by itself.
#[test]
fn the_marker_is_a_heartbeat_and_a_stale_one_counts_nothing() {
    let w = W::new();
    let marker = w.mail.join("usage").join(usage::MARKER);
    let lines = w.mail.join("usage").join(LINES);
    let age = |secs: u64| {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&marker)
            .unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(secs))
            .unwrap();
    };
    cli::mark(&w.mail, true).unwrap();
    assert!(cli::counting(&w.mail));
    // (an earlier run's marker, three minutes old: nothing is noted)
    age(180);
    assert!(!cli::counting(&w.mail));
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    assert!(!lines.exists());
    // (a pass touches it: counting again)
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    assert!(cli::counting(&w.mail));
    let fresh = std::fs::metadata(&marker).unwrap().modified().unwrap();
    assert!(SystemTime::now().duration_since(fresh).unwrap() < Duration::from_secs(60));
    // (a marker touched within the two minutes still counts)
    age(90);
    assert!(cli::counting(&w.mail));
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    assert!(
        std::fs::read_to_string(&lines)
            .unwrap()
            .ends_with(" send\n")
    );
}

/// Finding 4, as the review saw it: a deck that begins with the plugin off, beside the marker of an earlier run.
#[test]
fn a_deck_that_begins_with_usage_off_leaves_no_counting_marker() {
    let w = W::new();
    cli::mark(&w.mail, true).unwrap();
    let f = std::fs::OpenOptions::new()
        .write(true)
        .open(w.mail.join("usage").join(usage::MARKER))
        .unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
    std::fs::write(
        w.dir.join("conf/config.json"),
        r#"{"plugins": {"usage": {"on": false}}}"#,
    )
    .unwrap();
    let w = W {
        config: Arc::new(sturnus_deck::config::Config::load_at(
            &w.dir.join("conf/config.json"),
        )),
        ..w
    };
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![usage::builtin()]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(w.get("/api/usage").0, 404, "the plugin is off");
        assert!(!cli::counting(&w.mail));
        cli::note_at(&w.mail, &s(&["send", "x"]), sturnus_base::now());
        assert!(!w.mail.join("usage").join(LINES).exists());
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// Finding 5: sentences said to the bot while the plugin was off are never counted, also once it is on again; those
/// said while it was on stay counted; a part made again soon after the last pass (a deck started anew) goes on.
#[test]
fn the_bot_s_sentences_said_while_off_are_never_counted() {
    let w = W::new();
    asks_table(&w);
    let t0 = w.now();
    // (said before the plugin was ever there: its first pass counts what the record holds)
    said(&w, "a1", t0 - 3600.0, "show", "shown", None);
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    assert_eq!(bot_total(&u), 1);
    // (said while it is on)
    said(&w, "a2", t0 + 10.0, "show", "shown", None);
    w.later(30.0);
    u.pass_once().unwrap();
    assert_eq!(bot_total(&u), 2);
    // (switched off; five sentences said; an hour later, on again: a new part)
    rested(&u);
    let off = w.now();
    for i in 0..5 {
        said(
            &w,
            &format!("o{i}"),
            off + 60.0 * i as f64,
            "show",
            "shown",
            None,
        );
    }
    w.later(3600.0);
    let u2 = w.usage(&[]);
    u2.pass_once().unwrap();
    assert_eq!(bot_total(&u2), 2, "what was said while off is not counted");
    // (said while on again: counted, and the days counted anew keep what was counted before)
    said(&w, "a3", w.now() + 5.0, "show", "shown", None);
    w.later(30.0);
    u2.pass_once().unwrap();
    u2.pass_once().unwrap();
    assert_eq!(bot_total(&u2), 3);
    // (a deck started anew within two minutes of its last pass, the plugin on all along: nothing was off)
    said(&w, "a4", w.now() + 10.0, "show", "shown", None);
    w.later(60.0);
    let u3 = w.usage(&[]);
    u3.pass_once().unwrap();
    assert_eq!(bot_total(&u3), 4);
    // (a day later, the counts of the days before stay as they were)
    w.later(86400.0 * 2.0);
    u3.pass_once().unwrap();
    assert_eq!(bot_total(&u3), 4);
}

/// Finding 5, the edge of it: switched off before its first pass there ever was, the plugin counts nothing that was
/// said while it was off once it is on again.
#[test]
fn switched_off_before_any_pass_counts_nothing_said_while_off() {
    let w = W::new();
    asks_table(&w);
    let u = w.usage(&[]);
    rested(&u);
    said(&w, "o1", w.now() + 10.0, "show", "shown", None);
    w.later(600.0);
    let u2 = w.usage(&[]);
    u2.pass_once().unwrap();
    assert_eq!(bot_total(&u2), 0);
    said(&w, "a1", w.now() + 10.0, "show", "shown", None);
    w.later(30.0);
    u2.pass_once().unwrap();
    assert_eq!(bot_total(&u2), 1);
}

/// Finding 6: once switched off, what was held is written by the switch-off itself, and what comes after is dropped:
/// a pass no longer sets the marker nor writes, a count is not held, a batch from the page is not taken.
#[test]
fn switched_off_writes_what_was_held_and_drops_what_comes_after() {
    let w = W::new();
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    assert!(cli::counting(&w.mail));
    u.count("action", "queue/add");
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    rested(&u);
    assert!(!cli::counting(&w.mail));
    assert_eq!(
        times_of(&w, "action", "queue/add"),
        1,
        "held: written as it was switched off"
    );
    assert_eq!(
        times_of(&w, "amail", "send"),
        1,
        "noted while on: folded in as it was switched off"
    );
    u.count("action", "queue/add");
    assert_eq!(
        w.act(
            &u,
            json!({"do": "views", "views": [{"n": "desk", "d": "wide", "o": 1}]}),
            "b"
        )["taken"],
        json!(0)
    );
    u.pass_once().unwrap();
    u.flush().unwrap();
    assert!(!cli::counting(&w.mail));
    assert_eq!(times_of(&w, "action", "queue/add"), 1);
    assert!(rows_of(&w, "view").is_empty());
}

/// Finding 7: counts are not lost when they cannot be written (what was held is held again; `amail`'s lines stay
/// until they are in the record), and reading the lists writes nothing.
#[test]
fn counts_survive_a_failed_write_and_reading_writes_nothing() {
    let w = W::new();
    let u = w.usage(&[]);
    let aside = |away: bool| {
        let q = if away {
            "ALTER TABLE us_counts RENAME TO us_counts_aside"
        } else {
            "ALTER TABLE us_counts_aside RENAME TO us_counts"
        };
        w.book.tx(|c| Ok(c.execute_batch(q)?)).unwrap();
    };
    // (reading the lists: what is held is in them, and nothing is written)
    u.count("action", "queue/add");
    let r = u.report(7).unwrap();
    assert_eq!(r["totals"]["actions"], json!(1));
    assert!(rows_of(&w, "action").is_empty(), "reading wrote the counts");
    // (the record cannot be written: what was held is held again, and written once it can be)
    aside(true);
    assert!(u.flush().is_err());
    aside(false);
    u.flush().unwrap();
    assert_eq!(times_of(&w, "action", "queue/add"), 1);
    // (amail's lines: not taken away before they are in the record)
    u.pass_once().unwrap();
    cli::note_at(&w.mail, &s(&["find", "x"]), w.now());
    cli::note_at(&w.mail, &s(&["find", "y"]), w.now());
    aside(true);
    assert!(u.pass_once().is_err());
    aside(false);
    u.pass_once().unwrap();
    assert_eq!(times_of(&w, "amail", "find"), 2);
    u.pass_once().unwrap();
    assert_eq!(times_of(&w, "amail", "find"), 2, "folded in once");
}

/// Finding 8: how a sentence said to the bot ended, as 情报 → 落实 (`dkRowFate`) tells it from the same record; what the
/// page tells from the live session (words handed to a session) is `other`.
#[test]
fn the_bot_s_sentences_end_as_the_page_says() {
    let w = W::new();
    asks_table(&w);
    let t = w.now() - 600.0;
    w.book
        .tx(|c| {
            for (id, state) in [
                ("i-used", "used"),
                ("i-open", "open"),
                ("i-dropped", "dropped"),
            ] {
                c.execute(
                    "INSERT INTO ideas (id, text, at, state) VALUES (?, 'zq', ?, ?)",
                    rusqlite::params![id, t, state],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let step = |d: &str, st: &str, idea: &str| Some(json!({"do": d, "state": st, "idea": idea}));
    let cases: Vec<(&str, &str, Option<Value>, &str)> = vec![
        ("show", "shown", None, "done"),
        ("say", "judged", None, "you"),
        ("say", "sending", None, "go"),
        ("say", "sent", None, "other"),
        ("say", "changed", None, "other"),
        ("say", "kept", None, "kept"),
        ("say", "dropped", None, "off"),
        ("ask", "answering", None, "go"),
        ("ask", "failed", None, "failed"),
        ("ask", "answered", None, "done"),
        ("ask", "answered", step("start", "dropped", ""), "off"),
        ("work", "answering", step("say", "open", ""), "go"),
        ("work", "answered", step("start", "done", ""), "other"),
        ("work", "answered", step("keep", "kept", "i-used"), "done"),
        ("work", "answered", step("keep", "kept", "i-gone"), "kept"),
        (
            "work",
            "answered",
            step("keep", "dropped", "i-open"),
            "kept",
        ),
        ("work", "answered", step("keep", "kept", "i-dropped"), "off"),
        ("work", "answered", step("say", "open", ""), "you"),
        ("work", "answered", step("team", "going", ""), "go"),
        // (a step the record cannot read is no step, as the deck reads it: the sentence as it stands)
        ("work", "answered", step("zq_nothing", "open", ""), "done"),
        ("work", "failed", step("say", "zq_weird", ""), "failed"),
    ];
    // (each case on a day of its own, so that a failure names it)
    let day = |i: usize| day_of(t - 86400.0 * i as f64);
    for (i, (kind, state, next, _)) in cases.iter().enumerate() {
        said(
            &w,
            &format!("c{i}"),
            t - 86400.0 * i as f64,
            kind,
            state,
            next.clone(),
        );
    }
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    let rows = rows_of(&w, "bot");
    for (i, (kind, state, next, f)) in cases.iter().enumerate() {
        let on: Vec<(&str, i64)> = rows
            .iter()
            .filter(|r| r.day == day(i))
            .map(|r| (r.name.as_str(), r.times))
            .collect();
        assert_eq!(on, [(*f, 1)], "{kind} {state} {next:?}");
    }
    assert_eq!(rows.len(), cases.len());
    // (every kind has its words in both languages, `other` with them)
    let r = u.report(7).unwrap();
    assert!(
        r["bot"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["name"] == "other" && x["label"][0].as_str().is_some_and(|z| !z.is_empty()))
    );
}
